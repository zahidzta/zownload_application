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

pub(crate) const ANALYSIS_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(8 * 60);
const MAX_SINGLE_INFO_ENTRIES: usize = 8;
const MAX_SINGLE_INFO_TOTAL_BYTES: usize = 32 * 1024 * 1024;
const MAX_PLAYLIST_CACHE_ENTRIES: usize = 16;

#[derive(Default)]
struct AnalysisCacheInner {
    entries: std::collections::VecDeque<(String, String, Option<String>)>,
    single_infos: std::collections::VecDeque<(String, std::sync::Arc<[u8]>, std::time::Instant)>,
    playlists: std::collections::VecDeque<(
        String,
        String,
        String,
        playlist::PlaylistSnapshot,
        std::time::Instant,
    )>,
}

pub(crate) struct AnalysisCache {
    inner: std::sync::Mutex<AnalysisCacheInner>,
    ttl: std::time::Duration,
}

impl Default for AnalysisCache {
    fn default() -> Self {
        Self {
            inner: std::sync::Mutex::new(AnalysisCacheInner::default()),
            ttl: ANALYSIS_CACHE_TTL,
        }
    }
}

impl AnalysisCache {
    #[cfg(test)]
    pub(crate) fn with_ttl(ttl: std::time::Duration) -> Self {
        Self {
            inner: std::sync::Mutex::new(AnalysisCacheInner::default()),
            ttl,
        }
    }

    fn prune_expired(
        inner: &mut AnalysisCacheInner,
        ttl: std::time::Duration,
        now: std::time::Instant,
    ) {
        inner
            .single_infos
            .retain(|(_, _, analyzed_at)| now.saturating_duration_since(*analyzed_at) < ttl);
        inner
            .playlists
            .retain(|(_, _, _, _, analyzed_at)| now.saturating_duration_since(*analyzed_at) < ttl);
    }

    fn remember_display(
        entries: &mut std::collections::VecDeque<(String, String, Option<String>)>,
        url: &str,
        display_title: String,
        thumbnail: Option<String>,
    ) {
        if display_title.is_empty() && thumbnail.is_none() {
            return;
        }
        entries.retain(|(existing_url, _, _)| existing_url != url);
        if entries.len() >= 64 {
            entries.pop_front();
        }
        entries.push_back((url.to_owned(), display_title, thumbnail));
    }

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
        let Ok(mut inner) = self.inner.lock() else {
            return;
        };
        Self::remember_display(&mut inner.entries, url, display_title, thumbnail);
    }

    pub(crate) fn remember_single(&self, result: &contract::AnalyzeResult, raw_json: Vec<u8>) {
        let contract::AnalyzeResult::Single {
            url,
            title,
            author,
            thumbnail,
            ..
        } = result
        else {
            self.remember(result);
            return;
        };
        let display_title = format_display_title(Some(author), title);
        let Ok(mut inner) = self.inner.lock() else {
            return;
        };
        Self::remember_display(&mut inner.entries, url, display_title, thumbnail.clone());
        if raw_json.is_empty() || raw_json.len() > MAX_SINGLE_INFO_TOTAL_BYTES {
            return;
        }
        let now = std::time::Instant::now();
        Self::prune_expired(&mut inner, self.ttl, now);
        inner
            .single_infos
            .retain(|(existing_url, _, _)| existing_url != url);
        let payload: std::sync::Arc<[u8]> = raw_json.into();
        let mut total_bytes: usize = inner
            .single_infos
            .iter()
            .map(|(_, bytes, _)| bytes.len())
            .sum();
        while inner.single_infos.len() >= MAX_SINGLE_INFO_ENTRIES
            || total_bytes.saturating_add(payload.len()) > MAX_SINGLE_INFO_TOTAL_BYTES
        {
            let Some((_, evicted, _)) = inner.single_infos.pop_front() else {
                break;
            };
            total_bytes = total_bytes.saturating_sub(evicted.len());
        }
        inner.single_infos.push_back((url.clone(), payload, now));
    }

    pub(crate) fn remember_playlist(
        &self,
        result: &contract::AnalyzeResult,
        raw_title: String,
        snapshot: playlist::PlaylistSnapshot,
    ) {
        let contract::AnalyzeResult::Playlist {
            url,
            title,
            author,
            thumbnail,
            ..
        } = result
        else {
            self.remember(result);
            return;
        };
        let display_title = format_display_title(Some(author), title);
        let effective_display = if display_title.is_empty() {
            raw_title.clone()
        } else {
            display_title.clone()
        };
        let Ok(mut inner) = self.inner.lock() else {
            return;
        };
        Self::remember_display(&mut inner.entries, url, display_title, thumbnail.clone());
        if raw_title.trim().is_empty() || snapshot.validate().is_err() {
            return;
        }
        let now = std::time::Instant::now();
        Self::prune_expired(&mut inner, self.ttl, now);
        inner
            .playlists
            .retain(|(existing_url, _, _, _, _)| existing_url != url);
        if inner.playlists.len() >= MAX_PLAYLIST_CACHE_ENTRIES {
            inner.playlists.pop_front();
        }
        inner
            .playlists
            .push_back((url.clone(), raw_title, effective_display, snapshot, now));
    }

    pub(crate) fn lookup(&self, url: &str) -> Option<(Option<String>, Option<String>)> {
        let inner = self.inner.lock().ok()?;
        inner
            .entries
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

    pub(crate) fn lookup_single_info(&self, url: &str) -> Option<std::sync::Arc<[u8]>> {
        let mut inner = self.inner.lock().ok()?;
        Self::prune_expired(&mut inner, self.ttl, std::time::Instant::now());
        inner
            .single_infos
            .iter()
            .rev()
            .find(|(existing_url, _, _)| existing_url == url)
            .map(|(_, bytes, _)| std::sync::Arc::clone(bytes))
    }

    pub(crate) fn invalidate_single_info(&self, url: &str) {
        if let Ok(mut inner) = self.inner.lock() {
            inner
                .single_infos
                .retain(|(existing_url, _, _)| existing_url != url);
        }
    }

    pub(crate) fn lookup_playlist(
        &self,
        url: &str,
    ) -> Option<(String, String, playlist::PlaylistSnapshot)> {
        let mut inner = self.inner.lock().ok()?;
        Self::prune_expired(&mut inner, self.ttl, std::time::Instant::now());
        inner
            .playlists
            .iter()
            .rev()
            .find(|(existing_url, _, _, _, _)| existing_url == url)
            .map(|(_, raw_title, display_title, snapshot, _)| {
                (raw_title.clone(), display_title.clone(), snapshot.clone())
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

    #[test]
    fn analysis_cache_handles_hits_invalidation_expiry_and_bounded_eviction() {
        let cache = AnalysisCache::with_ttl(std::time::Duration::from_millis(60));
        let single = contract::AnalyzeResult::Single {
            url: "https://example.com/watch?v=1".into(),
            title: "Song".into(),
            author: "Artist".into(),
            thumbnail: Some("https://example.com/thumb.jpg".into()),
            duration_sec: 12,
            site: "Example".into(),
            video_heights: vec![720],
            audio_output_bitrates: vec![320, 256, 192, 128],
            estimates: None,
        };
        cache.remember_single(&single, br#"{"id":"1","title":"Song"}"#.to_vec());
        assert_eq!(
            cache
                .lookup_single_info("https://example.com/watch?v=1")
                .as_deref(),
            Some(br#"{"id":"1","title":"Song"}"#.as_slice())
        );
        assert!(cache
            .lookup_single_info("https://example.com/missing")
            .is_none());

        cache.invalidate_single_info("https://example.com/watch?v=1");
        assert!(cache
            .lookup_single_info("https://example.com/watch?v=1")
            .is_none());

        let playlist = contract::AnalyzeResult::Playlist {
            url: "https://example.com/playlist?list=1".into(),
            title: "Mix".into(),
            author: "Curator".into(),
            thumbnail: None,
            site: "Example".into(),
            item_count: 1,
            item_titles: vec!["One".into()],
            estimates: None,
        };
        let snapshot = playlist::PlaylistSnapshot {
            entries: vec![playlist::PlaylistEntry {
                url: "https://example.com/watch?v=a".into(),
                title: "One".into(),
            }],
            next_index: 0,
        };
        cache.remember_single(&single, br#"{"id":"1"}"#.to_vec());
        cache.remember_playlist(&playlist, "Mix".into(), snapshot.clone());
        assert!(cache
            .lookup_playlist("https://example.com/playlist?list=1")
            .is_some());

        std::thread::sleep(std::time::Duration::from_millis(80));
        assert!(cache
            .lookup_single_info("https://example.com/watch?v=1")
            .is_none());
        assert!(cache
            .lookup_playlist("https://example.com/playlist?list=1")
            .is_none());

        let long_cache = AnalysisCache::default();
        for idx in 0..12 {
            let item = contract::AnalyzeResult::Single {
                url: format!("https://example.com/watch?v={idx}"),
                title: format!("Title {idx}"),
                author: "Artist".into(),
                thumbnail: None,
                duration_sec: 10,
                site: "Example".into(),
                video_heights: vec![720],
                audio_output_bitrates: vec![320, 256, 192, 128],
                estimates: None,
            };
            long_cache.remember_single(&item, vec![b'{'; 64]);
        }
        assert!(long_cache
            .lookup_single_info("https://example.com/watch?v=0")
            .is_none());
        assert!(long_cache
            .lookup_single_info("https://example.com/watch?v=11")
            .is_some());
    }
}
