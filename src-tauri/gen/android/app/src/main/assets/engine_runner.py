# SPDX-License-Identifier: GPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 zahidzta

"""Small request runner for the embedded Android yt-dlp package."""

from __future__ import annotations

import base64
import json
import math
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
_VIMEO_ERR_ID_RE = re.compile(r"\[vimeo\]\s*(\d{5,20}):")
_VIMEO_URL_ID_RE = re.compile(r"/(\d{5,20})(?:[/?#]|$)")
_REDDIT_ERR_ID_RE = re.compile(r"\[Reddit\]\s*([A-Za-z0-9]{5,12}):")
_REDDIT_URL_ID_RE = re.compile(r"/comments/([A-Za-z0-9]{5,12})(?:[/?#]|$)")
_VREDDIT_DASH_RE = re.compile(r"https://v\.redd\.it/[^\"'<>\\\s]+DASHPlaylist\.mpd[^\"'<>\\\s]*")
_VREDDIT_HLS_RE = re.compile(r"https://v\.redd\.it/[^\"'<>\\\s]+HLSPlaylist\.m3u8[^\"'<>\\\s]*")
_POSTER_RE = re.compile(r'poster="([^"]+)"')
_MPD_DURATION_RE = re.compile(r'mediaPresentationDuration="([^"]+)"')
_ISO_DURATION_RE = re.compile(r"^PT(?:(\d+(?:\.\d+)?)H)?(?:(\d+(?:\.\d+)?)M)?(?:(\d+(?:\.\d+)?)S)?$")
_CHROME_UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36"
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


def _is_placeholder_thumbnail(url: str) -> bool:
    return "/no_thumbnail.jpg" in url.lower()


def _is_unverified_yt_playlist_maxres(url: str) -> bool:
    parsed = urllib.parse.urlparse(url)
    host = (parsed.hostname or "").lower()
    if not host.endswith("ytimg.com") or parsed.query:
        return False
    path = parsed.path.lower()
    return "/s_p/" in path and path.endswith(("/maxresdefault.jpg", "/maxresdefault.webp"))


def pick_thumbnail(item: dict[str, object]) -> str | None:
    direct = nonempty_str(item.get("thumbnail"))
    thumbnails = item.get("thumbnails")
    if direct and _is_http_url(direct) and not _is_placeholder_thumbnail(direct) and not _is_unverified_yt_playlist_maxres(direct):
        return direct
    if isinstance(thumbnails, list):
        for entry in reversed(thumbnails):
            if isinstance(entry, dict):
                candidate = nonempty_str(entry.get("url"))
                if (
                    candidate
                    and _is_http_url(candidate)
                    and not _is_placeholder_thumbnail(candidate)
                    and not _is_unverified_yt_playlist_maxres(candidate)
                ):
                    return candidate
    if direct and _is_http_url(direct) and not _is_placeholder_thumbnail(direct):
        return direct
    if isinstance(thumbnails, list):
        for entry in reversed(thumbnails):
            if isinstance(entry, dict):
                candidate = nonempty_str(entry.get("url"))
                if candidate and _is_http_url(candidate) and not _is_placeholder_thumbnail(candidate):
                    return candidate
    return None


def _title_from_entry_url(raw_url: str | None) -> str | None:
    if not raw_url:
        return None
    parsed = urllib.parse.urlparse(raw_url)
    if parsed.scheme not in ("http", "https"):
        return None
    segments = [seg for seg in parsed.path.split("/") if seg.strip()]
    if not segments:
        return None
    segment = segments[-1]
    if segment in ("watch", "video", "embed") or segment.isdigit():
        return None
    decoded = urllib.parse.unquote(segment).replace("-", " ").replace("_", " ")
    normalized = " ".join(decoded.split())
    return normalized or None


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


def _fetch_text(url: str, max_bytes: int = 512 * 1024) -> tuple[str, str] | None:
    try:
        import requests

        resp = requests.get(url, headers={"User-Agent": _CHROME_UA}, timeout=15)
        if not resp.ok:
            return None
        return str(resp.url), resp.content[:max_bytes].decode("utf-8", errors="replace")
    except ImportError:
        req = urllib.request.Request(url, headers={"User-Agent": _CHROME_UA})
        try:
            with urllib.request.urlopen(req, timeout=15) as resp:
                data = resp.read(max_bytes)
                return str(resp.geturl()), data.decode("utf-8", errors="replace")
        except Exception:
            return None
    except Exception:
        return None


def _host_matches(url: str, domain: str) -> bool:
    host = (urllib.parse.urlparse(url).hostname or "").lower()
    return host == domain or host.endswith("." + domain)


def _parse_iso8601_duration(value: str) -> float | None:
    match = _ISO_DURATION_RE.match(value.strip())
    if not match or not any(match.groups()):
        return None
    hours = float(match.group(1) or 0.0)
    minutes = float(match.group(2) or 0.0)
    seconds = float(match.group(3) or 0.0)
    total = hours * 3600.0 + minutes * 60.0 + seconds
    return total if total > 0.0 else None


def _resolve_vimeo_embed(url: str, message: str) -> dict[str, object] | None:
    host = (urllib.parse.urlparse(url).hostname or "").lower()
    if host not in ("vimeo.com", "www.vimeo.com"):
        return None
    if "the web client only works when logged-in" not in message.lower():
        return None
    match = _VIMEO_ERR_ID_RE.search(message) or _VIMEO_URL_ID_RE.search(urllib.parse.urlparse(url).path)
    if not match:
        return None
    video_id = match.group(1)
    return {
        "url": f"https://player.vimeo.com/video/{video_id}",
        "referer": "https://vimeo.com/",
        "id": video_id,
        "extractor_key": "Vimeo",
    }


def _extract_reddit_subreddit_from_url(url: str) -> str | None:
    segments = [seg for seg in urllib.parse.urlparse(url).path.split("/") if seg]
    for idx, seg in enumerate(segments):
        if seg == "r" and idx + 1 < len(segments):
            sub = segments[idx + 1]
            if sub and len(sub) <= 64 and all(ch.isalnum() or ch == "_" for ch in sub):
                return sub
    return None


def _resolve_reddit_media(url: str, message: str) -> dict[str, object] | None:
    if not (_host_matches(url, "reddit.com") or _host_matches(url, "redd.it")):
        return None
    lowered = message.lower()
    if "account authentication is required" not in lowered and "http error 403" not in lowered:
        return None
    subreddit = _extract_reddit_subreddit_from_url(url)
    post_id: str | None = None
    err_match = _REDDIT_ERR_ID_RE.search(message)
    if err_match:
        post_id = err_match.group(1)
    else:
        url_match = _REDDIT_URL_ID_RE.search(urllib.parse.urlparse(url).path)
        if url_match:
            post_id = url_match.group(1)
    if post_id is None or subreddit is None:
        resolved = _fetch_text(url, max_bytes=64 * 1024)
        if resolved:
            if post_id is None:
                red_match = _REDDIT_URL_ID_RE.search(urllib.parse.urlparse(resolved[0]).path)
                if red_match:
                    post_id = red_match.group(1)
            if subreddit is None:
                subreddit = _extract_reddit_subreddit_from_url(resolved[0])
    if not post_id:
        return None

    mediaembed = _fetch_text(f"https://www.reddit.com/mediaembed/{post_id}")
    if not mediaembed:
        return None
    media_html = mediaembed[1]
    manifest_match = _VREDDIT_DASH_RE.search(media_html) or _VREDDIT_HLS_RE.search(media_html)
    if not manifest_match:
        return None
    manifest_url = manifest_match.group(0).replace("&amp;", "&")

    oembed_target_url = (
        f"https://www.reddit.com/r/{subreddit}/comments/{post_id}/"
        if subreddit
        else f"https://www.reddit.com/comments/{post_id}/"
    )
    title: str | None = None
    author: str | None = None
    canonical_path: str | None = None
    oembed = _fetch_text(
        f"https://www.reddit.com/oembed?url={oembed_target_url}",
        max_bytes=64 * 1024,
    )
    if oembed:
        try:
            payload = json.loads(oembed[1])
            if isinstance(payload, dict):
                title = nonempty_str(payload.get("title"))
                author = nonempty_str(payload.get("author_name"))
                oembed_html = nonempty_str(payload.get("html")) or ""
                path_match = re.search(
                    rf"https://www\.reddit\.com(/r/[^\"'<>\s]+/comments/{re.escape(post_id)}/[^\"'<>\s]*)",
                    oembed_html,
                )
                if path_match:
                    canonical_path = path_match.group(1)
        except Exception:
            pass

    thumbnail: str | None = None
    if canonical_path:
        embed_url = f"https://embed.reddit.com{canonical_path}"
    elif subreddit:
        embed_url = f"https://embed.reddit.com/r/{subreddit}/comments/{post_id}/"
    else:
        embed_url = f"https://embed.reddit.com/comments/{post_id}/"
    embed_page = _fetch_text(embed_url)
    if embed_page:
        poster_match = _POSTER_RE.search(embed_page[1])
        if poster_match:
            candidate = poster_match.group(1).replace("&amp;", "&").strip()
            if _is_http_url(candidate):
                thumbnail = candidate

    duration: float | None = None
    if "DASHPlaylist.mpd" in manifest_url:
        mpd = _fetch_text(manifest_url, max_bytes=256 * 1024)
        if mpd:
            dur_match = _MPD_DURATION_RE.search(mpd[1])
            if dur_match:
                duration = _parse_iso8601_duration(dur_match.group(1))

    return {
        "url": manifest_url,
        "id": post_id,
        "title": title,
        "author": author,
        "thumbnail": thumbnail,
        "duration": duration,
        "extractor_key": "Reddit",
    }


def _resolve_site_fallback(url: str, message: str) -> dict[str, object] | None:
    return _resolve_vimeo_embed(url, message) or _resolve_reddit_media(url, message)


def _apply_fallback_metadata(info: dict[str, object], target: dict[str, object]) -> None:
    for key, target_key in (
        ("id", "id"),
        ("title", "title"),
        ("uploader", "author"),
        ("thumbnail", "thumbnail"),
        ("duration", "duration"),
        ("extractor_key", "extractor_key"),
    ):
        value = target.get(target_key)
        if value is not None:
            info[key] = value


def _positive_float(value: object) -> float | None:
    if isinstance(value, bool):
        return None
    if isinstance(value, (int, float)):
        num = float(value)
        return num if math.isfinite(num) and num > 0.0 else None
    return None


def _format_bytes(fmt: dict[str, object], duration_sec: int, audio_only: bool) -> int | None:
    for key in ("filesize", "filesize_approx"):
        raw = _positive_float(fmt.get(key))
        if raw is not None:
            return int(round(raw))
    if duration_sec <= 0:
        return None
    kbps = (
        (_positive_float(fmt.get("abr")) or _positive_float(fmt.get("tbr")))
        if audio_only
        else (_positive_float(fmt.get("tbr")) or _positive_float(fmt.get("vbr")))
    )
    if kbps is None:
        return None
    return int(round(kbps * 1000.0 / 8.0 * float(duration_sec)))


def compute_single_estimates(
    formats: list[object],
    duration_sec: int,
    heights: list[int],
    audio_bitrates: list[int],
) -> list[dict[str, object]] | None:
    """Estimate MP3 output and MP4 (muxed or bv*+ba) download sizes in bytes."""
    valid_formats = [
        fmt for fmt in formats
        if isinstance(fmt, dict) and str(fmt.get("ext") or "").lower() != "mhtml"
    ]
    audio_candidates = [
        size
        for fmt in valid_formats
        if fmt.get("vcodec") == "none"
        and fmt.get("acodec") != "none"
        and (size := _format_bytes(fmt, duration_sec, audio_only=True)) is not None
    ]
    best_audio_bytes = max(audio_candidates) if audio_candidates else None

    estimates: list[dict[str, object]] = []
    if duration_sec > 0:
        for bitrate in audio_bitrates:
            estimates.append({
                "format": "mp3",
                "quality": {"type": "audio", "bitrate": int(bitrate)},
                "estimatedBytes": int(bitrate) * 125 * int(duration_sec),
            })
    elif best_audio_bytes is not None:
        for bitrate in audio_bitrates:
            estimates.append({
                "format": "mp3",
                "quality": {"type": "audio", "bitrate": int(bitrate)},
                "estimatedBytes": int(best_audio_bytes),
            })

    for height in heights:
        best_total: int | None = None
        for fmt in valid_formats:
            if fmt.get("vcodec") == "none" or int(fmt.get("height") or 0) != height:
                continue
            video_bytes = _format_bytes(fmt, duration_sec, audio_only=False)
            if video_bytes is None:
                continue
            if fmt.get("acodec") == "none":
                candidate = video_bytes + (best_audio_bytes or 0)
            else:
                candidate = video_bytes
            if best_total is None or candidate > best_total:
                best_total = candidate
        if best_total is not None and best_total > 0:
            estimates.append({
                "format": "mp4",
                "quality": {"type": "video", "height": int(height)},
                "estimatedBytes": int(best_total),
            })
    return estimates or None


def compute_playlist_estimates(
    entries: list[dict[str, object]],
    item_count: int,
    fallback_duration: object,
) -> list[dict[str, object]] | None:
    """Estimate total MP3 and MP4 playlist sizes from entry durations."""
    durations = [d for entry in entries if (d := _positive_float(entry.get("duration"))) is not None]
    total_duration_sec = 0
    if durations and item_count > 0:
        if len(durations) == len(entries) and item_count <= len(entries):
            total_duration_sec = int(round(sum(durations)))
        else:
            avg_duration = sum(durations) / float(len(durations))
            total_duration_sec = int(round(avg_duration * float(item_count)))
    else:
        raw_dur = _positive_float(fallback_duration)
        if raw_dur is not None:
            total_duration_sec = int(round(raw_dur))

    if total_duration_sec <= 0:
        return None
    return [
        {
            "format": "mp3",
            "quality": {"type": "max"},
            "estimatedBytes": total_duration_sec * 40_000,
        },
        {
            "format": "mp3",
            "quality": {"type": "min"},
            "estimatedBytes": total_duration_sec * 16_000,
        },
        {
            "format": "mp4",
            "quality": {"type": "max"},
            "estimatedBytes": total_duration_sec * 312_500,
        },
        {
            "format": "mp4",
            "quality": {"type": "min"},
            "estimatedBytes": total_duration_sec * 31_250,
        },
    ]


def analyze(request: dict[str, object], cancel_path: str) -> dict[str, object]:
    import yt_dlp

    url = str(request["url"])
    is_youtube = _host_matches(url, "youtube.com") or _host_matches(url, "youtu.be")
    options = engine_options(request)
    options["extract_flat"] = "in_playlist"
    options["socket_timeout"] = 15
    options["retries"] = 0
    options["extractor_retries"] = 0
    if is_youtube:
        options["extractor_args"] = {"youtube": {"player_skip": ["js"]}}
    stop_event = threading.Event()
    watcher = watch_cancel(cancel_path, stop_event)
    try:
        try:
            with yt_dlp.YoutubeDL(options) as downloader:
                info = downloader.extract_info(url, download=False)
                is_single_empty = (
                    is_youtube
                    and isinstance(info, dict)
                    and info.get("_type") not in ("playlist", "multi_video")
                    and not isinstance(info.get("entries"), list)
                    and not [fmt for fmt in (info.get("formats") or []) if isinstance(fmt, dict)]
                )
                if is_single_empty and not os.path.exists(cancel_path):
                    raise RuntimeError("youtube player_skip returned no formats")
                if (
                    isinstance(info, dict)
                    and info.get("_type") not in ("playlist", "multi_video")
                    and not isinstance(info.get("entries"), list)
                ):
                    _remember_info(url, downloader, info)
        except Exception as exc:
            if os.path.exists(cancel_path):
                raise
            last_exc: Exception = exc
            if is_youtube:
                full_options = dict(options)
                full_options.pop("extractor_args", None)
                try:
                    with yt_dlp.YoutubeDL(full_options) as downloader:
                        info = downloader.extract_info(url, download=False)
                        if (
                            isinstance(info, dict)
                            and info.get("_type") not in ("playlist", "multi_video")
                            and not isinstance(info.get("entries"), list)
                        ):
                            _remember_info(url, downloader, info)
                except Exception as retry_exc:
                    if os.path.exists(cancel_path):
                        raise
                    last_exc = retry_exc
                    target = _resolve_site_fallback(url, str(last_exc))
                    if target is None:
                        raise
                    retry_options = dict(full_options)
                    if target.get("referer"):
                        retry_options["http_headers"] = {"Referer": str(target["referer"])}
                    with yt_dlp.YoutubeDL(retry_options) as downloader:
                        info = downloader.extract_info(str(target["url"]), download=False)
                        if isinstance(info, dict):
                            _apply_fallback_metadata(info, target)
                            if info.get("_type") not in ("playlist", "multi_video") and not isinstance(info.get("entries"), list):
                                _remember_info(url, downloader, info)
            else:
                target = _resolve_site_fallback(url, str(last_exc))
                if target is None:
                    raise
                retry_options = dict(options)
                if target.get("referer"):
                    retry_options["http_headers"] = {"Referer": str(target["referer"])}
                with yt_dlp.YoutubeDL(retry_options) as downloader:
                    info = downloader.extract_info(str(target["url"]), download=False)
                    if isinstance(info, dict):
                        _apply_fallback_metadata(info, target)
                        if info.get("_type") not in ("playlist", "multi_video") and not isinstance(info.get("entries"), list):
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
        item_count = int(info.get("playlist_count") or len(entries))
        playlist_estimates = compute_playlist_estimates(entries, item_count, info.get("duration"))
        result: dict[str, object] = {
            "url": url,
            "title": title,
            "author": author,
            "thumbnail": thumbnail,
            "site": site,
            "kind": "playlist",
            "itemCount": item_count,
            "itemTitles": [
                strip_media_extension(
                    nonempty_str(entry.get("title"))
                    or _title_from_entry_url(
                        nonempty_str(entry.get("webpage_url"))
                        or nonempty_str(entry.get("original_url"))
                        or nonempty_str(entry.get("url"))
                    )
                    or str(entry.get("id") or "")
                )
                for entry in entries
            ],
            # Private Rust queue metadata. Rust strips this field before the
            # response crosses the public AnalyzeResult contract.
            "itemUrls": entry_urls,
        }
        if playlist_estimates is not None:
            result["estimates"] = playlist_estimates
        return result

    formats = list(info.get("formats") or [])
    heights = sorted({
        int(item["height"])
        for item in formats
        if isinstance(item, dict)
        and item.get("height")
        and item.get("vcodec") != "none"
        and str(item.get("ext") or "").lower() != "mhtml"
    })
    duration_sec = max(0, int(round(float(info.get("duration") or 0))))
    audio_bitrates = [320, 256, 192, 128]
    single_estimates = compute_single_estimates(formats, duration_sec, heights, audio_bitrates)
    single_result: dict[str, object] = {
        "url": url,
        "title": title,
        "author": author,
        "thumbnail": thumbnail,
        "site": site,
        "kind": "single",
        "durationSec": duration_sec,
        "videoHeights": heights,
        "audioOutputBitrates": audio_bitrates,
    }
    if single_estimates is not None:
        single_result["estimates"] = single_estimates
    return single_result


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


class ProgressTracker:
    """Computes continuous monotonic progress across multi-stream yt-dlp downloads."""

    def __init__(self) -> None:
        self.planned_streams: list[dict[str, object]] = []
        self.max_percent: float = 0.0
        self.media_finished: bool = False

    def _sync_planned_streams(self, info_dict: dict[str, object]) -> None:
        requested = info_dict.get("requested_formats")
        if not isinstance(requested, list) or len(requested) < 2:
            return
        streams: list[dict[str, object]] = []
        seen: set[str] = set()
        for fmt in requested:
            if not isinstance(fmt, dict):
                continue
            fmt_id = str(fmt.get("format_id") or "").strip()
            if not fmt_id or fmt_id in seen:
                continue
            seen.add(fmt_id)
            expected = int(fmt.get("filesize") or fmt.get("filesize_approx") or 0)
            streams.append({
                "format_id": fmt_id,
                "expected_bytes": max(0, expected),
                "finished": False,
            })
        if len(streams) < 2:
            return
        existing_ids = [str(s["format_id"]) for s in self.planned_streams]
        new_ids = [str(s["format_id"]) for s in streams]
        if existing_ids != new_ids:
            self.planned_streams = streams

    @staticmethod
    def _stream_weight(count: int, index: int) -> float:
        if count == 2:
            return 0.85 if index == 0 else 0.15
        return 1.0 / float(count)

    def _clamp(self, raw_percent: float) -> float:
        clamped = min(100.0, max(self.max_percent, max(0.0, raw_percent)))
        self.max_percent = clamped
        return clamped

    def update(self, event: dict[str, object]) -> dict[str, object]:
        raw_status = str(event.get("status") or "downloading")
        is_finished = raw_status == "finished"
        total = int(event.get("total_bytes") or event.get("total_bytes_estimate") or 0)
        downloaded = int(event.get("downloaded_bytes") or 0)
        info_dict = event.get("info_dict")
        format_id = ""
        if isinstance(info_dict, dict):
            self._sync_planned_streams(info_dict)
            format_id = str(info_dict.get("format_id") or "").strip()

        if len(self.planned_streams) >= 2 and format_id:
            match_idx = next(
                (i for i, stream in enumerate(self.planned_streams) if stream["format_id"] == format_id),
                None,
            )
            if match_idx is not None:
                for i in range(match_idx):
                    self.planned_streams[i]["finished"] = True
                if is_finished:
                    self.planned_streams[match_idx]["finished"] = True
                active = self.planned_streams[match_idx]
                stream_frac = (
                    1.0
                    if active["finished"]
                    else (min(1.0, max(0.0, float(downloaded) / float(total))) if total > 0 else 0.0)
                )
                all_known = all(int(stream["expected_bytes"]) > 0 for stream in self.planned_streams)
                if all_known:
                    combined_total = sum(int(stream["expected_bytes"]) for stream in self.planned_streams)
                    completed = sum(
                        stream_frac * int(stream["expected_bytes"])
                        if i == match_idx
                        else (int(stream["expected_bytes"]) if stream["finished"] else 0.0)
                        for i, stream in enumerate(self.planned_streams)
                    )
                    out_bytes = min(combined_total, int(round(completed)))
                    out_total = combined_total
                    raw_percent = (completed * 100.0 / float(combined_total)) if combined_total > 0 else 0.0
                else:
                    count = len(self.planned_streams)
                    raw_fraction = sum(
                        self._stream_weight(count, i) * stream_frac
                        if i == match_idx
                        else (self._stream_weight(count, i) if stream["finished"] else 0.0)
                        for i, stream in enumerate(self.planned_streams)
                    )
                    out_bytes = downloaded
                    out_total = total
                    raw_percent = raw_fraction * 100.0
                self.media_finished = all(bool(stream["finished"]) for stream in self.planned_streams)
                status = "finished" if self.media_finished else "downloading"
                return {
                    "status": status,
                    "percent": self._clamp(raw_percent),
                    "downloadedBytes": out_bytes,
                    "totalBytes": out_total,
                }

        raw_percent = (float(downloaded) * 100.0 / float(total)) if total > 0 else (100.0 if is_finished else 0.0)
        if is_finished and len(self.planned_streams) < 2 and total > 0:
            self.media_finished = True
        return {
            "status": raw_status,
            "percent": self._clamp(raw_percent),
            "downloadedBytes": downloaded,
            "totalBytes": total,
        }


def download(request: dict[str, object], progress_path: str, cancel_path: str) -> dict[str, object]:
    import yt_dlp

    format_name = str(request.get("format") or "mp3").lower()
    quality = request.get("quality") or {}
    quality_type = str(quality.get("type") or "max").lower() if isinstance(quality, dict) else "max"
    bitrate = int(quality.get("bitrate") or (128 if quality_type == "min" else 320)) if isinstance(quality, dict) else 320
    album = str(request.get("album") or "")
    output_template = str(request["outputTemplate"])
    work_dir = pathlib.Path(output_template).parent
    tracker = ProgressTracker()
    post_emitted = False

    def event_display_title(event: dict[str, object]) -> str:
        info_dict = event.get("info_dict")
        if not isinstance(info_dict, dict):
            return ""
        raw_title = str(info_dict.get("title") or "")
        if not raw_title.strip():
            return ""
        return format_display_title(clean_author(info_dict), raw_title)

    def progress_hook(event: dict[str, object]) -> None:
        nonlocal post_emitted
        if os.path.exists(cancel_path):
            raise yt_dlp.utils.DownloadError("Zownload cancellation requested")
        title = event_display_title(event)
        progress = tracker.update(event)
        append_progress(progress_path, {
            **progress,
            "title": title,
        })
        if tracker.media_finished and not post_emitted:
            post_emitted = True
            append_progress(progress_path, {
                "status": "postProcessing",
                "percent": 100.0,
                "downloadedBytes": 0,
                "totalBytes": 0,
                "title": title,
            })

    def postprocessor_hook(event: dict[str, object]) -> None:
        nonlocal post_emitted
        if os.path.exists(cancel_path):
            raise yt_dlp.utils.DownloadError("Zownload cancellation requested")
        if tracker.media_finished and not post_emitted and str(event.get("status") or "") == "started":
            post_emitted = True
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
            try:
                with yt_dlp.YoutubeDL(options) as downloader:
                    info = downloader.extract_info(url, download=True)
                    if not isinstance(info, dict):
                        raise RuntimeError("yt-dlp completed without returning an output file")
                    source_path = _resolve_downloaded_path(downloader, info)
            except Exception as exc:
                if os.path.exists(cancel_path) or error_code(exc, False) in (
                    "disk_full",
                    "permission_denied",
                ):
                    raise
                target = _resolve_site_fallback(url, str(exc))
                if target is None:
                    raise
                retry_options = dict(options)
                if target.get("referer"):
                    retry_options["http_headers"] = {"Referer": str(target["referer"])}
                with yt_dlp.YoutubeDL(retry_options) as downloader:
                    info = downloader.extract_info(str(target["url"]), download=True)
                    if not isinstance(info, dict):
                        raise RuntimeError("yt-dlp completed without returning an output file")
                    _apply_fallback_metadata(info, target)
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
    if (
        "private" in message
        or "login required" in message
        or "not available in your country" in message
        or "drm protected" in message
    ):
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
