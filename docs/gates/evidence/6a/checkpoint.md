<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 6A — Quality and release hardening checkpoint

## Status

**Accepted by owner on 2026-11-29.** All implementation and verification tasks (`6A-01` through `6A-07`) passed locally on `task-6a-02-04` (merged via PR `#162`) and `task-6a-05-07` (merged via PR `#163`). On 2026-11-29, the owner explicitly accepted this checkpoint, approved the [Gate 6B plan](../../gate-6b.md), and decided to defer macOS out of v1 (leaving Windows x64, Linux x64, and Android `arm64-v8a` as the v1 targets).

## Verification summary (`V0`–`V6`)

| Case | Task | Scope & observed outcome | Evidence |
|---|---|---|---|
| **V0** | `6A-01` | Gate 6A plan, relative links, `docs/STATE.md` budget, `git diff --check` passed (`521beb5`). | [Gate 6A plan](../../gate-6a.md) |
| **V1** | `6A-02` | WCAG AA contrast (`--color-text-muted: #8e8e8e`), `prefers-reduced-motion`, keyboard/`Escape`/focus restoration, `<html lang>`, non-noisy `QueueCard` progressbars passed (`79ad3c5`). | [6A-02 evidence](6a-02-a11y.md) |
| **V2** | `6A-03` | Bounded `<app_data>/logs/zownload.log` (2 MiB × 3 files, secret redaction), strict CSP in `tauri.conf.json`, Android `cargo check`, and zero-telemetry audit passed (`24084a2`). | [6A-03 evidence](6a-03-diagnostics-csp.md) |
| **V3** | `6A-04` | Render isolation (`InputCard`/`HistoryCard`), 120-item queue & 520-entry playlist stress, 200 ms progress throttle (`eb5c57d`), Vite bundle budgets, and zero animation-library check passed (`b2fae3b`). | [6A-04 evidence](6a-04-performance.md) |
| **V4** | `6A-05` | Complete `en`/`es` key parity with zero placeholders, `FR-62` Developer information with safe external browser handoff, and localized Android foreground-service notifications passed (`8d00e3a`). | [6A-05 evidence](6a-05-i18n.md) |
| **V5** | `6A-06` | Web/desktop/Android icon audit (`public/zownload-icon.png` & unused `ios/` removed, Android mipmaps synced), responsive `en`/`es` hit-target tests, and physical `OnePlus BE2011` (`b1c28e0d`) verification passed (`fea1ed9`). | [6A-06 evidence](6a-06-visuals-device.md) |
| **V6** | `6A-07` | `PROJECT.md` alignment (`D-09` CPython 3.14.10/JNI, `NFR-09` API 24/29+, `D-29`/`AC-15`/`FR-53` SAF folder picker, `FR-62`), `docs/PROJECT-INDEX.md`, relative links, `docs/STATE.md` <= 70 lines, and `git diff --check` passed. | [task ledger](tasks.md) |

## Acceptance criteria & requirements review

| Requirement | Verified state | Notes |
|---|---|---|
| **NFR-10** (Accessibility) | Automated WCAG AA token ratios, landmarks/headings, keyboard/`Escape`/focus restoration, `prefers-reduced-motion`, `>= 44 px` touch targets, and `BE2011` UIAutomator bounds/labels verified. | `enabled_accessibility_services` was empty on `BE2011`; optional human TalkBack swipe check noted in [6A-06 evidence](6a-06-visuals-device.md). |
| **NFR-11** (Diagnostics & zero telemetry) | Rotating local logs (`2 MiB × 3`), sensitive-field redaction, strict non-null CSP (verified live on desktop and `BE2011` release WebView), and static zero-telemetry scan passed. | Log directory paths for support will be documented in Gate 6B. |
| **NFR-05** (Performance) | React render isolation, 200 ms throttling across desktop/Android, 120-item queue & 500+-entry playlist stress tests, and Vite bundle budgets passed. | Zero heavy animation libraries. |
| **NFR-08 / AC-10 / FR-62** | Complete `en`/`es` parity, zero placeholders, localized Android notification channels/text, and owner-approved `FR-62` Developer information (`zahidzta`, `0.0.4`, `GPL-3.0-or-later`, repository link, open-source statement, external browser handoff) passed. | Tested in Vitest, Node, Rust, Kotlin, and live on `BE2011`. |
| **NFR-09 / D-09 / D-29 / AC-15** | `PROJECT.md` aligned to embedded CPython 3.14.10/JNI (`5A-06`), `minSdk 24` packaging with API 29+ MediaStore + SAF (`OpenDocumentTree`) folder output (`6c634cd`), and `targetSdk 36`. | Functional `OnBackPressedCallback` verified on `BE2011` (API 29); OS predictive-Back animation requires an API 34+ device. |

## Open pre-release items (unchanged for Gate 6B / public release)

- Public legal review before first public release; per-release source bundle and Microsoft runtime entitlement checks; Windows `v0.0.2` signed rebuild and update/install review; maintaining an off-machine encrypted keystore copy and completing the `keytool` readability drill before public release; multi-platform release rehearsal in Gate 6B.
