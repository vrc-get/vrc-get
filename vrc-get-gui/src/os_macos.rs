/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

// macOS-specific functionality.

use dispatch2::DispatchQueue;
use objc2::__framework_prelude::Retained;
use objc2::AllocAnyThread;
use objc2_app_kit::{
    NSApplicationActivationOptions, NSRunningApplication, NSWorkspace, NSWorkspaceOpenConfiguration,
};
use objc2_foundation::{NSDictionary, NSError, NSProcessInfo, NSString, NSURL};
use std::ffi::OsStr;
use std::io;
use std::io::Cursor;
use std::ops::DerefMut;
use std::path::{Component, Path, PathBuf};
use std::pin::Pin;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use crate::os::BringUnityToFrontResult;

pub(crate) const CAN_BRING_UNITY_TO_FRONT: bool = true;
pub(crate) const CAN_DETECT_UNITY_EDITOR_READY: bool = false;

pub(crate) fn bring_unity_to_front(project_path: &Path) -> io::Result<BringUnityToFrontResult> {
    let mut found_application = false;

    for process_id in crate::unity_process::find_unity_process_ids_for_project(project_path) {
        let Ok(process_id) = i32::try_from(process_id) else {
            continue;
        };
        let Some(application) =
            NSRunningApplication::runningApplicationWithProcessIdentifier(process_id)
        else {
            continue;
        };

        found_application = true;
        if application.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows) {
            return Ok(BringUnityToFrontResult::BroughtToFront);
        }
    }

    if found_application {
        Err(io::Error::other(
            "macOS rejected the Unity activation request",
        ))
    } else {
        Ok(BringUnityToFrontResult::WindowNotFound)
    }
}

/// On macOS, we try opening with NSWorkspace openApplicationAtURL:configuration:completionHandler:
/// if the path is executable of the application bundle, and fallback to start_command_posix if not
pub(crate) async fn start_command(
    name: &OsStr,
    path: &OsStr,
    args: &[&OsStr],
    options: &crate::os::StartOptions,
) -> io::Result<super::LaunchedProcess> {
    return if let (Some(app_bundle_path), Some(args)) = (
        app_bundle_path(path).await,
        args.iter()
            .map(|arg| arg.to_str())
            .collect::<Option<Vec<&str>>>(),
    ) {
        // The path is executable of an app bundle.
        log::info!("launch_new_app_with_ns_workspace: {app_bundle_path:?}");
        launch_new_app_with_ns_workspace(app_bundle_path, &args, &options.env)
            .await
            .map(super::LaunchedProcess::Application)
    } else {
        // The path is not executable of an app bundle.
        // We use normal app part.
        super::start_command_posix(name, path, args, options).await
    };

    /// Check if the path ends with `AppName.app/Contents/MacOS/Executable` and the `Executable` is
    /// the same as `CFBundleExecutable` of `AppName.app/Contents/Info.plist`
    async fn app_bundle_path(path: &OsStr) -> Option<&str> {
        let path = Path::new(path);
        let mut path_components = path.components();
        // We get components in reverse order with next_back();
        let Component::Normal(app_executable_name) = path_components.next_back()? else {
            return None;
        };
        let macos = path_components.next_back()?;
        let contents = path_components.next_back()?;
        let app_bundle_path = path_components.as_path();

        if macos != Component::Normal("MacOS".as_ref()) {
            return None;
        }
        if contents != Component::Normal("Contents".as_ref()) {
            return None;
        }
        if app_bundle_path.extension() != Some(OsStr::new("app")) {
            return None;
        }

        // We now confined the path ends with `AppName.app/Contents/MacOS/Executable`.
        // so we read `AppName.app/Contents/Info.plist`
        // and check if `CFBundleExecutable` value is the same as Executable
        let plist_path = app_bundle_path.join("Contents/Info.plist");
        let plist_file = tokio::fs::read(&plist_path).await.ok()?;
        let plist = plist::Value::from_reader(Cursor::new(plist_file.as_slice())).ok()?;
        let bundle_executable = plist
            .as_dictionary()
            .and_then(|x| x.get("CFBundleExecutable"))
            .and_then(|x| x.as_string())?;

        if app_executable_name != bundle_executable {
            return None;
        }

        app_bundle_path.as_os_str().to_str()
    }
}

pub(crate) async fn launch_app_bundle(app_bundle: &Path) -> io::Result<()> {
    let app_bundle = app_bundle
        .to_str()
        .ok_or_else(|| io::Error::other("non-UTF-8 app bundle path"))?;
    launch_new_app_with_ns_workspace(app_bundle, &[], &[]).await?;
    Ok(())
}

fn launch_new_app_with_ns_workspace(
    app_bundle_path: &str,
    args: &[&str],
    env: &[(String, String)],
) -> impl Future<Output = io::Result<Retained<NSRunningApplication>>> {
    type LaunchResult = io::Result<Retained<NSRunningApplication>>;

    struct FutureImpl {
        state: Arc<Mutex<State>>,
    }
    enum State {
        Initial(String, Vec<String>, Vec<(String, String)>),
        Pending(std::task::Waker),
        WithResult(LaunchResult),
        Finished,
    }

    impl Future for FutureImpl {
        type Output = LaunchResult;

        fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
            let mut state = self.state.lock().unwrap();
            match state.deref_mut() {
                State::Initial(_, _, _) => {
                    // It was the initial state. Move to pending and dispatch
                    let State::Initial(app_bundle_path, args, env) =
                        std::mem::replace(&mut *state, State::Pending(cx.waker().clone()))
                    else {
                        unreachable!()
                    };
                    let state = self.state.clone();
                    do_launch(app_bundle_path, args, env, move |result| {
                        let mut state = state.lock().unwrap();
                        let State::Pending(_) = &*state else {
                            unreachable!();
                        };
                        let State::Pending(waker) =
                            std::mem::replace(state.deref_mut(), State::WithResult(result))
                        else {
                            unreachable!();
                        };

                        waker.wake();
                    });
                    Poll::Pending
                }
                State::Pending(waker) => {
                    *waker = cx.waker().clone();
                    Poll::Pending
                }
                State::WithResult(_) => {
                    let State::WithResult(result) = std::mem::replace(&mut *state, State::Finished)
                    else {
                        unreachable!()
                    };
                    Poll::Ready(result)
                }
                State::Finished => {
                    panic!("future polled after completion");
                }
            }
        }
    }

    fn do_launch(
        app_bundle_path: String,
        args: Vec<String>,
        env: Vec<(String, String)>,
        on_result: impl Fn(LaunchResult) + Send + Sync + 'static,
    ) {
        DispatchQueue::main().exec_async(move || unsafe {
            let configuration = NSWorkspaceOpenConfiguration::new();

            configuration.setCreatesNewApplicationInstance(true);
            configuration.setArguments(
                &args
                    .iter()
                    .map(|arg| NSString::from_str(arg))
                    .collect::<Retained<_>>(),
            );
            if !env.is_empty() {
                configuration.setEnvironment(&environment_dictionary(env));
            }

            NSWorkspace::sharedWorkspace().openApplicationAtURL_configuration_completionHandler(
                &NSURL::initFileURLWithPath(NSURL::alloc(), &NSString::from_str(&app_bundle_path)),
                &configuration,
                Some(&*block2::RcBlock::new(
                    move |application: *mut NSRunningApplication, err: *mut NSError| {
                        let result = match Retained::retain(err) {
                            Some(err) => Err(io::Error::other(err)),
                            None => Retained::retain(application).ok_or_else(|| {
                                io::Error::other(
                                    "NSWorkspace returned neither application nor error",
                                )
                            }),
                        };

                        on_result(result);
                    },
                )),
            );
        });
    }

    // NSString is thread safe so copy to NSString here first
    FutureImpl {
        state: Arc::new(Mutex::new(State::Initial(
            app_bundle_path.into(),
            args.iter().cloned().map(Into::into).collect(),
            env.to_vec(),
        ))),
    }
}

/// The environment set to NSWorkspaceOpenConfiguration is not merged with the default one,
/// so we pass ours with the overrides applied.
fn environment_dictionary(
    overrides: Vec<(String, String)>,
) -> Retained<NSDictionary<NSString, NSString>> {
    let mut env = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect::<indexmap::IndexMap<_, _>>();
    env.extend(overrides);
    let keys = env
        .keys()
        .map(|k| NSString::from_str(k))
        .collect::<Vec<_>>();
    let values = env
        .values()
        .map(|v| NSString::from_str(v))
        .collect::<Vec<_>>();
    NSDictionary::from_retained_objects(&keys.iter().map(|k| &**k).collect::<Vec<_>>(), &values)
}

pub(super) fn compute_os_info() -> String {
    let process_info = NSProcessInfo::processInfo();
    let os_info = process_info.operatingSystemVersion();

    format!(
        "macOS {}.{}.{}",
        os_info.majorVersion, os_info.minorVersion, os_info.patchVersion,
    )
}

pub use open::that as open_that;

pub fn initialize(_: tauri::AppHandle) {
    // nothing to initialize
}

pub(crate) fn fix_env_variables(_: &mut Command) {
    // nothing to do
}

pub(crate) fn apply_start_options(
    command: &mut std::process::Command,
    options: &crate::os::StartOptions,
) {
    command.envs(options.env.iter().map(|(k, v)| (k, v)));
}

pub fn is_noexec(path: &Path) -> bool {
    use nix::mount::MntFlags;
    nix::sys::statfs::statfs(path)
        .map(|s| s.flags().contains(MntFlags::MNT_NOEXEC))
        .unwrap_or(false)
}

pub(crate) fn is_read_only_mount(path: &Path) -> bool {
    use nix::mount::MntFlags;
    nix::sys::statfs::statfs(path)
        .map(|s| s.flags().contains(MntFlags::MNT_RDONLY))
        .unwrap_or(false)
}

pub(crate) async fn trash_delete(path: PathBuf) -> io::Result<()> {
    tokio::task::spawn_blocking(move || {
        let path = crate::os::canonicalize_parent_for_trash(&path)?;
        let path = path
            .to_str()
            .ok_or_else(|| io::Error::other("path is not valid UTF-8"))?;
        // Called from a pooled thread, which has no autorelease pool of its own.
        objc2::rc::autoreleasepool(|_| {
            let url = NSURL::fileURLWithPath(&NSString::from_str(path));
            objc2_foundation::NSFileManager::defaultManager()
                .trashItemAtURL_resultingItemURL_error(&url, None)
                .map_err(|err| {
                    let not_found = err.code() == objc2_foundation::NSFileNoSuchFileError
                        && err
                            .domain()
                            .isEqualToString(unsafe { objc2_foundation::NSCocoaErrorDomain });
                    let kind = if not_found {
                        io::ErrorKind::NotFound
                    } else {
                        io::ErrorKind::Other
                    };
                    io::Error::new(kind, err.to_string())
                })
        })
    })
    .await
    .unwrap()
}
