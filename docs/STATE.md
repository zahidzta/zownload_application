# Zownload state

## Current checkpoint and next task

- **Checkpoint:** Gate 3C was accepted on 2026-11-02, Gate 4A on 2026-11-12, Gate 4B on 2026-11-22, Gate 5A on 2026-11-25, Gate 5B on 2026-11-28, and Gate 5C on 2026-11-28; see the [Gate 3C](gates/evidence/3c/checkpoint.md), [Gate 4A](gates/evidence/4a/checkpoint.md), [Gate 4B](gates/evidence/4b/checkpoint.md), [Gate 5A](gates/evidence/5a/checkpoint.md), [Gate 5B](gates/evidence/5b/checkpoint.md), and [Gate 5C](gates/evidence/5c/checkpoint.md) checkpoints. `app-v0.0.1` remains an unchanged draft; stable `app-v0.0.2` remains the Linux update-review candidate.
- **Gate 6A plan:** Accepted by the owner on 2026-11-28 (seven-session budget and six owner decisions); [plan](gates/gate-6a.md).
- **Next task:** Review and explicitly accept the [Gate 6A checkpoint](gates/evidence/6a/checkpoint.md) before starting Gate 6B in a fresh session.
- **Completed 6A-01:** Recorded Gate 5C acceptance, closed the `5A-06` blocker, archived Gate 5A/5C task entries, and drafted the accepted Gate 6A plan (V0–V6); V0 passed; commit `521beb5`; [Gate 6A plan](gates/gate-6a.md).
- **Completed 6A-02:** Updated WCAG AA contrast tokens (`--color-text-muted`), `Escape`/focus restoration, `<html lang>`, ARIA checks, and `prefers-reduced-motion`; V1 passed; commit `79ad3c5`; [6A-02 evidence](gates/evidence/6a/6a-02-a11y.md).
- **Completed 6A-03:** Added local rotating logs under `<app_data>/logs/` (2 MiB x 3 with redaction), strict CSP in `tauri.conf.json`, and zero-telemetry audit; V2 passed; commit `24084a2`; [6A-03 evidence](gates/evidence/6a/6a-03-diagnostics-csp.md).
- **Completed 6A-04:** Isolated queue/history/input React renders and verified 120-item queue, 520-entry playlist, 200 ms throttle, and Vite bundle budgets; V3 passed; commit `b2fae3b`; [6A-04 evidence](gates/evidence/6a/6a-04-performance.md).
- **Completed 6A-05:** Finalized `en`/`es` copy, implemented `FR-62` Developer information with safe external browser handoff, and localized Android foreground-service notifications; V4 passed; commit `8d00e3a`; [6A-05 evidence](gates/evidence/6a/6a-05-i18n.md).
- **Completed 6A-06:** Audited desktop/web/Android icons, added `responsiveVisuals.test.tsx`, and verified `en`/`es`, touch bounds, external link handoff, Back navigation, and CSP on physical `OnePlus BE2011`; V5 passed; commit `fea1ed9`; [6A-06 evidence](gates/evidence/6a/6a-06-visuals-device.md).
- **Completed 6A-07:** Aligned `PROJECT.md` (`D-09`, `NFR-09`, `D-29`/`AC-15`/`FR-53` SAF, `FR-62`), verified `docs/PROJECT-INDEX.md`, and consolidated Gate 6A evidence; V6 passed; commit `cf21dee`; [Gate 6A checkpoint](gates/evidence/6a/checkpoint.md).
- **Android CI maintenance:** The `5A-06` Android distribution blocker was closed on 2026-11-28; CI APK release publishing remains deferred to Gate 6B, while Android toolchain checks passed in [Actions run 45317287226](https://github.com/zahidzta/zownload_application/actions/runs/45317287226) and [45317294613](https://github.com/zahidzta/zownload_application/actions/runs/45317294613) (`67a0012`).
- **Windows app fix:** The engine-hash correction is merged to `main`, but published Windows v0.0.2 still has the mismatched resources. A new signed Windows build and update/install review remain pending.
- **Owner direction:** The v0.0.2 desktop window is horizontal 1350×770; the stable release was authorized for update review.

## Accepted gates

- 0A — accepted 2026-10-18; [checkpoint record](gates/gate-0a.md).
- 0B — accepted 2026-10-20; [checkpoint](gates/evidence/0b/checkpoint.md).
- 0C — accepted 2026-10-21 for local technical feasibility only; [checkpoint](gates/evidence/0c/checkpoint.md).
- 1A — accepted 2026-10-22; [checkpoint](gates/evidence/1a/checkpoint.md).
- 1B — accepted 2026-10-23; [checkpoint](gates/evidence/1b/checkpoint.md).
- 1C — accepted 2026-10-24; [checkpoint](gates/evidence/1c/checkpoint.md).
- 2A — accepted 2026-10-25; [checkpoint](gates/evidence/2a/checkpoint.md).
- 2B — accepted 2026-10-26; [checkpoint](gates/evidence/2b/checkpoint.md).
- 2C — accepted 2026-10-28; [checkpoint](gates/evidence/2c/checkpoint.md).
- 2D — accepted 2026-10-29; [checkpoint](gates/evidence/2d/checkpoint.md).
- 3A — accepted 2026-10-30; [checkpoint](gates/evidence/3a/checkpoint.md) and [task evidence](gates/evidence/3a/tasks.md).
- 3B — accepted 2026-10-31; [checkpoint](gates/evidence/3b/checkpoint.md) and [task evidence](gates/evidence/3b/tasks.md).
- 3C — accepted 2026-11-02; commit `1c9c221`; [checkpoint](gates/evidence/3c/checkpoint.md) and [task evidence](gates/evidence/3c/tasks.md).
- 4A — accepted by owner 2026-11-12; [checkpoint](gates/evidence/4a/checkpoint.md) and [task evidence](gates/evidence/4a/tasks.md).
- 4B — accepted by owner 2026-11-22; [checkpoint](gates/evidence/4b/checkpoint.md) and [task evidence](gates/evidence/4b/tasks.md).
- 5A — accepted by owner 2026-11-25; [checkpoint](gates/evidence/5a/checkpoint.md) and [task evidence](gates/evidence/5a/tasks.md).
- 5B — accepted by owner 2026-11-28; [checkpoint](gates/evidence/5b/checkpoint.md) and [task evidence](gates/evidence/5b/tasks.md).
- 5C — accepted by owner 2026-11-28; [checkpoint](gates/evidence/5c/checkpoint.md) and [task evidence](gates/evidence/5c/tasks.md).

## Standing decisions

- **Authority and licensing:** `shared/contract.ts` and `src-tauri/src/contract.rs` govern exchanged fields/types; `PROJECT.md` governs behavior; confirmed images indexed by `docs/design/README.md` govern visuals. The owner chose GPL-3.0-or-later and approved CPython 3.14.10/JNI for Gate 5A on 2026-11-22; this supersedes the earlier Gate 0C Option A feasibility choice. `PROJECT.md` was aligned in `6A-07`. See the [0C memo](gates/evidence/0c/architecture-decision.md) and [5A decision](gates/evidence/5a/python-runtime-decision.md).
- **Owner-approved layout:** Header order is logo, name, language, Settings; Settings is right of language. Desktop Queue and History are on the right, following the owner's direction over the contrary left-side text in `PROJECT.md`. The owner approved centered Settings, its accessible icon-only Back, omitting speed/ETA, Cancel for queue removal, a native desktop folder picker, and the 2C bottom error toast/Paused treatment. See the [1A](gates/evidence/1a/checkpoint.md), [1C](gates/evidence/1c/checkpoint.md), and [2C](gates/evidence/2c/checkpoint.md) checkpoints.
- **Approved preview and tests:** Mobile analyzing adapts the mobile Input layout with the desktop loading treatment. Single preview uses the approved fixture still; mobile Download fills the card. Playlist preview uses its own cover, falling back to the first entry only when absent; downloaded entries use their own thumbnails. Vitest, Testing Library, and jsdom are approved. The optional single-quality estimate is format-specific and size appears only for a matching estimate. See [1B](gates/evidence/1b/checkpoint.md).
- **Quality and metadata:** MP3 presets are requested maxima: copy an MP3 source at or below the selection, reencode a higher-bitrate MP3, and encode non-MP3 audio to the selection. Single MP3 offers 320/256/192/128; playlist MP3 Max/Min request 320/128 kbps; MP4 Max is best video plus best audio; Min is minimum video plus best audio. On MP4 redownload, use the closest lower available height. History stores the request fields/title, replaces an identical request at the top, permits duplicate titles, and uses one row per playlist. Entry metadata uses its own title/thumbnail and the playlist title as album. See [0B](gates/evidence/0b/checkpoint.md) and [1B](gates/evidence/1b/checkpoint.md).
- **Queue and storage:** Run one eligible item at a time. Pause is explicit and only during downloading; interrupted work restores paused and never auto-resumes. Gate 2C desktop singles capture the output folder at enqueue; preserve owned `.part` files for explicit resume; never overwrite outputs (number collisions). Android saves to public Downloads through MediaStore by default, with an optional SAF folder selector. Confirmed ZIP behavior is sequential individual files when off; when on, retain the partial archive and only the current entry's work files, add entries uncompressed, and remove verified entries' work files before starting the next. See [2C](gates/evidence/2c/checkpoint.md) and the [Gate 3B plan](gates/gate-3b.md).
- **Engine and app updates:** Windows executes verified engine copies from app data. yt-dlp updates use stable official releases, checksum verification, probation, and baseline fallback; automatic checks skip a failed version while manual retry is available. App-update discovery is separate, stable-channel, and user-triggered; startup never installs it. Real signing and installed NSIS/MSI upgrade proof remain in Gate 3C. See the [2B](gates/evidence/2b/checkpoint.md) and [2D](gates/evidence/2d/checkpoint.md) checkpoints.

## Open release items

- The `5A-06` Android distribution blocker was **explicitly closed by the owner on 2026-11-28** after reviewing [5a-06-package-provenance.md](gates/evidence/5a/5a-06-package-provenance.md); APK release upload remains deferred to Gate 6B.
- Other open release items: legal review before first public release; per-release source bundle and Microsoft runtime entitlement checks; Windows v0.0.2 signed rebuild and update/install review; maintaining an off-machine encrypted keystore copy and completing the `keytool` readability drill before public release.
- Deferred Android follow-ups: recheck classified CI/deprecation warnings on Tauri or AGP upgrades and replace the deprecated production foreground-service notification builder; WebView `OnBackPressedCallback` verified on `OnePlus BE2011` API 29 (`6A-06`), while API 34+ predictive-Back animation needs an API 34+ device; keep the Kotlin adapter independent of bundled binary paths, versions, and FFmpeg configuration.

## Open owner questions

- Gate 6A checkpoint review and explicit owner acceptance are pending before Gate 6B; physical-device UI/Back checks on `OnePlus BE2011` are in [6A-06 evidence](gates/evidence/6a/6a-06-visuals-device.md) (human TalkBack swipe review optional).
- Gate 0B records automated VLC playback, not a human listening/viewing claim. If human playback remains required, the owner's review is not recorded; see the [checkpoint](gates/evidence/0b/checkpoint.md).
- The Gate 2C native review left the test-created `C:/Users/zahid/Downloads/effect-alarm-siren.mp3` after deletion was rejected. Preserve it unless the owner directs otherwise; path and hash are in the [native review](gates/evidence/2c/native-downloads.md).
