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
    io::{self, Write},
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
const PROGRESS: &str = "ZP1|%(info.id)s|%(progress.status)s|%(progress.downloaded_bytes|0)d|%(progress.total_bytes,progress.total_bytes_estimate|0)d";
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
        "0".into(),
        "--extractor-retries".into(),
        "0".into(),
    ]
}

#[derive(Deserialize)]
struct RawSource {
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    id: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    title: Option<String>,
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
    let mut args = common(paths);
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
        "-o".into(),
        work_dir.join("source.%(ext)s").as_os_str().into(),
    ]);
    if cached_info_path.is_none() {
        args.extend([
            "--write-info-json".into(),
            "--no-simulate".into(),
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
                "--embed-thumbnail".into(),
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
                "--embed-thumbnail".into(),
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

#[derive(Default)]
struct Lines {
    pending: Vec<u8>,
    discard: bool,
    expected_id: Option<String>,
    media_finished: bool,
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
        // yt-dlp may convert a thumbnail before it starts transferring media.
        // Keep Stop available until the media progress stream has finished.
        if self.media_finished
            && (line.starts_with("ZP2|")
                || line.starts_with("[Merger]")
                || line.starts_with("[VideoConvertor]")
                || line.starts_with("[Metadata]")
                || line.starts_with("[EmbedThumbnail]")
                || line.starts_with("[ExtractAudio]"))
        {
            observe(Observation::PostProcessing);
        }
        let Some(fields) = line.strip_prefix("ZP1|") else {
            return;
        };
        let fields = fields.split('|').collect::<Vec<_>>();
        if fields.len() != 4
            || !matches!(fields[1], "downloading" | "finished")
            || self
                .expected_id
                .as_deref()
                .is_some_and(|id| id != fields[0])
        {
            return;
        }
        let (Ok(bytes), Ok(total)) = (fields[2].parse::<u64>(), fields[3].parse::<u64>()) else {
            return;
        };
        if total == 0 || bytes > total {
            return;
        }
        self.media_finished = fields[1] == "finished";
        observe(Observation::Downloaded {
            bytes,
            total,
            percent: (bytes as f64 / total as f64 * 100.0).min(100.0),
        });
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

const THUMBNAIL_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "avif", "bmp"];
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
    best.map(|(_, path)| path)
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

fn mp4_tag_args(source: &Source, input: &Path, output: &Path, album: &str) -> Vec<OsString> {
    // yt-dlp's selected derivative can carry a different embedded title than
    // the analyzed item. Copy every stream, including the embedded cover, and set
    // the same title and creator used by the Queue and History.
    let mut args: Vec<OsString> = vec![
        "-nostdin".into(),
        "-y".into(),
        "-i".into(),
        input.as_os_str().into(),
        "-map".into(),
        "0".into(),
        "-c".into(),
        "copy".into(),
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

        let (mut source, height, display_title) = if let Some((source, height)) = resolved {
            let display_title = crate::format_display_title(Some(&source.artist), &source.title);
            (source, height, display_title)
        } else {
            let _ = fs::remove_file(disk.work_dir.join("source.info.json"));
            let parser = Arc::new(Mutex::new(Lines::default()));
            let sink: Arc<dyn Fn(&[u8]) + Send + Sync> = {
                let parser = Arc::clone(&parser);
                let observe = Arc::clone(&observe);
                Arc::new(move |chunk| {
                    if let Ok(mut parser) = parser.lock() {
                        parser.feed(chunk, observe.as_ref());
                    }
                })
            };
            let args = download_args(paths, request, &disk.work_dir, None, None);
            let result = supervisor
                .run_observed(
                    &paths.yt_dlp,
                    &args,
                    TIMEOUT,
                    DIAGNOSTIC_LIMIT,
                    cancel,
                    sink,
                )
                .map_err(|error| {
                    *broken = analysis::run_failure_is_breakage(&error);
                    run_error(error)
                })?;
            if !result.status.success() {
                *broken = analysis::nonzero_is_breakage(result.status.code(), &result.stderr);
                return Err(download_failure(&result.stderr, result.status.code()));
            }
            let source = read_source_info_json(&disk.work_dir, broken)?;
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
                let cover = cover_file(&disk.work_dir);
                let args = mp3_args(
                    &source,
                    &input,
                    cover.as_deref(),
                    &output,
                    bitrate,
                    playlist_title.unwrap_or(""),
                );
                let mut result = supervisor
                    .run(&paths.ffmpeg, &args, TIMEOUT, DIAGNOSTIC_LIMIT, cancel)
                    .map_err(run_error)?;
                if !result.status.success() && cover.is_some() && !cancel.load(Ordering::SeqCst) {
                    let _ = fs::remove_file(&output);
                    let retry_args = mp3_args(
                        &source,
                        &input,
                        None,
                        &output,
                        bitrate,
                        playlist_title.unwrap_or(""),
                    );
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
                output
            }
            (Format::Mp4, _) => {
                let input = disk.work_dir.join("source.mp4");
                let output = disk.work_dir.join("ready.mp4");
                let args = mp4_tag_args(&source, &input, &output, playlist_title.unwrap_or(""));
                let result = supervisor
                    .run(&paths.ffmpeg, &args, TIMEOUT, DIAGNOSTIC_LIMIT, cancel)
                    .map_err(run_error)?;
                if !result.status.success() {
                    return Err(download_failure(&result.stderr, result.status.code()));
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
            "--embed-thumbnail",
            "--parse-metadata",
            "--no-overwrites",
        ] {
            assert!(args.contains(&OsString::from(flag)), "missing {flag}");
        }
        assert!(uncached_args.contains(&OsString::from("--progress")));
        assert!(!args.contains(&OsString::from("--convert-thumbnails")));
        assert!(!args.contains(&OsString::from("--write-thumbnail")));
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
        };
        let source = Source {
            id: "one".into(),
            title: "Track".into(),
            artist: "Artist".into(),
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
}
