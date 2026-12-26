/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

// linux-specific functionality.

use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::unix::prelude::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use arc_swap::ArcSwapOption;
use nix::libc::uname;
use tauri::Manager;

use crate::os::BringUnityToFrontResult;

pub(crate) const CAN_DETECT_UNITY_EDITOR_READY: bool = false;

const USE_WAYLAND_ACTIVATION: bool = true;
const USE_X11_ACTIVATION: bool = true;

#[path = "linux_x11.rs"]
mod linux_x11;

#[path = "linux_wayland.rs"]
mod linux_wayland;

pub(crate) async fn start_command(
    name: &OsStr,
    path: &OsStr,
    args: &[&OsStr],
    options: &crate::os::StartOptions,
) -> io::Result<super::LaunchedProcess> {
    super::start_command_posix(name, path, args, options).await
}

/// Should be called after [`fix_env_variables`] so that the paths are kept.
pub(crate) fn apply_start_options(command: &mut Command, options: &crate::os::StartOptions) {
    command.envs(options.env.iter().map(|(k, v)| (k, v)));
    if let Some(library_dir) = &options.library_dir {
        add_library_path(command, library_dir);
    }
}

/// Appends `dir` to `LD_LIBRARY_PATH`, respecting the value already set to the command.
fn add_library_path(command: &mut Command, dir: &Path) {
    let current = match command
        .get_envs()
        .find(|(name, _)| *name == "LD_LIBRARY_PATH")
    {
        Some((_, value)) => value.map(ToOwned::to_owned),
        None => std::env::var_os("LD_LIBRARY_PATH"),
    };
    let mut value = current
        .filter(|current| !current.is_empty())
        .unwrap_or_default();
    if !value.is_empty() {
        value.push(":");
    }
    value.push(dir);
    command.env("LD_LIBRARY_PATH", value);
}

pub(super) fn bring_unity_to_front(project_path: &Path) -> io::Result<BringUnityToFrontResult> {
    let pids = crate::unity_process::find_unity_process_ids_for_project(project_path);
    if pids.is_empty() {
        return Ok(BringUnityToFrontResult::WindowNotFound);
    }

    if USE_WAYLAND_ACTIVATION && std::env::var_os("WAYLAND_DISPLAY").is_some() {
        match linux_wayland::activate(project_path, &pids) {
            Ok(BringUnityToFrontResult::BroughtToFront) => {
                return Ok(BringUnityToFrontResult::BroughtToFront);
            }
            Ok(_) => {}
            Err(e) => {
                log::debug!("Wayland activation failed: {e}");
            }
        }
    }

    if USE_X11_ACTIVATION {
        return linux_x11::activate(&pids);
    }

    Ok(BringUnityToFrontResult::WindowNotFound)
}

pub(super) fn compute_os_info() -> String {
    let kernel = kernel_version();

    if let Some(description) = lsb_release_description() {
        format!("Linux {kernel}, {description}")
    } else if let Some(pretty_name) = os_release() {
        format!("Linux {kernel}, {pretty_name}")
    } else {
        format!("Linux {kernel}, Unknown Distribution")
    }
}

fn kernel_version() -> String {
    unsafe {
        let mut utsname = std::mem::zeroed();
        if uname(&mut utsname) == -1 {
            return "(unknown kernel)".into();
        }
        let version = std::ffi::CStr::from_ptr(utsname.release.as_ptr());
        version.to_string_lossy().into_owned()
    }
}

fn lsb_release_description() -> Option<String> {
    // lsb_release is defined in wide versions of Linux Base Standard
    // https://refspecs.linuxfoundation.org/LSB_1.0.0/gLSB/lsbrelease.html (with no specific format)
    // https://refspecs.linuxfoundation.org/LSB_2.0.0/LSB-Core/LSB-Core/lsbrelease.html (first version with format)
    // https://refspecs.linuxfoundation.org/LSB_5.0.0/LSB-Core-generic/LSB-Core-generic/lsbrelease.html (latest LSB)
    let output = Command::new("lsb_release").arg("-d").output().ok()?;
    let description = String::from_utf8(output.stdout).ok()?;
    static PREFIX: &str = "Description:\t";
    let line = description.lines().find(|x| x.starts_with(PREFIX))?;
    let line = line.trim_start_matches(PREFIX);
    Some(line.trim().into())
}

fn os_release() -> Option<String> {
    // /etc/os-release is a standard file in modern Linux distributions
    // https://www.freedesktop.org/software/systemd/man/latest/os-release.html
    let file = std::fs::read_to_string("/etc/os-release").ok()?;

    static PRETTY_NAME: &str = "PRETTY_NAME=";

    if let Some(pretty_name) = (file.lines().rev())
        .find(|x| x.starts_with(PRETTY_NAME))
        .map(|x| x.trim_start_matches(PRETTY_NAME).trim_matches('"'))
    {
        return Some(pretty_name.into());
    }

    static NAME: &str = "NAME=";
    static VERSION: &str = "VERSION=";

    let name = (file.lines().rev())
        .find(|x| x.starts_with(NAME))
        .map(|x| x.trim_start_matches(NAME).trim_matches('"'));
    let version = (file.lines().rev())
        .find(|x| x.starts_with(VERSION))
        .map(|x| x.trim_start_matches(VERSION).trim_matches('"'));

    match (name, version) {
        (Some(name), Some(version)) => Some(format!("{name} {version}")),
        (Some(name), None) => Some(name.into()),
        _ => None,
    }
}

static APPDIR: ArcSwapOption<OsString> = ArcSwapOption::const_empty();

pub fn initialize(app_handle: tauri::AppHandle) {
    APPDIR.store(app_handle.env().appdir.clone().map(Arc::from));
}

pub fn open_that(path: impl AsRef<OsStr>) -> io::Result<()> {
    // We implement open_that here since we have to fix env variables for xdg-open.
    // This implementation supports xdg-open only but it's general enough for most cases, I think

    let mut command = Command::new("xdg-open");
    command.arg(path);
    fix_env_variables(&mut command);
    let status = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;

    if !status.success() {
        return Err(io::Error::other(format!(
            "Launcher xdg-open failed with {status:?}",
        )));
    }

    Ok(())
}

pub(super) fn fix_env_variables(command: &mut Command) {
    // NOTE: this does not handle env_clear correctly

    let appdir = APPDIR.load();
    let Some(appdir) = appdir.as_ref() else {
        return;
    };
    let appdir = appdir.as_ref();
    let appdir_bytes = appdir.as_bytes();

    if appdir_bytes.contains(&b':') || appdir_bytes.is_empty() {
        // if the appdir contains ':',
        // the PATH variables become wired (broken) and impossible to fix so keep as-is
        return;
    }

    // remove appimage specific variables
    command.env_remove("ARGV0");
    command.env_remove("APPIMAGE");
    command.env_remove("APPDIR");

    // PYTHONHOME is set by AppRun for compability
    command.env_remove("PYTHONHOME");

    let manually_sets = command
        .get_envs()
        .map(|(n, _)| n.to_os_string())
        .collect::<HashSet<_>>();

    // process path-like variables (remove appdir-related paths)
    // see https://github.com/AppImage/AppImageKit/blob/e8dadbb09fed3ae3c3d5a5a9ba2c47a072f71c40/src/AppRun.c#L171-L194
    // LD_LIBRARY_PATH is necessary for xdg-open to work correctly
    for (var_name, current) in std::env::vars_os() {
        if manually_sets.contains(var_name.as_os_str()) {
            continue; // do not change manually specified variables
        }

        // in this case, the variable will be inherited from the environment

        let current_bytes = current.as_bytes();

        if current_bytes.starts_with(appdir_bytes) {
            // in this case, the variable was modified to start with appdir
            // therefore, we need to remove the appdir-related path

            let mut current_bytes = current_bytes;
            while current_bytes.starts_with(appdir_bytes) {
                if let Some(colon_pos) = current_bytes.iter().position(|&x| x == b':') {
                    current_bytes = &current_bytes[colon_pos + 1..];
                } else {
                    current_bytes = b"";
                }
            }

            if current_bytes != b"" {
                // We successfully removed paths relates to the AppDir so set that value
                command.env(var_name, OsStr::from_bytes(current_bytes));
            } else {
                // In this case, the env variable was not defined and defined only by AppRun so
                // remove the variable
                command.env_remove(var_name);
            }
        }
    }
}

pub fn is_noexec(path: &Path) -> bool {
    use nix::sys::statvfs::FsFlags;
    nix::sys::statvfs::statvfs(path)
        .map(|s| s.flags().contains(FsFlags::ST_NOEXEC))
        .unwrap_or(false)
}

pub(crate) fn is_read_only_mount(path: &Path) -> bool {
    use std::os::unix::fs::OpenOptionsExt;

    // Creating an unnamed temporary file reports EROFS before checking the permission for read-only
    // mounts and read-only btrfs subvolumes so we can check without the root privileges.
    // O_TMPFILE does not create an entry even if it succeeded, so this code does not alter
    // the system state except for the unnamed inode entry created for a short time.
    // We need to support btrfs subvolumes for SteamOS, but statvfs does not report read-only btrfs subvolumes.

    // statvfs does not report read-only btrfs subvolumes, which SteamOS uses.
    // Linux reports EROFS for them before checking the permission, so we can check without
    // the root privileges. O_TMPFILE does not create an entry even if it succeeded.
    std::fs::OpenOptions::new()
        .write(true)
        .custom_flags(nix::libc::O_TMPFILE)
        .mode(0o600)
        .open(path)
        .is_err_and(|e| e.raw_os_error() == Some(nix::libc::EROFS))
}

pub(crate) async fn trash_delete(path: PathBuf) -> io::Result<()> {
    use gtk::gio;
    use gtk::gio::prelude::FileExt;
    tokio::task::spawn_blocking(move || {
        gio::File::for_path(crate::os::canonicalize_parent_for_trash(&path)?)
            .trash(gio::Cancellable::NONE)
            .map_err(|err| {
                let kind = if err.matches(gio::IOErrorEnum::NotFound) {
                    io::ErrorKind::NotFound
                } else {
                    io::ErrorKind::Other
                };
                io::Error::new(kind, err)
            })
    })
    .await
    .unwrap()
}
