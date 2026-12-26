/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

//! OS-specific functionality.

use std::ffi::OsStr;
use std::fs::OpenOptions;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use nix::fcntl::{Flock, FlockArg};

pub(crate) use os_more::{CAN_DETECT_UNITY_EDITOR_READY, apply_start_options, start_command};

pub(crate) fn can_bring_unity_to_front() -> bool {
    cfg_select! {
        target_os = "linux" => {
            std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some()
        }
        _ => {
            os_more::CAN_BRING_UNITY_TO_FRONT
        }
    }
}

pub(crate) struct UnityRuntimeCache;

impl UnityRuntimeCache {
    pub(crate) fn new() -> Self {
        Self
    }

    pub(crate) fn is_editor_ready(&mut self, _project_path: &Path) -> bool {
        false
    }

    pub(crate) fn bring_unity_to_front(
        &mut self,
        project_path: &Path,
    ) -> io::Result<super::BringUnityToFrontResult> {
        os_more::bring_unity_to_front(project_path)
    }

    pub(crate) fn invalidate(&mut self) {}
}

pub(crate) enum LaunchedProcess {
    Child(Arc<AtomicBool>),
    #[cfg(target_os = "macos")]
    Application(objc2::rc::Retained<objc2_app_kit::NSRunningApplication>),
}

impl LaunchedProcess {
    pub(crate) fn is_running(&self) -> bool {
        match self {
            LaunchedProcess::Child(exited) => !exited.load(Ordering::Relaxed),
            #[cfg(target_os = "macos")]
            LaunchedProcess::Application(application) => !application.isTerminated(),
        }
    }
}

async fn start_command_posix(
    _: &OsStr,
    path: &OsStr,
    args: &[&OsStr],
    options: &super::StartOptions,
) -> std::io::Result<LaunchedProcess> {
    let mut command = Command::new(path);
    command.args(args);
    os_more::fix_env_variables(&mut command);
    os_more::apply_start_options(&mut command, options);
    command.process_group(0);
    let mut process = command.spawn()?;
    let exited = Arc::new(AtomicBool::new(false));
    let exited_clone = exited.clone();
    std::thread::spawn(move || {
        process.wait().ok();
        exited_clone.store(true, Ordering::Relaxed);
    });
    Ok(LaunchedProcess::Child(exited))
}

pub(crate) fn is_locked(path: &Path) -> io::Result<bool> {
    let file = OpenOptions::new().read(true).open(path)?;

    match Flock::lock(file, FlockArg::LockExclusiveNonblock) {
        Ok(_flock) => Ok(false), // acquired lock → not locked by Unity
        Err((_file, errno)) if errno == nix::errno::Errno::EWOULDBLOCK => Ok(true),
        Err((_file, errno)) => Err(errno.into()),
    }
}

cfg_select! {
    target_os = "macos" => {
        #[path = "os_macos.rs"]
        mod os_more;
    }
    target_os = "linux" => {
        #[path = "os_linux.rs"]
        mod os_more;
    }
}

pub fn os_info() -> &'static str {
    static OS_INFO: OnceLock<String> = OnceLock::new();
    OS_INFO.get_or_init(os_more::compute_os_info)
}

pub use os_more::initialize;
pub use os_more::is_noexec;
pub(crate) use os_more::is_read_only_mount;
#[cfg(target_os = "macos")]
pub(crate) use os_more::launch_app_bundle;
pub use os_more::open_that;
pub(crate) use os_more::trash_delete;
