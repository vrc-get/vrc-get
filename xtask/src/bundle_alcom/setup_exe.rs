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
use std::process::Command;

const WEBVIEW2_URL: &str = "https://go.microsoft.com/fwlink/?linkid=2124703";
const INNO_SETUP_VERSION: &str = "7.1.1";
const INNO_SETUP_INSTALLER_URL: &str =
    "https://github.com/jrsoftware/issrc/releases/download/is-7_1_1/innosetup-7.1.1-x64.exe";

pub fn create_setup_exe(ctx: &BundleContext<'_>, signed_uninstaller: bool) -> Result<()> {
    let runner = WineRunner::detect()?;

    let iscc = install_inno_setup(ctx, &runner)?;
    let webview_bootstrapper = download_webview2_bootstrapper(ctx)?;

    if signed_uninstaller {
        put_signed_uninstaller(ctx)?;
    }

    let iss_setup = build_inno_setup_installer(
        ctx,
        &iscc,
        &webview_bootstrapper,
        &runner,
        signed_uninstaller,
    )?;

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

const INSTALLER_NAME: &str = "alcom-inno-setup";

fn signed_uninstaller_dir(ctx: &BundleContext<'_>) -> PathBuf {
    ctx.bundle_dir.join("setup/deps/signed-uninstaller")
}

fn uninstaller_to_sign_path(ctx: &BundleContext<'_>) -> PathBuf {
    ctx.bundle_dir.join("setup/alcom-uninstaller.e64")
}

fn list_generated_uninstallers(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut result = Vec::new();
    if !dir.is_dir() {
        return Ok(result);
    }
    for entry in fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let path = entry?.path();
        let is_uninstaller = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("uninst-") && n.ends_with(".e64"));
        if is_uninstaller {
            result.push(path);
        }
    }
    Ok(result)
}

fn inno_setup_command(
    ctx: &BundleContext<'_>,
    iscc: &Path,
    webview2_bootstrapper: &Path,
    runner: &WineRunner,
    signed_uninstaller: bool,
) -> Result<Command> {
    let webview2 = runner.path(webview2_bootstrapper);
    let license = runner.path(&ctx.workspace_root.join("LICENSE"));
    let version = ctx.version();
    let mut cmd = runner.command(iscc);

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

    if signed_uninstaller {
        // Inno Setup creates the directory if it doesn't exist
        let dir = runner.path(&signed_uninstaller_dir(ctx));
        cmd.arg(format!("-DSignedUninstallerDir={dir}"));
    }

    Ok(cmd)
}

fn build_inno_setup_installer(
    ctx: &BundleContext<'_>,
    iscc: &Path,
    webview2_bootstrapper: &Path,
    runner: &WineRunner,
    signed_uninstaller: bool,
) -> Result<PathBuf> {
    let mut cmd = inno_setup_command(ctx, iscc, webview2_bootstrapper, runner, signed_uninstaller)?;

    cmd.run_checked("running Inno Setup compiler")
        .inspect_err(|_| {
            if signed_uninstaller {
                eprintln!(
                    "note: if the error above says the signed file is missing the signature or differs \
                     from the original, regenerate it with --bundles setup-exe-uninstaller and sign it again"
                );
            }
        })?;

    Ok((ctx.bundle_dir)
        .join("setup/deps/iss")
        .join(INSTALLER_NAME)
        .with_extension("exe"))
}

pub fn create_setup_exe_uninstaller(ctx: &BundleContext<'_>) -> Result<()> {
    let signed_uninstaller_dir = signed_uninstaller_dir(ctx);

    // Remove the files generated before so that exactly one file is generated by this run.
    for stale in list_generated_uninstallers(&signed_uninstaller_dir)? {
        fs::remove_file(&stale).with_context(|| format!("removing {}", stale.display()))?;
    }

    let runner = WineRunner::detect()?;

    let iscc = install_inno_setup(ctx, &runner)?;
    let webview_bootstrapper = download_webview2_bootstrapper(ctx)?;

    let mut cmd = inno_setup_command(ctx, &iscc, &webview_bootstrapper, &runner, true)?;

    let printable = cmd.display_command();
    let status = cmd
        .status()
        .with_context(|| format!("running Inno Setup compiler: failed to start ({printable})"))?;

    match status.code() {
        Some(0) => println!("note: the uninstaller in the directory is already signed"),
        // Expected: the uninstaller is generated and waiting for the signature.
        // Whether this is the case is checked by the generated file below.
        Some(2) => {}
        _ => bail!("running Inno Setup compiler: command failed with {status} ({printable})"),
    }

    let generated = list_generated_uninstallers(&signed_uninstaller_dir)?;
    let [generated] = generated.as_slice() else {
        bail!(
            "expected exactly one uninstaller generated in {} but found {}. \
             Inno Setup probably failed for another reason; see the error above",
            signed_uninstaller_dir.display(),
            generated.len()
        );
    };

    let to_sign = uninstaller_to_sign_path(ctx);
    fs::copy(generated, &to_sign)
        .with_context(|| format!("copying {} to {}", generated.display(), to_sign.display()))?;

    println!("created: {}", to_sign.display());
    Ok(())
}

fn put_signed_uninstaller(ctx: &BundleContext<'_>) -> Result<()> {
    let signed_uninstaller_dir = signed_uninstaller_dir(ctx);
    let generated = list_generated_uninstallers(&signed_uninstaller_dir)?;
    let [generated] = generated.as_slice() else {
        bail!(
            "expected exactly one uninstaller in {} but found {}. \
             Run --bundles setup-exe-uninstaller and sign the uninstaller first",
            signed_uninstaller_dir.display(),
            generated.len()
        );
    };

    let signed = uninstaller_to_sign_path(ctx);
    if !signed.is_file() {
        bail!(
            "{} not found. Run --bundles setup-exe-uninstaller and sign the uninstaller first",
            signed.display()
        );
    }

    fs::copy(&signed, generated)
        .with_context(|| format!("copying {} to {}", signed.display(), generated.display()))?;
    Ok(())
}
