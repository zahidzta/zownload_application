<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 6B-04 — Legal Compliance, Transitive License Audit, and MS Runtime Dossier (`AC-36`)

- **Task:** `6B-04`
- **Requirement:** `AC-36` (and Open Question 11)
- **Project license:** `GPL-3.0-or-later` ([LICENSE](../../../../LICENSE))

## 1. Transitive Application Dependency Audit

Audited automatically via `python3 scripts/gate-6b/build-compliance-bundle.py audit-licenses`:

### 1.1 npm (`package-lock.json`)
- **Total packages:** `195` (`8` runtime dependencies, `187` devDependencies), **`0` unresolved**.
- **Runtime packages (`8`):** `MIT` (`6`), `Apache-2.0 OR MIT` (`1`), `MIT OR Apache-2.0` (`1`).
- **Build/test devDependencies (`187`):** `MIT` (`115`), `Apache-2.0` (`25`), `MPL-2.0` (`24` — `lightningcss` & platform packages used only by Tailwind CSS v4 at build time), `Apache-2.0 OR MIT` (`12`), `ISC` (`3`), `BSD-2-Clause` (`2`), `BSD-3-Clause` (`2`), `MIT-0` (`2`), `BlueOak-1.0.0` (`1`), `CC0-1.0` (`1`).

### 1.2 Rust / Cargo (`src-tauri/Cargo.lock`)
- **Total crates:** `502` across `33` SPDX license expressions, **`0` unresolved**.
- **Zownload crate:** `GPL-3.0-or-later` (`1`).
- **Permissive crates:** `494` (`MIT`, `Apache-2.0`, `BSD-3-Clause`, `ISC`, `Zlib`, `Unicode-3.0`, `Unlicense`, `0BSD`, `CC0-1.0`, `CDLA-Permissive-2.0`, `Apache-2.0 WITH LLVM-exception`, and combinations thereof).
- **Dual-licensed with weak copyleft option (`2`):** `r-efi 5.3.0`, `r-efi 6.0.0` (`MIT OR Apache-2.0 OR LGPL-2.1-or-later` — permissive `MIT`/`Apache-2.0` option applies cleanly).
- **Weak-copyleft (`5`, `MPL-2.0`):** `cssparser 0.37.0`, `cssparser-macros 0.7.1`, `dtoa-short 0.3.5`, `option-ext 0.2.0`, `selectors 0.38.0` (compatible with `GPL-3.0-or-later` under MPL-2.0 §3.3).

### 1.3 Android / Kotlin / Gradle (`arm64ReleaseRuntimeClasspath`)
- **Machine-readable inventory:** [android-runtime-licenses.json](android-runtime-licenses.json) (resolved from `:app:dependencies --configuration arm64ReleaseRuntimeClasspath` against Gradle POMs and AAR `META-INF` notices).
- **Maven artifacts (`79`):** `Apache-2.0` (`79/79`; `com.fasterxml.jackson.core:jackson-core:2.15.3` also bundles MIT `FastDoubleParser` and BSD-2-Clause `bigint` notices in `META-INF/`).
- **Tauri Android modules (`2`):** `:tauri-android` (`tauri 2.12.4`) and `:tauri-plugin-dialog` (`tauri-plugin-dialog 2.7.3`) — both `Apache-2.0 OR MIT`.
- **Unresolved gaps:** `0`.

## 2. Bundled Engine & Relinking Compliance Matrix

| Platform | Engine Components & Effective Licenses | Compliance Bundle Contents (`compliance-v<version>`) |
|---|---|---|
| **Windows x64** | `yt-dlp.exe` (`GPL-3.0-or-later` combined work; PyInstaller bootloader exception; EJS `Meriyah ISC`, `Astring MIT`; 45 embedded `THIRD_PARTY_LICENSES.txt` entries), `ffmpeg.exe`/`ffprobe.exe` (`LGPL-2.1-or-later`, `CONFIG_GPL=0`, `CONFIG_NONFREE=0`, LAME `3.100` encoder-only, zlib `1.3.2`), `qjs.exe` (`MIT`), MinGW-w64 runtime (`COPYING.MinGW-w64-runtime.txt`) | `zownload-<v>-notices-and-recipes.tar.gz`, `zownload-<v>-compliance-manifest.json`, corresponding sources (`yt-dlp.tar.gz`, `yt_dlp_ejs`, `quickjs`, `ffmpeg`, `lame`, `zlib`), Windows LGPL relinking objects & build commands, `SHA256SUMS.txt` |
| **Linux x64** | `yt-dlp_linux` (`GPL-3.0-or-later` combined work), `ffmpeg`/`ffprobe` (`LGPL-2.1-or-later`, `CONFIG_GPL=0`, `CONFIG_NONFREE=0`, LAME `3.100` encoder-only, zlib `1.3.2`), `qjs` (`MIT`) | Same notices, corresponding sources, Linux build/link recipes, Linux LGPL relinking objects, `SHA256SUMS.txt` |
| **Android `arm64-v8a`** | CPython `3.14.10` (`PSF-2.0`) + 6 native deps (`bzip2`, `libffi`, `OpenSSL 3.5.9`, `SQLite 3.53.4`, `xz/liblzma 5.4.6`, `zstd 1.5.7`) + 9 Python packages (incl. `mutagen GPL-2.0-or-later`, `certifi MPL-2.0`) + `yt-dlp`/`ejs` + `qjs` (`MIT`) + `ffmpeg`/`ffprobe` (`GPL-2.0-or-later`, no nonfree/x264/x265) — 22 components / 24 source materials verified in [5a-06-apk-engine-manifest.json](../5a/5a-06-apk-engine-manifest.json) | Same notices, `5a-06-apk-engine-manifest.json`, corresponding source tarballs for all 24 materials, NDK r30 build recipes, `SHA256SUMS.txt` |

## 3. Pre-Public Legal Review Dossier (Open Gate Before `v1.0.0`)

Before authorizing a public `v1.0.0` release (beyond internal/prerelease testing), the owner must confirm:
1. **Desktop LGPL vs GPLv3-or-later posture:** Decide whether to keep desktop FFmpeg LGPL-2.1-or-later (requiring LGPL relinking artifacts per release) or permit GPL desktop FFmpeg (`D-25`, Open Question 11).
2. **Written offer / corresponding source hosting:** Confirm `compliance-v1.0.0` hosts corresponding source archives, build recipes, PyInstaller `3a08beaf031ab68f966401ead017ac81fe8486cf` `bundle/` notices, and LGPL relinking objects alongside `app-v1.0.0` (`GPL-3.0-or-later` §6 / `LGPL-2.1-or-later` §4).
3. **Copyright/ToS disclaimer:** Confirm `README.md` (`6B-05`) and Settings attribution are acceptable for public distribution.
4. **Counsel/owner legal sign-off:** Recorded explicitly at `6B-08` before `app-v1.0.0`.

## 4. Microsoft Visual C++ / UCRT Redistribution Entitlement Dossier (Open Gate Before `v1.0.0`)

- **Trigger:** Official `yt-dlp.exe` (`2026.08.19`, SHA-256 `66674953fe251b89f4d08c5f0e35e0728679bd67ab3d7d05c0562af101dd3e7a`) embeds proprietary Microsoft runtime binaries (`VCRUNTIME140.dll`, `ucrtbase.dll`, and `api-ms-win-*` forwarder DLLs).
- **Obligation:** Microsoft Visual C++ Redistributable and Universal CRT deployment terms are separate from open-source licenses; no corresponding-source obligation applies, **but redistribution requires valid entitlement** (e.g., licensed Visual Studio / Microsoft Build Tools redistribution rights for the packager/distributor) and recording exact per-file DLL versions and SHA-256 hashes at release packaging.
- **Stop-ship rule:** If redistribution entitlement for the Microsoft runtime DLLs embedded in `yt-dlp.exe` cannot be established before public `v1.0.0`, stop public Windows release of that binary until resolved.

## 5. Verification (`V3`)

- Command: `powershell -NoProfile -File scripts/gate-6b/verify.ps1 -Case compliance`
- Result: `PASS` (`test-compliance-bundle.py` 4/4 passed; `build-compliance-bundle.py audit-licenses` reported `unresolved=0` across 195 npm, 502 Cargo, 79 Android Maven, and 2 Tauri Android module dependencies; deterministic `build` + `verify` smoke passed; relative links and `git diff --check` passed).

## 6. Owner Pre-Public Sign-Off (2026-12-02)

- **Section 3 (Legal & Compliance Posture):** Owner approved keeping desktop FFmpeg as `LGPL-2.1-or-later`, publishing the dedicated `compliance-v1.0.0` release alongside `app-v1.0.0`, and retaining the copyright/ToS disclaimers in `README.md` and Settings.
- **Section 4 (Microsoft VC++/UCRT Redistribution):** Owner confirmed redistribution approval for the proprietary Microsoft Visual C++/UCRT runtime DLLs embedded in the official Windows `yt-dlp_win.zip` onedir archive (`30b4c14aafab6082becff7881e41b76df46dc43ea7633479410a91e29da492bf`, introduced in `OPT-12`).
- **Post-OPT alignment:** `OPT-06` dropped `ffprobe` across Windows, Linux, and Android v1 builds, and `OPT-12` switched desktop `yt-dlp` to official onedir archives (`yt-dlp_win.zip`, `yt-dlp_linux.zip`), reflected in [THIRD-PARTY-NOTICES.md](../../../THIRD-PARTY-NOTICES.md) and `build-compliance-bundle.py`.
