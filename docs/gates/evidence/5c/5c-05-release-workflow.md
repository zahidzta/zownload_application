<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 5C-05 — Android release workflow, allowlist guard, and provenance verification

## Result

V4 passed locally on 2026-11-28 with `powershell -NoProfile -File scripts/gate-5c/verify.ps1 -Case release-workflow`.

## Added artifacts

- [`.github/workflows/android-release.yml`](../../../../.github/workflows/android-release.yml): read-only (`contents: read`) pull-request and owner-gated `workflow_dispatch` guard running `scripts/gate-5c/test-release-android.py`, verifying `scripts/gate-5c/release-config.json`, and enforcing the open 5A-06 Android distribution blocker (zero APK uploads to CI artifacts or draft releases).
- [`scripts/gate-5c/release-android.py`](../../../../scripts/gate-5c/release-android.py): enforces exact canonical filename `Zownload_<version>_arm64-v8a.apk`, `apksigner verify` certificate SHA-256 pinning, `arm64-v8a`-only native library allowlist, 5A-06 payload & `python-runtime.zip` hash verification, and unchanged desktop assets / `latest.json`.
- [`scripts/gate-5c/test-release-android.py`](../../../../scripts/gate-5c/test-release-android.py): unit and real-APK verification suite covering valid assets and rejection of `.aab`, `.sig` on APK, extra ABIs (`armeabi-v7a`), wrong certificate SHA-256, tampered APK bytes, mismatched 5A-06 payload hashes, and mutated `latest.json`.

## Verification summary (V4)

- Ran 3 synthetic allowlist/provenance unit tests (`test_stage_accepts_single_arm64_apk_and_rejects_aab_or_extra_files`, `test_release_allowlist_preserves_desktop_assets_and_latest_json`, `test_synthetic_apk_rejects_extra_abi_and_payload_hash_mismatch`) — all passed.
- Verified real local signed `Zownload_0.0.4_arm64-v8a.apk` (`43,446,239` bytes) against `apksigner.bat`, pinned certificate SHA-256 `b2260319c0cad655bc1e13646005569966ba28ef307c685182fecdd85ab1d86b`, and 5A-06 manifest hashes, and verified rejection of wrong certificate SHA-256 and tampered APK bytes.
- Verified `.github/workflows/android-release.yml` contains no `upload-artifact` or `gh release upload` steps and never echoes signing secrets.
