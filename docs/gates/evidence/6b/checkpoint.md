<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 6B — Full release rehearsal and v1 approval checkpoint

## Status

**Accepted by owner on 2026-12-02 for `v1.0.0` release preparation (Option A).**

All Gate 6B tasks (`6B-01` through `6B-08`) and Gate OPT (`OPT-01` through `OPT-13`) passed verification on `task-6b-02-08` (PR `#165`). On 2026-12-02, the owner explicitly confirmed:
1. Manual verification across all three v1 artifact sets (Windows NSIS `.exe` & WiX `.msi`, Linux `.AppImage` & `.deb`, Android `arm64-v8a` APK on `OnePlus BE2011`).
2. Completion of the off-machine encrypted Android keystore backup and `keytool` readability drill (`B2:26:03:19:C0:CA:D6:55:BC:1E:13:64:60:05:56:99:66:BA:28:EF:30:7C:68:51:82:FE:CD:D8:5A:B1:D8:6B`).
3. Pre-public legal/compliance sign-off (`6B-04` §3: LGPL-2.1-or-later desktop FFmpeg, dedicated `compliance-v1.0.0` release, and `README.md`/Settings notices) and Microsoft VC++/UCRT runtime redistribution approval (`6B-04` §4).
4. Option A authorization: accept Gate OPT without repeating `app-v0.0.5`, close `6B-07` and `6B-08`, and bump the application version to `1.0.0` for owner release publication.

## Verification summary (`V0`–`V7` and `OPT-13`)

| Case | Task | Scope & observed outcome | Evidence |
|---|---|---|---|
| **V0** | `6B-01` | Gate 6A acceptance recorded, tasks archived, macOS post-v1 deferral logged, Gate 6B plan approved (`9be557b`). | [Gate 6B plan](../../gate-6b.md) |
| **V1** | `6B-02` | `PROJECT.md`, `docs/PROJECT-INDEX.md`, and `release-android.py` aligned to 10 v1 assets (`9449f33`). | [6B-02 evidence](6b-02-scope-macos-defer.md) |
| **V2** | `6B-03` | `android-release.yml` CI signing + `verify-release.py` 10-asset verifier passed (`ec2cb32`). | [6B-03 evidence](6b-03-release-ci.md) |
| **V3** | `6B-04` | Transitive dependency audit (`0` unresolved across 195 npm, 502 Cargo, 79 Android Maven, 2 Tauri modules), `THIRD-PARTY-NOTICES.md`, `build-compliance-bundle.py`, and legal/MS runtime sign-off (`ca172e9`). | [6B-04 evidence](6b-04-legal-compliance.md) |
| **V4** | `6B-05` | Finalized `README.md` install/legal warnings and created `docs/SUPPORT.md` (`005af8c`). | [6B-05 evidence](6b-05-docs-support.md) |
| **V5** | `6B-06` | Published `app-v0.0.5` prerelease (10/10 assets verified) and `compliance-v0.0.5`, and passed `windows-install-review.yml` (`46341809854`, `205f489`). | [6B-06 evidence](6b-06-rehearsal-release.md) |
| **OPT-13** | `OPT-01`–`OPT-13` | Size reductions (`-16.9%` AppImage, `-37.3%` `.deb`, `-42.8%` APK, `-35.5%` combined Windows zip) and analysis speedup passed regression suites and owner review. | [Gate OPT checkpoint](../opt/checkpoint.md) |
| **V6** | `6B-07` | Owner manual verification across Windows `.exe`/`.msi`, Linux `.AppImage`/`.deb`, Android `OnePlus BE2011`, and off-machine `keytool` backup drill passed. | [6B-07 evidence](6b-07-install-update-matrix.md) |
| **V7** | `6B-08` | Full `AC-01`–`AC-36` traceability, pre-public gate closure, `STATE.md` <= 70 lines, `1.0.0` version alignment, and link checks passed. | [task ledger](tasks.md) |

## Complete `AC-01`–`AC-36` Traceability Matrix

| Criterion | Scope | Verified Evidence |
|---|---|---|
| `AC-01` | Header order: logo, "zownload", language button, settings button | [Gate 1A](../1a/checkpoint.md), [Gate 6A](../6a/checkpoint.md) |
| `AC-02` | Invalid/unsupported URL shows red translated error and stays in Input | [Gate 1B](../1b/checkpoint.md), [Gate 2B](../2b/checkpoint.md) |
| `AC-03` | Single URL card shows thumbnail, title, author, duration, site, quality, Download | [Gate 1B](../1b/checkpoint.md), [Gate 2B](../2b/checkpoint.md) |
| `AC-04` | Playlist URL card shows item count, Max/Min combo, and scrollable entry list | [Gate 1B](../1b/checkpoint.md), [Gate 3A](../3a/checkpoint.md) |
| `AC-05` | Back arrow returns to Input state | [Gate 1B](../1b/checkpoint.md), [6A-06](../6a/6a-06-visuals-device.md) |
| `AC-06` | Empty queue ("No active downloads") and empty history ("No history yet") states | [Gate 1A](../1a/checkpoint.md), [Gate 1C](../1c/checkpoint.md) |
| `AC-07` | Paused item shows "Paused"; Continue resumes from `.part` file | [Gate 2C](../2c/checkpoint.md), [Gate 5B](../5b/checkpoint.md) |
| `AC-08` | Playlist items show `done/total` and `"N correct, M failed"` on failures | [Gate 3A](../3a/checkpoint.md) |
| `AC-09` | History redownload enqueues directly without opening the download card | [Gate 1C](../1c/checkpoint.md), [Gate 2C](../2c/checkpoint.md) |
| `AC-10` | Full `en`/`es` copy and error parity with immediate language switching | [6A-05](../6a/6a-05-i18n.md), [Gate 6A](../6a/checkpoint.md) |
| `AC-11` | MP3/MP4 playback with FR-58 metadata (title, artist, playlist album, JPEG cover) | [Gate 0B](../0b/checkpoint.md), [Gate 2C](../2c/checkpoint.md) |
| `AC-12` | MP4 Max/Min and MP3 320/256/192/128 requested maxima with copy-or-encode rules | [Gate 0B](../0b/checkpoint.md), [Gate 2C](../2c/checkpoint.md) |
| `AC-13` | Playlist ZIP on (single partial `.zip`, verified entry cleanup) vs ZIP off | [Gate 3B](../3b/checkpoint.md), [Gate 5B](../5b/checkpoint.md) |
| `AC-14` | One failing playlist entry does not stop the remaining entries | [Gate 3A](../3a/checkpoint.md) |
| `AC-15` | Desktop Downloads/Settings folder; Android MediaStore Downloads + SAF selector | [Gate 1C](../1c/checkpoint.md), [Gate 5B](../5b/checkpoint.md), [Gate 6A](../6a/checkpoint.md) |
| `AC-16` | Non-overwriting collision numbering (`name (1).ext`, including ZIP entries) | [Gate 2C](../2c/checkpoint.md), [Gate 3B](../3b/checkpoint.md) |
| `AC-17` | Disk-full/permission-denied cancels processes, cleans partials, leaves error notice | [Gate 2C](../2c/checkpoint.md), [Gate 5B](../5b/checkpoint.md) |
| `AC-18` | Pressing Download clears Input; terminal queue items exit queue automatically | [Gate 2C](../2c/checkpoint.md), [Gate 3A](../3a/checkpoint.md) |
| `AC-19` | Failed item persists error notification across restart until dismissed | [Gate 2C](../2c/checkpoint.md), [Gate 5B](../5b/checkpoint.md) |
| `AC-20` | Single-artifact OS install with documented unsigned warnings and no terminal setup | [6B-05](6b-05-docs-support.md), [6B-07](6b-07-install-update-matrix.md) |
| `AC-21` | Settings yt-dlp update button updates when newer and reports outcome | [Gate 2D](../2d/checkpoint.md), [Gate 5C](../5c/checkpoint.md) |
| `AC-22` | App update delivery: Windows NSIS/MSI & Linux AppImage updater; `.deb` & Android APK link; macOS deferred post-v1 | [Gate 3C](../3c/checkpoint.md), [Gate 4A](../4a/checkpoint.md), [Gate 5C](../5c/checkpoint.md), [6B-02](6b-02-scope-macos-defer.md) |
| `AC-23` | Exact 10-asset v1 allowlist (`verify-release.py`), macOS deferred post-v1, compliance in `compliance-v<version>` | [6B-02](6b-02-scope-macos-defer.md), [6B-03](6b-03-release-ci.md), [6B-06](6b-06-rehearsal-release.md) |
| `AC-24` | Bad checksum, non-executable, or wrong `--version` yt-dlp rejected without touching working copy | [Gate 2D](../2d/checkpoint.md), [Gate 5C](../5c/checkpoint.md) |
| `AC-25` | Broken swapped yt-dlp triggers baseline fallback in app data, `failedVersions` skip, and Settings explanation | [Gate 2D](../2d/checkpoint.md), [Gate 5C](../5c/checkpoint.md) |
| `AC-26` | Ordinary site/network errors never trigger engine baseline fallback | [Gate 2D](../2d/checkpoint.md), [Gate 5C](../5c/checkpoint.md) |
| `AC-27` | Engine binary swap waits until active queue is idle or next app start | [Gate 2D](../2d/checkpoint.md) |
| `AC-28` | App update syncs bundled FFmpeg/QuickJS and upgrades yt-dlp only if bundled version is newer | [Gate 2D](../2d/checkpoint.md), [Gate 5C](../5c/checkpoint.md) |
| `AC-29` | Closing desktop window during active work kills process tree and restores items as `paused` | [Gate 2C](../2c/checkpoint.md), [Gate 4A](../4a/checkpoint.md) |
| `AC-30` | Android Tauri + Kotlin/CPython plugin downloads YouTube MP3 with JS runtime to Downloads | [Gate 5A](../5a/checkpoint.md) |
| `AC-31` | Home button keeps Android download active with foreground-service notification | [5B-04](../5b/5b-04-foreground-service.md), [5B-06](../5b/5b-06-home-and-recreation.md) |
| `AC-32` | Removing from Android Recents cancels work, clears notification, restores `paused` | [5B-05](../5b/5b-05-lifecycle-recovery.md) |
| `AC-33` | `adb` process death restores queue as `paused` and resumes from `.part` | [5B-05](../5b/5b-05-lifecycle-recovery.md) |
| `AC-34` | Activity recreation reconnects cleanly via `get_queue` + events | [5B-06](../5b/5b-06-home-and-recreation.md) |
| `AC-35` | Android 15 foreground-service timeout pauses queue cleanly with notification | [5B-07](../5b/5b-07-foreground-timeout.md) |
| `AC-36` | GPL-3.0-or-later, third-party notices, transitive license audit, build recipes, and deterministic `compliance-v<version>` bundle | [6B-04](6b-04-legal-compliance.md), [6B-06](6b-06-rehearsal-release.md) |

## Pre-Public Closure & Deferred Post-v1 Items

- **Closed on 2026-12-02:** Windows `v0.0.2` upgrade review (`46341809854`), Android CI APK release (`46348855545`), `app-v0.0.5` 10/10 verification, owner manual matrix (`6B-07`), off-machine keystore backup + `keytool` drill (`6B-07`), legal/compliance sign-off (`6B-04` §3), and Microsoft VC++/UCRT redistribution approval (`6B-04` §4).
- **Deferred post-v1 (non-blocking for `v1.0.0`):** macOS builds/notarization (deferred 2026-11-29), replacing the deprecated Android foreground-service notification builder on future AGP/Tauri upgrades, API 34+ predictive-Back animation check on an API 34+ device, and optional human listening/TalkBack sessions beyond automated checks.
