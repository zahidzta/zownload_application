// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

//! Metadata-only yt-dlp analysis and approximate size estimation for quality selection.

use super::{
    process::{RunError, Supervisor},
    EnginePaths,
};
use crate::contract::{
    AnalyzeResult, AppError, AudioEstimateQuality, ErrorCode, PlaylistEstimate,
    PlaylistEstimateQuality, SingleEstimate, VideoEstimateQuality,
};
pub use crate::playlist::{PlaylistEntry, PlaylistSnapshot, MAX_PLAYLIST_ENTRIES};
use serde::{
    de::{self, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor},
    Deserialize,
};
use std::{
    collections::BTreeSet,
    ffi::OsString,
    fmt,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use url::Url;

const ANALYSIS_TIMEOUT: Duration = Duration::from_secs(180);
const OUTPUT_LIMIT: usize = 16 * 1024 * 1024;
const URL_LIMIT: usize = 8 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Single,
    Playlist,
}

fn parsed_url(input: &str) -> Result<Url, AppError> {
    if input.len() > URL_LIMIT {
        return Err(AppError::new(
            ErrorCode::InvalidUrl,
            Some(format!("URL exceeds {URL_LIMIT} bytes")),
        ));
    }
    let parsed = Url::parse(input)
        .map_err(|error| AppError::new(ErrorCode::InvalidUrl, Some(error.to_string())))?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err(AppError::new(
            ErrorCode::InvalidUrl,
            Some("URL must have an HTTP(S) host".into()),
        ));
    }
    Ok(parsed)
}

pub(super) fn is_youtube_url(url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    host == "youtube.com" || host.ends_with(".youtube.com") || host == "youtu.be"
}

fn mode_for_url(url: &Url) -> Mode {
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    let watch_video = url.path() == "/watch"
        && url
            .query_pairs()
            .any(|(name, value)| name == "v" && !value.is_empty());
    if is_youtube_url(url) && (watch_video || host == "youtu.be") {
        return Mode::Single;
    }
    // Other extractors can decide whether a URL is a video or a playlist.
    // Flat extraction avoids fetching every entry's full metadata.
    Mode::Playlist
}

fn arguments(paths: &EnginePaths, url: &str, mode: Mode) -> Vec<OsString> {
    let skip_youtube_js = parsed_url(url).is_ok_and(|parsed| is_youtube_url(&parsed));
    arguments_with_options(paths, url, mode, None, false, skip_youtube_js)
}

fn arguments_with_options(
    paths: &EnginePaths,
    url: &str,
    mode: Mode,
    referer: Option<&str>,
    impersonate: bool,
    skip_youtube_js: bool,
) -> Vec<OsString> {
    let mut runtime = OsString::from("quickjs:");
    runtime.push(&paths.quickjs);
    let mut args = vec![
        "--ignore-config".into(),
        "--no-plugin-dirs".into(),
        "--no-remote-components".into(),
        "--cache-dir".into(),
        paths.yt_dlp_cache_dir().into_os_string(),
        "--no-js-runtimes".into(),
        "--js-runtimes".into(),
        runtime,
        "--skip-download".into(),
        "--dump-single-json".into(),
        "--socket-timeout".into(),
        "15".into(),
        "--retries".into(),
        "0".into(),
        "--extractor-retries".into(),
        "0".into(),
    ];
    if skip_youtube_js {
        args.push("--extractor-args".into());
        args.push("youtube:player_skip=js".into());
    }
    if impersonate {
        args.push("--impersonate".into());
        args.push("chrome".into());
    }
    if let Some(referer) = referer {
        args.push("--referer".into());
        args.push(referer.into());
    }
    args.push(match mode {
        Mode::Single => "--no-playlist".into(),
        Mode::Playlist => "--flat-playlist".into(),
    });
    args.push("--".into());
    args.push(url.into());
    args
}

pub struct AnalyzedPayload {
    pub result: AnalyzeResult,
    pub single_json: Option<Vec<u8>>,
    pub playlist: Option<(String, PlaylistSnapshot)>,
}

pub fn analyze(
    paths: &EnginePaths,
    supervisor: &Supervisor,
    input: &str,
    cancel: &AtomicBool,
) -> Result<AnalyzeResult, AppError> {
    analyze_classified(paths, supervisor, input, cancel).0
}

pub(crate) fn analyze_classified(
    paths: &EnginePaths,
    supervisor: &Supervisor,
    input: &str,
    cancel: &AtomicBool,
) -> (Result<AnalyzeResult, AppError>, bool) {
    let (result, broken) = analyze_with_cache_data(paths, supervisor, input, cancel);
    (result.map(|payload| payload.result), broken)
}

pub fn analyze_with_cache_data(
    paths: &EnginePaths,
    supervisor: &Supervisor,
    input: &str,
    cancel: &AtomicBool,
) -> (Result<AnalyzedPayload, AppError>, bool) {
    let mut broken = false;
    let result = (|| {
        let url = input.trim();
        let parsed = parsed_url(url)?;
        if super::spotify::is_spotify_url(&parsed) {
            return super::spotify::analyze_spotify(url, &parsed, cancel);
        }
        super::ensure_yt_dlp_cache_dir(paths);
        let impersonate = super::site_fallbacks::is_tiktok_url(&parsed);
        let skip_youtube_js = is_youtube_url(&parsed);
        let mode = mode_for_url(&parsed);
        let args = arguments_with_options(paths, url, mode, None, impersonate, skip_youtube_js);
        let mut output = supervisor
            .run(&paths.yt_dlp, &args, ANALYSIS_TIMEOUT, OUTPUT_LIMIT, cancel)
            .map_err(|error| {
                broken = run_failure_is_breakage(&error);
                process_error(error)
            })?;
        if skip_youtube_js
            && !output.status.success()
            && !cancel.load(Ordering::SeqCst)
            && !matches!(
                extraction_error(&output.stderr, output.status.code()).code,
                ErrorCode::NoInternet | ErrorCode::NotFound | ErrorCode::InvalidUrl
            )
        {
            let retry_args = arguments_with_options(paths, url, mode, None, impersonate, false);
            output = supervisor
                .run(
                    &paths.yt_dlp,
                    &retry_args,
                    ANALYSIS_TIMEOUT,
                    OUTPUT_LIMIT,
                    cancel,
                )
                .map_err(|error| {
                    broken = run_failure_is_breakage(&error);
                    process_error(error)
                })?;
        }
        let mut stdout_bytes = if output.status.success() {
            output.stdout
        } else {
            if !cancel.load(Ordering::SeqCst) {
                if let Some(target) =
                    super::site_fallbacks::resolve_fallback(&parsed, &output.stderr)
                {
                    let retry_args = arguments_with_options(
                        paths,
                        &target.url,
                        Mode::Single,
                        target.referer.as_deref(),
                        false,
                        false,
                    );
                    let retry = supervisor
                        .run(
                            &paths.yt_dlp,
                            &retry_args,
                            ANALYSIS_TIMEOUT,
                            OUTPUT_LIMIT,
                            cancel,
                        )
                        .map_err(|error| {
                            broken = run_failure_is_breakage(&error);
                            process_error(error)
                        })?;
                    if !retry.status.success() {
                        broken = nonzero_is_breakage(retry.status.code(), &retry.stderr);
                        return Err(extraction_error(&retry.stderr, retry.status.code()));
                    }
                    super::site_fallbacks::patch_analysis_json(&retry.stdout, &target)
                } else {
                    broken = nonzero_is_breakage(output.status.code(), &output.stderr);
                    return Err(extraction_error(&output.stderr, output.status.code()));
                }
            } else {
                broken = nonzero_is_breakage(output.status.code(), &output.stderr);
                return Err(extraction_error(&output.stderr, output.status.code()));
            }
        };
        let mut raw: RawInfo = serde_json::from_slice(&stdout_bytes).map_err(|error| {
            if is_json_syntax_error(&error) {
                broken = true;
            }
            AppError::new(
                ErrorCode::Unknown,
                Some(format!("invalid analysis JSON: {error}")),
            )
        })?;
        if skip_youtube_js
            && !cancel.load(Ordering::SeqCst)
            && matches!(nonempty_str(&raw.kind), None | Some("video"))
            && raw
                .formats
                .as_deref()
                .map_or(true, |formats| formats.iter().flatten().count() == 0)
        {
            let retry_args = arguments_with_options(paths, url, mode, None, impersonate, false);
            let retry = supervisor
                .run(
                    &paths.yt_dlp,
                    &retry_args,
                    ANALYSIS_TIMEOUT,
                    OUTPUT_LIMIT,
                    cancel,
                )
                .map_err(|error| {
                    broken = run_failure_is_breakage(&error);
                    process_error(error)
                })?;
            if retry.status.success() {
                if let Ok(full_raw) = serde_json::from_slice::<RawInfo>(&retry.stdout) {
                    stdout_bytes = retry.stdout;
                    raw = full_raw;
                }
            }
        }
        let analyzed = parse_raw_result(url, &parsed, &raw)?;
        match analyzed {
            AnalyzeResult::Single { .. } => Ok(AnalyzedPayload {
                result: analyzed,
                single_json: Some(stdout_bytes),
                playlist: None,
            }),
            AnalyzeResult::Playlist { .. } => {
                let playlist = parse_raw_playlist_snapshot(&raw).ok();
                Ok(AnalyzedPayload {
                    result: analyzed,
                    single_json: None,
                    playlist,
                })
            }
        }
    })();
    (result, broken)
}

/// Resolve flat entries once. A resumed queue item reads the stored list instead.
pub fn expand_playlist(
    paths: &EnginePaths,
    supervisor: &Supervisor,
    input: &str,
    cancel: &AtomicBool,
) -> Result<(String, PlaylistSnapshot), AppError> {
    expand_playlist_classified(paths, supervisor, input, cancel).0
}

pub(crate) fn expand_playlist_classified(
    paths: &EnginePaths,
    supervisor: &Supervisor,
    input: &str,
    cancel: &AtomicBool,
) -> (Result<(String, PlaylistSnapshot), AppError>, bool) {
    let mut broken = false;
    let result = (|| {
        let url = input.trim();
        let parsed = parsed_url(url)?;
        if super::spotify::is_spotify_url(&parsed) {
            return super::spotify::expand_spotify_playlist(url, &parsed, cancel);
        }
        super::ensure_yt_dlp_cache_dir(paths);
        let output = supervisor
            .run(
                paths.yt_dlp.as_path(),
                &arguments(paths, url, Mode::Playlist),
                ANALYSIS_TIMEOUT,
                OUTPUT_LIMIT,
                cancel,
            )
            .map_err(|error| {
                broken = run_failure_is_breakage(&error);
                process_error(error)
            })?;
        if !output.status.success() {
            broken = nonzero_is_breakage(output.status.code(), &output.stderr);
            return Err(extraction_error(&output.stderr, output.status.code()));
        }
        parse_playlist_snapshot_classified(&output.stdout, &mut broken)
    })();
    (result, broken)
}

pub(super) fn deserialize_opt_string<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    struct OptStringVisitor;

    impl<'de> Visitor<'de> for OptStringVisitor {
        type Value = Option<String>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("an optional string or ignored JSON value")
        }

        fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
            Ok(Some(value.to_owned()))
        }

        fn visit_string<E: de::Error>(self, value: String) -> Result<Self::Value, E> {
            Ok(Some(value))
        }

        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok(None)
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
            Ok(None)
        }
    }

    deserializer.deserialize_any(OptStringVisitor)
}

pub(super) fn deserialize_opt_u32<'de, D>(deserializer: D) -> Result<Option<u32>, D::Error>
where
    D: Deserializer<'de>,
{
    struct OptU32Visitor;

    impl<'de> Visitor<'de> for OptU32Visitor {
        type Value = Option<u32>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("an optional unsigned integer or ignored JSON value")
        }

        fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
            Ok(u32::try_from(value).ok())
        }

        fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
            Ok(u32::try_from(value).ok())
        }

        fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok(None)
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
            Ok(None)
        }
    }

    deserializer.deserialize_any(OptU32Visitor)
}

pub(super) fn deserialize_opt_f64<'de, D>(deserializer: D) -> Result<Option<f64>, D::Error>
where
    D: Deserializer<'de>,
{
    struct OptF64Visitor;

    impl<'de> Visitor<'de> for OptF64Visitor {
        type Value = Option<f64>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("an optional number or ignored JSON value")
        }

        fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
            Ok(Some(value as f64))
        }

        fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
            Ok(Some(value as f64))
        }

        fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
            Ok(Some(value))
        }

        fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok(None)
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
            Ok(None)
        }
    }

    deserializer.deserialize_any(OptF64Visitor)
}

pub(super) fn deserialize_opt_u64<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: Deserializer<'de>,
{
    struct OptU64Visitor;

    impl<'de> Visitor<'de> for OptU64Visitor {
        type Value = Option<u64>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("an optional non-negative integer or ignored JSON value")
        }

        fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
            Ok(Some(value))
        }

        fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
            Ok(u64::try_from(value).ok())
        }

        fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
            if value.is_finite() && value >= 0.0 && value <= u64::MAX as f64 {
                Ok(Some(value.round() as u64))
            } else {
                Ok(None)
            }
        }

        fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok(None)
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
            Ok(None)
        }
    }

    deserializer.deserialize_any(OptU64Visitor)
}

pub(super) fn deserialize_opt_vec<'de, D, T>(
    deserializer: D,
) -> Result<Option<Vec<Option<T>>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct OptVecVisitor<T>(std::marker::PhantomData<T>);

    impl<'de, T: Deserialize<'de>> Visitor<'de> for OptVecVisitor<T> {
        type Value = Option<Vec<Option<T>>>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("an optional array or ignored JSON value")
        }

        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0));
            while let Some(item) = seq.next_element::<Option<T>>()? {
                items.push(item);
            }
            Ok(Some(items))
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
            Ok(None)
        }
    }

    deserializer.deserialize_any(OptVecVisitor(std::marker::PhantomData))
}

pub(super) fn is_json_syntax_error(error: &serde_json::Error) -> bool {
    error.is_syntax() || error.is_eof() || error.is_io()
}

pub(super) fn nonempty_str(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|text| !text.trim().is_empty())
}

#[derive(Deserialize)]
pub(super) struct RawFormat {
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub vcodec: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub acodec: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub ext: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_u32")]
    pub height: Option<u32>,
    #[serde(default, deserialize_with = "deserialize_opt_u64")]
    pub filesize: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_opt_u64")]
    pub filesize_approx: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_opt_f64")]
    pub tbr: Option<f64>,
    #[serde(default, deserialize_with = "deserialize_opt_f64")]
    pub vbr: Option<f64>,
    #[serde(default, deserialize_with = "deserialize_opt_f64")]
    pub abr: Option<f64>,
}

#[derive(Deserialize)]
struct RawThumbnail {
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    url: Option<String>,
}

#[derive(Deserialize)]
struct RawPlaylistEntry {
    #[serde(default, rename = "_type", deserialize_with = "deserialize_opt_string")]
    kind: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    title: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    id: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    url: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    webpage_url: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    ie_key: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    extractor_key: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    thumbnail: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_vec")]
    thumbnails: Option<Vec<Option<RawThumbnail>>>,
    #[serde(default, deserialize_with = "deserialize_opt_f64")]
    duration: Option<f64>,
}

#[derive(Deserialize)]
struct RawInfo {
    #[serde(default, rename = "_type", deserialize_with = "deserialize_opt_string")]
    kind: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    title: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    artist: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    creator: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    uploader: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    channel: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    uploader_id: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    extractor_key: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    thumbnail: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_vec")]
    thumbnails: Option<Vec<Option<RawThumbnail>>>,
    #[serde(default, deserialize_with = "deserialize_opt_f64")]
    duration: Option<f64>,
    #[serde(default, deserialize_with = "deserialize_opt_vec")]
    formats: Option<Vec<Option<RawFormat>>>,
    #[serde(default, deserialize_with = "deserialize_opt_vec")]
    entries: Option<Vec<Option<RawPlaylistEntry>>>,
}

fn percent_decode_segment(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push(((hi << 4) | lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_owned())
}

fn title_from_entry_url(raw_url: &str) -> Option<String> {
    let parsed = Url::parse(raw_url).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let segment = parsed
        .path_segments()?
        .rev()
        .find(|seg| !seg.trim().is_empty())?;
    if matches!(segment, "watch" | "video" | "embed")
        || segment.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let decoded = percent_decode_segment(segment);
    let normalized = decoded
        .replace(['-', '_'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if normalized.is_empty() {
        None
    } else {
        Some(normalized)
    }
}

fn entry_display_title(entry: &RawPlaylistEntry) -> Option<String> {
    nonempty_str(&entry.title)
        .map(str::to_owned)
        .or_else(|| nonempty_str(&entry.url).and_then(title_from_entry_url))
        .or_else(|| nonempty_str(&entry.webpage_url).and_then(title_from_entry_url))
        .or_else(|| nonempty_str(&entry.id).map(str::to_owned))
}

fn parse_raw_playlist_snapshot(raw: &RawInfo) -> Result<(String, PlaylistSnapshot), AppError> {
    if nonempty_str(&raw.kind) != Some("playlist") {
        return Err(AppError::new(
            ErrorCode::Unknown,
            Some("source is not a playlist".into()),
        ));
    }
    let title = nonempty_str(&raw.title)
        .ok_or_else(|| AppError::new(ErrorCode::Unknown, Some("playlist has no title".into())))?
        .to_owned();
    let entries_raw = raw
        .entries
        .as_deref()
        .ok_or_else(|| AppError::new(ErrorCode::Unknown, Some("playlist has no entries".into())))?;
    if entries_raw.is_empty() || entries_raw.len() > MAX_PLAYLIST_ENTRIES {
        return Err(AppError::new(
            ErrorCode::Unknown,
            Some("invalid playlist entry count".into()),
        ));
    }
    let mut entries = Vec::with_capacity(entries_raw.len());
    for (index, entry_opt) in entries_raw.iter().enumerate() {
        let entry = entry_opt.as_ref().ok_or_else(|| {
            AppError::new(
                ErrorCode::Unknown,
                Some(format!("entry {} has no title", index + 1)),
            )
        })?;
        if nonempty_str(&entry.kind) == Some("playlist") {
            return Err(AppError::new(
                ErrorCode::Unknown,
                Some(format!("entry {} is a nested playlist", index + 1)),
            ));
        }
        let title = entry_display_title(entry).ok_or_else(|| {
            AppError::new(
                ErrorCode::Unknown,
                Some(format!("entry {} has no title", index + 1)),
            )
        })?;
        // Flat generic playlists can put the playlist page in webpage_url for every
        // entry. An absolute entry URL is the executable target in that case.
        let candidate = nonempty_str(&entry.url)
            .filter(|url| url.starts_with("http://") || url.starts_with("https://"))
            .or_else(|| nonempty_str(&entry.webpage_url))
            .map(str::to_owned)
            .or_else(|| {
                let key =
                    nonempty_str(&entry.ie_key).or_else(|| nonempty_str(&entry.extractor_key));
                let id = nonempty_str(&entry.id)?;
                if matches!(key, Some("Youtube"))
                    && id.len() <= 64
                    && id
                        .chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || "-_".contains(ch))
                {
                    Some(format!("https://www.youtube.com/watch?v={id}"))
                } else {
                    None
                }
            })
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::Unknown,
                    Some(format!("entry {} has no executable URL", index + 1)),
                )
            })?;
        parsed_url(&candidate)?;
        entries.push(PlaylistEntry {
            url: candidate,
            title,
        });
    }
    let snapshot = PlaylistSnapshot {
        entries,
        next_index: 0,
    };
    snapshot.validate()?;
    Ok((title, snapshot))
}

fn parse_playlist_snapshot_classified(
    json: &[u8],
    broken: &mut bool,
) -> Result<(String, PlaylistSnapshot), AppError> {
    if json.len() > OUTPUT_LIMIT {
        return Err(AppError::new(
            ErrorCode::Unknown,
            Some("playlist JSON is too large".into()),
        ));
    }
    let raw: RawInfo = serde_json::from_slice(json).map_err(|error| {
        if is_json_syntax_error(&error) {
            *broken = true;
        }
        AppError::new(
            ErrorCode::Unknown,
            Some(format!("invalid playlist JSON: {error}")),
        )
    })?;
    parse_raw_playlist_snapshot(&raw)
}

pub fn parse_playlist_snapshot(json: &[u8]) -> Result<(String, PlaylistSnapshot), AppError> {
    let mut broken = false;
    parse_playlist_snapshot_classified(json, &mut broken)
}

pub(crate) fn reported_site_error(stderr: &[u8]) -> bool {
    String::from_utf8_lossy(stderr).lines().any(|line| {
        let line = line.trim_start();
        line.starts_with("ERROR:") || line.starts_with("WARNING:")
    })
}

pub(crate) fn nonzero_is_breakage(code: Option<i32>, stderr: &[u8]) -> bool {
    code.is_none_or(|code| code < 0) || !reported_site_error(stderr)
}

pub(crate) fn run_failure_is_breakage(error: &RunError) -> bool {
    !matches!(error, RunError::Cancelled)
}

pub(crate) fn process_error(error: RunError) -> AppError {
    let code = match &error {
        RunError::Io(error) if error.kind() == std::io::ErrorKind::NotFound => {
            ErrorCode::EngineMissing
        }
        RunError::Io(_) | RunError::TimedOut | RunError::Cancelled | RunError::OutputLimit => {
            ErrorCode::Unknown
        }
    };
    AppError::new(code, Some(format!("analysis process: {error}")))
}

pub(super) fn extraction_error(stderr: &[u8], status: Option<i32>) -> AppError {
    let raw = String::from_utf8_lossy(stderr).into_owned();
    let diagnostic = raw
        .lines()
        .find(|line| line.trim_start().starts_with("ERROR:"))
        .unwrap_or(&raw)
        .to_ascii_lowercase();
    // Keep the original diagnostic in detail; classification is deliberately
    // narrow so an unfamiliar extractor failure is not mislabeled as a site error.
    let code = if diagnostic.contains("not a valid url") {
        ErrorCode::InvalidUrl
    } else if diagnostic.contains("unsupported url") || diagnostic.contains("no suitable extractor")
    {
        ErrorCode::UnsupportedSite
    } else if [
        "http error 401",
        "http error 403",
        "private video",
        "this video is private",
        "members-only",
        "age-restricted",
        "geo-restricted",
        "not available in your country",
        "sign in to confirm your age",
        "drm protected",
    ]
    .iter()
    .any(|pattern| diagnostic.contains(pattern))
    {
        ErrorCode::PrivateOrRestricted
    } else if [
        "http error 404",
        "video not found",
        "video unavailable",
        "video has been removed",
        "this video is unavailable",
    ]
    .iter()
    .any(|pattern| diagnostic.contains(pattern))
    {
        ErrorCode::NotFound
    } else if [
        "network is unreachable",
        "no internet connection",
        "connection refused",
        "connection timed out",
        "temporary failure in name resolution",
        "failed to resolve",
        "getaddrinfo failed",
        "unable to resolve host",
    ]
    .iter()
    .any(|pattern| diagnostic.contains(pattern))
    {
        ErrorCode::NoInternet
    } else if [
        "no supported javascript runtime",
        "quickjs is not installed",
        "failed to execute quickjs",
    ]
    .iter()
    .any(|pattern| diagnostic.contains(pattern))
    {
        ErrorCode::EngineMissing
    } else {
        ErrorCode::Unknown
    };
    let detail = if raw.is_empty() {
        format!("yt-dlp exited with status {status:?} without stderr")
    } else {
        raw
    };
    AppError::new(code, Some(detail))
}

fn author(raw: &RawInfo) -> String {
    [
        &raw.artist,
        &raw.creator,
        &raw.uploader,
        &raw.channel,
        &raw.uploader_id,
    ]
    .into_iter()
    .find_map(nonempty_str)
    .unwrap_or("Unknown")
    .to_owned()
}

fn site(raw: &RawInfo, url: &Url) -> String {
    match nonempty_str(&raw.extractor_key) {
        Some("Youtube" | "YoutubeTab") => "YouTube".into(),
        Some("InternetArchive") => "Internet Archive".into(),
        Some(name) => name.to_owned(),
        None => url.host_str().unwrap_or("Unknown site").to_owned(),
    }
}

fn is_placeholder_thumbnail(url: &str) -> bool {
    url.to_ascii_lowercase().contains("/no_thumbnail.jpg")
}

fn is_unverified_yt_playlist_maxres(url: &str) -> bool {
    let Ok(parsed) = Url::parse(url) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    if !host.to_ascii_lowercase().ends_with("ytimg.com") || parsed.query().is_some() {
        return false;
    }
    let path = parsed.path().to_ascii_lowercase();
    path.contains("/s_p/")
        && (path.ends_with("/maxresdefault.jpg") || path.ends_with("/maxresdefault.webp"))
}

fn cover_from_fields(
    thumbnail: &Option<String>,
    thumbnails: &Option<Vec<Option<RawThumbnail>>>,
) -> Option<String> {
    if let Some(image) = nonempty_str(thumbnail).filter(|image| {
        !is_placeholder_thumbnail(image) && !is_unverified_yt_playlist_maxres(image)
    }) {
        return Some(image.to_owned());
    }
    if let Some(verified) = thumbnails.as_deref().and_then(|list| {
        list.iter().rev().find_map(|item| {
            item.as_ref()
                .and_then(|thumb| nonempty_str(&thumb.url))
                .filter(|image| {
                    !is_placeholder_thumbnail(image) && !is_unverified_yt_playlist_maxres(image)
                })
        })
    }) {
        return Some(verified.to_owned());
    }
    if let Some(image) = nonempty_str(thumbnail).filter(|image| !is_placeholder_thumbnail(image)) {
        return Some(image.to_owned());
    }
    thumbnails
        .as_deref()?
        .iter()
        .rev()
        .find_map(|item| {
            item.as_ref()
                .and_then(|thumb| nonempty_str(&thumb.url))
                .filter(|image| !is_placeholder_thumbnail(image))
        })
        .map(str::to_owned)
}

fn video_heights(formats: Option<&[Option<RawFormat>]>) -> Vec<u32> {
    let mut heights = BTreeSet::new();
    if let Some(formats) = formats {
        for format in formats.iter().flatten() {
            if nonempty_str(&format.vcodec) == Some("none")
                || nonempty_str(&format.ext) == Some("mhtml")
            {
                continue;
            }
            if let Some(height) = format.height.filter(|height| *height > 0) {
                heights.insert(height);
            }
        }
    }
    heights.into_iter().rev().collect()
}

fn duration_seconds(duration: Option<f64>) -> u64 {
    let Some(duration) = duration else {
        return 0;
    };
    if duration.is_finite() && duration > 0.0 {
        duration.round() as u64
    } else {
        0
    }
}

fn format_bytes(format: &RawFormat, duration_sec: u64, audio_only: bool) -> Option<u64> {
    if let Some(size) = format.filesize.filter(|&bytes| bytes > 0) {
        return Some(size);
    }
    if let Some(size) = format.filesize_approx.filter(|&bytes| bytes > 0) {
        return Some(size);
    }
    if duration_sec == 0 {
        return None;
    }
    let kbps = if audio_only {
        format.abr.or(format.tbr)
    } else {
        format.tbr.or(format.vbr)
    }
    .filter(|rate| rate.is_finite() && *rate > 0.0)?;
    Some(((kbps * 1000.0 / 8.0) * duration_sec as f64).round() as u64)
}

fn single_estimates(
    formats: Option<&[Option<RawFormat>]>,
    duration_sec: u64,
    heights: &[u32],
    audio_bitrates: &[u32],
) -> Option<Vec<SingleEstimate>> {
    let valid_formats: Vec<&RawFormat> = formats
        .into_iter()
        .flatten()
        .flatten()
        .filter(|format| nonempty_str(&format.ext) != Some("mhtml"))
        .collect();
    let best_audio_bytes = valid_formats
        .iter()
        .filter(|format| {
            nonempty_str(&format.vcodec) == Some("none")
                && nonempty_str(&format.acodec) != Some("none")
        })
        .filter_map(|format| format_bytes(format, duration_sec, true))
        .max();

    let mut estimates = Vec::new();
    if duration_sec > 0 {
        for &bitrate in audio_bitrates {
            estimates.push(SingleEstimate::Mp3 {
                quality: AudioEstimateQuality::Audio { bitrate },
                estimated_bytes: u64::from(bitrate) * 125 * duration_sec,
            });
        }
    } else if let Some(audio_bytes) = best_audio_bytes {
        for &bitrate in audio_bitrates {
            estimates.push(SingleEstimate::Mp3 {
                quality: AudioEstimateQuality::Audio { bitrate },
                estimated_bytes: audio_bytes,
            });
        }
    }

    for &height in heights {
        let best_total = valid_formats
            .iter()
            .filter(|format| {
                nonempty_str(&format.vcodec) != Some("none") && format.height == Some(height)
            })
            .filter_map(|format| {
                let video_bytes = format_bytes(format, duration_sec, false)?;
                if nonempty_str(&format.acodec) == Some("none") {
                    Some(video_bytes + best_audio_bytes.unwrap_or(0))
                } else {
                    Some(video_bytes)
                }
            })
            .max();
        if let Some(estimated_bytes) = best_total.filter(|&bytes| bytes > 0) {
            estimates.push(SingleEstimate::Mp4 {
                quality: VideoEstimateQuality::Video { height },
                estimated_bytes,
            });
        }
    }

    (!estimates.is_empty()).then_some(estimates)
}

fn playlist_estimates(
    entries: &[Option<RawPlaylistEntry>],
    item_count: u32,
    fallback_duration: Option<f64>,
) -> Option<Vec<PlaylistEstimate>> {
    let durations: Vec<f64> = entries
        .iter()
        .flatten()
        .filter_map(|entry| entry.duration)
        .filter(|duration| duration.is_finite() && *duration > 0.0)
        .collect();
    let total_duration_sec = if !durations.is_empty() && item_count > 0 {
        if durations.len() == entries.len()
            && usize::try_from(item_count).ok() <= Some(entries.len())
        {
            durations.iter().sum::<f64>().round() as u64
        } else {
            let avg = durations.iter().sum::<f64>() / durations.len() as f64;
            (avg * f64::from(item_count)).round() as u64
        }
    } else {
        duration_seconds(fallback_duration)
    };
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
        PlaylistEstimate::Mp4 {
            quality: PlaylistEstimateQuality::Max,
            estimated_bytes: total_duration_sec * 312_500,
        },
        PlaylistEstimate::Mp4 {
            quality: PlaylistEstimateQuality::Min,
            estimated_bytes: total_duration_sec * 31_250,
        },
    ])
}

fn parse_raw_result(input_url: &str, url: &Url, raw: &RawInfo) -> Result<AnalyzeResult, AppError> {
    let title = nonempty_str(&raw.title)
        .ok_or_else(|| AppError::new(ErrorCode::Unknown, Some("analysis has no title".into())))?
        .to_owned();
    let author = author(raw);
    let site = site(raw, url);
    if nonempty_str(&raw.kind) == Some("playlist") {
        let entries = raw.entries.as_deref().ok_or_else(|| {
            AppError::new(ErrorCode::Unknown, Some("playlist has no entries".into()))
        })?;
        let item_titles = entries
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                entry
                    .as_ref()
                    .and_then(entry_display_title)
                    .unwrap_or_else(|| format!("Item {}", index + 1))
            })
            .collect::<Vec<_>>();
        let item_count = u32::try_from(item_titles.len())
            .map_err(|_| AppError::new(ErrorCode::Unknown, Some("playlist is too large".into())))?;
        let thumbnail = cover_from_fields(&raw.thumbnail, &raw.thumbnails).or_else(|| {
            entries
                .iter()
                .flatten()
                .find_map(|entry| cover_from_fields(&entry.thumbnail, &entry.thumbnails))
        });
        Ok(AnalyzeResult::Playlist {
            url: input_url.to_owned(),
            title,
            author,
            thumbnail,
            site,
            item_count,
            item_titles,
            estimates: playlist_estimates(entries, item_count, raw.duration),
            audio_only: None,
        })
    } else if matches!(nonempty_str(&raw.kind), None | Some("video")) {
        let duration_sec = duration_seconds(raw.duration);
        let heights = video_heights(raw.formats.as_deref());
        let audio_output_bitrates = vec![320, 256, 192, 128];
        let estimates = single_estimates(
            raw.formats.as_deref(),
            duration_sec,
            &heights,
            &audio_output_bitrates,
        );
        Ok(AnalyzeResult::Single {
            url: input_url.to_owned(),
            title,
            author,
            thumbnail: cover_from_fields(&raw.thumbnail, &raw.thumbnails),
            duration_sec,
            site,
            video_heights: heights,
            audio_output_bitrates,
            estimates,
        })
    } else {
        Err(AppError::new(
            ErrorCode::Unknown,
            Some("analysis did not return a video or playlist".into()),
        ))
    }
}

fn parse_result_classified(
    input_url: &str,
    json: &[u8],
    broken: &mut bool,
) -> Result<AnalyzeResult, AppError> {
    let url = parsed_url(input_url)?;
    if json.len() > OUTPUT_LIMIT {
        return Err(AppError::new(
            ErrorCode::Unknown,
            Some(format!("analysis JSON exceeds {OUTPUT_LIMIT} bytes")),
        ));
    }
    let raw: RawInfo = serde_json::from_slice(json).map_err(|error| {
        if is_json_syntax_error(&error) {
            *broken = true;
        }
        AppError::new(
            ErrorCode::Unknown,
            Some(format!("invalid analysis JSON: {error}")),
        )
    })?;
    parse_raw_result(input_url, &url, &raw)
}

pub fn parse_result(input_url: &str, json: &[u8]) -> Result<AnalyzeResult, AppError> {
    let mut broken = false;
    parse_result_classified(input_url, json, &mut broken)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::path::PathBuf;

    const SINGLE: &[u8] = include_bytes!("../../../../src-tauri/tests/fixtures/2b/single.json");
    const PLAYLIST: &[u8] = include_bytes!("../../../../src-tauri/tests/fixtures/2b/playlist.json");
    const MIXED: &[u8] = include_bytes!("../../../../src-tauri/tests/fixtures/2b/mixed.json");
    const SINGLE_URL: &str = "https://www.youtube.com/watch?v=uW13KuRrg1g";
    const PLAYLIST_URL: &str = "https://www.youtube.com/playlist?list=PL6B3937A5D230E335";
    const MIXED_URL: &str = "https://www.youtube.com/watch?v=u9lj-c29dxI&list=PL6B3937A5D230E335";

    #[test]
    fn probation_distinguishes_process_breakage_from_reported_site_errors() {
        assert!(nonzero_is_breakage(Some(7), b"plain crash"));
        assert!(nonzero_is_breakage(None, b"ERROR: unavailable"));
        assert!(nonzero_is_breakage(Some(-1), b"WARNING: crash"));
        assert!(!nonzero_is_breakage(Some(2), b"ERROR: HTTP Error 403"));
        assert!(!nonzero_is_breakage(Some(2), b"WARNING: network issue"));
        assert!(run_failure_is_breakage(&RunError::Io(
            std::io::Error::from(std::io::ErrorKind::NotFound)
        )));
        assert!(run_failure_is_breakage(&RunError::TimedOut));
        assert!(run_failure_is_breakage(&RunError::OutputLimit));
        assert!(!run_failure_is_breakage(&RunError::Cancelled));
    }

    #[test]
    fn gate_0b_single_has_real_video_heights_and_fixed_audio_maxima() {
        let result = parse_result(SINGLE_URL, SINGLE).unwrap();
        let value = serde_json::to_value(result).unwrap();
        assert_eq!(value["kind"], "single");
        assert_eq!(value["title"], "10號風...");
        assert_eq!(value["author"], "vgocyl");
        assert_eq!(value["durationSec"], 15);
        assert_eq!(value["site"], "YouTube");
        assert_eq!(value["videoHeights"], json!([720, 360, 144]));
        assert_eq!(value["audioOutputBitrates"], json!([320, 256, 192, 128]));
        let estimates = value["estimates"]
            .as_array()
            .expect("single estimates populated");
        assert!(estimates.contains(&json!({
            "format": "mp3",
            "quality": { "type": "audio", "bitrate": 320 },
            "estimatedBytes": 600_000
        })));
        assert!(estimates.contains(&json!({
            "format": "mp4",
            "quality": { "type": "video", "height": 144 },
            "estimatedBytes": 349_557
        })));
        assert!(estimates.contains(&json!({
            "format": "mp4",
            "quality": { "type": "video", "height": 720 },
            "estimatedBytes": 3_090_522
        })));
    }

    #[test]
    fn gate_0b_playlist_keeps_its_own_cover_and_all_titles() {
        let result = parse_result(PLAYLIST_URL, PLAYLIST).unwrap();
        let value = serde_json::to_value(result).unwrap();
        assert_eq!(value["kind"], "playlist");
        assert_eq!(value["title"], "Official Blender Open Movies");
        assert_eq!(value["author"], "Blender");
        assert_eq!(value["itemCount"], 17);
        assert_eq!(value["itemTitles"].as_array().unwrap().len(), 17);
        assert_eq!(value["itemTitles"][1], "WING IT! - Blender Open Movie");
        assert!(value["thumbnail"].as_str().unwrap().contains("WhWc3b3KhnY"));
    }

    #[test]
    fn mixed_watch_list_remains_one_video_and_preserves_request_url() {
        let result = parse_result(MIXED_URL, MIXED).unwrap();
        let value = serde_json::to_value(result).unwrap();
        assert_eq!(value["kind"], "single");
        assert_eq!(value["url"], MIXED_URL);
        assert_eq!(
            value["videoHeights"],
            json!([1080, 720, 480, 360, 240, 144])
        );
        assert_eq!(value["durationSec"], 238);
    }

    #[test]
    fn playlist_cover_falls_back_to_first_entry_only_when_own_cover_absent() {
        let mut value: Value = serde_json::from_slice(PLAYLIST).unwrap();
        value["thumbnail"] = Value::Null;
        value["thumbnails"] = json!([]);
        let parsed = parse_result(PLAYLIST_URL, &serde_json::to_vec(&value).unwrap()).unwrap();
        let parsed = serde_json::to_value(parsed).unwrap();
        assert!(parsed["thumbnail"]
            .as_str()
            .unwrap()
            .contains("l5OZu-IrXpw"));
    }

    #[test]
    fn fractional_duration_and_unknown_video_codec_keep_real_metadata() {
        let mut value: Value = serde_json::from_slice(SINGLE).unwrap();
        value["duration"] = json!(9.74);
        value["formats"] = json!([
            {"height": 360, "ext": "mp4"},
            {"height": 24, "ext": "mhtml", "vcodec": "none"}
        ]);
        let parsed = parse_result(SINGLE_URL, &serde_json::to_vec(&value).unwrap()).unwrap();
        let parsed = serde_json::to_value(parsed).unwrap();
        assert_eq!(parsed["durationSec"], 10);
        assert_eq!(parsed["videoHeights"], json!([360]));
    }

    #[test]
    fn command_uses_argv_checked_quickjs_and_correct_modes() {
        let paths = EnginePaths {
            yt_dlp: PathBuf::from(r"C:\App Data\engine\yt-dlp.exe"),
            ffmpeg: PathBuf::from(r"C:\App Data\engine\ffmpeg.exe"),
            quickjs: PathBuf::from(r"C:\App Data\engine\qjs.exe"),
            #[cfg(target_os = "macos")]
            ffprobe: PathBuf::from(r"C:\App Data\engine\ffprobe"),
            cache_dir: None,
        };
        for (url, mode) in [
            (SINGLE_URL, Mode::Single),
            (PLAYLIST_URL, Mode::Playlist),
            (MIXED_URL, Mode::Single),
        ] {
            let selected = mode_for_url(&parsed_url(url).unwrap());
            assert_eq!(selected, mode);
            let args = arguments(&paths, url, selected);
            assert_eq!(args.last().unwrap(), url);
            assert_eq!(args[args.len() - 2], "--");
            assert!(args.contains(&OsString::from(if mode == Mode::Single {
                "--no-playlist"
            } else {
                "--flat-playlist"
            })));
            assert!(args.contains(&OsString::from(r"quickjs:C:\App Data\engine\qjs.exe")));
            assert!(!args.contains(&OsString::from("--no-cache-dir")));
            let expected_cache = paths.yt_dlp_cache_dir();
            assert!(args.windows(2).any(|pair| pair
                == [
                    OsString::from("--cache-dir"),
                    expected_cache.as_os_str().into()
                ]));
            assert_eq!(args[0], "--ignore-config");
        }
        assert_eq!(
            mode_for_url(
                &parsed_url("https://www.youtube.com/watch?list=PL6B3937A5D230E335").unwrap()
            ),
            Mode::Playlist
        );
    }

    #[test]
    fn rejects_invalid_and_oversized_urls_before_launch() {
        for input in [
            "not-a-url".to_owned(),
            "file:///C:/secret".to_owned(),
            "https:///".to_owned(),
            format!("https://example.com/{}", "x".repeat(URL_LIMIT)),
        ] {
            assert_eq!(parsed_url(&input).unwrap_err().code, ErrorCode::InvalidUrl);
        }
    }

    #[test]
    fn observed_and_known_extraction_errors_keep_diagnostics() {
        let cases = [
            (
                "ERROR: [generic] 'not-a-url' is not a valid URL",
                ErrorCode::InvalidUrl,
            ),
            (
                "ERROR: Unsupported URL: https://example.invalid",
                ErrorCode::UnsupportedSite,
            ),
            (
                "ERROR: HTTP Error 401: Unauthorized",
                ErrorCode::PrivateOrRestricted,
            ),
            (
                "ERROR: HTTP Error 403: Forbidden",
                ErrorCode::PrivateOrRestricted,
            ),
            (
                "ERROR: Sign in to confirm your age",
                ErrorCode::PrivateOrRestricted,
            ),
            ("ERROR: HTTP Error 404: Not Found", ErrorCode::NotFound),
            ("ERROR: Video unavailable", ErrorCode::NotFound),
            ("ERROR: Network is unreachable", ErrorCode::NoInternet),
            ("ERROR: Failed to resolve host", ErrorCode::NoInternet),
            (
                "ERROR: No supported JavaScript runtime",
                ErrorCode::EngineMissing,
            ),
            ("ERROR: opening play-av tag not found", ErrorCode::Unknown),
            ("ERROR: extractor changed unexpectedly", ErrorCode::Unknown),
        ];
        for (diagnostic, expected) in cases {
            let error = extraction_error(diagnostic.as_bytes(), Some(1));
            assert_eq!(error.code, expected, "{diagnostic}");
            assert_eq!(error.detail.as_deref(), Some(diagnostic));
        }
        let empty = extraction_error(b"", Some(1));
        assert_eq!(empty.code, ErrorCode::Unknown);
        assert!(empty.detail.unwrap().contains("status Some(1)"));
    }

    #[test]
    fn process_failures_and_response_bounds_are_typed() {
        let missing = process_error(RunError::Io(std::io::ErrorKind::NotFound.into()));
        assert_eq!(missing.code, ErrorCode::EngineMissing);
        for failure in [
            RunError::TimedOut,
            RunError::Cancelled,
            RunError::OutputLimit,
        ] {
            let error = process_error(failure);
            assert_eq!(error.code, ErrorCode::Unknown);
            assert!(error.detail.unwrap().starts_with("analysis process:"));
        }
        let malformed = parse_result(SINGLE_URL, b"{no json").unwrap_err();
        assert_eq!(malformed.code, ErrorCode::Unknown);
        assert!(malformed.detail.unwrap().contains("invalid analysis JSON"));
        let oversized = parse_result(SINGLE_URL, &vec![b' '; OUTPUT_LIMIT + 1]).unwrap_err();
        assert_eq!(oversized.code, ErrorCode::Unknown);
        assert!(oversized.detail.unwrap().contains("exceeds"));
    }

    #[test]
    fn flat_snapshot_resolves_ordered_urls_and_rejects_bad_entries() {
        let value = serde_json::json!({
            "_type": "playlist", "title": "Set", "entries": [
                {"title": "First", "webpage_url": "https://example.com/first"},
                {"title": "Second", "id": "abc-12", "ie_key": "Youtube", "url": "abc-12"},
                {"title": "Direct", "url": "https://example.com/direct.mp4", "webpage_url": "https://example.com/playlist"}
            ]
        });
        let (title, snapshot) =
            parse_playlist_snapshot(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(title, "Set");
        assert_eq!(snapshot.entries[0].url, "https://example.com/first");
        assert_eq!(
            snapshot.entries[1].url,
            "https://www.youtube.com/watch?v=abc-12"
        );
        assert_eq!(snapshot.entries[1].title, "Second");
        assert_eq!(snapshot.entries[2].url, "https://example.com/direct.mp4");
        assert_eq!(snapshot.next_index, 0);
        for bad in [
            serde_json::json!({"_type":"playlist", "title":"Set", "entries": []}),
            serde_json::json!({"_type":"playlist", "title":"Set", "entries": [null]}),
            serde_json::json!({"_type":"playlist", "title":"Set", "entries": [{"title":"Bad", "url":"file:///secret"}]}),
            serde_json::json!({"_type":"playlist", "title":"Set", "entries": [{"_type":"playlist", "title":"Nested", "webpage_url":"https://example.com/nested"}]}),
        ] {
            assert!(parse_playlist_snapshot(&serde_json::to_vec(&bad).unwrap()).is_err());
        }
        assert!(parse_playlist_snapshot(&vec![b' '; OUTPUT_LIMIT + 1]).is_err());
        let too_many = PlaylistSnapshot {
            entries: vec![snapshot.entries[0].clone(); MAX_PLAYLIST_ENTRIES + 1],
            next_index: 0,
        };
        assert!(too_many.validate().is_err());
    }

    #[test]
    fn single_pass_parser_marks_breakage_only_on_malformed_json() {
        let mut broken = false;
        let odd_valid = serde_json::json!({
            "title": "Sample",
            "duration": "not-a-number",
            "formats": [{"height": 360}, {"height": "bad", "vcodec": 42}, null]
        });
        let parsed = parse_result_classified(
            SINGLE_URL,
            &serde_json::to_vec(&odd_valid).unwrap(),
            &mut broken,
        )
        .unwrap();
        assert!(!broken);
        assert_eq!(
            serde_json::to_value(parsed).unwrap()["videoHeights"],
            json!([360])
        );

        let mut broken = false;
        assert!(parse_result_classified(SINGLE_URL, b"{not json", &mut broken).is_err());
        assert!(broken);

        let mut broken = false;
        assert!(parse_result_classified(SINGLE_URL, b"[1, 2]", &mut broken).is_err());
        assert!(!broken);

        let mut broken = false;
        assert!(parse_playlist_snapshot_classified(b"{not json", &mut broken).is_err());
        assert!(broken);
    }

    #[test]
    fn youtube_playlist_thumbnail_skips_unsigned_s_p_maxres_and_placeholders() {
        let thumbs = Some(vec![
            Some(RawThumbnail {
                url: Some("https://i9.ytimg.com/s_p/OLAK5uy_nlWy/mqdefault.jpg?sqp=1&rs=1".into()),
            }),
            Some(RawThumbnail {
                url: Some("https://i9.ytimg.com/s_p/OLAK5uy_nlWy/sddefault.jpg?sqp=1&rs=1".into()),
            }),
            Some(RawThumbnail {
                url: Some("https://i9.ytimg.com/s_p/OLAK5uy_nlWy/maxresdefault.jpg".into()),
            }),
            Some(RawThumbnail {
                url: Some("https://i.ytimg.com/vi/abc/no_thumbnail.jpg".into()),
            }),
        ]);
        assert_eq!(
            cover_from_fields(&None, &thumbs).as_deref(),
            Some("https://i9.ytimg.com/s_p/OLAK5uy_nlWy/sddefault.jpg?sqp=1&rs=1")
        );
    }

    #[test]
    fn playlist_cover_scans_past_first_entry_when_needed() {
        let value = json!({
            "_type": "playlist",
            "title": "Mix",
            "entries": [
                {"title": "First", "url": "https://example.com/1"},
                {"title": "Second", "url": "https://example.com/2", "thumbnail": "https://example.com/cover2.jpg"}
            ]
        });
        let parsed = parse_result(PLAYLIST_URL, &serde_json::to_vec(&value).unwrap()).unwrap();
        let out = serde_json::to_value(parsed).unwrap();
        assert_eq!(out["thumbnail"], "https://example.com/cover2.jpg");
    }

    #[test]
    fn soundcloud_flat_playlist_derives_readable_titles_from_slugs() {
        let value = json!({
            "_type": "playlist",
            "title": "devorarte",
            "extractor_key": "SoundcloudSet",
            "entries": [
                {"_type": "url_transparent", "id": "2388331362", "title": null, "url": "https://soundcloud.com/tevienunplanetario/devorarte"},
                {"_type": "url_transparent", "id": "2388331302", "title": null, "url": "https://soundcloud.com/tevienunplanetario/cuerpo-frio"},
                {"_type": "url_transparent", "id": "2364933083", "title": null, "webpage_url": "https://soundcloud.com/tevienunplanetario/perdon%20final"}
            ]
        });
        let bytes = serde_json::to_vec(&value).unwrap();
        let analyzed = parse_result(
            "https://soundcloud.com/tevienunplanetario/sets/devorarte-1",
            &bytes,
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(analyzed).unwrap()["itemTitles"],
            json!(["devorarte", "cuerpo frio", "perdon final"])
        );
        let (_, snapshot) = parse_playlist_snapshot(&bytes).unwrap();
        assert_eq!(snapshot.entries[1].title, "cuerpo frio");
        assert_eq!(snapshot.entries[2].title, "perdon final");
    }

    #[test]
    fn drm_error_is_classified_as_private_or_restricted() {
        let error = extraction_error(
            b"ERROR: [soundcloud] 2388331362: This video is DRM protected",
            Some(1),
        );
        assert_eq!(error.code, ErrorCode::PrivateOrRestricted);
    }

    #[test]
    fn tiktok_analysis_args_include_impersonate_chrome() {
        let paths = EnginePaths {
            yt_dlp: PathBuf::from(r"C:\App Data\engine\yt-dlp.exe"),
            ffmpeg: PathBuf::from(r"C:\App Data\engine\ffmpeg.exe"),
            quickjs: PathBuf::from(r"C:\App Data\engine\qjs.exe"),
            #[cfg(target_os = "macos")]
            ffprobe: PathBuf::from(r"C:\App Data\engine\ffprobe"),
            cache_dir: None,
        };
        let url = "https://www.tiktok.com/@hidrocom.mx/video/7284310556939521286";
        let parsed = parsed_url(url).unwrap();
        let args = arguments_with_options(
            &paths,
            url,
            mode_for_url(&parsed),
            None,
            super::super::site_fallbacks::is_tiktok_url(&parsed),
            false,
        );
        assert!(args
            .windows(2)
            .any(|pair| pair == [OsString::from("--impersonate"), OsString::from("chrome")]));
    }

    #[test]
    fn youtube_host_detection_and_player_skip_args_are_targeted() {
        for yt in [
            "https://www.youtube.com/watch?v=uW13KuRrg1g",
            "https://music.youtube.com/playlist?list=OLAK5uy_123",
            "https://youtu.be/uW13KuRrg1g",
        ] {
            assert!(
                is_youtube_url(&parsed_url(yt).unwrap()),
                "expected YT: {yt}"
            );
        }
        for other in [
            "https://vimeo.com/freewill/jazzinfernal",
            "https://notyoutube.com/watch?v=1",
            "https://soundcloud.com/artist/track",
        ] {
            assert!(
                !is_youtube_url(&parsed_url(other).unwrap()),
                "unexpected YT: {other}"
            );
        }

        let paths = EnginePaths {
            yt_dlp: PathBuf::from(r"C:\App Data\engine\yt-dlp.exe"),
            ffmpeg: PathBuf::from(r"C:\App Data\engine\ffmpeg.exe"),
            quickjs: PathBuf::from(r"C:\App Data\engine\qjs.exe"),
            #[cfg(target_os = "macos")]
            ffprobe: PathBuf::from(r"C:\App Data\engine\ffprobe"),
            cache_dir: None,
        };
        let yt_args = arguments(
            &paths,
            "https://www.youtube.com/watch?v=uW13KuRrg1g",
            Mode::Single,
        );
        assert!(yt_args.windows(2).any(|pair| pair
            == [
                OsString::from("--extractor-args"),
                OsString::from("youtube:player_skip=js")
            ]));
        assert!(yt_args
            .windows(2)
            .any(|pair| pair == [OsString::from("--retries"), OsString::from("0")]));
        assert!(yt_args
            .windows(2)
            .any(|pair| pair == [OsString::from("--extractor-retries"), OsString::from("0")]));

        let vimeo_args = arguments(&paths, "https://vimeo.com/123", Mode::Single);
        assert!(!vimeo_args.contains(&OsString::from("--extractor-args")));
    }

    #[test]
    fn hls_bitrate_and_playlist_duration_estimates() {
        let hls_single = json!({
            "title": "HLS Stream",
            "duration": 100.0,
            "formats": [
                { "height": 720, "vcodec": "avc1", "acodec": "none", "tbr": 1000.0 },
                { "vcodec": "none", "acodec": "mp4a", "abr": 128.0 }
            ]
        });
        let single = parse_result(SINGLE_URL, &serde_json::to_vec(&hls_single).unwrap()).unwrap();
        let single_val = serde_json::to_value(single).unwrap();
        let single_est = single_val["estimates"].as_array().unwrap();
        assert!(single_est.contains(&json!({
            "format": "mp4",
            "quality": { "type": "video", "height": 720 },
            "estimatedBytes": 14_100_000
        })));

        let playlist_entries = json!({
            "_type": "playlist",
            "title": "Album",
            "entries": [
                { "title": "Track 1", "url": "https://example.com/1", "duration": 120.0 },
                { "title": "Track 2", "url": "https://example.com/2", "duration": 180.0 }
            ]
        });
        let playlist = parse_result(
            PLAYLIST_URL,
            &serde_json::to_vec(&playlist_entries).unwrap(),
        )
        .unwrap();
        let playlist_val = serde_json::to_value(playlist).unwrap();
        assert_eq!(
            playlist_val["estimates"],
            json!([
                { "format": "mp3", "quality": { "type": "max" }, "estimatedBytes": 300 * 40_000 },
                { "format": "mp3", "quality": { "type": "min" }, "estimatedBytes": 300 * 16_000 },
                { "format": "mp4", "quality": { "type": "max" }, "estimatedBytes": 300 * 312_500 },
                { "format": "mp4", "quality": { "type": "min" }, "estimatedBytes": 300 * 31_250 }
            ])
        );

        let playlist_top_duration = json!({
            "_type": "playlist",
            "title": "Album Fallback",
            "duration": 60.0,
            "entries": [
                { "title": "Track 1", "url": "https://example.com/1" }
            ]
        });
        let fallback = parse_result(
            PLAYLIST_URL,
            &serde_json::to_vec(&playlist_top_duration).unwrap(),
        )
        .unwrap();
        let fallback_val = serde_json::to_value(fallback).unwrap();
        assert!(fallback_val["estimates"]
            .as_array()
            .is_some_and(|arr| arr.len() == 4));
    }
}
