/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use crate::logging::LogLevel;
use indexmap::{IndexMap, IndexSet};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuiConfig {
    #[serde(default)]
    pub gui_hidden_repositories: IndexSet<String>,
    #[serde(default)]
    pub hide_local_user_packages: bool,
    #[serde(default)]
    pub window_size: WindowSize,
    #[serde(default)]
    pub fullscreen: bool,
    /// The position of the main window in OS-native desktop coordinates.
    /// See [`WindowPosition`] for details.
    #[serde(default)]
    pub window_position: Option<WindowPosition>,
    #[serde(default = "language_default")]
    pub language: String,
    #[serde(default = "theme_default")]
    pub theme: String,
    #[serde(default = "backup_default")]
    pub backup_format: String,
    #[serde(default = "project_sorting_default")]
    pub project_sorting: String,
    #[serde(default = "release_channel_default")]
    // "stable" or "beta"
    pub release_channel: String,
    #[serde(default)]
    pub use_alcom_for_vcc_protocol: bool,
    #[serde(default)]
    pub setup_process_progress: u32,
    #[serde(default)]
    pub default_unity_arguments: Option<Vec<String>>,
    #[serde(default)]
    pub unity_environment_variables: IndexMap<String, String>,
    #[serde(default = "log_level_default")]
    pub logs_level: Vec<LogLevel>,
    #[serde(default = "gui_animation_default")]
    pub gui_animation: bool,
    #[serde(default = "gui_compact_default")]
    pub gui_compact: bool,
    #[serde(default = "project_view_mode_default")]
    pub project_view_mode: String,
    #[serde(default, deserialize_with = "unity_hub_access_method")]
    pub unity_hub_access_method: UnityHubAccessMethod,
    // last element is the most recent one
    // 8 paths are saved
    #[serde(default)]
    pub recent_project_locations: Vec<String>,
    #[serde(default)]
    pub exclude_vpm_packages_from_backup: bool,
    /// the list of favorite templates by id
    /// those templates will be shown at the top of template selection on project creation
    /// or derived templates
    #[serde(default)]
    pub favorite_templates: Vec<String>,
    /// The lastly used template, this will be the initially selected template
    #[serde(default)]
    pub last_used_template: Option<String>,
    #[serde(default, deserialize_with = "libxml2_missing_action")]
    pub libxml2_missing_action: Libxml2MissingAction,
}

/// What to do when Unity needs libxml2.so.2 which is missing on Linux.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Default, specta::Type)]
pub enum Libxml2MissingAction {
    /// Shows the dialog with the ways to fix
    #[default]
    Ask,
    /// Launches Unity with the libxml2.so.2 bundled with ALCOM
    UseBundled,
    /// Launches Unity without doing anything
    Ignore,
}

fn libxml2_missing_action<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Libxml2MissingAction, D::Error> {
    // Any broken value falls back to Ask so that users can choose again
    Ok(
        match serde_json::Value::deserialize(deserializer)?.as_str() {
            Some("UseBundled") => Libxml2MissingAction::UseBundled,
            Some("Ignore") => Libxml2MissingAction::Ignore,
            _ => Libxml2MissingAction::Ask,
        },
    )
}

#[derive(Copy, Clone, Debug, Serialize, Deserialize, Default, specta::Type)]
pub enum UnityHubAccessMethod {
    /// Reads config files of Unity Hub
    #[default]
    ReadConfig,
    /// Launches headless Unity Hub in background
    CallHub,
    /// Calls the standalone Unity CLI
    CallCli,
}

fn unity_hub_access_method<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<UnityHubAccessMethod, D::Error> {
    Ok(match String::deserialize(deserializer)?.as_str() {
        "CallHub" => UnityHubAccessMethod::CallHub,
        "CallCli" => UnityHubAccessMethod::CallCli,
        _ => UnityHubAccessMethod::default(),
    })
}

impl Default for GuiConfig {
    fn default() -> Self {
        GuiConfig {
            gui_hidden_repositories: IndexSet::new(),
            hide_local_user_packages: false,
            window_size: WindowSize::default(),
            fullscreen: false,
            window_position: None,
            language: language_default(),
            theme: theme_default(),
            backup_format: backup_default(),
            project_sorting: project_sorting_default(),
            release_channel: release_channel_default(),
            use_alcom_for_vcc_protocol: false,
            setup_process_progress: 0,
            default_unity_arguments: None,
            unity_environment_variables: IndexMap::new(),
            logs_level: log_level_default(),
            gui_animation: true,
            gui_compact: gui_compact_default(),
            project_view_mode: project_view_mode_default(),
            unity_hub_access_method: UnityHubAccessMethod::default(),
            recent_project_locations: Vec::new(),
            exclude_vpm_packages_from_backup: false,
            favorite_templates: vec![],
            last_used_template: None,
            libxml2_missing_action: Libxml2MissingAction::default(),
        }
    }
}

impl GuiConfig {
    pub(crate) fn fix_defaults(&mut self) {
        if self.language.is_empty() {
            self.language = language_default();
        }
        if self.language == "zh_cn" {
            self.language = "zh_hans".to_string();
        }
        if self.backup_format.is_empty() {
            self.backup_format = backup_default();
        }
        if self.project_sorting.is_empty() {
            self.project_sorting = project_sorting_default();
        }
    }
}

fn language_default() -> String {
    for locale in sys_locale::get_locales() {
        if locale.starts_with("en") {
            return "en".to_string();
        }
        if locale.starts_with("de") {
            return "de".to_string();
        }
        if locale.starts_with("ja") {
            return "ja".to_string();
        }
        if locale.starts_with("zh") {
            return "zh_hans".to_string();
        }
    }

    "en".to_string()
}

fn theme_default() -> String {
    "system".to_string()
}

fn backup_default() -> String {
    "default".to_string()
}

fn project_sorting_default() -> String {
    "lastModified".to_string()
}

fn release_channel_default() -> String {
    "stable".to_string()
}

fn log_level_default() -> Vec<LogLevel> {
    vec![
        LogLevel::Debug,
        LogLevel::Error,
        LogLevel::Warn,
        LogLevel::Info,
    ]
}

fn gui_animation_default() -> bool {
    true
}

fn gui_compact_default() -> bool {
    false
}

fn project_view_mode_default() -> String {
    "List".to_string()
}

#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct WindowSize {
    pub width: u32,
    pub height: u32,
}

impl Default for WindowSize {
    fn default() -> Self {
        WindowSize {
            width: 1300,
            height: 800,
        }
    }
}

/// The position of the top-left corner of the window frame (outer position)
/// in OS-native desktop coordinates, similar to Firefox's "desktop pixels".
///
/// - Windows: physical pixels, since there is no single logical coordinate
///   space across monitors with different scale factors.
/// - macOS: points (logical pixels), which is the native global coordinate space.
/// - Linux (X11): GDK (logical) pixels, which use a single scale factor for all monitors.
#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct WindowPosition {
    pub x: f64,
    pub y: f64,
}
