/*
 * Copyright (c) 2026 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

//! libxml2 2.14 changed its soname from `libxml2.so.2` to `libxml2.so.16`, and recent distributions
//! stopped shipping `libxml2.so.2` by default. Unity editors built before the change cannot start
//! without it, so we detect that situation and show the ways to fix it.
//!
//! Unity uses only basic tree, parser, and saving API, which `libxml2.so.16` still provides without
//! symbol versions, so a symlink from `libxml2.so.2` to `libxml2.so.16` also works.
//! The Unity editor for Linux is x86_64 only, so we look for x86_64 libraries even on other hosts,
//! which might run Unity with an x86_64 emulator.

use crate::config::Libxml2MissingAction;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::process::Command;
use vrc_get_vpm::version::{ReleaseType, UnityVersion};

// pacman installs packages for the architecture of the system, but the Unity editor is x86_64 only.
#[cfg(all(
    feature = "libxml2-arch-legacy-package",
    target_os = "linux",
    not(target_arch = "x86_64")
))]
compile_error!("libxml2-arch-legacy-package is only for x86_64 Linux");

// dnf installs packages for the architecture of the system, but the Unity editor is x86_64 only.
#[cfg(all(
    feature = "libxml2-dnf-compat-package",
    target_os = "linux",
    not(target_arch = "x86_64")
))]
compile_error!("libxml2-dnf-compat-package is only for x86_64 Linux");

#[cfg(all(feature = "libxml2-bundled", not(target_os = "linux")))]
compile_error!("libxml2-bundled is only for Linux");

// The first version of each release line that no longer needs libxml2.so.2.
// https://discussions.unity.com/t/unity-editor-unable-to-start-on-ubuntu-26-04-lts-due-to-missing-dependency/1719686/4
const FIXED_IN: &[UnityVersion] = &[
    UnityVersion::new_f1(6000, 0, 76),
    UnityVersion::new_f1(6000, 3, 13),
    UnityVersion::new_f1(6000, 4, 1),
    UnityVersion::new(6000, 5, 0, ReleaseType::Beta, 2),
    UnityVersion::new(6000, 6, 0, ReleaseType::Alpha, 2),
];

/// Ways to fix the missing libxml2.so.2, in the recommended order.
// Some ways are only for some features
#[allow(dead_code)]
#[derive(Serialize, specta::Type, Debug, Clone, PartialEq, Eq)]
#[serde(tag = "type")]
pub enum Libxml2Solution {
    PacmanLibxml2Legacy,
    DnfCompatPackage { package: String },
    DebPackage,
    RpmPackage,
    ManualSymlink { command: String },
    Bundled,
}

#[derive(Serialize, specta::Type, Debug, Clone)]
pub struct SavedLibxml2Package {
    path: String,
    install_command: String,
}

/// Returns the ways to fix if the unity editor will fail to launch because libxml2.so.2 is missing.
pub(super) async fn find_solutions_if_missing(
    version: Option<UnityVersion>,
) -> Option<Vec<Libxml2Solution>> {
    if super::fixed_in(version, FIXED_IN) {
        return None;
    }
    let detected = detect_libxml2().await;
    if detected.so2_found {
        return None;
    }
    // Without x86_64 libxml2.so.16, we cannot know what x86_64 Unity sees, e.g. in an emulator
    // with its own x86_64 root filesystem.
    let so16 = detected.so16?;
    let so16_dir = so16.parent()?;

    let probes = Probes {
        usr_writable: !crate::os::is_read_only_mount(Path::new("/usr")),
        so16_dir,
        so16_dir_writable: !crate::os::is_read_only_mount(so16_dir),
        #[cfg(feature = "libxml2-arch-legacy-package")]
        pacman_has_legacy: pacman_has_libxml2_legacy().await,
        #[cfg(feature = "libxml2-dnf-compat-package")]
        dnf_compat_package: dnf_package_providing_libxml2().await,
        #[cfg(feature = "libxml2-deb-package")]
        deb_installable: deb_package::installable(&so16).await,
        #[cfg(feature = "libxml2-rpm-package")]
        rpm_installable: rpm_package::installable(&so16).await,
    };
    Some(solutions(&probes))
}

/// The directory to add to `LD_LIBRARY_PATH` when launching Unity, if the bundled libxml2 is used.
/// The bundled one is used only when the system lacks libxml2.so.2 since the system one is preferred.
#[cfg(target_os = "linux")]
pub async fn libxml2_library_dir_for_launch(
    libxml2_action: Libxml2MissingAction,
) -> Option<PathBuf> {
    #[cfg(feature = "libxml2-bundled")]
    if effective_libxml2_action(libxml2_action) == Libxml2MissingAction::UseBundled
        && bundled::is_missing().await
    {
        match bundled::prepare().await {
            Ok(dir) => return Some(dir),
            Err(e) => log::error!("preparing the bundled libxml2: {e}"),
        }
    }
    let _ = libxml2_action;
    None
}

/// UseBundled cannot work if this build does not bundle libxml2, so we ask the user instead.\
pub(crate) fn effective_libxml2_action(action: Libxml2MissingAction) -> Libxml2MissingAction {
    match action {
        Libxml2MissingAction::UseBundled if !bundled_available() => Libxml2MissingAction::Ask,
        action => action,
    }
}

pub fn bundled_available() -> bool {
    cfg!(feature = "libxml2-bundled")
}

struct Probes<'a> {
    // Only package managers need writable /usr, which are optional features
    #[allow(dead_code)]
    usr_writable: bool,
    so16_dir: &'a Path,
    so16_dir_writable: bool,
    #[cfg(feature = "libxml2-arch-legacy-package")]
    pacman_has_legacy: bool,
    #[cfg(feature = "libxml2-dnf-compat-package")]
    dnf_compat_package: Option<String>,
    #[cfg(feature = "libxml2-deb-package")]
    deb_installable: bool,
    #[cfg(feature = "libxml2-rpm-package")]
    rpm_installable: bool,
}

fn solutions(probes: &Probes) -> Vec<Libxml2Solution> {
    let mut solutions = Vec::new();
    // Symlinks are not suggested if a proper package is available
    #[allow(unused_mut)]
    let mut use_symlink = true;
    #[cfg(feature = "libxml2-arch-legacy-package")]
    if probes.pacman_has_legacy && probes.usr_writable {
        solutions.push(Libxml2Solution::PacmanLibxml2Legacy);
        use_symlink = false;
    }
    #[cfg(feature = "libxml2-dnf-compat-package")]
    if let Some(package) = &probes.dnf_compat_package
        && probes.usr_writable
    {
        solutions.push(Libxml2Solution::DnfCompatPackage {
            package: package.clone(),
        });
        use_symlink = false;
    }
    #[cfg(feature = "libxml2-deb-package")]
    if use_symlink
        && probes.deb_installable
        && probes.usr_writable
        && probes.so16_dir == Path::new(deb_package::LIBRARY_DIR)
    {
        solutions.push(Libxml2Solution::DebPackage);
    }
    #[cfg(feature = "libxml2-rpm-package")]
    if use_symlink
        && probes.rpm_installable
        && probes.usr_writable
        && probes.so16_dir == Path::new(rpm_package::LIBRARY_DIR)
    {
        solutions.push(Libxml2Solution::RpmPackage);
    }
    #[cfg(feature = "libxml2-bundled")]
    solutions.push(Libxml2Solution::Bundled);
    if use_symlink && probes.so16_dir_writable {
        solutions.push(Libxml2Solution::ManualSymlink {
            command: format!(
                "sudo ln -s libxml2.so.16 {}",
                shell_quote(&probes.so16_dir.join("libxml2.so.2"))
            ),
        });
    }
    solutions
}

struct DetectedLibxml2 {
    so2_found: bool,
    /// libxml2.so.16 with the canonical directory. Not detected if libxml2.so.2 is found.
    so16: Option<PathBuf>,
}

/// Once libxml2.so.2 is found, we skip running ldconfig on later launches.
static SO2_FOUND: AtomicBool = AtomicBool::new(false);

async fn detect_libxml2() -> DetectedLibxml2 {
    if SO2_FOUND.load(Ordering::Relaxed) {
        return DetectedLibxml2 {
            so2_found: true,
            so16: None,
        };
    }
    let libraries = X86_64Libraries::load().await;
    let so16 = match libraries.find("libxml2.so.16").await {
        Some(library) => canonical_library_path(&library).await,
        None => None,
    };

    let mut so2_found = libraries.find("libxml2.so.2").await.is_some();
    // A symlink to libxml2.so.16 is not listed in the ldconfig cache as libxml2.so.2
    // since the cache uses the soname, but the dynamic loader still finds it in the directory.
    if !so2_found && let Some(so16) = &so16 {
        so2_found = tokio::fs::try_exists(so16.with_file_name("libxml2.so.2"))
            .await
            .unwrap_or(false);
    }
    if so2_found {
        SO2_FOUND.store(true, Ordering::Relaxed);
    }
    DetectedLibxml2 { so2_found, so16 }
}

struct X86_64Libraries {
    ldconfig_cache: Option<String>,
}

impl X86_64Libraries {
    // ldconfig might not list x86_64 libraries on other hosts, so we also look at common directories.
    const DIRS: &[&str] = &["/usr/lib/x86_64-linux-gnu", "/usr/lib64", "/usr/lib"];

    async fn load() -> Self {
        for ldconfig in ["ldconfig", "/sbin/ldconfig", "/usr/sbin/ldconfig"] {
            let Ok(output) = Command::new(ldconfig).arg("-p").output().await else {
                continue;
            };
            if output.status.success()
                && let Ok(cache) = String::from_utf8(output.stdout)
            {
                return Self {
                    ldconfig_cache: Some(cache),
                };
            }
        }
        Self {
            ldconfig_cache: None,
        }
    }

    async fn find(&self, soname: &str) -> Option<PathBuf> {
        if let Some(cache) = &self.ldconfig_cache
            && let Some(path) = find_in_ldconfig_cache(cache, soname)
        {
            return Some(path);
        }
        for dir in Self::DIRS {
            let path = Path::new(dir).join(soname);
            if is_x86_64_elf(&path).await {
                return Some(path);
            }
        }
        None
    }
}

fn find_in_ldconfig_cache(cache: &str, soname: &str) -> Option<PathBuf> {
    // format: `\tlibxml2.so.2 (libc6,x86-64) => /usr/lib/x86_64-linux-gnu/libxml2.so.2`
    cache.lines().find_map(|line| {
        let (key, path) = line.trim().split_once(" => ")?;
        let (name, flags) = key.split_once(' ')?;
        (name == soname && flags.contains("x86-64")).then(|| PathBuf::from(path))
    })
}

async fn is_x86_64_elf(path: &Path) -> bool {
    use tokio::io::AsyncReadExt;
    let mut header = [0u8; 20];
    match tokio::fs::File::open(path).await {
        Ok(mut file) => file.read_exact(&mut header).await.is_ok() && is_x86_64_elf_header(&header),
        Err(_) => false,
    }
}

fn is_x86_64_elf_header(header: &[u8; 20]) -> bool {
    const ELFCLASS64: u8 = 2;
    const ELFDATA2LSB: u8 = 1;
    const EM_X86_64: u16 = 62;
    header.starts_with(b"\x7fELF")
        && header[4] == ELFCLASS64
        && header[5] == ELFDATA2LSB
        && u16::from_le_bytes([header[18], header[19]]) == EM_X86_64
}

/// Canonicalizes the directory so that the symlink is placed on `/usr/lib/...` even if
/// ldconfig reports it via the `/lib -> /usr/lib` merged-usr symlink.
/// The file itself is not canonicalized since it's a symlink to the versioned file name.
async fn canonical_library_path(library: &Path) -> Option<PathBuf> {
    let dir = tokio::fs::canonicalize(library.parent()?).await.ok()?;
    Some(dir.join(library.file_name()?))
}

#[cfg(feature = "libxml2-arch-legacy-package")]
async fn pacman_has_libxml2_legacy() -> bool {
    Command::new("pacman")
        .args(["-Si", "libxml2-legacy"])
        .output()
        .await
        .is_ok_and(|output| output.status.success())
}

/// The package in the repositories of dnf that provides libxml2.so.2, like libxml2_2.13 on Fedora.
#[cfg(feature = "libxml2-dnf-compat-package")]
async fn dnf_package_providing_libxml2() -> Option<String> {
    // --cacheonly not to wait for downloading the metadata. The cache usually exists since
    // dnf-makecache.timer is enabled by default and installing packages also creates it.
    let output = Command::new("dnf")
        .args(["-q", "--cacheonly", "repoquery", "--whatprovides"])
        .arg("libxml2.so.2()(64bit)")
        .args(["--qf", "%{name}\\n"])
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8(output.stdout).ok()?;
    let name = stdout
        .lines()
        .map(str::trim)
        .find(|name| !name.is_empty())?;
    Some(name.to_owned())
}

/// Saves a package built by build.rs to install with the returned command.
#[cfg(any(feature = "libxml2-deb-package", feature = "libxml2-rpm-package"))]
async fn save_to_temp(
    built_path: &str,
    bytes: &[u8],
    installer: &str,
) -> std::io::Result<SavedLibxml2Package> {
    let file_name = Path::new(built_path)
        .file_name()
        .ok_or_else(|| std::io::Error::other("package has no file name"))?;
    let path = std::env::temp_dir().join(file_name);
    tokio::fs::write(&path, bytes).await?;
    Ok(SavedLibxml2Package {
        install_command: format!("{installer} {}", shell_quote(&path)),
        path: path.to_string_lossy().into_owned(),
    })
}

/// The .deb package that provides libxml2.so.2 as a symlink to libxml2.so.16
#[cfg(feature = "libxml2-deb-package")]
pub mod deb_package {
    use super::*;
    use std::io;

    // Where the package places the symlink. Keep in sync with build.rs.
    pub(super) const LIBRARY_DIR: &str = "/usr/lib/x86_64-linux-gnu";
    const BUILT_PATH: &str = env!("LIBXML2_DEB_PATH");
    const BYTES: &[u8] = include_bytes!(env!("LIBXML2_DEB_PATH"));
    const DEPENDS: &str = env!("LIBXML2_DEB_DEPENDS");

    /// The package can be installed if the package it depends on provides libxml2.so.16.
    pub(super) async fn installable(so16: &Path) -> bool {
        dpkg_owner(so16).await.as_deref() == Some(DEPENDS)
    }

    pub async fn save() -> io::Result<SavedLibxml2Package> {
        save_to_temp(BUILT_PATH, BYTES, "sudo dpkg -i").await
    }

    async fn dpkg_owner(path: &Path) -> Option<String> {
        let output = Command::new("dpkg-query")
            .arg("-S")
            .arg(path)
            .env("LC_ALL", "C")
            .output()
            .await
            .ok()?;
        if !output.status.success() {
            return None;
        }
        parse_dpkg_owner(&String::from_utf8_lossy(&output.stdout))
    }

    fn parse_dpkg_owner(output: &str) -> Option<String> {
        // format: `libxml2-16:amd64: /usr/lib/x86_64-linux-gnu/libxml2.so.16`
        let (packages, _) = output.lines().next()?.split_once(": ")?;
        let package = packages.split(", ").next()?;
        let package = package.split_once(':').map_or(package, |(name, _)| name);
        Some(package.to_string())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn dpkg_owner() {
            assert_eq!(
                parse_dpkg_owner("libxml2-16:amd64: /usr/lib/x86_64-linux-gnu/libxml2.so.16\n"),
                Some("libxml2-16".into())
            );
            assert_eq!(
                parse_dpkg_owner("libfoo: /usr/lib/libfoo.so\n"),
                Some("libfoo".into())
            );
        }

        #[test]
        fn layout() {
            let deb = BYTES;
            assert!(deb.starts_with(b"!<arch>\n"));

            let mut members = Vec::new();
            let mut rest = &deb[8..];
            while !rest.is_empty() {
                let header = std::str::from_utf8(&rest[..60]).unwrap();
                assert!(header.ends_with("`\n"));
                let name = header[..16].trim_end().to_string();
                let size: usize = header[48..58].trim_end().parse().unwrap();
                members.push((name, rest[60..60 + size].to_vec()));
                rest = &rest[60 + size + size % 2..];
            }
            let names: Vec<_> = members.iter().map(|(n, _)| n.as_str()).collect();
            assert_eq!(names, ["debian-binary", "control.tar.gz", "data.tar.gz"]);
            assert_eq!(members[0].1, b"2.0\n");

            let read_tar = |data: &[u8]| {
                let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(data));
                archive
                    .entries()
                    .unwrap()
                    .map(|e| {
                        let mut e = e.unwrap();
                        let path = e.path().unwrap().to_string_lossy().into_owned();
                        let link = e
                            .link_name()
                            .unwrap()
                            .map(|l| l.to_string_lossy().into_owned());
                        let mut content = String::new();
                        io::Read::read_to_string(&mut e, &mut content).unwrap();
                        (path, link, content)
                    })
                    .collect::<Vec<_>>()
            };

            let control = read_tar(&members[1].1);
            let (_, _, control) = control.iter().find(|(p, _, _)| p == "./control").unwrap();
            assert!(control.contains(&format!("Depends: {DEPENDS}\n")));
            assert!(control.contains("Provides: libxml2\n"));

            let data = read_tar(&members[2].1);
            let paths: Vec<_> = data.iter().map(|(p, _, _)| p.as_str()).collect();
            assert_eq!(
                paths,
                [
                    "./",
                    "./usr/",
                    "./usr/lib/",
                    "./usr/lib/x86_64-linux-gnu/",
                    "./usr/lib/x86_64-linux-gnu/libxml2.so.2"
                ]
            );
            assert_eq!(data[4].1.as_deref(), Some("libxml2.so.16"));
        }
    }
}

/// The .rpm package that provides libxml2.so.2 as a symlink to libxml2.so.16
#[cfg(feature = "libxml2-rpm-package")]
pub mod rpm_package {
    use super::*;
    use std::io;

    // Where the package places the symlink. Keep in sync with build.rs.
    pub(super) const LIBRARY_DIR: &str = "/usr/lib64";
    const BUILT_PATH: &str = env!("LIBXML2_RPM_PATH");
    const BYTES: &[u8] = include_bytes!(env!("LIBXML2_RPM_PATH"));

    /// The package requires libxml2.so.16 by its soname, so rpm managing it is enough.
    pub(super) async fn installable(so16: &Path) -> bool {
        Command::new("rpm")
            .arg("-qf")
            .arg(so16)
            .output()
            .await
            .is_ok_and(|output| output.status.success())
    }

    pub async fn save() -> io::Result<SavedLibxml2Package> {
        // Recent rpm refuses packages without signatures, and our package is not signed
        save_to_temp(BUILT_PATH, BYTES, "sudo rpm -i --nosignature").await
    }
}

/// libxml2.so.2 built by build.rs, used with `LD_LIBRARY_PATH` when ALCOM launches Unity
#[cfg(feature = "libxml2-bundled")]
pub mod bundled {
    use super::*;
    use std::io;

    const LIBRARY: &[u8] = include_bytes!(env!("LIBXML2_BUNDLED_PATH"));

    /// Whether x86_64 libxml2.so.2 is missing, regardless of the Unity version.
    pub async fn is_missing() -> bool {
        !detect_libxml2().await.so2_found
    }

    /// Extracts the bundled libxml2.so.2 and returns the directory to add to `LD_LIBRARY_PATH`.
    ///
    /// The library is copied out of the executable so that Unity keeps working after ALCOM exits,
    /// and the directory contains nothing else so that Unity does not see unrelated libraries.
    pub async fn prepare() -> io::Result<PathBuf> {
        // The path is the same for all ALCOM versions, and the library is never removed, since
        // Unity and its subprocesses started later keep using this path through LD_LIBRARY_PATH.
        let dir = base_dir()?.join("alcom/libxml2");
        let library = dir.join("libxml2.so.2");

        if tokio::fs::read(&library).await.ok().as_deref() != Some(LIBRARY) {
            tokio::fs::create_dir_all(&dir).await?;
            // Replacing with rename keeps the old file for processes using it, and no process sees
            // a partially written library. Any libxml2.so.2 works for Unity since the ABI is kept.
            let temp = dir.join(format!("libxml2.so.2.{}.tmp", std::process::id()));
            tokio::fs::write(&temp, LIBRARY).await?;
            tokio::fs::rename(&temp, &library).await?;
        }
        // The XDG spec allows removing files in `$XDG_RUNTIME_DIR` not accessed for 6 hours
        // unless the sticky bit is set.
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::Permissions::from_mode(0o1755);
            let _ = tokio::fs::set_permissions(&library, mode).await;
        }

        Ok(dir)
    }

    /// `$XDG_RUNTIME_DIR` is preferred since it's private and cleared on logout.
    /// `$XDG_STATE_HOME` is used if it's not available or cannot load libraries from.
    fn base_dir() -> io::Result<PathBuf> {
        let absolute = |name: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
        };
        if let Some(runtime) = absolute("XDG_RUNTIME_DIR")
            && runtime.is_dir()
            && !crate::os::is_noexec(&runtime)
        {
            return Ok(runtime);
        }
        absolute("XDG_STATE_HOME")
            .or_else(|| absolute("HOME").map(|home| home.join(".local/state")))
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set"))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn library() {
            assert!(is_x86_64_elf_header(LIBRARY[..20].try_into().unwrap()));
            let contains = |needle: &[u8]| LIBRARY.windows(needle.len()).any(|w| w == needle);
            // the soname and the symbol version Unity requires
            assert!(contains(b"libxml2.so.2\0"));
            assert!(contains(b"LIBXML2_2.4.30\0"));
        }
    }
}

fn shell_quote(path: &Path) -> String {
    let path = path.to_string_lossy();
    if path
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "/._-+".contains(c))
    {
        path.into_owned()
    } else {
        format!("'{}'", path.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_versions() {
        let needs = |v: &str| !super::super::fixed_in(UnityVersion::parse(v), FIXED_IN);
        assert!(needs("2019.4.31f1"));
        assert!(needs("2022.3.22f1"));
        assert!(needs("2022.3.62f1c1"));
        assert!(needs("6000.0.75f1"));
        assert!(!needs("6000.0.76f1"));
        assert!(!needs("6000.0.76f1c1"));
        assert!(needs("6000.1.17f1"));
        assert!(needs("6000.2.10f1"));
        assert!(needs("6000.3.12f1"));
        assert!(!needs("6000.3.13f1"));
        assert!(needs("6000.4.0f1"));
        assert!(!needs("6000.4.1f1"));
        assert!(needs("6000.5.0b1"));
        assert!(!needs("6000.5.0b2"));
        assert!(!needs("6000.5.0f1"));
        assert!(needs("6000.6.0a1"));
        assert!(!needs("6000.6.0a2"));
        assert!(!needs("6000.7.0a1"));
        assert!(!needs("6001.0.0a1"));
    }

    #[test]
    fn ldconfig_cache() {
        let cache = "\
1234 libs found in cache `/etc/ld.so.cache'
\tlibxml2.so.16 (libc6,x86-64) => /lib/x86_64-linux-gnu/libxml2.so.16
\tlibxml2.so.2 (libc6) => /lib/i386-linux-gnu/libxml2.so.2
Cache generated by: ldconfig (GNU libc) stable release version 2.42
";
        assert_eq!(
            find_in_ldconfig_cache(cache, "libxml2.so.16"),
            Some(PathBuf::from("/lib/x86_64-linux-gnu/libxml2.so.16"))
        );
        assert_eq!(find_in_ldconfig_cache(cache, "libxml2.so.2"), None);
        assert_eq!(find_in_ldconfig_cache(cache, "libxml2.so"), None);
    }

    #[test]
    fn elf_header() {
        let mut header = [0u8; 20];
        header[..6].copy_from_slice(b"\x7fELF\x02\x01");
        header[18..].copy_from_slice(&62u16.to_le_bytes());
        assert!(is_x86_64_elf_header(&header));
        // aarch64
        header[18..].copy_from_slice(&183u16.to_le_bytes());
        assert!(!is_x86_64_elf_header(&header));
        // 32-bit
        header[18..].copy_from_slice(&62u16.to_le_bytes());
        header[4] = 1;
        assert!(!is_x86_64_elf_header(&header));
        assert!(!is_x86_64_elf_header(&[0; 20]));
    }

    fn probes(so16_dir: &Path) -> Probes<'_> {
        Probes {
            usr_writable: true,
            so16_dir,
            so16_dir_writable: true,
            #[cfg(feature = "libxml2-arch-legacy-package")]
            pacman_has_legacy: false,
            #[cfg(feature = "libxml2-dnf-compat-package")]
            dnf_compat_package: None,
            #[cfg(feature = "libxml2-deb-package")]
            deb_installable: false,
            #[cfg(feature = "libxml2-rpm-package")]
            rpm_installable: false,
        }
    }

    fn symlink(dir: &str) -> Libxml2Solution {
        Libxml2Solution::ManualSymlink {
            command: format!("sudo ln -s libxml2.so.16 {dir}/libxml2.so.2"),
        }
    }

    /// The bundled libxml2 comes right before the manual symlink, the last way, if it's built in.
    fn with_bundled(solutions: Vec<Libxml2Solution>) -> Vec<Libxml2Solution> {
        cfg_select! {
            feature = "libxml2-bundled" => {
                let mut solutions = solutions;
                let index = solutions
                    .iter()
                    .position(|solution| matches!(solution, Libxml2Solution::ManualSymlink { .. }))
                    .unwrap_or(solutions.len());
                solutions.insert(index, Libxml2Solution::Bundled);
                solutions
            }
            _ => { solutions }
        }
    }

    #[test]
    fn solution_list() {
        assert_eq!(
            solutions(&probes(Path::new("/usr/lib/x86_64-linux-gnu"))),
            with_bundled(vec![symlink("/usr/lib/x86_64-linux-gnu")])
        );
        // read-only /usr, like rpm-ostree based or SteamOS
        assert_eq!(
            solutions(&Probes {
                usr_writable: false,
                so16_dir_writable: false,
                ..probes(Path::new("/usr/lib64"))
            }),
            with_bundled(vec![])
        );
    }

    #[cfg(feature = "libxml2-arch-legacy-package")]
    #[test]
    fn solution_list_pacman() {
        assert_eq!(
            solutions(&Probes {
                pacman_has_legacy: true,
                ..probes(Path::new("/usr/lib"))
            }),
            with_bundled(vec![Libxml2Solution::PacmanLibxml2Legacy])
        );
        assert_eq!(
            solutions(&Probes {
                pacman_has_legacy: true,
                usr_writable: false,
                so16_dir_writable: false,
                ..probes(Path::new("/usr/lib"))
            }),
            with_bundled(vec![])
        );
    }

    #[cfg(feature = "libxml2-dnf-compat-package")]
    #[test]
    fn solution_list_dnf() {
        let package = || Some("libxml2_2.13".to_owned());
        assert_eq!(
            solutions(&Probes {
                dnf_compat_package: package(),
                ..probes(Path::new("/usr/lib64"))
            }),
            with_bundled(vec![Libxml2Solution::DnfCompatPackage {
                package: "libxml2_2.13".into()
            }])
        );
        // read-only /usr, like rpm-ostree based
        assert_eq!(
            solutions(&Probes {
                dnf_compat_package: package(),
                usr_writable: false,
                so16_dir_writable: false,
                ..probes(Path::new("/usr/lib64"))
            }),
            with_bundled(vec![])
        );
    }

    #[cfg(feature = "libxml2-deb-package")]
    #[test]
    fn solution_list_deb() {
        let debian = Path::new(deb_package::LIBRARY_DIR);
        assert_eq!(
            solutions(&Probes {
                deb_installable: true,
                ..probes(debian)
            }),
            with_bundled(vec![
                Libxml2Solution::DebPackage,
                symlink("/usr/lib/x86_64-linux-gnu"),
            ])
        );
        // the package is for the directory dpkg installs libxml2.so.16 to
        assert_eq!(
            solutions(&Probes {
                deb_installable: true,
                ..probes(Path::new("/opt/lib"))
            }),
            with_bundled(vec![symlink("/opt/lib")])
        );
    }

    #[cfg(feature = "libxml2-rpm-package")]
    #[test]
    fn solution_list_rpm() {
        let fedora = Path::new(rpm_package::LIBRARY_DIR);
        assert_eq!(
            solutions(&Probes {
                rpm_installable: true,
                ..probes(fedora)
            }),
            with_bundled(vec![Libxml2Solution::RpmPackage, symlink("/usr/lib64")])
        );
        // read-only /usr, like rpm-ostree based
        assert_eq!(
            solutions(&Probes {
                rpm_installable: true,
                usr_writable: false,
                so16_dir_writable: false,
                ..probes(fedora)
            }),
            with_bundled(vec![])
        );
    }

    #[test]
    fn quote() {
        assert_eq!(
            shell_quote(Path::new("/tmp/a_b-1.0.deb")),
            "/tmp/a_b-1.0.deb"
        );
        assert_eq!(shell_quote(Path::new("/tmp/a b")), "'/tmp/a b'");
        assert_eq!(shell_quote(Path::new("/tmp/a'b")), r"'/tmp/a'\''b'");
    }
}
