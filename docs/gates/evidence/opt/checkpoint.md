<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate OPT — Pre-v1 Size Reduction and URL Analysis Acceleration Checkpoint

## Status

**Accepted by owner on 2026-12-02 (Option A).** All optimization tasks (`OPT-01` through `OPT-12`) were implemented on branch `task-6b-02-08` (commits `04ba205` through `ab29da6`, plus Linux AppImage CI packaging fixes `6a8618f` and `d5987df`). On 2026-12-02, after manually verifying the post-OPT Windows, Linux, and Android artifacts, the owner explicitly accepted Gate OPT without repeating the `app-v0.0.5` prerelease rehearsal before preparing `v1.0.0`.

## Implemented Tasks (`OPT-01`–`OPT-12`)

| Task | Scope | Commit |
|---|---|---|
| `OPT-01` | Release profile (`opt-level = "z"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true`), non-Android `reqwest`, Android-only `dev-dependencies` `base64` | `04ba205` |
| `OPT-02` | Eliminated duplicate unversioned CPython symlink copies (`libcrypto.so`, `libssl.so`, `libsqlite3.so`) from Android APK | `43d156c` |
| `OPT-03` | Pruned unused CPython runtime modules/tests and skipped double APK zip compression | `10ed888` |
| `OPT-04` | Stripped QuickJS (`-Os`, LTO where supported) across Windows, Linux, and Android | `3ad82f5` |
| `OPT-05` | Removed release fixtures/simulator from production `dist/`, removed unused `.icns`, enabled Android R8 resource shrinking | `ee02240` |
| `OPT-06` | Pruned desktop FFmpeg (`--disable-everything --enable-small`) and dropped duplicated `ffprobe` across v1 targets | `0487578` |
| `OPT-07` | Added selective Linux AppImage strip wrapper (`strip-preserve-engine.sh`) preserving engine binaries | `a109861`, `6a8618f`, `d5987df` |
| `OPT-08` | Enabled app-private `yt-dlp` cache directory on desktop and Android (`--cache-dir` / `cachedir`) | `53b6409` |
| `OPT-09` | Single-pass typed JSON parsing and cancellable analysis state | `6f602a9` |
| `OPT-10` | Pre-warmed Android CPython adapter, reused `engine_runner` module, unblocked concurrent analysis | `fbc9992` |
| `OPT-11` | Reused short-TTL `info_dict` and `PlaylistSnapshot` cache between Analyze and Download with safe fallback | `6c37859` |
| `OPT-12` | Switched desktop `yt-dlp` from PyInstaller onefile to verified official onedir archives (`yt-dlp_win.zip`, `yt-dlp_linux.zip`) | `ab29da6` |

## Measured Before / After Artifact Sizes

| Artifact | `app-v0.0.5` Baseline | Post-OPT Measured | Delta | Source |
|---|---:|---:|---:|---|
| `Zownload_*_amd64.AppImage` | `150,788,600` B (`150.79 MB`) | `125,315,576` B (`125.32 MB`) | `-16.9%` | PR `#165` CI run `46801109354` |
| `Zownload_*_amd64.deb` | `75,114,490` B (`75.11 MB`) | `47,084,844` B (`47.08 MB`) | `-37.3%` | PR `#165` CI run `46801109354` |
| `Zownload_*_arm64-v8a.apk` | `43,861,939` B (`43.86 MB`) | `25,069,572` B (`25.07 MB`) | `-42.8%` | Local signed release APK (`app-universal-release.apk`) |
| `windows-x64-installers` (combined CI artifact: `.exe` + `.msi`) | `73,455,431` B (`33.99 MB` + `39.46 MB`) | `47,376,204` B (`47.38 MB` combined zip) | `-35.5%` | PR `#165` CI run `46801109354` (exact per-file `.exe`/`.msi` sizes recorded at `app-v1.0.0` CI build) |

## Regression Verification (`OPT-13`)

- Frontend production build (`npm run build`), contract parity (`npm run check:contracts`), interactive UI suite (`npm run test:ui`), Python Android runner tests (`tests/python/test_engine_runner.py`), Rust formatting & tests (`cargo fmt --check`, `cargo test`), and Gate 6B compliance/release verifiers all pass after Gate OPT.
- Manual post-OPT smoke verification across Windows NSIS `.exe` & WiX `.msi`, Linux `.AppImage` & `.deb`, and Android `OnePlus BE2011` recorded in [6b-07-install-update-matrix.md](../6b/6b-07-install-update-matrix.md).
