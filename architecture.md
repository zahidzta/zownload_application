# Zownload Architecture

Zownload is a local-first, zero-telemetry desktop and mobile media downloader built with **Tauri v2**, **React 19 + TypeScript + Zustand + Tailwind CSS**, and a **Rust** backend wrapping **`yt-dlp`**, **`FFmpeg`** (with static LAME + zlib), and **`QuickJS`** (`CPython` embedded on Android).

This document is designed for human contributors and AI coding assistants. Pass this file as context to start implementing features or fixing bugs safely without breaking cross-platform contracts or CI checks.

---

## 1. Design Invariants & Core Rules

1. **Zero telemetry & local-only execution:** No analytics, crash reporters, or third-party servers. Network calls only go to media hosts (via `yt-dlp` / HTTP fallbacks) and GitHub Releases (explicit update checks).
2. **Strict TS ↔ Rust contract parity:** Every public command, event, and payload type is mirrored between [shared/contract.ts](shared/contract.ts) and [src-tauri/src/contract.rs](src-tauri/src/contract.rs), validated against [tests/contract-fixtures.json](tests/contract-fixtures.json) by both `npm run check:contracts` and `cargo test --test contract_parity`.
3. **Single active download worker:** The queue executes one item (or one playlist item sequentially) at a time on both desktop (`queue.rs`) and Android (`android_queue.rs`), using durable SQLite state transitions.
4. **Desktop vs. Android parity:**
   - Behavioral changes to analysis, size estimates, multi-stream progress tracking, fallback extractors, or status transitions must be kept aligned between Rust desktop modules (`src-tauri/src/engine/`) and the Android Python runner ([src-tauri/gen/android/app/src/main/assets/engine_runner.py](src-tauri/gen/android/app/src/main/assets/engine_runner.py)).
5. **Process supervision & security:** Desktop child processes (`yt-dlp`, `ffmpeg`, `qjs`) run under OS process-tree supervision ([src-tauri/src/engine/process/windows.rs](src-tauri/src/engine/process/windows.rs) Job Objects on Windows; process groups on Unix in [src-tauri/src/engine/process/unix.rs](src-tauri/src/engine/process/unix.rs)), with pinned JS runtimes (`--no-js-runtimes --js-runtimes quickjs:...`) and `shell`-free argument arrays.
6. **Formatting & lint gate:** CI runs `cargo fmt --check`, `npm run check:contracts`, `npm run build`, `npm run test:ui`, and `cargo test`.

---

## 2. Repository Structure

| Path | Purpose |
| --- | --- |
| [src/](src) | React 19 UI, Zustand download flow store ([src/state/downloadFlow.ts](src/state/downloadFlow.ts)), UI transport abstraction ([src/transport/](src/transport)), i18n wrapper ([src/i18n.ts](src/i18n.ts)), formatting helpers ([src/utils/formatSize.ts](src/utils/formatSize.ts)). |
| [shared/](shared) | Shared TypeScript IPC contract ([shared/contract.ts](shared/contract.ts)) and EN/ES translation catalogs ([shared/i18n/en.ts](shared/i18n/en.ts), [shared/i18n/es.ts](shared/i18n/es.ts)). |
| [src-tauri/src/](src-tauri/src) | Tauri backend (`lib.rs`, `commands/mod.rs`, `contract.rs`, `persistence/`, `engine/`, `app_update.rs`, `diagnostics.rs`, `external_links.rs`, `playlist.rs`). |
| [src-tauri/src/engine/](src-tauri/src/engine) | Desktop download engine (`analysis.rs`, `single.rs`, `queue.rs`, `site_fallbacks.rs`, `updater.rs`, `zip_output.rs`, `process/`) and Android Rust bridge (`android.rs`, `android_contract.rs`, `android_queue.rs`, `android_zip.rs`). |
| [src-tauri/gen/android/](src-tauri/gen/android) | Android Kotlin shell, foreground service (`DownloadForegroundService.kt`), MediaStore / SAF output writers, CPython JNI bridge (`NativePythonBridge.kt`), and embedded [engine_runner.py](src-tauri/gen/android/app/src/main/assets/engine_runner.py). |
| [tests/](tests) | Interactive Vitest/RTL UI tests (`tests/interactive/`), JS contract/shell tests (`tests/ui/`), Python engine tests ([tests/python/test_engine_runner.py](tests/python/test_engine_runner.py)), and JSON fixtures. |
| [src-tauri/tests/](src-tauri/tests) | Rust integration tests (`contract_parity.rs`, `analysis_cli.rs`, `single_cli.rs`, `playlist_cli.rs`, `queue_lifecycle.rs`, `probation_queue.rs`, `process_tree*.rs`). |
| [scripts/](scripts) | Engine build/hash-verification scripts (`engines/`, `windows-engine/`, `linux-release/`, `macos-release/`, `android-engine/`), Android release tools, and compliance verifiers (`release-compliance/`). |
| [docs/](docs) | Toolchain pins ([docs/toolchain.md](docs/toolchain.md)), locked engine sources ([docs/engine-sources.md](docs/engine-sources.md)), build recipes ([docs/engine-builds.md](docs/engine-builds.md)), notices, and support guide ([docs/SUPPORT.md](docs/SUPPORT.md)). |
| [landing-page/](landing-page) | Static website deployed to GitHub Pages via [.github/workflows/pages.yml](.github/workflows/pages.yml). |
| [.github/workflows/](.github/workflows) | CI (`ci.yml`), release pipelines (`windows-release.yml`, `android-release.yml`, `macos-release.yml`), and engine gate workflows (`gate-0b-engines.yml`, `gate-4b-runtime.yml`, `gate-5a-03-runtime.yml`). |

---

## 3. High-Level System Architecture

```text
+-------------------------------------------------------------------------+
| React UI (src/App.tsx, components/*, src/state/downloadFlow.ts)         |
|   -> AppTransport (src/transport/tauri.ts OR src/transport/simulator.ts)|
+------------------------------------+------------------------------------+
                                     | Tauri invoke / event bus
                                     v
+-------------------------------------------------------------------------+
| Tauri Commands & App State (src-tauri/src/commands/mod.rs, lib.rs)      |
|   - ActiveAnalysis cancellation + AnalysisCache (single JSON & playlist)|
|   - SQLite Persistence (src-tauri/src/persistence/*.rs)                 |
+------------------+-----------------------------------+------------------+
                   | Desktop (Win / Linux / macOS)     | Android (arm64-v8a)
                   v                                   v
+----------------------------------+   +----------------------------------+
| Desktop Engine (Rust)            |   | Android Engine Bridge            |
| - analysis.rs + site_fallbacks   |   | - android_queue.rs + android_zip |
| - queue.rs + single.rs           |   | - AndroidEnginePlugin.kt / JNI   |
| - yt-dlp + FFmpeg + QuickJS      |   | - engine_runner.py (yt-dlp+FFmpeg|
| - updater.rs (yt-dlp binary)     |   |   + QuickJS in embedded CPython) |
+----------------------------------+   +----------------------------------+
```

### Frontend (`src/` & `shared/`)

- **View switching & state:** [src/state/downloadFlow.ts](src/state/downloadFlow.ts) holds the Zustand store orchestrating URL submission, cancellation (`analysis:cancel`), format/quality selection (`mp3` bitrates `[320, 256, 192, 128]`; `mp4` extracted heights or playlist `max`/`min`), queue actions, history, notifications, settings, and updater state.
- **Audio-only fallback in UI:** If a single-item analysis returns no `videoHeights`, `downloadFlow.ts` automatically falls back from `mp4` to `mp3` so audio-only sources (e.g., SoundCloud) remain directly downloadable.
- **Transport abstraction & Simulator:** Components never call `@tauri-apps/api` directly; they go through `AppTransport` ([src/transport/types.ts](src/transport/types.ts)). [src/transport/tauri.ts](src/transport/tauri.ts) is used in production, while [src/transport/simulator.ts](src/transport/simulator.ts) powers browser dev previews and deterministic Vitest interactive tests.
- **Size formatting & Queue status UI:**
  - [src/utils/formatSize.ts](src/utils/formatSize.ts) formats `estimatedBytes` into locale-aware `~X.X GB`, `~X.X MB`, or `~X KB` strings inside [SinglePreview.tsx](src/components/SinglePreview.tsx) and [PlaylistPreview.tsx](src/components/PlaylistPreview.tsx).
  - [QueueCard.tsx](src/components/QueueCard.tsx) renders a circular loading spinner (`animate-spin`) alongside `analyzing`, `postProcessing` (including `downloading` once it reaches `100%`), and `packaging` states.

### Backend Core (`src-tauri/src/`)

- **IPC Contract & Wiring:**
  - [src-tauri/src/contract.rs](src-tauri/src/contract.rs) mirrors [shared/contract.ts](shared/contract.ts).
  - [src-tauri/src/commands/mod.rs](src-tauri/src/commands/mod.rs) implements all 17 Tauri commands:
    - `analyze_url`
    - `enqueue_download`, `pause_download`, `resume_download`, `remove_download`, `get_queue`
    - `get_history`, `delete_history_entry`, `clear_history`
    - `get_error_notifications`, `dismiss_error_notification`
    - `get_settings`, `set_settings`
    - `engine_check_update`, `engine_update`
    - `app_update_check`, `app_update_install`
  - Events emitted from Rust to UI: `queue:item-updated`, `queue:item-removed`, `history:changed`, `error-notifications:changed`. UI emits `analysis:cancel` to abort in-flight `analyze_url` work.
- **URL Analysis & Size Estimation (`analysis.rs` & `site_fallbacks.rs`):**
  - Runs `yt-dlp --skip-download --dump-single-json` using `--no-playlist` for single YouTube watch/short URLs and `--flat-playlist` otherwise.
  - **Fast YouTube path:** Passes `--extractor-args youtube:player_skip=js` (avoiding ~29 s QuickJS challenge execution on `qjs.exe`) with `--retries 0 --extractor-retries 0`, falling back automatically to full QuickJS execution if extraction fails or yields empty formats.
  - **Site fallbacks ([site_fallbacks.rs](src-tauri/src/engine/site_fallbacks.rs)):**
    - **TikTok:** Uses `--impersonate chrome` (cURL impersonation).
    - **Vimeo:** Resolves `player.vimeo.com/video/<id>` with `Referer: https://vimeo.com/` when login-gated and patches metadata/duration.
    - **Reddit:** Resolves shortlinks (`/s/...`), extracts the `v.redd.it` DASH/HLS manifest via `mediaembed`, fetches title/author via oEmbed and thumbnail via `embed.reddit.com`, and computes MPD duration.
    - **SoundCloud playlists:** Derives clean entry titles from URL slugs when flat playlist entries omit `title`.
  - **Estimates:** Computes `SingleEstimate` (MP3 output bitrate × duration; MP4 best video + best audio if `acodec == "none"`) and `PlaylistEstimate` (`max`/`min` totals from entry durations).
  - **Thumbnails:** Avoids YouTube placeholder `/no_thumbnail.jpg` and unverified `/s_p/.../maxresdefault.{jpg,webp}` URLs, scanning playlist entries when the top-level cover is missing.
- **Downloads, Progress & Post-Processing (`single.rs`, `queue.rs`):**
  - **Cached-info reuse:** Desktop `AnalysisCache` ([src-tauri/src/lib.rs](src-tauri/src/lib.rs)) caches single `info.json` and playlist snapshots so `run_single` can download via `--load-info-json` without re-analyzing, automatically invalidating and retrying live if cached URLs expire (e.g., HTTP 403).
  - **Continuous multi-stream progress:** Passes `before_dl:ZPF|...` (`requested_formats`) and `ZP1|...|%(info.format_id|)s`. `Lines` weights combined progress by planned stream byte sizes (or `85% / 15%` when sizes are unknown, e.g., HLS), clamps progress monotonically so estimates never jump backwards, immediately emits `Observation::PostProcessing` when the final stream finishes (since `--print` triggers `--quiet` on stdout), and sniffs `.image` files via magic bytes when muxing MP4/MP3 cover art.
  - **Output & ZIP packaging:** `zip_output.rs` stages playlist items and commits uncompressed `.zip` archives atomically.
- **Persistence & Crash Recovery (`persistence/`):**
  - SQLite (`rusqlite` bundled) stores `settings`, `queue` rows + serialized `PlaylistSnapshot` / `DownloadPaths` (`next_index` atomic progress), `history`, and `notifications`.
  - Interrupted `analyzing` / `downloading` / `postProcessing` / `packaging` items reopen cleanly as `paused` with `.part` resume support; failed runs persist error notifications before queue removal.
- **Engine & App Updaters (`engine/updater.rs`, `app_update.rs`):**
  - **Engine updater:** Downloads `yt-dlp` updates independently with SHA-256 verification and automatic probation rollback to the bundled baseline if a new `yt-dlp` crashes.
  - **App updater:** Checks GitHub Releases (`app-v<version>`); desktop verifies signed `latest.json` artifacts via Minisign, while Android checks versioned APK releases (`>=` SemVer) and opens verified `https://` APK links.

### Android Architecture (`src-tauri/gen/android/` & `engine/android_*.rs`)

- **Rust coordinator (`android_queue.rs`, `android_zip.rs`):** Manages the same queue, SQLite persistence, and `.zip` streaming state machine on Android, delegating extraction/downloads to Kotlin (`AndroidEnginePlugin.kt` → `AndroidEngineAdapter.kt` → `NativePythonBridge.kt`).
- **Python runner ([engine_runner.py](src-tauri/gen/android/app/src/main/assets/engine_runner.py)):** Runs inside embedded CPython (`arm64-v8a`) with bundled `yt-dlp`, `yt-dlp-ejs`, `FFmpeg`, and `QuickJS`. Implements the same YouTube `player_skip=js` + fallback, Vimeo/Reddit/SoundCloud fallbacks, single/playlist size estimates, continuous monotonic `ProgressTracker`, and `postProcessing` emission.
- **Foreground service & Storage:** `DownloadForegroundService.kt` displays localized progress notifications, and `MediaStoreOutput.kt` / `SafOutput.kt` publish files without legacy storage permissions on Android 10+.

---

## 4. Platform Summary

| Platform | Target / Packaging | Engine Runtime | App Updates | CI Status |
| --- | --- | --- | --- | --- |
| **Windows x64** | NSIS `.exe` + WiX `.msi` | Bundled `yt-dlp`, `ffmpeg`, `qjs` | Signed in-app (`latest.json` + Minisign) | Active (`Foundation CI`, `Desktop x64 release`) |
| **Linux x64** | `.AppImage` + `.deb` | Bundled `yt-dlp_linux.zip`, `ffmpeg`, `qjs` | AppImage: in-app Minisign; `.deb`: download link | Active (`Foundation CI`, `Desktop x64 release`) |
| **Android** | `arm64-v8a` `.apk` (API 29+) | Embedded CPython + `yt-dlp` + `ffmpeg` + `qjs` | In-Settings GitHub APK link (same keystore) | Active (`Foundation CI`, `Android release`) |
| **macOS** | `.dmg` / `.app` overlays exist (`tauri.macos-*.conf.json`) | `scripts/macos-release/build-macos-engine.sh` | Config/updater partially deferred | **Checks disabled by default (manual trigger only)** |

---

## 5. CI Workflows & macOS Checks (Disabled by Default)

### Active Automatic CI ([.github/workflows/ci.yml](.github/workflows/ci.yml))

`Foundation CI` runs automatically on every `push` and `pull_request` with three jobs:
1. **`linux`** (`ubuntu-24.04`): builds/verifies Linux engines (`build-linux-engine.sh --verify`), runs `npm run check:contracts`, `npm run build`, `npm run test:ui`, `cargo fmt --check`, and `cargo test`.
2. **`foundation`** (`windows-2025`): runs `scripts/verify-foundation.ps1` (`npm run build`, `npm run check:contracts`, `cargo test`).
3. **`android`** (`ubuntu-24.04`): checks pinned Corretto 21 + Android SDK 36 / NDK `30.0.16248370`, stages Android engine verification, runs `cargo test --lib` (`aarch64-linux-android` compile/host checks), and `unittest`.

### macOS Checks Are Disabled for Automatic Triggers — How to Activate Manually

Because macOS binaries are currently deferred due to lack of Mac hardware for testing:
- `Foundation CI` (`.github/workflows/ci.yml`) **does not run a macOS job**.
- [.github/workflows/gate-4b-runtime.yml](.github/workflows/gate-4b-runtime.yml) (`Gate 4B macOS runtime` — tests `macos-15-intel` `x86_64` and `macos-15` `arm64` engine builds, `cargo fmt --check`, `cargo test`, `npm run check:contracts`, `build`, `test:ui`) is **disabled for `push` and `pull_request`** and only listens to `on: workflow_dispatch:`.
- [.github/workflows/macos-release.yml](.github/workflows/macos-release.yml) only triggers on macOS-specific PR paths or manual `workflow_dispatch`. Furthermore, the v1 unified release verifier ([scripts/release-compliance/verify-release.py](scripts/release-compliance/verify-release.py)) currently enforces the 10-asset Windows + Linux + Android set.

**How to activate or run macOS checks manually:**

1. **Trigger a one-off run in GitHub UI:**
   Go to **Actions → `Gate 4B macOS runtime` → Run workflow**, select the branch, and click **Run workflow**.
2. **Trigger a one-off run via GitHub CLI (`gh`):**
   ```bash
   gh workflow run gate-4b-runtime.yml --ref <branch-name>
   ```
   To test signed/unsigned DMG bundling via `macos-release.yml`:
   ```bash
   gh workflow run macos-release.yml --ref <branch-name> \
     -f previous_macos_version=<lower-version> \
     -f release_tag=app-v<version> \
     -f draft_release_id=""
   ```
3. **Re-enable automatic CI on `push` / `pull_request`:**
   Edit [.github/workflows/gate-4b-runtime.yml](.github/workflows/gate-4b-runtime.yml) and add `push:` / `pull_request:` under `on:` (or add a `macos` job to [.github/workflows/ci.yml](.github/workflows/ci.yml)):
   ```yaml
   on:
     push:
     pull_request:
     workflow_dispatch:
   ```
4. **If adding full macOS release support:** Wire `#[cfg(target_os = "macos")]` paths in [src-tauri/src/app_update.rs](src-tauri/src/app_update.rs) and [src-tauri/src/lib.rs](src-tauri/src/lib.rs), use overlays [src-tauri/tauri.macos-x64.conf.json](src-tauri/tauri.macos-x64.conf.json) / [src-tauri/tauri.macos-arm64.conf.json](src-tauri/tauri.macos-arm64.conf.json), and update [scripts/release-compliance/verify-release.py](scripts/release-compliance/verify-release.py) and `README.md`.

---

## 6. Contributor & AI Agent Quickstart

### Prerequisites (pinned versions in [docs/toolchain.md](docs/toolchain.md))
- **Node.js `24.22.0`** / **npm `11.19.1`**
- **Rust `1.99.1`** (`rustfmt` installed)
- **Python 3** (for `tests/python/test_engine_runner.py`)
- **Tauri OS dependencies** (WebView2 on Windows; `libwebkit2gtk-4.1-dev` etc. on Linux)

### Standard Verification Commands

Run these before committing any change:

```bash
# 1. Shared TypeScript <-> JSON contract check
npm run check:contracts

# 2. TypeScript typecheck & Vite build
npm run build

# 3. Interactive UI tests (Vitest + Testing Library)
npm run test:ui

# 4. Android Python runner unit tests
python -m unittest tests/python/test_engine_runner.py

# 5. Rust formatting check & backend tests (Windows/Linux without bundling resources)
cargo fmt --check --manifest-path src-tauri/Cargo.toml
TAURI_CONFIG='{"bundle":{"resources":null}}' cargo test --manifest-path src-tauri/Cargo.toml --lib
TAURI_CONFIG='{"bundle":{"resources":null}}' cargo test --manifest-path src-tauri/Cargo.toml --test contract_parity --test analysis_cli --test playlist_cli
```

*(On Windows without bundled engine resources staged in `src-tauri/resources/`, set `$env:TAURI_CONFIG='{"bundle":{"resources":null}}'` when running Cargo tests, matching [Foundation CI](.github/workflows/ci.yml).)*

### Common Modification Checklists

- **Changing an IPC command or payload shape:** Update both [shared/contract.ts](shared/contract.ts) and [src-tauri/src/contract.rs](src-tauri/src/contract.rs), update [src/transport/simulator.ts](src/transport/simulator.ts) and [tests/contract-fixtures.json](tests/contract-fixtures.json) if required, and run `npm run check:contracts` + `cargo test --test contract_parity`.
- **Adding UI text or error codes:** Add entries to both [shared/i18n/en.ts](shared/i18n/en.ts) and [shared/i18n/es.ts](shared/i18n/es.ts) (enforced by TypeScript's `CatalogShape<typeof en>`).
- **Modifying `yt-dlp` extraction, progress parsing, or site fallbacks:** Update both desktop Rust (`analysis.rs` / `single.rs` / `site_fallbacks.rs`) and Android Python (`engine_runner.py`), plus unit tests in both languages.
- **Always run `cargo fmt --manifest-path src-tauri/Cargo.toml`** before pushing; `Foundation CI` fails the `linux` job on any `rustfmt` diff.
