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
    ManualSymlink { command: String },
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
    };
    Some(solutions(&probes))
}

struct Probes<'a> {
    // Only package managers need writable /usr, which are optional features
    #[allow(dead_code)]
    usr_writable: bool,
    so16_dir: &'a Path,
    so16_dir_writable: bool,
    #[cfg(feature = "libxml2-arch-legacy-package")]
    pacman_has_legacy: bool,
}

fn solutions(probes: &Probes) -> Vec<Libxml2Solution> {
    let mut solutions = Vec::new();
    #[cfg(feature = "libxml2-arch-legacy-package")]
    if probes.pacman_has_legacy && probes.usr_writable {
        solutions.push(Libxml2Solution::PacmanLibxml2Legacy);
    }
    if probes.so16_dir_writable {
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
        }
    }

    fn symlink(dir: &str) -> Libxml2Solution {
        Libxml2Solution::ManualSymlink {
            command: format!("sudo ln -s libxml2.so.16 {dir}/libxml2.so.2"),
        }
    }

    #[test]
    fn solution_list() {
        assert_eq!(
            solutions(&probes(Path::new("/usr/lib/x86_64-linux-gnu"))),
            vec![symlink("/usr/lib/x86_64-linux-gnu")]
        );
        // read-only /usr, like rpm-ostree based or SteamOS
        assert_eq!(
            solutions(&Probes {
                usr_writable: false,
                so16_dir_writable: false,
                ..probes(Path::new("/usr/lib64"))
            }),
            vec![]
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
            vec![Libxml2Solution::PacmanLibxml2Legacy, symlink("/usr/lib")]
        );
        assert_eq!(
            solutions(&Probes {
                pacman_has_legacy: true,
                usr_writable: false,
                so16_dir_writable: false,
                ..probes(Path::new("/usr/lib"))
            }),
            vec![]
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
