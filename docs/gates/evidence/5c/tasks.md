<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 5C task evidence

- **Completed 5C-01:** Drafted Gate 5C plan, verification matrix (V0–V5), and six-session budget; owner accepted plan and four decisions on 2026-11-28; commits `0ad0248`, `d64e8ff`; [plan](../../gate-5c.md).
- **Completed 5C-02:** Created external PKCS12 release keystore (`C:\Users\zahid\zownload-signing\zownload-release.keystore`), wired Gradle release signing and R8 keep rules, documented backup procedure, and verified signed `arm64-v8a` release APK (`V1` pass); commit `3c7d0be`; [evidence](5c-02-release-apk.md).
- **Completed 5C-03:** Implemented Android 24h-throttled GitHub Releases APK discovery, en/es **Download new APK** UI copy, and `Intent.ACTION_VIEW` browser handoff (`V2` pass); commit `55e41e7`; [evidence](5c-03-app-update.md).
- **Completed 5C-04:** Fixed Android HTTPS release fetch via Kotlin `HttpsURLConnection` and passed FR-76 fixture handoff, `0.0.3` clean install, and `0.0.4` same-key upgrade preserving Settings/History on physical `OnePlus BE2011` API 29 (`V3` pass); commit `9311dfd`; [evidence](5c-04-device-upgrade.md).
- **Completed 5C-05:** Added read-only Android release guard workflow, strict `Zownload_<version>_arm64-v8a.apk` allowlist, certificate pinning, and 5A-06 payload provenance checks (`V4` pass, zero CI APK uploads); commit `400d980`; [evidence](5c-05-release-workflow.md).
- **Completed 5C-06:** Documented Android `arm64-v8a` sideload, Play Protect, and same-keystore steps in `README.md`, consolidated AC-20/AC-22/AC-23/AC-36 compliance evidence, and prepared Gate 5C checkpoint (`V5` pass); [checkpoint](checkpoint.md).
