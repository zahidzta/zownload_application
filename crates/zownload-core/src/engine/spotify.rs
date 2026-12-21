// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

//! Public Spotify track, album, and playlist metadata resolver backed by
//! Spotify's embed `__NEXT_DATA__` payload and Pathfinder v2 pagination
//! (>100 tracks without login or API keys), paired with YouTube audio search
//! matching for downloads.

use crate::{
    contract::{
        AnalyzeResult, AppError, AudioEstimateQuality, ErrorCode, PlaylistEstimate,
        PlaylistEstimateQuality, SingleEstimate,
    },
    engine::{
        analysis::{process_error, AnalyzedPayload},
        process::Supervisor,
        EnginePaths,
    },
    format_display_title,
    playlist::{PlaylistEntry, PlaylistSnapshot},
};
use reqwest::{blocking::Client, redirect::Policy, StatusCode};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    ffi::OsString,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock,
    },
    time::{Duration, Instant},
};
use url::Url;

const CHROME_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36";
const MAX_EMBED_BYTES: usize = 4 * 1024 * 1024;
const MAX_PATHFINDER_BYTES: usize = 4 * 1024 * 1024;
const MAX_COVER_BYTES: usize = 5 * 1024 * 1024;
const MAX_SEARCH_JSON_BYTES: usize = 4 * 1024 * 1024;
const MAX_SPOTIFY_PLAYLIST_TRACKS: usize = 2000;
const PATHFINDER_PAGE_SIZE: usize = 100;
const PATHFINDER_TRIGGER_THRESHOLD: usize = 95;
const PATHFINDER_ENDPOINT: &str = "https://api-partner.spotify.com/pathfinder/v2/query";
const PLAYLIST_CONTENTS_HASH: &str =
    "7982b11e21535cd2594badc40030b745671b61a1fa66766e569d45e6364f3422";
const ALBUM_TRACKS_HASH: &str = "3ea563e1d68f486d8df30f69de9dcedae74c77e684b889ba7408c589d30f7f2e";
const SEARCH_TIMEOUT: Duration = Duration::from_secs(30);
const TRACK_CACHE_MAX_ENTRIES: usize = 2048;
const TRACK_CACHE_TTL: Duration = Duration::from_secs(30 * 60);
const AUDIO_OUTPUT_BITRATES: [u32; 4] = [320, 256, 192, 128];

const UNWANTED_KEYWORDS: &[&str] = &[
    "live",
    "remix",
    "cover",
    "karaoke",
    "instrumental",
    "slowed",
    "reverb",
    "nightcore",
    "sped up",
    "8d",
    "bass boosted",
    "acoustic",
    "reaction",
    "tutorial",
    "shorts",
];

const VIDEO_KEYWORDS: &[&str] = &["official music video", "official video", "music video"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpotifyKind {
    Track,
    Album,
    Playlist,
}

impl SpotifyKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Track => "track",
            Self::Album => "album",
            Self::Playlist => "playlist",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SpotifyTarget {
    pub kind: SpotifyKind,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SpotifyTrackMeta {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_sec: u64,
    pub thumbnail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SpotifyDownloadTarget {
    pub youtube_url: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_sec: u64,
    pub thumbnail: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct SearchCandidate {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub duration_sec: Option<f64>,
    pub is_live: bool,
}

struct CachedTrack {
    meta: SpotifyTrackMeta,
    stored_at: Instant,
}

fn track_cache() -> &'static Mutex<HashMap<String, CachedTrack>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CachedTrack>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn remember_track(meta: &SpotifyTrackMeta) {
    if meta.id.is_empty() {
        return;
    }
    let Ok(mut guard) = track_cache().lock() else {
        return;
    };
    let now = Instant::now();
    guard.retain(|_, entry| now.duration_since(entry.stored_at) < TRACK_CACHE_TTL);
    if guard.len() >= TRACK_CACHE_MAX_ENTRIES && !guard.contains_key(&meta.id) {
        if let Some(oldest_key) = guard
            .iter()
            .min_by_key(|(_, entry)| entry.stored_at)
            .map(|(key, _)| key.clone())
        {
            guard.remove(&oldest_key);
        }
    }
    guard.insert(
        meta.id.clone(),
        CachedTrack {
            meta: meta.clone(),
            stored_at: now,
        },
    );
}

fn lookup_track(id: &str) -> Option<SpotifyTrackMeta> {
    let mut guard = track_cache().lock().ok()?;
    let now = Instant::now();
    let entry = guard.get(id)?;
    if now.duration_since(entry.stored_at) >= TRACK_CACHE_TTL {
        guard.remove(id);
        return None;
    }
    Some(entry.meta.clone())
}

fn host_matches(url: &Url, domain: &str) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    host == domain || host.ends_with(&format!(".{domain}"))
}

fn is_shortlink_host(url: &Url) -> bool {
    host_matches(url, "spotify.link")
        || host_matches(url, "spoti.fi")
        || host_matches(url, "spotify.app.link")
}

pub(crate) fn is_spotify_url(url: &Url) -> bool {
    host_matches(url, "open.spotify.com")
        || host_matches(url, "play.spotify.com")
        || is_shortlink_host(url)
}

pub(crate) fn canonical_url(kind: SpotifyKind, id: &str) -> String {
    format!("https://open.spotify.com/{}/{id}", kind.as_str())
}

fn is_valid_spotify_id(segment: &str) -> bool {
    (15..=32).contains(&segment.len()) && segment.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn parse_spotify_path(url: &Url) -> Result<Option<SpotifyTarget>, AppError> {
    if !(host_matches(url, "open.spotify.com") || host_matches(url, "play.spotify.com")) {
        return Ok(None);
    }
    let mut segments: Vec<&str> = url
        .path_segments()
        .map(|iter| iter.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    if let Some(first) = segments.first() {
        if first.to_ascii_lowercase().starts_with("intl-") {
            segments.remove(0);
        }
    }
    if segments.first().is_some_and(|s| *s == "embed") {
        segments.remove(0);
    }
    if segments.len() >= 2 && segments[0] == "user" {
        segments.drain(0..2);
    }
    if segments.len() >= 2 {
        let kind = match segments[0] {
            "track" => Some(SpotifyKind::Track),
            "album" => Some(SpotifyKind::Album),
            "playlist" => Some(SpotifyKind::Playlist),
            _ => None,
        };
        if let Some(kind) = kind {
            if is_valid_spotify_id(segments[1]) {
                return Ok(Some(SpotifyTarget {
                    kind,
                    id: segments[1].to_owned(),
                }));
            }
        }
    }
    Err(AppError::new(
        ErrorCode::UnsupportedSite,
        Some("only public Spotify tracks, albums, and playlists are supported".into()),
    ))
}

fn build_http_client(timeout_secs: u64, redirect_limit: usize) -> Result<Client, AppError> {
    Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .redirect(Policy::limited(redirect_limit))
        .user_agent(CHROME_UA)
        .build()
        .map_err(|err| AppError::new(ErrorCode::Unknown, Some(err.to_string())))
}

fn map_reqwest_error(err: reqwest::Error) -> AppError {
    if err.is_timeout() || err.is_connect() {
        AppError::new(ErrorCode::NoInternet, Some(err.to_string()))
    } else {
        AppError::new(ErrorCode::Unknown, Some(err.to_string()))
    }
}

fn map_http_status(status: StatusCode) -> AppError {
    match status {
        StatusCode::NOT_FOUND => {
            AppError::new(ErrorCode::NotFound, Some("Spotify item not found".into()))
        }
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => AppError::new(
            ErrorCode::PrivateOrRestricted,
            Some("Spotify item is private or restricted".into()),
        ),
        _ => AppError::new(
            ErrorCode::Unknown,
            Some(format!("Spotify returned HTTP {}", status.as_u16())),
        ),
    }
}

fn read_bounded(resp: reqwest::blocking::Response, max_bytes: usize) -> Result<Vec<u8>, AppError> {
    let mut buf = Vec::with_capacity(max_bytes.min(64 * 1024));
    resp.take((max_bytes + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|err| AppError::new(ErrorCode::Unknown, Some(err.to_string())))?;
    if buf.len() > max_bytes {
        buf.truncate(max_bytes);
    }
    Ok(buf)
}

fn check_cancel(cancel: &AtomicBool) -> Result<(), AppError> {
    if cancel.load(Ordering::SeqCst) {
        Err(AppError::new(ErrorCode::Unknown, Some("cancelled".into())))
    } else {
        Ok(())
    }
}

pub(crate) fn parse_spotify_target(
    url: &Url,
    cancel: &AtomicBool,
) -> Result<Option<SpotifyTarget>, AppError> {
    if is_shortlink_host(url) {
        check_cancel(cancel)?;
        let client = build_http_client(15, 5)?;
        let resp = client.get(url.as_str()).send().map_err(map_reqwest_error)?;
        let final_url = resp.url().clone();
        return parse_spotify_path(&final_url);
    }
    parse_spotify_path(url)
}

fn normalize_text(raw: &str) -> String {
    let replaced = raw.replace('\u{00a0}', " ");
    replaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn nonempty_normalized(value: Option<&Value>) -> Option<String> {
    let raw = value?.as_str()?;
    let clean = normalize_text(raw);
    (!clean.is_empty()).then_some(clean)
}

fn extract_track_id_from_uri(uri: &str) -> Option<String> {
    let id = uri.strip_prefix("spotify:track:")?;
    is_valid_spotify_id(id).then(|| id.to_owned())
}

fn extract_next_data_json(html: &str) -> Option<&str> {
    let marker = r#"<script id="__NEXT_DATA__""#;
    let start = html.find(marker)?;
    let after_tag = html[start..].find('>')? + start + 1;
    let end = html[after_tag..].find("</script>")? + after_tag;
    Some(html[after_tag..end].trim())
}

fn pick_best_from_sources(items: &[Value], width_key: &str) -> Option<String> {
    let mut best: Option<(u64, &str)> = None;
    let mut fallback: Option<&str> = None;
    for item in items {
        let Some(url) = item.get("url").and_then(Value::as_str) else {
            continue;
        };
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            continue;
        }
        if fallback.is_none() {
            fallback = Some(url);
        }
        let width = item.get(width_key).and_then(Value::as_u64).unwrap_or(0);
        if width > 0 {
            let prefer = match best {
                None => true,
                Some((best_w, _)) => {
                    if width == 640 && best_w != 640 {
                        true
                    } else if best_w == 640 {
                        false
                    } else {
                        width > best_w
                    }
                }
            };
            if prefer {
                best = Some((width, url));
            }
        }
    }
    best.map(|(_, url)| url.to_owned())
        .or_else(|| fallback.map(str::to_owned))
}

fn pick_best_image(entity: &Value) -> Option<String> {
    if let Some(items) = entity
        .pointer("/visualIdentity/image")
        .and_then(Value::as_array)
    {
        if let Some(url) = pick_best_from_sources(items, "maxWidth") {
            return Some(url);
        }
    }
    if let Some(items) = entity
        .pointer("/coverArt/sources")
        .and_then(Value::as_array)
    {
        if let Some(url) = pick_best_from_sources(items, "width") {
            return Some(url);
        }
    }
    None
}

fn parse_embed_next_data(html: &str) -> Result<(Value, Option<String>), AppError> {
    let json_text = extract_next_data_json(html).ok_or_else(|| {
        AppError::new(
            ErrorCode::Unknown,
            Some("Spotify embed page did not contain __NEXT_DATA__".into()),
        )
    })?;
    let root: Value = serde_json::from_str(json_text).map_err(|err| {
        AppError::new(
            ErrorCode::Unknown,
            Some(format!("invalid Spotify embed JSON: {err}")),
        )
    })?;
    let entity = root
        .pointer("/props/pageProps/state/data/entity")
        .filter(|v| v.is_object())
        .cloned()
        .ok_or_else(|| {
            AppError::new(
                ErrorCode::NotFound,
                Some("Spotify item metadata is unavailable".into()),
            )
        })?;
    let token = root
        .pointer("/props/pageProps/state/settings/session/accessToken")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
        .map(str::to_owned);
    Ok((entity, token))
}

fn fetch_embed_state(
    kind: SpotifyKind,
    id: &str,
    cancel: &AtomicBool,
) -> Result<(Value, Option<String>), AppError> {
    check_cancel(cancel)?;
    let client = build_http_client(15, 5)?;
    let embed_url = format!("https://open.spotify.com/embed/{}/{id}", kind.as_str());
    let resp = client.get(&embed_url).send().map_err(map_reqwest_error)?;
    if !resp.status().is_success() {
        return Err(map_http_status(resp.status()));
    }
    let bytes = read_bounded(resp, MAX_EMBED_BYTES)?;
    let html = String::from_utf8_lossy(&bytes);
    parse_embed_next_data(&html)
}

fn parse_track_entity(id: &str, entity: &Value) -> Result<SpotifyTrackMeta, AppError> {
    let title = nonempty_normalized(entity.get("title"))
        .or_else(|| nonempty_normalized(entity.get("name")))
        .ok_or_else(|| {
            AppError::new(
                ErrorCode::Unknown,
                Some("Spotify track has no title".into()),
            )
        })?;
    let artist = entity
        .get("artists")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| nonempty_normalized(item.get("name")))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|s| !s.is_empty())
        .or_else(|| nonempty_normalized(entity.get("subtitle")))
        .unwrap_or_default();
    let duration_ms = entity.get("duration").and_then(Value::as_u64).unwrap_or(0);
    let duration_sec = (duration_ms + 500) / 1000;
    let thumbnail = pick_best_image(entity);
    Ok(SpotifyTrackMeta {
        id: id.to_owned(),
        title,
        artist,
        album: None,
        duration_sec,
        thumbnail,
    })
}

fn parse_embed_track_list(
    entity: &Value,
    album_name: Option<&str>,
    default_thumbnail: Option<&str>,
) -> Vec<SpotifyTrackMeta> {
    let Some(items) = entity.get("trackList").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut tracks = Vec::with_capacity(items.len());
    for item in items {
        let Some(uri) = item.get("uri").and_then(Value::as_str) else {
            continue;
        };
        let Some(id) = extract_track_id_from_uri(uri) else {
            continue;
        };
        let Some(title) = nonempty_normalized(item.get("title"))
            .or_else(|| nonempty_normalized(item.get("name")))
        else {
            continue;
        };
        let artist = nonempty_normalized(item.get("subtitle")).unwrap_or_default();
        let duration_ms = item.get("duration").and_then(Value::as_u64).unwrap_or(0);
        tracks.push(SpotifyTrackMeta {
            id,
            title,
            artist,
            album: album_name.map(str::to_owned),
            duration_sec: (duration_ms + 500) / 1000,
            thumbnail: default_thumbnail.map(str::to_owned),
        });
    }
    tracks
}

fn parse_pathfinder_playlist_page(body: &Value) -> Option<(Option<usize>, Vec<SpotifyTrackMeta>)> {
    let content = body.pointer("/data/playlistV2/content")?;
    let total = content
        .get("totalCount")
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok());
    let items = content.get("items")?.as_array()?;
    let mut tracks = Vec::with_capacity(items.len());
    for item in items {
        let Some(data) = item.pointer("/itemV2/data") else {
            continue;
        };
        if data.get("__typename").and_then(Value::as_str) != Some("Track") {
            continue;
        }
        let Some(uri) = data.get("uri").and_then(Value::as_str) else {
            continue;
        };
        let Some(id) = extract_track_id_from_uri(uri) else {
            continue;
        };
        let Some(title) = nonempty_normalized(data.get("name")) else {
            continue;
        };
        let artist = data
            .pointer("/artists/items")
            .and_then(Value::as_array)
            .map(|artists| {
                artists
                    .iter()
                    .filter_map(|a| nonempty_normalized(a.pointer("/profile/name")))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let duration_ms = data
            .pointer("/trackDuration/totalMilliseconds")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let album = nonempty_normalized(data.pointer("/albumOfTrack/name"));
        let thumbnail = data
            .pointer("/albumOfTrack/coverArt/sources")
            .and_then(Value::as_array)
            .and_then(|sources| pick_best_from_sources(sources, "width"));
        tracks.push(SpotifyTrackMeta {
            id,
            title,
            artist,
            album,
            duration_sec: (duration_ms + 500) / 1000,
            thumbnail,
        });
    }
    Some((total, tracks))
}

fn parse_pathfinder_album_page(
    body: &Value,
    album_name: Option<&str>,
    album_thumbnail: Option<&str>,
) -> Option<(Option<usize>, Vec<SpotifyTrackMeta>)> {
    let tracks_node = body.pointer("/data/album/tracks")?;
    let total = tracks_node
        .get("totalCount")
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok());
    let items = tracks_node.get("items")?.as_array()?;
    let mut tracks = Vec::with_capacity(items.len());
    for item in items {
        let Some(track) = item.get("track") else {
            continue;
        };
        let Some(uri) = track.get("uri").and_then(Value::as_str) else {
            continue;
        };
        let Some(id) = extract_track_id_from_uri(uri) else {
            continue;
        };
        let Some(title) = nonempty_normalized(track.get("name")) else {
            continue;
        };
        let artist = track
            .pointer("/artists/items")
            .and_then(Value::as_array)
            .map(|artists| {
                artists
                    .iter()
                    .filter_map(|a| nonempty_normalized(a.pointer("/profile/name")))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let duration_ms = track
            .pointer("/duration/totalMilliseconds")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        tracks.push(SpotifyTrackMeta {
            id,
            title,
            artist,
            album: album_name.map(str::to_owned),
            duration_sec: (duration_ms + 500) / 1000,
            thumbnail: album_thumbnail.map(str::to_owned),
        });
    }
    Some((total, tracks))
}

fn post_pathfinder(
    client: &Client,
    token: &str,
    operation: &str,
    hash: &str,
    variables: Value,
) -> Option<Value> {
    let payload = json!({
        "variables": variables,
        "operationName": operation,
        "extensions": {
            "persistedQuery": {
                "version": 1,
                "sha256Hash": hash,
            }
        }
    });
    let body = serde_json::to_vec(&payload).ok()?;
    let resp = client
        .post(PATHFINDER_ENDPOINT)
        .header("Authorization", format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .header("App-Platform", "WebPlayer")
        .body(body)
        .send()
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = read_bounded(resp, MAX_PATHFINDER_BYTES).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn fetch_pathfinder_collection(
    kind: SpotifyKind,
    id: &str,
    token: &str,
    album_name: Option<&str>,
    album_thumbnail: Option<&str>,
    cancel: &AtomicBool,
) -> Result<Option<Vec<SpotifyTrackMeta>>, AppError> {
    let client = build_http_client(15, 5)?;
    let (operation, hash) = match kind {
        SpotifyKind::Playlist => ("fetchPlaylistContents", PLAYLIST_CONTENTS_HASH),
        SpotifyKind::Album => ("queryAlbumTracks", ALBUM_TRACKS_HASH),
        SpotifyKind::Track => return Ok(None),
    };
    let uri = format!("spotify:{}:{id}", kind.as_str());
    let mut offset = 0usize;
    let mut collected = Vec::new();
    while collected.len() < MAX_SPOTIFY_PLAYLIST_TRACKS {
        check_cancel(cancel)?;
        let vars = json!({
            "uri": uri,
            "offset": offset,
            "limit": PATHFINDER_PAGE_SIZE,
        });
        let Some(body) = post_pathfinder(&client, token, operation, hash, vars) else {
            return Ok((!collected.is_empty()).then_some(collected));
        };
        let parsed = match kind {
            SpotifyKind::Playlist => parse_pathfinder_playlist_page(&body),
            SpotifyKind::Album => parse_pathfinder_album_page(&body, album_name, album_thumbnail),
            SpotifyKind::Track => None,
        };
        let Some((total, page_tracks)) = parsed else {
            return Ok((!collected.is_empty()).then_some(collected));
        };
        let raw_count = match kind {
            SpotifyKind::Playlist => body
                .pointer("/data/playlistV2/content/items")
                .and_then(Value::as_array)
                .map_or(0, Vec::len),
            SpotifyKind::Album => body
                .pointer("/data/album/tracks/items")
                .and_then(Value::as_array)
                .map_or(0, Vec::len),
            SpotifyKind::Track => 0,
        };
        if raw_count == 0 {
            break;
        }
        let remaining = MAX_SPOTIFY_PLAYLIST_TRACKS.saturating_sub(collected.len());
        collected.extend(page_tracks.into_iter().take(remaining));
        offset += raw_count;
        if let Some(total) = total {
            if offset >= total {
                break;
            }
        } else if raw_count < PATHFINDER_PAGE_SIZE {
            break;
        }
    }
    Ok((!collected.is_empty()).then_some(collected))
}

struct CollectionData {
    title: String,
    author: String,
    thumbnail: Option<String>,
    tracks: Vec<SpotifyTrackMeta>,
}

fn fetch_collection(
    kind: SpotifyKind,
    id: &str,
    cancel: &AtomicBool,
) -> Result<CollectionData, AppError> {
    let (entity, token) = fetch_embed_state(kind, id, cancel)?;
    let title = nonempty_normalized(entity.get("title"))
        .or_else(|| nonempty_normalized(entity.get("name")))
        .unwrap_or_else(|| "Spotify Playlist".into());
    let author = nonempty_normalized(entity.get("subtitle")).unwrap_or_default();
    let thumbnail = pick_best_image(&entity);
    let album_name = (kind == SpotifyKind::Album).then_some(title.as_str());
    let embed_tracks = parse_embed_track_list(&entity, album_name, thumbnail.as_deref());
    let tracks = if embed_tracks.len() >= PATHFINDER_TRIGGER_THRESHOLD {
        if let Some(ref bearer) = token {
            match fetch_pathfinder_collection(
                kind,
                id,
                bearer,
                album_name,
                thumbnail.as_deref(),
                cancel,
            )? {
                Some(full) if full.len() > embed_tracks.len() => full,
                _ => embed_tracks,
            }
        } else {
            embed_tracks
        }
    } else {
        embed_tracks
    };
    if tracks.is_empty() {
        return Err(AppError::new(
            ErrorCode::NotFound,
            Some("Spotify collection has no playable tracks".into()),
        ));
    }
    for track in &tracks {
        remember_track(track);
    }
    Ok(CollectionData {
        title,
        author,
        thumbnail,
        tracks,
    })
}

fn mp3_single_estimates(duration_sec: u64) -> Option<Vec<SingleEstimate>> {
    if duration_sec == 0 {
        return None;
    }
    Some(
        AUDIO_OUTPUT_BITRATES
            .iter()
            .map(|&bitrate| SingleEstimate::Mp3 {
                quality: AudioEstimateQuality::Audio { bitrate },
                estimated_bytes: u64::from(bitrate) * 125 * duration_sec,
            })
            .collect(),
    )
}

fn mp3_playlist_estimates(tracks: &[SpotifyTrackMeta]) -> Option<Vec<PlaylistEstimate>> {
    let total_duration_sec: u64 = tracks.iter().map(|t| t.duration_sec).sum();
    if total_duration_sec == 0 {
        return None;
    }
    Some(vec![
        PlaylistEstimate::Mp3 {
            quality: PlaylistEstimateQuality::Max,
            estimated_bytes: total_duration_sec * 40_000,
        },
        PlaylistEstimate::Mp3 {
            quality: PlaylistEstimateQuality::Min,
            estimated_bytes: total_duration_sec * 16_000,
        },
    ])
}

pub(crate) fn analyze_spotify(
    input_url: &str,
    parsed: &Url,
    cancel: &AtomicBool,
) -> Result<AnalyzedPayload, AppError> {
    let target = parse_spotify_target(parsed, cancel)?.ok_or_else(|| {
        AppError::new(
            ErrorCode::UnsupportedSite,
            Some("unsupported Spotify URL".into()),
        )
    })?;
    match target.kind {
        SpotifyKind::Track => {
            let (entity, _) = fetch_embed_state(SpotifyKind::Track, &target.id, cancel)?;
            let meta = parse_track_entity(&target.id, &entity)?;
            remember_track(&meta);
            Ok(AnalyzedPayload {
                result: AnalyzeResult::Single {
                    url: input_url.to_owned(),
                    title: meta.title,
                    author: meta.artist,
                    thumbnail: meta.thumbnail,
                    duration_sec: meta.duration_sec,
                    site: "Spotify".into(),
                    video_heights: Vec::new(),
                    audio_output_bitrates: AUDIO_OUTPUT_BITRATES.to_vec(),
                    estimates: mp3_single_estimates(meta.duration_sec),
                },
                single_json: None,
                playlist: None,
            })
        }
        SpotifyKind::Album | SpotifyKind::Playlist => {
            let data = fetch_collection(target.kind, &target.id, cancel)?;
            let item_count = u32::try_from(data.tracks.len()).map_err(|_| {
                AppError::new(ErrorCode::Unknown, Some("playlist is too large".into()))
            })?;
            let entries: Vec<PlaylistEntry> = data
                .tracks
                .iter()
                .map(|track| PlaylistEntry {
                    url: canonical_url(SpotifyKind::Track, &track.id),
                    title: format_display_title(Some(&track.artist), &track.title),
                })
                .collect();
            let item_titles: Vec<String> = entries.iter().map(|e| e.title.clone()).collect();
            let snapshot = PlaylistSnapshot {
                entries,
                next_index: 0,
            };
            let raw_title = data.title.clone();
            Ok(AnalyzedPayload {
                result: AnalyzeResult::Playlist {
                    url: input_url.to_owned(),
                    title: data.title,
                    author: data.author,
                    thumbnail: data.thumbnail,
                    site: "Spotify".into(),
                    item_count,
                    item_titles,
                    estimates: mp3_playlist_estimates(&data.tracks),
                    audio_only: Some(true),
                },
                single_json: None,
                playlist: Some((raw_title, snapshot)),
            })
        }
    }
}

pub(crate) fn expand_spotify_playlist(
    input_url: &str,
    parsed: &Url,
    cancel: &AtomicBool,
) -> Result<(String, PlaylistSnapshot), AppError> {
    let target = parse_spotify_target(parsed, cancel)?.ok_or_else(|| {
        AppError::new(
            ErrorCode::UnsupportedSite,
            Some("unsupported Spotify URL".into()),
        )
    })?;
    if target.kind == SpotifyKind::Track {
        return Err(AppError::new(
            ErrorCode::InvalidUrl,
            Some(format!("URL is a track, not a playlist: {input_url}")),
        ));
    }
    let data = fetch_collection(target.kind, &target.id, cancel)?;
    let entries = data
        .tracks
        .into_iter()
        .map(|track| PlaylistEntry {
            url: canonical_url(SpotifyKind::Track, &track.id),
            title: format_display_title(Some(&track.artist), &track.title),
        })
        .collect();
    Ok((
        data.title,
        PlaylistSnapshot {
            entries,
            next_index: 0,
        },
    ))
}

fn search_args(paths: &EnginePaths, query: &str) -> Vec<OsString> {
    let mut runtime = OsString::from("quickjs:");
    runtime.push(&paths.quickjs);
    vec![
        "--ignore-config".into(),
        "--no-plugin-dirs".into(),
        "--no-remote-components".into(),
        "--no-warnings".into(),
        "--ignore-no-formats-error".into(),
        "--cache-dir".into(),
        paths.yt_dlp_cache_dir().into_os_string(),
        "--no-js-runtimes".into(),
        "--js-runtimes".into(),
        runtime,
        "--flat-playlist".into(),
        "--dump-single-json".into(),
        "--socket-timeout".into(),
        "15".into(),
        "--retries".into(),
        "0".into(),
        "--extractor-retries".into(),
        "0".into(),
        "--".into(),
        query.into(),
    ]
}

fn primary_artist(artist: &str) -> &str {
    artist.split(',').next().unwrap_or(artist).trim()
}

fn contains_term(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    haystack.contains(needle)
}

pub(crate) fn pick_best_youtube_match(
    meta: &SpotifyTrackMeta,
    candidates: &[SearchCandidate],
) -> Option<String> {
    let sp_title = normalize_text(&meta.title).to_ascii_lowercase();
    let sp_artist = normalize_text(primary_artist(&meta.artist)).to_ascii_lowercase();
    let target_dur = meta.duration_sec as f64;
    let mut best: Option<(i32, &str)> = None;

    for cand in candidates {
        if cand.id.trim().is_empty() || cand.is_live {
            continue;
        }
        let cand_title = normalize_text(&cand.title).to_ascii_lowercase();
        let cand_channel = normalize_text(&cand.channel).to_ascii_lowercase();
        let mut score = 0i32;

        if target_dur > 0.0 {
            if let Some(dur) = cand.duration_sec.filter(|d| d.is_finite() && *d > 0.0) {
                let diff = (dur - target_dur).abs();
                score += if diff <= 3.0 {
                    60
                } else if diff <= 8.0 {
                    45
                } else if diff <= 15.0 {
                    25
                } else if diff <= 30.0 {
                    5
                } else {
                    let over = (diff - 30.0).round() as i32;
                    let mut penalty = -over.min(60);
                    if diff > 180.0 {
                        penalty -= 100;
                    }
                    penalty
                };
            }
        }

        if cand_channel.ends_with(" - topic") {
            score += 40;
        }
        if contains_term(&cand_title, &sp_title) {
            score += 25;
        }
        if contains_term(&cand_title, &sp_artist) || contains_term(&cand_channel, &sp_artist) {
            score += 20;
        }
        if cand_title.contains("official audio") || cand_title.contains("audio") {
            score += 10;
        }
        for keyword in UNWANTED_KEYWORDS {
            if cand_title.contains(keyword) && !sp_title.contains(keyword) {
                score -= 35;
            }
        }
        if VIDEO_KEYWORDS.iter().any(|kw| cand_title.contains(kw)) {
            score -= 8;
        }

        match best {
            None => best = Some((score, cand.id.as_str())),
            Some((best_score, _)) if score > best_score => best = Some((score, cand.id.as_str())),
            _ => {}
        }
    }

    best.map(|(_, id)| format!("https://www.youtube.com/watch?v={id}"))
}

fn parse_search_candidates(stdout: &[u8]) -> Vec<SearchCandidate> {
    let Ok(root) = serde_json::from_slice::<Value>(stdout) else {
        return Vec::new();
    };
    let Some(entries) = root.get("entries").and_then(Value::as_array) else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| {
            let id = entry.get("id").and_then(Value::as_str)?.trim();
            if id.is_empty() {
                return None;
            }
            let title = entry
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let channel = entry
                .get("channel")
                .or_else(|| entry.get("uploader"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let duration_sec = entry.get("duration").and_then(Value::as_f64);
            let is_live = entry
                .get("live_status")
                .and_then(Value::as_str)
                .is_some_and(|s| s == "is_live")
                || entry
                    .get("is_live")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
            Some(SearchCandidate {
                id: id.to_owned(),
                title,
                channel,
                duration_sec,
                is_live,
            })
        })
        .collect()
}

pub(crate) fn resolve_spotify_download(
    paths: &EnginePaths,
    supervisor: &Supervisor,
    input_url: &str,
    cancel: &AtomicBool,
) -> Result<SpotifyDownloadTarget, AppError> {
    let parsed = Url::parse(input_url)
        .map_err(|err| AppError::new(ErrorCode::InvalidUrl, Some(err.to_string())))?;
    let target = parse_spotify_target(&parsed, cancel)?.ok_or_else(|| {
        AppError::new(
            ErrorCode::UnsupportedSite,
            Some("unsupported Spotify URL".into()),
        )
    })?;
    if target.kind != SpotifyKind::Track {
        return Err(AppError::new(
            ErrorCode::InvalidUrl,
            Some("Spotify URL is not a track".into()),
        ));
    }
    let meta = match lookup_track(&target.id) {
        Some(cached) => cached,
        None => {
            let (entity, _) = fetch_embed_state(SpotifyKind::Track, &target.id, cancel)?;
            let parsed_meta = parse_track_entity(&target.id, &entity)?;
            remember_track(&parsed_meta);
            parsed_meta
        }
    };
    let query = if meta.artist.is_empty() {
        format!("ytsearch5:{}", meta.title)
    } else {
        format!("ytsearch5:{} - {}", meta.artist, meta.title)
    };
    let args = search_args(paths, &query);
    let output = supervisor
        .run(
            &paths.yt_dlp,
            &args,
            SEARCH_TIMEOUT,
            MAX_SEARCH_JSON_BYTES,
            cancel,
        )
        .map_err(process_error)?;
    if !output.status.success() {
        return Err(AppError::new(
            ErrorCode::NotFound,
            Some("failed to search audio source for Spotify track".into()),
        ));
    }
    let candidates = parse_search_candidates(&output.stdout);
    let youtube_url = pick_best_youtube_match(&meta, &candidates).ok_or_else(|| {
        AppError::new(
            ErrorCode::NotFound,
            Some("no matching audio source found for Spotify track".into()),
        )
    })?;
    Ok(SpotifyDownloadTarget {
        youtube_url,
        title: meta.title,
        artist: meta.artist,
        album: meta.album,
        duration_sec: meta.duration_sec,
        thumbnail: meta.thumbnail,
    })
}

fn sniff_image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("png")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

pub(crate) fn download_cover_image(url: &str, work_dir: &Path) -> Option<PathBuf> {
    let client = build_http_client(10, 5).ok()?;
    let resp = client.get(url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = read_bounded(resp, MAX_COVER_BYTES).ok()?;
    let ext = sniff_image_extension(&bytes)?;
    let path = work_dir.join(format!("spotify_cover.{ext}"));
    fs::write(&path, bytes).ok()?;
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_supported_and_rejects_unsupported_spotify_urls() {
        let cancel = AtomicBool::new(false);
        let cases = [
            (
                "https://open.spotify.com/track/4cOdK2wGLETKBW3PvgPWqT?si=abc",
                SpotifyKind::Track,
                "4cOdK2wGLETKBW3PvgPWqT",
            ),
            (
                "https://open.spotify.com/intl-es/album/4aawyAB9vmqN3uQ7FjRGTy",
                SpotifyKind::Album,
                "4aawyAB9vmqN3uQ7FjRGTy",
            ),
            (
                "https://open.spotify.com/embed/playlist/37i9dQZF1DX4o1oenSJRJd",
                SpotifyKind::Playlist,
                "37i9dQZF1DX4o1oenSJRJd",
            ),
            (
                "https://play.spotify.com/user/spotify/playlist/3cEYpjA9oz9GiPac4AsH4n",
                SpotifyKind::Playlist,
                "3cEYpjA9oz9GiPac4AsH4n",
            ),
        ];
        for (raw, kind, id) in cases {
            let url = Url::parse(raw).unwrap();
            assert!(is_spotify_url(&url));
            let parsed = parse_spotify_target(&url, &cancel).unwrap().unwrap();
            assert_eq!(parsed.kind, kind);
            assert_eq!(parsed.id, id);
        }

        for unsupported in [
            "https://open.spotify.com/artist/0gxyHStUsqpMadRV0Di1Qt",
            "https://open.spotify.com/episode/4cOdK2wGLETKBW3PvgPWqT",
            "https://open.spotify.com/collection/tracks",
        ] {
            let url = Url::parse(unsupported).unwrap();
            let err = parse_spotify_target(&url, &cancel).unwrap_err();
            assert_eq!(err.code, ErrorCode::UnsupportedSite);
        }
    }

    #[test]
    fn parses_embed_track_album_and_playlist_with_nbsp_normalization() {
        let track_html = r#"<html><script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"state":{"settings":{"session":{"accessToken":"tok123"}},"data":{"entity":{"type":"track","title":"Never Gonna Give You Up","artists":[{"name":"Rick Astley"}],"duration":213560,"visualIdentity":{"image":[{"url":"https://i.scdn.co/300","maxWidth":300},{"url":"https://i.scdn.co/640","maxWidth":640}]}}}}}}}</script></html>"#;
        let (entity, token) = parse_embed_next_data(track_html).unwrap();
        assert_eq!(token.as_deref(), Some("tok123"));
        let track = parse_track_entity("4cOdK2wGLETKBW3PvgPWqT", &entity).unwrap();
        assert_eq!(track.title, "Never Gonna Give You Up");
        assert_eq!(track.artist, "Rick Astley");
        assert_eq!(track.duration_sec, 214);
        assert_eq!(track.thumbnail.as_deref(), Some("https://i.scdn.co/640"));

        let album_entity = json!({
            "type": "album",
            "title": "Global Warming",
            "trackList": [
                {
                    "uri": "spotify:track:6OmhkSOpvYBokMKQxpIGx2",
                    "title": "Global Warming",
                    "subtitle": "Pitbull,\u{00a0}Sensato",
                    "duration": 85400
                },
                {
                    "uri": "spotify:local:ignored",
                    "title": "Local File",
                    "duration": 1000
                }
            ]
        });
        let tracks =
            parse_embed_track_list(&album_entity, Some("Global Warming"), Some("https://img"));
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].artist, "Pitbull, Sensato");
        assert_eq!(tracks[0].album.as_deref(), Some("Global Warming"));
        assert_eq!(tracks[0].duration_sec, 85);
    }

    #[test]
    fn parses_pathfinder_playlist_and_album_pages() {
        let playlist_body = json!({
            "data": {
                "playlistV2": {
                    "content": {
                        "totalCount": 150,
                        "items": [
                            {
                                "itemV2": {
                                    "data": {
                                        "__typename": "Episode",
                                        "uri": "spotify:episode:123456789012345678"
                                    }
                                }
                            },
                            {
                                "itemV2": {
                                    "data": {
                                        "__typename": "Track",
                                        "uri": "spotify:track:1RKUoGiLEbcXN4GY4spQDx",
                                        "name": "Clint Eastwood",
                                        "trackDuration": { "totalMilliseconds": 340920 },
                                        "artists": { "items": [ { "profile": { "name": "Gorillaz" } } ] },
                                        "albumOfTrack": {
                                            "name": "Gorillaz",
                                            "coverArt": {
                                                "sources": [
                                                    { "width": 300, "url": "https://i.scdn.co/300" },
                                                    { "width": 640, "url": "https://i.scdn.co/640" }
                                                ]
                                            }
                                        }
                                    }
                                }
                            }
                        ]
                    }
                }
            }
        });
        let (total, tracks) = parse_pathfinder_playlist_page(&playlist_body).unwrap();
        assert_eq!(total, Some(150));
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].id, "1RKUoGiLEbcXN4GY4spQDx");
        assert_eq!(tracks[0].album.as_deref(), Some("Gorillaz"));
        assert_eq!(
            tracks[0].thumbnail.as_deref(),
            Some("https://i.scdn.co/640")
        );
        assert_eq!(tracks[0].duration_sec, 341);

        let album_body = json!({
            "data": {
                "album": {
                    "tracks": {
                        "totalCount": 18,
                        "items": [
                            {
                                "track": {
                                    "uri": "spotify:track:6OmhkSOpvYBokMKQxpIGx2",
                                    "name": "Global Warming",
                                    "duration": { "totalMilliseconds": 85400 },
                                    "artists": {
                                        "items": [
                                            { "profile": { "name": "Pitbull" } },
                                            { "profile": { "name": "Sensato" } }
                                        ]
                                    }
                                }
                            }
                        ]
                    }
                }
            }
        });
        let (total, album_tracks) =
            parse_pathfinder_album_page(&album_body, Some("Global Warming"), Some("https://cover"))
                .unwrap();
        assert_eq!(total, Some(18));
        assert_eq!(album_tracks.len(), 1);
        assert_eq!(album_tracks[0].artist, "Pitbull, Sensato");
        assert_eq!(album_tracks[0].album.as_deref(), Some("Global Warming"));
    }

    #[test]
    fn picks_best_youtube_match_with_topic_and_duration_scoring() {
        let meta = SpotifyTrackMeta {
            id: "1RKUoGiLEbcXN4GY4spQDx".into(),
            title: "Clint Eastwood".into(),
            artist: "Gorillaz".into(),
            album: Some("Gorillaz".into()),
            duration_sec: 341,
            thumbnail: None,
        };
        let candidates = vec![
            SearchCandidate {
                id: "short_mv".into(),
                title: "Gorillaz - Clint Eastwood (Official Video)".into(),
                channel: "Gorillaz".into(),
                duration_sec: Some(267.0),
                is_live: false,
            },
            SearchCandidate {
                id: "live_perf".into(),
                title: "Gorillaz - Clint Eastwood (Live)".into(),
                channel: "Gorillaz".into(),
                duration_sec: Some(341.0),
                is_live: false,
            },
            SearchCandidate {
                id: "topic_exact".into(),
                title: "Clint Eastwood".into(),
                channel: "Gorillaz - Topic".into(),
                duration_sec: Some(341.0),
                is_live: false,
            },
        ];
        assert_eq!(
            pick_best_youtube_match(&meta, &candidates).as_deref(),
            Some("https://www.youtube.com/watch?v=topic_exact")
        );

        let remix_meta = SpotifyTrackMeta {
            title: "Song (Remix)".into(),
            ..meta.clone()
        };
        let remix_candidates = vec![SearchCandidate {
            id: "remix_ok".into(),
            title: "Gorillaz - Song (Remix)".into(),
            channel: "Gorillaz - Topic".into(),
            duration_sec: Some(341.0),
            is_live: false,
        }];
        assert_eq!(
            pick_best_youtube_match(&remix_meta, &remix_candidates).as_deref(),
            Some("https://www.youtube.com/watch?v=remix_ok")
        );

        let live_only = vec![SearchCandidate {
            id: "livestream".into(),
            title: "Gorillaz Radio".into(),
            channel: "Gorillaz".into(),
            duration_sec: None,
            is_live: true,
        }];
        assert_eq!(pick_best_youtube_match(&meta, &live_only), None);
    }
}
