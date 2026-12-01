# Zownload state

## Current checkpoint and next task

- **Checkpoint:** Gate 3C was accepted on 2026-11-02, Gate 4A on 2026-11-12, Gate 4B on 2026-11-22, Gate 5A on 2026-11-25, Gate 5B on 2026-11-28, Gate 5C on 2026-11-28, and Gate 6A on 2026-11-29; see the [Gate 3C](gates/evidence/3c/checkpoint.md), [Gate 4A](gates/evidence/4a/checkpoint.md), [Gate 4B](gates/evidence/4b/checkpoint.md), [Gate 5A](gates/evidence/5a/checkpoint.md), [Gate 5B](gates/evidence/5b/checkpoint.md), [Gate 5C](gates/evidence/5c/checkpoint.md), and [Gate 6A](gates/evidence/6a/checkpoint.md) checkpoints. `app-v0.0.1` remains an unchanged draft; stable `app-v0.0.2` remains the Linux update-review candidate.
- **Gate 6B plan:** Accepted by the owner on 2026-11-29 (eight-session budget; Option A prerelease `app-v0.0.5`, Android CI signing, dedicated compliance release, and macOS deferred out of v1); [plan](gates/gate-6b.md).
- **Next task:** Complete `6B-07` manual install/update matrix + keystore drill (and owner `compliance-v0.0.5` upload) on branch `task-6b-02-08`.
- **Completed 6B-01:** Recorded Gate 6A acceptance, archived Gate 6A task entries, recorded post-v1 macOS deferral, and drafted the accepted Gate 6B plan (V0–V7); V0 passed; commit `9be557b`; [Gate 6B plan](gates/gate-6b.md).
- **Completed 6B-02:** Aligned `PROJECT.md`, `docs/PROJECT-INDEX.md`, and `release-android.py` to the 10-asset v1 allowlist with macOS deferred post-v1; V1 passed; commit `9449f33`; [6B-02 evidence](gates/evidence/6b/6b-02-scope-macos-defer.md).
- **Completed 6B-03:** Enabled CI-signed `arm64-v8a` APK release in `android-release.yml` and added unified 10-asset `verify-release.py` (`AC-23`); V2 passed; commit `ec2cb32`; [6B-03 evidence](gates/evidence/6b/6b-03-release-ci.md).
- **Completed 6B-04:** Audited transitive npm/Cargo/Android licenses (0 unresolved), refreshed `docs/THIRD-PARTY-NOTICES.md`, added deterministic `build-compliance-bundle.py`, and recorded the legal/MS runtime dossier (`AC-36`); V3 passed; commit `ca172e9`; [6B-04 evidence](gates/evidence/6b/6b-04-legal-compliance.md).
- **Completed 6B-05:** Finalized `README.md` install/legal/compliance guide and added `docs/SUPPORT.md` with exact per-OS `<app_data>/logs/zownload.log` paths; V4 passed; commit `005af8c`; [6B-05 evidence](gates/evidence/6b/6b-05-docs-support.md).
- **Completed 6B-06:** Published `app-v0.0.5` prerelease (10/10 assets verified), verified `compliance-v0.0.5` locally, and passed `windows-install-review.yml` (`0.0.4 -> 0.0.5`); V5 passed; commit `205f489`; [6B-06 evidence](gates/evidence/6b/6b-06-rehearsal-release.md).
- **Android CI maintenance:** The `5A-06` Android distribution blocker was closed on 2026-11-28; CI APK release publishing is enabled and verified on `app-v0.0.5` ([46348855545](https://github.com/zahidzta/zownload_application/actions/runs/46348855545)).
- **Windows app fix:** Signed `0.0.5` Windows installers and `windows-install-review.yml` (`0.0.4 -> 0.0.5`, [46341809854](https://github.com/zahidzta/zownload_application/actions/runs/46341809854)) passed; manual host install/update check remains in `6B-07`.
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
- 6A — accepted by owner 2026-11-29; [checkpoint](gates/evidence/6a/checkpoint.md) and [task evidence](gates/evidence/6a/tasks.md).

## Standing decisions

- **Authority and licensing:** `shared/contract.ts` and `src-tauri/src/contract.rs` govern exchanged fields/types; `PROJECT.md` governs behavior; confirmed images indexed by `docs/design/README.md` govern visuals. The owner chose GPL-3.0-or-later and approved CPython 3.14.10/JNI for Gate 5A on 2026-11-22; this supersedes the earlier Gate 0C Option A feasibility choice. `PROJECT.md` was aligned in `6A-07`. See the [0C memo](gates/evidence/0c/architecture-decision.md) and [5A decision](gates/evidence/5a/python-runtime-decision.md).
- **Owner-approved layout:** Header order is logo, name, language, Settings; Settings is right of language. Desktop Queue and History are on the right, following the owner's direction over the contrary left-side text in `PROJECT.md`. The owner approved centered Settings, its accessible icon-only Back, omitting speed/ETA, Cancel for queue removal, a native desktop folder picker, and the 2C bottom error toast/Paused treatment. See the [1A](gates/evidence/1a/checkpoint.md), [1C](gates/evidence/1c/checkpoint.md), and [2C](gates/evidence/2c/checkpoint.md) checkpoints.
- **Approved preview and tests:** Mobile analyzing adapts the mobile Input layout with the desktop loading treatment. Single preview uses the approved fixture still; mobile Download fills the card. Playlist preview uses its own cover, falling back to the first entry only when absent; downloaded entries use their own thumbnails. Vitest, Testing Library, and jsdom are approved. The optional single-quality estimate is format-specific and size appears only for a matching estimate. See [1B](gates/evidence/1b/checkpoint.md).
- **Quality and metadata:** MP3 presets are requested maxima: copy an MP3 source at or below the selection, reencode a higher-bitrate MP3, and encode non-MP3 audio to the selection. Single MP3 offers 320/256/192/128; playlist MP3 Max/Min request 320/128 kbps; MP4 Max is best video plus best audio; Min is minimum video plus best audio. On MP4 redownload, use the closest lower available height. History stores the request fields/title, replaces an identical request at the top, permits duplicate titles, and uses one row per playlist. Entry metadata uses its own title/thumbnail and the playlist title as album. See [0B](gates/evidence/0b/checkpoint.md) and [1B](gates/evidence/1b/checkpoint.md).
- **Queue and storage:** Run one eligible item at a time. Pause is explicit and only during downloading; interrupted work restores paused and never auto-resumes. Gate 2C desktop singles capture the output folder at enqueue; preserve owned `.part` files for explicit resume; never overwrite outputs (number collisions). Android saves to public Downloads through MediaStore by default, with an optional SAF folder selector. Confirmed ZIP behavior is sequential individual files when off; when on, retain the partial archive and only the current entry's work files, add entries uncompressed, and remove verified entries' work files before starting the next. See [2C](gates/evidence/2c/checkpoint.md) and the [Gate 3B plan](gates/gate-3b.md).
- **Engine and app updates:** Windows executes verified engine copies from app data. yt-dlp updates use stable official releases, checksum verification, probation, and baseline fallback; automatic checks skip a failed version while manual retry is available. App-update discovery is separate, stable-channel, and user-triggered; startup never installs it. Real signing and installed NSIS/MSI upgrade proof remain in Gate 3C. See the [2B](gates/evidence/2b/checkpoint.md) and [2D](gates/evidence/2d/checkpoint.md) checkpoints.
- **v1 release targets:** On 2026-11-29, the owner deferred macOS out of v1 (future work), setting v1 to Windows x64, Linux x64, and Android `arm64-v8a` (10 exact release assets) with `app-v<version>` tags and a dedicated compliance release.

## Open release items

- The `5A-06` Android distribution blocker was **explicitly closed by the owner on 2026-11-28** after reviewing [5a-06-package-provenance.md](gates/evidence/5a/5a-06-package-provenance.md); APK release upload remains deferred to Gate 6B.
- Other open release items: legal review before first public release; per-release source bundle and Microsoft runtime entitlement checks; Windows v0.0.2 signed rebuild and update/install review; maintaining an off-machine encrypted keystore copy and completing the `keytool` readability drill before public release.
- Deferred Android follow-ups: recheck classified CI/deprecation warnings on Tauri or AGP upgrades and replace the deprecated production foreground-service notification builder; WebView `OnBackPressedCallback` verified on `OnePlus BE2011` API 29 (`6A-06`), while API 34+ predictive-Back animation needs an API 34+ device; keep the Kotlin adapter independent of bundled binary paths, versions, and FFmpeg configuration.

## Open owner questions

- Gate 0B records automated VLC playback, not a human listening/viewing claim. If human playback remains required, the owner's review is not recorded; see the [checkpoint](gates/evidence/0b/checkpoint.md).
- The Gate 2C native review left the test-created `C:/Users/zahid/Downloads/effect-alarm-siren.mp3` after deletion was rejected. Preserve it unless the owner directs otherwise; path and hash are in the [native review](gates/evidence/2c/native-downloads.md).
