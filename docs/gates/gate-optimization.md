<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate OPT — Pre-v1 Size Reduction and URL Analysis Acceleration

## Scope and checkpoint

- **Status:** **Accepted by owner on 2026-12-02 (Option A)** without re-running `app-v0.0.5`; see [Gate OPT checkpoint](evidence/opt/checkpoint.md).
- Source: audit of the repository on 2026-12-01 (size and URL-analysis review); current status: [`docs/STATE.md`](../STATE.md); release context: [Gate 6B plan](gate-6b.md).
- Strict deliverable: a pre-`v1.0.0` optimization pass that (1) reduces the size of the Windows, Linux, and Android artifacts and (2) accelerates URL analysis and the Analyze -> Download handoff, with measured before/after evidence.
- Exit evidence: before/after artifact sizes, before/after timings, passing regression suites, `docs/gates/evidence/opt/checkpoint.md`, and explicit owner acceptance.
- Stop on a failed hard requirement; record evidence and ask the owner before changing the architecture.
- Sequencing: this pass is intended to run before Gate 6B closure (`6B-07` / `6B-08`) and before any public `v1.0.0`. Because it changes release artifacts, the `app-v0.0.5` rehearsal evidence must be regenerated (or the owner must explicitly accept re-running the rehearsal) before Gate 6B is accepted.

### Baseline sizes (`app-v0.0.5`)

Measured sizes come from [6b-06-rehearsal-release.md](evidence/6b/6b-06-rehearsal-release.md) and local artifacts.

| Artifact | Baseline size | Main contributors |
|---|---:|---|
| `Zownload_0.0.5_amd64.AppImage` | 150.79 MB | `yt-dlp_linux` (40.45 MB), full static `ffmpeg` + `ffprobe` (~56 MB), unstripped `qjs` (5.08 MB), global `NO_STRIP=true`, gzip SquashFS |
| `Zownload_0.0.5_amd64.deb` | 75.11 MB | Same four Linux engine binaries (~101 MB uncompressed), unoptimized Rust binary |
| `Zownload_0.0.5_arm64-v8a.apk` | 43.86 MB | `assets/python-runtime.zip` (21.30 MiB compressed / 72.28 MiB uncompressed), `lib/arm64-v8a/*.so` (20.46 MiB compressed) |
| `Zownload_0.0.5_x64_en-US.msi` | 39.46 MB | `ffmpeg.exe` (28.26 MB), `yt-dlp.exe` (17.84 MB), `zownload.exe` (11.26 MB), `qjs.exe` (5.58 MB) |
| `Zownload_0.0.5_x64-setup.exe` | 33.99 MB | Same Windows payload, NSIS default LZMA |

The frontend is already small (`dist/assets/index-*.js` is about 298 KB); almost all weight is native binaries, FFmpeg, CPython, and the Rust build profile.

### Recommended execution order

1. **Quick wins (low risk):** `OPT-01` to `OPT-05`, then `OPT-08` to `OPT-10`.
2. **High impact (needs regression and packaging verification):** `OPT-06`, `OPT-07`, `OPT-11`, `OPT-12`.
3. **Measurement and checkpoint:** `OPT-13`.

### Guardrails (out of scope / must preserve)

- No change to `shared/contract.ts` or `src-tauri/src/contract.rs` field names or types. If a task needs one, stop and ask the owner.
- No macOS re-introduction into v1; the 10-asset v1 allowlist stays exact.
- Keep yt-dlp checksum verification, probation, and baseline fallback (FR-71..74, BR-12, BR-16..18); Desktop keeps executing verified copies from `<app_data>/engine/`.
- Preserve behavior: FR-13 (watch URL with `list=` is a single; pure playlist URL is a playlist), FR-25 / BR-02 (accurate `videoHeights`, fixed MP3 presets and copy-vs-reencode rule), FR-45 (History redownload has no recent analysis and falls back to fresh extraction plus closest lower height), and the playlist-cover fallback (`docs/STATE.md` standing decisions).
- Any cached `info_dict` must use a short TTL (about 5–10 minutes, because YouTube stream URLs expire) and must transparently fall back to live extraction on a miss, expiry, or HTTP 403.
- Do not add major dependencies or replace frameworks without owner approval. Moving to a single TLS backend (`OPT-01`) and replacing the yt-dlp distribution format (`OPT-12`) need an owner decision before implementation.
- Keep third-party notices accurate if an engine recipe or crate set changes (`docs/THIRD-PARTY-NOTICES.md`).

## Task checklist

| Done | ID | Category | Tier | Platforms | Estimated gain |
|:---:|---|---|---|---|---|
| [x] | `OPT-01` | Size | Quick win | All | ~40–60% smaller Rust binary (~5–12 MB Desktop, ~2–3 MiB compressed Android) |
| [x] | `OPT-02` | Size | Quick win | Android | 2.57 MiB compressed (6.65 MiB uncompressed), zero runtime risk |
| [x] | `OPT-03` | Size | Quick win | Android | ~10.5 MiB compressed APK, ~40 MiB installed |
| [x] | `OPT-04` | Size | Quick win | All | ~3.5–4 MB per platform uncompressed, ~1.2 MiB compressed |
| [x] | `OPT-05` | Size | Quick win | Android, Frontend, Desktop | ~0.5–1 MiB |
| [x] | `OPT-06` | Size | High impact | All | ~20–45 MB Linux, ~10–15 MB Windows, ~3.3 MiB compressed Android |
| [x] | `OPT-07` | Size | High impact | Linux | Substantial AppImage reduction (baseline 150.79 MB) |
| [x] | `OPT-08` | Speed | Quick win | Desktop, Android | -1.5 to -4 s on repeated YouTube analyses/downloads |
| [x] | `OPT-09` | Speed | Quick win | Desktop | -50 to -300 ms CPU/memory, no orphaned `yt-dlp` runs |
| [x] | `OPT-10` | Speed | Quick win | Android | -1.5 to -4 s on first analysis, no stall during downloads |
| [x] | `OPT-11` | Speed | High impact | Desktop, Android | -3 to -8 s on Analyze -> Download, halves playlist per-entry spawns |
| [x] | `OPT-12` | Speed | High impact | Desktop | -1 to -3 s on every analyze, probe, download, and startup |
| [x] | `OPT-13` | Verification | Checkpoint | All | Measured before/after evidence and owner acceptance |

## Part 1 — Application size reduction tasks

### OPT-01 — Rust/Tauri release profile and dependency trimming

- Goal: shrink the Rust binary on every platform without changing behavior.
- Problem: `src-tauri/Cargo.toml` has no `[profile.release]`, so the defaults apply (`lto = false`, `codegen-units = 16`, `panic = "unwind"`, `strip = false`). Windows `zownload.exe` is 11.26 MB and Android `libzownload_lib.so` is 13.65 MiB uncompressed (4.36 MiB compressed, with `.symtab`).
- Implementation plan:
  - Add:
    ```toml
    [profile.release]
    opt-level = "z"      # or "s" for a size/speed balance
    lto = true
    codegen-units = 1
    panic = "abort"
    strip = true
    ```
    Check `panic = "abort"` against supervisor/worker code that relies on catching panics before enabling it.
  - Move `reqwest` to `[target.'cfg(not(target_os = "android"))'.dependencies]`. It is only used by `src-tauri/src/app_update.rs` (Linux/test) and `src-tauri/src/engine/updater.rs` (desktop-only), so Android drops `reqwest`, `hyper`, `rustls`, and `aws-lc-sys`.
  - Desktop currently links two TLS/crypto stacks: `reqwest` pulls `aws-lc-rs`/`aws-lc-sys`, while `tauri-plugin-updater` pulls `ring`. Evaluate unifying onto one backend (owner decision required before changing).
  - Gate `pub mod android_spike` (`src-tauri/src/lib.rs`) behind `#[cfg(test)]` (or remove it). It is the only consumer of the `base64` crate, so drop `base64` from release dependencies if nothing else uses it.
- Files to touch: `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs`, `src-tauri/src/android_spike.rs`, and, if the TLS backend changes, `src-tauri/src/app_update.rs` and `src-tauri/src/engine/updater.rs`.
- Dependencies: none.
- Expected savings: ~40–60% smaller Rust binary on all targets.
- Acceptance: `cargo test` passes; Windows, Linux, and Android release builds succeed; recorded sizes are smaller than baseline.
- Verification: `cargo build --release` plus the existing Rust test suite; compare binary sizes with `OPT-13`.

### OPT-02 — Remove duplicate Android native libraries

- Goal: stop shipping three exact duplicate native libraries in the APK.
- Problem: `scripts/gate-5a/build-python-runtime.sh` uses `find ... \( -type f -o -type l \)` plus `install -D`, which turns CPython's unversioned symlinks into physical copies. `libcrypto.so` equals `libcrypto_python.so` (1.59 MiB wasted), `libsqlite3.so` equals `libsqlite3_python.so` (0.60 MiB), and `libssl.so` equals `libssl_python.so` (0.38 MiB). The project's `DT_NEEDED` audit (`docs/gates/evidence/5a/5a-03-cpython-runtime.md`) shows every consumer links `lib*_python.so`.
- Implementation plan: restrict the `find` to `-type f` (or exclude those three symlinks), then re-run the native-library manifest checks so `5a-06-apk-engine-manifest.json` stays consistent.
- Files to touch: `scripts/gate-5a/build-python-runtime.sh` (and its manifest/verification scripts if they list the removed files).
- Dependencies: none.
- Expected savings: 2.57 MiB compressed (6.65 MiB uncompressed).
- Acceptance: APK contains no duplicate `libcrypto.so`/`libssl.so`/`libsqlite3.so`; Python still starts and analyze/download work on the `OnePlus BE2011` device.
- Verification: inspect the APK `lib/arm64-v8a/` listing; run the Android engine smoke test.

### OPT-03 — Prune the Android `python-runtime.zip`

- Goal: remove CPython parts the app never uses and avoid double compression.
- Problem: the runtime zip is 21.30 MiB compressed / 72.28 MiB uncompressed (4,219 files) and includes:
  - `lib/python3.14/test/` — 7.20 MiB compressed (32.75 MiB uncompressed)
  - `lib/python3.14/ensurepip/` — 1.68 MiB (ships the full pip wheel)
  - `lib/python3.14/idlelib/` — 0.51 MiB
  - `site-packages/Cryptodome/SelfTest/` — 0.36 MiB
  - `lib-dynload/_test*.so` and `xx*.so` — 0.28 MiB
  - `pydoc_data/`, `tkinter/`, `turtledemo/`, `venv/`, `unittest/`, `_pyrepl/`, `config-3.14-*` — ~0.46 MiB
  - Optional extras to evaluate only if yt-dlp does not need them: CJK `_codecs_{cn,jp,kr,tw,hk,iso2022}.so` (~0.35 MiB), `_zstd.so`, `_brotli.so`, unused OpenSSL `engines-3/*.so` and `ossl-modules/legacy.so`.
  - The zip is compressed twice: once by `stage-android-package.ps1` and again by the APK packaging.
- Implementation plan:
  - Prune the directories above when staging the runtime (keep an allowlist test that proves `yt_dlp`, `ssl`, `sqlite3`, and `json` import correctly).
  - Avoid the double compression, for example `androidResources { noCompress += "zip" }` in Gradle, and/or store the zip with the smallest effective method.
  - Optionally precompile `.py` to `-OO` `.pyc`.
- Files to touch: `scripts/gate-5a/build-python-runtime.sh`, `scripts/gate-5a/stage-android-package.ps1`, `src-tauri/gen/android/app/build.gradle.kts`.
- Dependencies: best done together with `OPT-02` (same script).
- Expected savings: ~10.5 MiB compressed APK, ~40 MiB installed.
- Acceptance: APK smaller; first-run extraction still works; yt-dlp analyze and download pass on device; extraction time is not worse.
- Verification: Android engine smoke tests and an APK size comparison.

### OPT-04 — Strip QuickJS on all platforms

- Goal: ship a small `qjs` without debug data.
- Problem: `scripts/gate-0b/build-quickjs.ps1` and `scripts/gate-0b/build-quickjs.sh` build with `-g`, `CONFIG_LTO=` disabled, and never strip. Windows `qjs.exe` is 5.58 MB, Android `libqjs.so` is 5.40 MiB (1.67 MiB compressed), Linux `qjs` is 5.08 MB.
- Implementation plan: remove `-g`, enable size optimization (`-Os`) and LTO where the toolchain supports it, and run `strip` (or the platform equivalent) on the final binaries; update the recorded evidence/hashes.
- Files to touch: `scripts/gate-0b/build-quickjs.ps1`, `scripts/gate-0b/build-quickjs.sh`, `docs/engine-builds.md`, and the engine hash/manifest files that pin the binaries.
- Dependencies: none.
- Expected savings: ~3.5–4 MB uncompressed (~1.2 MiB compressed) per platform; target ~1.0–1.5 MB per binary.
- Acceptance: stripped `qjs` still solves YouTube challenges; manifests and checksums updated.
- Verification: run the existing QuickJS runtime check plus one YouTube analysis.

### OPT-05 — Android R8 and frontend production cleanup

- Goal: stop shipping resources and test code that users never use.
- Implementation plan:
  - Enable `isShrinkResources = true` in the Android `release` build type (`resources.arsc` 600 KB and `res/` 441 KB compressed are largely unused AppCompat/Material resources); review `proguard-rules.pro` (`-keep class app.tauri.** { *; }` and `SourceFile,LineNumberTable`) for what can be narrowed.
  - Load `src/transport/simulator.ts` (and its fixtures) only when `import.meta.env.DEV` is true, using a dynamic import so Vite drops it from release; move `public/fixtures/` (63.4 KB) out of `public/` so it is not copied to `dist/`.
  - Remove `icons/icon.icns` (538.7 KB) from `bundle.icon` in `src-tauri/tauri.conf.json` while macOS stays deferred, and review unused files in `src-tauri/icons/`.
- Files to touch: `src-tauri/gen/android/app/build.gradle.kts`, `src-tauri/gen/android/app/proguard-rules.pro`, `src/App.tsx`, `src/transport/`, `public/fixtures/`, `src-tauri/tauri.conf.json`, and tests that import the fixtures.
- Dependencies: none.
- Expected savings: ~0.5–1 MiB.
- Acceptance: release `dist/` contains no `fixtures/` and no simulator code; UI tests still pass using the simulator in dev/test mode.
- Verification: `npm run build`, `npm run test:ui`, inspect `dist/`.

### OPT-06 — Prune desktop FFmpeg and remove duplicated `ffprobe`

- Goal: ship a minimal FFmpeg and avoid two statically linked copies of `libavcodec`/`libavformat`.
- Problem:
  - Android already builds a minimal FFmpeg (7.98 MB) with `--disable-everything` (`scripts/gate-5a/build-ffmpeg.sh`).
  - Windows (`scripts/gate-0b/build-ffmpeg.ps1`) and Linux (`scripts/gate-4a/build-linux-engine.sh`) build with default codecs, muxers, and filters (~28.26 MB per binary).
  - Windows does not bundle `ffprobe` (`src-tauri/tauri.windows.conf.json`), but Linux ships both `ffmpeg` and `ffprobe` (`src-tauri/tauri.linux.conf.json`, ~56 MB combined), and Android ships `libffmpeg.so` (7.98 MiB) plus `libffprobe.so` (7.80 MiB, 3.50 MiB compressed).
- Implementation plan:
  - Port Android's `--disable-everything` allowlist plus `--enable-small` to the Windows and Linux recipes, adding only the demuxers, decoders, muxers, encoders, and filters Zownload needs (MP3/MP4 output, copy/re-encode paths, thumbnail/metadata embedding). Validate with the Gate 0B media matrix.
  - Drop `ffprobe` on Linux and Android to match Windows (`src-tauri/src/engine/mod.rs` only runs `ffprobe -version`, and yt-dlp falls back to `ffmpeg`), or link both against shared `libav*.so`. Update the engine presence checks accordingly.
- Files to touch: `scripts/gate-0b/build-ffmpeg.ps1`, `scripts/gate-4a/build-linux-engine.sh`, `scripts/gate-5a/build-ffmpeg.sh`, `scripts/gate-5a/stage-android-package.ps1`, `src-tauri/tauri.linux.conf.json`, `src-tauri/src/engine/mod.rs`, `docs/engine-builds.md`, `docs/engine-sources.md`, `docs/THIRD-PARTY-NOTICES.md`.
- Dependencies: should follow `OPT-04` (shared engine staging/manifest changes).
- Expected savings: ~20–45 MB Linux, ~10–15 MB Windows, ~3.3 MiB compressed Android.
- Acceptance: every supported conversion path (MP3 copy, MP3 re-encode at 320/256/192/128, MP4 merge, metadata and cover embedding) still produces valid output on all three platforms; the license/compliance bundle reflects the new FFmpeg configuration.
- Verification: rerun the media-matrix checks from Gates 0B/4A/5A and the engine presence check; compare sizes.

### OPT-07 — Linux AppImage: selective strip and better compression

- Goal: shrink the AppImage without corrupting the PyInstaller `yt-dlp_linux` payload.
- Problem: `.github/workflows/windows-release.yml` sets `NO_STRIP=true` globally (around lines 240 and 309) so linuxdeploy does not corrupt `yt-dlp_linux`. That also prevents stripping the Rust binary and every bundled shared library.
- Implementation plan:
  - Replace the global `NO_STRIP=true` with a `strip` wrapper that skips only the engine binaries, mirroring `scripts/gate-4a/patchelf-preserve-engine.sh`.
  - Rely on `strip = true` from `OPT-01` for the Rust binary.
  - Evaluate `xz`/`zstd` SquashFS compression for the AppImage if the bundled AppImage runtime supports it.
- Files to touch: `.github/workflows/windows-release.yml`, new wrapper script under `scripts/gate-4a/`, and the related evidence notes.
- Dependencies: `OPT-01`, `OPT-06`.
- Expected savings: substantial reduction from 150.79 MB; record the measured value.
- Acceptance: AppImage launches; engine binaries remain byte-identical to their verified checksums; install/update checks still pass.
- Verification: byte-compare the engine files inside the AppImage and run the Linux install review.

## Part 2 — URL analysis and download handoff acceleration tasks

### OPT-08 — Use an app-private yt-dlp cache instead of `--no-cache-dir`

- Goal: stop re-downloading YouTube player JS and re-solving the JS challenge on every call.
- Problem: `src-tauri/src/engine/analysis.rs` and `src-tauri/src/engine/single.rs` pass `--no-cache-dir`, and Android `engine_runner.py` sets no `cachedir`. Each invocation re-downloads the ~2 MB `base.js` and reruns QuickJS.
- Implementation plan:
  - Desktop: pass `--cache-dir <app_data>/engine/yt-dlp-cache` in analysis and download arguments (create the directory inside app data only).
  - Android: set `options["cachedir"] = <cacheDir>/yt-dlp-cache` in `engine_runner.py`.
  - Keep the cache private to the app, bounded, and cleared with app data.
- Files to touch: `src-tauri/src/engine/analysis.rs`, `src-tauri/src/engine/single.rs`, `src-tauri/gen/android/app/src/main/assets/engine_runner.py`.
- Dependencies: none.
- Expected gain: -1.5 to -4 s on repeated YouTube analyses and downloads.
- Acceptance: second analysis of a YouTube URL is measurably faster; the cache directory stays inside app data.
- Verification: timed cold vs warm analysis (recorded in `OPT-13`).

### OPT-09 — Single-pass JSON parsing and cancellable analysis

- Goal: remove duplicated parsing work and stop orphaned yt-dlp runs.
- Problem:
  - `analysis.rs` and `single.rs` deserialize the whole multi-MB yt-dlp JSON into `serde_json::Value` twice (breakage check, then `parse_result` / `source_from_json`).
  - `src-tauri/src/commands/mod.rs` creates a local `AtomicBool::new(false)` for `analyze_url`, so changing the URL or pressing Back leaves yt-dlp running to completion.
- Implementation plan:
  - Parse once into a typed struct holding only the needed fields (keep the raw bytes available for `OPT-11`).
  - Store the active analysis `Arc<AtomicBool>` in app state and set it when a newer analysis starts or the frontend leaves the analysis view (needs a small backend command or reuse of an existing cancel path; no public contract change without owner approval).
- Files to touch: `src-tauri/src/engine/analysis.rs`, `src-tauri/src/engine/single.rs`, `src-tauri/src/commands/mod.rs`, `src-tauri/src/lib.rs`.
- Dependencies: none (do before `OPT-11`).
- Expected gain: -50 to -300 ms CPU/memory and no wasted background processes.
- Acceptance: unit tests for the parser pass; editing the URL during analysis terminates the previous process.
- Verification: Rust tests plus a manual cancel scenario.

### OPT-10 — Android: pre-warm CPython, reuse the module, and unblock concurrency

- Goal: remove the cold-start penalty and the analyze-blocked-by-download stall on Android.
- Problem:
  - `AndroidEnginePlugin.kt` / `BundledEnginePackage.kt` initialize Python lazily on the first analyze (runtime extraction on first launch, copy plus `fsync` of `engine_runner.py`, `dlopen`, `Py_Initialize()`, `import yt_dlp`, and a `versions` call).
  - `BundledEnginePackage.kt` runs `runpy.run_path` on every call, and `prepare_imports()` in `engine_runner.py` re-globs `site-packages` and prepends to `sys.path` each time.
  - `python_bridge.c` holds `python_mutex` for the whole `PyRun_SimpleStringFlags` call, so `analyze_url` blocks until any active download finishes.
  - `engine_runner.py` `analyze` omits `socket_timeout`, `retries`, and `extractor_retries`.
- Implementation plan:
  - Warm up the adapter on a background thread when the app starts.
  - Import `engine_runner` once as a module and make `prepare_imports()` idempotent.
  - Add `socket_timeout: 15`, `retries: 0`, `extractor_retries: 0` to the analyze options (matching Desktop).
  - Limit `python_mutex` to the one-time `load_python` initialization and rely on `PyGILState_Ensure/Release`; first confirm `engine_runner.py` has no unsafe shared global state between concurrent analyze and download calls (this needs a design check; hand back for a decision if it does).
- Files to touch: `src-tauri/gen/android/app/src/main/java/com/zownload/app/AndroidEnginePlugin.kt`, `.../BundledEnginePackage.kt`, `src-tauri/gen/android/app/src/main/assets/engine_runner.py`, `src-tauri/gen/android/app/src/main/jni/python_bridge.c`.
- Dependencies: none; coordinate with `OPT-08` and `OPT-11` (same Python file).
- Expected gain: -1.5 to -4 s on first analysis; analysis no longer stalls during downloads.
- Acceptance: first analyze after launch is faster; analyzing during an active download returns without waiting; dead URLs fail within the timeout cap.
- Verification: timed run on `OnePlus BE2011` plus a concurrent analyze-while-downloading test.

### OPT-11 — Reuse analysis results for download (info_dict and playlist snapshot cache)

- Goal: eliminate redundant yt-dlp extractions between Analyze and Download.
- Problem:
  - `AnalysisCache` (`src-tauri/src/lib.rs`) keeps only the URL, display title, and thumbnail.
  - A Desktop single runs three full extractions: `analyze_url` (`analysis.rs`), a metadata probe (`single.rs` probe in `run_media_classified`), and the download itself.
  - Playlists: `analyze_url` discards entries (`analysis.rs`, `commands/mod.rs`), then `queue.rs` `run_expansion` and Android `android_queue.rs` rerun the same `--flat-playlist`; Desktop also probes and downloads each entry separately (2N spawns).
  - Android single download (`engine_runner.py`) re-extracts instead of reusing the analyzed `info_dict`.
- Implementation plan:
  - Cache the full `info_dict` (short TTL, about 5–10 minutes) and the `PlaylistSnapshot` in `AnalysisCache`, keyed by URL.
  - Desktop: pass `--load-info-json <cached.json>` to the download and take `id`/`title`/`artist`/heights from the cache, removing both the probe and the re-extraction.
  - Android: keep the `info_dict` in the Python process and call `process_ie_result(cached_info, download=True)`.
  - Playlists: reuse the analyzed entries to skip the second expansion on Desktop and Android.
  - For uncached cases (playlist entries, History redownload), remove Desktop's separate probe by requesting `-f "bv*[height<=H]+ba/b[height<=H]"` and emitting metadata from the download run (`--write-info-json` or `--print`), as Android already does.
  - Always fall back to live extraction on a cache miss, expiry, or HTTP 403.
- Files to touch: `src-tauri/src/lib.rs`, `src-tauri/src/commands/mod.rs`, `src-tauri/src/engine/analysis.rs`, `src-tauri/src/engine/single.rs`, `src-tauri/src/engine/queue.rs`, `src-tauri/src/engine/android_queue.rs`, `src-tauri/gen/android/app/src/main/assets/engine_runner.py`.
- Dependencies: `OPT-09` (typed parse and retained raw bytes); coordinate with `OPT-08` and `OPT-10`.
- Expected gain: removes 1–2 full yt-dlp spawns per item (-3 to -8 s on Analyze -> Download; halves playlist per-entry spawns).
- Acceptance: Analyze -> Download runs one extraction for a single; playlist enqueue skips the second expansion; expired or failed cache falls back and still downloads; FR-13, FR-25, FR-45, and the MP3/MP4 quality rules are unchanged; a resumed queue still uses its stored list.
- Verification: Rust and Android tests for hit, miss, expiry, and 403 fallback; spawn-count assertions; manual timing.

### OPT-12 — Desktop yt-dlp onedir instead of PyInstaller onefile

- Goal: avoid unpacking Python into a temporary `_MEI*` directory on every yt-dlp spawn.
- Problem: Desktop runs the official onefile `yt-dlp.exe` / `yt-dlp_linux` (`src-tauri/src/engine/mod.rs`; see `docs/engine-sources.md`). Each spawn extracts the whole runtime (and Windows Defender scans the extracted `.pyd`/`.dll` files), adding about 1–3 s to every analyze, probe, download, and the startup version checks.
- Implementation plan: use the official onedir distribution (`yt-dlp_win.zip` / `yt-dlp_linux.zip`), verified against the official `SHA2-256SUMS`, extracted once under `<app_data>/engine/yt-dlp/`, while keeping the existing update, probation, and baseline-fallback flow. Check the Linux AppImage/deb and the `OPT-07` strip wrapper for interactions. This is an engine-architecture change and needs owner approval before implementation.
- Files to touch: `src-tauri/src/engine/mod.rs`, `src-tauri/src/engine/updater.rs`, engine staging scripts and release workflows, `docs/engine-sources.md`, `docs/engine-builds.md`, `docs/THIRD-PARTY-NOTICES.md`.
- Dependencies: owner approval; should follow `OPT-07`; benefits compound with `OPT-08` and `OPT-11`.
- Expected gain: -1 to -3 s on every analyze, probe, download, and startup.
- Acceptance: verified onedir copy runs from app data; engine update, probation, and rollback tests pass; installer size impact is recorded (onedir may be larger on disk even if faster).
- Verification: engine updater test suite, timed cold/warm analysis, and the Windows/Linux install review.

## Part 3 — Verification and checkpoint

### OPT-13 — Measure, regress, and record the checkpoint

- Goal: prove the gains and that nothing regressed before closing Gate 6B.
- Implementation plan:
  - Rebuild and record sizes for all five artifacts (`.exe`, `.msi`, `.AppImage`, `.deb`, `.apk`) versus the baseline table above.
  - Record end-to-end timings before and after: analyze (single and playlist, cold and warm) and Analyze -> Download start, on Desktop and on Android.
  - Run the regression suites: `npm run check:contracts`, `npm run test:ui`, `cargo test`, and the Android smoke/instrumentation checks; confirm the 10-asset allowlist still passes `scripts/gate-6b/verify-release.py`.
  - Update `docs/THIRD-PARTY-NOTICES.md` and the compliance bundle if any engine recipe or crate set changed.
  - Write `docs/gates/evidence/opt/checkpoint.md` and request explicit owner acceptance.
- Files to touch: `docs/gates/evidence/opt/`, `docs/STATE.md`, `docs/THIRD-PARTY-NOTICES.md` (only if needed).
- Dependencies: `OPT-01` to `OPT-12` (or the subset the owner approves).
- Acceptance: measured gains documented, zero open regressions, owner acceptance recorded; Gate 6B `6B-07` / `6B-08` resumes from fresh artifacts.
- Exact verification command: `npm run check:contracts` and `npm run test:ui`, plus `cargo test` in `src-tauri/` and `python3 scripts/gate-6b/verify-release.py` against the rebuilt release (exact flags to be recorded by the owning task).

## Delivery

Each task uses its own `task-opt-<nn>` branch, a work commit, a separate `docs/STATE.md` update commit, and a PR with `gh pr create`; never merge, force-push, or publish releases. After all approved tasks pass, request the owner's checkpoint acceptance before resuming Gate 6B or creating `v1.0.0`.
