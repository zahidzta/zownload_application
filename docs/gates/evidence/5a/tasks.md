<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 5A task evidence

- **Completed 5A-01:** Documented the Android engine scope, source/build/notice hard gate, task sequence, and budget checkpoint; commit `d32d5cb`; [Gate 5A plan](../../gate-5a.md).
- **Completed 5A-02:** Approved CPython source/JNI strategy and pinned its sources, dependencies, patches, and toolchain; commit `ed15956`; [decision and lock evidence](python-runtime-decision.md).
- **Completed 5A-03:** Built locked CPython 3.14.10 with yt-dlp/EJS for arm64; work commit `3b34df2`; [runtime build evidence](5a-03-cpython-runtime.md).
- **Completed 5A-04:** Built pinned Android arm64 FFmpeg/ffprobe and verified MP3/MP4 paths; commit `af2217e`; [build evidence](5a-04-ffmpeg.md).
- **Completed 5A-05:** Rebuilt locked QuickJS `2026-06-04` for Android arm64 and verified its ELF dependencies and yt-dlp/EJS pairing; commit `843e056`; [build evidence](5a-05-quickjs.md).
- **Completed 5A-06:** Replaced opaque Android payloads and verified the arm64 APK provenance; work commit `fdd69d4`; [package evidence](5a-06-package-provenance.md) and [manifest](5a-06-apk-engine-manifest.json).
- **Completed 5A-07:** Added the Kotlin provider/plugin, JNI runner, progress/cancel bridge, and verified updater; commit `4059152`; V3 passed; [evidence](5a-07-kotlin-engine.md).
- **Completed 5A-08:** Added Rust Android engine and queue/history/settings wiring; CI pause-fixture race fixed in `c2ec9e7` (implementation `cc06661`); V3 and Foundation pass; [evidence](5a-08-android-rust-engine.md).
- **Completed 5A-09:** V4 passed on OnePlus BE2011 for MP3/MP4, playlist, queue/history/settings, recreation, and cancellation; commits `886b872`, `a75323d` (CI rustfmt); [device evidence](5a-09-device-engine.md).
