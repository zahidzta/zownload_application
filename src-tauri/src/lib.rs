// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta
// Keep the shared contract in the Rust build before commands are implemented.
#[path = "engine/android_contract.rs"]
#[allow(dead_code)]
pub mod android_contract;
#[cfg(any(test, target_os = "android"))]
#[path = "engine/android_queue.rs"]
#[allow(dead_code)]
pub(crate) mod android_queue;
#[cfg(test)]
pub mod android_spike;
#[cfg(any(test, target_os = "android"))]
#[path = "engine/android_zip.rs"]
#[allow(dead_code)]
pub(crate) mod android_zip;
#[cfg(any(target_os = "windows", target_os = "linux", target_os = "android"))]
pub mod app_update;
mod commands;
#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
pub use zownload_core::engine;
pub use zownload_core::{
    contract, diagnostics, format_display_title, persistence, playlist, strip_media_extension,
    AnalysisCache, ANALYSIS_CACHE_TTL,
};
#[cfg(target_os = "android")]
#[path = "engine/android.rs"]
pub mod engine;
mod external_links;

#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
pub const DESKTOP_BASELINE_HASHES: engine::BaselineHashes<'static> = engine::BaselineHashes {
    yt_dlp: engine::YT_DLP_HASH,
    ffmpeg: env!("ZOWNLOAD_BASELINE_FFMPEG_SHA256"),
    quickjs: env!("ZOWNLOAD_BASELINE_QUICKJS_SHA256"),
    #[cfg(target_os = "macos")]
    ffprobe: env!("ZOWNLOAD_BASELINE_FFPROBE_SHA256"),
};

use tauri::Manager;

#[derive(Default)]
pub(crate) struct ActiveAnalysis {
    current: std::sync::Mutex<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>>,
}

impl ActiveAnalysis {
    pub(crate) fn start(&self) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        let token = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        if let Ok(mut guard) = self.current.lock() {
            if let Some(previous) = guard.replace(std::sync::Arc::clone(&token)) {
                previous.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }
        token
    }

    pub(crate) fn cancel(&self) {
        if let Ok(mut guard) = self.current.lock() {
            if let Some(active) = guard.take() {
                active.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }
    }

    pub(crate) fn finish(&self, token: &std::sync::Arc<std::sync::atomic::AtomicBool>) {
        if let Ok(mut guard) = self.current.lock() {
            if guard
                .as_ref()
                .is_some_and(|active| std::sync::Arc::ptr_eq(active, token))
            {
                *guard = None;
            }
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(external_links::init());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(engine::init());
    let builder = builder
        .setup(|app| {
            let analysis_cache = std::sync::Arc::new(AnalysisCache::default());
            app.manage(std::sync::Arc::clone(&analysis_cache));
            let active_analysis = std::sync::Arc::new(ActiveAnalysis::default());
            app.manage(std::sync::Arc::clone(&active_analysis));
            #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
            {
                let cancel_listener = std::sync::Arc::clone(&active_analysis);
                tauri::Listener::listen(app, "analysis:cancel", move |_| {
                    cancel_listener.cancel();
                });
            }
            // Production persistence is shared by desktop and Android. The old
            // 0C spike database remains separate until its bridge is retired.
            let app_data = app.path().app_local_data_dir()?;
            let _ = diagnostics::init(&app_data);
            diagnostics::log_info(
                "app",
                format!("starting Zownload {}", app.package_info().version),
            );
            let path = app_data.join("zownload.sqlite3");
            let database = std::sync::Arc::new(std::sync::Mutex::new(
                persistence::Database::open_at(&path)?,
            ));
            app.manage(std::sync::Arc::clone(&database));
            #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
            {
                // Install the platform supervisor before launching engine work.
                let supervisor = engine::process::Supervisor::install()?;
                app.manage(std::sync::Arc::clone(&supervisor));
                let resources = app.path().resource_dir()?.join("binaries");
                let data = app_data;
                let status = engine::bootstrap_with_hashes(
                    &resources,
                    &data,
                    &app.package_info().version.to_string(),
                    &DESKTOP_BASELINE_HASHES,
                );
                if let engine::EngineStatus::Unavailable(reason) = &status {
                    diagnostics::log_error(
                        "engine",
                        format!("desktop engine unavailable: {reason}"),
                    );
                }
                let engine_ready = matches!(status, engine::EngineStatus::Ready(_));
                let ready = match &status {
                    engine::EngineStatus::Ready(paths) => Some(paths.clone()),
                    engine::EngineStatus::Unavailable(_) => None,
                };
                app.manage(status);
                let queue = engine::queue::QueueCoordinator::new(
                    database,
                    ready,
                    supervisor,
                    data.clone(),
                    Some(resources),
                    app.path().download_dir()?,
                    commands::queue_sink(app.handle().clone()),
                );
                queue.attach_analysis_cache(std::sync::Arc::clone(&analysis_cache));
                app.manage(std::sync::Arc::clone(&queue));
                if let Err(error) = queue.kick() {
                    diagnostics::log_warn(
                        "queue",
                        format!("could not start saved queue: {error:?}"),
                    );
                }
                if engine_ready {
                    let data = data.clone();
                    let queue = std::sync::Arc::clone(&queue);
                    std::thread::spawn(move || {
                        let checked =
                            engine::updater::ReleaseClient::official().and_then(|client| {
                                client.startup_check(&data, time::OffsetDateTime::now_utc())
                            });
                        match checked {
                            Ok(true) => {
                                if let Err(error) = queue.kick() {
                                    diagnostics::log_warn(
                                        "updater",
                                        format!(
                                            "could not activate startup yt-dlp update: {error:?}"
                                        ),
                                    );
                                }
                            }
                            Ok(false) => (),
                            Err(error) => {
                                diagnostics::log_warn(
                                    "updater",
                                    format!("startup yt-dlp update check failed: {error}"),
                                );
                            }
                        }
                    });
                }
            }
            #[cfg(target_os = "android")]
            engine::init_queue(app.handle(), database)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
            if matches!(event, tauri::WindowEvent::CloseRequested { .. }) {
                if let Some(active) = window.try_state::<std::sync::Arc<ActiveAnalysis>>() {
                    active.cancel();
                }
                if let Some(queue) =
                    window.try_state::<std::sync::Arc<engine::queue::QueueCoordinator>>()
                {
                    queue.close();
                }
                if let Some(supervisor) =
                    window.try_state::<std::sync::Arc<engine::process::Supervisor>>()
                {
                    supervisor.shutdown();
                }
            }
            #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
            let _ = (window, event);
        });
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    let builder = builder.invoke_handler(tauri::generate_handler![
        commands::analyze_url,
        commands::enqueue_download,
        commands::pause_download,
        commands::resume_download,
        commands::remove_download,
        commands::get_queue,
        commands::get_history,
        commands::delete_history_entry,
        commands::clear_history,
        commands::get_error_notifications,
        commands::dismiss_error_notification,
        commands::get_settings,
        commands::set_settings,
        commands::engine_check_update,
        commands::engine_update,
        commands::app_update_check,
        commands::app_update_install
    ]);
    builder
        .run(tauri::generate_context!())
        .expect("error while running Zownload");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    #[test]
    fn active_analysis_cancels_prior_token_and_ignores_stale_finish() {
        let active = ActiveAnalysis::default();
        let first = active.start();
        assert!(!first.load(Ordering::SeqCst));

        let second = active.start();
        assert!(first.load(Ordering::SeqCst));
        assert!(!second.load(Ordering::SeqCst));

        // Finishing the superseded token must not clear the newer active token.
        active.finish(&first);
        active.cancel();
        assert!(second.load(Ordering::SeqCst));

        let third = active.start();
        active.finish(&third);
        active.cancel();
        assert!(!third.load(Ordering::SeqCst));
    }
}
