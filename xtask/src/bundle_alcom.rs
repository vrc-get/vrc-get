/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use crate::utils::cli;
use crate::utils::elf::ElfArch;
use crate::utils::{self, build_dir, build_target, target_os};
use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};

mod app;
mod appimage;
mod dmg;
mod linux;
mod setup_exe;

cli::value_enum! {
    /// Individual bundle artifact that can be produced.
    ///
    /// Pass one or more values to `--bundles` to produce only those artifacts.
    /// If `--bundles` is not specified, all artifacts for the target platform are produced.
    ///
    /// **macOS** artifacts:
    /// - `app` - `ALCOM.app` application bundle
    /// - `dmg` - `ALCOM_<version>_<arch>.dmg` disk image
    /// - `app-updater` - `ALCOM.app.tar.gz` updater payload
    ///
    /// **Linux** artifacts:
    /// - `app-image` - `ALCOM_<version>_<arch>.AppImage`
    /// - `app-image-updater` - `ALCOM_<version>_<arch>.AppImage.tar.gz` updater payload
    /// - `deb` - `ALCOM_<version>_<arch>.deb` Debian package
    /// - `rpm` - `ALCOM-<version>-1.<arch>.rpm` RPM package
    /// - `buildroot` - The package manager independent buildroot for external package managers.
    ///
    /// **Windows** artifacts:
    /// - `setup-exe` - `-setup.exe` for first-time installation
    /// - `setup-exe-uninstaller` - `-uninstaller.e64`, the uninstaller to be signed for `setup-exe`.
    ///   Used with `--signed-uninstaller` of `setup-exe`.
    /// - `exe-updater` - `-updater.exe` for the updater. This includes
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(crate) enum BundleKind {
        // --- macOS ---
        /// ALCOM.app bundle (for universal and aarch64, also builds the Rosetta helper, which requires the x86_64-apple-darwin target)
        App = "app",
        /// Disk image (requires ALCOM.app to already exist in bundle dir)
        Dmg = "dmg",
        /// ALCOM.app.tar.gz updater payload (requires ALCOM.app to already exist)
        AppUpdater = "app-updater",
        // --- Linux ---
        /// AppImage portable image
        AppImage = "appimage",
        /// AppImage.tar.gz updater payload (requires AppImage to already exist)
        AppImageUpdater = "appimage-updater",
        /// Package manager independent buildroot for external package managers
        ///
        /// Unlike dmg depends on app, deb/rpm doesn't depend on this bundle.
        Buildroot = "buildroot",
        // --- Windows ---
        /// Windows setup.exe
        SetupExe = "setup-exe",
        /// Generates only the uninstaller of setup.exe for signing
        SetupExeUninstaller = "setup-exe-uninstaller",

        // deleted
        #[hidden]
        Deb = "deb",
        #[hidden]
        Rpm = "rpm",
        #[hidden]
        SetupExeZip = "setup-exe-zip",
        #[hidden]
        ExeUpdater = "exe-updater",
    }
}

static SPEC: cli::Spec = cli::Spec {
    name: "bundle-alcom",
    about: cli::about! {
        /// Bundles the ALCOM application for the target platform.
        ///
        /// This reimplements the tauri bundler functionality so we do not need to depend on
        /// `tauri bundle` / `tauri-apps/tauri-action` for creating distributable packages.
        ///
        /// Outputs (relative to the profile build directory, e.g. `target/<triple>/release/`):
        ///
        /// **macOS**
        /// - `bundle/macos/ALCOM.app`                       – application bundle
        /// - `bundle/macos/ALCOM.app.tar.gz`               – tarball used by the updater
        /// - `bundle/dmg/ALCOM_<version>_universal.dmg`    – disk image for distribution
        ///
        /// **Linux**
        /// - `bundle/appimage/ALCOM_<version>_amd64.AppImage`                  – portable image
        /// - `bundle/appimage/ALCOM_<version>_amd64.AppImage.tar.gz`           – tarball for updater
        /// - `bundle/deb/ALCOM_<version>_amd64.deb`                            – Debian package
        /// - `bundle/rpm/ALCOM-<version>-1.x86_64.rpm`                         – RPM package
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
            /// Specific bundle artifacts to produce (comma-separated or repeated).
            ///
            /// When not specified, all artifacts for the target platform are produced.
            /// Use this to split the bundling process - e.g. produce only `app` first,
            /// then sign it, then produce `dmg` and `app-updater`.
            value("bundles", "BUNDLES").delimiter(',').possible_values(BundleKind::VALUES);
            /// Output directory for buildroot
            ///
            /// Only valid for buildroot bundle
            value("buildroot", "BUILDROOT");
            /// Use the signed uninstaller for setup-exe bundle
            ///
            /// Only valid for setup-exe bundle. If specified, the uninstaller is embedded with the
            /// signature of `bundle/setup/alcom-uninstaller.e64` in the build directory, and the
            /// command fails if the file is not signed yet.
            /// To get the file to sign, run with `--bundles setup-exe-uninstaller` first,
            /// sign the file in place, then run with `--bundles setup-exe --signed-uninstaller`.
            /// If not specified, the uninstaller is left unsigned.
            flag("signed-uninstaller");
        },
    ],
    positionals: &[],
};

pub(super) struct Command {
    target: Option<String>,
    profile: utils::BuildProfile,
    bundles: Vec<BundleKind>,
    buildroot: Option<PathBuf>,
    signed_uninstaller: bool,
}

impl cli::Args for Command {
    fn spec() -> &'static cli::Spec {
        &SPEC
    }

    fn from_matches(matches: &cli::Matches) -> Result<Self, cli::Error> {
        Ok(Self {
            target: matches.value("target")?,
            profile: utils::BuildProfile::from_matches(matches)?,
            bundles: matches.values("bundles")?,
            buildroot: matches.value("buildroot")?,
            signed_uninstaller: matches.flag("signed-uninstaller"),
        })
    }
}

impl crate::Command for Command {
    fn run(self) -> Result<i32> {
        let ctx = BundleContext::new(self.target.as_deref(), self.profile.name())?;

        let bundles = self.bundles.as_slice();

        if bundles.contains(&BundleKind::Deb) || bundles.contains(&BundleKind::Rpm) {
            bail!(
                "--bundles deb and --bundles rpm are removed. Please use native packaging configuration at vrc-get-gui/bundles"
            )
        }

        if bundles.contains(&BundleKind::SetupExeZip) {
            bail!("--bundles setup-exe-zip is removed. If you want, zip yourself.")
        }

        if bundles.contains(&BundleKind::ExeUpdater) {
            bail!("--bundles exe-updater is removed. Use setup.exe directly.")
        }

        if bundles.is_empty() {
            println!("Note: no bundles are specified");
        }

        if bundles.contains(&BundleKind::App) {
            app::create_app_bundle(&ctx)?;
        }

        if bundles.contains(&BundleKind::AppUpdater) {
            app::create_app_tar_gz(&ctx)?;
        }

        if bundles.contains(&BundleKind::Dmg) {
            dmg::create_dmg(&ctx)?;
        }

        if bundles.contains(&BundleKind::AppImage) {
            appimage::create_appimage(&ctx)?;
        }

        if bundles.contains(&BundleKind::AppImageUpdater) {
            appimage::create_appimage_tar_gz(&ctx)?;
        }

        if bundles.contains(&BundleKind::Buildroot) {
            linux::create_install_build_root(&ctx, self.buildroot.as_deref())?;
        }

        if bundles.contains(&BundleKind::SetupExeUninstaller) {
            setup_exe::create_setup_exe_uninstaller(&ctx)?;
        }

        if bundles.contains(&BundleKind::SetupExe) {
            setup_exe::create_setup_exe(&ctx, self.signed_uninstaller)?;
        }

        Ok(0)
    }
}

/// Shared context passed to every platform bundler.
pub(crate) struct BundleContext<'a> {
    pub workspace_root: &'a Path,
    pub gui_dir: PathBuf,
    pub host_build_dir: &'a Path,
    pub build_dir: PathBuf,
    pub bundle_dir: PathBuf,
    #[allow(dead_code)]
    pub target: Option<&'a str>,
    pub target_tuple: &'a str,
    pub profile: &'a str,
    version: &'static str,
}

impl<'a> BundleContext<'a> {
    pub fn new(target: Option<&'a str>, profile: &'a str) -> Result<Self> {
        let workspace_root = utils::cargo::workspace_root();

        let target_tuple = build_target(target);
        let build_dir = build_dir(target, profile);

        let gui_dir = workspace_root.join("vrc-get-gui");

        let version = utils::cargo::gui_version();

        let bundle_dir = build_dir.join("bundle");

        Ok(BundleContext {
            workspace_root,
            gui_dir,
            host_build_dir: utils::cargo::target_directory(),
            build_dir,
            bundle_dir,
            target,
            target_tuple,
            profile,
            version,
        })
    }

    pub fn version(&self) -> &str {
        self.version
    }

    /// Binary name without extension (e.g. `ALCOM`).
    pub fn binary_name(&self) -> &str {
        "ALCOM"
    }

    /// The human-readable product name.
    pub fn product_name(&self) -> &str {
        "ALCOM"
    }

    /// The machine-readable identifier of the product.
    ///
    /// This is named 'vrc-get-gui' for historical reasons.
    pub fn identifier(&self) -> &str {
        "com.anatawa12.vrc-get-gui"
    }

    /// The simplified copyright notice for this product
    pub fn copyright(&self) -> &str {
        "(c) anatawa12 and other contributors"
    }

    /// Path to the compiled binary in the build directory.
    pub fn binary_path(&self) -> PathBuf {
        if target_os(self.target_tuple) == "windows" {
            self.build_dir.join(format!("{}.exe", self.binary_name()))
        } else {
            self.build_dir.join(self.binary_name())
        }
    }

    /// Path to the compiled binary in the build directory.
    pub fn binary_path_target(&self, target_tuple: &str) -> PathBuf {
        if target_os(target_tuple) == "windows" {
            build_dir(target_tuple, self.profile).join(format!("{}.exe", self.binary_name()))
        } else {
            build_dir(target_tuple, self.profile).join(self.binary_name())
        }
    }

    /// Resolved path of an icon file
    pub fn icon_path(&self, name: &str) -> PathBuf {
        let mut pathbuf = self.gui_dir.join("icons").join(name);
        if pathbuf.extension().is_none() {
            pathbuf.set_extension("png");
        }
        pathbuf
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Create a `.tar.gz` archive at `out_path` containing a single file `src`
/// whose name inside the archive is `archive_name`.
pub(crate) fn create_tar_gz(src: &Path, archive_name: &str, out_path: &Path) -> Result<()> {
    use flate2::Compression;
    use flate2::write::GzEncoder;

    fs::create_dir_all(out_path.parent().unwrap())?;

    let file =
        fs::File::create(out_path).with_context(|| format!("creating {}", out_path.display()))?;
    let gz = GzEncoder::new(file, Compression::best());
    let mut builder = tar::Builder::new(gz);
    builder.follow_symlinks(false);

    if src.is_dir() {
        builder
            .append_dir_all(archive_name, src)
            .with_context(|| format!("appending dir {}", src.display()))?;
    } else {
        builder
            .append_path_with_name(src, archive_name)
            .with_context(|| format!("appending file {}", src.display()))?;
    }

    let gz = builder.into_inner().context("finishing tar archive")?;
    gz.finish().context("finishing gzip stream")?;

    println!("created: {}", out_path.display());
    Ok(())
}

impl BundleContext<'_> {
    // Linux only. We only support building "full" appimage on debian package world.
    pub fn is_debian_like(&self) -> bool {
        utils::dpkg::dpkg_available()
    }

    // dpkg-query --listfiles -- libwebkit2gtk-4.1-0

    pub fn debian_triple(&self) -> String {
        let arch = match self.target_tuple.split_once('-').unwrap().0 {
            "i486" | "i586" | "i686" => "i386", // i386 means x86 32bit
            "armv7" => "arm",                   // arm means any arm 32bit
            // most arch use as-is
            default => default,
        };
        #[allow(clippy::match_single_binding)]
        let abi = match self.target_tuple.rsplit_once('-').unwrap().1 {
            // no known difference
            default => default,
        };
        format!("{arch}-linux-{abi}")
    }

    pub fn dpkg_architecture(&self) -> &'static str {
        match self.target_tuple.split_once('-').unwrap().0 {
            "x86_64" => "amd64",
            "aarch64" => "arm64",
            "i486" | "i586" | "i686" => "i386",
            "armv7" => "armhf",
            arch => panic!("no known dpkg architecture for {arch}"),
        }
    }

    /// Searches like the dynamic loader, skipping files for other architectures than `arch`.
    pub fn find_library(&self, lib_name: &str, arch: ElfArch) -> Option<Vec<String>> {
        let triple = self.debian_triple();

        for o_find_path in [
            "/usr/local/lib/{triple}/",
            "/lib/{triple}/",
            "/usr/lib/{triple}/",
            "/usr/local/lib/",
            "/lib/",
            "/usr/lib/",
            "/usr/{triple}/lib/",
        ] {
            let orig_library_path = o_find_path.replace("{triple}", &triple);
            let Ok(library_path) = fs::canonicalize(&orig_library_path) else {
                continue;
            };
            let mut library_path = library_path.to_string_lossy().into_owned();
            if !library_path.ends_with("/") {
                library_path.push('/');
            }
            library_path.push_str(lib_name);
            if ElfArch::read(Path::new(&library_path)).is_ok_and(|x| x == Some(arch)) {
                let should_add_orig = orig_library_path != library_path;
                let mut paths = vec![library_path];
                if should_add_orig {
                    let mut new_library_path = orig_library_path.clone();
                    new_library_path.push_str(lib_name);
                    paths.push(new_library_path)
                }
                return Some(paths);
            }
        }

        None
    }
}
