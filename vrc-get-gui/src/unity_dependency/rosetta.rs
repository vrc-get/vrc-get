/*
 * Copyright (c) 2026 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

//! Older Unity editors are arm64 but launch x86_64-only helpers like UnityPackageManager.
//! macOS does not offer to install Rosetta 2 for those helpers, so Unity freezes at startup.

use std::io;
use std::path::Path;
use tokio::io::AsyncReadExt;
use vrc_get_vpm::version::{ReleaseType, UnityVersion};

// x86_64-only app bundled by xtask/src/bundle_alcom/app.rs. Launching it makes macOS offer to install Rosetta.
const HELPER_APP: &str = "../Helpers/ALCOM Rosetta Helper.app";

// The same file Unity checks for.
const ROSETTA_RUNTIME: &str = "/Library/Apple/usr/lib/libRosettaAot.dylib";

const X86_64_ONLY_REQUIRED_BINARIES: &[&str] =
    &["Contents/Resources/PackageManager/Server/UnityPackageManager"];

// UUM-104562: Unity asks to install Rosetta by itself since these versions.
// The dialog is cancelled in batch mode, so Unity just crashes there.
const UNITY_PROMPTS_ROSETTA_SINCE: &[UnityVersion] = &[
    UnityVersion::new_f1(2022, 3, 63),
    UnityVersion::new_f1(6000, 0, 50),
    UnityVersion::new(6000, 1, 4, ReleaseType::Normal, 1),
    UnityVersion::new(6000, 2, 0, ReleaseType::Beta, 2),
];

const CPU_TYPE_X86_64: i32 = 0x0100_0007;
const CPU_TYPE_ARM64: i32 = 0x0100_000c;

pub async fn install() -> io::Result<()> {
    let exe = std::env::current_exe()?;
    let helper = exe
        .parent()
        .ok_or_else(|| io::Error::other("ALCOM executable has no parent"))?
        .join(HELPER_APP);
    if !helper.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("Rosetta helper not found at {}", helper.display()),
        ));
    }
    match crate::os::launch_app_bundle(&helper).await {
        // Without Rosetta the launch always fails, but macOS asks the user to install Rosetta.
        Err(e) if !Path::new(ROSETTA_RUNTIME).exists() => {
            log::info!("launching the Rosetta helper failed as expected: {e}");
            Ok(())
        }
        result => result,
    }
}

pub(super) async fn is_missing(
    app_path: &Path,
    version: Option<UnityVersion>,
    batch_mode: bool,
) -> bool {
    if !cfg!(target_arch = "aarch64") || Path::new(ROSETTA_RUNTIME).exists() {
        return false;
    }
    if !batch_mode && super::fixed_in(version, UNITY_PROMPTS_ROSETTA_SINCE) {
        return false;
    }

    for relative in X86_64_ONLY_REQUIRED_BINARIES {
        let binary = app_path.join(relative);
        match is_x86_64_only(&binary).await {
            Ok(true) => return true,
            Ok(false) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => log::warn!("failed to check architecture of {binary:?}: {e}"),
        }
    }

    false
}

async fn is_x86_64_only(path: &Path) -> io::Result<bool> {
    let mut header = Vec::new();
    tokio::fs::File::open(path)
        .await?
        .take(4096)
        .read_to_end(&mut header)
        .await?;
    let cpu_types = macho_cpu_types(&header)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "not a Mach-O file"))?;
    Ok(cpu_types.contains(&CPU_TYPE_X86_64) && !cpu_types.contains(&CPU_TYPE_ARM64))
}

fn macho_cpu_types(header: &[u8]) -> Option<Vec<i32>> {
    let be_u32 = |offset: usize| -> Option<u32> {
        Some(u32::from_be_bytes(
            header.get(offset..offset + 4)?.try_into().unwrap(),
        ))
    };
    let le_i32 = |offset: usize| -> Option<i32> {
        Some(i32::from_le_bytes(
            header.get(offset..offset + 4)?.try_into().unwrap(),
        ))
    };

    match be_u32(0)? {
        // MH_MAGIC_64 / MH_MAGIC in little endian
        0xcffa_edfe | 0xcefa_edfe => Some(vec![le_i32(4)?]),
        // FAT_MAGIC / FAT_MAGIC_64; fat headers are big endian
        magic @ (0xcafe_babe | 0xcafe_babf) => {
            let entry_size = if magic == 0xcafe_babe { 20 } else { 32 };
            let count = be_u32(4)? as usize;
            (0..count)
                .map(|i| be_u32(8 + i * entry_size).map(|x| x as i32))
                .collect()
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thin_and_fat_headers() {
        let thin_x64 = [0xcf, 0xfa, 0xed, 0xfe, 0x07, 0, 0, 0x01];
        assert_eq!(macho_cpu_types(&thin_x64), Some(vec![CPU_TYPE_X86_64]));

        let mut fat = vec![0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 2];
        fat.extend([0x01, 0, 0, 0x07]);
        fat.extend([0; 16]);
        fat.extend([0x01, 0, 0, 0x0c]);
        fat.extend([0; 16]);
        assert_eq!(
            macho_cpu_types(&fat),
            Some(vec![CPU_TYPE_X86_64, CPU_TYPE_ARM64])
        );
    }
}
