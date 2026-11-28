<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 5B — Android storage and lifecycle checkpoint

## Status

**Accepted by the owner on 2026-11-28** against
[Gate 5B](../../gate-5b.md) and `PROJECT.md:156-168,180-195,630-645,646-693,787-793`.
All seven Gate 5B device suites (`5B-02` through `5B-08`) passed in one integrated
run on the physical Android 15 (`API 35`, `arm64-v8a`) `CUBOT P90` device
(`serial=P90260624026832`) after fixing Android flat-playlist analysis in
`engine_runner.py`. Gate 5C planning may proceed; the separate [5A-06 Android
distribution blocker](../5a/5a-06-package-provenance.md) remains open pending
explicit owner review.

## Acceptance criteria review

| Criterion | Evidence and observed outcome | Status |
|---|---|---|
| **AC-13** | [5B-03](5b-03-mediastore-zip.md) and [5B-08](5b-08-device-acceptance.md) verified both ZIP-on (direct pending MediaStore `rw` ZIP with uncompressed `STORED` CRC-verified entries and zero leftover cache/work files) and ZIP-off (sequential individual MediaStore files). | Passes Gate 5B device acceptance. |
| **AC-14** | [5B-08](5b-08-device-acceptance.md) ran a 13-entry mixed playlist with one HTTP 404 entry after restoring `extract_flat="in_playlist"`; 12 valid entries completed into the published ZIP and `playlist_summary:12:1` persisted. | Passes Gate 5B device acceptance. |
| **AC-15** | [5B-02](5b-02-mediastore-single.md), [5B-03](5b-03-mediastore-zip.md), and [5B-08](5b-08-device-acceptance.md) published MP3, MP4, and ZIP files to public `Download/` via MediaStore (`IS_PENDING=0`) without SAF or a folder selector. | Passes Gate 5B device acceptance. |
| **AC-16** | [5B-02](5b-02-mediastore-single.md), [5B-03](5b-03-mediastore-zip.md), and [5B-08](5b-08-device-acceptance.md) verified non-overwriting numbered collisions for single files, Downloads playlists (`seq-alpha.mp3`, `seq-alpha (1).mp3`), pending ZIPs, and internal ZIP entries (`repeat-track.mp3`, `repeat-track (1).mp3`). | Passes Gate 5B device acceptance. |
| **AC-17** | [5B-02](5b-02-mediastore-single.md) verified partial-copy failure cleanup and typed error propagation; [5B-03](5b-03-mediastore-zip.md) and `android_queue` unit tests verified storage-error cleanup of pending MediaStore rows and work directories. | Passes Gate 5B device/unit review (live device disk-full remains unexercised). |
| **AC-31** | [5B-06](5b-06-home-and-recreation.md) (API 29) and [5B-08](5b-08-device-acceptance.md) (API 35: 12 Home samples over 180s advancing SQLite `2.36% -> 75.39%` and ongoing notification `2 -> 75`, then clean completion). | Passes Gate 5B device acceptance. |
| **AC-32** | [5B-05](5b-05-lifecycle-recovery.md) (API 29) and [5B-08](5b-08-device-acceptance.md) (API 35: recents removal stops children and notification `1001`, persists `paused`, and does not auto-resume on reopen). | Passes Gate 5B device acceptance. |
| **AC-33** | [5B-05](5b-05-lifecycle-recovery.md) (API 29) and [5B-08](5b-08-device-acceptance.md) (API 35: `am force-stop` restores `paused`, holds `.part` idle, and resumes via HTTP `Range` on `Continue`). | Passes Gate 5B device acceptance. |
| **AC-34** | [5B-06](5b-06-home-and-recreation.md) (API 29) and [5B-08](5b-08-device-acceptance.md) (API 35: `MainActivity.recreate()` restores 2-item React DOM via `get_queue`, receives live events without duplicate downloads). | Passes Gate 5B device acceptance. |
| **AC-35** | [5B-07](5b-07-foreground-timeout.md) and [5B-08](5b-08-device-acceptance.md) verified OS-triggered `Service.onTimeout` on physical Android 15 (`CUBOT P90`), detached `"Downloads paused. Open Zownload to continue."` notification, stable `.part`, clean `Continue` resume, and `device_config` restoration to `null`. | Passes Gate 5B device acceptance. |
| **NFR-04** | [5B-08](5b-08-device-acceptance.md) sampled 1,186 points during the `24,024,360`-byte ZIP run: `peakDirs=1`, `peakCacheFiles=4`, `peakCacheBytes=2,004,346`, `peakZipMetaBytes=1,598`, zero leftovers. | Passes for the measured local fixture. |

## Limits and open blockers

- Loopback HTTP RSS fixtures (`GPL-3.0-or-later` synthesized silent MP3 frames), debug APK, and ADB/instrumentation lifecycle triggers apply as detailed in [5B-08](5b-08-device-acceptance.md).
- **MediaTek DuraSpeed:** Aggressive OEM background restriction on `CUBOT P90` suppressed `SandboxedProcessService0` after `am force-stop` until `com.zownload.app` was added to DuraSpeed's allowlist.
- **API 24–28 Downloads output** remains unresolved (MediaStore Downloads requires Android 10 / API 29+).
- **Android distribution blocker remains open:** Gate 5B was accepted by the owner on 2026-11-28, authorizing Gate 5C planning (`5C-01`), and does **not** close the separate [5A-06 package provenance review](../5a/5a-06-package-provenance.md) or authorize sharing any Android APK/build.
