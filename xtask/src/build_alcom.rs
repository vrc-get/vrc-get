/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use crate::utils;
use crate::utils::cli;
use crate::utils::command::{CommandExt, create_command};
use crate::utils::{build_dir, build_target, replace_arch, target_arch};
use anyhow::{Context, Result, bail};
use itertools::Itertools;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;

static SPEC: cli::Spec = cli::Spec {
    name: "build-alcom",
    about: cli::about! {
        /// Builds the ALCOM binary using `cargo build`.
        ///
        /// When targeting `universal-apple-darwin`, both `aarch64-apple-darwin` and
        /// `x86_64-apple-darwin` are compiled and then combined with `lipo`.
    },
    options: &[
        cli::options! {
            /// Target triple (e.g. `universal-apple-darwin`, `x86_64-unknown-linux-gnu`).
            ///
            /// Defaults to the host triple.
            value("target", "TARGET");
        },
        utils::BuildProfile::OPTIONS,
        cli::options! {
            /// Enable verbose cargo output.
            flag("verbose");
            /// Enables self updater of ALCOM. Enabled by default. can be disabled with --no-self-updater.
            ///
            /// With this feature enabled, ALCOM will try to update itself when newer version is released.
            /// When disabled with --no-self-updater, ALCOM still checks for updates but just let user know
            /// newer version is published with optional instruction for your package manager specified with
            /// --updater-instruction-message build option.
            flag("self-updater").negatable();
            /// The message shown when a newer version of ALCOM is published.
            ///
            /// This message will be displayed after the short message indicating that a new version of ALCOM is available.
            /// As of writing, the short message is "A new version of ALCOM is available."
            /// It is recommended to include instructions on how to update ALCOM and how to ask the
            /// package maintainer to update the package.
            ///
            /// You can specify the locale of the message in the form "ja=brewで更新してください".
            /// If ALCOM supports the locale, it will show the corresponding message when the user selects that locale.
            /// If no locale is specified, the message is assumed to be in English.
            /// If messages for other locales are specified, an English message must also be provided.
            value("updater-instruction-message", "UPDATER_INSTRUCTION_MESSAGE");
            /// Suggests installing libxml2-legacy with pacman when Unity needs missing libxml2.so.2 on Linux.
            /// Enabled by default except for non-x86_64 Linux targets, where it's not supported since pacman
            /// installs libxml2-legacy for the target architecture but the Unity editor is x86_64 only.
            /// can be disabled with --no-libxml2-arch-legacy-package.
            ///
            /// This checks if the repositories of pacman have libxml2-legacy like Arch Linux extra repository.
            /// Package builds that are not for pacman should disable this.
            flag("libxml2-arch-legacy-package").negatable();
            /// Suggests installing the package that provides libxml2.so.2 with dnf, like libxml2_2.13 on Fedora,
            /// when Unity needs missing libxml2.so.2 on Linux.
            /// Enabled by default except for non-x86_64 Linux targets, where it's not supported since dnf
            /// installs packages for the target architecture but the Unity editor is x86_64 only.
            /// can be disabled with --no-libxml2-dnf-compat-package.
            ///
            /// This reads the metadata cache of dnf not to wait for downloading, so this suggests nothing
            /// without the cache. Package builds that are not for dnf should disable this.
            flag("libxml2-dnf-compat-package").negatable();
            /// Embeds a .deb package that provides libxml2.so.2 as a symlink to libxml2.so.16,
            /// for Unity that needs missing libxml2.so.2 on Linux.
            ///
            /// This is offered only if dpkg manages libxml2.so.16.
            flag("libxml2-deb-package").negatable();
            /// Embeds a .rpm package that provides libxml2.so.2 as a symlink to libxml2.so.16,
            /// for Unity that needs missing libxml2.so.2 on Linux.
            ///
            /// This is offered only if rpm manages libxml2.so.16.
            flag("libxml2-rpm-package").negatable();
            /// Downloads, builds, and embeds libxml2.so.2 for Unity that needs missing libxml2.so.2 on Linux.
            ///
            /// This needs curl, tar with xz, make, and a C compiler for x86_64 Linux.
            /// On other hosts, x86_64-linux-gnu-gcc is used by default or can be overridden with the CC_x86_64-unknown-linux-gnu environment variable.
            /// To build without network access or with patched libxml2, set LIBXML2_13_SOURCE_TARBALL environment variable
            /// to the source tarball of libxml2 that produces libxml2.so.2. If LIBXML2_13_SOURCE_TARBALL is set, curl won't be used.
            flag("libxml2-bundled").negatable();
            /// Enables devtools for ALCOM frontend.
            ///
            /// This allows debugging frontend with distribution build of ALCOM, but this is only for debugging
            /// purposes. Please do not enable this feature for builds end-user uses.
            flag("devtools").negatable();
        },
    ],
    positionals: &[],
};

pub(super) struct Command {
    target: Option<String>,
    profile: utils::BuildProfile,
    verbose: bool,
    config: BuildConfig,
}

impl cli::Args for Command {
    fn spec() -> &'static cli::Spec {
        &SPEC
    }

    fn from_matches(matches: &cli::Matches) -> Result<Self, cli::Error> {
        let target: Option<String> = matches.value("target")?;
        let target_triple = build_target(target.as_deref());
        let x86_64_or_not_linux =
            target_arch(target_triple) == "x86_64" || !target_triple.contains("-linux-");
        let config = BuildConfig {
            updater: matches.toggle("self-updater", true),
            updater_instruction_message: matches.values("updater-instruction-message")?,
            devtools: matches.toggle("devtools", false),
            libxml2_arch_legacy_package: matches
                .toggle("libxml2-arch-legacy-package", x86_64_or_not_linux),
            libxml2_dnf_compat_package: matches
                .toggle("libxml2-dnf-compat-package", x86_64_or_not_linux),
            libxml2_deb_package: matches.toggle("libxml2-deb-package", false),
            libxml2_rpm_package: matches.toggle("libxml2-rpm-package", false),
            libxml2_bundled: matches.toggle("libxml2-bundled", false),
        };
        if config.updater && !config.updater_instruction_message.is_empty() {
            return Err(cli::Error::usage(
                "--updater-instruction-message requires --no-self-updater",
            ));
        }
        Ok(Self {
            target,
            profile: utils::BuildProfile::from_matches(matches)?,
            verbose: matches.flag("verbose"),
            config,
        })
    }
}

// feature flags for alcom
struct BuildConfig {
    updater: bool,
    updater_instruction_message: Vec<String>,
    devtools: bool,
    libxml2_arch_legacy_package: bool,
    libxml2_dnf_compat_package: bool,
    libxml2_deb_package: bool,
    libxml2_rpm_package: bool,
    libxml2_bundled: bool,
}

impl crate::Command for Command {
    fn run(self) -> Result<i32> {
        let workspace_root = utils::cargo::workspace_root();

        let target_triple = build_target(self.target.as_deref());

        build_web(workspace_root)?;

        if target_arch(target_triple) == "universal" {
            build_cargo(
                workspace_root,
                Some(&replace_arch(target_triple, "x86_64")),
                self.profile.name(),
                &self.config,
                self.verbose,
            )?;
            build_cargo(
                workspace_root,
                Some(&replace_arch(target_triple, "aarch64")),
                self.profile.name(),
                &self.config,
                self.verbose,
            )?;
        } else {
            build_cargo(
                workspace_root,
                self.target.as_deref(),
                self.profile.name(),
                &self.config,
                self.verbose,
            )?;
        }

        if target_triple == "universal-apple-darwin" {
            let out_bin = lipo_universal_binary(self.profile.name())?;
            println!("created universal binary: {}", out_bin.display());
        }

        Ok(0)
    }
}

/// Run `npm run build` to build web part
fn build_web(workspace_root: &Path) -> Result<()> {
    create_command("npm")
        .arg("run")
        .arg("build")
        .current_dir(workspace_root.join("vrc-get-gui"))
        .run_checked("frontend of vrc-get-gui")
}

/// Run `cargo build -p vrc-get-gui` for a single target triple.
fn build_cargo(
    workspace_root: &Path,
    target_triple: Option<&str>,
    profile: &str,
    config: &BuildConfig,
    verbose: bool,
) -> Result<()> {
    let mut cmd = utils::cargo::command();
    cmd.current_dir(workspace_root)
        .arg("build")
        .arg("-p")
        .arg("vrc-get-gui")
        .arg("--profile")
        .arg(profile);

    let mut features = vec!["custom-protocol"];

    if !config.updater {
        features.push("no-self-updater");

        let mut locales = HashMap::new();

        for message in &config.updater_instruction_message {
            let (locale, message) = message.split_once('=').unwrap_or(("en", message));

            if message.trim().is_empty() {
                eprintln!("warning: message for {locale} for is blank. ignoring");
                continue;
            }

            fn normalize_locale(locale: &str) -> String {
                locale.to_ascii_lowercase().replace("_", "-")
            }
            match locales.entry(normalize_locale(locale)) {
                std::collections::hash_map::Entry::Vacant(e) => {
                    e.insert(message);
                }
                std::collections::hash_map::Entry::Occupied(_) => {
                    bail!("--updater-instruction-message specified for {locale} locale twice")
                }
            }
        }

        if locales.is_empty() {
            eprintln!(
                "warning: updater is disabled but no --updater-instruction-message flag was specified"
            );
        } else {
            if !locales.contains_key("en") {
                bail!("--updater-instruction-message specified some locale but not for en");
            }

            cmd.env(
                "ALCOM_UPDATER_DISABLED_MESSAGE",
                serde_json::to_string(&locales)?,
            );
        }
    }

    if config.devtools {
        features.push("devtools");
    }

    if config.libxml2_arch_legacy_package {
        features.push("libxml2-arch-legacy-package");
    }
    if config.libxml2_dnf_compat_package {
        features.push("libxml2-dnf-compat-package");
    }
    if config.libxml2_deb_package {
        features.push("libxml2-deb-package");
    }
    if config.libxml2_rpm_package {
        features.push("libxml2-rpm-package");
    }
    if config.libxml2_bundled {
        features.push("libxml2-bundled");
    }

    cmd.arg("--features").arg(features.iter().join(","));

    if let Some(target) = target_triple {
        cmd.arg("--target").arg(target);
    }

    if verbose {
        cmd.arg("--verbose");
    }

    cmd.run_checked(&format!(
        "building vrc-get-gui for {}",
        target_triple.unwrap_or("native target")
    ))
}

pub fn lipo_universal_binary(profile: &str) -> Result<PathBuf> {
    // Combine the two single-arch binaries into one fat binary.
    let x86_bin = build_dir("x86_64-apple-darwin", profile).join("ALCOM");
    let arm_bin = build_dir("aarch64-apple-darwin", profile).join("ALCOM");

    let out_dir = build_dir("universal-apple-darwin", profile);
    fs::create_dir_all(&out_dir).with_context(|| format!("creating {}", out_dir.display()))?;

    let out_bin = out_dir.join("ALCOM");

    lipo_create(&[&x86_bin, &arm_bin], &out_bin)?;

    Ok(out_bin)
}

/// Create a universal binary from a list of single-arch binaries using `lipo`.
fn lipo_create(inputs: &[&Path], output: &Path) -> Result<()> {
    let mut cmd = ProcessCommand::new("lipo");
    cmd.arg("-create").arg("-output").arg(output);
    for input in inputs {
        cmd.arg(input);
    }
    cmd.run_checked("lipo: creating universal binary")
}
