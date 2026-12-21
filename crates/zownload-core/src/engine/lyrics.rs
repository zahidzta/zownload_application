// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

//! Automatic, best-effort synced lyrics lookup via LRCLIB and pure-Rust
//! ID3v2.3 (`SYLT` + `USLT`) embedding inside downloaded MP3 files for
//! Spotify, YouTube / YouTube Music, and SoundCloud.

use reqwest::blocking::Client;
use serde_json::Value;
use std::{
    fs,
    io::{self, Read},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use url::Url;

const LRCLIB_USER_AGENT: &str = "Zownload/1.2.0";
const LRCLIB_GET_URL: &str = "https://lrclib.net/api/get";
const LRCLIB_SEARCH_URL: &str = "https://lrclib.net/api/search";
const LRCLIB_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_LRCLIB_BYTES: usize = 1024 * 1024;
const MIN_DURATION_SEC: f64 = 30.0;
const MAX_DURATION_SEC: f64 = 900.0;
const MAX_DURATION_DELTA_SEC: f64 = 25.0;

const NOISY_TAGS: &[&str] = &[
    "official music video",
    "official lyric video",
    "official audio",
    "official video",
    "official visualizer",
    "music video",
    "lyric video",
    "video oficial",
    "audio oficial",
    "visualizer",
    "lyrics",
    "lyric",
    "letra",
    "audio",
    "remaster",
    "remastered",
    "4k",
    "hd",
    "hq",
    "mv",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LyricsData {
    pub synced_lrc: Option<String>,
    pub plain_text: Option<String>,
    pub synced_lines: Vec<(String, u32)>,
}

fn host_matches(url: &Url, domain: &str) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    host == domain || host.ends_with(&format!(".{domain}"))
}

pub(crate) fn is_lyrics_eligible_url(raw_url: &str) -> bool {
    let Ok(url) = Url::parse(raw_url.trim()) else {
        return false;
    };
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    super::spotify::is_spotify_url(&url)
        || host_matches(&url, "youtube.com")
        || host_matches(&url, "youtu.be")
        || host_matches(&url, "soundcloud.com")
        || host_matches(&url, "snd.sc")
}

fn normalize_ws(raw: &str) -> String {
    raw.replace('\u{00a0}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn strip_topic_suffix(artist: &str) -> String {
    let clean = normalize_ws(artist);
    for suffix in [" - Topic", " - topic", " – Topic", " — Topic"] {
        if let Some(stripped) = clean.strip_suffix(suffix) {
            let trimmed = stripped.trim();
            if !trimmed.is_empty() {
                return trimmed.to_owned();
            }
        }
    }
    clean
}

fn is_noisy_tag(content: &str) -> bool {
    let lower = content.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    if NOISY_TAGS.iter().any(|tag| lower.contains(tag)) {
        return true;
    }
    // Common year-only or resolution tags like "(2022)" or "(1080p)".
    lower == "official"
        || lower.ends_with("p")
            && lower[..lower.len() - 1].chars().all(|c| c.is_ascii_digit())
            && lower.len() >= 4
}

fn strip_noisy_brackets(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let close = match ch {
            '(' => Some(')'),
            '[' => Some(']'),
            _ => None,
        };
        if let Some(end_ch) = close {
            if let Some(rel) = chars[i + 1..].iter().position(|&c| c == end_ch) {
                let inner: String = chars[i + 1..i + 1 + rel].iter().collect();
                if is_noisy_tag(&inner) {
                    i = i + 1 + rel + 1;
                    out.push(' ');
                    continue;
                }
            }
        }
        out.push(ch);
        i += 1;
    }
    out
}

fn clean_title_noise(raw: &str) -> String {
    let first_pipe = raw.split(" | ").next().unwrap_or(raw);
    let stripped = strip_noisy_brackets(first_pipe);
    normalize_ws(&stripped)
}

fn split_artist_title(title: &str) -> Option<(String, String)> {
    for sep in [" - ", " – ", " — "] {
        if let Some((left, right)) = title.split_once(sep) {
            let a = normalize_ws(left);
            let t = normalize_ws(right);
            if !a.is_empty() && !t.is_empty() {
                return Some((a, t));
            }
        }
    }
    None
}

pub(crate) fn clean_lyrics_query(
    artist: &str,
    title: &str,
    track_override: Option<&str>,
) -> (String, String) {
    let clean_artist = strip_topic_suffix(artist);
    if let Some(track) = track_override.map(normalize_ws).filter(|s| !s.is_empty()) {
        return (clean_artist, clean_title_noise(&track));
    }
    let cleaned_title = clean_title_noise(title);
    if let Some((parsed_artist, parsed_title)) = split_artist_title(&cleaned_title) {
        return (parsed_artist, parsed_title);
    }
    (clean_artist, cleaned_title)
}

fn fallback_lyrics_query(
    artist: &str,
    title: &str,
    primary: &(String, String),
) -> Option<(String, String)> {
    let clean_artist = strip_topic_suffix(artist);
    let cleaned_title = clean_title_noise(title);
    if !clean_artist.is_empty()
        && !cleaned_title.is_empty()
        && (clean_artist != primary.0 || cleaned_title != primary.1)
    {
        Some((clean_artist, cleaned_title))
    } else {
        None
    }
}

fn parse_lrc_timestamp(token: &str) -> Option<i64> {
    let (min_str, rest) = token.split_once(':')?;
    if min_str.is_empty() || !min_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let minutes: i64 = min_str.parse().ok()?;
    let (sec_str, frac_str) = match rest.split_once('.') {
        Some((s, f)) => (s, f),
        None => (rest, ""),
    };
    if sec_str.is_empty() || !sec_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let seconds: i64 = sec_str.parse().ok()?;
    let millis: i64 = if frac_str.is_empty() {
        0
    } else if frac_str.bytes().all(|b| b.is_ascii_digit()) {
        match frac_str.len() {
            1 => frac_str.parse::<i64>().ok()? * 100,
            2 => frac_str.parse::<i64>().ok()? * 10,
            3 => frac_str.parse::<i64>().ok()?,
            _ => frac_str[..3].parse::<i64>().ok()?,
        }
    } else {
        return None;
    };
    Some((minutes * 60 + seconds) * 1000 + millis)
}

pub(crate) fn parse_lrc_lines(lrc: &str) -> Vec<(String, u32)> {
    let mut offset_ms: i64 = 0;
    let mut entries: Vec<(i64, usize, String)> = Vec::new();
    let mut order = 0usize;

    for raw_line in lrc.lines() {
        let mut rest = raw_line.trim();
        if rest.is_empty() {
            continue;
        }
        let mut timestamps = Vec::new();
        while let Some(after_open) = rest.strip_prefix('[') {
            let Some(close_idx) = after_open.find(']') else {
                break;
            };
            let tag = &after_open[..close_idx];
            if let Some(ms) = parse_lrc_timestamp(tag) {
                timestamps.push(ms);
                rest = &after_open[close_idx + 1..];
            } else if let Some(val) = tag
                .strip_prefix("offset:")
                .or_else(|| tag.strip_prefix("OFFSET:"))
            {
                if let Ok(parsed) = val.trim().parse::<i64>() {
                    offset_ms = parsed;
                }
                rest = "";
                break;
            } else {
                // Metadata tag such as [ar:...], [ti:...], [al:...], [length:...].
                if timestamps.is_empty() {
                    rest = "";
                }
                break;
            }
        }
        if timestamps.is_empty() {
            continue;
        }
        let text = rest.trim();
        if text.is_empty() {
            continue;
        }
        for ts in timestamps {
            entries.push((ts, order, text.to_owned()));
            order += 1;
        }
    }

    entries
        .iter_mut()
        .for_each(|(ts, _, _)| *ts = (*ts + offset_ms).clamp(0, i64::from(u32::MAX)));
    entries.sort_by_key(|(ts, idx, _)| (*ts, *idx));
    entries
        .into_iter()
        .map(|(ts, _, text)| (text, ts as u32))
        .collect()
}

fn normalize_match_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut last_space = true;
    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_owned()
}

fn primary_artist_norm(artist: &str) -> String {
    let first = artist.split(',').next().unwrap_or(artist);
    normalize_match_text(first)
}

fn title_matches(target: &str, candidate: &str) -> Option<i32> {
    if target.is_empty() || candidate.is_empty() {
        return None;
    }
    if target == candidate {
        return Some(40);
    }
    if candidate.contains(target) || target.contains(candidate) {
        return Some(20);
    }
    let target_words: Vec<&str> = target.split_whitespace().collect();
    let cand_words: Vec<&str> = candidate.split_whitespace().collect();
    if target_words.is_empty() || cand_words.is_empty() {
        return None;
    }
    let overlap = target_words
        .iter()
        .filter(|w| cand_words.contains(w))
        .count();
    let ratio = overlap as f64 / target_words.len().max(cand_words.len()) as f64;
    if overlap >= 2 && ratio >= 0.6 {
        Some(15)
    } else {
        None
    }
}

fn artist_matches(target_primary: &str, target_full: &str, candidate: &str) -> bool {
    if candidate.is_empty() || (target_primary.is_empty() && target_full.is_empty()) {
        return false;
    }
    let cand_primary = primary_artist_norm(candidate);
    (!target_primary.is_empty()
        && (candidate.contains(target_primary) || target_primary.contains(&cand_primary)))
        || (!target_full.is_empty()
            && (candidate.contains(target_full) || target_full.contains(candidate)))
}

fn value_to_lyrics_data(item: &Value) -> Option<LyricsData> {
    let synced_lrc = item
        .get("syncedLyrics")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let plain_text = item
        .get("plainLyrics")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let synced_lines = synced_lrc
        .as_deref()
        .map(parse_lrc_lines)
        .unwrap_or_default();
    if synced_lrc.is_none() && plain_text.is_none() {
        return None;
    }
    Some(LyricsData {
        synced_lrc,
        plain_text,
        synced_lines,
    })
}

pub(crate) fn pick_best_lrclib_match(
    artist: &str,
    title: &str,
    duration_sec: Option<f64>,
    candidates: &[Value],
) -> Option<LyricsData> {
    let target_title = normalize_match_text(title);
    let target_artist_full = normalize_match_text(artist);
    let target_artist_primary = primary_artist_norm(artist);
    let mut best: Option<(i32, LyricsData)> = None;

    for item in candidates {
        let Some(lyrics) = value_to_lyrics_data(item) else {
            continue;
        };
        if item
            .get("instrumental")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            && lyrics.synced_lines.is_empty()
            && lyrics.plain_text.is_none()
        {
            continue;
        }
        let cand_title = item
            .get("trackName")
            .and_then(Value::as_str)
            .map(normalize_match_text)
            .unwrap_or_default();
        let cand_artist = item
            .get("artistName")
            .and_then(Value::as_str)
            .map(normalize_match_text)
            .unwrap_or_default();

        let Some(title_score) = title_matches(&target_title, &cand_title) else {
            continue;
        };

        let cand_dur = item
            .get("duration")
            .and_then(Value::as_f64)
            .filter(|d| d.is_finite() && *d > 0.0);
        let dur_delta = match (duration_sec.filter(|d| d.is_finite() && *d > 0.0), cand_dur) {
            (Some(target_d), Some(cand_d)) => {
                let delta = (target_d - cand_d).abs();
                if delta > MAX_DURATION_DELTA_SEC {
                    continue;
                }
                Some(delta)
            }
            _ => None,
        };

        let has_artist_match =
            artist_matches(&target_artist_primary, &target_artist_full, &cand_artist);
        let exact_title_close_dur = title_score == 40 && dur_delta.is_some_and(|d| d <= 10.0);
        if !has_artist_match && !exact_title_close_dur {
            continue;
        }

        let mut score = title_score;
        if !lyrics.synced_lines.is_empty() {
            score += 100;
        }
        if has_artist_match {
            score += 30;
        }
        if let Some(delta) = dur_delta {
            score += if delta <= 2.0 {
                60
            } else if delta <= 5.0 {
                45
            } else if delta <= 10.0 {
                25
            } else if delta <= 20.0 {
                5
            } else {
                0
            };
        }

        match &best {
            None => best = Some((score, lyrics)),
            Some((best_score, _)) if score > *best_score => best = Some((score, lyrics)),
            _ => {}
        }
    }

    best.map(|(_, lyrics)| lyrics)
}

fn build_client() -> Option<Client> {
    Client::builder()
        .timeout(LRCLIB_TIMEOUT)
        .user_agent(LRCLIB_USER_AGENT)
        .build()
        .ok()
}

fn fetch_json(client: &Client, url: Url, cancel: &AtomicBool) -> Option<Value> {
    if cancel.load(Ordering::SeqCst) {
        return None;
    }
    let resp = client.get(url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let mut buf = Vec::with_capacity(8192);
    resp.take((MAX_LRCLIB_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .ok()?;
    if buf.len() > MAX_LRCLIB_BYTES {
        return None;
    }
    serde_json::from_slice(&buf).ok()
}

fn query_pair(
    client: &Client,
    artist: &str,
    title: &str,
    album: &str,
    duration_sec: Option<f64>,
    cancel: &AtomicBool,
) -> Option<LyricsData> {
    if title.is_empty() || cancel.load(Ordering::SeqCst) {
        return None;
    }

    // 1. Exact lookup via /api/get when artist and title are available.
    if !artist.is_empty() {
        if let Ok(mut get_url) = Url::parse(LRCLIB_GET_URL) {
            {
                let mut pairs = get_url.query_pairs_mut();
                pairs.append_pair("artist_name", artist);
                pairs.append_pair("track_name", title);
                if !album.trim().is_empty() {
                    pairs.append_pair("album_name", album.trim());
                }
                if let Some(dur) = duration_sec.filter(|d| d.is_finite() && *d > 0.0) {
                    pairs.append_pair("duration", &format!("{}", dur.round() as u64));
                }
            }
            if let Some(body) = fetch_json(client, get_url, cancel) {
                if let Some(lyrics) = value_to_lyrics_data(&body) {
                    if !lyrics.synced_lines.is_empty() {
                        return Some(lyrics);
                    }
                }
            }
        }
    }

    // 2. Search via /api/search with artist_name + track_name.
    if !artist.is_empty() {
        if let Ok(mut search_url) = Url::parse(LRCLIB_SEARCH_URL) {
            {
                let mut pairs = search_url.query_pairs_mut();
                pairs.append_pair("artist_name", artist);
                pairs.append_pair("track_name", title);
            }
            if let Some(Value::Array(items)) = fetch_json(client, search_url, cancel) {
                if let Some(lyrics) = pick_best_lrclib_match(artist, title, duration_sec, &items) {
                    return Some(lyrics);
                }
            }
        }
    }

    // 3. Fallback search via /api/search?q=<artist> <title>.
    let q = if artist.is_empty() {
        title.to_owned()
    } else {
        format!("{artist} {title}")
    };
    if let Ok(mut q_url) = Url::parse(LRCLIB_SEARCH_URL) {
        q_url.query_pairs_mut().append_pair("q", &q);
        if let Some(Value::Array(items)) = fetch_json(client, q_url, cancel) {
            return pick_best_lrclib_match(artist, title, duration_sec, &items);
        }
    }
    None
}

pub(crate) fn fetch_synced_lyrics(
    artist: &str,
    title: &str,
    album: &str,
    duration_sec: Option<f64>,
    track_override: Option<&str>,
    cancel: &AtomicBool,
) -> Option<LyricsData> {
    if cancel.load(Ordering::SeqCst) {
        return None;
    }
    if let Some(dur) = duration_sec.filter(|d| d.is_finite() && *d > 0.0) {
        if !(MIN_DURATION_SEC..=MAX_DURATION_SEC).contains(&dur) {
            return None;
        }
    }
    let client = build_client()?;
    let primary = clean_lyrics_query(artist, title, track_override);
    if let Some(lyrics) = query_pair(&client, &primary.0, &primary.1, album, duration_sec, cancel) {
        return Some(lyrics);
    }
    if let Some(fallback) = fallback_lyrics_query(artist, title, &primary) {
        return query_pair(
            &client,
            &fallback.0,
            &fallback.1,
            album,
            duration_sec,
            cancel,
        );
    }
    None
}

fn syncsafe_decode(bytes: [u8; 4]) -> usize {
    ((usize::from(bytes[0] & 0x7F)) << 21)
        | ((usize::from(bytes[1] & 0x7F)) << 14)
        | ((usize::from(bytes[2] & 0x7F)) << 7)
        | usize::from(bytes[3] & 0x7F)
}

fn syncsafe_encode(size: usize) -> [u8; 4] {
    [
        ((size >> 21) & 0x7F) as u8,
        ((size >> 14) & 0x7F) as u8,
        ((size >> 7) & 0x7F) as u8,
        (size & 0x7F) as u8,
    ]
}

fn push_utf16le_with_bom(buf: &mut Vec<u8>, text: &str) {
    buf.extend_from_slice(&[0xFF, 0xFE]);
    for unit in text.encode_utf16() {
        buf.extend_from_slice(&unit.to_le_bytes());
    }
}

fn build_id3v23_frame(id: &[u8; 4], payload: &[u8]) -> Option<Vec<u8>> {
    let size = u32::try_from(payload.len()).ok()?;
    let mut frame = Vec::with_capacity(10 + payload.len());
    frame.extend_from_slice(id);
    frame.extend_from_slice(&size.to_be_bytes());
    frame.extend_from_slice(&[0x00, 0x00]);
    frame.extend_from_slice(payload);
    Some(frame)
}

fn build_uslt_frame(text: &str) -> Option<Vec<u8>> {
    let mut payload = Vec::with_capacity(8 + text.len() * 2 + 2);
    payload.push(0x01); // UTF-16 with BOM
    payload.extend_from_slice(b"xxx");
    payload.extend_from_slice(&[0xFF, 0xFE, 0x00, 0x00]); // empty descriptor
    push_utf16le_with_bom(&mut payload, text);
    build_id3v23_frame(b"USLT", &payload)
}

fn build_sylt_frame(lines: &[(String, u32)]) -> Option<Vec<u8>> {
    let mut payload = Vec::with_capacity(10 + lines.len() * 32);
    payload.push(0x01); // UTF-16 with BOM
    payload.extend_from_slice(b"xxx");
    payload.push(0x02); // milliseconds
    payload.push(0x01); // lyrics content type
    payload.extend_from_slice(&[0xFF, 0xFE, 0x00, 0x00]); // empty descriptor
    for (text, ms) in lines {
        push_utf16le_with_bom(&mut payload, text);
        payload.extend_from_slice(&[0x00, 0x00]);
        payload.extend_from_slice(&ms.to_be_bytes());
    }
    build_id3v23_frame(b"SYLT", &payload)
}

pub(crate) fn embed_id3v23_lyrics(mp3_path: &Path, lyrics: &LyricsData) -> io::Result<bool> {
    let uslt_text = lyrics
        .synced_lrc
        .as_deref()
        .filter(|s| !s.is_empty())
        .or_else(|| lyrics.plain_text.as_deref().filter(|s| !s.is_empty()));
    if lyrics.synced_lines.is_empty() && uslt_text.is_none() {
        return Ok(false);
    }

    let raw = fs::read(mp3_path)?;
    let (mut kept_frames, audio_offset) = if raw.len() >= 10 && &raw[0..3] == b"ID3" {
        let version = raw[3];
        let flags = raw[5];
        if version != 3 || (flags & 0xC0) != 0 {
            return Ok(false);
        }
        let tag_size = syncsafe_decode([raw[6], raw[7], raw[8], raw[9]]);
        let tag_end = match 10usize.checked_add(tag_size) {
            Some(end) if end <= raw.len() => end,
            _ => return Ok(false),
        };
        let existing = &raw[10..tag_end];
        let mut kept = Vec::with_capacity(existing.len() + 256);
        let mut pos = 0usize;
        while pos + 10 <= existing.len() {
            let fid = &existing[pos..pos + 4];
            if fid[0] == 0 {
                break;
            }
            let fsize = u32::from_be_bytes([
                existing[pos + 4],
                existing[pos + 5],
                existing[pos + 6],
                existing[pos + 7],
            ]) as usize;
            let Some(frame_end) = pos.checked_add(10).and_then(|v| v.checked_add(fsize)) else {
                break;
            };
            if frame_end > existing.len() {
                break;
            }
            if fid != b"SYLT" && fid != b"USLT" {
                kept.extend_from_slice(&existing[pos..frame_end]);
            }
            pos = frame_end;
        }
        (kept, tag_end)
    } else {
        (Vec::new(), 0usize)
    };

    if !lyrics.synced_lines.is_empty() {
        if let Some(sylt) = build_sylt_frame(&lyrics.synced_lines) {
            kept_frames.extend_from_slice(&sylt);
        }
    }
    if let Some(text) = uslt_text {
        if let Some(uslt) = build_uslt_frame(text) {
            kept_frames.extend_from_slice(&uslt);
        }
    }
    if kept_frames.len() > 0x0FFF_FFFF {
        return Ok(false);
    }

    let mut out = Vec::with_capacity(10 + kept_frames.len() + (raw.len() - audio_offset));
    out.extend_from_slice(b"ID3\x03\x00\x00");
    out.extend_from_slice(&syncsafe_encode(kept_frames.len()));
    out.extend_from_slice(&kept_frames);
    out.extend_from_slice(&raw[audio_offset..]);

    let tmp_path = mp3_path.with_extension("mp3.lyrics.tmp");
    if let Err(err) = fs::write(&tmp_path, out) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    if let Err(err) = fs::rename(&tmp_path, mp3_path) {
        // On Windows rename fails if target exists in some older layers, fallback to remove+rename.
        let _ = fs::remove_file(mp3_path);
        if let Err(rename_err) = fs::rename(&tmp_path, mp3_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(if err.kind() == io::ErrorKind::AlreadyExists {
                rename_err
            } else {
                rename_err
            });
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn checks_lyrics_eligibility_for_allowed_and_disallowed_hosts() {
        for allowed in [
            "https://open.spotify.com/track/4cOdK2wGLETKBW3PvgPWqT",
            "https://spotify.link/abc123",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ",
            "https://soundcloud.com/artist/song",
            "https://m.soundcloud.com/artist/song",
            "https://on.soundcloud.com/abc",
            "https://snd.sc/abc",
        ] {
            assert!(
                is_lyrics_eligible_url(allowed),
                "expected eligible: {allowed}"
            );
        }
        for rejected in [
            "https://www.tiktok.com/@user/video/12345",
            "https://www.instagram.com/reel/abc/",
            "https://vimeo.com/123456",
            "https://www.reddit.com/r/videos/comments/abc123/test/",
            "https://www.twitch.tv/videos/123",
            "https://artist.bandcamp.com/track/song",
            "not-a-url",
        ] {
            assert!(
                !is_lyrics_eligible_url(rejected),
                "expected rejected: {rejected}"
            );
        }
    }

    #[test]
    fn cleans_youtube_and_soundcloud_titles_and_artists() {
        assert_eq!(
            clean_lyrics_query(
                "Rick Astley - Topic",
                "Never Gonna Give You Up (Official Video) (4K Remaster) | Hits",
                None
            ),
            ("Rick Astley".into(), "Never Gonna Give You Up".into())
        );
        assert_eq!(
            clean_lyrics_query(
                "Random Uploader",
                "Gorillaz - Clint Eastwood [Official Audio] (HQ)",
                None
            ),
            ("Gorillaz".into(), "Clint Eastwood".into())
        );
        assert_eq!(
            clean_lyrics_query(
                "Artist - Topic",
                "Ignored Video Title (Video Oficial)",
                Some("Real Track Name")
            ),
            ("Artist".into(), "Real Track Name".into())
        );
    }

    #[test]
    fn parses_lrc_timestamps_multi_tags_offsets_and_ignores_headers() {
        let lrc = "\
[ar:Rick Astley]
[ti:Test]
[offset:500]
[00:02.00][00:10.250]Chorus line
[00:01]Intro line
[00:05.50]
[00:04.25]Middle line
";
        let lines = parse_lrc_lines(lrc);
        assert_eq!(
            lines,
            vec![
                ("Intro line".into(), 1500),
                ("Chorus line".into(), 2500),
                ("Middle line".into(), 4750),
                ("Chorus line".into(), 10750),
            ]
        );
    }

    #[test]
    fn picks_best_lrclib_match_and_rejects_unrelated_or_wrong_duration() {
        let candidates = vec![
            json!({
                "artistName": "Rick Astley",
                "trackName": "Never Gonna Give You Up",
                "duration": 214.0,
                "plainLyrics": "plain only"
            }),
            json!({
                "artistName": "Rick Astley",
                "trackName": "Never Gonna Give You Up",
                "duration": 213.5,
                "syncedLyrics": "[00:18.83]We're no strangers to love"
            }),
            json!({
                "artistName": "Rick Astley",
                "trackName": "Never Gonna Give You Up",
                "duration": 300.0,
                "syncedLyrics": "[00:01.00]Too long"
            }),
        ];
        let picked = pick_best_lrclib_match(
            "Rick Astley",
            "Never Gonna Give You Up",
            Some(214.0),
            &candidates,
        )
        .expect("should pick synced exact match");
        assert_eq!(
            picked.synced_lines,
            vec![("We're no strangers to love".into(), 18830)]
        );

        let unrelated = vec![json!({
            "artistName": "Totally Different",
            "trackName": "Random Pop Song",
            "duration": 214.0,
            "syncedLyrics": "[00:01.00]Wrong song"
        })];
        assert!(
            pick_best_lrclib_match("Creator", "How to Bake Bread", Some(214.0), &unrelated)
                .is_none()
        );

        let too_far = vec![json!({
            "artistName": "Rick Astley",
            "trackName": "Never Gonna Give You Up",
            "duration": 260.0,
            "syncedLyrics": "[00:01.00]Wrong duration"
        })];
        assert!(pick_best_lrclib_match(
            "Rick Astley",
            "Never Gonna Give You Up",
            Some(214.0),
            &too_far
        )
        .is_none());
    }

    #[test]
    fn embeds_id3v23_sylt_and_uslt_preserving_existing_frames_and_audio() {
        let root = std::env::temp_dir().join(format!("zownload-lyrics-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let mp3 = root.join("song.mp3");

        let mut existing = Vec::new();
        existing.extend_from_slice(&build_id3v23_frame(b"TIT2", b"\x00Song").unwrap());
        existing.extend_from_slice(&build_id3v23_frame(b"TPE1", b"\x00Artist").unwrap());
        existing.extend_from_slice(
            &build_id3v23_frame(b"APIC", b"\x00image/jpeg\x00\x03\x00\xff\xd8\xff").unwrap(),
        );
        existing.extend_from_slice(&build_uslt_frame("old lyrics").unwrap());
        let audio = b"\xff\xfb\x90\x00AUDIO_TAIL_BYTES";
        let mut initial = Vec::new();
        initial.extend_from_slice(b"ID3\x03\x00\x00");
        initial.extend_from_slice(&syncsafe_encode(existing.len()));
        initial.extend_from_slice(&existing);
        initial.extend_from_slice(audio);
        fs::write(&mp3, initial).unwrap();

        let lyrics = LyricsData {
            synced_lrc: Some("[00:01.25] Hola canción".into()),
            plain_text: None,
            synced_lines: vec![("Hola canción".into(), 1250)],
        };
        assert!(embed_id3v23_lyrics(&mp3, &lyrics).unwrap());

        let updated = fs::read(&mp3).unwrap();
        assert_eq!(&updated[0..6], b"ID3\x03\x00\x00");
        let tag_size = syncsafe_decode([updated[6], updated[7], updated[8], updated[9]]);
        assert_eq!(&updated[10 + tag_size..], audio);

        let frames = &updated[10..10 + tag_size];
        let mut ids = Vec::new();
        let mut sylt_body = None;
        let mut uslt_bodies = Vec::new();
        let mut pos = 0;
        while pos + 10 <= frames.len() {
            let fid = &frames[pos..pos + 4];
            let fsize = u32::from_be_bytes([
                frames[pos + 4],
                frames[pos + 5],
                frames[pos + 6],
                frames[pos + 7],
            ]) as usize;
            let body = &frames[pos + 10..pos + 10 + fsize];
            ids.push(std::str::from_utf8(fid).unwrap().to_owned());
            if fid == b"SYLT" {
                sylt_body = Some(body);
            } else if fid == b"USLT" {
                uslt_bodies.push(body);
            }
            pos += 10 + fsize;
        }
        assert_eq!(ids, vec!["TIT2", "TPE1", "APIC", "SYLT", "USLT"]);
        assert_eq!(uslt_bodies.len(), 1);
        let sylt = sylt_body.expect("SYLT frame");
        assert_eq!(&sylt[0..10], b"\x01xxx\x02\x01\xff\xfe\x00\x00");
        assert_eq!(&sylt[sylt.len() - 4..], &1250u32.to_be_bytes());
        let text_bytes = &sylt[12..sylt.len() - 6]; // strip BOM and null terminator
        let units: Vec<u16> = text_bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        assert_eq!(String::from_utf16(&units).unwrap(), "Hola canción");

        fs::remove_dir_all(root).unwrap();
    }
}
