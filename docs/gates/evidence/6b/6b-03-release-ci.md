<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 6B-03 — Android CI Signed APK Release and Unified 10-Asset Verifier (`AC-23`)

- **Task:** `6B-03`
- **Requirement:** `AC-23`

## Summary of Changes

1. **Unified 10-asset release verifier ([scripts/gate-6b/verify-release.py](../../../../scripts/gate-6b/verify-release.py) & [test-verify-release.py](../../../../scripts/gate-6b/test-verify-release.py)):**
   - Enforces exact 10-asset v1 allowlist (`Zownload_<v>_x64-setup.exe(.sig)`, `Zownload_<v>_x64_en-US.msi(.sig)`, `Zownload_<v>_amd64.AppImage(.sig)`, `Zownload_<v>_amd64.deb(.sig)`, `latest.json`, `Zownload_<v>_arm64-v8a.apk`) across `draft`, `prerelease`, and `published` states.
   - Explicitly rejects missing assets, macOS assets (`.dmg`, `.app.tar.gz`, `darwin-*` keys), `.aab`, compliance/source bundles, unsupported formats, and disallowed Android ABIs.
   - Verifies `latest.json` platform keys (`windows-x86_64`, `windows-x86_64-msi`, `windows-x86_64-nsis`, `linux-x86_64`), direct `.deb` download URL, Minisign signatures + 1-byte tamper rejection, and Android APK ZIP layout + `apksigner` SHA-256 fingerprint.
2. **Android CI release workflow ([.github/workflows/android-release.yml](../../../../.github/workflows/android-release.yml)):**
   - Removed the obsolete `5A-06` distribution blocker guard (closed by the owner on 2026-11-28).
   - Added `owner-android-draft-release` (`ubuntu-24.04`) using the four `ZOWNLOAD_ANDROID_KEYSTORE_*` secrets, pinned Corretto 21 / Android SDK 36 / NDK r30 / Rust 1.99.1 / Node 24.22.0, full source-pinned engine staging, `.aab` rejection, `apksigner` verification against `b2260319c0cad655bc1e13646005569966ba28ef307c685182fecdd85ab1d86b`, guaranteed `if: always()` keystore shredding/cleanup, and single-APK upload preserving `latest.json`.
   - Added `owner-v1-release-verify` running `verify-release.py verify-github` with Minisign and `apksigner`.
3. **Cross-platform staging fix ([scripts/gate-5a/stage-android-package.ps1](../../../../scripts/gate-5a/stage-android-package.ps1)):** Replaced hardcoded Windows backslash path separators with `[System.IO.Path]::DirectorySeparatorChar` so Android CI staging works on `ubuntu-24.04`.

## Verification (`V2`)

- Command: `powershell -NoProfile -File scripts/gate-6b/verify.ps1 -Case release-ci`
- Result: `PASS` (`test-verify-release.py` and `test-release-android.py` passed; workflow YAML/policy checks, tracked-secret checks, link checks, and `git diff --check` passed).
