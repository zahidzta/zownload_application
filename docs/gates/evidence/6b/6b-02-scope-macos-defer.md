<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 6B-02 — v1 Scope Alignment and 10-Asset Allowlist (macOS Deferred Post-v1)

- **Task:** `6B-02`
- **Owner decision:** macOS deferred out of v1 on 2026-11-29 (no Mac testing hardware available); existing macOS code and `.github/workflows/macos-release.yml` remain dormant for future work.

## Aligned Specification and Allowlist

1. **[PROJECT.md](../../../../PROJECT.md):** Kept at exact 827 lines with all Section headings intact; updated Overview (`37`, `44`), `NFR-09` (`208`), Section 8.6 (`291`, `296`, `299`, `301`, `305`), `D-22` (`385`), Section 18 (`639`), `AC-22`/`AC-23` (`676-677`), Open Questions (`715`, `716`, `721`), and Appendix A (`780`, `785`, `800`) to specify the **10-asset v1 allowlist** and post-v1 macOS deferral.
2. **[docs/PROJECT-INDEX.md](../../../PROJECT-INDEX.md):** Aligned summary lines (`8`, `15`, `89-91`) with post-v1 macOS deferral while keeping the 827-line map accurate.
3. **[scripts/gate-5c/release-android.py](../../../../scripts/gate-5c/release-android.py)** & **[scripts/gate-5c/test-release-android.py](../../../../scripts/gate-5c/test-release-android.py):** Removed the six macOS assets from `desktop_asset_names()` (now 9 desktop assets), added `v1_asset_names()` (10 assets), and added negative tests rejecting `.dmg`, `.app.tar.gz`, `armeabi-v7a`, and `SHA256SUMS.txt`.
4. **Dormant macOS workflow retained:** [.github/workflows/macos-release.yml](../../../../.github/workflows/macos-release.yml) remains unmodified and dormant (`pull_request` + manual `workflow_dispatch` only).

## Exact 10-Asset v1 Release Allowlist (`app-v<version>`)

- `Zownload_<version>_x64-setup.exe`
- `Zownload_<version>_x64-setup.exe.sig`
- `Zownload_<version>_x64_en-US.msi`
- `Zownload_<version>_x64_en-US.msi.sig`
- `Zownload_<version>_amd64.AppImage`
- `Zownload_<version>_amd64.AppImage.sig`
- `Zownload_<version>_amd64.deb`
- `Zownload_<version>_amd64.deb.sig`
- `latest.json`
- `Zownload_<version>_arm64-v8a.apk`

## Verification (`V1`)

- Command: `powershell -NoProfile -File scripts/gate-6b/verify.ps1 -Case scope-macos-defer`
- Result: `PASS` (`test-release-android.py` 3/3 passed; `PROJECT.md` 827-line/heading alignment, dormant macOS workflow, YAML syntax, link checks, and `git diff --check` passed; Gate 6A `checkpoint` regression passed).
