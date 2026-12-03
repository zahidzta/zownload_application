<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 6B-07 — Manual Per-Artifact Install/Update Matrix and Keystore Drill

- **Task:** `6B-07`
- **Date:** `2026-12-02`
- **Requirement:** `PROJECT.md:637-642`, `AC-20`–`AC-29`, [toolchain.md](../../../toolchain.md)

## 1. Per-Artifact Manual Verification Matrix (Owner Verified `2026-12-02`)

Following Gate OPT (`OPT-01`–`OPT-12`), the owner manually verified all three v1 platform artifact sets on `2026-12-02` with zero P0/P1 regressions:

| Platform & Artifact | Source Build / Size | Manual Check Scope | Outcome |
|---|---|---|---|
| **Windows x64 NSIS (`.exe`) & WiX (`.msi`)** | `windows-x64-installers` from PR `#165` CI run `46801109354` (`47,376,204` B combined zip) + CI upgrade review [46341809854](https://github.com/zahidzta/zownload_application/actions/runs/46341809854) (`0.0.4` -> `0.0.5`) | Clean install, analyze/download, clean shutdown, and controlled upgrade behavior | `PASS` (owner verified `2026-12-02`) |
| **Linux x64 `.AppImage` & `.deb`** | `Zownload_0.0.5_amd64.AppImage` (`125,315,576` B) & `Zownload_0.0.5_amd64.deb` (`47,084,844` B) from PR `#165` CI run `46801109354` | Clean install/launch, download, shutdown, and Linux package behavior | `PASS` (owner verified `2026-12-02`) |
| **Android `arm64-v8a` APK (`OnePlus BE2011`)** | Signed release APK `app-universal-release.apk` (`25,069,572` B), cert SHA-256 `b2260319c0cad655bc1e13646005569966ba28ef307c685182fecdd85ab1d86b` | Clean install/upgrade on physical `OnePlus BE2011`, analyze/download, and lifecycle behavior | `PASS` (owner verified `2026-12-02`) |

## 2. Off-Machine Encrypted Keystore Backup & `keytool` Readability Drill

- **Date:** `2026-12-02`
- **Procedure:** Per [toolchain.md](../../../toolchain.md), the owner stored an off-machine encrypted backup of `zownload-release.keystore` and `signing.properties` outside the repository and ran `keytool -list -v -keystore <backup-copy> -alias zownload-release`.
- **Observed Result:** `PASS` — the backup copy unlocked cleanly and matched the pinned signing certificate fingerprint:
  `B2:26:03:19:C0:CA:D6:55:BC:1E:13:64:60:05:56:99:66:BA:28:EF:30:7C:68:51:82:FE:CD:D8:5A:B1:D8:6B`
- **Git hygiene:** Zero keystores, signing passwords, or `keystore.properties` files are tracked in Git.

## 3. Related Rehearsal & Optimization Evidence

- `app-v0.0.5` prerelease rehearsal & CI signing verification: [6b-06-rehearsal-release.md](6b-06-rehearsal-release.md)
- Post-OPT artifact size reductions & owner acceptance: [Gate OPT checkpoint](../opt/checkpoint.md)

## 4. Verification (`V6`)

- Command: `powershell -NoProfile -File scripts/gate-6b/verify.ps1 -Case install-matrix`
- Result: `PASS` (`6b-07-install-update-matrix.md` verified for Windows NSIS `.exe` & WiX `.msi`, Linux `.AppImage` & `.deb`, Android `OnePlus BE2011`, `keytool` backup drill, pinned certificate fingerprint, relative links, and `git diff --check`).
