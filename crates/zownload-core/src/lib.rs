// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

pub mod contract;
pub mod diagnostics;
#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
pub mod engine;
pub mod persistence;
pub mod playlist;

pub fn strip_media_extension(title: &str) -> &str {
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

pub fn format_display_title(author: Option<&str>, title: &str) -> String {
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

pub const ANALYSIS_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(8 * 60);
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

pub struct AnalysisCache {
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
    pub fn with_ttl(ttl: std::time::Duration) -> Self {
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

    pub fn remember(&self, result: &contract::AnalyzeResult) {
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

    pub fn remember_single(&self, result: &contract::AnalyzeResult, raw_json: Vec<u8>) {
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

    pub fn remember_playlist(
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

    pub fn lookup(&self, url: &str) -> Option<(Option<String>, Option<String>)> {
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

    pub fn lookup_single_info(&self, url: &str) -> Option<std::sync::Arc<[u8]>> {
        let mut inner = self.inner.lock().ok()?;
        Self::prune_expired(&mut inner, self.ttl, std::time::Instant::now());
        inner
            .single_infos
            .iter()
            .rev()
            .find(|(existing_url, _, _)| existing_url == url)
            .map(|(_, bytes, _)| std::sync::Arc::clone(bytes))
    }

    pub fn invalidate_single_info(&self, url: &str) {
        if let Ok(mut inner) = self.inner.lock() {
            inner
                .single_infos
                .retain(|(existing_url, _, _)| existing_url != url);
        }
    }

    pub fn lookup_playlist(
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

#[cfg(test)]
mod tests {
    use super::*;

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
            audio_only: None,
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
