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


if __name__ == "__main__":
    unittest.main()
