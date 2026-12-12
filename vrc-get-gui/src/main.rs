/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

mod commands;
mod compressor;
mod config;
mod deep_link_support;
mod logging;
mod templates;
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
mod unity_process;

mod os;
mod state;
mod unity_dependency;
mod updater;
mod utils;

// for clippy compatibility
fn tauri_context() -> tauri::Context {
    cfg_select! {
        clippy => panic!(),
        not(clippy) => tauri::generate_context!()
    }
}

fn main() {
    #[cfg(target_os = "macos")]
    updater::macos::try_run_updater_helper(); // This file can be updater helper.

    let io = logging::initialize_logger();

    // logger is now initialized, we can use log for panics
    log_panics::init();

    // prevent errors caused by hitting the file descriptor limit during project backup creation
    #[cfg(target_os = "macos")]
    if let Err(e) = rlimit::increase_nofile_limit(4096) {
        log::error!("error while increasing nofile limit: {e}");
    }

    #[cfg(dev)]
    commands::export_ts();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            log::info!("single instance remote procedure, {argv:?}, {cwd}");
            if let Some(window) = app.get_webview_window("main") {
                if let Err(e) = window.unminimize() {
                    log::error!("error while unminimize: {e}");
                }
                if let Err(e) = window.set_focus() {
                    log::error!("error while setting focus: {e}");
                }
            }
            process_args(app, &argv);
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(io.clone())
        .manage(state::new_http_client())
        .manage(state::SettingsState::new())
        .manage(state::UpdaterState::new())
        .manage(state::PackagesState::new())
        .manage(state::ChangesState::new())
        .manage(state::TemplatesState::new())
        .manage(state::UnityProjectState::new())
        .register_uri_scheme_protocol("vrc-get", commands::handle_vrc_get_scheme)
        .invoke_handler(commands::handlers())
        .setup(move |app| {
            commands::startup(app);
            // process args
            process_args(app.handle(), &std::env::args().collect::<Vec<_>>());
            Ok(())
        })
        .build(tauri_context())
        .expect("error while building tauri application");

    os::initialize(app.handle().clone());

    deep_link_support::set_app_handle(app.handle().clone());

    logging::set_app_handle(app.handle().clone());
    #[allow(unused_variables)]
    app.run(|app, event| match event {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        tauri::RunEvent::Opened { urls } => {
            let mut templates = vec![];
            let mut repositories = vec![];
            for url in urls {
                if url.scheme() == "file"
                    && let Ok(file) = url.to_file_path()
                {
                    match file.extension() {
                        Some(ext) if ext.eq_ignore_ascii_case("alcomtemplate") => {
                            templates.push(file)
                        }
                        Some(ext) if ext.eq_ignore_ascii_case("alcomrepositories") => {
                            repositories.push(file)
                        }
                        _ => {
                            log::error!("Unsupported file: {file:?}")
                        }
                    }
                } else {
                    deep_link_support::on_deep_link(url);
                }
            }
            deep_link_support::process_files(app, templates);
            deep_link_support::import_alcom_repositories(app, repositories);
        }
        _ => {}
    });
}

fn process_args(app: &AppHandle, args: &[String]) {
    if args.len() <= 1 {
        // no additional args
        return;
    }

    if args.len() == 2 {
        // we have a single argument. it might be a deep link
        let arg = &args[1];
        if is_deep_link(arg) {
            process_deep_link_string(app, arg);
            return;
        }
    }

    match args[1].as_str() {
        "link" => {
            let Some(url) = args.get(2) else {
                log::error!("link command requires a URL argument");
                return;
            };
            process_deep_link_string(app, url);
        }
        _ => {
            log::error!("Unknown command: {}", args[1]);
        }
    }

    fn is_deep_link(url: &str) -> bool {
        url.starts_with("vcc://")
            || url.starts_with("alcom://")
            || ends_with_ignore_ascii_case(url, ".alcomtemplate")
            || ends_with_ignore_ascii_case(url, ".alcomrepositories")
    }
    fn ends_with_ignore_ascii_case(s: &str, suffix: &str) -> bool {
        s.len() >= suffix.len() && s[s.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
    }

    fn process_deep_link_string(app: &AppHandle, url: &str) {
        if let Some(url) = url::Url::parse(url)
            .ok()
            .take_if(|url| url.scheme() == "vcc" || url.scheme() == "alcom")
        {
            deep_link_support::on_deep_link(url);
            return;
        }
        if std::fs::exists(url).unwrap_or(false) {
            let path = Path::new(url);
            if (path.extension()).is_some_and(|ext| ext.eq_ignore_ascii_case("alcomtemplate")) {
                deep_link_support::process_files(app, vec![PathBuf::from(path)]);
                return;
            }
            if (path.extension()).is_some_and(|ext| ext.eq_ignore_ascii_case("alcomrepositories")) {
                deep_link_support::import_alcom_repositories(app, vec![PathBuf::from(path)]);
                return;
            }
        }
        log::error!("Invalid deep link: {url}");
    }
}
