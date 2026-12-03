<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 6B-05 — Release README and User Support Documentation

- **Task:** `6B-05`
- **Specification refs:** `PROJECT.md:196-211,303-308,626-629,800`

## Summary of Changes

1. **[README.md](../../../../README.md):**
   - Removed stale pre-release / `0.0.1` draft / `5A-06` blocker / experimental-Android wording.
   - Documented exact v1 targets (**Windows x64**, **Linux x64**, **Android `arm64-v8a`**) and explicitly noted **macOS deferred post-v1** (iOS excluded).
   - Covered all Section 8.6 install steps and warnings: Windows NSIS `.exe` + WiX `.msi` (unsigned SmartScreen **More info → Run anyway**, WebView2 bootstrapper Internet requirement, signed updater); Linux `.AppImage` (executable bit, `libfuse2`/`libfuse2t64`, signed updater) + `.deb` (admin prompt, direct-link update); Android `arm64-v8a` (API 29+ MediaStore/SAF, **Install unknown apps**, Play Protect **More details → Install anyway**, same-keystore rule + pinned SHA-256 `b2260319c0cad655bc1e13646005569966ba28ef307c685182fecdd85ab1d86b`).
   - Added zero-telemetry privacy notice, copyright/terms-of-service disclaimer, `GPL-3.0-or-later` license link, `docs/THIRD-PARTY-NOTICES.md`, dedicated `compliance-v<version>` release pointer, confirmed desktop screenshot, and `docs/SUPPORT.md` link.
2. **[docs/SUPPORT.md](../../../SUPPORT.md):**
   - Documented zero-telemetry local diagnostics, 3-file × 2 MiB rotation (`zownload.log`, `zownload.log.1`, `zownload.log.2`), automatic credential/URL/flag redaction, and exact per-OS `<app_data>/logs/zownload.log` paths (`%LOCALAPPDATA%\com.zownload.app\logs\zownload.log`, `$XDG_DATA_HOME/com.zownload.app/logs/zownload.log` / `~/.local/share/com.zownload.app/logs/zownload.log`, `/data/user/0/com.zownload.app/logs/zownload.log` / `/data/data/com.zownload.app/logs/zownload.log`).
   - Added Windows, Linux, Android, queue/engine-fallback troubleshooting, and a bug-report checklist.

## Verification (`V4`)

- Command: `powershell -NoProfile -File scripts/gate-6b/verify.ps1 -Case docs`
- Result: `PASS` (all relative Markdown links and images in `README.md`, `docs/SUPPORT.md`, and this evidence file resolve; all Section 8.6 warnings, exact log paths, and legal notices present; zero stale `0.0.1`/`5A-06`/experimental strings; `git diff --check` passed).
