<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 5C-03 — Android stable GitHub release check and APK link handoff (FR-76)

## Result

V2 passed on 2026-11-28 with `powershell -NoProfile -File scripts/gate-5c/verify.ps1 -Case app-update`.

## Implemented behavior

- **Rust app-update discovery (`src-tauri/src/app_update.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/commands/mod.rs`):**
  - Enabled `app_update_check` and `app_update_install` for `target_os = "android"` without adding `tauri_plugin_updater` or any new dependencies.
  - Queries GitHub `releases/latest` at most once per 24 hours (`app-update.json`, separate from engine updates), enforces stable `app-v<major>.<minor>.<patch>` semver tags, rejects drafts, prereleases, `.aab` assets, wrong-ABI APKs, multiple-APK releases, and untrusted URLs, and selects only `Zownload_<version>_arm64-v8a.apk` over `https://github.com/zahidzta/zownload_application/releases/download/...`.
  - Release builds hard-code `https://api.github.com/repos/zahidzta/zownload_application/releases/latest`; debug builds optionally allow a local loopback fixture URL via `app-update-fixture-url.txt` for controlled device testing (`5C-04`).
  - Android GitHub Releases HTTPS fetch runs through `fetchLatestAppRelease` in `AndroidEnginePlugin.kt` (`HttpsURLConnection` with Android's system trust store, 30s timeout, and 512 KiB read cap), avoiding `rustls-platform-verifier` uninitialized-context panics in `reqwest` on Android without adding dependencies. Older releases without Android APKs (such as `app-v0.0.2`) report up-to-date rather than a missing-asset error.
- **Kotlin browser handoff (`src-tauri/gen/android/app/src/main/java/com/zownload/app/AndroidEnginePlugin.kt`, `src-tauri/src/engine/android.rs`):**
  - Added `openExternalUrl` command validating the exact `https://github.com/zahidzta/zownload_application/releases/download/app-v<version>/Zownload_<version>_arm64-v8a.apk` URL pattern and launching `Intent.ACTION_VIEW` with `Intent.CATEGORY_BROWSABLE`. Zero `REQUEST_INSTALL_PACKAGES` or silent installation added.
- **UI and i18n (`src/components/SettingsShell.tsx`, `shared/i18n/en.ts`, `shared/i18n/es.ts`):**
  - Renders **Download new APK** (`en`) / **Descargar nuevo APK** (`es`) on Android only when `updateAvailable` is true, keeping desktop **Update Zownload** / **Actualizar Zownload** unchanged.

## Verification summary (V2)

- `npm run check:contracts`: passed.
- `npm run build`: passed (`tsc --noEmit && vite build`).
- `npm run test:ui`: 65 passed (including Android en/es **Download new APK** / **Descargar nuevo APK** and desktop non-regression in `tests/interactive/settings.test.tsx`).
- `cargo fmt --check --manifest-path src-tauri/Cargo.toml`: passed.
- `cargo test --manifest-path src-tauri/Cargo.toml`: 103 unit tests + integration suites passed (including `app_update::tests::android_release_selection_accepts_single_arm64_apk_and_rejects_invalid_releases` and `android_loopback_release_api_fetches_and_validates_apk_json`, with `TAURI_CONFIG={"bundle":{"resources":null}}` for absent Windows resources).
- `cargo check --manifest-path src-tauri/Cargo.toml --target aarch64-linux-android`: passed.
- `gradlew.bat :app:testArmDebugUnitTest`: passed (including `AndroidReleaseUrlTest`).
