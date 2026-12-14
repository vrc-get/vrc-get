/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

#![allow(dead_code)]

use crate::utils::rustc::rustc_host_triple;
use std::io::IoSlice;
use std::path::{Path, PathBuf};
use std::{fs, io};

pub mod cargo;
pub mod cli;
pub mod command;
pub mod dpkg;
pub mod ds_store;
pub mod elf;
mod http;
pub mod rustc;
pub mod tar;

pub trait MayOption<T> {
    fn into_option(self) -> Option<T>;
}

impl<T> MayOption<T> for Option<T> {
    fn into_option(self) -> Option<T> {
        self
    }
}

impl<T> MayOption<T> for T {
    fn into_option(self) -> Option<T> {
        Some(self)
    }
}

pub fn build_target<'a>(target: impl MayOption<&'a str>) -> &'a str {
    let host_triple = rustc_host_triple();
    target.into_option().unwrap_or(host_triple)
}

pub fn build_dir<'a>(target: impl MayOption<&'a str>, profile: &str) -> PathBuf {
    let target_dir = cargo::target_directory();
    // https://github.com/rust-lang/cargo/blob/b54fe551a982d75d299e0d54daeac70cb854eef0/src/cargo/core/profiles.rs#L119
    // built-in profiles have different dir name
    let profile_dir = match profile {
        "dev" => "debug",
        "test" => "debug",
        "bench" => "release",
        _ => profile,
    };

    match target.into_option() {
        None => target_dir.join(profile_dir),
        Some(target) => target_dir.join(target).join(profile_dir),
    }
}

pub struct BuildProfile {
    release: bool,
    profile: Option<String>,
}

impl BuildProfile {
    /// The options to build `BuildProfile`. Use this in `cli::Spec::options`.
    pub const OPTIONS: &'static [cli::Opt] = cli::options! {
        /// Alias for --profile release
        flag("release");
        /// Builds for specified profile. dev profile is used by default
        value("profile", "PROFILE");
    };

    pub fn from_matches(matches: &cli::Matches) -> Result<Self, cli::Error> {
        let release = matches.flag("release");
        let profile = matches.value("profile")?;
        if release && profile.is_some() {
            return Err(cli::Error::usage(
                "--release and --profile cannot be used at the same time",
            ));
        }
        Ok(Self { release, profile })
    }
}

impl BuildProfile {
    pub fn with_default<'a>(&'a self, default: &'a str) -> &'a str {
        if self.release {
            "release"
        } else if let Some(profile) = &self.profile {
            profile
        } else {
            default
        }
    }

    pub fn name(&self) -> &str {
        self.with_default("dev")
    }
}

/// Make a file executable (mode 755).
pub fn make_executable(path: &Path) -> anyhow::Result<()> {
    cfg_select! {
        unix => {
            use std::os::unix::fs::PermissionsExt;
            use anyhow::Context;
            fs::set_permissions(path, fs::Permissions::from_mode(0o755))
                .with_context(|| format!("chmod 755 {}", path.display()))
        }
        _ => {
            let _ = path;
            Ok(())
        }
    }
}

pub fn estimated_dir_size(path: &Path) -> Option<u64> {
    let mut total = 0u64;
    for entry in fs::read_dir(path).ok()? {
        let Ok(entry) = entry else {
            continue;
        };
        if let Ok(meta) = entry.metadata() {
            if meta.is_dir() {
                total += estimated_dir_size(&entry.path()).unwrap_or(0);
            } else {
                total += meta.len();
            }
        }
    }
    Some(total)
}

pub struct CountingIo<T> {
    count: u64,
    inner: T,
}

impl<T> CountingIo<T> {
    pub fn new(inner: T) -> Self {
        Self { count: 0, inner }
    }

    pub fn count(&self) -> u64 {
        self.count
    }

    pub fn inner(&self) -> &T {
        &self.inner
    }

    pub fn inner_mut(&mut self) -> &mut T {
        &mut self.inner
    }

    pub fn into_inner(self) -> T {
        self.inner
    }
}

impl<T: io::Write> io::Write for CountingIo<T> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner.write(buf).inspect(|&x| {
            self.count += x as u64;
        })
    }

    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> io::Result<usize> {
        self.inner.write_vectored(bufs).inspect(|&x| {
            self.count += x as u64;
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// Download a file from `url` to `dest`, skipping if the file already exists.
pub fn download_file_cached(url: &str, dest: &Path, what: &str) -> anyhow::Result<()> {
    if dest.is_file() {
        println!("cached: {}", dest.display());
        return Ok(());
    }
    fs::create_dir_all(dest.parent().unwrap())?;

    http::download_file(url, dest, what)?;

    println!("downloaded: {}", dest.display());
    Ok(())
}

#[allow(clippy::iter_nth_zero)] // actually we're accessing 0th element
pub fn target_arch(target: &str) -> &str {
    target.split('-').nth(0).unwrap()
}

pub fn replace_arch(tuple: &str, arch: &str) -> String {
    let hyphen = tuple.find('-').unwrap_or(tuple.len());
    format!("{}{}", arch, &tuple[hyphen..])
}

pub fn target_vendor(target: &str) -> &str {
    target.split('-').nth(1).unwrap_or("unknown")
}

pub fn target_os(target: &str) -> &str {
    target.split('-').nth(2).unwrap_or("none")
}

pub fn target_abi(target: &str) -> &str {
    target.split('-').nth(3).unwrap_or("none")
}
