<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 5B Task 5B-08 Evidence: Integrated Device Acceptance & Large-Playlist Storage Proof

## Device & Build Under Test
- **Device under test:** Physical `CUBOT P90` (`serial=P90260624026832`, Android 15 / API `35`, `arm64-v8a`)
- **Build fingerprint:** `CUBOT/P90_EEA/P90:15/AP3A.240905.015.A2/2026352:user/release-keys`
- **WebView package:** `com.google.android.webview` (`157.0.8103.52`)
- **Debug APK SHA-256:** `57092fbca4a1bd5b99903f4e8961a30bde2e95e9673b024aa9aba5c96d002910` (kept local under `src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk`; not committed or attached)
- **Instrumentation Test APK SHA-256:** `02ba2531fc9a9aa4923a424926feeef58ae8262a0270eda98426cacebfd96230` (kept local; not committed or attached)

## Focused Fixes Landed in 5B-08
- `src-tauri/gen/android/app/src/main/assets/engine_runner.py`: Set `options["extract_flat"] = "in_playlist"` in `analyze()` to match desktop `--flat-playlist` (`src-tauri/src/engine/analysis.rs`), so a single unavailable/404 entry inside a mixed playlist no longer aborts playlist analysis before downloading.
- `src-tauri/gen/android/app/src/androidTest/java/com/zownload/app/HomeAndRecreationProductionDeviceTest.kt`: Updated foreground return from `context.startActivity` to `am start -n com.zownload.app/.MainActivity -f 0x34000000` (with `wm dismiss-keyguard`) to satisfy Android 15 Background Activity Launch rules.
- `src-tauri/gen/android/app/src/androidTest/java/com/zownload/app/DeviceTestHelpers.kt`: Hardened `awaitBridge` to wait for a non-blank WebView URL and retry short `evaluateJavascript` probes across cold starts.
- `scripts/gate-5b/fixture-server.py`, `src-tauri/gen/android/app/src/androidTest/java/com/zownload/app/LargePlaylistStorageDeviceTest.kt`, and `scripts/gate-5b/verify.ps1`: Added the rights-cleared large mixed-playlist ZIP and sequential ZIP-off fixtures plus the integrated `-Case device-acceptance` runner requiring physical API `35` `arm64-v8a`.

## Integrated Verification Results (2026-11-28)
Command: `powershell -NoProfile -File scripts/gate-5b/verify.ps1 -Case device-acceptance` — **PASS**

- **Unit & compile pre-checks:**
  - `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib android_`: `12 passed; 0 failed` (`0.19s`).
  - `:app:testArmDebugUnitTest`: passed.
  - `:app:compileArmDebugAndroidTestKotlin`, `npm run android:debug`, and `:app:assembleUniversalDebugAndroidTest`: passed.
- **`[1/7]` MediaStore Single Output (`5B-02`):**
  - `MediaStoreOutputDeviceTest#mp3AndMp4ArePublishedWithNumberedCollisionsAndNoPartialRows`: `OK (1 test)` (`0.494s`).
- **`[2/7]` MediaStore ZIP Output (`5B-03`):**
  - `MediaStoreZipOutputDeviceTest#pendingMediaStoreZipSupportsSeekableRwCollisionsAndCleanup`: `OK (1 test)` (`0.293s`).
  - `MediaStoreZipOutputDeviceTest#playlistZipDownloadsEndToEndThroughMediaStoreWithZeroLeftoverWorkFiles`: `OK (1 test)` (`56.211s`).
- **`[3/7]` Production Foreground Service (`5B-04`):**
  - `ForegroundServiceProductionDeviceTest#dataSyncServiceStartsShowsProgressStopsOnPauseAndIdleWithZeroActions`: `OK (1 test)` (`33.373s`).
- **`[4/7]` Recents Removal & Process Death Recovery (`5B-05` — AC-32, AC-33):**
  - Phase 1 (`recentsRemovalPausesQueueAndStopsService`) + active notification/process absence check + Phase 2 (`verifyPausedAfterRecentsAndCleanUp`): `OK (1 test)` (`4.552s`).
  - Phase 1 (`startDownloadForProcessDeath` + `am force-stop com.zownload.app`) + Phase 2 (`verifyProcessDeathRestoreAndContinue`): `OK (1 test)` (`25.148s`), confirming HTTP `range=bytes=` resume after reopening paused.
- **`[5/7]` Home Continuation & Activity Recreation (`5B-06` — AC-31, AC-34):**
  - `HomeAndRecreationProductionDeviceTest#homeContinuationAdvancesNotificationAndCompletesAfterReturning`: `OK (1 test)` (`238.172s`) — `HOME_WINDOW_OK samples=12 sqlStart=2.357886 sqlEnd=75.388725 notifStart=2 notifEnd=75`, then clean return and completion.
  - `HomeAndRecreationProductionDeviceTest#recreatedActivityRestoresQueueAndReceivesLiveEventsWithoutDuplicates`: `OK (1 test)` (`105.245s`) — `BEFORE_RECREATE pid=10865 domCount=2 domPercent=1 activeOps=true` -> `AFTER_RECREATE pid=10865 domCount=2 domPercent=1 activeOps=true` -> `LIVE_EVENT_AFTER_RECREATE domCount=2 domPercent=2`, single `/recreate-long.mp3` download GET sequence.
- **`[6/7]` Android 15 Foreground Service Timeout (`5B-07` — AC-35):**
  - `ForegroundTimeoutProductionDeviceTest#android15SystemTimeoutPausesQueueAndPreservesPart`: `OK (1 test)` (`59.798s`) with `device_config put activity_manager data_sync_fgs_timeout_duration 15000`:
    - `ZownloadFgs`: `SERVICE_STARTED type=dataSync startId=1` -> `SERVICE_TIMEOUT startId=1 type=1` -> `SERVICE_STOPPED timedOut=true`
    - `Zownload5B07`: `TIMEOUT_ACTIVE item=81234361-c5e0-4988-af3a-4ccc7f497824 bytes=127160 prefix=9d2dfbdf6209954582ee00531bea6e0882d81f411600b537b270cf2d666839da system=true` -> `TIMEOUT_PAUSED ... bytes=535790` -> `TIMEOUT_REOPENED ... status=paused`
    - Explicit `resume_download` restarted `DownloadForegroundService`, issued HTTP `range=bytes=`, and completed (`SERVICE_STOPPED timedOut=false`).
    - Post-run check confirmed `data_sync_fgs_timeout_duration` restored to `null`.
- **`[7/7]` Large Mixed Playlist Bounded Storage & Sequential ZIP-off (`5B-08` — AC-13, AC-14, AC-15, AC-16, NFR-04):**
  - `LargePlaylistStorageDeviceTest#largeMixedPlaylistZipStaysStorageBoundedAndVerifiesAllStoredEntries`: `OK (1 test)` (`22.521s`):
    - `LARGE_ZIP_METRICS item=068c103b-0258-48f1-8e61-f778a7db69b8 samples=1186 peakDirs=1 peakCacheFiles=4 peakCacheBytes=2004346 peakZipMetaBytes=1598 publishedBytes=24024360 entries=12`
    - 13-entry mixed RSS playlist (12 valid ~2 MB entries including duplicate `repeat-track.mp3` + 1 HTTP `404` missing entry): persisted `playlist_summary:12:1`, published `24,024,360`-byte `application/zip` (`IS_PENDING=0`) in public Downloads with 12 `STORED` CRC-verified entries (`track-01.mp3`..`track-10.mp3`, `repeat-track.mp3`, `repeat-track (1).mp3`), zero leftover cache/work files, and peak cache (`2,004,346` bytes) under 8.4% of the published archive.
  - `LargePlaylistStorageDeviceTest#sequentialPlaylistZipOffPublishesIndividualFilesWithCollisionAndZeroLeftovers`: `OK (1 test)` (`12.524s`):
    - `SEQUENTIAL_ZIPOFF_OK item=100f7275-0755-4f1f-9cbc-9d2d01ae7668 files=3 names=seq-alpha (1).mp3,seq-alpha.mp3,seq-beta.mp3`
    - Verified 3 individual `audio/mpeg` `IS_PENDING=0` Downloads outputs with collision numbering and zero leftover work files.

## Host Foundation Verification
- `cargo fmt --check --manifest-path src-tauri/Cargo.toml`: **PASS**
- `npm run check:contracts`: **PASS**
- `npm run build`: **PASS** (47 modules transformed)
- `npm run test:ui`: **PASS** (13 test files, 64 tests passed)
- `git diff --check`: **PASS**

## Fixture Rights
- All Gate 5B media fixtures (`/long.mp3`, `/long-timeout.mp3`, `/recreate-long.mp3`, `/home-long.mp3`, `/playlist.xml`, `/large-playlist.xml`, `/sequential-playlist.xml`) are deterministically synthesized in `scripts/gate-5b/fixture-server.py` as silent MPEG-1 Layer 3 128 kbps frames (`GPL-3.0-or-later`, `2026 zahidzta`). Zero third-party copyrighted media was used.

## Scope Limitations & OEM Note
- Media delivery used a local loopback (`127.0.0.1:18550`) HTTP fixture server tunneled via `adb reverse` rather than live public sites, and ran against a debug APK rather than a signed release APK.
- Lifecycle triggers used instrumentation/ADB mechanisms (`finishAndRemoveTask()`, `am force-stop`, `MainActivity.recreate()`, and `device_config put activity_manager data_sync_fgs_timeout_duration 15000` restored to `null`).
- **MediaTek DuraSpeed OEM observation (`CUBOT P90`):** When MediaTek DuraSpeed (`com.mediatek.duraspeed`, `PolicyLevel: 6`) was active without `com.zownload.app` in its `AppWhitelist`, running `am force-stop` caused DuraSpeed to add `com.zownload.app` to its `suppress list`, which blocked WebView's `SandboxedProcessService0` from launching (`process is bad`). Enabling Zownload in the device's DuraSpeed settings (`AppWhitelist: [org.telegram.messenger, com.zownload.app]`) cleared the suppression and allowed all seven suites to pass.
- MediaStore Downloads output targets Android 10+ (API 29+); API 24–28 Downloads output remains unresolved, and the separate [5A-06 Android distribution blocker](../5a/5a-06-package-provenance.md) remains open.
