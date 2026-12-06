/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use crate::io;
use crate::io::DefaultEnvironmentIo;
use crate::utils::{load_json_or_default, save_json};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

type JsonObject = Map<String, Value>;

/// since this file is vrc-get specific, additional keys can be removed
#[derive(Debug, Default, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct AsJson {
    #[serde(default)]
    ignore_official_repository: bool,
    #[serde(default)]
    ignore_curated_repository: bool,
    #[cfg(feature = "experimental-project-management")]
    #[serde(default)]
    project_list_sync_mode: super::project_management::SyncWithLitedbMode,
    /// The environment root folder this settings file was last used with.
    /// This is used to detect the environment folder (like user folder or AppData) being moved.
    /// This may include a trailing path separator, so consumers should handle it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    environment_root: Option<Box<str>>,

    #[serde(flatten)]
    rest: JsonObject,
}

#[derive(Debug, Clone)]
pub(crate) struct VrcGetSettings {
    parsed: AsJson,
    /// The environment root recorded in the settings file when loaded.
    /// None if the settings file does not have the root recorded.
    #[allow(dead_code)] // will be used to handle environment folder move
    loaded_environment_root: Option<Box<str>>,
    should_save: bool,
}

const JSON_PATH: &str = "vrc-get/settings.json";

impl VrcGetSettings {
    pub async fn load(io: &DefaultEnvironmentIo) -> io::Result<Self> {
        let mut parsed: AsJson = load_json_or_default(io, JSON_PATH.as_ref()).await?;
        let loaded_environment_root = parsed.environment_root.clone();

        // record the current environment root.
        // we skip recording if the path is not valid UTF-8 since we cannot save it to JSON.
        let mut should_save = false;
        if let Ok(current_root) = io.resolve("".as_ref()).into_string()
            && parsed.environment_root.as_deref() != Some(&current_root)
        {
            parsed.environment_root = Some(current_root.into());
            should_save = true;
        }

        Ok(Self {
            parsed,
            loaded_environment_root,
            should_save,
        })
    }

    /// Returns the environment root recorded in the settings file when loaded.
    /// This may include a trailing path separator.
    #[allow(dead_code)] // will be used to handle environment folder move
    pub fn loaded_environment_root(&self) -> Option<&str> {
        self.loaded_environment_root.as_deref()
    }

    pub fn ignore_official_repository(&self) -> bool {
        self.parsed.ignore_official_repository
    }

    pub fn ignore_curated_repository(&self) -> bool {
        self.parsed.ignore_curated_repository
    }

    #[cfg(feature = "experimental-project-management")]
    pub fn project_list_sync_mode(&self) -> super::project_management::SyncWithLitedbMode {
        self.parsed.project_list_sync_mode
    }

    #[cfg(feature = "experimental-project-management")]
    pub fn set_project_list_sync_mode(
        &mut self,
        mode: super::project_management::SyncWithLitedbMode,
    ) {
        self.parsed.project_list_sync_mode = mode;
        self.should_save = true;
    }

    pub fn set_ignore_official_repository(&mut self, value: bool) {
        self.parsed.ignore_official_repository = value;
        self.should_save = true;
    }

    pub fn set_ignore_curated_repository(&mut self, value: bool) {
        self.parsed.ignore_curated_repository = value;
        self.should_save = true;
    }

    pub async fn save(&self, io: &DefaultEnvironmentIo) -> io::Result<()> {
        if self.should_save {
            save_json(io, JSON_PATH.as_ref(), &self.parsed).await?;
        }
        Ok(())
    }
}
