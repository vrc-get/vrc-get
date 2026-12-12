/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use std::path::Path;

use crate::commands::async_command::{AsyncCallResult, With, async_command};
use crate::commands::environment::settings::TauriPickProjectDefaultPathResult;
use crate::commands::prelude::*;
use crate::commands::safe_url;
use crate::logging::LogEntry;
use crate::os::open_that;
use crate::updater::{self, Update};
use crate::utils::find_existing_parent_dir_or_home;
use tauri::{AppHandle, State, Window};
use tauri_plugin_dialog::DialogExt;
use url::Url;

#[derive(serde::Deserialize, specta::Type)]
#[allow(clippy::enum_variant_names)]
pub enum OpenOptions {
    ErrorIfNotExists,
    CreateFolderIfNotExists,
    OpenParentIfNotExists,
}

#[tauri::command]
#[specta::specta]
pub async fn util_open(path: String, if_not_exists: OpenOptions) -> Result<(), RustError> {
    let path = Path::new(&path);
    if !path.exists() {
        match if_not_exists {
            OpenOptions::ErrorIfNotExists => {
                return Err(RustError::unrecoverable_str("Path does not exist"));
            }
            OpenOptions::CreateFolderIfNotExists => {
                super::create_dir_all_with_err(&path).await?;
                open_that(path)?;
            }
            OpenOptions::OpenParentIfNotExists => {
                open_that(find_existing_parent_dir_or_home(path).as_os_str())?;
            }
        }
    } else {
        open_that(path)?;
    }
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn util_open_url_nocheck(url: String) -> Result<(), RustError> {
    open_that(url)?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn util_open_url(url: String) -> Result<(), RustError> {
    if !Url::parse(&url).is_ok_and(|x| safe_url(&x)) {
        return Err(RustError::unrecoverable_str("Bad URL or bad scheme"));
    }
    open_that(url)?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn util_get_log_entries() -> Vec<LogEntry> {
    crate::logging::get_log_entries()
}

#[tauri::command]
#[specta::specta]
pub fn util_get_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

pub async fn check_for_update(
    app_handle: AppHandle,
    stable: bool,
    gui_toast: bool,
) -> updater::Result<Option<Update>> {
    let endpoint = Url::parse(&updater::common::get_updater_url(stable)).unwrap();
    updater::check_for_update(&app_handle, endpoint, gui_toast).await
}

#[derive(serde::Serialize, specta::Type)]
pub struct CheckForUpdateResponse {
    version: u32,
    current_version: String,
    latest_version: String,
    updater_status: updater::UpdaterStatus,
    update_description: Option<String>,
    updater_disabled_messages: Option<indexmap::IndexMap<String, String>>,
}

#[tauri::command]
#[specta::specta]
pub async fn util_check_for_update(
    app_handle: AppHandle,
    updater_state: State<'_, UpdaterState>,
    config: State<'_, GuiConfigState>,
) -> Result<Option<CheckForUpdateResponse>, RustError> {
    let stable = config.get().release_channel == "stable";
    let Some(response) = check_for_update(app_handle, stable, true).await? else {
        return Ok(None);
    };
    let current_version = response.current_version.clone();
    let latest_version = response.version.clone();
    let updater_status = response.updater_status;
    let update_description = response.body.clone();
    let updater_disabled_messages = if cfg!(feature = "no-self-updater") {
        option_env!("ALCOM_UPDATER_DISABLED_MESSAGE").and_then(|x| serde_json::from_str(x).ok())
    } else {
        None
    };

    let version = updater_state.set(response);
    Ok(Some(CheckForUpdateResponse {
        version,
        current_version,
        latest_version,
        updater_status,
        update_description,
        updater_disabled_messages,
    }))
}

// Returns the version name of the available update, for background periodic checks.
//
// This check is silent: never never shows a toast on failure, and `UpdaterState` is not touched
// so the update dialog currently opened stays valid.
#[tauri::command]
#[specta::specta]
pub async fn util_check_for_update_background(
    app_handle: AppHandle,
    config: State<'_, GuiConfigState>,
) -> Result<Option<String>, RustError> {
    let stable = config.get().release_channel == "stable";
    match check_for_update(app_handle, stable, false).await {
        Ok(update) => Ok(update.map(|x| x.version)),
        Err(e) => {
            let message = format!("background update check failed: {e}");
            log::error!(gui_toast = false; "{message}");
            Err(RustError::Unrecoverable { message })
        }
    }
}

#[derive(serde::Serialize, specta::Type, Clone)]
#[serde(tag = "type")]
pub enum InstallUpgradeProgress {
    DownloadProgress { received: usize, total: Option<u64> },
    DownloadComplete,
}

#[tauri::command]
#[specta::specta]
pub async fn util_install_and_upgrade(
    updater_state: State<'_, UpdaterState>,
    app_handle: AppHandle,
    window: Window,
    channel: String,
    version: u32,
) -> Result<AsyncCallResult<InstallUpgradeProgress, ()>, RustError> {
    async_command(channel, window, async move {
        let Some(response) = updater_state.take() else {
            return Err(RustError::unrecoverable_str("No update response found"));
        };

        if response.version() != version {
            return Err(RustError::unrecoverable_str("Update data version mismatch"));
        }

        With::<InstallUpgradeProgress>::continue_async(move |ctx| async move {
            response
                .into_data()
                .updater
                .unwrap()
                .download_and_install(
                    |received, total| {
                        ctx.emit(InstallUpgradeProgress::DownloadProgress { received, total })
                            .ok();
                    },
                    || {
                        ctx.emit(InstallUpgradeProgress::DownloadComplete).ok();
                    },
                )
                .await?;

            app_handle.restart();
        })
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn util_is_bad_hostname() -> Result<bool, RustError> {
    cfg_select! {
        target_os = "windows" => {
            unsafe {
                use windows::Win32::NetworkManagement::IpHelper::{FIXED_INFO_W2KSP1, GetNetworkParams};
                let mut len = 0;
                // ignore error since expecting ERROR_BUFFER_OVERFLOW
                GetNetworkParams(None, &mut len).ok().ok();
                let memory = vec![0u8; len as usize];
                let ptr = memory.as_ptr() as *mut FIXED_INFO_W2KSP1;
                GetNetworkParams(Some(ptr), &mut len)
                    .ok()
                    .map_err(RustError::unrecoverable)?;
                let info = &*ptr;
                Ok(info
                    .HostName
                    .iter()
                    .take_while(|&&c| c != 0)
                    .any(|&c| c < 0))
            }
        }
        _ => {
            Ok(false)
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn util_pick_directory(
    window: Window,
    current: String,
) -> Result<TauriPickProjectDefaultPathResult, RustError> {
    let Some(dir) = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_directory(find_existing_parent_dir_or_home(current.as_ref()))
        .blocking_pick_folder()
        .map(|x| x.into_path_buf())
        .transpose()?
    else {
        return Ok(TauriPickProjectDefaultPathResult::NoFolderSelected);
    };

    let Ok(dir) = dir.into_os_string().into_string() else {
        return Ok(TauriPickProjectDefaultPathResult::InvalidSelection);
    };

    Ok(TauriPickProjectDefaultPathResult::Successful { new_path: dir })
}
