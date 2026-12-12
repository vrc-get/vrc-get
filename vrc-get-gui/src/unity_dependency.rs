/*
 * Copyright (c) 2026 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

//! System components some Unity versions need but the OS does not provide by default.
//! Unity fails to start in confusing ways without them, so we check before launching Unity.

use crate::config::Libxml2MissingAction;
use serde::Serialize;
use std::path::Path;
use vrc_get_vpm::unity_hub;
use vrc_get_vpm::version::UnityVersion;

#[allow(dead_code)]
pub mod libxml2;
#[cfg(target_os = "macos")]
pub mod rosetta;

#[cfg(target_os = "linux")]
pub use libxml2::libxml2_library_dir_for_launch;

#[derive(Clone, Debug, Serialize, specta::Type)]
#[serde(tag = "type")]
#[allow(dead_code)]
pub enum MissingUnityDependency {
    Rosetta,
    Libxml2 {
        solutions: Vec<libxml2::Libxml2Solution>,
    },
}

/// `version` is taken from the caller if known, since some platforms can only guess it from the path.
/// Failures in checking are logged and treated as nothing missing, so they never block launching Unity.
pub async fn check(
    unity_path: &Path,
    version: Option<UnityVersion>,
    batch_mode: bool,
    libxml2_action: Libxml2MissingAction,
) -> Option<MissingUnityDependency> {
    let app_path = unity_hub::get_app_path(unity_path)?;
    let version = match version {
        Some(version) => Some(version),
        None => match unity_hub::load_unity_version(app_path).await {
            Ok(version) => Some(version),
            Err(e) => {
                log::warn!("failed to load unity version of {app_path:?}: {e}");
                None
            }
        },
    };

    #[cfg(target_os = "macos")]
    if rosetta::is_missing(app_path, version, batch_mode).await {
        return Some(MissingUnityDependency::Rosetta);
    }

    #[cfg(target_os = "linux")]
    if libxml2::effective_libxml2_action(libxml2_action) == Libxml2MissingAction::Ask
        && let Some(solutions) = libxml2::find_solutions_if_missing(version).await
    {
        return Some(MissingUnityDependency::Libxml2 { solutions });
    }

    let _ = (version, batch_mode, libxml2_action);

    None
}

/// `fixed` lists the first fixed version of each minor release line.
/// Release lines newer than all of them are fixed, and lines between them are not.
pub fn fixed_in(version: Option<UnityVersion>, fixed: &[UnityVersion]) -> bool {
    let Some(version) = version else {
        return false;
    };
    let line = |v: UnityVersion| (v.major(), v.minor());
    if let Some(&first_fixed) = fixed.iter().find(|&&f| line(f) == line(version)) {
        version >= first_fixed
    } else {
        fixed.iter().all(|&f| line(f) < line(version))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_in_release_lines() {
        let fixed = [
            UnityVersion::parse("2022.3.63f1").unwrap(),
            UnityVersion::parse("6000.0.50f1").unwrap(),
            UnityVersion::parse("6000.1.4f1").unwrap(),
            UnityVersion::parse("6000.2.0b2").unwrap(),
        ];
        let check = |v: &str| fixed_in(UnityVersion::parse(v), &fixed);
        assert!(!check("2021.3.45f2"));
        assert!(!check("2022.3.22f1"));
        assert!(!check("2022.3.62f2"));
        assert!(check("2022.3.63f1"));
        assert!(!check("2023.2.20f1"));
        assert!(!check("6000.0.49f1"));
        assert!(check("6000.0.50f1"));
        assert!(!check("6000.1.3f1"));
        assert!(check("6000.1.4f1"));
        assert!(!check("6000.2.0b1"));
        assert!(check("6000.2.0b2"));
        assert!(check("6000.3.1f1"));
        assert!(check("7000.0.0f1"));
        assert!(!check("invalid"));
    }
}
