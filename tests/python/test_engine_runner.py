# SPDX-License-Identifier: GPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 zahidzta

from __future__ import annotations

import base64
import json
import pathlib
import sys
import tempfile
import threading
import types
import unittest
from unittest import mock

ASSETS_DIR = pathlib.Path(__file__).resolve().parents[2] / "src-tauri/gen/android/app/src/main/assets"
sys.path.insert(0, str(ASSETS_DIR))

import engine_runner  # noqa: E402


class EngineRunnerOpt10Tests(unittest.TestCase):
    def setUp(self) -> None:
        self.orig_sys_path = list(sys.path)
        self.orig_sys_argv = list(sys.argv)
        self.orig_import_state = engine_runner._IMPORT_STATE

    def tearDown(self) -> None:
        sys.path[:] = self.orig_sys_path
        sys.argv[:] = self.orig_sys_argv
        engine_runner._IMPORT_STATE = self.orig_import_state
        with engine_runner._INFO_CACHE_LOCK:
            engine_runner._INFO_CACHE.clear()
        for name in [k for k in list(sys.modules) if k == "yt_dlp" or k.startswith("yt_dlp.")]:
            sys.modules.pop(name, None)

    def test_prepare_imports_is_idempotent_and_handles_overlay_switch(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            site_dir = root / "lib/python3.14/site-packages"
            site_dir.mkdir(parents=True)
            overlay_a = root / "overlay-a.zip"
            overlay_b = root / "overlay-b.zip"
            overlay_a.write_bytes(b"a")
            overlay_b.write_bytes(b"b")

            req_a = {"pythonHome": str(root), "ytDlpOverlay": str(overlay_a)}
            engine_runner.prepare_imports(req_a)
            engine_runner.prepare_imports(req_a)
            self.assertEqual(sys.path.count(str(site_dir)), 1)
            self.assertEqual(sys.path.count(str(overlay_a)), 1)

            sys.modules["yt_dlp"] = types.ModuleType("yt_dlp")
            sys.modules["yt_dlp.version"] = types.ModuleType("yt_dlp.version")

            req_b = {"pythonHome": str(root), "ytDlpOverlay": str(overlay_b)}
            engine_runner.prepare_imports(req_b)
            self.assertNotIn(str(overlay_a), sys.path)
            self.assertIn(str(overlay_b), sys.path)
            self.assertNotIn("yt_dlp", sys.modules)
            self.assertNotIn("yt_dlp.version", sys.modules)

    def test_analyze_sets_timeouts_and_cache_dir(self) -> None:
        captured_options: dict[str, object] = {}

        class FakeYDL:
            def __init__(self, options: dict[str, object]) -> None:
                captured_options.update(options)

            def __enter__(self) -> "FakeYDL":
                return self

            def __exit__(self, *_: object) -> None:
                return None

            def extract_info(self, url: str, download: bool = False) -> dict[str, object]:
                self.url = url
                self.download = download
                return {
                    "title": "Sample Video",
                    "uploader": "Channel",
                    "extractor_key": "Youtube",
                    "duration": 42,
                    "formats": [{"height": 720, "vcodec": "avc1"}],
                }

        fake_yt_dlp = types.ModuleType("yt_dlp")
        fake_yt_dlp.YoutubeDL = FakeYDL  # type: ignore[attr-defined]
        sys.modules["yt_dlp"] = fake_yt_dlp

        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            cache_dir = root / "yt-dlp-cache"
            cancel_path = root / "op/cancel"
            cancel_path.parent.mkdir(parents=True)
            res = engine_runner.analyze(
                {
                    "url": "https://www.youtube.com/watch?v=abc123",
                    "ffmpegPath": "/bin/ffmpeg",
                    "quickJsPath": "/bin/qjs",
                    "cacheDir": str(cache_dir),
                },
                str(cancel_path),
            )
            self.assertEqual(res["kind"], "single")
            self.assertEqual(captured_options["socket_timeout"], 15)
            self.assertEqual(captured_options["retries"], 0)
            self.assertEqual(captured_options["extractor_retries"], 0)
            self.assertEqual(captured_options["cachedir"], str(cache_dir))
            self.assertTrue(cache_dir.is_dir())

    def test_invoke_encoded_concurrent_threads_do_not_mutate_sys_argv(self) -> None:
        class FakeYDL:
            def __init__(self, options: dict[str, object]) -> None:
                self.options = options

            def __enter__(self) -> "FakeYDL":
                return self

            def __exit__(self, *_: object) -> None:
                return None

            def extract_info(self, url: str, download: bool = False) -> dict[str, object]:
                return {
                    "title": f"Video for {url}",
                    "uploader": "Author",
                    "extractor_key": "Youtube",
                    "duration": 10,
                    "formats": [{"height": 360, "vcodec": "h264"}],
                }

        fake_yt_dlp = types.ModuleType("yt_dlp")
        fake_yt_dlp.YoutubeDL = FakeYDL  # type: ignore[attr-defined]
        fake_yt_dlp.version = types.SimpleNamespace(__version__="2026.08.19")  # type: ignore[attr-defined]
        sys.modules["yt_dlp"] = fake_yt_dlp

        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            (root / "lib/python3.14/site-packages").mkdir(parents=True)

            results: list[dict[str, object]] = []
            errors: list[BaseException] = []
            lock = threading.Lock()
            barrier = threading.Barrier(2)

            def worker(idx: int) -> None:
                try:
                    op_dir = root / f"op-{idx}"
                    op_dir.mkdir(parents=True)
                    req_path = op_dir / "request.json"
                    res_path = op_dir / "result.json"
                    prog_path = op_dir / "progress.jsonl"
                    cancel_path = op_dir / "cancel"
                    req_path.write_text(
                        json.dumps({
                            "operation": "analyze",
                            "url": f"https://www.youtube.com/watch?v=id{idx}",
                            "pythonHome": str(root),
                            "ffmpegPath": "/bin/ffmpeg",
                            "quickJsPath": "/bin/qjs",
                            "ytDlpOverlay": "",
                        }),
                        encoding="utf-8",
                    )
                    payload = base64.b64encode(
                        json.dumps([
                            str(req_path),
                            str(res_path),
                            str(prog_path),
                            str(cancel_path),
                        ]).encode("utf-8")
                    ).decode("ascii")
                    barrier.wait(timeout=5)
                    engine_runner.invoke_encoded(payload)
                    parsed = json.loads(res_path.read_text(encoding="utf-8"))
                    with lock:
                        results.append(parsed)
                except BaseException as exc:
                    with lock:
                        errors.append(exc)

            threads = [threading.Thread(target=worker, args=(i,)) for i in range(2)]
            for t in threads:
                t.start()
            for t in threads:
                t.join(timeout=10)

            self.assertEqual(errors, [])
            self.assertEqual(len(results), 2)
            self.assertTrue(all(item.get("ok") for item in results))
            self.assertEqual(sys.argv, self.orig_sys_argv)

    def test_scoped_cancellation_only_matches_target_operation_children(self) -> None:
        killed: list[tuple[int, int]] = []
        cmdlines = {
            101: b"ffmpeg\x00-i\x00/data/cache/zownload-engine/op-1/source.mp4\x00",
            202: b"qjs\x00/data/cache/zownload-engine/op-2/solver.js\x00",
        }

        def fake_open(path: str, mode: str = "r", *args: object, **kwargs: object) -> object:
            for pid, raw in cmdlines.items():
                if path == f"/proc/{pid}/cmdline":
                    return mock.mock_open(read_data=raw)()
            raise OSError("missing")

        with mock.patch.object(engine_runner, "direct_child_pids", side_effect=[[101, 202], []]), \
             mock.patch("builtins.open", side_effect=fake_open), \
             mock.patch.object(engine_runner.os, "kill", side_effect=lambda pid, sig: killed.append((pid, sig))):
            engine_runner.terminate_direct_children(
                999,
                scope_token="/data/cache/zownload-engine/op-1",
            )

        self.assertEqual([pid for pid, _ in killed], [101])

    def test_info_cache_hit_expiry_and_403_fallback(self) -> None:
        calls: list[str] = []
        fail_process_ie = False

        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            work = root / "work"
            work.mkdir()
            media = work / "cached.mp4"

            class FakeYDL:
                def __init__(self, options: dict[str, object]) -> None:
                    self.options = options

                def __enter__(self) -> "FakeYDL":
                    return self

                def __exit__(self, *_: object) -> None:
                    return None

                def sanitize_info(self, info: dict[str, object]) -> dict[str, object]:
                    return dict(info)

                def extract_info(self, url: str, download: bool = False) -> dict[str, object]:
                    calls.append(f"extract:{download}:{url}")
                    if download:
                        media.write_bytes(b"fresh-media")
                    return {
                        "id": "vid1",
                        "title": "Cached Song",
                        "uploader": "Artist",
                        "extractor_key": "Youtube",
                        "duration": 15,
                        "formats": [{"height": 720, "vcodec": "avc1"}],
                        "filepath": str(media) if download else None,
                    }

                def process_ie_result(
                    self, info_dict: dict[str, object], download: bool = True
                ) -> dict[str, object]:
                    calls.append(f"process:{download}:{info_dict.get('id')}")
                    if fail_process_ie:
                        raise RuntimeError("HTTP Error 403: Forbidden")
                    media.write_bytes(b"cached-media")
                    return {**info_dict, "filepath": str(media)}

            fake_yt_dlp = types.ModuleType("yt_dlp")
            fake_yt_dlp.YoutubeDL = FakeYDL  # type: ignore[attr-defined]
            fake_yt_dlp.utils = types.SimpleNamespace(DownloadError=RuntimeError)  # type: ignore[attr-defined]
            sys.modules["yt_dlp"] = fake_yt_dlp

            url = "https://www.youtube.com/watch?v=vid1"
            cancel_path = str(work / "cancel")
            progress_path = str(work / "progress.jsonl")
            base_req = {
                "url": url,
                "format": "mp4",
                "quality": {"type": "video", "height": 720},
                "outputTemplate": str(work / "%(title)s.%(ext)s"),
                "ffmpegPath": "/bin/ffmpeg",
                "quickJsPath": "/bin/qjs",
            }

            engine_runner.analyze(base_req, cancel_path)
            res_hit = engine_runner.download(base_req, progress_path, cancel_path)
            self.assertEqual(res_hit["bytes"], len(b"cached-media"))
            self.assertEqual(calls, [f"extract:False:{url}", "process:True:vid1"])

            # 403 on cached process_ie_result must invalidate cache and fall back cleanly.
            calls.clear()
            media.unlink()
            fail_process_ie = True
            res_fallback = engine_runner.download(base_req, progress_path, cancel_path)
            self.assertEqual(res_fallback["bytes"], len(b"fresh-media"))
            self.assertEqual(calls, ["process:True:vid1", f"extract:True:{url}"])
            self.assertIsNone(engine_runner._take_cached_info(url))

            # Expired cache entry must miss and extract directly.
            calls.clear()
            fail_process_ie = False
            media.unlink()
            with engine_runner._INFO_CACHE_LOCK:
                engine_runner._INFO_CACHE[url] = (
                    engine_runner.time.monotonic() - engine_runner._INFO_CACHE_TTL_SEC - 10.0,
                    json.dumps({"id": "vid1", "title": "Expired"}),
                )
            res_expired = engine_runner.download(base_req, progress_path, cancel_path)
            self.assertEqual(res_expired["bytes"], len(b"fresh-media"))
            self.assertEqual(calls, [f"extract:True:{url}"])

    def test_youtube_playlist_thumbnail_skips_unverified_s_p_maxres(self) -> None:
        info = {
            "thumbnails": [
                {"url": "https://i9.ytimg.com/s_p/OLAK5uy_abc/mqdefault.jpg?sqp=1&rs=1"},
                {"url": "https://i9.ytimg.com/s_p/OLAK5uy_abc/sddefault.jpg?sqp=1&rs=1"},
                {"url": "https://i9.ytimg.com/s_p/OLAK5uy_abc/maxresdefault.jpg"},
                {"url": "https://i.ytimg.com/vi/xyz/no_thumbnail.jpg"},
            ]
        }
        self.assertEqual(
            engine_runner.pick_thumbnail(info),
            "https://i9.ytimg.com/s_p/OLAK5uy_abc/sddefault.jpg?sqp=1&rs=1",
        )

    def test_drm_error_maps_to_private_or_restricted(self) -> None:
        self.assertEqual(
            engine_runner.error_code(RuntimeError("ERROR: [soundcloud] 1: This video is DRM protected"), False),
            "private_or_restricted",
        )

    def test_vimeo_and_reddit_fallbacks(self) -> None:
        vimeo_target = engine_runner._resolve_site_fallback(
            "https://vimeo.com/freewill/jazzinfernal?share=copy",
            "ERROR: [vimeo] 1246752032: The web client only works when logged-in.",
        )
        self.assertIsNotNone(vimeo_target)
        assert vimeo_target is not None
        self.assertEqual(vimeo_target["url"], "https://player.vimeo.com/video/1246752032")
        self.assertEqual(vimeo_target["referer"], "https://vimeo.com/")

        responses = {
            "https://www.reddit.com/mediaembed/1wey3kx": (
                "https://www.reddit.com/mediaembed/1wey3kx",
                '<source src="https://v.redd.it/zm3d8lt9w7ph1/DASHPlaylist.mpd?a=1&amp;v=1">',
            ),
            "https://www.reddit.com/oembed?url=https://www.reddit.com/r/WhoFeedsWhoHere/comments/1wey3kx/": (
                "https://www.reddit.com/oembed",
                json.dumps({
                    "title": "Some pretty decent beatboxing",
                    "author_name": "Right_in_the_Crux",
                    "html": '<a href="https://www.reddit.com/r/WhoFeedsWhoHere/comments/1wey3kx/some_pretty_decent_beatboxing/">post</a>',
                }),
            ),
            "https://embed.reddit.com/r/WhoFeedsWhoHere/comments/1wey3kx/some_pretty_decent_beatboxing/": (
                "https://embed.reddit.com/r/WhoFeedsWhoHere/comments/1wey3kx/some_pretty_decent_beatboxing/",
                '<shreddit-player poster="https://external-preview.redd.it/thumb.jpg?auto=webp&amp;s=1"></shreddit-player>',
            ),
            "https://v.redd.it/zm3d8lt9w7ph1/DASHPlaylist.mpd?a=1&v=1": (
                "https://v.redd.it/zm3d8lt9w7ph1/DASHPlaylist.mpd?a=1&v=1",
                '<MPD mediaPresentationDuration="PT32S"></MPD>',
            ),
        }

        with mock.patch.object(
            engine_runner,
            "_fetch_text",
            side_effect=lambda u, max_bytes=512 * 1024: responses.get(u),
        ):
            reddit_target = engine_runner._resolve_site_fallback(
                "https://www.reddit.com/r/WhoFeedsWhoHere/s/FbdVxfrhpm",
                "ERROR: [Reddit] 1wey3kx: Account authentication is required.",
            )
        self.assertIsNotNone(reddit_target)
        assert reddit_target is not None
        self.assertEqual(reddit_target["url"], "https://v.redd.it/zm3d8lt9w7ph1/DASHPlaylist.mpd?a=1&v=1")
        self.assertEqual(reddit_target["title"], "Some pretty decent beatboxing")
        self.assertEqual(reddit_target["author"], "Right_in_the_Crux")
        self.assertEqual(reddit_target["thumbnail"], "https://external-preview.redd.it/thumb.jpg?auto=webp&s=1")
        self.assertEqual(reddit_target["duration"], 32.0)

    def test_progress_tracker_is_continuous_across_two_streams_and_wobble(self) -> None:
        tracker = engine_runner.ProgressTracker()
        requested = [
            {"format_id": "137", "filesize": 8000},
            {"format_id": "251", "filesize": 2000},
        ]
        events = [
            {
                "status": "downloading",
                "downloaded_bytes": 4000,
                "total_bytes": 8000,
                "info_dict": {"format_id": "137", "requested_formats": requested},
            },
            {
                "status": "finished",
                "downloaded_bytes": 8000,
                "total_bytes": 8000,
                "info_dict": {"format_id": "137", "requested_formats": requested},
            },
            {
                "status": "downloading",
                "downloaded_bytes": 0,
                "total_bytes": 2000,
                "info_dict": {"format_id": "251", "requested_formats": requested},
            },
            {
                "status": "downloading",
                "downloaded_bytes": 1000,
                "total_bytes": 2000,
                "info_dict": {"format_id": "251", "requested_formats": requested},
            },
            {
                "status": "finished",
                "downloaded_bytes": 2000,
                "total_bytes": 2000,
                "info_dict": {"format_id": "251", "requested_formats": requested},
            },
        ]
        results = [tracker.update(event) for event in events]
        self.assertEqual([round(r["percent"], 2) for r in results], [40.0, 80.0, 80.0, 90.0, 100.0])
        self.assertFalse(results[1]["status"] == "finished")
        self.assertEqual(results[-1]["status"], "finished")
        self.assertTrue(tracker.media_finished)

        hls_tracker = engine_runner.ProgressTracker()
        hls_requested = [{"format_id": "hls-v"}, {"format_id": "hls-a"}]
        hls_updates = [
            hls_tracker.update({
                "status": "downloading",
                "downloaded_bytes": 500,
                "total_bytes_estimate": 1000,
                "info_dict": {"format_id": "hls-v", "requested_formats": hls_requested},
            }),
            hls_tracker.update({
                "status": "downloading",
                "downloaded_bytes": 520,
                "total_bytes_estimate": 2000,
                "info_dict": {"format_id": "hls-v", "requested_formats": hls_requested},
            }),
            hls_tracker.update({
                "status": "finished",
                "downloaded_bytes": 2000,
                "total_bytes": 2000,
                "info_dict": {"format_id": "hls-v", "requested_formats": hls_requested},
            }),
            hls_tracker.update({
                "status": "finished",
                "downloaded_bytes": 500,
                "total_bytes": 500,
                "info_dict": {"format_id": "hls-a", "requested_formats": hls_requested},
            }),
        ]
        self.assertEqual(
            [round(item["percent"], 2) for item in hls_updates],
            [42.5, 42.5, 85.0, 100.0],
        )

    def test_single_and_playlist_size_estimates(self) -> None:
        formats = [
            {"height": 720, "vcodec": "avc1", "acodec": "none", "filesize": 6_000_000},
            {"height": 360, "vcodec": "avc1", "acodec": "mp4a", "filesize": 3_000_000},
            {"vcodec": "none", "acodec": "mp4a", "filesize": 1_000_000},
            {"height": 480, "vcodec": "avc1", "acodec": "none", "tbr": 800.0},
        ]
        single = engine_runner.compute_single_estimates(
            formats,
            duration_sec=100,
            heights=[720, 480, 360],
            audio_bitrates=[320, 128],
        )
        self.assertEqual(
            single,
            [
                {"format": "mp3", "quality": {"type": "audio", "bitrate": 320}, "estimatedBytes": 4_000_000},
                {"format": "mp3", "quality": {"type": "audio", "bitrate": 128}, "estimatedBytes": 1_600_000},
                {"format": "mp4", "quality": {"type": "video", "height": 720}, "estimatedBytes": 7_000_000},
                {"format": "mp4", "quality": {"type": "video", "height": 480}, "estimatedBytes": 11_000_000},
                {"format": "mp4", "quality": {"type": "video", "height": 360}, "estimatedBytes": 3_000_000},
            ],
        )

        playlist = engine_runner.compute_playlist_estimates(
            [{"duration": 100.0}, {"duration": 200.0}],
            item_count=3,
            fallback_duration=None,
        )
        self.assertEqual(
            playlist,
            [
                {"format": "mp3", "quality": {"type": "max"}, "estimatedBytes": 450 * 40_000},
                {"format": "mp3", "quality": {"type": "min"}, "estimatedBytes": 450 * 16_000},
                {"format": "mp4", "quality": {"type": "max"}, "estimatedBytes": 450 * 312_500},
                {"format": "mp4", "quality": {"type": "min"}, "estimatedBytes": 450 * 31_250},
            ],
        )
        self.assertIsNone(engine_runner.compute_playlist_estimates([{"title": "No dur"}], 1, None))

    def test_youtube_analyze_sets_player_skip_js_while_other_sites_do_not(self) -> None:
        seen_options: list[dict[str, object]] = []

        class FakeYDL:
            def __init__(self, opts: dict[str, object]) -> None:
                seen_options.append(dict(opts))
                self.cache = None

            def __enter__(self) -> "FakeYDL":
                return self

            def __exit__(self, *args: object) -> None:
                pass

            def extract_info(self, url: str, download: bool = False) -> dict[str, object]:
                return {
                    "id": "x",
                    "title": "Sample",
                    "uploader": "Artist",
                    "duration": 10,
                    "extractor_key": "Youtube" if "youtu" in url else "Generic",
                    "formats": [{"height": 360, "vcodec": "avc1", "acodec": "mp4a", "filesize": 1000}],
                }

        fake_yt_dlp = mock.MagicMock()
        fake_yt_dlp.YoutubeDL = FakeYDL
        req_base = {"ffmpegPath": "ffmpeg", "quickJsPath": "qjs"}

        with (
            mock.patch.dict(sys.modules, {"yt_dlp": fake_yt_dlp}),
            mock.patch.object(engine_runner, "watch_cancel") as watch,
        ):
            watch.return_value = mock.MagicMock()
            engine_runner.analyze({**req_base, "url": "https://www.youtube.com/watch?v=uW13KuRrg1g"}, "cancel")
            engine_runner.analyze({**req_base, "url": "https://vimeo.com/12345"}, "cancel")

        self.assertEqual(seen_options[0].get("extractor_args"), {"youtube": {"player_skip": ["js"]}})
        self.assertNotIn("extractor_args", seen_options[1])

    def test_spotify_url_parsing(self) -> None:
        self.assertEqual(
            engine_runner._parse_spotify_path("https://open.spotify.com/track/4cOdK2wGLETKBW3PvgPWqT?si=abc"),
            ("track", "4cOdK2wGLETKBW3PvgPWqT"),
        )
        self.assertEqual(
            engine_runner._parse_spotify_path("https://open.spotify.com/intl-es/album/4aawyAB9vmqN3uQ7FjRGTy"),
            ("album", "4aawyAB9vmqN3uQ7FjRGTy"),
        )
        self.assertEqual(
            engine_runner._parse_spotify_path("https://open.spotify.com/embed/playlist/37i9dQZF1DX4o1oenSJRJd"),
            ("playlist", "37i9dQZF1DX4o1oenSJRJd"),
        )
        with self.assertRaises(ValueError) as ctx:
            engine_runner._parse_spotify_path("https://open.spotify.com/artist/0gxyHStUsqpMadRV0Di1Qt")
        self.assertEqual(engine_runner.error_code(ctx.exception, False), "unsupported_site")

    def test_spotify_playlist_pathfinder_pagination_and_fallback(self) -> None:
        embed_tracks = [
            {
                "uri": f"spotify:track:trackid{i:010d}",
                "title": f"Song {i}",
                "subtitle": "Artist\u00a0One",
                "duration": 200000,
            }
            for i in range(100)
        ]
        entity = {
            "type": "playlist",
            "title": "Big Playlist",
            "subtitle": "Curator",
            "coverArt": {"sources": [{"width": 640, "url": "https://i.scdn.co/pl640"}]},
            "trackList": embed_tracks,
        }

        def make_page(offset: int, count: int) -> dict[str, object]:
            return {
                "data": {
                    "playlistV2": {
                        "content": {
                            "totalCount": 150,
                            "items": [
                                {
                                    "itemV2": {
                                        "data": {
                                            "__typename": "Track",
                                            "uri": f"spotify:track:pftrack{offset + j:010d}",
                                            "name": f"Track {offset + j}",
                                            "artists": {"items": [{"profile": {"name": "Band"}}]},
                                            "trackDuration": {"totalMilliseconds": 200000},
                                            "albumOfTrack": {
                                                "name": "Album X",
                                                "coverArt": {"sources": [{"width": 640, "url": "https://i.scdn.co/alb640"}]},
                                            },
                                        }
                                    }
                                }
                                for j in range(count)
                            ],
                        }
                    }
                }
            }

        with (
            mock.patch.object(engine_runner, "_fetch_spotify_embed", return_value=(entity, "tok")),
            mock.patch.object(
                engine_runner,
                "_spotify_post_pathfinder",
                side_effect=[make_page(0, 100), make_page(100, 50)],
            ),
        ):
            res = engine_runner.analyze({"url": "https://open.spotify.com/playlist/37i9dQZF1DX4o1oenSJRJd"}, "cancel")

        self.assertEqual(res["kind"], "playlist")
        self.assertEqual(res["site"], "Spotify")
        self.assertIs(res["audioOnly"], True)
        self.assertEqual(res["itemCount"], 150)
        self.assertTrue(all(u.startswith("https://open.spotify.com/track/") for u in res["itemUrls"]))
        self.assertEqual(len(res["estimates"]), 2)
        self.assertTrue(all(e["format"] == "mp3" for e in res["estimates"]))

        # Fallback to embed 100 tracks when Pathfinder fails
        with (
            mock.patch.object(engine_runner, "_fetch_spotify_embed", return_value=(entity, "tok")),
            mock.patch.object(engine_runner, "_spotify_post_pathfinder", return_value=None),
        ):
            fallback = engine_runner.analyze({"url": "https://open.spotify.com/playlist/37i9dQZF1DX4o1oenSJRJd"}, "cancel")
        self.assertEqual(fallback["itemCount"], 100)
        self.assertEqual(fallback["itemTitles"][0], "Artist One - Song 0")

    def test_spotify_pick_best_youtube_match(self) -> None:
        track = {"title": "Clint Eastwood", "artist": "Gorillaz", "durationSec": 341}
        candidates = [
            {"id": "short_mv", "title": "Gorillaz - Clint Eastwood (Official Video)", "channel": "Gorillaz", "duration": 267},
            {"id": "live_v", "title": "Gorillaz - Clint Eastwood (Live)", "channel": "Gorillaz", "duration": 341},
            {"id": "topic_ok", "title": "Clint Eastwood", "channel": "Gorillaz - Topic", "duration": 341},
        ]
        self.assertEqual(
            engine_runner._pick_best_youtube_match(track, candidates),
            "https://www.youtube.com/watch?v=topic_ok",
        )

    def test_spotify_download_uses_ytsearch_and_spotify_metadata(self) -> None:
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            work_dir = pathlib.Path(tmp)
            source_file = work_dir / "source.m4a"
            source_file.write_bytes(b"audio")
            seen_urls: list[str] = []
            ffmpeg_calls: list[tuple[object, ...]] = []

            class FakeYDL:
                def __init__(self, opts: dict[str, object]) -> None:
                    self.opts = opts

                def __enter__(self) -> "FakeYDL":
                    return self

                def __exit__(self, *args: object) -> None:
                    pass

                def extract_info(self, url: str, download: bool = False) -> dict[str, object]:
                    seen_urls.append(url)
                    if url.startswith("ytsearch5:"):
                        return {
                            "entries": [
                                {"id": "yt_best_id", "title": "Clint Eastwood", "channel": "Gorillaz - Topic", "duration": 341}
                            ]
                        }
                    return {
                        "id": "yt_best_id",
                        "title": "YouTube Raw Title",
                        "uploader": "Wrong Channel",
                        "filepath": str(source_file),
                    }

            fake_yt_dlp = mock.MagicMock()
            fake_yt_dlp.YoutubeDL = FakeYDL
            fake_yt_dlp.utils.DownloadError = RuntimeError

            sp_track = {
                "id": "1RKUoGiLEbcXN4GY4spQDx",
                "title": "Clint Eastwood",
                "artist": "Gorillaz",
                "album": "Gorillaz Album",
                "durationSec": 341,
                "thumbnail": "https://i.scdn.co/cover640",
            }
            engine_runner._spotify_remember_track(sp_track)

            def fake_ffmpeg(ffmpeg_path: str, src: pathlib.Path, cover: pathlib.Path | None, out: pathlib.Path, br: int, title: str, artist: str, album: str, cancel_path: str | None = None) -> None:
                ffmpeg_calls.append((title, artist, album, br))
                out.write_bytes(b"mp3")

            with (
                mock.patch.dict(sys.modules, {"yt_dlp": fake_yt_dlp}),
                mock.patch.object(engine_runner, "watch_cancel", return_value=mock.MagicMock()),
                mock.patch.object(engine_runner, "fetch_cover_image", return_value=None) as fetch_cover,
                mock.patch.object(engine_runner, "run_ffmpeg_mp3", side_effect=fake_ffmpeg),
            ):
                result = engine_runner.download(
                    {
                        "url": "https://open.spotify.com/track/1RKUoGiLEbcXN4GY4spQDx",
                        "format": "mp3",
                        "quality": {"type": "audio", "bitrate": 320},
                        "ffmpegPath": "ffmpeg",
                        "quickJsPath": "qjs",
                        "outputTemplate": str(work_dir / "source.%(ext)s"),
                    },
                    str(work_dir / "progress.jsonl"),
                    str(work_dir / "cancel"),
                )

            self.assertEqual(seen_urls[0], "ytsearch5:Gorillaz - Clint Eastwood")
            self.assertEqual(seen_urls[1], "https://www.youtube.com/watch?v=yt_best_id")
            self.assertEqual(fetch_cover.call_args.args[0]["thumbnail"], "https://i.scdn.co/cover640")
            self.assertEqual(ffmpeg_calls, [("Clint Eastwood", "Gorillaz", "Gorillaz Album", 320)])
            self.assertEqual(result["title"], "Clint Eastwood")
            self.assertEqual(result["author"], "Gorillaz")
            self.assertEqual(result["thumbnail"], "https://i.scdn.co/cover640")

    def test_lyrics_eligibility_query_cleaning_and_lrc_parsing(self) -> None:
        for allowed in (
            "https://open.spotify.com/track/4cOdK2wGLETKBW3PvgPWqT",
            "https://spotify.link/abc123",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ",
            "https://soundcloud.com/artist/song",
            "https://on.soundcloud.com/abc",
        ):
            self.assertTrue(engine_runner._is_lyrics_eligible_url(allowed), allowed)
        for rejected in (
            "https://www.tiktok.com/@user/video/12345",
            "https://vimeo.com/123456",
            "https://www.instagram.com/reel/abc/",
            "https://www.reddit.com/r/videos/comments/abc123/test/",
        ):
            self.assertFalse(engine_runner._is_lyrics_eligible_url(rejected), rejected)

        self.assertEqual(
            engine_runner._clean_lyrics_query(
                "Rick Astley - Topic",
                "Never Gonna Give You Up (Official Video) (4K Remaster) | Hits",
                None,
            ),
            ("Rick Astley", "Never Gonna Give You Up"),
        )
        self.assertEqual(
            engine_runner._clean_lyrics_query(
                "Uploader",
                "Gorillaz - Clint Eastwood [Official Audio] (HQ)",
                None,
            ),
            ("Gorillaz", "Clint Eastwood"),
        )
        self.assertEqual(
            engine_runner._clean_lyrics_query(
                "Artist - Topic",
                "Ignored Title (Video Oficial)",
                "Real Track",
            ),
            ("Artist", "Real Track"),
        )

        lrc = "[ar:A]\n[offset:500]\n[00:02.00][00:10.250]Chorus\n[00:01]Intro\n[00:05.00]\n"
        self.assertEqual(
            engine_runner._parse_lrc_lines(lrc),
            [("Intro", 1500), ("Chorus", 2500), ("Chorus", 10750)],
        )

    def test_lyrics_matching_and_id3v23_embedding(self) -> None:
        import struct, tempfile

        candidates = [
            {
                "artistName": "Rick Astley",
                "trackName": "Never Gonna Give You Up",
                "duration": 214.0,
                "plainLyrics": "plain only",
            },
            {
                "artistName": "Rick Astley",
                "trackName": "Never Gonna Give You Up",
                "duration": 213.5,
                "syncedLyrics": "[00:18.83]We're no strangers to love",
            },
        ]
        picked = engine_runner._pick_best_lrclib_match(
            "Rick Astley", "Never Gonna Give You Up", 214.0, candidates
        )
        self.assertIsNotNone(picked)
        assert picked is not None
        self.assertEqual(picked["syncedLines"], [("We're no strangers to love", 18830)])
        self.assertIsNone(
            engine_runner._pick_best_lrclib_match(
                "Creator", "How to Bake Bread", 214.0, candidates
            )
        )

        with tempfile.TemporaryDirectory() as tmp:
            mp3 = pathlib.Path(tmp) / "song.mp3"
            existing = (
                engine_runner._build_id3v23_frame(b"TIT2", b"\x00Song")
                + engine_runner._build_id3v23_frame(b"APIC", b"\x00image/jpeg\x00\x03\x00\xff\xd8\xff")
                + engine_runner._build_uslt_frame("old")
            )
            audio = b"\xff\xfb\x90\x00AUDIO"
            mp3.write_bytes(b"ID3\x03\x00\x00" + engine_runner._id3_syncsafe_encode(len(existing)) + existing + audio)
            ok = engine_runner._embed_id3v23_lyrics(
                mp3,
                {
                    "syncedLrc": "[00:01.25] Hola canción",
                    "plainText": None,
                    "syncedLines": [("Hola canción", 1250)],
                },
            )
            self.assertTrue(ok)
            updated = mp3.read_bytes()
            tag_size = engine_runner._id3_syncsafe_decode(updated[6:10])
            self.assertEqual(updated[10 + tag_size :], audio)
            frames = updated[10 : 10 + tag_size]
            ids: list[bytes] = []
            sylt_body = b""
            pos = 0
            while pos + 10 <= len(frames):
                fid = frames[pos : pos + 4]
                fsize = struct.unpack(">I", frames[pos + 4 : pos + 8])[0]
                ids.append(fid)
                if fid == b"SYLT":
                    sylt_body = frames[pos + 10 : pos + 10 + fsize]
                pos += 10 + fsize
            self.assertEqual(ids, [b"TIT2", b"APIC", b"SYLT", b"USLT"])
            self.assertEqual(sylt_body[:10], b"\x01xxx\x02\x01\xff\xfe\x00\x00")
            self.assertEqual(sylt_body[-4:], struct.pack(">I", 1250))
            self.assertEqual(sylt_body[12:-6].decode("utf-16-le"), "Hola canción")

    def test_download_fetches_lyrics_only_for_eligible_mp3_sources(self) -> None:
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            work_dir = pathlib.Path(tmp)
            source_file = work_dir / "source.m4a"
            source_file.write_bytes(b"audio")

            class FakeYDL:
                def __init__(self, opts: dict[str, object]) -> None:
                    self.opts = opts

                def __enter__(self) -> "FakeYDL":
                    return self

                def __exit__(self, *args: object) -> None:
                    pass

                def extract_info(self, url: str, download: bool = False) -> dict[str, object]:
                    return {
                        "id": "vid",
                        "title": "Song",
                        "uploader": "Artist",
                        "duration": 200,
                        "filepath": str(source_file),
                    }

            fake_yt_dlp = mock.MagicMock()
            fake_yt_dlp.YoutubeDL = FakeYDL
            fake_yt_dlp.utils.DownloadError = RuntimeError

            def fake_ffmpeg(ffmpeg_path: str, src: pathlib.Path, cover: pathlib.Path | None, out: pathlib.Path, *args: object, **kwargs: object) -> None:
                out.write_bytes(b"mp3")

            def run_case(url: str, fmt: str) -> int:
                if not source_file.exists():
                    source_file.write_bytes(b"audio")
                with (
                    mock.patch.dict(sys.modules, {"yt_dlp": fake_yt_dlp}),
                    mock.patch.object(engine_runner, "watch_cancel", return_value=mock.MagicMock()),
                    mock.patch.object(engine_runner, "fetch_cover_image", return_value=None),
                    mock.patch.object(engine_runner, "run_ffmpeg_mp3", side_effect=fake_ffmpeg),
                    mock.patch.object(engine_runner, "tag_mp4_best_effort"),
                    mock.patch.object(engine_runner, "_fetch_synced_lyrics", return_value=None) as fetch_mock,
                ):
                    engine_runner.download(
                        {
                            "url": url,
                            "format": fmt,
                            "quality": {"type": "audio", "bitrate": 320} if fmt == "mp3" else {"type": "max"},
                            "ffmpegPath": "ffmpeg",
                            "quickJsPath": "qjs",
                            "outputTemplate": str(work_dir / "source.%(ext)s"),
                        },
                        str(work_dir / "progress.jsonl"),
                        str(work_dir / "cancel"),
                    )
                    return fetch_mock.call_count

            self.assertEqual(run_case("https://music.youtube.com/watch?v=abc", "mp3"), 1)
            self.assertEqual(run_case("https://soundcloud.com/artist/song", "mp3"), 1)
            self.assertEqual(run_case("https://www.tiktok.com/@u/video/1", "mp3"), 0)
            self.assertEqual(run_case("https://www.youtube.com/watch?v=abc", "mp4"), 0)


if __name__ == "__main__":
    unittest.main()
