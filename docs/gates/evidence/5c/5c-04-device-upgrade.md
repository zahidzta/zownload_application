<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 5C-04 — Physical-device clean install, release runtime, and same-key upgrade

## Result

V3 passed on 2026-11-28 with `powershell -NoProfile -File scripts/gate-5c/verify.ps1 -Case device-upgrade`.

## Device and signed release pair

- Physical device: `OnePlus BE2011` (`serial=b1c28e0d`, Android 10, `API 29`, `arm64-v8a`)
- Build fingerprint: `OnePlus/OnePlusN100TELCEL/OnePlusN100:10/QKQ1.200719.002/2302282254:user/release-keys`
- Signing certificate SHA-256 (public): `b2260319c0cad655bc1e13646005569966ba28ef307c685182fecdd85ab1d86b`
- Lower release APK (`0.0.3`, `versionCode 3`, unpublished local pair): `43,446,239` bytes, SHA-256 `5ec0047a810648426959c588352d71d4a3bce2ccc5778faf7332dafad90dafa0`
- Candidate release APK (`0.0.4`, `versionCode 4`, local): `43,446,239` bytes, SHA-256 `cd5bf40a275c2bcb85e7d3952dacf7c528b7c5a5a3755a42761a37e7db5d5f71`
- Both release APKs passed `apksigner verify --verbose --print-certs`, `aapt2 dump badging`, `arm64-v8a`-only ABI checks, zero `.aab`, and 5A-06 payload hash verification.

## Observed verification phases

1. **Phase A — Controlled FR-76 fixture & browser handoff (`AndroidAppUpdateDeviceTest`):**
   - Verified startup `app_update_check` against `http://127.0.0.1:18550/releases/latest` (`tag_name: app-v0.0.9`, `Zownload_0.0.9_arm64-v8a.apk`), confirmed 24-hour throttle preserved `checkedAt` on immediate recheck, verified **Download new APK** rendered in Settings, and verified `Intent.ACTION_VIEW` handoff (`Zownload5C: OPEN_EXTERNAL_URL` + `Zownload5C04: FR76_HANDOFF_VERIFIED`). Uninstalled debug/test packages afterward.
2. **Phase B — Clean install `0.0.3` and R8 release runtime:**
   - Clean installed `Zownload_0.0.3_arm64-v8a.apk` (`versionCode=3`, `versionName=0.0.3`, `firstInstallTime=2026-11-28 16:33:16`, non-debuggable `pkgFlags=HAS_CODE ALLOW_CLEAR_USER_DATA ALLOW_BACKUP`).
   - Verified real HTTPS GitHub Releases check in Settings (`Zownload is up to date.`), after fixing an initial release-run discovery where `reqwest`'s `rustls-platform-verifier` panicked on uninitialized Android context (replaced on Android with `fetchLatestAppRelease` via Kotlin `HttpsURLConnection`).
   - Enqueued single MP3 download (`http://127.0.0.1:18550/long.mp3`) through the real release UI, observed active foreground service notification `1001`, confirmed MediaStore Downloads publication (`_id=10199`, `_display_name=long.mp3`), verified `Redownload` entry in History, and persisted `language=es` (`Convertir`).
3. **Phase C — Same-key in-place upgrade to `0.0.4`:**
   - Upgraded in-place via `adb install -r Zownload_0.0.4_arm64-v8a.apk` (`versionCode=4`, `versionName=0.0.4`, unchanged `firstInstallTime=2026-11-28 16:33:16`, updated `lastUpdateTime=2026-11-28 16:34:50`).
   - Verified persisted Settings (`Convertir`) and History (`Volver a descargar`) survived the upgrade, re-verified real HTTPS check in `0.0.4`, and completed a post-upgrade single MP3 download (`http://127.0.0.1:18550/track-1.mp3`) with foreground notification `1001` and MediaStore output (`_id=10200`, `_display_name=track-1.mp3`, `_size=521250`).

## Limits

- Controlled media downloads (`long.mp3`, `track-1.mp3`) and the Phase A FR-76 release notice used the local loopback fixture (`scripts/gate-5c/fixture-server.py`) over `adb reverse`; live `https://api.github.com/repos/zahidzta/zownload_application/releases/latest` was exercised in Phases B and C against the published `app-v0.0.2` release (`Zownload is up to date.`).
- Physical device proof ran on Android 10 (`OnePlus BE2011`, API 29); API 24–28 MediaStore Downloads limitation remains documented and deferred.
