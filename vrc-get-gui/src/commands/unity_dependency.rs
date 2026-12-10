/*
 * Copyright (c) 2026 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use crate::commands::prelude::*;
use crate::unity_dependency::libxml2::SavedLibxml2Package;
use crate::unity_dependency::{self, MissingUnityDependency};
use std::path::Path;
use tauri::State;
use vrc_get_vpm::version::UnityVersion;

#[tauri::command]
#[specta::specta]
pub async fn unity_dependency_check(
    config: State<'_, GuiConfigState>,
    unity_path: String,
    unity_version: Option<String>,
    batch_mode: bool,
) -> Result<Option<MissingUnityDependency>, RustError> {
    let version = unity_version.as_deref().and_then(UnityVersion::parse);
    let libxml2_action = config.get().libxml2_missing_action;
    Ok(unity_dependency::check(Path::new(&unity_path), version, batch_mode, libxml2_action).await)
}

#[tauri::command]
#[specta::specta]
pub async fn unity_dependency_install_rosetta() -> Result<(), RustError> {
    cfg_select! {
        target_os = "macos" => {
            Ok(unity_dependency::rosetta::install().await?)
        }
        _ => {
            Err(RustError::unrecoverable_str("Rosetta is only for macOS"))
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn unity_dependency_save_libxml2_deb_package() -> Result<SavedLibxml2Package, RustError> {
    cfg_select! {
        feature = "libxml2-deb-package" => {
            Ok(unity_dependency::libxml2::deb_package::save().await?)
        }
        _ => {
            Err(RustError::unrecoverable_str("the .deb package for libxml2 is not built in"))
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn unity_dependency_save_libxml2_rpm_package() -> Result<SavedLibxml2Package, RustError> {
    cfg_select! {
        feature = "libxml2-rpm-package" => {
            Ok(unity_dependency::libxml2::rpm_package::save().await?)
        }
        _ => {
            Err(RustError::unrecoverable_str("the .rpm package for libxml2 is not built in"))
        }
    }
}
