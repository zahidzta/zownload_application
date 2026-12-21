// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

//! One Windows single download. Queue scheduling and UI event throttling are
//! owned by 2C-03; this module owns its child tree and its private files.

use super::{
    analysis::{
        self, deserialize_opt_f64, deserialize_opt_string, deserialize_opt_u32,
        deserialize_opt_vec, is_json_syntax_error, nonempty_str, PlaylistEntry, RawFormat,
    },
    process::{RunError, Supervisor},
    EnginePaths,
};
use crate::{
    contract::{AppError, DownloadRequest, ErrorCode, Format, Quality},
    persistence::paths::DownloadPaths,
};
use serde::{Deserialize, Serialize};
use std::{
    ffi::{OsStr, OsString},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use url::Url;

const INFO_JSON_LIMIT: u64 = 16 * 1024 * 1024;
const DIAGNOSTIC_LIMIT: usize = 64 * 1024;
const TIMEOUT: Duration = Duration::from_secs(60 * 60 * 4);
const PROBE_TIMEOUT: Duration = Duration::from_secs(180);
const MAX_LINE: usize = 8 * 1024;
const PROGRESS: &str = "ZP1|%(info.id)s|%(progress.status)s|%(progress.downloaded_bytes|0)d|%(progress.total_bytes,progress.total_bytes_estimate|0)d|%(info.format_id|)s";
const FORMATS_PRINT: &str = "before_dl:ZPF|%(id)s|%(requested_formats.0.format_id|)s|%(requested_formats.0.filesize,requested_formats.0.filesize_approx|0)d|%(requested_formats.1.format_id|)s|%(requested_formats.1.filesize,requested_formats.1.filesize_approx|0)d";
const STAGED_MEDIA_FILE: &str = "ready.json";
const STAGED_MEDIA_TEMP: &str = "ready.json.tmp";

#[derive(Clone, Debug, PartialEq)]
pub enum Observation {
    Title(String),
    Downloaded {
        bytes: u64,
        total: u64,
        percent: f64,
    },
    PostProcessing,
}

#[derive(Debug)]
pub struct Completed {
    pub path: PathBuf,
    pub title: String,
    pub display_title: String,
    pub selected_height: Option<u32>,
}

#[derive(Deserialize, Serialize)]
struct StagedMedia {
    url: String,
    title: String,
    extension: String,
    bytes: u64,
}

#[derive(Debug)]
struct Source {
    id: String,
    title: String,
    artist: String,
    album: Option<String>,
    track: Option<String>,
    duration_sec: Option<f64>,
    extension: String,
    bitrate: Option<f64>,
    heights: Vec<u32>,
    selected_height: Option<u32>,
}

fn error(code: ErrorCode, detail: impl Into<String>) -> AppError {
    AppError::new(code, Some(detail.into()))
}

pub(crate) fn io_error(cause: io::Error) -> AppError {
    let code = match cause.raw_os_error() {
        Some(112 | 39) => ErrorCode::DiskFull,
        Some(5 | 13) => ErrorCode::PermissionDenied,
        _ if cause.kind() == io::ErrorKind::PermissionDenied => ErrorCode::PermissionDenied,
        _ => ErrorCode::Unknown,
    };
    error(code, cause.to_string())
}

fn run_error(cause: RunError) -> AppError {
    match cause {
        RunError::Io(cause) if cause.kind() == io::ErrorKind::NotFound => {
            error(ErrorCode::EngineMissing, cause.to_string())
        }
        RunError::Io(cause) => io_error(cause),
        other => error(ErrorCode::Unknown, other.to_string()),
    }
}

fn download_failure(stderr: &[u8], status: Option<i32>) -> AppError {
    let diagnostic = String::from_utf8_lossy(stderr);
    let lowered = diagnostic.to_ascii_lowercase();
    let code = if [
        "no space left on device",
        "disk full",
        "not enough space",
        "winerror 112",
        "errno 28",
    ]
    .iter()
    .any(|pattern| lowered.contains(pattern))
    {
        Some(ErrorCode::DiskFull)
    } else if [
        "permission denied",
        "access is denied",
        "winerror 5",
        "errno 13",
    ]
    .iter()
    .any(|pattern| lowered.contains(pattern))
    {
        Some(ErrorCode::PermissionDenied)
    } else {
        None
    };
    code.map(|code| error(code, diagnostic.into_owned()))
        .unwrap_or_else(|| analysis::extraction_error(stderr, status))
}

fn valid_request(request: &DownloadRequest) -> Result<(), AppError> {
    let parsed = Url::parse(&request.url)
        .map_err(|cause| error(ErrorCode::InvalidUrl, cause.to_string()))?;
    if request.url.len() > 8192
        || !matches!(parsed.scheme(), "http" | "https")
        || parsed.host_str().is_none()
    {
        return Err(error(
            ErrorCode::InvalidUrl,
            "URL must have an HTTP(S) host",
        ));
    }
    match (&request.format, &request.quality) {
        (Format::Mp3 | Format::Mp4, Quality::Max | Quality::Min) if request.is_playlist => Ok(()),
        (
            Format::Mp3,
            Quality::Audio {
                bitrate: 128 | 192 | 256 | 320,
            },
        ) if !request.is_playlist => Ok(()),
        (Format::Mp4, Quality::Video { height })
            if !request.is_playlist && *height > 0 && *height <= 4320 =>
        {
            Ok(())
        }
        _ => Err(error(ErrorCode::Unknown, "invalid format or quality")),
    }
}

fn common(paths: &EnginePaths) -> Vec<OsString> {
    let mut runtime = OsString::from("quickjs:");
    runtime.push(&paths.quickjs);
    vec![
        "--ignore-config".into(),
        "--no-plugin-dirs".into(),
        "--no-remote-components".into(),
        "--cache-dir".into(),
        paths.yt_dlp_cache_dir().into_os_string(),
        "--no-js-runtimes".into(),
        "--js-runtimes".into(),
        runtime,
        "--no-playlist".into(),
        "--socket-timeout".into(),
        "15".into(),
        "--retries".into(),
        "2".into(),
        "--extractor-retries".into(),
        "2".into(),
    ]
}

#[derive(Deserialize)]
struct RawSource {
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    id: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    title: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    track: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    album: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_f64")]
    duration: Option<f64>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    artist: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    creator: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    uploader: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    author: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    ext: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_f64")]
    abr: Option<f64>,
    #[serde(default, deserialize_with = "deserialize_opt_f64")]
    tbr: Option<f64>,
    #[serde(default, deserialize_with = "deserialize_opt_u32")]
    height: Option<u32>,
    #[serde(default, deserialize_with = "deserialize_opt_vec")]
    formats: Option<Vec<Option<RawFormat>>>,
}

fn source_from_json_classified(bytes: &[u8], broken: &mut bool) -> Result<Source, AppError> {
    let raw: RawSource = serde_json::from_slice(bytes).map_err(|cause| {
        if is_json_syntax_error(&cause) {
            *broken = true;
        }
        error(
            ErrorCode::Unknown,
            format!("invalid source metadata: {cause}"),
        )
    })?;
    let title =
        nonempty_str(&raw.title).ok_or_else(|| error(ErrorCode::Unknown, "source has no title"))?;
    let id = nonempty_str(&raw.id).ok_or_else(|| error(ErrorCode::Unknown, "source has no id"))?;
    let artist = [&raw.artist, &raw.creator, &raw.uploader, &raw.author]
        .into_iter()
        .find_map(nonempty_str)
        .unwrap_or("");
    let mut heights = raw
        .formats
        .as_deref()
        .into_iter()
        .flatten()
        .flatten()
        .filter(|format| {
            nonempty_str(&format.vcodec) != Some("none")
                && nonempty_str(&format.ext) != Some("mhtml")
        })
        .filter_map(|format| format.height)
        .filter(|height| *height > 0)
        .collect::<Vec<_>>();
    heights.sort_unstable();
    heights.dedup();
    Ok(Source {
        id: id.into(),
        title: title.into(),
        artist: artist.into(),
        album: nonempty_str(&raw.album).map(str::to_owned),
        track: nonempty_str(&raw.track).map(str::to_owned),
        duration_sec: raw.duration.filter(|d| d.is_finite() && *d > 0.0),
        extension: nonempty_str(&raw.ext).unwrap_or("").into(),
        bitrate: raw.abr.or(raw.tbr),
        heights,
        selected_height: raw.height.filter(|height| *height > 0),
    })
}

fn chosen_height(requested: u32, heights: &[u32]) -> Result<u32, AppError> {
    heights
        .iter()
        .copied()
        .filter(|height| *height <= requested)
        .max()
        .ok_or_else(|| {
            error(
                ErrorCode::Unknown,
                format!("no available video height at or below {requested}p"),
            )
        })
}

fn download_args(
    paths: &EnginePaths,
    request: &DownloadRequest,
    work_dir: &Path,
    height: Option<u32>,
    cached_info_path: Option<&Path>,
) -> Vec<OsString> {
    download_args_with_options(
        paths,
        request,
        work_dir,
        height,
        cached_info_path,
        None,
        false,
    )
}

fn download_args_with_options(
    paths: &EnginePaths,
    request: &DownloadRequest,
    work_dir: &Path,
    height: Option<u32>,
    cached_info_path: Option<&Path>,
    referer: Option<&str>,
    skip_youtube_js: bool,
) -> Vec<OsString> {
    let mut args = common(paths);
    if cached_info_path.is_none()
        && Url::parse(&request.url)
            .is_ok_and(|parsed| super::site_fallbacks::is_tiktok_url(&parsed))
    {
        args.extend(["--impersonate".into(), "chrome".into()]);
    }
    if skip_youtube_js && cached_info_path.is_none() {
        args.extend(["--extractor-args".into(), "youtube:player_skip=js".into()]);
    }
    if let Some(referer) = referer {
        args.extend(["--referer".into(), referer.into()]);
    }
    args.extend([
        "--ffmpeg-location".into(),
        paths.ffmpeg.as_os_str().into(),
        "--continue".into(),
        "--part".into(),
        "--newline".into(),
        "--progress".into(),
        "--progress-template".into(),
        PROGRESS.into(),
        "--progress-template".into(),
        "postprocess:ZP2|%(progress.postprocessor)s|%(progress.status)s".into(),
        "--no-overwrites".into(),
        "--no-simulate".into(),
        "--print".into(),
        FORMATS_PRINT.into(),
        "-o".into(),
        work_dir.join("source.%(ext)s").as_os_str().into(),
    ]);
    if cached_info_path.is_none() {
        args.extend([
            "--write-info-json".into(),
            "--print".into(),
            "before_dl:ZP0|%(id)s|%(title)s".into(),
        ]);
    }
    match (request.format, &request.quality) {
        (Format::Mp3, Quality::Audio { .. } | Quality::Max | Quality::Min) => {
            args.extend(["--write-thumbnail".into(), "-f".into(), "ba/b".into()]);
        }
        (Format::Mp4, Quality::Max | Quality::Min) => {
            let selector = if request.quality == Quality::Max {
                "bv*+ba/b"
            } else {
                "wv*+ba/w"
            };
            args.extend([
                "-f".into(),
                selector.into(),
                "--merge-output-format".into(),
                "mp4".into(),
                "--recode-video".into(),
                "mp4".into(),
                "--postprocessor-args".into(),
                "Merger+ffmpeg_o:-c:a aac".into(),
                "--embed-metadata".into(),
                "--write-thumbnail".into(),
                "--parse-metadata".into(),
                "%(artist,creator,uploader|)s:%(meta_artist)s".into(),
            ]);
        }
        (Format::Mp4, Quality::Video { height: requested }) => {
            if let Some(selected) = height {
                args.extend([
                    "-f".into(),
                    format!("bv*[height={selected}]+ba/b[height={selected}]").into(),
                    "--merge-output-format".into(),
                    "mp4".into(),
                    "--recode-video".into(),
                    "mp4".into(),
                    "--postprocessor-args".into(),
                    "Merger+ffmpeg_o:-c:a aac".into(),
                    "--postprocessor-args".into(),
                    format!("VideoConvertor+ffmpeg_o:-vf scale=-2:{selected}").into(),
                ]);
            } else {
                args.extend([
                    "-f".into(),
                    format!("bv*[height<={requested}]+ba/b[height<={requested}]").into(),
                    "--merge-output-format".into(),
                    "mp4".into(),
                    "--recode-video".into(),
                    "mp4".into(),
                    "--postprocessor-args".into(),
                    "Merger+ffmpeg_o:-c:a aac".into(),
                ]);
            }
            args.extend([
                "--embed-metadata".into(),
                "--write-thumbnail".into(),
                "--parse-metadata".into(),
                "%(artist,creator,uploader|)s:%(meta_artist)s".into(),
                "--parse-metadata".into(),
                "%(playlist_title|)s:%(meta_album)s".into(),
            ]);
        }
        _ => unreachable!("request checked before argument construction"),
    }
    if let Some(info_path) = cached_info_path {
        args.extend(["--load-info-json".into(), info_path.as_os_str().into()]);
    } else {
        args.extend(["--".into(), request.url.clone().into()]);
    }
    args
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PlannedStream {
    format_id: String,
    expected_bytes: u64,
    finished: bool,
}

#[derive(Default)]
struct Lines {
    pending: Vec<u8>,
    discard: bool,
    expected_id: Option<String>,
    planned_streams: Vec<PlannedStream>,
    max_percent: f64,
    media_finished: bool,
    post_processing_emitted: bool,
}

impl Lines {
    fn feed(&mut self, bytes: &[u8], observe: &dyn Fn(Observation)) {
        for byte in bytes {
            if *byte == b'\n' {
                if !self.discard {
                    self.line(observe);
                }
                self.pending.clear();
                self.discard = false;
            } else if !self.discard {
                if self.pending.len() == MAX_LINE {
                    self.pending.clear();
                    self.discard = true;
                } else {
                    self.pending.push(*byte);
                }
            }
        }
    }

    fn parse_planned_streams(
        expected_id: &mut Option<String>,
        planned_streams: &mut Vec<PlannedStream>,
        rest: &str,
    ) {
        let fields = rest.split('|').collect::<Vec<_>>();
        if fields.len() != 5 {
            return;
        }
        let id = fields[0].trim();
        if !id.is_empty() && expected_id.is_none() {
            *expected_id = Some(id.to_owned());
        }
        if expected_id
            .as_deref()
            .is_some_and(|expected| !id.is_empty() && expected != id)
        {
            return;
        }
        let mut streams = Vec::with_capacity(2);
        for (format_raw, size_raw) in [(fields[1], fields[2]), (fields[3], fields[4])] {
            let format_id = format_raw.trim();
            if format_id.is_empty()
                || streams
                    .iter()
                    .any(|s: &PlannedStream| s.format_id == format_id)
            {
                continue;
            }
            streams.push(PlannedStream {
                format_id: format_id.to_owned(),
                expected_bytes: size_raw.trim().parse::<u64>().unwrap_or(0),
                finished: false,
            });
        }
        *planned_streams = streams;
    }

    fn stream_weight(len: usize, idx: usize) -> f64 {
        if len == 2 {
            if idx == 0 {
                0.85
            } else {
                0.15
            }
        } else {
            1.0 / len as f64
        }
    }

    fn clamp_percent(&mut self, raw_percent: f64) -> f64 {
        let clamped = raw_percent
            .clamp(0.0, 100.0)
            .max(self.max_percent)
            .min(100.0);
        self.max_percent = clamped;
        clamped
    }

    fn line(&mut self, observe: &dyn Fn(Observation)) {
        let Ok(line) = std::str::from_utf8(&self.pending) else {
            return;
        };
        let line = line.trim_end_matches('\r');
        if let Some(rest) = line.strip_prefix("ZP0|") {
            if let Some((id, title)) = rest.split_once('|') {
                let id = id.trim();
                if !id.is_empty() && self.expected_id.is_none() {
                    self.expected_id = Some(id.to_owned());
                }
                let title = title.trim();
                if !title.is_empty() {
                    observe(Observation::Title(crate::format_display_title(None, title)));
                }
            }
            return;
        }
        if let Some(rest) = line.strip_prefix("ZPF|") {
            Self::parse_planned_streams(&mut self.expected_id, &mut self.planned_streams, rest);
            return;
        }
        // yt-dlp may convert a thumbnail before it starts transferring media.
        // Keep Stop available until the media progress stream has finished.
        if self.media_finished
            && !self.post_processing_emitted
            && (line.starts_with("ZP2|")
                || line.starts_with("[Merger]")
                || line.starts_with("[VideoConvertor]")
                || line.starts_with("[Metadata]")
                || line.starts_with("[EmbedThumbnail]")
                || line.starts_with("[ExtractAudio]"))
        {
            self.post_processing_emitted = true;
            observe(Observation::PostProcessing);
        }
        let Some(fields) = line.strip_prefix("ZP1|") else {
            return;
        };
        let fields = fields.split('|').collect::<Vec<_>>();
        if !matches!(fields.len(), 4 | 5)
            || !matches!(fields[1], "downloading" | "finished")
            || self
                .expected_id
                .as_deref()
                .is_some_and(|id| id != fields[0])
        {
            return;
        }
        let is_finished = fields[1] == "finished";
        let (Ok(bytes), Ok(total)) = (fields[2].parse::<u64>(), fields[3].parse::<u64>()) else {
            return;
        };
        if total > 0 && bytes > total {
            return;
        }
        let format_id = fields.get(4).map(|s| s.trim()).unwrap_or("");
        if self.planned_streams.len() >= 2 {
            if let Some(idx) = self
                .planned_streams
                .iter()
                .position(|stream| stream.format_id == format_id)
            {
                if !is_finished && total == 0 {
                    return;
                }
                for prior in &mut self.planned_streams[..idx] {
                    prior.finished = true;
                }
                if is_finished {
                    self.planned_streams[idx].finished = true;
                }
                let stream_frac = if self.planned_streams[idx].finished {
                    1.0
                } else {
                    (bytes as f64 / total as f64).clamp(0.0, 1.0)
                };
                let all_known = self
                    .planned_streams
                    .iter()
                    .all(|stream| stream.expected_bytes > 0);
                let (out_bytes, out_total, raw_percent) = if all_known {
                    let combined_total: u64 = self
                        .planned_streams
                        .iter()
                        .map(|stream| stream.expected_bytes)
                        .sum();
                    let completed_bytes: f64 = self
                        .planned_streams
                        .iter()
                        .enumerate()
                        .map(|(i, stream)| {
                            if i == idx {
                                stream_frac * stream.expected_bytes as f64
                            } else if stream.finished {
                                stream.expected_bytes as f64
                            } else {
                                0.0
                            }
                        })
                        .sum();
                    let raw_percent = if combined_total > 0 {
                        completed_bytes / combined_total as f64 * 100.0
                    } else {
                        0.0
                    };
                    (
                        (completed_bytes.round() as u64).min(combined_total),
                        combined_total,
                        raw_percent,
                    )
                } else {
                    let stream_count = self.planned_streams.len();
                    let raw_fraction: f64 = self
                        .planned_streams
                        .iter()
                        .enumerate()
                        .map(|(i, stream)| {
                            let weight = Self::stream_weight(stream_count, i);
                            if i == idx {
                                weight * stream_frac
                            } else if stream.finished {
                                weight
                            } else {
                                0.0
                            }
                        })
                        .sum();
                    (bytes, total, raw_fraction * 100.0)
                };
                self.media_finished = self.planned_streams.iter().all(|stream| stream.finished);
                let percent = self.clamp_percent(raw_percent);
                observe(Observation::Downloaded {
                    bytes: out_bytes,
                    total: out_total,
                    percent,
                });
                if self.media_finished && !self.post_processing_emitted {
                    self.post_processing_emitted = true;
                    observe(Observation::PostProcessing);
                }
                return;
            }
        }
        if total == 0 || bytes > total {
            return;
        }
        self.media_finished = is_finished && self.planned_streams.len() < 2;
        let percent = self.clamp_percent(bytes as f64 / total as f64 * 100.0);
        observe(Observation::Downloaded {
            bytes,
            total,
            percent,
        });
        if self.media_finished && !self.post_processing_emitted {
            self.post_processing_emitted = true;
            observe(Observation::PostProcessing);
        }
    }
}

fn safe_title(title: &str) -> String {
    let title = crate::strip_media_extension(title);
    let mut clean = title
        .chars()
        .map(|ch| {
            if ch < ' ' || "<>:\"/\\|?*".contains(ch) {
                '_'
            } else {
                ch
            }
        })
        .take(120)
        .collect::<String>();
    clean = clean.trim().trim_end_matches(['.', ' ']).to_owned();
    let stem = clean.split('.').next().unwrap_or("").to_ascii_uppercase();
    if clean.is_empty()
        || matches!(
            stem.as_str(),
            "CON"
                | "PRN"
                | "AUX"
                | "NUL"
                | "COM1"
                | "COM2"
                | "COM3"
                | "COM4"
                | "COM5"
                | "COM6"
                | "COM7"
                | "COM8"
                | "COM9"
                | "LPT1"
                | "LPT2"
                | "LPT3"
                | "LPT4"
                | "LPT5"
                | "LPT6"
                | "LPT7"
                | "LPT8"
                | "LPT9"
        )
    {
        "download".into()
    } else {
        clean
    }
}

const THUMBNAIL_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "avif", "bmp", "image"];
const SUPPORTED_COVER_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp"];

fn is_ext_in(ext: &str, list: &[&str]) -> bool {
    list.iter()
        .any(|candidate| ext.eq_ignore_ascii_case(candidate))
}

fn source_file(work_dir: &Path) -> Result<PathBuf, AppError> {
    fs::read_dir(work_dir)
        .map_err(io_error)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            path.file_stem().is_some_and(|stem| stem == "source")
                && path.extension().and_then(OsStr::to_str).is_some_and(|ext| {
                    !is_ext_in(ext, &["part", "json", "ytdl"]) && !is_ext_in(ext, THUMBNAIL_EXTS)
                })
        })
        .ok_or_else(|| error(ErrorCode::Unknown, "download produced no source file"))
}

fn sniff_image_cover_ext(path: &Path) -> Option<&'static str> {
    let mut file = File::open(path).ok()?;
    let mut header = [0_u8; 12];
    let read = file.read(&mut header).ok()?;
    let bytes = &header[..read];
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("png")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

fn cover_file(work_dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(work_dir).ok()?;
    let mut best: Option<(usize, PathBuf)> = None;
    for path in entries.filter_map(Result::ok).map(|entry| entry.path()) {
        if path.file_stem() != Some(OsStr::new("source")) || !path.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(OsStr::to_str) else {
            continue;
        };
        let Some(rank) = SUPPORTED_COVER_EXTS
            .iter()
            .position(|candidate| ext.eq_ignore_ascii_case(candidate))
        else {
            continue;
        };
        if best.as_ref().is_none_or(|(best_rank, _)| rank < *best_rank) {
            best = Some((rank, path));
        }
    }
    if let Some((_, path)) = best {
        return Some(path);
    }
    let image_path = work_dir.join("source.image");
    if image_path.is_file() {
        if let Some(ext) = sniff_image_cover_ext(&image_path) {
            let target = work_dir.join(format!("cover.{ext}"));
            if fs::copy(&image_path, &target).is_ok() {
                return Some(target);
            }
        }
    }
    None
}

fn mp3_args(
    source: &Source,
    input: &Path,
    cover: Option<&Path>,
    output: &Path,
    bitrate: u32,
    album: &str,
) -> Vec<OsString> {
    let cover = cover.filter(|path| path.is_file());
    let mut args: Vec<OsString> = vec![
        "-nostdin".into(),
        "-y".into(),
        "-i".into(),
        input.as_os_str().into(),
    ];
    if let Some(cover) = cover {
        args.extend(["-i".into(), cover.as_os_str().into()]);
    }
    args.extend(["-map".into(), "0:a:0".into()]);
    if cover.is_some() {
        args.extend([
            "-map".into(),
            "1:v:0".into(),
            "-c:v".into(),
            "mjpeg".into(),
            "-disposition:v:0".into(),
            "attached_pic".into(),
        ]);
    }
    let copy = source.extension.eq_ignore_ascii_case("mp3")
        && source
            .bitrate
            .is_some_and(|actual| actual <= bitrate as f64);
    if copy {
        args.extend(["-c:a".into(), "copy".into()]);
    } else {
        args.extend([
            "-c:a".into(),
            "libmp3lame".into(),
            "-b:a".into(),
            format!("{bitrate}k").into(),
        ]);
    }
    args.extend([
        "-id3v2_version".into(),
        "3".into(),
        "-metadata".into(),
        format!("title={}", source.title).into(),
    ]);
    if !source.artist.is_empty() {
        args.extend([
            "-metadata".into(),
            format!("artist={}", source.artist).into(),
        ]);
    }
    args.extend([
        "-metadata".into(),
        format!("album={album}").into(),
        "-f".into(),
        "mp3".into(),
        output.as_os_str().into(),
    ]);
    args
}

fn mp4_tag_args(
    source: &Source,
    input: &Path,
    cover: Option<&Path>,
    output: &Path,
    album: &str,
) -> Vec<OsString> {
    // yt-dlp's selected derivative can carry a different embedded title than
    // the analyzed item. Copy every stream, attach any downloaded cover, and
    // set the same title and creator used by the Queue and History.
    let cover = cover.filter(|path| path.is_file());
    let mut args: Vec<OsString> = vec![
        "-nostdin".into(),
        "-y".into(),
        "-i".into(),
        input.as_os_str().into(),
    ];
    if let Some(cover) = cover {
        args.extend([
            "-i".into(),
            cover.as_os_str().into(),
            "-map".into(),
            "0:v:0".into(),
            "-map".into(),
            "0:a?".into(),
            "-map".into(),
            "1:v:0".into(),
            "-c:v:0".into(),
            "copy".into(),
            "-c:a".into(),
            "copy".into(),
            "-c:v:1".into(),
            "mjpeg".into(),
            "-disposition:v:1".into(),
            "attached_pic".into(),
        ]);
    } else {
        args.extend(["-map".into(), "0".into(), "-c".into(), "copy".into()]);
    }
    args.extend(["-metadata".into(), format!("title={}", source.title).into()]);
    if !source.artist.is_empty() {
        args.extend([
            "-metadata".into(),
            format!("artist={}", source.artist).into(),
        ]);
    }
    args.extend([
        "-metadata".into(),
        format!("album={album}").into(),
        "-f".into(),
        "mp4".into(),
        output.as_os_str().into(),
    ]);
    args
}

fn mp4_aac_transcode_args(
    source: &Source,
    input: &Path,
    output: &Path,
    album: &str,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![
        "-nostdin".into(),
        "-y".into(),
        "-i".into(),
        input.as_os_str().into(),
        "-map".into(),
        "0:a:0".into(),
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        "192k".into(),
        "-metadata".into(),
        format!("title={}", source.title).into(),
    ];
    if !source.artist.is_empty() {
        args.extend([
            "-metadata".into(),
            format!("artist={}", source.artist).into(),
        ]);
    }
    args.extend([
        "-metadata".into(),
        format!("album={album}").into(),
        "-f".into(),
        "mp4".into(),
        output.as_os_str().into(),
    ]);
    args
}

fn ffmpeg_mp3_bitrate(stderr: &[u8]) -> Option<f64> {
    let text = String::from_utf8_lossy(stderr);
    text.lines()
        .filter(|line| line.contains("Audio: mp3"))
        .find_map(|line| {
            let before = line.split("kb/s").next()?;
            before.split_whitespace().last()?.parse::<f64>().ok()
        })
}

fn inspect_mp3_bitrate(
    paths: &EnginePaths,
    supervisor: &Supervisor,
    input: &Path,
    cancel: &AtomicBool,
) -> Result<f64, AppError> {
    // The metadata JSON can omit `abr` for a direct MP3. Ask the pinned local
    // FFmpeg about the downloaded stream before deciding copy versus encode.
    let args = [
        OsString::from("-hide_banner"),
        OsString::from("-i"),
        input.as_os_str().into(),
    ];
    let output = supervisor
        .run(
            &paths.ffmpeg,
            &args,
            PROBE_TIMEOUT,
            DIAGNOSTIC_LIMIT,
            cancel,
        )
        .map_err(run_error)?;
    ffmpeg_mp3_bitrate(&output.stderr)
        .ok_or_else(|| error(ErrorCode::Unknown, "cannot determine MP3 source bitrate"))
}

fn finalize(
    stage: &Path,
    paths: &mut DownloadPaths,
    persist: &mut dyn FnMut(&DownloadPaths) -> Result<(), AppError>,
    title: &str,
    extension: &str,
) -> Result<PathBuf, AppError> {
    fs::create_dir_all(&paths.output_dir).map_err(io_error)?;
    let base = safe_title(title);
    for suffix in 0..10_000 {
        let name = if suffix == 0 {
            base.clone()
        } else {
            format!("{base} ({suffix})")
        };
        let candidate = paths.output_dir.join(format!("{name}.{extension}"));
        let mut target = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => file,
            Err(cause) if cause.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(cause) => return Err(io_error(cause)),
        };
        paths.reserved_path = Some(candidate.clone());
        if let Err(cause) = persist(paths) {
            drop(target);
            let _ = fs::remove_file(&candidate);
            return Err(cause);
        }
        let result = (|| {
            let mut source = File::open(stage)?;
            io::copy(&mut source, &mut target)?;
            target.flush()?;
            target.sync_all()
        })();
        if let Err(cause) = result {
            drop(target);
            let _ = fs::remove_file(&candidate);
            paths.reserved_path = None;
            let _ = persist(paths);
            return Err(io_error(cause));
        }
        paths.reserved_path = None;
        if let Err(cause) = persist(paths) {
            // The final file has no committed owner yet. Remove it and retain
            // the reservation so restart cleanup also knows the candidate.
            paths.reserved_path = Some(candidate.clone());
            drop(target);
            let _ = fs::remove_file(&candidate);
            return Err(cause);
        }
        return Ok(candidate);
    }
    Err(error(
        ErrorCode::Unknown,
        "too many files with the same title",
    ))
}

fn ensure_work_dir(
    disk: &DownloadPaths,
    app_data: &Path,
    queue_id: &str,
    entry_index: Option<usize>,
) -> Result<(), AppError> {
    let root = app_data.join("downloads").join(queue_id);
    let expected =
        entry_index.map_or_else(|| root.clone(), |index| root.join(format!("entry-{index}")));
    if disk.queue_id != queue_id || disk.work_dir != expected {
        return Err(error(
            ErrorCode::PermissionDenied,
            "work path does not belong to queue item",
        ));
    }
    let parent = app_data.join("downloads");
    fs::create_dir_all(&parent).map_err(io_error)?;
    if fs::symlink_metadata(&parent)
        .map_err(io_error)?
        .file_type()
        .is_symlink()
    {
        return Err(error(
            ErrorCode::PermissionDenied,
            "work parent is a symlink",
        ));
    }
    if entry_index.is_some() {
        fs::create_dir_all(&root).map_err(io_error)?;
        if fs::symlink_metadata(&root)
            .map_err(io_error)?
            .file_type()
            .is_symlink()
        {
            return Err(error(ErrorCode::PermissionDenied, "work root is a symlink"));
        }
    }
    fs::create_dir_all(&disk.work_dir).map_err(io_error)?;
    if fs::symlink_metadata(&disk.work_dir)
        .map_err(io_error)?
        .file_type()
        .is_symlink()
    {
        return Err(error(ErrorCode::PermissionDenied, "work path is a symlink"));
    }
    Ok(())
}

fn staged_extension(format: Format) -> &'static str {
    if format == Format::Mp3 {
        "mp3"
    } else {
        "mp4"
    }
}

/// A synced marker means FFmpeg finished before an interrupted ZIP append.
fn reusable_staged_media(
    work_dir: &Path,
    request: &DownloadRequest,
) -> Result<Option<Completed>, AppError> {
    let marker = match fs::symlink_metadata(work_dir.join(STAGED_MEDIA_FILE)) {
        Ok(metadata) if metadata.file_type().is_file() => metadata,
        Ok(_) => {
            return Err(error(
                ErrorCode::PermissionDenied,
                "staged media marker is not a file",
            ))
        }
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(cause) => return Err(io_error(cause)),
    };
    if marker.len() > 16 * 1024 {
        return Ok(None);
    }
    let saved: StagedMedia = match serde_json::from_slice(
        &fs::read(work_dir.join(STAGED_MEDIA_FILE)).map_err(io_error)?,
    ) {
        Ok(saved) => saved,
        Err(_) => return Ok(None),
    };
    let extension = staged_extension(request.format);
    if saved.url != request.url
        || saved.extension != extension
        || saved.title.trim().is_empty()
        || saved.bytes == 0
    {
        return Ok(None);
    }
    let path = work_dir.join(format!("ready.{extension}"));
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.file_type().is_file() && metadata.len() == saved.bytes => {
            let display_title = crate::format_display_title(None, &saved.title);
            Ok(Some(Completed {
                path,
                title: saved.title,
                display_title,
                selected_height: None,
            }))
        }
        Ok(_) => Ok(None),
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(cause) => Err(io_error(cause)),
    }
}

/// Keep yt-dlp's resumable .part data, but remove finished files without a
/// valid marker so a retry cannot rename over them on Windows.
fn clear_unmarked_media(work_dir: &Path) -> Result<(), AppError> {
    for entry in fs::read_dir(work_dir).map_err(io_error)? {
        let entry = entry.map_err(io_error)?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let remove = name == STAGED_MEDIA_FILE
            || name == STAGED_MEDIA_TEMP
            || name.starts_with("cover.")
            || ((name.starts_with("source.") || name.starts_with("ready."))
                && !name.ends_with(".part")
                && !name.ends_with(".ytdl"));
        if remove {
            if !entry.file_type().map_err(io_error)?.is_file() {
                return Err(error(
                    ErrorCode::PermissionDenied,
                    "staged media path is not a file",
                ));
            }
            fs::remove_file(entry.path()).map_err(io_error)?;
        }
    }
    Ok(())
}

fn mark_staged_media(
    work_dir: &Path,
    request: &DownloadRequest,
    completed: &Completed,
) -> Result<(), AppError> {
    let metadata = fs::symlink_metadata(&completed.path).map_err(io_error)?;
    if !metadata.file_type().is_file() {
        return Err(error(
            ErrorCode::PermissionDenied,
            "staged media path is not a file",
        ));
    }
    let saved = StagedMedia {
        url: request.url.clone(),
        title: completed.title.clone(),
        extension: staged_extension(request.format).into(),
        bytes: metadata.len(),
    };
    let temp = work_dir.join(STAGED_MEDIA_TEMP);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(io_error)?;
    serde_json::to_writer(&mut file, &saved).map_err(|cause| io_error(cause.into()))?;
    file.flush().map_err(io_error)?;
    file.sync_all().map_err(io_error)?;
    drop(file);
    fs::rename(temp, work_dir.join(STAGED_MEDIA_FILE)).map_err(io_error)
}

pub fn run_single(
    paths: &EnginePaths,
    supervisor: &Supervisor,
    disk: &mut DownloadPaths,
    app_data: &Path,
    queue_id: &str,
    request: &DownloadRequest,
    cancel: &AtomicBool,
    observe: Arc<dyn Fn(Observation) + Send + Sync>,
    persist: &mut dyn FnMut(&DownloadPaths) -> Result<(), AppError>,
) -> Result<Completed, AppError> {
    run_single_classified(
        paths, supervisor, disk, app_data, queue_id, request, cancel, observe, persist, &mut false,
    )
}

pub(crate) fn run_single_classified(
    paths: &EnginePaths,
    supervisor: &Supervisor,
    disk: &mut DownloadPaths,
    app_data: &Path,
    queue_id: &str,
    request: &DownloadRequest,
    cancel: &AtomicBool,
    observe: Arc<dyn Fn(Observation) + Send + Sync>,
    persist: &mut dyn FnMut(&DownloadPaths) -> Result<(), AppError>,
    broken: &mut bool,
) -> Result<Completed, AppError> {
    run_single_with_cache_classified(
        paths, supervisor, disk, app_data, queue_id, request, None, cancel, observe, persist,
        &mut false, broken,
    )
}

pub fn run_single_with_cache(
    paths: &EnginePaths,
    supervisor: &Supervisor,
    disk: &mut DownloadPaths,
    app_data: &Path,
    queue_id: &str,
    request: &DownloadRequest,
    cached_info: Option<&[u8]>,
    cancel: &AtomicBool,
    observe: Arc<dyn Fn(Observation) + Send + Sync>,
    persist: &mut dyn FnMut(&DownloadPaths) -> Result<(), AppError>,
) -> Result<Completed, AppError> {
    run_single_with_cache_classified(
        paths,
        supervisor,
        disk,
        app_data,
        queue_id,
        request,
        cached_info,
        cancel,
        observe,
        persist,
        &mut false,
        &mut false,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn run_single_with_cache_classified(
    paths: &EnginePaths,
    supervisor: &Supervisor,
    disk: &mut DownloadPaths,
    app_data: &Path,
    queue_id: &str,
    request: &DownloadRequest,
    cached_info: Option<&[u8]>,
    cancel: &AtomicBool,
    observe: Arc<dyn Fn(Observation) + Send + Sync>,
    persist: &mut dyn FnMut(&DownloadPaths) -> Result<(), AppError>,
    cache_invalidated: &mut bool,
    broken: &mut bool,
) -> Result<Completed, AppError> {
    if request.is_playlist {
        return Err(error(
            ErrorCode::Unknown,
            "single worker received playlist request",
        ));
    }
    run_media_classified(
        paths,
        supervisor,
        disk,
        app_data,
        queue_id,
        request,
        None,
        None,
        cached_info,
        cancel,
        observe,
        persist,
        cache_invalidated,
        broken,
        false,
    )
}

/// One resolved entry only. The queue owns iteration and commits its index before moving on.
pub fn run_playlist_entry(
    paths: &EnginePaths,
    supervisor: &Supervisor,
    disk: &mut DownloadPaths,
    app_data: &Path,
    queue_id: &str,
    request: &DownloadRequest,
    entry: &PlaylistEntry,
    index: usize,
    playlist_title: &str,
    cancel: &AtomicBool,
    observe: Arc<dyn Fn(Observation) + Send + Sync>,
    persist: &mut dyn FnMut(&DownloadPaths) -> Result<(), AppError>,
    zip_mode: bool,
) -> Result<Completed, AppError> {
    run_playlist_entry_classified(
        paths,
        supervisor,
        disk,
        app_data,
        queue_id,
        request,
        entry,
        index,
        playlist_title,
        cancel,
        observe,
        persist,
        &mut false,
        zip_mode,
    )
}

pub(crate) fn run_playlist_entry_classified(
    paths: &EnginePaths,
    supervisor: &Supervisor,
    disk: &mut DownloadPaths,
    app_data: &Path,
    queue_id: &str,
    request: &DownloadRequest,
    entry: &PlaylistEntry,
    index: usize,
    playlist_title: &str,
    cancel: &AtomicBool,
    observe: Arc<dyn Fn(Observation) + Send + Sync>,
    persist: &mut dyn FnMut(&DownloadPaths) -> Result<(), AppError>,
    broken: &mut bool,
    zip_mode: bool,
) -> Result<Completed, AppError> {
    if !request.is_playlist || playlist_title.trim().is_empty() {
        return Err(error(ErrorCode::Unknown, "invalid playlist entry request"));
    }
    analysis::PlaylistSnapshot {
        entries: vec![entry.clone()],
        next_index: 0,
    }
    .validate()?;
    let mut entry_request = request.clone();
    entry_request.url = entry.url.clone();
    let root = disk.work_dir.clone();
    disk.work_dir = root.join(format!("entry-{index}"));
    let result = run_media_classified(
        paths,
        supervisor,
        disk,
        app_data,
        queue_id,
        &entry_request,
        Some(playlist_title),
        Some(index),
        None,
        cancel,
        observe,
        persist,
        &mut false,
        broken,
        zip_mode,
    );
    disk.work_dir = root;
    // The durable path always identifies the queue root, including after a
    // failed entry, so Continue can find the same owned entry directory.
    persist(disk)?;
    result
}

fn read_source_info_json(work_dir: &Path, broken: &mut bool) -> Result<Source, AppError> {
    let info_path = work_dir.join("source.info.json");
    let meta = fs::symlink_metadata(&info_path).map_err(|cause| {
        if cause.kind() == io::ErrorKind::NotFound {
            *broken = true;
            error(ErrorCode::Unknown, "download produced no metadata")
        } else {
            io_error(cause)
        }
    })?;
    if !meta.file_type().is_file() || meta.len() > INFO_JSON_LIMIT {
        *broken = true;
        return Err(error(ErrorCode::Unknown, "invalid source metadata file"));
    }
    let bytes = fs::read(&info_path).map_err(io_error)?;
    source_from_json_classified(&bytes, broken)
}

#[allow(clippy::too_many_arguments)]
fn run_media_classified(
    paths: &EnginePaths,
    supervisor: &Supervisor,
    disk: &mut DownloadPaths,
    app_data: &Path,
    queue_id: &str,
    request: &DownloadRequest,
    playlist_title: Option<&str>,
    entry_index: Option<usize>,
    cached_info: Option<&[u8]>,
    cancel: &AtomicBool,
    observe: Arc<dyn Fn(Observation) + Send + Sync>,
    persist: &mut dyn FnMut(&DownloadPaths) -> Result<(), AppError>,
    cache_invalidated: &mut bool,
    broken: &mut bool,
    zip_mode: bool,
) -> Result<Completed, AppError> {
    valid_request(request)?;
    ensure_work_dir(disk, app_data, queue_id, entry_index)?;
    super::ensure_yt_dlp_cache_dir(paths);
    if disk.reserved_path.is_some() {
        disk.clear_reserved().map_err(io_error)?;
        persist(disk)?;
    }
    if zip_mode {
        if let Some(completed) = reusable_staged_media(&disk.work_dir, request)? {
            observe(Observation::Title(completed.title.clone()));
            observe(Observation::PostProcessing);
            return Ok(completed);
        }
        clear_unmarked_media(&disk.work_dir)?;
    }
    let result = (|| {
        let mut resolved: Option<(Source, Option<u32>)> = None;

        if let Some(bytes) = cached_info {
            let mut unused_broken = false;
            if let Ok(source) = source_from_json_classified(bytes, &mut unused_broken) {
                let height = match request.quality {
                    Quality::Video { height } => Some(chosen_height(height, &source.heights)?),
                    _ => None,
                };
                let display_title =
                    crate::format_display_title(Some(&source.artist), &source.title);
                observe(Observation::Title(display_title));
                let cached_path = disk.work_dir.join("cached-info.json");
                if fs::write(&cached_path, bytes).is_ok() {
                    let parser = Arc::new(Mutex::new(Lines {
                        expected_id: Some(source.id.clone()),
                        ..Lines::default()
                    }));
                    let sink: Arc<dyn Fn(&[u8]) + Send + Sync> = {
                        let parser = Arc::clone(&parser);
                        let observe = Arc::clone(&observe);
                        Arc::new(move |chunk| {
                            if let Ok(mut parser) = parser.lock() {
                                parser.feed(chunk, observe.as_ref());
                            }
                        })
                    };
                    let args =
                        download_args(paths, request, &disk.work_dir, height, Some(&cached_path));
                    let run = supervisor.run_observed(
                        &paths.yt_dlp,
                        &args,
                        TIMEOUT,
                        DIAGNOSTIC_LIMIT,
                        cancel,
                        sink,
                    );
                    let _ = fs::remove_file(&cached_path);
                    match run {
                        Ok(output) if output.status.success() => {
                            resolved = Some((source, height));
                        }
                        Ok(output) => {
                            let failure = download_failure(&output.stderr, output.status.code());
                            if cancel.load(Ordering::SeqCst)
                                || matches!(
                                    failure.code,
                                    ErrorCode::DiskFull | ErrorCode::PermissionDenied
                                )
                            {
                                *broken = analysis::nonzero_is_breakage(
                                    output.status.code(),
                                    &output.stderr,
                                );
                                return Err(failure);
                            }
                            *cache_invalidated = true;
                            *broken = false;
                        }
                        Err(cause) => {
                            let failure = run_error(cause);
                            if cancel.load(Ordering::SeqCst)
                                || matches!(
                                    failure.code,
                                    ErrorCode::DiskFull | ErrorCode::PermissionDenied
                                )
                            {
                                *broken = true;
                                return Err(failure);
                            }
                            *cache_invalidated = true;
                            *broken = false;
                        }
                    }
                }
            } else {
                *cache_invalidated = true;
            }
        }

        let spotify_override = if Url::parse(&request.url)
            .is_ok_and(|parsed_url| super::spotify::is_spotify_url(&parsed_url))
        {
            let target =
                super::spotify::resolve_spotify_download(paths, supervisor, &request.url, cancel)?;
            let display_title = crate::format_display_title(Some(&target.artist), &target.title);
            observe(Observation::Title(display_title));
            Some(target)
        } else {
            None
        };
        let effective_request = match &spotify_override {
            Some(target) => {
                let mut cloned = request.clone();
                cloned.url = target.youtube_url.clone();
                cloned
            }
            None => request.clone(),
        };
        let mut spotify_cover: Option<PathBuf> = None;

        let (mut source, height, display_title) = if let Some((source, height)) = resolved {
            let display_title = crate::format_display_title(Some(&source.artist), &source.title);
            (source, height, display_title)
        } else {
            let _ = fs::remove_file(disk.work_dir.join("source.info.json"));
            let make_sink = || {
                let parser = Arc::new(Mutex::new(Lines::default()));
                let observe = Arc::clone(&observe);
                Arc::new(move |chunk: &[u8]| {
                    if let Ok(mut parser) = parser.lock() {
                        parser.feed(chunk, observe.as_ref());
                    }
                }) as Arc<dyn Fn(&[u8]) + Send + Sync>
            };
            let try_skip_js = !*cache_invalidated
                && Url::parse(&effective_request.url)
                    .is_ok_and(|parsed_url| super::analysis::is_youtube_url(&parsed_url));
            let args = download_args_with_options(
                paths,
                &effective_request,
                &disk.work_dir,
                None,
                None,
                None,
                try_skip_js,
            );
            let mut result = supervisor
                .run_observed(
                    &paths.yt_dlp,
                    &args,
                    TIMEOUT,
                    DIAGNOSTIC_LIMIT,
                    cancel,
                    make_sink(),
                )
                .map_err(|error| {
                    *broken = analysis::run_failure_is_breakage(&error);
                    run_error(error)
                })?;
            if try_skip_js
                && !result.status.success()
                && !cancel.load(Ordering::SeqCst)
                && !matches!(
                    download_failure(&result.stderr, result.status.code()).code,
                    ErrorCode::NoInternet
                        | ErrorCode::NotFound
                        | ErrorCode::DiskFull
                        | ErrorCode::PermissionDenied
                )
            {
                let _ = fs::remove_file(disk.work_dir.join("source.info.json"));
                let full_args = download_args_with_options(
                    paths,
                    &effective_request,
                    &disk.work_dir,
                    None,
                    None,
                    None,
                    false,
                );
                result = supervisor
                    .run_observed(
                        &paths.yt_dlp,
                        &full_args,
                        TIMEOUT,
                        DIAGNOSTIC_LIMIT,
                        cancel,
                        make_sink(),
                    )
                    .map_err(|error| {
                        *broken = analysis::run_failure_is_breakage(&error);
                        run_error(error)
                    })?;
            }
            let mut fallback_override: Option<super::site_fallbacks::FallbackTarget> = None;
            if !result.status.success() {
                let fallback_target = if !cancel.load(Ordering::SeqCst) {
                    Url::parse(&effective_request.url)
                        .ok()
                        .and_then(|parsed_url| {
                            super::site_fallbacks::resolve_fallback(&parsed_url, &result.stderr)
                        })
                } else {
                    None
                };
                if let Some(target) = fallback_target {
                    let _ = fs::remove_file(disk.work_dir.join("source.info.json"));
                    let mut fallback_request = effective_request.clone();
                    fallback_request.url = target.url.clone();
                    let retry_args = download_args_with_options(
                        paths,
                        &fallback_request,
                        &disk.work_dir,
                        None,
                        None,
                        target.referer.as_deref(),
                        false,
                    );
                    let retry = supervisor
                        .run_observed(
                            &paths.yt_dlp,
                            &retry_args,
                            TIMEOUT,
                            DIAGNOSTIC_LIMIT,
                            cancel,
                            make_sink(),
                        )
                        .map_err(|error| {
                            *broken = analysis::run_failure_is_breakage(&error);
                            run_error(error)
                        })?;
                    if !retry.status.success() {
                        *broken = analysis::nonzero_is_breakage(retry.status.code(), &retry.stderr);
                        return Err(download_failure(&retry.stderr, retry.status.code()));
                    }
                    fallback_override = Some(target);
                } else {
                    *broken = analysis::nonzero_is_breakage(result.status.code(), &result.stderr);
                    return Err(download_failure(&result.stderr, result.status.code()));
                }
            }
            let mut source = read_source_info_json(&disk.work_dir, broken)?;
            if let Some(target) = fallback_override {
                if let Some(title) = target.title {
                    source.title = title;
                }
                if let Some(author) = target.author {
                    source.artist = author;
                }
            }
            if let Some(sp) = spotify_override {
                source.title = sp.title;
                source.artist = sp.artist;
                source.album = sp.album;
                source.track = None;
                if sp.duration_sec > 0 {
                    source.duration_sec = Some(sp.duration_sec as f64);
                }
                spotify_cover = sp
                    .thumbnail
                    .as_deref()
                    .and_then(|url| super::spotify::download_cover_image(url, &disk.work_dir));
            }
            let height = match request.quality {
                Quality::Video { height: requested } => source
                    .selected_height
                    .or_else(|| chosen_height(requested, &source.heights).ok()),
                _ => None,
            };
            let display_title = crate::format_display_title(Some(&source.artist), &source.title);
            observe(Observation::Title(display_title.clone()));
            (source, height, display_title)
        };
        observe(Observation::PostProcessing);
        let effective_album = playlist_title
            .filter(|title| !title.is_empty())
            .or(source.album.as_deref())
            .unwrap_or("");
        let stage = match (request.format, &request.quality) {
            (Format::Mp3, quality) => {
                let bitrate = match quality {
                    Quality::Audio { bitrate } => *bitrate,
                    Quality::Max => 320,
                    Quality::Min => 128,
                    _ => unreachable!(),
                };
                let input = source_file(&disk.work_dir)?;
                if input
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("mp3"))
                {
                    source.extension = "mp3".into();
                    source.bitrate = Some(inspect_mp3_bitrate(paths, supervisor, &input, cancel)?);
                }
                let output = disk.work_dir.join("ready.mp3");
                let cover = spotify_cover.or_else(|| cover_file(&disk.work_dir));
                let args = mp3_args(
                    &source,
                    &input,
                    cover.as_deref(),
                    &output,
                    bitrate,
                    effective_album,
                );
                let mut result = supervisor
                    .run(&paths.ffmpeg, &args, TIMEOUT, DIAGNOSTIC_LIMIT, cancel)
                    .map_err(run_error)?;
                if !result.status.success() && cover.is_some() && !cancel.load(Ordering::SeqCst) {
                    let _ = fs::remove_file(&output);
                    let retry_args =
                        mp3_args(&source, &input, None, &output, bitrate, effective_album);
                    result = supervisor
                        .run(
                            &paths.ffmpeg,
                            &retry_args,
                            TIMEOUT,
                            DIAGNOSTIC_LIMIT,
                            cancel,
                        )
                        .map_err(run_error)?;
                }
                if !result.status.success() {
                    return Err(download_failure(&result.stderr, result.status.code()));
                }
                if !cancel.load(Ordering::SeqCst)
                    && super::lyrics::is_lyrics_eligible_url(&request.url)
                {
                    if let Some(lyrics) = super::lyrics::fetch_synced_lyrics(
                        &source.artist,
                        &source.title,
                        effective_album,
                        source.duration_sec,
                        source.track.as_deref(),
                        cancel,
                    ) {
                        let _ = super::lyrics::embed_id3v23_lyrics(&output, &lyrics);
                    }
                }
                output
            }
            (Format::Mp4, _) => {
                let candidate_mp4 = disk.work_dir.join("source.mp4");
                let input = if candidate_mp4.is_file() {
                    candidate_mp4
                } else {
                    source_file(&disk.work_dir)?
                };
                let is_mp4_input = input
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("mp4"));
                let cover = if is_mp4_input {
                    cover_file(&disk.work_dir)
                } else {
                    None
                };
                let output = disk.work_dir.join("ready.mp4");
                let album = playlist_title.unwrap_or("");
                let args = mp4_tag_args(&source, &input, cover.as_deref(), &output, album);
                let mut result = supervisor
                    .run(&paths.ffmpeg, &args, TIMEOUT, DIAGNOSTIC_LIMIT, cancel)
                    .map_err(run_error)?;
                if !result.status.success() && cover.is_some() && !cancel.load(Ordering::SeqCst) {
                    let _ = fs::remove_file(&output);
                    let retry_args = mp4_tag_args(&source, &input, None, &output, album);
                    result = supervisor
                        .run(
                            &paths.ffmpeg,
                            &retry_args,
                            TIMEOUT,
                            DIAGNOSTIC_LIMIT,
                            cancel,
                        )
                        .map_err(run_error)?;
                }
                if !result.status.success() && !is_mp4_input && !cancel.load(Ordering::SeqCst) {
                    let _ = fs::remove_file(&output);
                    let transcode_args = mp4_aac_transcode_args(&source, &input, &output, album);
                    result = supervisor
                        .run(
                            &paths.ffmpeg,
                            &transcode_args,
                            TIMEOUT,
                            DIAGNOSTIC_LIMIT,
                            cancel,
                        )
                        .map_err(run_error)?;
                }
                if !result.status.success() {
                    return Err(download_failure(&result.stderr, result.status.code()));
                }
                if !cancel.load(Ordering::SeqCst)
                    && super::lyrics::is_lyrics_eligible_url(&request.url)
                {
                    if let Some(lyrics) = super::lyrics::fetch_synced_lyrics(
                        &source.artist,
                        &source.title,
                        effective_album,
                        source.duration_sec,
                        source.track.as_deref(),
                        cancel,
                    ) {
                        let _ = super::lyrics::embed_id3v23_lyrics(&output, &lyrics);
                    }
                }
                output
            }
        };
        if !stage.is_file() {
            return Err(error(
                ErrorCode::Unknown,
                "download produced no output file",
            ));
        }
        let extension = if request.format == Format::Mp3 {
            "mp3"
        } else {
            "mp4"
        };
        let path = if zip_mode {
            // ZIP owns the finished file in this entry's private work directory.
            // Sync it before the archive writer can commit and delete it.
            OpenOptions::new()
                .write(true)
                .open(&stage)
                .map_err(io_error)?
                .sync_all()
                .map_err(io_error)?;
            stage
        } else {
            finalize(&stage, disk, persist, &source.title, extension)?
        };
        let completed = Completed {
            path,
            title: crate::strip_media_extension(&source.title).to_owned(),
            display_title,
            selected_height: height,
        };
        if zip_mode {
            mark_staged_media(&disk.work_dir, request, &completed)?;
        }
        Ok(completed)
    })();
    if !*broken
        && matches!(
            &result,
            Err(AppError {
                code: ErrorCode::DiskFull | ErrorCode::PermissionDenied,
                ..
            })
        )
    {
        // A failed output cannot be resumed safely; remove only this id's files.
        let _ = disk.clean_owned(app_data);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{ItemStatus, Progress, QueueItem};
    use crate::persistence::Database;

    #[test]
    fn safe_arguments_quality_and_progress() {
        let paths = EnginePaths {
            yt_dlp: "C:/Data/yt-dlp.exe".into(),
            ffmpeg: "C:/Data/ffmpeg.exe".into(),
            quickjs: "C:/Data/qjs.exe".into(),
            #[cfg(target_os = "macos")]
            ffprobe: "C:/Data/ffprobe".into(),
            cache_dir: None,
        };
        let request = DownloadRequest {
            url: "https://example.com/watch?v=1".into(),
            format: Format::Mp4,
            quality: Quality::Video { height: 720 },
            is_playlist: false,
        };
        valid_request(&request).unwrap();
        let source = Source {
            id: "item".into(),
            title: "a".into(),
            artist: "b".into(),
            album: None,
            track: None,
            duration_sec: None,
            extension: "mp4".into(),
            bitrate: None,
            heights: vec![360, 720],
            selected_height: Some(720),
        };
        let args = download_args(
            &paths,
            &request,
            Path::new("C:/Data/partial"),
            Some(720),
            None,
        );
        assert_eq!(args.first().unwrap(), "--ignore-config");
        assert_eq!(args[args.len() - 2], "--");
        assert_eq!(args.last().unwrap(), &OsString::from(&request.url));
        assert!(!args.contains(&OsString::from("--no-cache-dir")));
        let expected_cache = paths.yt_dlp_cache_dir();
        assert!(args.windows(2).any(|pair| pair
            == [
                OsString::from("--cache-dir"),
                expected_cache.as_os_str().into()
            ]));
        assert!(args.contains(&OsString::from("--no-playlist")));
        assert!(args.contains(&OsString::from("Merger+ffmpeg_o:-c:a aac")));
        assert!(args.contains(&OsString::from("VideoConvertor+ffmpeg_o:-vf scale=-2:720")));
        assert!(args.contains(&OsString::from("bv*[height=720]+ba/b[height=720]")));

        let uncached_args =
            download_args(&paths, &request, Path::new("C:/Data/partial"), None, None);
        assert!(uncached_args.contains(&OsString::from("bv*[height<=720]+ba/b[height<=720]")));
        assert!(uncached_args.contains(&OsString::from("--write-info-json")));
        assert!(uncached_args.contains(&OsString::from("--no-simulate")));
        assert!(uncached_args.windows(2).any(|pair| pair
            == [
                OsString::from("--print"),
                OsString::from("before_dl:ZP0|%(id)s|%(title)s")
            ]));
        assert!(!uncached_args.iter().any(|arg| arg
            .to_string_lossy()
            .contains("VideoConvertor+ffmpeg_o:-vf scale")));

        let cached_args = download_args(
            &paths,
            &request,
            Path::new("C:/Data/partial"),
            Some(720),
            Some(Path::new("C:/Data/partial/cached-info.json")),
        );
        assert!(cached_args.windows(2).any(|pair| {
            pair == [
                OsString::from("--load-info-json"),
                OsString::from("C:/Data/partial/cached-info.json"),
            ]
        }));
        assert!(!cached_args.contains(&OsString::from("--")));
        assert!(!cached_args.contains(&OsString::from(&request.url)));
        let tags = mp4_tag_args(
            &source,
            Path::new("C:/Data/partial/source.mp4"),
            None,
            Path::new("C:/Data/partial/ready.mp4"),
            "",
        );
        assert!(tags.windows(2).any(|pair| pair == ["-map", "0"]));
        assert!(tags.windows(2).any(|pair| pair == ["-c", "copy"]));
        assert!(tags.windows(2).any(|pair| pair == ["-metadata", "title=a"]));
        assert!(tags
            .windows(2)
            .any(|pair| pair == ["-metadata", "artist=b"]));
        assert!(tags.windows(2).any(|pair| pair == ["-metadata", "album="]));
        for flag in [
            "--continue",
            "--part",
            "--progress",
            "--embed-metadata",
            "--write-thumbnail",
            "--parse-metadata",
            "--no-overwrites",
        ] {
            assert!(args.contains(&OsString::from(flag)), "missing {flag}");
        }
        assert!(uncached_args.contains(&OsString::from("--progress")));
        assert!(!args.contains(&OsString::from("--convert-thumbnails")));
        assert!(!args.contains(&OsString::from("--embed-thumbnail")));
        assert_eq!(chosen_height(1080, &source.heights).unwrap(), 720);
        assert!(chosen_height(240, &source.heights).is_err());
        let records = Arc::new(Mutex::new(Vec::new()));
        let collected = Arc::clone(&records);
        let mut parser = Lines::default();
        parser.feed(
            b"ZP0|item|Sample Track\nZP2|ThumbnailsConvertor|started\nZP1|wrong|downloading|1|10\nZP1|item|downloading|5|10\nZP1|item|downloading|oops|10\nZP1|item|finished|10|10\nZP2|Metadata|started\n",
            &move |event| collected.lock().unwrap().push(event),
        );
        assert_eq!(
            *records.lock().unwrap(),
            vec![
                Observation::Title("Sample Track".into()),
                Observation::Downloaded {
                    bytes: 5,
                    total: 10,
                    percent: 50.0
                },
                Observation::Downloaded {
                    bytes: 10,
                    total: 10,
                    percent: 100.0
                },
                Observation::PostProcessing
            ]
        );
    }

    #[test]
    fn mp3_copy_and_reencode_are_explicit() {
        let mut source = Source {
            id: "item".into(),
            title: "title".into(),
            artist: "artist".into(),
            album: None,
            track: None,
            duration_sec: None,
            extension: "mp3".into(),
            bitrate: Some(128.0),
            heights: vec![],
            selected_height: None,
        };
        let make = |source: &Source| {
            mp3_args(
                source,
                Path::new("source.mp3"),
                Some(Path::new("missing.jpg")),
                Path::new("ready.mp3"),
                192,
                "",
            )
        };
        assert!(make(&source)
            .windows(2)
            .any(|pair| pair == ["-c:a", "copy"]));
        source.bitrate = Some(256.0);
        assert!(make(&source)
            .windows(2)
            .any(|pair| pair == ["-b:a", "192k"]));
        source.extension = "webm".into();
        source.bitrate = Some(64.0);
        assert!(make(&source)
            .windows(2)
            .any(|pair| pair == ["-c:a", "libmp3lame"]));
        source.artist.clear();
        assert!(!make(&source).contains(&OsString::from("artist=")));
        let download = DownloadRequest {
            url: "https://example.com/audio".into(),
            format: Format::Mp3,
            quality: Quality::Audio { bitrate: 192 },
            is_playlist: false,
        };
        let paths = EnginePaths {
            yt_dlp: "C:/Data/yt-dlp.exe".into(),
            ffmpeg: "C:/Data/ffmpeg.exe".into(),
            quickjs: "C:/Data/qjs.exe".into(),
            #[cfg(target_os = "macos")]
            ffprobe: "C:/Data/ffprobe".into(),
            cache_dir: None,
        };
        let args = download_args(&paths, &download, Path::new("C:/Data/partial"), None, None);
        assert!(args.windows(2).any(|pair| pair == ["-f", "ba/b"]));
        assert!(args.contains(&OsString::from("--no-playlist")));
        assert!(args.contains(&OsString::from("--progress")));
        assert!(args.contains(&OsString::from("--write-thumbnail")));
        assert!(!args.contains(&OsString::from("--convert-thumbnails")));
        assert_eq!(args[args.len() - 2], "--");
        assert_eq!(
            ffmpeg_mp3_bitrate(
                b"Stream #0:0: Audio: mp3 (mp3float), 44100 Hz, stereo, fltp, 128 kb/s\n"
            ),
            Some(128.0)
        );
    }

    #[test]
    fn playlist_profiles_isolate_entry_url_and_set_album() {
        let paths = EnginePaths {
            yt_dlp: "C:/Data/engine/yt-dlp.exe".into(),
            ffmpeg: "C:/Data/engine/ffmpeg.exe".into(),
            quickjs: "C:/Data/engine/qjs.exe".into(),
            #[cfg(target_os = "macos")]
            ffprobe: "C:/Data/engine/ffprobe".into(),
            cache_dir: None,
        };
        let source = Source {
            id: "one".into(),
            title: "Track".into(),
            artist: "Artist".into(),
            album: None,
            track: None,
            duration_sec: None,
            extension: "wav".into(),
            bitrate: None,
            heights: vec![240, 720],
            selected_height: None,
        };
        for (format, quality, expected) in [
            (Format::Mp4, Quality::Max, "bv*+ba/b"),
            (Format::Mp4, Quality::Min, "wv*+ba/w"),
            (Format::Mp3, Quality::Max, "ba/b"),
            (Format::Mp3, Quality::Min, "ba/b"),
        ] {
            let request = DownloadRequest {
                url: "https://example.com/entry/one".into(),
                format,
                quality: quality.clone(),
                is_playlist: true,
            };
            valid_request(&request).unwrap();
            let args = download_args(
                &paths,
                &request,
                Path::new("C:/Data/work/entry-0"),
                None,
                None,
            );
            assert!(args.windows(2).any(|pair| pair == ["-f", expected]));
            assert!(args.contains(&OsString::from("--no-playlist")));
            assert_eq!(args[args.len() - 2], "--");
            assert_eq!(args.last().unwrap(), &OsString::from(&request.url));
            assert!(!args
                .iter()
                .any(|arg| arg.to_string_lossy().contains(".zip")));
            if format == Format::Mp3 {
                let bitrate = if quality == Quality::Max { 320 } else { 128 };
                let tags = mp3_args(
                    &source,
                    Path::new("source.wav"),
                    Some(Path::new("missing.jpg")),
                    Path::new("ready.mp3"),
                    bitrate,
                    "Playlist",
                );
                assert!(tags
                    .windows(2)
                    .any(|pair| pair == ["-metadata", "album=Playlist"]));
                assert!(tags
                    .windows(2)
                    .any(|pair| pair == ["-b:a", format!("{bitrate}k").as_str()]));
            } else {
                let tags = mp4_tag_args(
                    &source,
                    Path::new("source.mp4"),
                    None,
                    Path::new("ready.mp4"),
                    "Playlist",
                );
                assert!(tags
                    .windows(2)
                    .any(|pair| pair == ["-metadata", "album=Playlist"]));
            }
        }
    }

    #[test]
    fn collision_reservation_keeps_prior_file_and_cleans_failed_copy() {
        let id = uuid::Uuid::new_v4().to_string();
        let root = std::env::temp_dir().join(format!("zownload-finalize-{id}"));
        fs::create_dir_all(&root).unwrap();
        let db_path = root.join("state.sqlite3");
        let mut db = Database::open_at(&db_path).unwrap();
        db.insert_queue_item(&QueueItem {
            id: id.clone(),
            request: DownloadRequest {
                url: "https://example.com/a".into(),
                format: Format::Mp3,
                quality: Quality::Audio { bitrate: 128 },
                is_playlist: false,
            },
            title: None,
            thumbnail: None,
            status: ItemStatus::Queued,
            progress: Progress::Single { percent: 0.0 },
            error: None,
        })
        .unwrap();
        let mut disk = DownloadPaths::new(
            &id,
            &root,
            Some(&root.join("chosen")),
            &root.join("Downloads"),
        )
        .unwrap();
        db.put_download_paths(&disk).unwrap();
        fs::create_dir_all(&disk.work_dir).unwrap();
        let stage = disk.work_dir.join("ready.mp3");
        fs::write(&stage, b"new content").unwrap();
        fs::create_dir_all(&disk.output_dir).unwrap();
        fs::write(disk.output_dir.join("song.mp3"), b"old content").unwrap();
        let mut persist = |paths: &DownloadPaths| {
            db.put_download_paths(paths)
                .map_err(|cause| error(ErrorCode::Unknown, cause.to_string()))
        };
        let final_path = finalize(&stage, &mut disk, &mut persist, "song", "mp3").unwrap();
        drop(persist);
        assert_eq!(final_path.file_name().unwrap(), "song (1).mp3");
        assert_eq!(
            fs::read(disk.output_dir.join("song.mp3")).unwrap(),
            b"old content"
        );
        assert_eq!(fs::read(&final_path).unwrap(), b"new content");
        assert!(db
            .get_download_paths(&id)
            .unwrap()
            .unwrap()
            .reserved_path
            .is_none());
        fs::remove_file(&stage).unwrap();
        let mut persist = |paths: &DownloadPaths| {
            db.put_download_paths(paths)
                .map_err(|cause| error(ErrorCode::Unknown, cause.to_string()))
        };
        assert!(finalize(&stage, &mut disk, &mut persist, "song", "mp3").is_err());
        drop(persist);
        assert!(!disk.output_dir.join("song (2).mp3").exists());
        fs::write(&stage, b"again").unwrap();
        let mut writes = 0;
        let mut persist = |paths: &DownloadPaths| {
            writes += 1;
            if writes == 2 {
                Err(error(ErrorCode::Unknown, "simulated final record failure"))
            } else {
                db.put_download_paths(paths)
                    .map_err(|cause| error(ErrorCode::Unknown, cause.to_string()))
            }
        };
        assert!(finalize(&stage, &mut disk, &mut persist, "song", "mp3").is_err());
        drop(persist);
        assert!(!disk.output_dir.join("song (2).mp3").exists());
        assert_eq!(
            db.get_download_paths(&id).unwrap().unwrap().reserved_path,
            Some(disk.output_dir.join("song (2).mp3"))
        );
        drop(db);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn malformed_progress_and_filesystem_errors_are_bounded_and_typed() {
        let records = Arc::new(Mutex::new(Vec::new()));
        let collected = Arc::clone(&records);
        let first = Arc::clone(&records);
        let mut parser = Lines::default();
        parser.feed(&vec![b'x'; MAX_LINE + 100], &move |event| {
            first.lock().unwrap().push(event)
        });
        parser.feed(
            b"\nZP1|item|downloading|20|10\nZP1|item|downloading|10|0\nZP1|item|downloading|1|4\n",
            &move |event| records.lock().unwrap().push(event),
        );
        assert_eq!(collected.lock().unwrap().len(), 1);
        assert_eq!(
            io_error(io::Error::from_raw_os_error(112)).code,
            ErrorCode::DiskFull
        );
        assert_eq!(
            io_error(io::Error::from_raw_os_error(5)).code,
            ErrorCode::PermissionDenied
        );
        assert_eq!(
            download_failure(b"ERROR: No space left on device", Some(1)).code,
            ErrorCode::DiskFull
        );
        assert_eq!(
            download_failure(b"Permission denied", Some(1)).code,
            ErrorCode::PermissionDenied
        );
        let id = uuid::Uuid::new_v4().to_string();
        let app_data = std::env::temp_dir().join(format!("zownload-guard-{id}"));
        let mut paths =
            DownloadPaths::new(&id, &app_data, None, &app_data.join("Downloads")).unwrap();
        paths.work_dir = app_data.join("somewhere-else");
        assert_eq!(
            ensure_work_dir(&paths, &app_data, &id, None)
                .unwrap_err()
                .code,
            ErrorCode::PermissionDenied
        );
    }

    #[test]
    fn zip_staged_media_survives_packaging_restart_without_losing_partial_downloads() {
        let root =
            std::env::temp_dir().join(format!("zownload-staged-restart-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let request = DownloadRequest {
            url: "https://example.com/entry".into(),
            format: Format::Mp4,
            quality: Quality::Max,
            is_playlist: true,
        };
        let ready = root.join("ready.mp4");
        fs::write(&ready, b"completed media").unwrap();
        fs::write(root.join("source.mp4"), b"completed source").unwrap();
        let completed = Completed {
            path: ready.clone(),
            title: "Entry title".into(),
            display_title: "Entry title".into(),
            selected_height: None,
        };
        mark_staged_media(&root, &request, &completed).unwrap();
        let recovered = reusable_staged_media(&root, &request).unwrap().unwrap();
        assert_eq!(recovered.path, ready);
        assert_eq!(recovered.title, "Entry title");
        assert_eq!(
            fs::read(root.join("source.mp4")).unwrap(),
            b"completed source"
        );

        fs::write(root.join(STAGED_MEDIA_FILE), b"incomplete marker").unwrap();
        fs::write(root.join("source.mp4.part"), b"resumable bytes").unwrap();
        assert!(reusable_staged_media(&root, &request).unwrap().is_none());
        clear_unmarked_media(&root).unwrap();
        assert!(!ready.exists());
        assert!(!root.join("source.mp4").exists());
        assert!(!root.join(STAGED_MEDIA_FILE).exists());
        assert_eq!(
            fs::read(root.join("source.mp4.part")).unwrap(),
            b"resumable bytes"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn cached_info_uses_single_load_spawn_and_falls_back_on_403_without_breakage() {
        let root =
            std::env::temp_dir().join(format!("zownload-single-cache-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let app_data = root.join("app-data");
        let stub = root.join("yt-dlp.exe");
        let stub_src = root.join("stub.rs");
        fs::write(
            &stub_src,
            r##"// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta
use std::{env, fs, io::Write, path::PathBuf};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("-nostdin") {
        let input = &args[args.iter().position(|a| a == "-i").unwrap() + 1];
        fs::copy(input, args.last().unwrap()).unwrap();
        return;
    }
    let trace = env::var_os("ZOWNLOAD_CACHE_TEST_TRACE").unwrap();
    let mut log = fs::OpenOptions::new().create(true).append(true).open(trace).unwrap();
    if let Some(pos) = args.iter().position(|a| a == "--load-info-json") {
        writeln!(log, "CACHED|{}", args[pos + 1]).unwrap();
        if env::var_os("ZOWNLOAD_CACHE_TEST_FAIL_403").is_some() {
            eprintln!("ERROR: HTTP Error 403: Forbidden");
            std::process::exit(1);
        }
    } else {
        writeln!(log, "LIVE|{}", args.last().unwrap()).unwrap();
    }
    let out = PathBuf::from(&args[args.iter().position(|a| a == "-o").unwrap() + 1].replace("%(ext)s", "mp4"));
    if args.iter().any(|a| a == "--write-info-json") {
        fs::write(
            out.parent().unwrap().join("source.info.json"),
            r#"{"id":"v1","title":"Cached Video","artist":"Artist","ext":"mp4","height":720,"formats":[{"height":720,"vcodec":"h264"}]}"#,
        )
        .unwrap();
    }
    fs::write(&out, b"fake mp4 payload").unwrap();
    println!("ZP1|v1|downloading|16|16");
    println!("ZP1|v1|finished|16|16");
}
"##,
        )
        .unwrap();
        assert!(std::process::Command::new("rustc")
            .arg(&stub_src)
            .arg("-o")
            .arg(&stub)
            .status()
            .unwrap()
            .success());

        let paths = EnginePaths {
            yt_dlp: stub.clone(),
            ffmpeg: stub,
            quickjs: root.join("qjs.exe"),
            cache_dir: None,
        };
        let supervisor = Supervisor::install().unwrap();
        let cached_json = br#"{"id":"v1","title":"Cached Video","artist":"Artist","ext":"mp4","formats":[{"height":720,"vcodec":"h264"}]}"#;
        let request = DownloadRequest {
            url: "https://example.com/watch?v=v1".into(),
            format: Format::Mp4,
            quality: Quality::Video { height: 720 },
            is_playlist: false,
        };

        let trace = root.join("trace.txt");
        std::env::set_var("ZOWNLOAD_CACHE_TEST_TRACE", &trace);
        std::env::remove_var("ZOWNLOAD_CACHE_TEST_FAIL_403");

        let id1 = uuid::Uuid::new_v4().to_string();
        let mut disk1 = DownloadPaths::new(
            &id1,
            &app_data,
            Some(&root.join("out")),
            &root.join("Downloads"),
        )
        .unwrap();
        let mut broken = false;
        let mut invalidated = false;
        let done1 = run_single_with_cache_classified(
            &paths,
            &supervisor,
            &mut disk1,
            &app_data,
            &id1,
            &request,
            Some(cached_json),
            &AtomicBool::new(false),
            Arc::new(|_| {}),
            &mut |_| Ok(()),
            &mut invalidated,
            &mut broken,
        )
        .unwrap();
        assert!(!broken);
        assert!(!invalidated);
        assert_eq!(done1.selected_height, Some(720));
        let lines1: Vec<String> = fs::read_to_string(&trace)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect();
        assert_eq!(lines1.len(), 1);
        assert!(lines1[0].starts_with("CACHED|"));

        // Cached 403 must invalidate and fall back cleanly to live extraction without tripping broken.
        fs::write(&trace, "").unwrap();
        std::env::set_var("ZOWNLOAD_CACHE_TEST_FAIL_403", "1");
        let id2 = uuid::Uuid::new_v4().to_string();
        let mut disk2 = DownloadPaths::new(
            &id2,
            &app_data,
            Some(&root.join("out")),
            &root.join("Downloads"),
        )
        .unwrap();
        let mut broken2 = false;
        let mut invalidated2 = false;
        let done2 = run_single_with_cache_classified(
            &paths,
            &supervisor,
            &mut disk2,
            &app_data,
            &id2,
            &request,
            Some(cached_json),
            &AtomicBool::new(false),
            Arc::new(|_| {}),
            &mut |_| Ok(()),
            &mut invalidated2,
            &mut broken2,
        )
        .unwrap();
        std::env::remove_var("ZOWNLOAD_CACHE_TEST_FAIL_403");
        std::env::remove_var("ZOWNLOAD_CACHE_TEST_TRACE");
        assert!(!broken2);
        assert!(invalidated2);
        assert_eq!(done2.selected_height, Some(720));
        let lines2: Vec<String> = fs::read_to_string(&trace)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect();
        assert_eq!(lines2.len(), 2);
        assert!(lines2[0].starts_with("CACHED|"));
        assert!(lines2[1].starts_with("LIVE|"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn source_file_and_cover_file_handle_webp_and_other_thumbnails() {
        let root = std::env::temp_dir().join(format!("zownload-cover-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let webm = root.join("source.webm");
        let webp = root.join("source.webp");
        let info = root.join("source.info.json");
        let gif = root.join("source.gif");
        fs::write(&webm, b"audio").unwrap();
        fs::write(&info, b"{}").unwrap();
        fs::write(&gif, b"GIF89a").unwrap();

        assert_eq!(source_file(&root).unwrap(), webm);
        assert_eq!(cover_file(&root), None);

        fs::write(&webp, b"RIFFwebp").unwrap();
        assert_eq!(source_file(&root).unwrap(), webm);
        assert_eq!(cover_file(&root).as_deref(), Some(webp.as_path()));

        let source = Source {
            id: "item".into(),
            title: "title".into(),
            artist: "artist".into(),
            album: None,
            track: None,
            duration_sec: None,
            extension: "webm".into(),
            bitrate: None,
            heights: vec![],
            selected_height: None,
        };
        let with_cover = mp3_args(
            &source,
            &webm,
            Some(&webp),
            &root.join("ready.mp3"),
            320,
            "",
        );
        assert!(with_cover
            .windows(2)
            .any(|pair| pair == [OsStr::new("-i"), webp.as_os_str()]));
        assert!(with_cover
            .windows(2)
            .any(|pair| pair == [OsStr::new("-c:v"), OsStr::new("mjpeg")]));

        let without_cover = mp3_args(&source, &webm, None, &root.join("ready.mp3"), 320, "");
        assert!(!without_cover
            .windows(2)
            .any(|pair| pair == [OsStr::new("-c:v"), OsStr::new("mjpeg")]));

        let jpg = root.join("source.jpg");
        fs::write(&jpg, b"jpeg").unwrap();
        assert_eq!(cover_file(&root).as_deref(), Some(jpg.as_path()));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn source_image_is_ignored_as_media_and_sniffed_as_cover_for_mp4() {
        let root = std::env::temp_dir().join(format!("zownload-imgcover-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let m4a = root.join("source.m4a");
        let image = root.join("source.image");
        fs::write(&m4a, b"audio").unwrap();
        fs::write(&image, [0xFF, 0xD8, 0xFF, 0xFE, 0x00, 0x11]).unwrap();

        assert_eq!(source_file(&root).unwrap(), m4a);
        let cover = cover_file(&root).expect("sniffed cover.jpg");
        assert_eq!(cover, root.join("cover.jpg"));
        assert!(cover.is_file());

        let source = Source {
            id: "tt".into(),
            title: "TikTok Title".into(),
            artist: "Creator".into(),
            album: None,
            track: None,
            duration_sec: None,
            extension: "mp4".into(),
            bitrate: None,
            heights: vec![1024],
            selected_height: Some(1024),
        };
        let args = mp4_tag_args(
            &source,
            &root.join("source.mp4"),
            Some(&cover),
            &root.join("ready.mp4"),
            "",
        );
        assert!(args
            .windows(2)
            .any(|pair| pair == [OsStr::new("-i"), cover.as_os_str()]));
        assert!(args
            .windows(2)
            .any(|pair| pair == [OsStr::new("-c:v:1"), OsStr::new("mjpeg")]));
        assert!(args
            .windows(2)
            .any(|pair| pair == [OsStr::new("-disposition:v:1"), OsStr::new("attached_pic")]));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn multi_stream_progress_weights_known_sizes_without_resetting() {
        let mut parser = Lines::default();
        let events = std::cell::RefCell::new(Vec::new());
        let feed = concat!(
            "ZP0|vid1|Clip\n",
            "ZPF|vid1|137|8000|251|2000\n",
            "ZP1|vid1|downloading|4000|8000|137\n",
            "ZP1|vid1|finished|8000|8000|137\n",
            "[Merger] ignored while second stream remains\n",
            "ZP1|vid1|downloading|0|2000|251\n",
            "ZP1|vid1|downloading|1000|2000|251\n",
            "ZP1|vid1|finished|2000|2000|251\n",
            "ZP2|Merger|finished\n"
        );
        parser.feed(feed.as_bytes(), &|event| events.borrow_mut().push(event));
        let events = events.into_inner();

        let percents: Vec<f64> = events
            .iter()
            .filter_map(|event| match event {
                Observation::Downloaded { percent, .. } => Some(*percent),
                _ => None,
            })
            .collect();
        assert_eq!(percents, vec![40.0, 80.0, 80.0, 90.0, 100.0]);
        assert!(events.windows(2).all(|w| match (&w[0], &w[1]) {
            (
                Observation::Downloaded { percent: a, .. },
                Observation::Downloaded { percent: b, .. },
            ) => b >= a,
            _ => true,
        }));
        let post_count = events
            .iter()
            .filter(|event| matches!(event, Observation::PostProcessing))
            .count();
        assert_eq!(post_count, 1);
    }

    #[test]
    fn multi_stream_unknown_sizes_uses_85_15_weights_and_clamps_wobble() {
        let mut parser = Lines::default();
        let events = std::cell::RefCell::new(Vec::new());
        let feed = concat!(
            "ZPF|vid2|hls-v|0|hls-a|0\n",
            "ZP1|vid2|downloading|500|1000|hls-v\n",
            "ZP1|vid2|downloading|520|2000|hls-v\n",
            "ZP1|vid2|finished|2000|2000|hls-v\n",
            "ZP1|vid2|downloading|100|200|hls-a\n",
            "ZP1|vid2|finished|200|200|hls-a\n"
        );
        parser.feed(feed.as_bytes(), &|event| events.borrow_mut().push(event));
        let events = events.into_inner();

        let percents: Vec<f64> = events
            .iter()
            .filter_map(|event| match event {
                Observation::Downloaded { percent, .. } => Some(*percent),
                _ => None,
            })
            .collect();
        assert_eq!(percents, vec![42.5, 42.5, 85.0, 92.5, 100.0]);
    }

    #[test]
    fn multi_stream_resume_starting_on_second_stream_counts_first_complete() {
        let mut parser = Lines::default();
        let events = std::cell::RefCell::new(Vec::new());
        let feed = concat!(
            "ZPF|vid3|137|6000|251|4000\n",
            "ZP1|vid3|downloading|2000|4000|251\n",
            "ZP1|vid3|finished|4000|4000|251\n"
        );
        parser.feed(feed.as_bytes(), &|event| events.borrow_mut().push(event));
        let events = events.into_inner();

        let downloaded: Vec<(u64, u64, f64)> = events
            .iter()
            .filter_map(|event| match event {
                Observation::Downloaded {
                    bytes,
                    total,
                    percent,
                } => Some((*bytes, *total, *percent)),
                _ => None,
            })
            .collect();
        assert_eq!(downloaded, vec![(8000, 10000, 80.0), (10000, 10000, 100.0)]);
    }

    #[test]
    fn legacy_four_field_zp1_and_cached_args_remain_supported() {
        let mut parser = Lines::default();
        let events = std::cell::RefCell::new(Vec::new());
        parser.feed(
            b"ZP0|v0|Title\nZP1|v0|downloading|50|100\nZP1|v0|downloading|40|100\nZP1|v0|finished|100|100\n",
            &|event| events.borrow_mut().push(event),
        );
        let percents: Vec<f64> = events
            .into_inner()
            .iter()
            .filter_map(|event| match event {
                Observation::Downloaded { percent, .. } => Some(*percent),
                _ => None,
            })
            .collect();
        assert_eq!(percents, vec![50.0, 50.0, 100.0]);

        let paths = EnginePaths {
            yt_dlp: PathBuf::from("yt-dlp"),
            ffmpeg: PathBuf::from("ffmpeg"),
            quickjs: PathBuf::from("qjs"),
            #[cfg(target_os = "macos")]
            ffprobe: PathBuf::from("ffprobe"),
            cache_dir: None,
        };
        let req = DownloadRequest {
            url: "https://example.com/watch?v=1".into(),
            format: Format::Mp4,
            quality: Quality::Max,
            is_playlist: false,
        };
        let cached = download_args_with_options(
            &paths,
            &req,
            Path::new("."),
            None,
            Some(Path::new("cached.info.json")),
            None,
            true,
        );
        assert!(cached.iter().any(|arg| arg == "--no-simulate"));
        assert!(cached.iter().any(|arg| arg == FORMATS_PRINT));
        assert!(!cached.iter().any(|arg| arg == "--extractor-args"));

        let uncached =
            download_args_with_options(&paths, &req, Path::new("."), None, None, None, true);
        assert!(uncached.windows(2).any(|pair| pair
            == [
                OsString::from("--extractor-args"),
                OsString::from("youtube:player_skip=js"),
            ]));
    }

    #[test]
    fn final_stream_finished_emits_single_post_processing_without_zp2() {
        let mut parser = Lines::default();
        let events = std::cell::RefCell::new(Vec::new());
        let feed = concat!(
            "ZPF|vid4|137|7000|251|3000\n",
            "ZP1|vid4|downloading|7000|7000|137\n",
            "ZP1|vid4|finished|7000|7000|137\n",
            "ZP1|vid4|finished|3000|3000|251\n",
            "ZP2|Merger|started\n"
        );
        parser.feed(feed.as_bytes(), &|event| events.borrow_mut().push(event));
        let events = events.into_inner();

        assert_eq!(
            events,
            vec![
                Observation::Downloaded {
                    bytes: 7000,
                    total: 10000,
                    percent: 70.0,
                },
                Observation::Downloaded {
                    bytes: 7000,
                    total: 10000,
                    percent: 70.0,
                },
                Observation::Downloaded {
                    bytes: 10000,
                    total: 10000,
                    percent: 100.0,
                },
                Observation::PostProcessing,
            ]
        );
    }
}
