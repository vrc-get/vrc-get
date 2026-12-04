/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use crate::commands::DEFAULT_UNITY_ARGUMENTS;
use crate::commands::async_command::*;
use crate::commands::prelude::*;
use crate::compressor::TauriCreateBackupProgress;
use crate::compressor::parallel_compress_zip;
use crate::utils::{collect_notable_project_files_tree, project_backup_path};
use async_zip::{Compression, DeflateOption};
use log::{error, info, warn};
use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf, Prefix};
use std::process::Stdio;
use std::str::FromStr;
use tauri::{AppHandle, State, Window};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use vrc_get_vpm::environment::{PackageInstaller, ProjectManagement};
use vrc_get_vpm::io::{DefaultEnvironmentIo, IoTrait};
use vrc_get_vpm::unity_project::pending_project_changes::{
    ConflictInfo, PackageChange, RemoveReason,
};
use vrc_get_vpm::unity_project::{AddPackageOperation, PendingProjectChanges, UnityMigration};
use vrc_get_vpm::version::{StrictEqVersion, Version};

#[derive(Serialize, specta::Type)]
pub struct TauriProjectDetails {
    unity: (u16, u8),
    unity_str: String,
    unity_revision: Option<String>,
    installed_packages: Vec<(String, TauriBasePackageInfo)>,
    should_resolve: bool,
    display_name: Option<String>,
}

#[tauri::command]
#[specta::specta]
pub async fn project_details(project_path: String) -> Result<TauriProjectDetails, RustError> {
    let unity_project = load_project(project_path).await?;

    Ok(TauriProjectDetails {
        unity: (
            unity_project.unity_version().major(),
            unity_project.unity_version().minor(),
        ),
        unity_str: unity_project.unity_version().to_string(),
        unity_revision: unity_project.unity_revision().map(|x| x.to_string()),
        installed_packages: unity_project
            .installed_packages()
            .map(|(k, p)| (k.to_string(), TauriBasePackageInfo::new(p)))
            .collect(),
        should_resolve: unity_project.should_resolve(),
        display_name: unity_project.detect_display_name().await,
    })
}

#[derive(Serialize, specta::Type)]
pub struct TauriPendingProjectChanges {
    changes_version: u32,
    package_changes: Vec<(String, TauriPackageChange)>,

    remove_legacy_files: Vec<String>,
    remove_legacy_folders: Vec<String>,

    conflicts: Vec<(String, TauriConflictInfo)>,
}

impl TauriPendingProjectChanges {
    pub fn new(version: u32, changes: &PendingProjectChanges) -> Self {
        TauriPendingProjectChanges {
            changes_version: version,
            package_changes: changes
                .package_changes()
                .iter()
                .filter_map(|(name, change)| Some((name.to_string(), change.try_into().ok()?)))
                .collect(),
            remove_legacy_files: changes
                .remove_legacy_files()
                .iter()
                .map(|(x, _)| x.to_string_lossy().into_owned())
                .collect(),
            remove_legacy_folders: changes
                .remove_legacy_folders()
                .iter()
                .map(|(x, _)| x.to_string_lossy().into_owned())
                .collect(),
            conflicts: changes
                .conflicts()
                .iter()
                .map(|(name, info)| (name.to_string(), info.into()))
                .collect(),
        }
    }
}

#[derive(Serialize, specta::Type)]
enum TauriPackageChange {
    InstallNew(Box<TauriBasePackageInfo>),
    Remove(TauriRemoveReason),
}

impl TryFrom<&PackageChange<'_>> for TauriPackageChange {
    type Error = ();

    fn try_from(value: &PackageChange) -> Result<Self, ()> {
        Ok(match value {
            PackageChange::Install(install) => TauriPackageChange::InstallNew(
                TauriBasePackageInfo::new(install.install_package().ok_or(())?.package_json())
                    .into(),
            ),
            PackageChange::Remove(remove) => TauriPackageChange::Remove(remove.reason().into()),
        })
    }
}

#[derive(Serialize, specta::Type)]
enum TauriRemoveReason {
    Requested,
    Legacy,
    Unused,
}

impl From<RemoveReason> for TauriRemoveReason {
    fn from(value: RemoveReason) -> Self {
        match value {
            RemoveReason::Requested => Self::Requested,
            RemoveReason::Legacy => Self::Legacy,
            RemoveReason::Unused => Self::Unused,
        }
    }
}

#[derive(Serialize, specta::Type)]
struct TauriConflictInfo {
    packages: Vec<String>,
    unity_conflict: bool,
    unlocked_names: Vec<String>,
}

impl From<&ConflictInfo> for TauriConflictInfo {
    fn from(value: &ConflictInfo) -> Self {
        Self {
            packages: value
                .conflicting_packages()
                .iter()
                .map(|x| x.to_string())
                .collect(),
            unity_conflict: value.conflicts_with_unity(),
            unlocked_names: value
                .unlocked_names()
                .iter()
                .map(|x| x.to_string())
                .collect(),
        }
    }
}

macro_rules! changes {
    ($packages_ref: ident, $changes: ident, |$collection: pat_param, $packages: pat_param| $body: expr) => {{
        $changes
            .build_changes(
                &$packages_ref,
                |$collection, $packages| async { Ok($body) },
                TauriPendingProjectChanges::new,
            )
            .await
    }};
    ($packages_ref: ident, $changes: ident, |$collection: pat_param| $body: expr) => {{
        $changes
            .build_changes_no_list(
                &$packages_ref,
                |$collection| async { Ok($body) },
                TauriPendingProjectChanges::new,
            )
            .await
    }};
}

#[tauri::command]
#[specta::specta]
pub async fn project_install_packages(
    settings: State<'_, SettingsState>,
    packages: State<'_, PackagesState>,
    changes: State<'_, ChangesState>,
    io: State<'_, DefaultEnvironmentIo>,
    project_path: String,
    installs: Vec<(String, String)>,
) -> Result<TauriPendingProjectChanges, RustError> {
    let settings = settings.load(io.inner()).await?;
    let Some(packages) = packages.get() else {
        return Err(RustError::unrecoverable_str(
            "Internal Error: environment version mismatch",
        ));
    };
    let Some(installs) = installs
        .into_iter()
        .map(|(id, v)| Some((id, Version::from_str(&v).ok()?)))
        .collect::<Option<Vec<_>>>()
    else {
        return Err(RustError::unrecoverable_str("bad version file"));
    };

    changes!(packages, changes, |collection, packages| {
        let Some(installing_packages) = installs
            .iter()
            .map(|(id, version)| {
                packages
                    .iter()
                    .find(|&p| {
                        p.name() == id && StrictEqVersion(p.version()) == StrictEqVersion(version)
                    })
                    .copied()
            })
            .collect::<Option<Vec<_>>>()
        else {
            return Err(RustError::unrecoverable_str("some packages not found"));
        };

        let unity_project = load_project(project_path).await?;

        let allow_prerelease = settings.show_prerelease_packages();

        unity_project
            .add_package_request(
                collection,
                &installing_packages,
                AddPackageOperation::AutoDetected,
                allow_prerelease,
            )
            .await?
    })
}

#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub async fn project_reinstall_packages(
    app_handle: AppHandle,
    settings: State<'_, SettingsState>,
    packages: State<'_, PackagesState>,
    config: State<'_, GuiConfigState>,
    changes: State<'_, ChangesState>,
    io: State<'_, DefaultEnvironmentIo>,
    http: State<'_, reqwest::Client>,
    project_path: String,
    package_ids: Vec<String>,
) -> Result<TauriPendingProjectChanges, RustError> {
    let packages = packages
        .load(settings.inner(), &io, &http, &config, app_handle)
        .await?;

    changes!(packages, changes, |collection| {
        let unity_project = load_project(project_path).await?;

        let package_ids = package_ids.iter().map(|x| x.as_str()).collect::<Vec<_>>();

        unity_project
            .reinstall_request(collection, &package_ids)
            .await?
    })
}

#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub async fn project_resolve(
    app_handle: AppHandle,
    settings: State<'_, SettingsState>,
    packages: State<'_, PackagesState>,
    config: State<'_, GuiConfigState>,
    changes: State<'_, ChangesState>,
    io: State<'_, DefaultEnvironmentIo>,
    http: State<'_, reqwest::Client>,
    project_path: String,
) -> Result<TauriPendingProjectChanges, RustError> {
    let packages = packages
        .load(settings.inner(), &io, &http, &config, app_handle)
        .await?;
    changes!(packages, changes, |collection| {
        let unity_project = load_project(project_path).await?;

        unity_project.resolve_request(collection).await?
    })
}

#[tauri::command]
#[specta::specta]
pub async fn project_remove_packages(
    changes_state: State<'_, ChangesState>,
    project_path: String,
    names: Vec<String>,
) -> Result<TauriPendingProjectChanges, RustError> {
    let unity_project = load_project(project_path).await?;

    let names = names.iter().map(|x| x.as_str()).collect::<Vec<_>>();

    let changes = unity_project.remove_request(&names).await?;

    Ok(changes_state.set(changes, TauriPendingProjectChanges::new))
}

#[tauri::command]
#[specta::specta]
pub async fn project_apply_pending_changes(
    changes: State<'_, ChangesState>,
    io: State<'_, DefaultEnvironmentIo>,
    http: State<'_, reqwest::Client>,
    project_path: String,
    changes_version: u32,
) -> Result<(), RustError> {
    let Some(mut changes) = changes.get_versioned(changes_version) else {
        return Err(RustError::unrecoverable_str("changes version mismatch"));
    };

    let changes = changes.take_changes();

    let installer = PackageInstaller::new(io.inner(), Some(http.inner()));

    let mut unity_project = load_project(project_path).await?;

    unity_project
        .apply_pending_changes(&installer, changes)
        .await?;

    update_project_last_modified(&io, unity_project.project_dir()).await;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn project_clear_pending_changes(
    changes: State<'_, ChangesState>,
) -> Result<(), RustError> {
    changes.clear_cache();
    Ok(())
}

#[derive(Deserialize, specta::Type)]
pub enum TauriMigrateVrcUnityVersion {
    #[serde(rename = "2022")]
    Unity2022,
    #[serde(rename = "6000.0")]
    Unity6000_0,
}

#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub async fn project_migrate_vrc_unity(
    app_handle: AppHandle,
    settings: State<'_, SettingsState>,
    packages: State<'_, PackagesState>,
    config: State<'_, GuiConfigState>,
    io: State<'_, DefaultEnvironmentIo>,
    http: State<'_, reqwest::Client>,
    project_path: String,
    version: TauriMigrateVrcUnityVersion,
) -> Result<(), RustError> {
    {
        let packages = packages
            .load(settings.inner(), &io, &http, &config, app_handle)
            .await?;
        let mut unity_project = load_project(project_path).await?;

        let installer = PackageInstaller::new(io.inner(), Some(http.inner()));

        let migration = match version {
            TauriMigrateVrcUnityVersion::Unity2022 => UnityMigration::UNITY_2022,
            TauriMigrateVrcUnityVersion::Unity6000_0 => UnityMigration::UNITY_6000_0,
        };

        unity_project
            .migrate_unity(migration, packages.collection(), &installer)
            .await?;

        update_project_last_modified(&io, unity_project.project_dir()).await;

        Ok(())
    }
}

#[derive(Serialize, specta::Type, Clone)]
#[serde(tag = "type")]
#[allow(dead_code)]
pub enum TauriCallUnityForMigrationResult {
    ExistsWithNonZero { status: String },
    FinishedSuccessfully,
}

#[allow(dead_code)]
#[tauri::command]
#[specta::specta]
pub async fn project_call_unity_for_migration(
    window: Window,
    channel: String,
    project_path: String,
    unity_path: String,
) -> Result<AsyncCallResult<String, TauriCallUnityForMigrationResult>, RustError> {
    async_command(channel, window, async {
        let unity_project = load_project(project_path).await?;

        With::<String>::continue_async(move |context| async move {
            let mut child = Command::new(unity_path)
                .args([
                    "-quit".as_ref(),
                    "-batchmode".as_ref(),
                    "-ignorecompilererrors".as_ref(),
                    // https://docs.unity3d.com/Manual/EditorCommandLineArguments.html
                    "-logFile".as_ref(),
                    "-".as_ref(),
                    "-projectPath".as_ref(),
                    unity_project.project_dir().as_os_str(),
                ])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .stdin(Stdio::null())
                .spawn()?;

            // stdout and stderr
            tokio::spawn(send_lines(child.stdout.take().unwrap(), context.clone()));
            tokio::spawn(send_lines(child.stderr.take().unwrap(), context.clone()));

            // process end
            let status = child.wait().await?;

            return if status.success() {
                Ok(TauriCallUnityForMigrationResult::FinishedSuccessfully)
            } else {
                Ok(TauriCallUnityForMigrationResult::ExistsWithNonZero {
                    status: status.to_string(),
                })
            };

            async fn send_lines(
                stdout: impl tokio::io::AsyncRead + Unpin,
                context: AsyncCommandContext<String>,
            ) {
                read_unity_output_lines(stdout, |line| {
                    if let Err(e) = context.emit(line.trim().to_string()) {
                        error!("error sending stdout: {e}")
                    }
                })
                .await
            }
        })
    })
    .await
}

/// Reads the output of Unity line by line until EOF.
///
/// The output of Unity is not guaranteed to be valid UTF-8.
/// Unity itself writes its log in UTF-8, but child processes of Unity write to the same pipe
/// in the system code page. Therefore, we decode each line lossy.
/// We must keep reading even if we found invalid lines; Unity never exits if we stop reading.
async fn read_unity_output_lines(
    output: impl tokio::io::AsyncRead + Unpin,
    mut on_line: impl FnMut(&str),
) {
    let mut output = BufReader::new(output);
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        match output.read_until(b'\n', &mut buffer).await {
            Err(e) => {
                error!("error reading unity output: {e}");
                break;
            }
            Ok(0) => break,
            Ok(_) => {
                let line = buffer.strip_suffix(b"\n").unwrap_or(&buffer);
                let line = line.strip_suffix(b"\r").unwrap_or(line);
                match std::str::from_utf8(line) {
                    Ok(line) => {
                        log::debug!(target: "vrc_get_gui::unity", "{line}");
                        on_line(line);
                    }
                    Err(_) => {
                        // The GUI receives lossy one, so we keep the original bytes in the log.
                        // We use a different target to distinguish escaped lines from
                        // normal lines exactly.
                        log::debug!(
                            target: "vrc_get_gui::unity::escaped",
                            "{}",
                            escape_non_utf8_line(line)
                        );
                        on_line(&String::from_utf8_lossy(line));
                    }
                }
            }
        }
    }
}

/// Escapes the non UTF-8 line without losing information.
///
/// Bytes of invalid UTF-8 sequences become `\xNN`, and `\` becomes `\\` to make it unambiguous.
/// Valid UTF-8 parts are kept as-is, to keep the log small and readable.
fn escape_non_utf8_line(line: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut escaped = String::with_capacity(line.len() + 16);
    for chunk in line.utf8_chunks() {
        for c in chunk.valid().chars() {
            if c == '\\' {
                escaped.push_str("\\\\");
            } else {
                escaped.push(c);
            }
        }
        for byte in chunk.invalid() {
            write!(escaped, "\\x{byte:02x}").unwrap();
        }
    }
    escaped
}

#[tauri::command]
#[specta::specta]
pub async fn project_migrate_project_to_vpm(
    app_handle: AppHandle,
    settings: State<'_, SettingsState>,
    packages: State<'_, PackagesState>,
    config: State<'_, GuiConfigState>,
    io: State<'_, DefaultEnvironmentIo>,
    http: State<'_, reqwest::Client>,
    project_path: String,
) -> Result<(), RustError> {
    let packages = packages
        .load(settings.inner(), &io, &http, &config, app_handle)
        .await?;
    let settings = settings.load(&io).await?;

    let mut unity_project = load_project(project_path).await?;
    let installer = PackageInstaller::new(io.inner(), Some(http.inner()));

    unity_project
        .migrate_vpm(
            packages.collection(),
            &installer,
            settings.show_prerelease_packages(),
        )
        .await?;

    update_project_last_modified(&io, unity_project.project_dir()).await;

    Ok(())
}

fn is_unity_running(project_path: impl AsRef<Path>) -> bool {
    crate::os::is_locked(&project_path.as_ref().join("Temp/UnityLockfile")).unwrap_or(false)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, specta::Type)]
pub enum TauriUnityProjectStatusKind {
    Closed,
    Opening,
    Open,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, specta::Type)]
pub struct TauriUnityProjectStatus {
    status: TauriUnityProjectStatusKind,
    can_bring_to_front: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, specta::Type)]
pub enum TauriUnityWindowActionResult {
    BroughtToFront,
    FailedToBringToFront,
    WindowNotFound,
    Unsupported,
}

#[tauri::command]
#[specta::specta]
pub async fn project_open_unity(
    config: State<'_, GuiConfigState>,
    io: State<'_, DefaultEnvironmentIo>,
    unity_state: State<'_, UnityProjectState>,
    project_path: String,
    unity_path: String,
) -> Result<bool, RustError> {
    if is_unity_running(&project_path) {
        // it looks unity is running. returning false
        return Ok(false);
    }

    // Check if the project is on a noexec filesystem (Linux/macOS only)
    // This causes shader compilation failures, resulting in non-stereoscopic rendering
    let project_path_ref = Path::new(&project_path);
    for subdir in &["Assets", "Packages", "Library"] {
        let dir = project_path_ref.join(subdir);
        if crate::os::is_noexec(&dir) {
            return Err(localizable_error!("projects:error:noexec filesystem"));
        }
    }

    let mut custom_args: Option<Vec<String>> = None;

    {
        let mut projects = ProjectManagement::start_no_migration(io.inner()).await?;
        if let Some(project) = projects.find_project(project_path.as_ref())? {
            custom_args = project
                .custom_unity_args()
                .map(|x| Vec::from_iter(x.iter().map(ToOwned::to_owned)));
        }
        projects
            .update_project_last_modified(project_path.as_ref())
            .await?;
    }

    let project_path_key = PathBuf::from(&project_path);
    if !unity_state.try_mark_opening(project_path_key.clone()) {
        return Ok(false);
    }
    if is_unity_running(&project_path_key) {
        unity_state.clear_opening(&project_path_key);
        return Ok(false);
    }

    let unity_args = custom_args.or_else(|| config.get().default_unity_arguments.clone());
    let unity_state = unity_state.inner().clone();
    tokio::spawn(async move {
        let mut args = vec!["-projectPath".as_ref(), OsStr::new(project_path.as_str())];

        if let Some(unity_args) = &unity_args {
            args.extend(unity_args.iter().map(OsStr::new));
        } else {
            args.extend(DEFAULT_UNITY_ARGUMENTS.iter().map(OsStr::new));
        }

        if let Err(e) = crate::os::start_command("Unity".as_ref(), unity_path.as_ref(), &args).await
        {
            unity_state.clear_opening(&project_path_key);
            log::error!("Launching Unity: {e}");
        }
    });

    Ok(true)
}

#[tauri::command]
#[specta::specta]
pub fn project_is_unity_launching(
    unity_state: State<'_, UnityProjectState>,
    project_path: String,
) -> bool {
    let project_path = Path::new(&project_path);
    is_unity_running(project_path) || unity_state.is_opening(project_path)
}

#[tauri::command]
#[specta::specta]
pub fn project_unity_status(
    unity_state: State<'_, UnityProjectState>,
    project_path: String,
) -> TauriUnityProjectStatus {
    let project_path = Path::new(&project_path);
    let is_running = is_unity_running(project_path);
    if is_running {
        unity_state.clear_opening(project_path);
    }
    let editor_ready = if !is_running {
        false
    } else if !crate::os::CAN_DETECT_UNITY_EDITOR_READY {
        true
    } else {
        unity_state.is_editor_ready(project_path)
    };
    let launch_opening = !is_running && unity_state.is_opening(project_path);
    let status = if editor_ready {
        TauriUnityProjectStatusKind::Open
    } else if launch_opening || is_running {
        TauriUnityProjectStatusKind::Opening
    } else {
        TauriUnityProjectStatusKind::Closed
    };

    TauriUnityProjectStatus {
        status,
        can_bring_to_front: status == TauriUnityProjectStatusKind::Open
            && crate::os::can_bring_unity_to_front(),
    }
}

#[tauri::command]
#[specta::specta]
pub async fn project_bring_unity_to_front(
    unity_state: State<'_, UnityProjectState>,
    project_path: String,
) -> Result<TauriUnityWindowActionResult, RustError> {
    let unity_state = unity_state.inner().clone();
    let result = tokio::task::spawn_blocking(move || {
        unity_state.bring_unity_to_front(Path::new(&project_path))
    })
    .await
    .map_err(|error| {
        RustError::unrecoverable_str(format!("checking Unity windows task failed: {error}"))
    })??;

    Ok(match result {
        crate::os::BringUnityToFrontResult::BroughtToFront => {
            TauriUnityWindowActionResult::BroughtToFront
        }
        crate::os::BringUnityToFrontResult::FailedToBringToFront => {
            TauriUnityWindowActionResult::FailedToBringToFront
        }
        crate::os::BringUnityToFrontResult::WindowNotFound => {
            TauriUnityWindowActionResult::WindowNotFound
        }
        crate::os::BringUnityToFrontResult::Unsupported => {
            TauriUnityWindowActionResult::Unsupported
        }
    })
}

async fn create_backup_zip(
    backup_path: &Path,
    project_path: &Path,
    compression: Compression,
    deflate_option: DeflateOption,
    exclude_vpm: bool,
    ctx: AsyncCommandContext<TauriCreateBackupProgress>,
) -> Result<(), RustError> {
    info!("Collecting files to backup {}...", project_path.display());

    let start = std::time::Instant::now();
    let file_tree =
        collect_notable_project_files_tree(PathBuf::from(project_path), exclude_vpm, true).await?;

    let total_files = file_tree.count_all();

    info!(
        "Collecting files took {}, starting creating archive with {total_files} files...",
        start.elapsed().as_secs_f64()
    );

    parallel_compress_zip(
        file_tree,
        backup_path.to_path_buf(),
        compression,
        deflate_option,
        ctx,
    )
    .await?;

    info!(
        "Creating backup archive for {} finished!",
        project_path.display()
    );

    Ok(())
}

struct RemoveOnDrop<'a>(&'a Path);

impl<'a> RemoveOnDrop<'a> {
    fn new(path: &'a Path) -> Self {
        RemoveOnDrop(path)
    }

    fn forget(self) {
        std::mem::forget(self);
    }
}

impl Drop for RemoveOnDrop<'_> {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.0);
    }
}

#[derive(Serialize, specta::Type, Clone)]
pub struct TauriCreateBackupResult {
    backup_path: String,
}

#[derive(Serialize, specta::Type)]
pub struct TauriProjectBackupInformation {
    recent_backup_locations: Vec<String>,
    default_path: String,
}

#[tauri::command]
#[specta::specta]
pub async fn project_backup_information(
    settings: State<'_, SettingsState>,
    io: State<'_, DefaultEnvironmentIo>,
    config: State<'_, GuiConfigState>,
) -> Result<TauriProjectBackupInformation, RustError> {
    let recent_backup_locations = config.get().recent_backup_locations.clone();

    let mut settings = settings.load_mut(io.inner()).await?;
    let default_path = project_backup_path(&mut settings).to_string();
    settings.maybe_save().await?;

    Ok(TauriProjectBackupInformation {
        recent_backup_locations,
        default_path,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn project_create_backup(
    config: State<'_, GuiConfigState>,
    window: Window,
    channel: String,
    project_path: String,
    backup_base_path: String,
) -> Result<AsyncCallResult<TauriCreateBackupProgress, TauriCreateBackupResult>, RustError> {
    async_command(channel, window, async {
        let backup_format = config.get().backup_format.to_ascii_lowercase();
        let exclude_vpm = config.get().exclude_vpm_packages_from_backup;

        let base_path = Path::new(&backup_base_path);
        let backup_dir = {
            if !base_path.has_root() {
                let mut components = base_path.components().collect::<Vec<_>>();

                match (components.first(), components.get(1)) {
                    (Some(Component::Prefix(_)), Some(Component::RootDir)) => {
                        // starts with 'C:/', good!
                    }
                    (Some(Component::Prefix(prefix)), _) => {
                        if matches!(prefix.kind(), Prefix::Disk(_)) {
                            // starts with 'C:yourpath', we should insert / after prefix
                            components.insert(1, Component::RootDir);
                        } else {
                            // starts with '\\?\', no problem
                        }
                    }
                    (Some(Component::RootDir), _) => {
                        // starts with '/', good!
                    }
                    (Some(_), _) => {
                        // starts with 'yourpath', insert '/'
                        components.insert(0, Component::RootDir);
                    }
                    _ => {}
                }

                components.iter().collect()
            } else {
                base_path.to_path_buf()
            }
        };

        // update recent locations and last template
        {
            let mut config = config.load_mut().await?;
            let base_path_str = backup_dir.as_os_str().to_str().unwrap();
            if let Some(path_index) = config
                .recent_backup_locations
                .iter()
                .position(|x| x == base_path_str)
            {
                let base_path = config.recent_backup_locations.remove(path_index);
                config.recent_backup_locations.push(base_path);
            } else {
                let to_remove = config.recent_backup_locations.len().saturating_sub(8 - 1);
                config.recent_backup_locations.drain(0..to_remove);
                config
                    .recent_backup_locations
                    .push(base_path_str.to_string());
            }
            config.save().await?;
        }

        With::<TauriCreateBackupProgress>::continue_async(move |ctx| async move {
            let project_name = Path::new(&project_path)
                .file_name()
                .unwrap()
                .to_str()
                .unwrap();

            let backup_name = format!(
                "{project_name}-{timestamp}",
                project_name = project_name,
                timestamp = jiff::ZonedDateTime::now().strftime("%Y-%m-%dT%H-%M-%S"),
            );

            super::create_dir_all_with_err(&backup_dir).await?;

            log::info!("backup project: {project_name} with {backup_format}");
            let timer = std::time::Instant::now();

            let backup_path: PathBuf;
            let remove_on_drop: RemoveOnDrop;
            match backup_format.as_str() {
                "zip-store" => {
                    backup_path = Path::new(&backup_dir)
                        .join(&backup_name)
                        .with_added_extension("zip");
                    remove_on_drop = RemoveOnDrop::new(&backup_path);
                    create_backup_zip(
                        &backup_path,
                        project_path.as_ref(),
                        Compression::Stored,
                        DeflateOption::Fast, // unused
                        exclude_vpm,
                        ctx,
                    )
                    .await?;
                }
                "default" | "zip-fast" => {
                    backup_path = Path::new(&backup_dir)
                        .join(&backup_name)
                        .with_added_extension("zip");
                    remove_on_drop = RemoveOnDrop::new(&backup_path);
                    create_backup_zip(
                        &backup_path,
                        project_path.as_ref(),
                        Compression::Deflate,
                        DeflateOption::Other(1),
                        exclude_vpm,
                        ctx,
                    )
                    .await?;
                }
                "zip-best" => {
                    backup_path = Path::new(&backup_dir)
                        .join(&backup_name)
                        .with_added_extension("zip");
                    remove_on_drop = RemoveOnDrop::new(&backup_path);
                    create_backup_zip(
                        &backup_path,
                        project_path.as_ref(),
                        Compression::Deflate,
                        DeflateOption::Other(9),
                        exclude_vpm,
                        ctx,
                    )
                    .await?;
                }
                _ => {
                    warn!("unknown backup format: {backup_format}, using zip-fast");

                    backup_path = Path::new(&backup_dir)
                        .join(&backup_name)
                        .with_added_extension("zip");
                    remove_on_drop = RemoveOnDrop::new(&backup_path);
                    create_backup_zip(
                        &backup_path,
                        project_path.as_ref(),
                        Compression::Deflate,
                        DeflateOption::Other(1),
                        exclude_vpm,
                        ctx,
                    )
                    .await?;
                }
            };

            remove_on_drop.forget();

            log::info!("backup finished in {:?}", timer.elapsed());
            Ok(TauriCreateBackupResult {
                backup_path: backup_path.to_string_lossy().into_owned(),
            })
        })
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn project_get_custom_unity_args(
    io: State<'_, DefaultEnvironmentIo>,
    project_path: String,
) -> Result<Option<Vec<String>>, RustError> {
    let projects = ProjectManagement::start_no_migration(io.inner()).await?;
    if let Some(project) = projects.find_project(project_path.as_ref())? {
        Ok(project
            .custom_unity_args()
            .map(|x| x.iter().map(ToOwned::to_owned).collect()))
    } else {
        Ok(None)
    }
}

#[tauri::command]
#[specta::specta]
pub async fn project_set_custom_unity_args(
    io: State<'_, DefaultEnvironmentIo>,
    project_path: String,
    args: Option<Vec<String>>,
) -> Result<bool, RustError> {
    let mut projects = ProjectManagement::start_no_migration(io.inner()).await?;
    Ok(projects
        .set_custom_unity_args(&project_path, args.as_deref())
        .await?)
}

#[tauri::command]
#[specta::specta]
pub async fn project_get_unity_path(
    io: State<'_, DefaultEnvironmentIo>,
    project_path: String,
) -> Result<Option<String>, RustError> {
    let projects = ProjectManagement::start_no_migration(io.inner()).await?;
    if let Some(project) = projects.find_project(project_path.as_ref())? {
        Ok(project.unity_path().map(ToOwned::to_owned))
    } else {
        Ok(None)
    }
}

#[tauri::command]
#[specta::specta]
pub async fn project_set_unity_path(
    io: State<'_, DefaultEnvironmentIo>,
    project_path: String,
    unity_path: Option<String>,
) -> Result<bool, RustError> {
    let mut projects = ProjectManagement::start_no_migration(io.inner()).await?;
    Ok(projects
        .set_unity_path(&project_path, unity_path.as_deref())
        .await?)
}

#[tauri::command]
#[specta::specta]
pub async fn project_clear_display_name(
    io: State<'_, DefaultEnvironmentIo>,
    project_path: String,
) -> Result<bool, RustError> {
    let mut projects = ProjectManagement::start_no_migration(io.inner()).await?;
    let success = projects.set_display_name(&project_path, None).await?;
    if success {
        let project_name_file =
            Path::new(project_path.as_str()).join("UserSettings/ProjectName.txt");
        io.remove_file(&project_name_file).await?;
    }
    Ok(success)
}

#[tauri::command]
#[specta::specta]
pub async fn project_set_display_name(
    io: State<'_, DefaultEnvironmentIo>,
    project_path: String,
    display_name: String,
) -> Result<bool, RustError> {
    let mut projects = ProjectManagement::start_no_migration(io.inner()).await?;
    let success = projects
        .set_display_name(&project_path, Some(&display_name))
        .await?;
    if success {
        let project_name_file =
            Path::new(project_path.as_str()).join("UserSettings/ProjectName.txt");

        if let Some(parent) = project_name_file.parent() {
            io.create_dir_all(parent).await?;
        }
        io.write(&project_name_file, display_name.as_bytes())
            .await?;
    }
    Ok(success)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn read_lines(output: &[u8]) -> Vec<String> {
        let mut lines = Vec::new();
        read_unity_output_lines(output, |line| lines.push(line.to_string())).await;
        lines
    }

    #[tokio::test]
    async fn unity_output_lines() {
        assert_eq!(
            read_lines(b"lf\ncrlf\r\n\nno newline at end").await,
            ["lf", "crlf", "", "no newline at end"]
        );
        assert_eq!(read_lines(b"").await, [] as [&str; 0]);
    }

    #[tokio::test]
    async fn unity_output_non_utf8_line_does_not_stop_reading() {
        // "日本語" in UTF-8, in CP932 (as child processes of Unity write), and in UTF-8 again
        let output =
            b"utf8 \xE6\x97\xA5\xE6\x9C\xAC\xE8\xAA\x9E\r\ncp932 \x93\xFA\x96\x7B\x8C\xEA\r\nafter \xE6\x97\xA5\r\n";
        assert_eq!(
            read_lines(output).await,
            [
                "utf8 \u{65E5}\u{672C}\u{8A9E}",
                "cp932 \u{FFFD}\u{FFFD}\u{FFFD}{\u{FFFD}\u{FFFD}",
                "after \u{65E5}",
            ]
        );
    }

    #[test]
    fn escape_non_utf8_line_escapes_only_invalid_bytes_and_backslash() {
        // CP932 bytes, a backslash, and valid UTF-8 "日"
        assert_eq!(
            escape_non_utf8_line(b"cp932 \x93\xFA\x96\x7B\x8C\xEA C:\\dir \xE6\x97\xA5"),
            r"cp932 \x93\xfa\x96{\x8c\xea C:\\dir 日"
        );
        // truncated UTF-8 sequence at the end of the line
        assert_eq!(escape_non_utf8_line(b"\xE6\x97"), r"\xe6\x97");
    }
}
