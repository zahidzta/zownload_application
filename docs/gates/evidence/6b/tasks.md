<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 6B task evidence

- **Completed 6B-01:** Recorded Gate 6A acceptance, archived Gate 6A task entries, recorded post-v1 macOS deferral, and drafted the accepted Gate 6B plan (V0–V7); V0 passed; commit `9be557b`; [Gate 6B plan](../../gate-6b.md).
- **Completed 6B-02:** Aligned `PROJECT.md`, `docs/PROJECT-INDEX.md`, and `release-android.py` to the 10-asset v1 allowlist with macOS deferred post-v1; V1 passed; commit `9449f33`; [6B-02 evidence](6b-02-scope-macos-defer.md).
- **Completed 6B-03:** Enabled CI-signed `arm64-v8a` APK release in `android-release.yml` and added unified 10-asset `verify-release.py` (`AC-23`); V2 passed; commit `ec2cb32`; [6B-03 evidence](6b-03-release-ci.md).
- **Completed 6B-04:** Audited transitive npm/Cargo/Android licenses (0 unresolved), refreshed `docs/THIRD-PARTY-NOTICES.md`, added deterministic `build-compliance-bundle.py`, and recorded owner pre-public legal/MS runtime sign-off (`AC-36`); V3 passed; commit `ca172e9`; [6B-04 evidence](6b-04-legal-compliance.md).
- **Completed 6B-05:** Finalized `README.md` install/legal/compliance guide and added `docs/SUPPORT.md` with exact per-OS `<app_data>/logs/zownload.log` paths; V4 passed; commit `005af8c`; [6B-05 evidence](6b-05-docs-support.md).
- **Completed 6B-06:** Published `app-v0.0.5` prerelease (10/10 assets verified) and `compliance-v0.0.5` compliance bundle, and passed `windows-install-review.yml` (`0.0.4 -> 0.0.5`); V5 passed; commit `205f489`; [6B-06 evidence](6b-06-rehearsal-release.md).
- **Completed Gate OPT (`OPT-01`–`OPT-13`):** Reduced artifact sizes (`-16.9%` AppImage, `-37.3%` `.deb`, `-42.8%` APK, `-35.5%` combined Windows archive) and accelerated URL analysis (`yt-dlp` onedir, app-private cache, cached `info_dict`/playlist snapshots); accepted by owner on 2026-12-02 (Option A); commits `04ba205`–`d5987df`; [Gate OPT checkpoint](../opt/checkpoint.md).
- **Completed 6B-07:** Recorded owner manual install/download/upgrade verification across Windows NSIS/MSI, Linux AppImage/deb, and Android `OnePlus BE2011`, plus the off-machine encrypted keystore backup and `keytool` readability drill; V6 passed on `task-6b-02-08`; [6B-07 evidence](6b-07-install-update-matrix.md).
- **Completed 6B-08:** Consolidated `AC-01`–`AC-36` traceability, closed pre-public legal/MS runtime gates per owner approval, bumped app version to `1.0.0`, and prepared Gate 6B checkpoint on `task-6b-02-08`; V7 passed; [checkpoint](checkpoint.md).
