/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use crate::commands::prelude::*;
use std::cmp::Reverse;

use crate::commands::async_command::{AsyncCallResult, AsyncCommandContext, With, async_command};
use crate::templates;
use crate::templates::{CreateProjectErr, ProjectTemplateInfo};
use crate::utils::{
    FileSystemTree, collect_notable_project_files_tree, default_project_path, trash_delete,
};
use futures::future::{join_all, try_join_all};
use futures::prelude::*;
use itertools::Itertools;
use log::{error, info};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::atomic::AtomicUsize;
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager, State, Window};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::Semaphore;
use vrc_get_vpm::ProjectType;
use vrc_get_vpm::environment::{
    InvalidRealProjectInformation, PackageInstaller, ProjectListMismatch, ProjectManagement,
    RealProjectInformation, UserProject, ValidRealProjectInformation, VccDatabaseConnection,
};
use vrc_get_vpm::io::{DefaultEnvironmentIo, DefaultProjectIo};
use vrc_get_vpm::version::UnityVersion;

#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct TauriProject {
    // projet information
    name: String,
    path: String,
    project_type: TauriProjectType,
    unity: String,
    unity_revision: Option<String>,
    last_modified: i64,
    created_at: i64,
    display_name: Option<String>,
    favorite: bool,
    is_exists: bool,
    is_valid: bool,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct TauriUpdatedRealProjectInfo {
    // project information
    path: String,
    is_valid: bool,
    project_type: TauriProjectType,
    unity: String,
    unity_revision: Option<String>,
    display_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
enum TauriProjectType {
    Unknown,
    LegacySdk2,
    LegacyWorlds,
    LegacyAvatars,
    UpmWorlds,
    UpmAvatars,
    UpmStarter,
    Worlds,
    Avatars,
    VpmStarter,
}

impl From<ProjectType> for TauriProjectType {
    fn from(value: ProjectType) -> Self {
        match value {
            ProjectType::Unknown => Self::Unknown,
            ProjectType::LegacySdk2 => Self::LegacySdk2,
            ProjectType::LegacyWorlds => Self::LegacyWorlds,
            ProjectType::LegacyAvatars => Self::LegacyAvatars,
            ProjectType::UpmWorlds => Self::UpmWorlds,
            ProjectType::UpmAvatars => Self::UpmAvatars,
            ProjectType::UpmStarter => Self::UpmStarter,
            ProjectType::Worlds => Self::Worlds,
            ProjectType::Avatars => Self::Avatars,
            ProjectType::VpmStarter => Self::VpmStarter,
        }
    }
}

impl TauriProject {
    fn new(project: &UserProject) -> Self {
        let is_exists = std::fs::metadata(project.path())
            .map(|x| x.is_dir())
            .unwrap_or(false);
        Self {
            name: project.name().to_string(),
            path: project.path().to_string(),
            project_type: project.project_type().into(),
            unity: project
                .unity_version()
                .map(|v| v.to_string())
                .unwrap_or_else(|| "unknown".into()),
            unity_revision: project.unity_revision().map(|x| x.to_string()),
            last_modified: project.last_modified().as_unix_milliseconds(),
            created_at: project.crated_at().as_unix_milliseconds(),
            display_name: project.display_name().map(|x| x.to_string()),
            favorite: project.favorite(),
            is_exists,
            is_valid: project.is_valid_project(),
        }
    }
}

impl TauriUpdatedRealProjectInfo {
    fn new(project: &ValidRealProjectInformation) -> Self {
        Self {
            path: project.path().into(),
            is_valid: true,
            project_type: project.project_type().into(),
            unity: project.unity_version().to_string(),
            unity_revision: project.unity_revision().map(Into::into),
            display_name: project.display_name().map(Into::into),
        }
    }

    fn new_invalid(path: String) -> Self {
        Self {
            path,
            is_valid: false,
            project_type: TauriProjectType::Unknown,
            unity: String::new(),
            unity_revision: None,
            display_name: None,
        }
    }
}

fn sync_with_real_project_background(projects: &[UserProject], app: &AppHandle) {
    static LAST_UPDATE: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    // update after one minutes.
    let mut lock = LAST_UPDATE.lock().unwrap_or_else(|mut e| {
        **e.get_mut() = None;
        e.into_inner()
    });
    if lock
        .map(|x| x.elapsed() > std::time::Duration::from_secs(60))
        .unwrap_or(true)
    {
        *lock = Some(Instant::now());
        // start update thread
        log::info!("starting sync with real project...");
        tauri::async_runtime::spawn(sync_with_real_project(
            projects.iter().map(|x| x.path().to_string()).collect(),
            app.clone(),
        ));
    } else {
        log::info!("skipped sync with real project since last update was less than 1 minute ago");
    }

    async fn sync_with_real_project(projects: Vec<String>, app: AppHandle) {
        app.emit("projects-update-in-progress", true).ok();

        tokio::time::sleep(std::time::Duration::from_secs(1)).await;

        info!(
            "loading real project information of {} projects",
            projects.len()
        );

        let io = app.state::<DefaultEnvironmentIo>();

        let real_projects = join_all(projects.into_iter().map(async |project| {
            let real_project = match ValidRealProjectInformation::load_from_fs(&io, project.to_owned()).await {
                Ok(Some(project)) => {
                    app.emit(
                        "projects-updated",
                        TauriUpdatedRealProjectInfo::new(&project),
                    )
                    .ok();
                    RealProjectInformation::Valid(project)
                }
                Ok(None) => {
                    app.emit(
                        "projects-updated",
                        TauriUpdatedRealProjectInfo::new_invalid(project.clone()),
                    )
                    .ok();
                    RealProjectInformation::Invalid(InvalidRealProjectInformation::new(project))
                }
                Err(err) => {
                    app.emit(
                        "projects-updated",
                        TauriUpdatedRealProjectInfo::new_invalid(project.clone()),
                    )
                    .ok();
                    error!(gui_toast = false; "Error updating project information of {project}: {err}");
                    RealProjectInformation::Invalid(InvalidRealProjectInformation::new(project))
                }
            };

            let mut projects = match ProjectManagement::start_no_migration(io.inner()).await {
                Ok(connection) => connection,
                Err(e) => {
                    error!("Error opening database: {e}");
                    return;
                }
            };
            match projects
                .sync_with_real_projects_information(real_project)
                .await
            {
                Ok(()) => {}
                Err(e) => {
                    error!("Error updating database: {e}");
                }
            }
        }))
        .await;
        app.emit("projects-update-in-progress", false).ok();

        info!(
            "updating database real project information of {} projects",
            real_projects.len()
        );

        info!("updated database based on real project information");
    }
}

#[derive(Serialize, specta::Type)]
pub struct TauriProjects {
    projects: Vec<TauriProject>,
    only_in_vcc: Vec<TauriPartialProject>,
    only_in_vrc_get: Vec<TauriPartialProject>,
}

#[derive(Serialize, specta::Type)]
pub struct TauriPartialProject {
    path: String,
}

#[tauri::command]
#[specta::specta]
pub async fn environment_projects(
    settings: State<'_, SettingsState>,
    io: State<'_, DefaultEnvironmentIo>,
    app: AppHandle,
) -> Result<TauriProjects, RustError> {
    let settings_mut = settings.extern_mutation().await;
    let management = ProjectManagement::start(io.inner()).await?;
    settings_mut.finish();

    info!("fetching projects");

    let projects = management.get_projects();

    sync_with_real_project_background(&projects, &app);

    let projects = projects.iter().map(TauriProject::new).collect::<Vec<_>>();
    let mut only_in_vcc = vec![];
    let mut only_in_vrc_get = vec![];

    for mismatch in management.find_project_list_mismatch().await? {
        match mismatch {
            ProjectListMismatch::OnlyInVcc { path } => {
                only_in_vcc.push(TauriPartialProject { path });
            }
            ProjectListMismatch::OnlyInVrcGet { path } => {
                only_in_vrc_get.push(TauriPartialProject { path });
            }
        }
    }

    Ok(TauriProjects {
        projects,
        only_in_vcc,
        only_in_vrc_get,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn environment_fix_project_list_mismatch(
    settings: State<'_, SettingsState>,
    io: State<'_, DefaultEnvironmentIo>,
    paths_to_restore_projects_from_litedb: Vec<String>,
    paths_to_restore_projects_from_sqlite: Vec<String>,
    paths_to_remove_projects_from_litedb: Vec<String>,
    paths_to_remove_projects_from_sqlite: Vec<String>,
) -> Result<(), RustError> {
    let settings_mut = settings.extern_mutation().await;
    let mut management = ProjectManagement::start(io.inner()).await?;
    management
        .fix_project_list_mismatch(
            &paths_to_restore_projects_from_litedb
                .iter()
                .map(|x| x.as_str())
                .collect::<Vec<_>>(),
            &paths_to_restore_projects_from_sqlite
                .iter()
                .map(|x| x.as_str())
                .collect::<Vec<_>>(),
            &paths_to_remove_projects_from_litedb
                .iter()
                .map(|x| x.as_str())
                .collect::<Vec<_>>(),
            &paths_to_remove_projects_from_sqlite
                .iter()
                .map(|x| x.as_str())
                .collect::<Vec<_>>(),
        )
        .await?;
    settings_mut.finish();
    Ok(())
}

#[derive(Serialize, specta::Type)]
pub enum TauriAddProjectWithPickerResult {
    NoFolderSelected,
    InvalidSelection,
    AlreadyAdded,
    Successful,
}

#[tauri::command]
#[specta::specta]
pub async fn environment_add_project_with_picker(
    settings: State<'_, SettingsState>,
    io: State<'_, DefaultEnvironmentIo>,
    window: Window,
) -> Result<TauriAddProjectWithPickerResult, RustError> {
    let Some(project_paths) = window
        .dialog()
        .file()
        .set_parent(&window)
        .blocking_pick_folders()
    else {
        return Ok(TauriAddProjectWithPickerResult::NoFolderSelected);
    };

    let Ok(project_paths) = project_paths
        .into_iter()
        .map(|x| x.into_path_buf().map_err(|_| ()))
        .map_ok(|x| x.into_os_string().into_string().map_err(|_| ()))
        .flatten_ok()
        .collect::<Result<Vec<_>, ()>>()
    else {
        return Ok(TauriAddProjectWithPickerResult::InvalidSelection);
    };

    let unity_projects = match try_join_all(
        project_paths
            .into_iter()
            .map(|path| UnityProject::load(DefaultProjectIo::new(PathBuf::from(path).into()))),
    )
    .await
    {
        Ok(unity_projects) => unity_projects,
        Err(e) => {
            error!(gui_toast = false; "Error loading project: {e}");
            return Ok(TauriAddProjectWithPickerResult::InvalidSelection);
        }
    };

    {
        let settings_mut = settings.extern_mutation().await;
        let mut projects = ProjectManagement::start(io.inner()).await?;

        if unity_projects.iter().any(|p| {
            projects
                .find_project(p.project_dir().to_str().unwrap())
                .is_ok_and(|x| x.is_some())
        }) {
            return Ok(TauriAddProjectWithPickerResult::AlreadyAdded);
        }
        projects.add_projects(&unity_projects).await?;
        settings_mut.finish();
    }

    Ok(TauriAddProjectWithPickerResult::Successful)
}

#[derive(Serialize, specta::Type)]
#[serde(tag = "type")]
pub enum TauriRemoveProjectResult {
    Successful,
    // Moving the project directory to the trash failed. The project is kept in the project list.
    DirectoryRemovalFailed { message: String },
}

#[tauri::command]
#[specta::specta]
pub async fn environment_remove_project_by_path(
    settings: State<'_, SettingsState>,
    io: State<'_, DefaultEnvironmentIo>,
    project_path: String,
    directory: bool,
) -> Result<TauriRemoveProjectResult, RustError> {
    if directory {
        let project = {
            let settings_mut = settings.extern_mutation().await;
            let projects = ProjectManagement::start(io.inner()).await?;
            let Some(project) = projects.find_project(&project_path)? else {
                return Err(RustError::unrecoverable_str("project not found"));
            };
            settings_mut.finish();
            project
        };

        let path = project.path();
        info!("removing project directory: {path}");

        if let Err(err) = trash_delete(PathBuf::from(path)).await {
            error!(gui_toast = false; "failed to remove project directory: {err}");
            return Ok(TauriRemoveProjectResult::DirectoryRemovalFailed {
                message: err.to_string(),
            });
        }
        info!("removed project directory: {path}");

        let settings_mut = settings.extern_mutation().await;
        let mut projects = ProjectManagement::start(io.inner()).await?;
        let Some(project) = projects.find_project(&project_path)? else {
            // if project is removed while trashing, ignore
            return Ok(TauriRemoveProjectResult::Successful);
        };
        projects
            .remove_projects(std::slice::from_ref(&project))
            .await?;
        settings_mut.finish();

        Ok(TauriRemoveProjectResult::Successful)
    } else {
        let settings_mut = settings.extern_mutation().await;
        let mut projects = ProjectManagement::start(io.inner()).await?;
        let Some(project) = projects.find_project(&project_path)? else {
            return Err(RustError::unrecoverable_str("project not found"));
        };

        projects
            .remove_projects(std::slice::from_ref(&project))
            .await?;
        settings_mut.finish();

        Ok(TauriRemoveProjectResult::Successful)
    }
}

#[derive(Serialize, specta::Type, Clone)]
pub struct TauriCopyProjectProgress {
    total: usize,
    proceed: usize,
    last_proceed: String,
}

#[tauri::command]
#[specta::specta]
pub async fn environment_copy_project_for_migration(
    window: Window,
    channel: String,
    source_path: String,
) -> Result<AsyncCallResult<TauriCopyProjectProgress, String>, RustError> {
    async fn create_folder(source_path: PathBuf) -> Option<PathBuf> {
        let folder = source_path.parent().unwrap();
        let name = source_path.file_name().unwrap();

        let name = name.to_str().unwrap();
        // first, try `-Migrated`
        let new_path = folder.join(format!("{name}-Migrated"));
        if let Ok(()) = tokio::fs::create_dir(&new_path).await {
            return Some(new_path);
        }

        for i in 1..100 {
            let new_path = folder.join(format!("{name}-Migrated-{i}"));
            if let Ok(()) = tokio::fs::create_dir(&new_path).await {
                return Some(new_path);
            }
        }

        None
    }

    copy_project(window, channel, source_path, create_folder).await
}

#[tauri::command]
#[specta::specta]
pub async fn environment_copy_project(
    window: Window,
    channel: String,
    source_path: String,
    new_path: String,
) -> Result<AsyncCallResult<TauriCopyProjectProgress, String>, RustError> {
    copy_project(window, channel, source_path, async move |_| {
        if let Ok(()) = tokio::fs::create_dir(&new_path).await {
            Some(PathBuf::from(new_path))
        } else {
            None
        }
    })
    .await
}

pub async fn copy_project<F, Fut>(
    window: Window,
    channel: String,
    source_path: String,
    create_folder: F,
) -> Result<AsyncCallResult<TauriCopyProjectProgress, String>, RustError>
where
    F: FnOnce(PathBuf) -> Fut + Send + Sync,
    Fut: Future<Output = Option<PathBuf>> + Send + Sync,
{
    async_command(channel, window, async {
        let source_path_str = source_path;
        let source_path = Path::new(&source_path_str);

        let Some(new_path) = create_folder(source_path.into()).await else {
            return Err(RustError::unrecoverable_str(
                "failed to create a new folder for migration",
            ));
        };
        let new_path_str = new_path.into_os_string().into_string().unwrap();

        With::<TauriCopyProjectProgress>::continue_async(move |ctx| async move {
            let source_path = Path::new(&source_path_str);
            let new_path = Path::new(&new_path_str);

            info!("copying project for migration: {source_path_str} -> {new_path_str}");

            let file_tree =
                collect_notable_project_files_tree(PathBuf::from(source_path), false, false)
                    .await?;
            let total_files = file_tree.count_all();

            info!("collecting files for copy finished, total files: {total_files}");

            struct CopyFileContext<'a> {
                proceed: AtomicUsize,
                total_files: usize,
                new_path: &'a Path,
                semaphore: Semaphore,
                ctx: &'a AsyncCommandContext<TauriCopyProjectProgress>,
            }

            impl CopyFileContext<'_> {
                fn on_finish(&self, entry: &FileSystemTree) {
                    let proceed = self
                        .proceed
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let last_proceed = entry.relative_path().to_string();

                    self.ctx
                        .emit(TauriCopyProjectProgress {
                            total: self.total_files,
                            proceed: proceed + 1,
                            last_proceed,
                        })
                        .ok();
                }

                async fn process(&self, entry: &FileSystemTree) -> io::Result<()> {
                    let new_entry = self.new_path.join(entry.relative_path());

                    if entry.is_dir() {
                        let permission = self.semaphore.acquire().await.unwrap();
                        if let Err(e) = tokio::fs::create_dir(&new_entry).await
                            && e.kind() != io::ErrorKind::AlreadyExists
                        {
                            return Err(e);
                        }
                        drop(permission);

                        try_join_all(entry.iter().map(|x| self.process(x))).await?;
                    } else {
                        let permission = self.semaphore.acquire().await.unwrap();
                        tokio::fs::copy(entry.absolute_path(), new_entry).await?;
                        drop(permission);

                        self.on_finish(entry);
                    }

                    Ok(())
                }
            }

            let parallelism = std::thread::available_parallelism()
                .map(|x| x.get() * 2)
                .unwrap_or(4);

            info!("Copying project with parallelism: {parallelism}");

            CopyFileContext {
                proceed: AtomicUsize::new(0),
                total_files,
                new_path,
                semaphore: Semaphore::new(parallelism),
                ctx: &ctx,
            }
            .process(&file_tree)
            .await?;

            info!("copied project for migration. adding to project list");

            let unity_project = load_project(new_path_str.clone()).await?;

            let settings = ctx.state::<SettingsState>();
            let io = ctx.state::<DefaultEnvironmentIo>();
            let settings_mut = settings.extern_mutation().await;
            let mut projects = ProjectManagement::start(io.inner()).await?;
            projects
                .add_projects(std::slice::from_ref(&unity_project))
                .await?;
            settings_mut.finish();

            Ok(new_path_str)
        })
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn environment_set_favorite_project(
    io: State<'_, DefaultEnvironmentIo>,
    project_path: String,
    favorite: bool,
) -> Result<(), RustError> {
    let mut projects = ProjectManagement::start_no_migration(io.inner()).await?;
    if !projects.set_favorite(&project_path, favorite).await? {
        return Err(RustError::unrecoverable_str("project not found"));
    };
    Ok(())
}

#[derive(Serialize, Deserialize, specta::Type)]
pub struct TauriProjectTemplateInfo {
    pub display_name: String,
    pub id: String,
    pub unity_versions: Vec<String>,
    pub update_date: Option<String>,
    pub has_unitypackage: bool,
    pub source_path: Option<String>,
    pub available: bool,
}

impl From<&ProjectTemplateInfo> for TauriProjectTemplateInfo {
    fn from(info: &ProjectTemplateInfo) -> Self {
        Self {
            display_name: info.display_name.clone(),
            id: info.id.clone(),
            unity_versions: info
                .unity_versions
                .iter()
                .sorted_by_key(|&&x| Reverse(x))
                .map(|x| x.to_string())
                .unique()
                .collect(),
            update_date: info.update_date.map(|x| x.to_string()),
            has_unitypackage: info
                .alcom_template
                .as_ref()
                .map(|x| !x.unity_packages.is_empty())
                .unwrap_or(false),
            source_path: info
                .source_path
                .as_ref()
                .map(|x| x.to_string_lossy().into_owned()),
            available: info.available,
        }
    }
}

#[derive(Serialize, specta::Type)]
pub struct TauriProjectCreationInformation {
    templates: Vec<TauriProjectTemplateInfo>,
    recent_project_locations: Vec<String>,
    favorite_templates: Vec<String>,
    last_used_template: Option<String>,
    templates_version: u32,
    default_path: String,
}

#[tauri::command]
#[specta::specta]
pub async fn environment_project_creation_information(
    settings: State<'_, SettingsState>,
    templates: State<'_, TemplatesState>,
    config: State<'_, GuiConfigState>,
    io: State<'_, DefaultEnvironmentIo>,
) -> Result<TauriProjectCreationInformation, RustError> {
    let unity_paths = {
        let connection = VccDatabaseConnection::connect(io.inner()).await?;

        connection
            .get_unity_installations()
            .iter()
            .filter_map(|unity| unity.version())
            .collect::<Vec<_>>()
    };

    let recent_project_locations = config.get().recent_project_locations.clone();
    let last_used_template = config.get().last_used_template.clone();
    let favorite_templates = config.get().favorite_templates.clone();

    let templates = templates.save(templates::load_resolve_all_templates(&io, &unity_paths).await?);

    let mut settings = settings.load_mut(io.inner()).await?;
    let default_path = default_project_path(&mut settings).to_string();
    settings.maybe_save().await?;

    Ok(TauriProjectCreationInformation {
        templates: templates.iter().map(Into::into).collect(),
        recent_project_locations,
        templates_version: templates.version(),
        default_path,
        last_used_template,
        favorite_templates,
    })
}

#[derive(Serialize, specta::Type)]
pub enum TauriProjectDirCheckResult {
    // path related
    InvalidNameForFolderName,
    MayCompatibilityProblem,
    WideChar,

    AlreadyExists,
    Ok,
}

static WINDOWS_RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM0", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
    "COM8", "COM9", "LPT0", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

static WINDOWS_RESERVED_CHARS: &[char] = &['/', '\\', '<', '>', ':', '"', '|', '?', '*'];

#[tauri::command]
#[specta::specta]
pub async fn environment_check_project_name(
    base_path: String,
    project_name: String,
) -> Result<TauriProjectDirCheckResult, RustError> {
    let project_name = project_name.trim();
    let project_name_upper = project_name.to_ascii_uppercase();

    if project_name.is_empty()
        || project_name.len() > 255
        || WINDOWS_RESERVED_NAMES.contains(&project_name_upper.as_str())
        || project_name.contains(WINDOWS_RESERVED_CHARS)
    {
        return Ok(TauriProjectDirCheckResult::InvalidNameForFolderName);
    }

    let path = Path::new(&base_path).join(project_name);
    if path.exists() {
        return Ok(TauriProjectDirCheckResult::AlreadyExists);
    }

    if cfg!(target_os = "windows") {
        if project_name.contains('%') {
            return Ok(TauriProjectDirCheckResult::MayCompatibilityProblem);
        }

        if project_name.chars().any(|c| c as u32 > 0x7F) {
            return Ok(TauriProjectDirCheckResult::WideChar);
        }
    }

    Ok(TauriProjectDirCheckResult::Ok)
}

#[derive(Serialize, specta::Type)]
#[serde(tag = "type")]
pub enum TauriCreateProjectResult {
    Successful,
    MissingUnityPackages { paths: Vec<String> },
}

#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub async fn environment_create_project(
    app_handle: AppHandle,
    base_path: String,
    project_name: String,
    template_id: String,
    template_version: u32,
    unity_version: String,
) -> Result<TauriCreateProjectResult, RustError> {
    let packages_state: State<'_, PackagesState> = app_handle.state();
    let settings: State<'_, SettingsState> = app_handle.state();
    let config: State<'_, GuiConfigState> = app_handle.state();
    let templates: State<'_, TemplatesState> = app_handle.state();
    let io: State<'_, DefaultEnvironmentIo> = app_handle.state();
    let http: State<'_, reqwest::Client> = app_handle.state();

    let templates = templates
        .get_versioned(template_version)
        .ok_or_else(|| RustError::unrecoverable_str("Templates info version mismatch (bug)"))?;

    let unity_version = UnityVersion::parse(&unity_version)
        .ok_or_else(|| RustError::unrecoverable_str("Bad Unity Version (unparsable)"))?;

    let base_path = Path::new(&base_path);
    let base_path = {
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
    let path = base_path.join(&project_name);

    // update recent locations and last template
    {
        let mut config = config.load_mut().await?;
        let base_path_str = base_path.as_os_str().to_str().unwrap();
        if let Some(path_index) = config
            .recent_project_locations
            .iter()
            .position(|x| x == base_path_str)
        {
            let base_path = config.recent_project_locations.remove(path_index);
            config.recent_project_locations.push(base_path);
        } else {
            let to_remove = config.recent_project_locations.len().saturating_sub(8 - 1);
            config.recent_project_locations.drain(0..to_remove);
            config
                .recent_project_locations
                .push(base_path_str.to_string());
        }
        config.last_used_template = Some(template_id.clone());
        config.save().await?;
    }

    // we split creating folder into two phases
    // because we want to fail if the project folder already exists.

    // create parent directory if not exists (unlikely to happen)
    super::super::create_dir_all_with_err(base_path).await?;

    // create project directory
    match tokio::fs::create_dir(&path).await {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            return Err(RustError::unrecoverable_str(format!(
                "project folder already exists: {}",
                path.display()
            )));
        }
        Err(e) => {
            return Err(e.into());
        }
    }

    let mut unity_project = match templates::create_project(
        &io,
        &templates,
        &template_id,
        &path,
        &project_name,
        unity_version,
    )
    .await
    {
        Ok(unity_project) => unity_project,
        Err(e) => {
            // remove_dir only succeeds if nothing has been written yet
            tokio::fs::remove_dir(&path).await.ok();
            return match e {
                CreateProjectErr::MissingUnityPackages(paths) => {
                    let paths: Vec<_> = paths.iter().map(|p| p.display().to_string()).collect();
                    error!(gui_toast = false; "unitypackage files not found: {}", paths.join(", "));
                    Ok(TauriCreateProjectResult::MissingUnityPackages { paths })
                }
                e => Err(RustError::unrecoverable(e)),
            };
        }
    };

    let packages = packages_state
        .load_fully(&settings, io.inner(), http.inner(), &config)
        .await?;

    // add the project to listing
    let settings_mut = settings.extern_mutation().await;
    let mut projects = ProjectManagement::start(io.inner()).await?;
    projects
        .add_projects(std::slice::from_ref(&unity_project))
        .await?;
    settings_mut.finish();

    {
        let installer = PackageInstaller::new(io.inner(), Some(http.inner()));

        // finally, resolve the project folder
        let request = unity_project.resolve_request(packages.collection()).await?;
        unity_project
            .apply_pending_changes(&installer, request)
            .await?;
    }
    Ok(TauriCreateProjectResult::Successful)
}
