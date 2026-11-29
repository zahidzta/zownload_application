<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 6A — Quality and release hardening

## Scope and checkpoint

Gate 5C was accepted by the owner on 2026-11-28; see the [Gate 5C checkpoint](evidence/5c/checkpoint.md) and [task evidence](evidence/5c/tasks.md). On 2026-11-28, the owner also reviewed the [5A-06 package provenance](evidence/5a/5a-06-package-provenance.md), explicitly closed the `5A-06` Android distribution blocker, and accepted this Gate 6A plan, seven-session budget, and all six decisions below, authorizing implementation to begin with `6A-02` (or independent `6A-03` / `6A-04`) in a fresh session.

Gate 6A delivers (`PROJECT.md:799`):

- **Accessibility baseline (`NFR-10`):** WCAG AA contrast compliance on dark theme tokens (including fixing `--color-text-muted`), keyboard traversal, focus restoration, `Escape` handling, ARIA landmarks/headings, non-noisy `aria-live` announcements, `prefers-reduced-motion` support, and physical-device touch/TalkBack/Back verification (`6A-02`, `6A-06`).
- **Local diagnostics, CSP hardening, and zero telemetry (`NFR-11`, `PROJECT.md:625`):** bounded local rotating log files under `<app_data>/logs/` (2 MiB × 3 files with sensitive-field redaction), strict non-null Content Security Policy in `src-tauri/tauri.conf.json`, and automated zero-telemetry verification (`6A-03`).
- **Performance and stress checks (`NFR-05`):** automated long-queue (100+ items), large-playlist (500+ entries), 200 ms progress-throttling, render-isolation (`InputCard`/`HistoryCard`), and Vite bundle-size checks (`6A-04`).
- **Final translations (`en`/`es`), `FR-62` Developer information, and Android notification localization (`NFR-08`, `AC-10`):** complete `en`/`es` key parity, zero placeholder copy, approved developer info card with external browser link handling, and localized Android foreground-service strings (`6A-05`).
- **Visual asset audit and responsive consistency (`docs/design/README.md`):** cross-platform icon/mipmap/notification-icon verification, responsive `en`/`es` review, and physical-device Android touch/AT/Back validation (`6A-06`).
- **Specification alignment (`6A-07`):** reconcile `PROJECT.md` (`D-09` CPython 3.14.10/JNI, `NFR-09` minimum OS matrix / API 24 vs. API 29+ MediaStore+SAF, and `D-29`/`AC-15`/Open Question #4 Android SAF folder picker from `6c634cd`) and consolidate Gate 6A checkpoint evidence.

Strict out-of-scope boundary: no public release publication or GitHub prerelease upload (Gate 6B owns the full multi-platform release rehearsal), no Windows `v0.0.2` signed rebuild, no public legal sign-off (remains pre-release), no public contract (`shared/contract.ts` / `src-tauri/src/contract.rs`) changes, and no new heavy runtime or animation dependencies.

Read the relevant requirements through `docs/PROJECT-INDEX.md` before each task: `PROJECT.md:87-95,169-211,598-745,795-800`.

### Owner decisions (accepted 2026-11-28)

1. **Gate 5C accepted & keystore backup confirmed:** Owner accepted Gate 5C on 2026-11-28 and confirmed backing up `zownload-release.keystore` and `signing.properties` outside the repository (`Documentos\personal\zownload-signing`), keeping a pre-6B reminder to maintain an off-machine encrypted copy and complete the `keytool` readability drill before public release.
2. **5A-06 Android distribution blocker closed:** Owner reviewed [5a-06-package-provenance.md](evidence/5a/5a-06-package-provenance.md) and explicitly closed the Android distribution blocker on 2026-11-28. Release publishing remains deferred to Gate 6B; legal review before first public release stays open.
3. **Android SAF folder picker retained (`6c634cd`):** Keep the Android SAF folder picker (MediaStore public Downloads by default + optional SAF custom folder) and align `PROJECT.md` (`D-29`, `AC-15`, Open Question #4) and `docs/STATE.md` in `6A-07`.
4. **Developer information content (`FR-62`, Open Question #10):** Replace `settings.developerPlaceholder` in `en`/`es` with: author `zahidzta` hyperlinked to `https://github.com/zahidzta` with a GitHub icon on the left, current Zownload version, `GPL-3.0-or-later` license, repository link (`https://github.com/zahidzta/zownload_application`), and an explicit statement that Zownload is an open-source project. External links must open in the system browser on desktop and Android without navigating the WebView.
5. **Local diagnostics Option A (`NFR-11`):** Implement silent local rotating logs under `<app_data>/logs/` (`zownload.log`, bounded at 2 MiB × 3 files, sensitive-field redaction, zero telemetry) with no public contract changes or new Settings export button; document log locations for user support in Gate 6B.
6. **Strict CSP (`6A-03`) & `PROJECT.md` cleanup (`6A-07`):** Enable strict CSP in `src-tauri/tauri.conf.json` during `6A-03` (verified on desktop and Android WebView, allowing HTTPS thumbnails and Tauri v2 IPC) and align `PROJECT.md` (`D-09`, `NFR-09`, and `D-29`/`AC-15` SAF) in `6A-07`.

### Accepted constraints

- Preserve the confirmed dark visual identity in [`docs/design/README.md`](../design/README.md) while bringing all text and interactive UI tokens to WCAG AA (`>= 4.5:1` normal text, `>= 3:1` UI components; specifically fixing `--color-text-muted: #737373` on `#0a0a0a` and `#171717`).
- Zero telemetry, analytics, or crash-reporting SDKs; outbound traffic remains strictly limited to user-requested downloads, yt-dlp/GitHub release checks, and thumbnail images (`referrerPolicy="no-referrer"`).
- Local logs stay strictly on-device under `<app_data>/logs/` with deterministic size rotation and no secret or token leakage.
- Consult current Tauri v2 (CSP, external URL opening), React/Tailwind, and Android accessibility documentation through Context7 before code edits.
- Add no public contract changes (`shared/contract.ts` / `src-tauri/src/contract.rs`) and no heavy dependencies or animation libraries.

### Budget and dependencies

Approved budget: **seven tasks (`6A-01` through `6A-07`)**, each planned as one roughly 30-minute session (about 3.5 planned hours; physical-device TalkBack and predictive-Back testing can extend elapsed time; this estimate is not a time guarantee).

Dependencies: after `6A-01`, tasks `6A-03` and `6A-04` are independent of each other and of `6A-02`/`6A-05`; coordinate `6A-02` before `6A-05` because both touch `src/components/SettingsShell.tsx`; `6A-06` depends on `6A-02`, `6A-05`, and a physical Android device; `6A-07` depends on `6A-02` through `6A-06`.

Stop for owner review if any task would require public contract changes, a new major dependency, a licensing change, or an architecture change.

## Verification

Gate 6A verification cases (`scripts/gate-6a/verify.ps1`) are added by their owning tasks. Keep generated diagnostic test outputs or device capture artifacts under ignored `work/` or committed task evidence as specified; do not commit raw binaries or logs.

- **V0 (`6A-01` plan):** resolve every relative Markdown link in changed docs, verify `docs/STATE.md` stays at or below 70 lines, run `git diff --check` and `git diff --cached --check`, and confirm zero source, contract, workflow, or binary edits.
- **V1 (`6A-02` accessibility baseline):** run `npm run build`, `npm run test:ui`, automated WCAG AA contrast checks (`>= 4.5:1` normal text, `>= 3:1` UI components) across CSS tokens, and interactive tests for keyboard traversal, `Escape` handling, focus restoration, ARIA landmarks/headings, non-noisy `aria-live` behavior, and `prefers-reduced-motion`. Command: `powershell -NoProfile -File scripts/gate-6a/verify.ps1 -Case a11y`.
- **V2 (`6A-03` diagnostics, CSP, and no-telemetry):** run `cargo fmt --check --manifest-path src-tauri/Cargo.toml`, `cargo test --manifest-path src-tauri/Cargo.toml` (log creation, 2 MiB × 3 rotation, redaction, local-only path), `npm run build`, non-null strict CSP check in `src-tauri/tauri.conf.json`, and static no-telemetry audit across `src/`, `src-tauri/`, and Kotlin sources. Command: `powershell -NoProfile -File scripts/gate-6a/verify.ps1 -Case diagnostics`.
- **V3 (`6A-04` performance and stress):** run `npm run test:ui` and `cargo test --manifest-path src-tauri/Cargo.toml` covering 100+ queue items, 500+ playlist preview entries, rapid progress bursts confirming 200 ms throttling and render isolation (`InputCard`/`HistoryCard`), plus Vite production bundle-size budget check and zero animation-library check. Command: `powershell -NoProfile -File scripts/gate-6a/verify.ps1 -Case performance`.
- **V4 (`6A-05` translations and `FR-62`):** run `npm run check:contracts`, `npm run test:ui` (complete `en`/`es` key parity, zero placeholder copy, `FR-62` developer details with GitHub icon/link, version, license, repo link, open-source note, placeholder interpolations, external link handling), and Kotlin unit tests for localized foreground-service notification strings. Command: `powershell -NoProfile -File scripts/gate-6a/verify.ps1 -Case i18n`.
- **V5 (`6A-06` visuals and physical-device AT/Back):** run cross-platform icon/asset audit (dimensions, formats, adaptive icons, notification small icon, duplicate check), responsive `en`/`es` visual review against [`docs/design/README.md`](../design/README.md), and physical-device Android verification covering touch targets (`>= 44 px`), TalkBack, and WebView Back / predictive Back (`targetSdk 36`). Command: `powershell -NoProfile -File scripts/gate-6a/verify.ps1 -Case visuals-device`.
- **V6 (`6A-07` doc alignment and checkpoint):** verify `PROJECT.md` alignment (`D-09`, `NFR-09`, `D-29`/`AC-15` SAF), `docs/PROJECT-INDEX.md` line map accuracy if `PROJECT.md` line numbers shift, all Gate 6A evidence links, `docs/STATE.md` at or below 70 lines, and `git diff --check`. Command: `powershell -NoProfile -File scripts/gate-6a/verify.ps1 -Case checkpoint`.

## Tasks

Each task uses its own `task-<id>` branch, work commit, separate `docs/STATE.md` commit, and PR. After `6A-01`, `6A-03` and `6A-04` are independent of each other and of `6A-02`/`6A-05`; `6A-05` follows `6A-02`; `6A-06` depends on `6A-02` and `6A-05`; `6A-07` depends on `6A-02` through `6A-06`.

### 6A-01 — Gate 6A plan, Gate 5C acceptance, and owner decisions — ACCEPTED 2026-11-28

- Goal: record Gate 5C acceptance (including keystore backup confirmation and `5A-06` distribution blocker closure), archive lingering Gate 5A task entries, and publish this scoped Gate 6A plan, V0–V6 verification matrix, seven-session budget, and six owner decisions.
- Files to touch: `docs/gates/gate-6a.md`, `docs/gates/evidence/5c/checkpoint.md`, `docs/gates/evidence/5a/tasks.md`, `docs/STATE.md`.
- Read: `PROJECT.md:87-95,169-211,598-745,795-800`; `docs/STATE.md`; `docs/gates/evidence/5c/checkpoint.md`; `docs/gates/evidence/5a/5a-06-package-provenance.md`; `docs/design/README.md`.
- Dependencies: Gate 5C acceptance and owner decisions (received 2026-11-28).
- Acceptance: V0 passes; every relative Markdown link resolves; `docs/STATE.md` stays at or below 70 lines; zero source, contract, workflow, dependency, or binary files change.
- Result: Owner accepted Gate 5C, confirmed keystore backup, closed the `5A-06` blocker, and approved the Gate 6A plan, seven-session budget, and all six decisions on 2026-11-28.
- Exact verification command: `git diff --check`.

### 6A-02 — Accessibility baseline, WCAG AA contrast, keyboard, and screen reader (`NFR-10`)

- Goal: bring dark-theme contrast tokens to WCAG AA (`>= 4.5:1` normal text, `>= 3:1` UI components, fixing `--color-text-muted` while preserving `docs/design/` aesthetics), add `prefers-reduced-motion` support, and verify landmarks, heading hierarchy, tab order, `Escape` handling, focus restoration, and non-noisy `aria-live` regions.
- Files to touch: `src/styles.css`, `src/App.tsx`, `src/components/*.tsx`, `tests/interactive/*.test.tsx`, `scripts/gate-6a/`, `docs/gates/evidence/6a/`.
- Read: `PROJECT.md:196-211,646-663,718,795-800`; `docs/design/README.md`; consult current React/Tailwind/ARIA accessibility guidance through Context7 before code edits.
- Dependencies: `6A-01`. Independent of `6A-03` and `6A-04`.
- Acceptance: V1 passes; automated contrast ratios and keyboard/focus/ARIA/reduced-motion tests pass across `en` and `es` without visual regression against confirmed design tokens.
- Exact verification command: `powershell -NoProfile -File scripts/gate-6a/verify.ps1 -Case a11y`.

### 6A-03 — Local rotating diagnostics, strict CSP, and zero-telemetry audit (`NFR-11`)

- Goal: add bounded local rotating file logs under `<app_data>/logs/` (`zownload.log`, 2 MiB × 3 files, sensitive-field redaction) replacing relevant `eprintln!` calls, enable strict CSP in `src-tauri/tauri.conf.json` (allowing HTTPS thumbnails and Tauri v2 IPC across desktop and Android WebView), and verify zero telemetry.
- Files to touch: `src-tauri/src/diagnostics.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/commands/mod.rs`, `src-tauri/src/engine/*.rs`, `src-tauri/tauri.conf.json`, `scripts/gate-6a/`, `docs/gates/evidence/6a/`.
- Read: `PROJECT.md:208-211,598-629,795-800`; consult current Tauri v2 CSP and WebView documentation through Context7 before code edits.
- Dependencies: `6A-01`. Independent of `6A-02` and `6A-04`.
- Acceptance: V2 passes; Rust log creation/rotation/redaction tests, strict CSP validation, and static zero-telemetry checks pass without contract or dependency changes.
- Exact verification command: `powershell -NoProfile -File scripts/gate-6a/verify.ps1 -Case diagnostics`.

### 6A-04 — Performance checks, render isolation, and long queue/playlist stress (`NFR-05`)

- Goal: add automated stress and performance tests for 100+ queue items, 500+ playlist preview entries, rapid progress bursts (verifying 200 ms throttling and render isolation in `InputCard`/`HistoryCard`), and Vite bundle-size limits, fixing any bottleneck found.
- Files to touch: `src/components/QueueCard.tsx`, `src/components/PlaylistPreview.tsx`, `src/state/downloadFlow.ts` (only if optimization is needed), `tests/interactive/performance.test.tsx`, `src-tauri/src/engine/queue.rs` / `src-tauri/src/persistence/` (tests), `scripts/gate-6a/`, `docs/gates/evidence/6a/`.
- Read: `PROJECT.md:203-206,630-645,795-800`.
- Dependencies: `6A-01`. Independent of `6A-02`, `6A-03`, and `6A-05`.
- Acceptance: V3 passes; 100+ queue and 500+ playlist stress tests, 200 ms throttle assertions, render-isolation assertions, and bundle budget checks pass with zero heavy animation libraries.
- Exact verification command: `powershell -NoProfile -File scripts/gate-6a/verify.ps1 -Case performance`.

### 6A-05 — Final translations (`en`/`es`), Developer information (`FR-62`), and Android notifications

- Goal: replace `settings.developerPlaceholder` with the owner-approved Developer information card (`zahidzta` with left GitHub icon linked to `https://github.com/zahidzta`, Zownload version, `GPL-3.0-or-later` license, repository link, open-source project note, and safe external browser opening), finalize `en`/`es` UI copy, and localize hardcoded English foreground-service notification strings on Android.
- Files to touch: `shared/i18n/en.ts`, `shared/i18n/es.ts`, `src/components/SettingsShell.tsx`, `src-tauri/src/engine/android.rs`, `src-tauri/gen/android/app/src/main/java/com/zownload/app/DownloadForegroundService.kt`, focused UI/Kotlin tests, `scripts/gate-6a/`, `docs/gates/evidence/6a/`.
- Read: `PROJECT.md:169-179,207,650-663,707,717,795-800`; consult current Tauri v2 / Android external link handling docs through Context7 before code edits.
- Dependencies: `6A-01`; coordinate after `6A-02` on `src/components/SettingsShell.tsx`.
- Acceptance: V4 passes; `en`/`es` catalogs have full parity and zero placeholders, `FR-62` renders all approved fields and opens external links safely, and Android notification strings are localized.
- Exact verification command: `powershell -NoProfile -File scripts/gate-6a/verify.ps1 -Case i18n`.

### 6A-06 — Visual asset audit, responsive consistency, and physical-device Android AT/Back review

- Goal: audit all desktop, web, and Android visual assets (`src-tauri/icons/`, mipmaps, `src/assets/zownload-icon.png`, duplicate `public/zownload-icon.png`, notification small icon), verify responsive `en`/`es` layouts against `docs/design/README.md`, and run physical-device Android verification for touch targets (`>= 44 px`), TalkBack, and Back / predictive Back (`targetSdk 36`).
- Files to touch: visual assets if fixes are needed, `scripts/gate-6a/`, `docs/gates/evidence/6a/`.
- Read: `PROJECT.md:87-95,204-211,718,795-800`; `docs/design/README.md`; `docs/STATE.md:50-68`.
- Dependencies: `6A-02` and `6A-05`; physical Android device provided by the owner.
- Acceptance: V5 passes; icon/asset inventory is clean with no broken or obsolete assets, responsive `en`/`es` visuals align with confirmed references, and physical-device touch/TalkBack/Back evidence is recorded.
- Exact verification command: `powershell -NoProfile -File scripts/gate-6a/verify.ps1 -Case visuals-device`.

### 6A-07 — `PROJECT.md` specification alignment and Gate 6A checkpoint

- Goal: align `PROJECT.md` (`D-09` CPython 3.14.10/JNI, `NFR-09` minimum OS matrix / Android API 24 vs. API 29+ MediaStore+SAF, and `D-29`/`AC-15`/Open Question #4 Android SAF folder picker) plus `docs/PROJECT-INDEX.md` if line numbers shift, consolidate Gate 6A evidence in `docs/gates/evidence/6a/checkpoint.md` and `tasks.md`, and prepare the Gate 6A checkpoint for owner review.
- Files to touch: `PROJECT.md`, `docs/PROJECT-INDEX.md`, `docs/gates/gate-6a.md`, `docs/gates/evidence/6a/checkpoint.md`, `docs/gates/evidence/6a/tasks.md`, `docs/STATE.md`.
- Read: `PROJECT.md:156-211,359-393,646-745,795-800`; `docs/PROJECT-INDEX.md`; `6A-02` through `6A-06` evidence.
- Dependencies: `6A-02` through `6A-06`.
- Acceptance: V6 passes; `PROJECT.md`, `docs/PROJECT-INDEX.md`, and `docs/STATE.md` match implemented behavior; Gate 6A checkpoint evidence is complete. Stop for explicit owner acceptance before Gate 6B.
- Exact verification command: `powershell -NoProfile -File scripts/gate-6a/verify.ps1 -Case checkpoint`.

## Delivery

Commit each verified task and the corresponding `docs/STATE.md` update on its `task-<id>` branch, then open a PR with `gh pr create`. Never merge, force-push, or create releases. Do not start `Gate 6B` until the owner explicitly accepts the Gate 6A checkpoint.
