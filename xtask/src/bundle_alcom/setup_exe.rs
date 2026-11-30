/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use crate::bundle_alcom::BundleContext;
use crate::utils::command::{CommandExt, WineRunner};
use crate::utils::{download_file_cached, replace_arch, target_arch};
use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};

const WEBVIEW2_URL: &str = "https://go.microsoft.com/fwlink/?linkid=2124703";
const INNO_SETUP_VERSION: &str = "7.1.1";
const INNO_SETUP_INSTALLER_URL: &str =
    "https://github.com/jrsoftware/issrc/releases/download/is-7_1_1/innosetup-7.1.1-x64.exe";

pub fn create_setup_exe(ctx: &BundleContext<'_>) -> Result<()> {
    let runner = WineRunner::detect()?;

    let iscc = install_inno_setup(ctx, &runner)?;
    let webview_bootstrapper = download_webview2_bootstrapper(ctx)?;

    let iss_setup = build_inno_setup_installer(ctx, &iscc, &webview_bootstrapper, &runner)?;

    // copy to bundle dir
    let wrapper_in_bundle = ctx.bundle_dir.join("setup/alcom-setup.exe");
    fs::copy(&iss_setup, &wrapper_in_bundle)
        .with_context(|| format!("copying: {}", wrapper_in_bundle.display()))?;

    println!("created: {}", wrapper_in_bundle.display());
    Ok(())
}

fn install_inno_setup(ctx: &BundleContext<'_>, runner: &WineRunner) -> Result<PathBuf> {
    let inno_setup = ctx
        .host_build_dir
        .join("bundle/inno-setup")
        .join(INNO_SETUP_VERSION);
    let iscc = inno_setup.join("ISCC.exe");
    if iscc.is_file() {
        // skip if alrady installed
        return Ok(iscc);
    }

    fs::create_dir_all(&inno_setup)
        .with_context(|| format!("creating {}", inno_setup.display()))?;

    let installer_exe = inno_setup.join(format!("innosetup-installer-{INNO_SETUP_VERSION}.exe"));

    download_file_cached(
        INNO_SETUP_INSTALLER_URL,
        &installer_exe,
        "downloading Inno Setup installer",
    )?;

    let mut cmd = runner.command(&installer_exe);

    cmd.arg("/SP-")
        .arg("/VERYSILENT")
        .arg("/SUPPRESSMSGBOXES")
        .arg("/NORESTART")
        .arg("/CURRENTUSER")
        .arg(format!("/DIR={}", runner.path(&inno_setup)));

    cmd.run_checked("installing Inno Setup")?;

    if !iscc.is_file() {
        bail!("Inno Setup installation did not produce {}", iscc.display());
    }

    Ok(iscc)
}

fn download_webview2_bootstrapper(ctx: &BundleContext<'_>) -> Result<PathBuf> {
    let webview2_installer = ctx
        .bundle_dir
        .join("setup/deps/MicrosoftEdgeWebView2Setup.exe");

    download_file_cached(
        WEBVIEW2_URL,
        &webview2_installer,
        "downloading WebView2 bootstrapper",
    )?;

    Ok(webview2_installer)
}

fn build_inno_setup_installer(
    ctx: &BundleContext<'_>,
    iscc: &Path,
    webview2_bootstrapper: &Path,
    runner: &WineRunner,
) -> Result<PathBuf> {
    let webview2 = runner.path(webview2_bootstrapper);
    let license = runner.path(&ctx.workspace_root.join("LICENSE"));
    let version = ctx.version();
    let mut cmd = runner.command(iscc);

    const INSTALLER_NAME: &str = "alcom-inno-setup";

    cmd.arg(runner.path(&ctx.gui_dir.join("bundle/windows-setup.iss")))
        .arg(format!("-DWebView2SetupPath={webview2}"))
        .arg(format!("-DLicensePath={license}"))
        .arg(format!("-DApplicationVersion={version}"))
        .arg(format!("-F{}", INSTALLER_NAME))
        .arg(format!(
            "-O{}/",
            ctx.bundle_dir.join("setup/deps/iss").display()
        ));

    if target_arch(ctx.target_tuple) == "universal" {
        let x64_tuple = replace_arch(ctx.target_tuple, "x86_64");
        let aarch64_tuple = replace_arch(ctx.target_tuple, "aarch64");
        let app_path_x64 = runner.path(&ctx.binary_path_target(&x64_tuple));
        let app_path_aarch64 = runner.path(&ctx.binary_path_target(&aarch64_tuple));
        cmd.arg(format!("-DApplicationPathX64={app_path_x64}"));
        cmd.arg(format!("-DApplicationPathArm64={app_path_aarch64}"));
    } else {
        let app_path = runner.path(&ctx.binary_path());
        cmd.arg(format!("-DApplicationPath={app_path}"));
    }

    cmd.run_checked("running Inno Setup compiler")?;

    Ok((ctx.bundle_dir)
        .join("setup/deps/iss")
        .join(INSTALLER_NAME)
        .with_extension("exe"))
}
