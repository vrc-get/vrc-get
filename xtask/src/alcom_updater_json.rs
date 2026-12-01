/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use crate::sign_alcom_updater::{secret_key, sign_file};
use crate::utils::cli;
use anyhow::*;
use base64::Engine;
use std::path::{Path, PathBuf};
use std::result::Result::Ok;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

static SPEC: cli::Spec = cli::Spec {
    name: "alcom-updater-json",
    about: cli::about! {
        /// Creates updater.json for the self updater of ALCOM from the released assets.
    },
    options: &[cli::options! {
            /// Directory that contains the released assets.
            value("assets", "DIR").default("assets");
            /// Version of the release.
            value("version", "VERSION");
            /// Signs the assets and includes the signatures in updater.json.
            flag("sign");
    }],
    positionals: &[cli::Positional::required(
        "OUT_PATH",
        "Path to write updater.json.",
    )],
};

pub struct Command {
    assets_dir: PathBuf,
    version: String,
    sign: bool,
    out_path: PathBuf,
}

impl cli::Args for Command {
    fn spec() -> &'static cli::Spec {
        &SPEC
    }

    fn from_matches(matches: &cli::Matches) -> Result<Self, cli::Error> {
        Ok(Self {
            assets_dir: matches.required_value("assets")?,
            version: matches.required_value("version")?,
            sign: matches.flag("sign"),
            out_path: matches.required_positional("OUT_PATH")?,
        })
    }
}

impl crate::Command for Command {
    fn run(self) -> Result<i32> {
        create_alcom_updater_json(&self.assets_dir, &self.version, &self.out_path, self.sign)?;
        Ok(0)
    }
}

pub fn create_alcom_updater_json(
    assets_dir: &Path,
    version: &str,
    out_path: &Path,
    sign: bool,
) -> Result<()> {
    // consts
    const DOWNLOAD_URL_BASE: &str =
        "https://github.com/vrc-get/vrc-get/releases/download/gui-v{version}";
    let platform_file_name = [
        ("darwin-x86_64", "ALCOM-{version}-universal.app.tar.gz"),
        ("darwin-aarch64", "ALCOM-{version}-universal.app.tar.gz"),
        ("linux-x86_64", "alcom-{version}-x86_64.AppImage.tar.gz"),
        ("linux-aarch64", "alcom-{version}-aarch64.AppImage.tar.gz"),
        ("windows-x86_64", "ALCOM-{version}-updater.exe"),
        ("windows-aarch64", "ALCOM-{version}-updater.exe"),
    ]
    .into_iter()
    .collect::<Vec<_>>();

    let base_url = DOWNLOAD_URL_BASE.replace("{version}", version);

    // create platforms info
    let mut platforms = serde_json::Map::new();
    for (platform, file_name) in platform_file_name {
        let file_name = file_name.replace("{version}", version);

        std::fs::metadata(assets_dir.join(&file_name)).with_context(|| file_name.clone())?;

        let signature = if sign {
            let private_key = std::env::var("TAURI_SIGNING_PRIVATE_KEY")
                .context("Required environment variable TAURI_SIGNING_PRIVATE_KEY")?;
            let password = std::env::var("TAURI_SIGNING_PRIVATE_KEY_PASSWORD")
                .context("Required environment variable TAURI_SIGNING_PRIVATE_KEY_PASSWORD")?;

            let signature = sign_file(
                &secret_key(&private_key, &password)?,
                &assets_dir.join(&file_name),
            )
            .with_context(|| "failed to sign file")?;

            base64::engine::general_purpose::STANDARD.encode(signature.to_string())
        } else {
            let sig_name = format!("{file_name}.sig");
            std::fs::read_to_string(assets_dir.join(&sig_name)).with_context(|| sig_name.clone())?
        };

        let url = format!("{base_url}/{file_name}");
        platforms.insert(
            platform.to_string(),
            serde_json::json!({
                "signature": signature,
                "url": url,
                "args": [],
            }),
        );
    }

    let args = [
        "/SP-",
        "/SILENT",
        "/NOICONS",
        "!peruser:/CURRENTUSER",
        "!machine:/ALLUSERS",
    ]
    .iter()
    .map(|x| x.to_string())
    .collect::<Vec<_>>();
    platforms["windows-x86_64"]["args"] = args.clone().into();
    platforms["windows-aarch64"]["args"] = args.into();

    let is_beta = version.contains('-');
    let now = OffsetDateTime::now_utc().replace_nanosecond(0)?;

    let notes = if is_beta {
        // https://github.com/vrc-get/vrc-get/blob/master/CHANGELOG-gui.md#unreleased
        "Please read changelog at https://github.com/vrc-get/vrc-get/blob/master/CHANGELOG-gui.md#unreleased".into()
    } else {
        // https://github.com/vrc-get/vrc-get/blob/master/CHANGELOG-gui.md#101---2025-02-05
        let version = version.replace('.', "");
        // `Date`'s Display impl prints `YYYY-MM-DD`
        let date = now.date();
        format!(
            "Please read changelog at https://github.com/vrc-get/vrc-get/blob/master/CHANGELOG-gui.md#{version}---{date}"
        )
    };

    let updater = serde_json::json!({
        "version": version,
        "notes": notes,
        "pub_date": now.format(&Rfc3339)?,
        "platforms": platforms
    });

    let json = serde_json::to_string_pretty(&updater)?;
    std::fs::write(out_path, json).context("write updater.json")?;

    Ok(())
}
