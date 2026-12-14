/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use std::ffi::OsStr;
use std::io;
use std::path::Path;

use crate::commands::DEFAULT_UNITY_ARGUMENTS;
use crate::commands::prelude::*;
use crate::config::{Libxml2MissingAction, UnityHubAccessMethod};
use crate::utils::{default_project_path, find_existing_parent_dir_or_home, project_backup_path};
use indexmap::IndexMap;
use log::info;
use serde::{Deserialize, Serialize};
use tauri::async_runtime::spawn;
use tauri::{AppHandle, State, Window};
use tauri_plugin_dialog::DialogExt;
use vrc_get_vpm::environment::{
    SyncWithLitedbMode, VccDatabaseConnection, find_unity_cli, find_unity_hub,
};
use vrc_get_vpm::io::DefaultEnvironmentIo;
use vrc_get_vpm::{
    VRCHAT_RECOMMENDED_2022_UNITY, VRCHAT_RECOMMENDED_2022_UNITY_HUB_LINK,
    VRCHAT_RECOMMENDED_6000_0_UNITY, VRCHAT_RECOMMENDED_6000_0_UNITY_HUB_LINK,
};

#[derive(Serialize, specta::Type)]
pub struct TauriUnityVersions {
    unity_paths: Vec<(String, String, bool)>,
    recommended_version: String,
    install_recommended_version_link: String,
    recommended_6000_0_version: String,
    install_recommended_6000_0_version_link: String,
}

#[tauri::command]
#[specta::specta]
pub async fn environment_unity_versions(
    io: State<'_, DefaultEnvironmentIo>,
) -> Result<TauriUnityVersions, RustError> {
    let connection = VccDatabaseConnection::connect(io.inner()).await?;

    let unity_paths = connection
        .get_unity_installations()
        .iter()
        .filter_map(|unity| {
            Some((
                unity.path()?.to_string(),
                unity.version()?.to_string(),
                unity.loaded_from_hub(),
            ))
        })
        .collect();

    Ok(TauriUnityVersions {
        unity_paths,
        recommended_version: VRCHAT_RECOMMENDED_2022_UNITY.to_string(),
        install_recommended_version_link: VRCHAT_RECOMMENDED_2022_UNITY_HUB_LINK.to_string(),
        recommended_6000_0_version: VRCHAT_RECOMMENDED_6000_0_UNITY.to_string(),
        install_recommended_6000_0_version_link: VRCHAT_RECOMMENDED_6000_0_UNITY_HUB_LINK
            .to_string(),
    })
}

#[derive(Serialize, specta::Type)]
pub struct TauriEnvironmentSettings {
    default_project_path: String,
    project_backup_path: String,
    unity_hub: String,
    unity_cli: Option<String>,
    unity_paths: Vec<(String, String, bool)>,
    show_prerelease_packages: bool,
    use_official_repository: bool,
    use_curated_repository: bool,
    backup_format: String,
    release_channel: String,
    use_alcom_for_vcc_protocol: bool,
    default_unity_arguments: Option<Vec<String>>,
    unity_environment_variables: IndexMap<String, String>,
    gui_animation: bool,
    gui_compact: bool,
    unity_hub_access_method: UnityHubAccessMethod,
    exclude_vpm_packages_from_backup: bool,
    project_list_sync_mode: TauriSyncWithLitedbMode,
    libxml2_missing_action: Libxml2MissingAction,
    libxml2_bundled_available: bool,
}

#[derive(Debug, Copy, Clone, Serialize, Deserialize, specta::Type)]
pub enum TauriSyncWithLitedbMode {
    ProjectsUnion,
    AskForUser,
    TrustLitedb,
}

impl From<SyncWithLitedbMode> for TauriSyncWithLitedbMode {
    fn from(mode: SyncWithLitedbMode) -> Self {
        match mode {
            SyncWithLitedbMode::ProjectsUnion => TauriSyncWithLitedbMode::ProjectsUnion,
            SyncWithLitedbMode::AskForUser => TauriSyncWithLitedbMode::AskForUser,
            SyncWithLitedbMode::TrustLitedb => TauriSyncWithLitedbMode::TrustLitedb,
        }
    }
}

impl From<TauriSyncWithLitedbMode> for SyncWithLitedbMode {
    fn from(mode: TauriSyncWithLitedbMode) -> Self {
        match mode {
            TauriSyncWithLitedbMode::ProjectsUnion => SyncWithLitedbMode::ProjectsUnion,
            TauriSyncWithLitedbMode::AskForUser => SyncWithLitedbMode::AskForUser,
            TauriSyncWithLitedbMode::TrustLitedb => SyncWithLitedbMode::TrustLitedb,
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn environment_get_settings(
    settings: State<'_, SettingsState>,
    config: State<'_, GuiConfigState>,
    io: State<'_, DefaultEnvironmentIo>,
) -> Result<TauriEnvironmentSettings, RustError> {
    let backup_format;
    let release_channel;
    let use_alcom_for_vcc_protocol;
    let default_unity_arguments;
    let unity_environment_variables;
    let unity_paths;
    let unity_hub;
    let default_project_path;
    let project_backup_path;
    let show_prerelease_packages;
    let use_official_repository;
    let use_curated_repository;
    let gui_animation;
    let gui_compact;
    let unity_hub_access_method;
    let exclude_vpm_packages_from_backup;
    let libxml2_missing_action;
    let project_list_sync_mode;

    {
        let config = config.get();
        backup_format = config.backup_format.to_string();
        release_channel = config.release_channel.to_string();
        use_alcom_for_vcc_protocol = config.use_alcom_for_vcc_protocol;
        default_unity_arguments = config.default_unity_arguments.clone();
        unity_environment_variables = config.unity_environment_variables.clone();
        gui_animation = config.gui_animation;
        gui_compact = config.gui_compact;
        unity_hub_access_method = config.unity_hub_access_method;
        exclude_vpm_packages_from_backup = config.exclude_vpm_packages_from_backup;
        libxml2_missing_action = config.libxml2_missing_action;
    }

    {
        let connection = VccDatabaseConnection::connect(io.inner()).await?;

        unity_paths = connection
            .get_unity_installations()
            .into_iter()
            .filter_map(|unity| {
                Some((
                    unity.path()?.to_string(),
                    unity.version()?.to_string(),
                    unity.loaded_from_hub(),
                ))
            })
            .collect();
    }

    {
        let mut settings = settings.load_mut(io.inner()).await?;

        find_unity_hub(&mut settings, io.inner()).await?;
        unity_hub = settings.unity_hub_path().to_string();
        default_project_path = crate::utils::default_project_path(&mut settings).to_string();
        project_backup_path = crate::utils::project_backup_path(&mut settings).to_string();
        show_prerelease_packages = settings.show_prerelease_packages();
        project_list_sync_mode = settings.project_list_sync_mode().into();
        use_official_repository = !settings.ignore_official_repository();
        use_curated_repository = !settings.ignore_curated_repository();

        settings.save().await?;
    }

    let unity_cli = find_unity_cli(io.inner()).await?;

    Ok(TauriEnvironmentSettings {
        default_project_path,
        project_backup_path,
        unity_hub,
        unity_cli,
        unity_paths,
        show_prerelease_packages,
        use_official_repository,
        use_curated_repository,
        backup_format,
        release_channel,
        use_alcom_for_vcc_protocol,
        default_unity_arguments,
        unity_environment_variables,
        gui_animation,
        gui_compact,
        unity_hub_access_method,
        exclude_vpm_packages_from_backup,
        project_list_sync_mode,
        libxml2_missing_action,
        libxml2_bundled_available: crate::unity_dependency::libxml2::bundled_available(),
    })
}

#[derive(Serialize, specta::Type)]
#[serde(tag = "type")]
pub enum TauriPickUnityHubResult {
    NoFolderSelected,
    InvalidSelection,
    Successful,
}

#[tauri::command]
#[specta::specta]
pub async fn environment_pick_unity_hub(
    settings: State<'_, SettingsState>,
    io: State<'_, DefaultEnvironmentIo>,
    window: Window,
) -> Result<TauriPickUnityHubResult, RustError> {
    let Some(mut path) = ({
        let settings = settings.load(io.inner()).await?;
        let mut unity_hub = Path::new(settings.unity_hub_path());

        if cfg!(target_os = "macos") {
            // for macos, select .app file instead of the executable binary inside it
            if unity_hub.ends_with("Contents/MacOS/Unity Hub") {
                unity_hub = unity_hub
                    .parent()
                    .unwrap()
                    .parent()
                    .unwrap()
                    .parent()
                    .unwrap();
            }
        }

        let mut builder = window.dialog().file().set_parent(&window);

        if unity_hub.parent().is_some() {
            builder = builder
                .set_directory(unity_hub.parent().unwrap())
                .set_file_name(unity_hub.file_name().unwrap().to_string_lossy());
        }

        if cfg!(target_os = "macos") {
            builder = builder.add_filter("Application", &["app"]);
        } else if cfg!(target_os = "windows") {
            builder = builder.add_filter("Executable", &["exe"]);
        } else if cfg!(target_os = "linux") {
            // no extension for executable on linux
        }

        builder
            .blocking_pick_file()
            .map(|x| x.into_path_buf())
            .transpose()?
    }) else {
        return Ok(TauriPickUnityHubResult::NoFolderSelected);
    };

    // validate / update the file
    #[allow(clippy::if_same_then_else)]
    if cfg!(target_os = "macos") {
        if path.extension().map(|x| x.to_ascii_lowercase()).as_deref() == Some(OsStr::new("app")) {
            // it's app bundle so select the executable inside it
            path.push("Contents/MacOS/Unity Hub");
            if !path.exists() {
                return Ok(TauriPickUnityHubResult::InvalidSelection);
            }
        }
    } else if cfg!(target_os = "windows") {
        // no validation
    } else if cfg!(target_os = "linux") {
        // no validation
    }

    let Ok(path) = path.into_os_string().into_string() else {
        return Ok(TauriPickUnityHubResult::InvalidSelection);
    };

    let mut settings = settings.load_mut(io.inner()).await?;
    settings.set_unity_hub_path(&path);
    settings.save().await?;

    Ok(TauriPickUnityHubResult::Successful)
}

#[derive(Serialize, specta::Type)]
pub enum TauriPickUnityResult {
    NoFolderSelected,
    InvalidSelection,
    AlreadyAdded,
    Successful,
}

#[tauri::command]
#[specta::specta]
pub async fn environment_pick_unity(
    io: State<'_, DefaultEnvironmentIo>,
    window: Window,
) -> Result<TauriPickUnityResult, RustError> {
    let Some(mut path) = ({
        let mut builder = window.dialog().file().set_parent(&window);
        if cfg!(target_os = "macos") {
            builder = builder.add_filter("Application", &["app"]);
        } else if cfg!(target_os = "windows") {
            builder = builder.add_filter("Executable", &["exe"]);
        } else if cfg!(target_os = "linux") {
            // no extension for executable on linux
        }

        builder
            .blocking_pick_file()
            .map(|x| x.into_path_buf())
            .transpose()?
    }) else {
        return Ok(TauriPickUnityResult::NoFolderSelected);
    };

    // validate / update the file
    #[allow(clippy::if_same_then_else)]
    if cfg!(target_os = "macos") {
        if path.extension().map(|x| x.to_ascii_lowercase()).as_deref() == Some(OsStr::new("app")) {
            // it's app bundle so select the executable inside it
            path.push("Contents/MacOS/Unity");
            if !path.exists() {
                return Ok(TauriPickUnityResult::InvalidSelection);
            }
        }
    } else if cfg!(target_os = "windows") {
        // no validation
    } else if cfg!(target_os = "linux") {
        // no validation
    }

    let Ok(path) = path.into_os_string().into_string() else {
        return Ok(TauriPickUnityResult::InvalidSelection);
    };

    let unity_version = vrc_get_vpm::unity::call_unity_for_version(path.as_ref()).await?;

    {
        let mut connection = VccDatabaseConnection::connect(io.inner()).await?;

        for x in connection.get_unity_installations() {
            if x.path() == Some(&path) {
                return Ok(TauriPickUnityResult::AlreadyAdded);
            }
        }

        match connection.add_unity_installation(&path, unity_version) {
            Err(ref e) if e.kind() == io::ErrorKind::InvalidInput => {
                return Ok(TauriPickUnityResult::InvalidSelection);
            }
            Err(e) => return Err(e.into()),
            Ok(_) => {}
        }

        connection.save(io.inner()).await?;
    }

    Ok(TauriPickUnityResult::Successful)
}

#[derive(Serialize, specta::Type)]
#[serde(tag = "type")]
pub enum TauriPickProjectDefaultPathResult {
    NoFolderSelected,
    InvalidSelection,
    Successful { new_path: String },
}

#[tauri::command]
#[specta::specta]
pub async fn environment_pick_project_default_path(
    settings: State<'_, SettingsState>,
    io: State<'_, DefaultEnvironmentIo>,
    window: Window,
) -> Result<TauriPickProjectDefaultPathResult, RustError> {
    let mut settings = settings.load_mut(io.inner()).await?;
    let default_project_path = default_project_path(&mut settings);
    let Some(dir) = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_directory(find_existing_parent_dir_or_home(
            default_project_path.as_ref(),
        ))
        .blocking_pick_folder()
        .map(|x| x.into_path_buf())
        .transpose()?
    else {
        settings.maybe_save().await?;
        return Ok(TauriPickProjectDefaultPathResult::NoFolderSelected);
    };

    let Ok(dir) = dir.into_os_string().into_string() else {
        settings.maybe_save().await?;
        return Ok(TauriPickProjectDefaultPathResult::InvalidSelection);
    };

    settings.set_default_project_path(&dir);
    settings.save().await?;

    Ok(TauriPickProjectDefaultPathResult::Successful { new_path: dir })
}

#[derive(Serialize, specta::Type)]
#[serde(tag = "type")]
pub enum TauriPickProjectBackupPathResult {
    NoFolderSelected,
    InvalidSelection,
    Successful,
}

#[tauri::command]
#[specta::specta]
pub async fn environment_pick_project_backup_path(
    settings: State<'_, SettingsState>,
    io: State<'_, DefaultEnvironmentIo>,
    window: Window,
) -> Result<TauriPickProjectBackupPathResult, RustError> {
    let mut settings = settings.load_mut(io.inner()).await?;
    let project_backup_path = project_backup_path(&mut settings);
    let Some(dir) = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_directory(find_existing_parent_dir_or_home(
            project_backup_path.as_ref(),
        ))
        .blocking_pick_folder()
        .map(|x| x.into_path_buf())
        .transpose()?
    else {
        return Ok(TauriPickProjectBackupPathResult::NoFolderSelected);
    };

    let Ok(dir) = dir.into_os_string().into_string() else {
        return Ok(TauriPickProjectBackupPathResult::InvalidSelection);
    };

    settings.set_project_backup_path(&dir);
    settings.save().await?;

    Ok(TauriPickProjectBackupPathResult::Successful)
}

#[tauri::command]
#[specta::specta]
pub async fn environment_set_show_prerelease_packages(
    io: State<'_, DefaultEnvironmentIo>,
    settings: State<'_, SettingsState>,
    value: bool,
) -> Result<(), RustError> {
    let mut settings = settings.load_mut(io.inner()).await?;
    settings.set_show_prerelease_packages(value);
    settings.save().await?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn environment_set_use_official_repository(
    io: State<'_, DefaultEnvironmentIo>,
    settings: State<'_, SettingsState>,
    packages: State<'_, PackagesState>,
    value: bool,
) -> Result<(), RustError> {
    let mut settings = settings.load_mut(io.inner()).await?;
    settings.set_ignore_official_repository(!value);
    settings.save().await?;
    packages.clear_cache();

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn environment_set_use_curated_repository(
    io: State<'_, DefaultEnvironmentIo>,
    settings: State<'_, SettingsState>,
    packages: State<'_, PackagesState>,
    value: bool,
) -> Result<(), RustError> {
    let mut settings = settings.load_mut(io.inner()).await?;
    settings.set_ignore_curated_repository(!value);
    settings.save().await?;
    packages.clear_cache();

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn environment_set_backup_format(
    config: State<'_, GuiConfigState>,
    backup_format: String,
) -> Result<(), RustError> {
    let mut config = config.load_mut().await?;
    config.backup_format = backup_format;
    config.save().await?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn environment_set_exclude_vpm_packages_from_backup(
    config: State<'_, GuiConfigState>,
    exclude_vpm_packages_from_backup: bool,
) -> Result<(), RustError> {
    let mut config = config.load_mut().await?;
    config.exclude_vpm_packages_from_backup = exclude_vpm_packages_from_backup;
    config.save().await?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn environment_set_release_channel(
    config: State<'_, GuiConfigState>,
    release_channel: String,
) -> Result<(), RustError> {
    let mut config = config.load_mut().await?;
    config.release_channel = release_channel;
    config.save().await?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn environment_set_use_alcom_for_vcc_protocol(
    app: AppHandle,
    config: State<'_, GuiConfigState>,
    use_alcom_for_vcc_protocol: bool,
) -> Result<(), RustError> {
    let mut config = config.load_mut().await?;
    info!("setting use_alcom_for_vcc_protocol to {use_alcom_for_vcc_protocol}");
    config.use_alcom_for_vcc_protocol = use_alcom_for_vcc_protocol;
    config.save().await?;
    if use_alcom_for_vcc_protocol {
        spawn(crate::deep_link_support::deep_link_install_vcc(app));
    } else {
        spawn(crate::deep_link_support::deep_link_uninstall_vcc(app));
    }
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn environment_get_default_unity_arguments(
    config: State<'_, GuiConfigState>,
) -> Result<Vec<String>, RustError> {
    Ok(config
        .get()
        .default_unity_arguments
        .clone()
        .unwrap_or_else(|| {
            DEFAULT_UNITY_ARGUMENTS
                .iter()
                .copied()
                .map(String::from)
                .collect()
        }))
}

#[tauri::command]
#[specta::specta]
pub async fn environment_set_default_unity_arguments(
    config: State<'_, GuiConfigState>,
    default_unity_arguments: Option<Vec<String>>,
) -> Result<(), RustError> {
    let mut config = config.load_mut().await?;
    config.default_unity_arguments = default_unity_arguments;
    config.save().await?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn environment_set_project_list_sync_mode(
    settings: State<'_, SettingsState>,
    io: State<'_, DefaultEnvironmentIo>,
    project_list_sync_mode: TauriSyncWithLitedbMode,
) -> Result<(), RustError> {
    let mut settings = settings.load_mut(io.inner()).await?;
    settings.set_project_list_sync_mode(project_list_sync_mode.into());
    settings.save().await?;
    Ok(())
}
