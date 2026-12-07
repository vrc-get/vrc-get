/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use crate::commands::prelude::*;

use crate::commands::environment::unity_hub::update_unity_paths_from_unity_hub;
use log::{error, info};
use std::io;
use tauri::async_runtime::spawn;
use tauri::{App, AppHandle, Manager, State, WebviewWindow, WindowEvent};
use vrc_get_vpm::io::DefaultEnvironmentIo;

mod window_placement;

trait WindowExt {
    fn make_fullscreen_ish(&self) -> tauri::Result<()>;
    fn is_fullscreen_ish(&self) -> tauri::Result<bool>;
}

impl WindowExt for WebviewWindow {
    fn make_fullscreen_ish(&self) -> tauri::Result<()> {
        if !cfg!(target_os = "macos") {
            self.maximize()
        } else {
            self.set_fullscreen(true)
        }
    }

    fn is_fullscreen_ish(&self) -> tauri::Result<bool> {
        if !cfg!(target_os = "macos") {
            self.is_maximized()
        } else {
            self.is_fullscreen()
        }
    }
}

async fn migrate_setup_process_progress(app: &AppHandle) -> io::Result<()> {
    use super::environment::config::SetupPages;

    let config = app.state::<GuiConfigState>();
    let progress = config.get().setup_process_progress;
    // Unity page was added after UnityHub page
    if SetupPages::UnityHub.is_finished(progress) && !SetupPages::Unity.is_finished(progress) {
        let mut config = config.load_mut().await?;
        config.setup_process_progress |= SetupPages::Unity.as_flag();
        config.save().await?;
    }
    Ok(())
}

pub fn startup(app: &mut App) {
    let handle = app.handle().clone();
    spawn(async move {
        if let Err(e) = open_main(handle).await {
            error!("failed to open main window: {e}");
        }
    });

    async fn update_unity_hub(
        app: &AppHandle,
        settings: State<'_, SettingsState>,
        config: State<'_, GuiConfigState>,
        io: State<'_, DefaultEnvironmentIo>,
    ) -> Result<(), io::Error> {
        tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;

        if update_unity_paths_from_unity_hub(app, &settings, &config, &io).await? {
            info!("finished updating unity from unity hub");
        } else {
            error!("Unity Hub not found");
        }

        Ok(())
    }

    async fn open_main(app: AppHandle) -> tauri::Result<()> {
        let io = app.state::<DefaultEnvironmentIo>();
        let config = GuiConfigState::new_load(io.inner()).await?;
        app.manage(config);

        let handle = app.clone();
        spawn(async move {
            let state = handle.state();
            let config = handle.state();
            let io = handle.state();
            if let Err(e) = update_unity_hub(&handle, state, config, io).await {
                error!("failed to update unity from unity hub: {e}");
            }
        });

        migrate_setup_process_progress(&app).await?;

        let config = app.state::<GuiConfigState>();
        let config = config.get().clone();

        if crate::deep_link_support::should_install_deep_link(&app)
            && config.use_alcom_for_vcc_protocol
        {
            spawn(crate::deep_link_support::deep_link_install_vcc(app.clone()));
        }

        use super::environment::config::SetupPages;
        let start_page = SetupPages::pages(&app)
            .iter()
            .copied()
            .find(|page| !page.is_finished(config.setup_process_progress))
            .map(|x| x.path())
            .unwrap_or("/projects/");

        let mut builder = tauri::WebviewWindowBuilder::new(
            &app,
            "main", /* the unique window label */
            tauri::WebviewUrl::App(start_page.into()),
        )
        .title("ALCOM")
        .resizable(true)
        // the window is shown after restoring the position to avoid flickering
        .visible(false)
        .incognito(true) // this prevents the webview from saving data
        .on_navigation(|url| {
            if cfg!(debug_assertions) && url.host_str() == Some("localhost") {
                return true;
            }
            if cfg!(windows) {
                url.scheme() == "http" && url.host_str() == Some("tauri.localhost")
                    || url.host_str() == Some("vrc-get.localhost")
            } else {
                url.scheme() == "tauri" || url.scheme() == "vrc-get"
            }
        });

        if config.window_size.width > 100 && config.window_size.height > 100 {
            builder = builder.inner_size(
                config.window_size.width as f64,
                config.window_size.height as f64,
            );
        }

        let window = builder.build()?;

        if let Some(position) = config.window_position
            && let Err(e) = window_placement::restore_position(&window, position)
        {
            error!("failed to restore window position: {e}");
        }

        window.show()?;

        if config.fullscreen {
            window.make_fullscreen_ish()?;
        }

        let cloned = window.clone();

        let save_debounce = Debouncer::new(move || {
            let cloned = cloned.clone();
            async move {
                if let Err(e) = save_window_state(cloned).await {
                    error!("failed to save window state: {e}");
                }
            }
        });

        #[allow(clippy::single_match)]
        window.on_window_event(move |e| match e {
            WindowEvent::Resized(_) | WindowEvent::Moved(_) => {
                save_debounce.trigger(tokio::time::Duration::from_secs(1));
            }
            _ => {}
        });

        async fn save_window_state(window: WebviewWindow) -> tauri::Result<()> {
            if window.is_minimized()? {
                // we keep the state before minimized
                return Ok(());
            }

            let fullscreen = window.is_fullscreen_ish()?;

            if fullscreen {
                info!("saving window state: fullscreen");
                let config = window.state::<GuiConfigState>();
                let mut config = config.load_mut().await?;
                config.fullscreen = true;
                // keep the size and position before maximized / fullscreen
                config.save().await?;
                return Ok(());
            }

            let size = window_placement::get_size(&window).await?;

            if size.width < 100 || size.height < 100 {
                // ignore too small sizes
                // this is generally caused by the window being minimized
                return Ok(());
            }

            let position = window_placement::get_position(&window)
                .inspect_err(|e| error!("failed to get window position: {e}"))
                .ok()
                .flatten();

            info!(
                "saving window state: {}x{}, position: {position:?}",
                size.width, size.height
            );

            let config = window.state::<GuiConfigState>();
            let mut config = config.load_mut().await?;
            config.fullscreen = false;
            config.window_size.width = size.width;
            config.window_size.height = size.height;
            if let Some(position) = position {
                config.window_position = Some(position);
            }
            config.save().await?;
            Ok(())
        }

        Ok(())
    }
}

struct Debouncer {
    sender: tokio::sync::mpsc::UnboundedSender<tokio::time::Instant>,
}

impl Debouncer {
    pub fn new<F, Fut>(f: F) -> Self
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel::<tokio::time::Instant>();

        tokio::spawn(async move {
            loop {
                let Some(mut wait_for) = receiver.recv().await else {
                    break; // The Debouncer is dropped
                };

                loop {
                    tokio::select! {
                        _ = tokio::time::sleep_until(wait_for) => break,
                        time = receiver.recv() => {
                            if let Some(time) = time {
                                wait_for = std::cmp::max(wait_for, time);
                            }
                        }
                    }
                }
                f().await;
            }
        });

        Self { sender }
    }

    pub fn trigger(&self, duration: tokio::time::Duration) {
        self.sender
            .send(tokio::time::Instant::now() + duration)
            .ok();
    }
}
