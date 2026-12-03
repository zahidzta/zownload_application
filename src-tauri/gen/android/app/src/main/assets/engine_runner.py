# SPDX-License-Identifier: GPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 zahidzta

"""Small request runner for the embedded Android yt-dlp package."""

from __future__ import annotations

import base64
import json
import os
import pathlib
import re
import signal
import subprocess
import sys
import threading
import time
import traceback
import urllib.parse
import urllib.request

_YT_WEBP_RE = re.compile(r"^https?://i\.ytimg\.com/vi_webp/([^/]+)/([^/?#]+)\.webp(?:\?.*)?$")
_BITRATE_RE = re.compile(r"Audio:\s*mp3\b.*?(\d+(?:\.\d+)?)\s*kb/s")
_MAX_COVER_BYTES = 10 * 1024 * 1024
_IMPORT_LOCK = threading.Lock()
_IMPORT_STATE: tuple[str, str] | None = None
_INFO_CACHE_LOCK = threading.Lock()
_INFO_CACHE: dict[str, tuple[float, str]] = {}
_INFO_CACHE_TTL_SEC = 480.0
_INFO_CACHE_MAX_ENTRIES = 8


def _remember_info(url: str, downloader: object, info: dict[str, object]) -> None:
    try:
        sanitized = downloader.sanitize_info(info) if hasattr(downloader, "sanitize_info") else info  # type: ignore[attr-defined]
        serialized = json.dumps(sanitized, ensure_ascii=True)
    except Exception:
        return
    now = time.monotonic()
    with _INFO_CACHE_LOCK:
        expired = [k for k, (ts, _) in _INFO_CACHE.items() if now - ts >= _INFO_CACHE_TTL_SEC]
        for key in expired:
            _INFO_CACHE.pop(key, None)
        _INFO_CACHE.pop(url, None)
        while len(_INFO_CACHE) >= _INFO_CACHE_MAX_ENTRIES:
            oldest = next(iter(_INFO_CACHE))
            _INFO_CACHE.pop(oldest, None)
        _INFO_CACHE[url] = (now, serialized)


def _take_cached_info(url: str) -> dict[str, object] | None:
    now = time.monotonic()
    with _INFO_CACHE_LOCK:
        expired = [k for k, (ts, _) in _INFO_CACHE.items() if now - ts >= _INFO_CACHE_TTL_SEC]
        for key in expired:
            _INFO_CACHE.pop(key, None)
        entry = _INFO_CACHE.get(url)
        if entry is None:
            return None
        serialized = entry[1]
    try:
        parsed = json.loads(serialized)
        return parsed if isinstance(parsed, dict) else None
    except Exception:
        return None


def _invalidate_cached_info(url: str) -> None:
    with _INFO_CACHE_LOCK:
        _INFO_CACHE.pop(url, None)


def write_json(path: str, value: object) -> None:
    temporary = path + ".tmp"
    with open(temporary, "w", encoding="utf-8") as output:
        json.dump(value, output, ensure_ascii=True)
        output.flush()
        os.fsync(output.fileno())
    os.replace(temporary, path)


def append_progress(path: str, value: dict[str, object]) -> None:
    with open(path, "a", encoding="utf-8") as output:
        output.write(json.dumps(value, ensure_ascii=True, separators=(",", ":")) + "\n")
        output.flush()


def nonempty_str(value: object) -> str | None:
    if isinstance(value, str):
        stripped = value.strip()
        if stripped:
            return stripped
    return None


def strip_media_extension(text: str) -> str:
    stripped = text.strip()
    lower = stripped.lower()
    if lower.endswith(".mp3") or lower.endswith(".mp4"):
        return stripped[:-4].rstrip()
    return stripped


def clean_author(item: dict[str, object]) -> str:
    for key in ("artist", "creator", "uploader", "channel", "uploader_id", "author"):
        candidate = nonempty_str(item.get(key))
        if candidate:
            if candidate.lower().endswith(" - topic"):
                candidate = candidate[:-8].strip()
            if candidate:
                return candidate
    return ""


def format_display_title(author: str, title: str) -> str:
    clean_title = strip_media_extension(title)
    if not clean_title:
        return ""
    clean_artist = author.strip()
    if clean_artist.lower().endswith(" - topic"):
        clean_artist = clean_artist[:-8].strip()
    if not clean_artist or clean_artist.lower() == "unknown":
        return clean_title
    title_lower = clean_title.lower()
    artist_lower = clean_artist.lower()
    if title_lower == artist_lower:
        return clean_title
    for sep in (" - ", " – ", " — ", ": ", "- ", " –", " —"):
        if title_lower.startswith(artist_lower + sep):
            return clean_title
    if title_lower.startswith(artist_lower) and len(clean_title) > len(clean_artist):
        next_ch = clean_title[len(clean_artist)]
        if next_ch in "-–—:":
            return clean_title
    return f"{clean_artist} - {clean_title}"


def normalize_site(item: dict[str, object], url: str) -> str:
    key = nonempty_str(item.get("extractor_key")) or nonempty_str(item.get("extractor"))
    if key in ("Youtube", "YoutubeTab"):
        return "YouTube"
    if key == "InternetArchive":
        return "Internet Archive"
    if key:
        return key
    host = urllib.parse.urlparse(url).hostname
    return host or "Unknown site"


def _is_http_url(url: str | None) -> bool:
    return bool(url and url.startswith(("http://", "https://")))


def pick_thumbnail(item: dict[str, object]) -> str | None:
    direct = nonempty_str(item.get("thumbnail"))
    if _is_http_url(direct):
        return direct
    thumbnails = item.get("thumbnails")
    if isinstance(thumbnails, list):
        for entry in reversed(thumbnails):
            if isinstance(entry, dict):
                candidate = nonempty_str(entry.get("url"))
                if _is_http_url(candidate):
                    return candidate
    return None


def _url_ext(url: str) -> str:
    path = urllib.parse.urlparse(url).path.lower()
    dot = path.rfind(".")
    return path[dot:] if dot >= 0 else ""


def pick_cover_candidates(info: dict[str, object]) -> list[str]:
    raw_urls: list[str] = []
    thumbnails = info.get("thumbnails")
    if isinstance(thumbnails, list):
        for entry in reversed(thumbnails):
            if isinstance(entry, dict):
                url = nonempty_str(entry.get("url"))
                if _is_http_url(url) and url is not None:
                    raw_urls.append(url)
    direct = nonempty_str(info.get("thumbnail"))
    if _is_http_url(direct) and direct is not None:
        raw_urls.append(direct)

    jpgs: list[str] = []
    synthesized: list[str] = []
    pngs: list[str] = []
    others: list[str] = []

    for url in raw_urls:
        ext = _url_ext(url)
        if ext in (".jpg", ".jpeg"):
            jpgs.append(url)
        else:
            match = _YT_WEBP_RE.match(url)
            if match:
                synthesized.append(f"https://i.ytimg.com/vi/{match.group(1)}/{match.group(2)}.jpg")
            if ext == ".png":
                pngs.append(url)
            elif ext != ".webp":
                others.append(url)

    ordered: list[str] = []
    seen: set[str] = set()
    for url in jpgs + synthesized + pngs + others:
        if url not in seen:
            seen.add(url)
            ordered.append(url)
    return ordered


def _download_bytes(url: str) -> bytes:
    try:
        import requests

        resp = requests.get(url, timeout=15, stream=True)
        resp.raise_for_status()
        chunks: list[bytes] = []
        total = 0
        for chunk in resp.iter_content(chunk_size=16384):
            if not chunk:
                continue
            total += len(chunk)
            if total > _MAX_COVER_BYTES:
                raise ValueError("cover image too large")
            chunks.append(chunk)
        return b"".join(chunks)
    except ImportError:
        req = urllib.request.Request(url, headers={"User-Agent": "Zownload"})
        with urllib.request.urlopen(req, timeout=15) as resp:
            data = resp.read(_MAX_COVER_BYTES + 1)
            if len(data) > _MAX_COVER_BYTES:
                raise ValueError("cover image too large")
            return data


def fetch_cover_image(info: dict[str, object], work_dir: pathlib.Path) -> pathlib.Path | None:
    for url in pick_cover_candidates(info):
        try:
            data = _download_bytes(url)
        except Exception:
            continue
        if data.startswith(b"\xff\xd8\xff"):
            target = work_dir / "cover.jpg"
            target.write_bytes(data)
            return target
        if data.startswith(b"\x89PNG\r\n\x1a\n"):
            target = work_dir / "cover.png"
            target.write_bytes(data)
            return target
    return None


def prepare_imports(request: dict[str, object]) -> None:
    global _IMPORT_STATE
    home_str = str(request["pythonHome"])
    overlay = str(request.get("ytDlpOverlay") or "")
    if overlay and not os.path.isfile(overlay):
        overlay = ""
    desired = (home_str, overlay)
    with _IMPORT_LOCK:
        if _IMPORT_STATE == desired:
            return
        previous = _IMPORT_STATE
        home = pathlib.Path(home_str)
        package_dirs = sorted(home.glob("lib/python*/site-packages"))
        if not package_dirs:
            raise RuntimeError("The embedded Python package directory is missing")
        site_dir = str(package_dirs[0])
        if site_dir not in sys.path:
            sys.path.insert(0, site_dir)
        if previous is not None and previous[1] and previous[1] != overlay:
            while previous[1] in sys.path:
                sys.path.remove(previous[1])
            for name in [key for key in list(sys.modules) if key == "yt_dlp" or key.startswith("yt_dlp.")]:
                sys.modules.pop(name, None)
        if overlay:
            if overlay in sys.path:
                sys.path.remove(overlay)
            sys.path.insert(0, overlay)
        _IMPORT_STATE = desired


def engine_options(request: dict[str, object]) -> dict[str, object]:
    options: dict[str, object] = {
        "quiet": True,
        "no_warnings": False,
        "noplaylist": True,
        "overwrites": False,
        "continuedl": True,
        "part": True,
        "ffmpeg_location": str(request["ffmpegPath"]),
        "js_runtimes": {"quickjs": {"path": str(request["quickJsPath"])}},
    }
    cache_dir = nonempty_str(request.get("cacheDir"))
    if cache_dir:
        os.makedirs(cache_dir, exist_ok=True)
        options["cachedir"] = cache_dir
    return options


def direct_child_pids(parent_pid: int) -> list[int]:
    children: list[int] = []
    try:
        entries = os.listdir("/proc")
    except OSError:
        return children
    for entry in entries:
        if not entry.isdigit():
            continue
        pid = int(entry)
        if pid == parent_pid:
            continue
        try:
            with open(f"/proc/{pid}/stat", "r", encoding="utf-8", errors="ignore") as stat_file:
                stat_text = stat_file.read()
            rparen = stat_text.rfind(")")
            if rparen < 0:
                continue
            fields = stat_text[rparen + 2 :].split()
            if len(fields) >= 2 and int(fields[1]) == parent_pid:
                children.append(pid)
        except (OSError, ValueError):
            continue
    return children


def _pid_matches_scope(pid: int, scope_token: str | None) -> bool:
    if not scope_token:
        return True
    try:
        with open(f"/proc/{pid}/cmdline", "rb") as cmdline_file:
            raw = cmdline_file.read()
        text = raw.replace(b"\x00", b" ").decode("utf-8", errors="replace")
        return scope_token in text
    except OSError:
        return False


def terminate_direct_children(parent_pid: int, scope_token: str | None = None) -> None:
    pids = [pid for pid in direct_child_pids(parent_pid) if _pid_matches_scope(pid, scope_token)]
    for pid in pids:
        try:
            os.kill(pid, signal.SIGTERM)
        except OSError:
            pass
    if not pids:
        return
    deadline = time.monotonic() + 1.0
    while time.monotonic() < deadline:
        remaining = [pid for pid in direct_child_pids(parent_pid) if pid in pids]
        if not remaining:
            return
        time.sleep(0.05)
    for pid in direct_child_pids(parent_pid):
        if pid in pids:
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass


def watch_cancel(
    cancel_path: str,
    stop_event: threading.Event,
    scope_token: str | None = None,
) -> threading.Thread:
    parent_pid = os.getpid()
    if scope_token is None:
        scope_token = str(pathlib.Path(cancel_path).parent)

    def _run() -> None:
        while not stop_event.is_set():
            if os.path.exists(cancel_path):
                terminate_direct_children(parent_pid, scope_token=scope_token)
                return
            stop_event.wait(0.15)

    thread = threading.Thread(target=_run, daemon=True)
    thread.start()
    return thread


def analyze(request: dict[str, object], cancel_path: str) -> dict[str, object]:
    import yt_dlp

    url = str(request["url"])
    options = engine_options(request)
    options["extract_flat"] = "in_playlist"
    options["socket_timeout"] = 15
    options["retries"] = 0
    options["extractor_retries"] = 0
    stop_event = threading.Event()
    watcher = watch_cancel(cancel_path, stop_event)
    try:
        with yt_dlp.YoutubeDL(options) as downloader:
            info = downloader.extract_info(url, download=False)
            if (
                isinstance(info, dict)
                and info.get("_type") not in ("playlist", "multi_video")
                and not isinstance(info.get("entries"), list)
            ):
                _remember_info(url, downloader, info)
    finally:
        stop_event.set()
        watcher.join(1.0)

    if not isinstance(info, dict):
        raise RuntimeError("yt-dlp returned no video information")
    author = clean_author(info)
    thumbnail = pick_thumbnail(info)
    site = normalize_site(info, url)
    title = strip_media_extension(str(info.get("title") or ""))

    if info.get("_type") in ("playlist", "multi_video") or isinstance(info.get("entries"), list):
        entries = [entry for entry in (info.get("entries") or []) if isinstance(entry, dict)]
        if thumbnail is None:
            thumbnail = next((t for entry in entries if (t := pick_thumbnail(entry))), None)
        if not author:
            author = next((a for entry in entries if (a := clean_author(entry))), "")
        entry_urls: list[str] = []
        for entry in entries:
            entry_url = entry.get("webpage_url") or entry.get("original_url") or entry.get("url")
            if not entry_url:
                entry_url = entry.get("id")
            entry_url = str(entry_url or "")
            if not entry_url.startswith(("http://", "https://")):
                extractor = str(entry.get("ie_key") or "").lower()
                if extractor in ("youtube", "youtubeplaylist") and entry_url:
                    entry_url = "https://www.youtube.com/watch?v=" + entry_url
            entry_urls.append(entry_url)
        return {
            "url": url,
            "title": title,
            "author": author,
            "thumbnail": thumbnail,
            "site": site,
            "kind": "playlist",
            "itemCount": int(info.get("playlist_count") or len(entries)),
            "itemTitles": [
                strip_media_extension(str(entry.get("title") or entry.get("id") or ""))
                for entry in entries
            ],
            # Private Rust queue metadata. Rust strips this field before the
            # response crosses the public AnalyzeResult contract.
            "itemUrls": entry_urls,
        }

    heights = sorted({
        int(item["height"])
        for item in info.get("formats", [])
        if isinstance(item, dict)
        and item.get("height")
        and item.get("vcodec") != "none"
    })
    return {
        "url": url,
        "title": title,
        "author": author,
        "thumbnail": thumbnail,
        "site": site,
        "kind": "single",
        "durationSec": max(0, int(info.get("duration") or 0)),
        "videoHeights": heights,
        "audioOutputBitrates": [320, 256, 192, 128],
    }


def format_selector(request: dict[str, object]) -> str:
    format_name = str(request.get("format") or "mp3").lower()
    quality = request.get("quality") or {}
    quality_type = str(quality.get("type") or "max").lower() if isinstance(quality, dict) else "max"
    if format_name == "mp4":
        if quality_type == "video":
            height = max(1, int(quality.get("height") or 1))
            return f"bestvideo[height<={height}]+bestaudio/best[height<={height}]"
        if quality_type == "min":
            return "worstvideo+bestaudio/best"
        return "bestvideo+bestaudio/best"
    return "bestaudio/best"


def probe_mp3_bitrate(ffmpeg_path: str, input_path: pathlib.Path) -> float | None:
    try:
        proc = subprocess.run(
            [ffmpeg_path, "-hide_banner", "-i", str(input_path)],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=60,
        )
    except Exception:
        return None
    for line in proc.stderr.splitlines():
        if "Audio: mp3" in line:
            match = _BITRATE_RE.search(line)
            if match:
                try:
                    return float(match.group(1))
                except ValueError:
                    return None
    return None


def build_mp3_ffmpeg_args(
    ffmpeg_path: str,
    source_path: pathlib.Path,
    cover_path: pathlib.Path | None,
    ready_path: pathlib.Path,
    bitrate: int,
    title: str,
    artist: str,
    album: str,
    copy_audio: bool,
) -> list[str]:
    args: list[str] = [ffmpeg_path, "-nostdin", "-y", "-i", str(source_path)]
    if cover_path is not None and cover_path.is_file():
        args.extend(["-i", str(cover_path)])
    args.extend(["-map", "0:a:0"])
    if cover_path is not None and cover_path.is_file():
        args.extend(["-map", "1:v:0", "-c:v", "mjpeg", "-disposition:v:0", "attached_pic"])
    if copy_audio:
        args.extend(["-c:a", "copy"])
    else:
        args.extend(["-c:a", "libmp3lame", "-b:a", f"{bitrate}k"])
    args.extend(["-id3v2_version", "3", "-metadata", f"title={title}"])
    if artist:
        args.extend(["-metadata", f"artist={artist}"])
    args.extend(["-metadata", f"album={album}", "-f", "mp3", str(ready_path)])
    return args


def _run_cancellable_subprocess(
    args: list[str],
    cancel_path: str | None,
) -> subprocess.CompletedProcess[str]:
    proc = subprocess.Popen(
        args,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    while True:
        try:
            stdout, stderr = proc.communicate(timeout=0.1)
            return subprocess.CompletedProcess(args, proc.returncode, stdout, stderr)
        except subprocess.TimeoutExpired:
            if cancel_path and os.path.exists(cancel_path):
                proc.terminate()
                try:
                    proc.wait(timeout=1.0)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait(timeout=1.0)
                raise RuntimeError("Zownload cancellation requested")


def run_ffmpeg_mp3(
    ffmpeg_path: str,
    source_path: pathlib.Path,
    cover_path: pathlib.Path | None,
    ready_path: pathlib.Path,
    bitrate: int,
    title: str,
    artist: str,
    album: str,
    cancel_path: str | None = None,
) -> None:
    copy_audio = False
    if source_path.suffix.lower() == ".mp3":
        actual = probe_mp3_bitrate(ffmpeg_path, source_path)
        if actual is not None and actual <= float(bitrate):
            copy_audio = True

    args = build_mp3_ffmpeg_args(
        ffmpeg_path, source_path, cover_path, ready_path, bitrate, title, artist, album, copy_audio
    )
    proc = _run_cancellable_subprocess(args, cancel_path)
    if proc.returncode != 0 and cover_path is not None and cover_path.is_file():
        if ready_path.exists():
            ready_path.unlink()
        retry_args = build_mp3_ffmpeg_args(
            ffmpeg_path, source_path, None, ready_path, bitrate, title, artist, album, copy_audio
        )
        proc = _run_cancellable_subprocess(retry_args, cancel_path)
    if proc.returncode != 0:
        detail = (proc.stderr or proc.stdout or f"ffmpeg exited with {proc.returncode}").strip()
        raise RuntimeError(detail[-2000:])


def tag_mp4_best_effort(
    output_path: pathlib.Path,
    title: str,
    artist: str,
    album: str,
    cover_path: pathlib.Path | None,
) -> None:
    try:
        from mutagen.mp4 import MP4, MP4Cover

        audio = MP4(str(output_path))
        tags = audio.tags
        if tags is None:
            audio.add_tags()
            tags = audio.tags
        if tags is None:
            return
        if title:
            tags["\xa9nam"] = [title]
        if artist:
            tags["\xa9ART"] = [artist]
        if album:
            tags["\xa9alb"] = [album]
        if cover_path is not None and cover_path.is_file():
            img_format = (
                MP4Cover.FORMAT_PNG
                if cover_path.suffix.lower() == ".png"
                else MP4Cover.FORMAT_JPEG
            )
            tags["covr"] = [MP4Cover(cover_path.read_bytes(), imageformat=img_format)]
        audio.save()
    except Exception:
        pass


def _resolve_downloaded_path(
    downloader: object,
    info: dict[str, object],
) -> pathlib.Path:
    requested = info.get("requested_downloads")
    if isinstance(requested, list) and requested:
        first = requested[0]
        if isinstance(first, dict):
            fp = nonempty_str(first.get("filepath"))
            if fp and pathlib.Path(fp).is_file():
                return pathlib.Path(fp)
    candidate = nonempty_str(info.get("filepath")) or nonempty_str(info.get("_filename"))
    if candidate and pathlib.Path(candidate).is_file():
        return pathlib.Path(candidate)
    prepared = downloader.prepare_filename(info)  # type: ignore[attr-defined]
    return pathlib.Path(str(prepared))


def download(request: dict[str, object], progress_path: str, cancel_path: str) -> dict[str, object]:
    import yt_dlp

    format_name = str(request.get("format") or "mp3").lower()
    quality = request.get("quality") or {}
    quality_type = str(quality.get("type") or "max").lower() if isinstance(quality, dict) else "max"
    bitrate = int(quality.get("bitrate") or (128 if quality_type == "min" else 320)) if isinstance(quality, dict) else 320
    album = str(request.get("album") or "")
    output_template = str(request["outputTemplate"])
    work_dir = pathlib.Path(output_template).parent

    def event_display_title(event: dict[str, object]) -> str:
        info_dict = event.get("info_dict")
        if not isinstance(info_dict, dict):
            return ""
        raw_title = str(info_dict.get("title") or "")
        if not raw_title.strip():
            return ""
        return format_display_title(clean_author(info_dict), raw_title)

    def progress_hook(event: dict[str, object]) -> None:
        if os.path.exists(cancel_path):
            raise yt_dlp.utils.DownloadError("Zownload cancellation requested")
        total = event.get("total_bytes") or event.get("total_bytes_estimate") or 0
        downloaded = event.get("downloaded_bytes") or 0
        percent = float(downloaded) * 100.0 / float(total) if total else 0.0
        append_progress(progress_path, {
            "status": str(event.get("status") or "downloading"),
            "percent": max(0.0, min(100.0, percent)),
            "downloadedBytes": int(downloaded),
            "totalBytes": int(total),
            "title": event_display_title(event),
        })

    def postprocessor_hook(event: dict[str, object]) -> None:
        if os.path.exists(cancel_path):
            raise yt_dlp.utils.DownloadError("Zownload cancellation requested")
        if str(event.get("status") or "") == "started":
            append_progress(progress_path, {
                "status": "postProcessing",
                "percent": 100.0,
                "downloadedBytes": 0,
                "totalBytes": 0,
                "title": event_display_title(event),
            })

    options = engine_options(request)
    options["format"] = format_selector(request)
    if format_name == "mp4":
        options["merge_output_format"] = "mp4"
    options["outtmpl"] = output_template
    options["progress_hooks"] = [progress_hook]
    options["postprocessor_hooks"] = [postprocessor_hook]

    url = str(request["url"])
    cached_info = _take_cached_info(url)
    stop_event = threading.Event()
    watcher = watch_cancel(cancel_path, stop_event)
    try:
        info: object = None
        source_path: pathlib.Path | None = None
        if cached_info is not None:
            try:
                with yt_dlp.YoutubeDL(options) as downloader:
                    info = downloader.process_ie_result(cached_info, download=True)
                    if isinstance(info, dict):
                        source_path = _resolve_downloaded_path(downloader, info)
            except BaseException as error:
                if os.path.exists(cancel_path) or error_code(error, False) in (
                    "disk_full",
                    "permission_denied",
                ):
                    raise
                _invalidate_cached_info(url)
                info = None
                source_path = None
        if not isinstance(info, dict):
            with yt_dlp.YoutubeDL(options) as downloader:
                info = downloader.extract_info(url, download=True)
                if not isinstance(info, dict):
                    raise RuntimeError("yt-dlp completed without returning an output file")
                source_path = _resolve_downloaded_path(downloader, info)
        if source_path is None or not source_path.is_file():
            raise RuntimeError("yt-dlp reported success but the output file is missing")

        clean_title = strip_media_extension(str(info.get("title") or ""))
        artist = clean_author(info)
        display_title = format_display_title(artist, clean_title) or clean_title
        thumbnail = pick_thumbnail(info)

        append_progress(progress_path, {
            "status": "postProcessing",
            "percent": 100.0,
            "downloadedBytes": 0,
            "totalBytes": 0,
            "title": display_title,
        })

        cover_path = fetch_cover_image(info, work_dir)
        try:
            if format_name == "mp3":
                ready_path = work_dir / "zownload_ready.mp3"
                run_ffmpeg_mp3(
                    str(request["ffmpegPath"]),
                    source_path,
                    cover_path,
                    ready_path,
                    bitrate,
                    clean_title,
                    artist,
                    album,
                    cancel_path=cancel_path,
                )
                if source_path.is_file() and source_path.resolve() != ready_path.resolve():
                    source_path.unlink()
                output = ready_path
            else:
                output = source_path
                tag_mp4_best_effort(output, clean_title, artist, album, cover_path)
        finally:
            if cover_path is not None and cover_path.is_file():
                cover_path.unlink()

        if not output.is_file():
            raise RuntimeError("yt-dlp reported success but the output file is missing")
        return {
            "path": str(output),
            "title": clean_title,
            "author": artist,
            "displayTitle": display_title,
            "thumbnail": thumbnail,
            "bytes": output.stat().st_size,
        }
    finally:
        stop_event.set()
        watcher.join(1.0)


def error_code(error: BaseException, cancelled: bool) -> str:
    if cancelled:
        return "cancelled"
    message = str(error).lower()
    if "unsupported url" in message:
        return "unsupported_site"
    if "private" in message or "login required" in message or "not available in your country" in message:
        return "private_or_restricted"
    if "not found" in message or "404" in message or "no longer available" in message:
        return "not_found"
    if "no space left" in message or "disk full" in message:
        return "disk_full"
    if "permission denied" in message:
        return "permission_denied"
    if "network is unreachable" in message or "name or service not known" in message or "timed out" in message:
        return "no_internet"
    if "invalid url" in message:
        return "invalid_url"
    return "unknown"


def run_request(request_path: str, result_path: str, progress_path: str, cancel_path: str) -> None:
    request = json.loads(pathlib.Path(request_path).read_text(encoding="utf-8"))
    try:
        prepare_imports(request)
        operation = str(request["operation"])
        if operation == "analyze":
            value = analyze(request, cancel_path)
        elif operation == "download":
            value = download(request, progress_path, cancel_path)
        elif operation == "versions":
            import importlib.metadata
            import platform
            import yt_dlp

            value = {
                "python": platform.python_version(),
                "ytDlp": str(yt_dlp.version.__version__),
                "ejs": importlib.metadata.version("yt-dlp-ejs"),
            }
        else:
            raise ValueError("Unknown engine operation")
        write_json(result_path, {"ok": True, "value": value})
    except BaseException as error:
        cancelled = os.path.exists(cancel_path)
        write_json(result_path, {
            "ok": False,
            "error": {
                "code": error_code(error, cancelled),
                "detail": str(error) or error.__class__.__name__,
            },
        })
        if not isinstance(error, Exception):
            traceback.print_exc()


def invoke_encoded(encoded_args: str) -> None:
    args = json.loads(base64.b64decode(encoded_args).decode("utf-8"))
    request_path, result_path, progress_path, cancel_path = (str(item) for item in args[:4])
    try:
        run_request(request_path, result_path, progress_path, cancel_path)
    except BaseException:
        detail = traceback.format_exc()
        try:
            pathlib.Path(result_path).write_text(detail, encoding="utf-8")
        except BaseException:
            pass
        raise


def main() -> None:
    request_path, result_path, progress_path, cancel_path = sys.argv[1:5]
    run_request(request_path, result_path, progress_path, cancel_path)


if __name__ == "__main__":
    main()
