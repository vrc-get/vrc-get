/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use super::{BundleContext, create_tar_gz};
use crate::utils::command::CommandExt;
use crate::utils::{build_dir, cargo, make_executable, target_arch};
use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

static ICONS_NAME: &str = "icon.icns";

// ALCOM looks for the helper at this path. Keep in sync with vrc-get-gui/src/unity_dependency/rosetta.rs
static ROSETTA_HELPER_NAME: &str = "ALCOM Rosetta Helper";

/// Creates `bundle/macos/ALCOM.app`.
pub fn create_app_bundle(ctx: &BundleContext<'_>) -> Result<()> {
    let app_dir = ctx.bundle_dir.join("macos").join("ALCOM.app");
    let contents_dir = app_dir.join("Contents");
    let macos_dir = contents_dir.join("MacOS");
    let resources_dir = contents_dir.join("Resources");

    // Clean previous build.
    if app_dir.exists() {
        fs::remove_dir_all(&app_dir).with_context(|| format!("removing {}", app_dir.display()))?;
    }

    fs::create_dir_all(&macos_dir).with_context(|| format!("creating {}", macos_dir.display()))?;
    fs::create_dir_all(&resources_dir)
        .with_context(|| format!("creating {}", resources_dir.display()))?;

    // Copy binary.
    let src_bin = ctx.binary_path();

    if !src_bin.exists() && target_arch(ctx.target_tuple) == "universal" {
        println!("universal binary not found, building universal binary from each target binary");
        super::super::build_alcom::lipo_universal_binary(ctx.profile)?;
    }

    let dst_bin = macos_dir.join(ctx.binary_name());
    fs::copy(&src_bin, &dst_bin).with_context(|| {
        format!(
            "copying binary {} -> {}",
            src_bin.display(),
            dst_bin.display()
        )
    })?;

    // Make binary executable (mode 755).
    make_executable(&dst_bin)?;

    // Copy icns icon.
    {
        let icns = ctx.icon_path("icon.icns");
        let dst = resources_dir.join(ICONS_NAME);
        fs::copy(&icns, &dst)
            .with_context(|| format!("copying icon {} -> {}", icns.display(), dst.display()))?;
    }

    // x86_64 ALCOM runs on Intel Macs or under Rosetta, so it never needs to install Rosetta.
    if matches!(target_arch(ctx.target_tuple), "universal" | "aarch64") {
        create_rosetta_helper_app(ctx, &contents_dir.join("Helpers"))?;
    }

    // Generate Info.plist using the plist crate.
    let plist_value = generate_info_plist(ctx)?;
    let plist_path = contents_dir.join("Info.plist");
    plist_value
        .to_file_xml(&plist_path)
        .with_context(|| format!("writing {}", plist_path.display()))?;

    println!("created: {}", app_dir.display());
    Ok(())
}

/// Builds the `Info.plist` dictionary by merging tauri config with the custom `Info.plist`.
///
/// The custom `Info.plist` (if present) is used as the base, and the generated core entries
/// always override it, ensuring correctness.
fn generate_info_plist(ctx: &BundleContext<'_>) -> Result<plist::Value> {
    use plist::Value;

    let version = ctx.version();

    // Start with the custom Info.plist if present (provides URL types, file associations, etc.)
    let mut dict: plist::Dictionary = {
        let custom_plist_path = ctx.gui_dir.join("bundle/Info.plist");
        let val: Value = Value::from_file(&custom_plist_path)
            .with_context(|| format!("reading {}", custom_plist_path.display()))?;
        match val {
            Value::Dictionary(d) => d,
            _ => plist::Dictionary::new(),
        }
    };

    // Override / fill in the generated core entries (these always win).
    dict.insert("CFBundleName".into(), ctx.product_name().into());
    dict.insert("CFBundleExecutable".into(), ctx.binary_name().into());
    dict.insert("CFBundleIdentifier".into(), ctx.identifier().into());
    dict.insert("CFBundleVersion".into(), version.into());
    dict.insert("CFBundleShortVersionString".into(), version.into());
    dict.insert("CFBundleIconFile".into(), ICONS_NAME.into());
    dict.insert("CFBundlePackageType".into(), "APPL".into());
    dict.insert("NSHighResolutionCapable".into(), true.into());
    dict.insert("NSRequiresAquaSystemAppearance".into(), false.into());
    dict.insert("LSMinimumSystemVersion".into(), "10.13.0".into());
    dict.insert("NSHumanReadableCopyright".into(), ctx.copyright().into());

    Ok(Value::Dictionary(dict))
}

const ROSETTA_HELPER_TARGET: &str = "x86_64-apple-darwin";
const ROSETTA_HELPER_PACKAGE: &str = "alcom-rosetta-helper";

/// The helper must stay x86_64-only: macOS offers to install Rosetta only for apps without arm64 code.
fn build_rosetta_helper(ctx: &BundleContext<'_>) -> Result<PathBuf> {
    // panic=abort makes the helper no_std, which keeps it a few KB.
    let profile_env_name = ctx.profile.to_ascii_uppercase().replace('-', "_");
    cargo::command()
        .current_dir(ctx.workspace_root)
        .env(format!("CARGO_PROFILE_{profile_env_name}_LTO"), "fat")
        .env(format!("CARGO_PROFILE_{profile_env_name}_PANIC"), "abort")
        .env(format!("CARGO_PROFILE_{profile_env_name}_STRIP"), "symbols")
        .arg("build")
        .arg("-p")
        .arg(ROSETTA_HELPER_PACKAGE)
        .arg("--profile")
        .arg(ctx.profile)
        .arg("--target")
        .arg(ROSETTA_HELPER_TARGET)
        .run_checked("building the Rosetta helper")?;
    Ok(build_dir(ROSETTA_HELPER_TARGET, ctx.profile).join(ROSETTA_HELPER_PACKAGE))
}

fn create_rosetta_helper_app(ctx: &BundleContext<'_>, helpers_dir: &Path) -> Result<()> {
    use plist::Value;

    let src_bin = build_rosetta_helper(ctx)?;

    let contents_dir = helpers_dir
        .join(format!("{ROSETTA_HELPER_NAME}.app"))
        .join("Contents");
    let macos_dir = contents_dir.join("MacOS");
    fs::create_dir_all(&macos_dir).with_context(|| format!("creating {}", macos_dir.display()))?;

    let dst_bin = macos_dir.join(ROSETTA_HELPER_NAME);
    fs::copy(&src_bin, &dst_bin).with_context(|| {
        format!(
            "copying binary {} -> {}",
            src_bin.display(),
            dst_bin.display()
        )
    })?;
    make_executable(&dst_bin)?;

    let mut dict = plist::Dictionary::new();
    dict.insert("CFBundleName".into(), ROSETTA_HELPER_NAME.into());
    dict.insert("CFBundleExecutable".into(), ROSETTA_HELPER_NAME.into());
    dict.insert(
        "CFBundleIdentifier".into(),
        format!("{}.rosetta-helper", ctx.identifier()).into(),
    );
    dict.insert("CFBundleVersion".into(), ctx.version().into());
    dict.insert("CFBundleShortVersionString".into(), ctx.version().into());
    dict.insert("CFBundlePackageType".into(), "APPL".into());
    dict.insert("LSUIElement".into(), true.into());
    dict.insert("LSMinimumSystemVersion".into(), "10.13.0".into());
    dict.insert("NSHumanReadableCopyright".into(), ctx.copyright().into());

    let plist_path = contents_dir.join("Info.plist");
    Value::Dictionary(dict)
        .to_file_xml(&plist_path)
        .with_context(|| format!("writing {}", plist_path.display()))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// .app.tar.gz
// ---------------------------------------------------------------------------

pub fn create_app_tar_gz(ctx: &BundleContext<'_>) -> Result<()> {
    let app_bundle = ctx.bundle_dir.join("macos").join("ALCOM.app");

    let out = ctx.bundle_dir.join("macos").join("ALCOM.app.tar.gz");
    // Archive the .app directory with the name "ALCOM.app" inside the tarball.
    create_tar_gz(&app_bundle, "ALCOM.app", &out)
}
