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
pub mod contract;
pub mod diagnostics;
#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
pub mod engine;
#[cfg(target_os = "android")]
#[path = "engine/android.rs"]
pub mod engine;
mod external_links;
pub mod persistence;
pub(crate) mod playlist;

use tauri::Manager;

pub(crate) fn strip_media_extension(title: &str) -> &str {
    let trimmed = title.trim();
    if trimmed.len() >= 4 {
        let split = trimmed.len() - 4;
        if trimmed.is_char_boundary(split) {
            let suffix = &trimmed[split..];
            if suffix.eq_ignore_ascii_case(".mp3") || suffix.eq_ignore_ascii_case(".mp4") {
                return trimmed[..split].trim_end();
            }
        }
    }
    trimmed
}

fn clean_author_name(author: &str) -> Option<&str> {
    let mut trimmed = author.trim();
    if trimmed.len() >= 8 {
        let split = trimmed.len() - 8;
        if trimmed.is_char_boundary(split) && trimmed[split..].eq_ignore_ascii_case(" - topic") {
            trimmed = trimmed[..split].trim_end();
        }
    }
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("unknown") {
        None
    } else {
        Some(trimmed)
    }
}

pub(crate) fn format_display_title(author: Option<&str>, title: &str) -> String {
    let clean_title = strip_media_extension(title);
    if clean_title.is_empty() {
        return String::new();
    }
    let Some(clean_artist) = author.and_then(clean_author_name) else {
        return clean_title.to_owned();
    };
    let title_lower = clean_title.to_lowercase();
    let artist_lower = clean_artist.to_lowercase();
    if title_lower == artist_lower {
        return clean_title.to_owned();
    }
    if let Some(rest) = title_lower.strip_prefix(&artist_lower) {
        let rest_trimmed = rest.trim_start();
        if rest_trimmed.starts_with('-')
            || rest_trimmed.starts_with('\u{2013}')
            || rest_trimmed.starts_with('\u{2014}')
            || rest_trimmed.starts_with(':')
        {
            return clean_title.to_owned();
        }
    }
    format!("{clean_artist} - {clean_title}")
}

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

#[derive(Default)]
pub(crate) struct AnalysisCache {
    entries: std::sync::Mutex<std::collections::VecDeque<(String, String, Option<String>)>>,
}

impl AnalysisCache {
    pub(crate) fn remember(&self, result: &contract::AnalyzeResult) {
        let (url, author, title, thumbnail) = match result {
            contract::AnalyzeResult::Single {
                url,
                title,
                author,
                thumbnail,
                ..
            } => (url, author.as_str(), title.as_str(), thumbnail.clone()),
            contract::AnalyzeResult::Playlist {
                url,
                title,
                author,
                thumbnail,
                ..
            } => (url, author.as_str(), title.as_str(), thumbnail.clone()),
        };
        let display_title = format_display_title(Some(author), title);
        if display_title.is_empty() && thumbnail.is_none() {
            return;
        }
        let Ok(mut entries) = self.entries.lock() else {
            return;
        };
        entries.retain(|(existing_url, _, _)| existing_url != url);
        if entries.len() >= 64 {
            entries.pop_front();
        }
        entries.push_back((url.clone(), display_title, thumbnail));
    }

    pub(crate) fn lookup(&self, url: &str) -> Option<(Option<String>, Option<String>)> {
        let entries = self.entries.lock().ok()?;
        entries
            .iter()
            .rev()
            .find(|(existing_url, _, _)| existing_url == url)
            .map(|(_, title, thumbnail)| {
                (
                    (!title.is_empty()).then_some(title.clone()),
                    thumbnail.clone(),
                )
            })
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
            app.manage(AnalysisCache::default());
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
                let status =
                    engine::bootstrap(&resources, &data, &app.package_info().version.to_string());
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
