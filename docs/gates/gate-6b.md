<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 6B — Full release rehearsal and v1 approval

## Scope and checkpoint

Gate 6A was accepted by the owner on 2026-11-29; see the [Gate 6A checkpoint](evidence/6a/checkpoint.md) and [task evidence](evidence/6a/tasks.md). On 2026-11-29, the owner also approved this Gate 6B plan, eight-session budget, and all six decisions below (including deferring macOS out of v1), authorizing implementation to begin with `6B-02` (or independent `6B-04` / `6B-05`) in a fresh session.

Gate 6B delivers (`PROJECT.md:800`):

- **v1 scope alignment — macOS deferred (`6B-02`):** align `PROJECT.md` (Section 8.6 / `AC-23` / `AC-22` / `NFR-09`), `docs/PROJECT-INDEX.md`, and release allowlist metadata to defer macOS out of v1, establishing the exact **10-asset v1 allowlist** across Windows x64, Linux x64, and Android `arm64-v8a`.
- **Android CI release wiring & unified 10-asset verifier (`6B-03`, `AC-23`):** remove the obsolete `5A-06` blocker guard in `.github/workflows/android-release.yml`, integrate CI-signed `arm64-v8a` APK upload using the pinned release keystore certificate, and build a unified cross-platform release verifier (`scripts/gate-6b/verify-release.py`) enforcing the exact 10-asset v1 allowlist.
- **Third-party notices, compliance bundle, and legal dossier (`6B-04`, `AC-36`):** update [`docs/THIRD-PARTY-NOTICES.md`](../THIRD-PARTY-NOTICES.md) (including transitive Cargo/npm/Kotlin/Android dependency license inventory), add a compliance/source bundle and `SHA256SUMS.txt` generator (`scripts/gate-6b/build-compliance-bundle.py`), and prepare the pre-public legal review and Microsoft Visual C++/UCRT redistribution entitlement dossier.
- **Release README and user support docs (`6B-05`, `PROJECT.md:303-308,800`):** finalize [`README.md`](../../README.md) with Windows, Linux, and Android install warnings, legal/copyright notice, license text, and source/compliance links (noting macOS is deferred post-v1), and create `docs/SUPPORT.md` documenting troubleshooting and exact local log paths (`<app_data>/logs/zownload.log`).
- **Full multi-platform prerelease rehearsal (`6B-06`):** publish rehearsal `0.0.5` (`app-v0.0.5`) as a GitHub Prerelease across Windows x64, Linux x64, and Android `arm64-v8a`, publish the dedicated compliance release (`compliance-v0.0.5`), verify 10/10 assets with `verify-release.py`, and run `windows-install-review.yml` (closing the pending Windows `v0.0.2` resource-mismatch follow-up).
- **Manual per-artifact install/update matrix & keystore drill (`6B-07`, `PROJECT.md:637-642`):** execute and record clean-install, download, and controlled upgrade checks across Windows NSIS `.exe` and WiX `.msi`, Linux `.AppImage` and `.deb`, and Android `OnePlus BE2011` (`arm64-v8a`), plus the off-machine encrypted keystore backup and `keytool` readability drill (`docs/toolchain.md`).
- **Traceability and Gate 6B checkpoint (`6B-08`):** consolidate `AC-01`–`AC-36` traceability, legal/MS runtime pre-public gate checklist, and Gate 6B evidence, stopping for explicit owner acceptance and `v1.0.0` go/no-go approval.

Strict out-of-scope boundary: no automatic public `v1.0.0` release publication (requires explicit owner approval after `6B-08`), no macOS v1 build/updater/install verification (deferred post-v1 by owner on 2026-11-29; existing macOS code and workflows remain dormant for future work), no Apple Developer notarization or paid Windows EV signing, no installer formats outside Section 8.6, no public contract (`shared/contract.ts` / `src-tauri/src/contract.rs`) changes, and no post-v1 Android refactors (deprecated foreground-service notification builder or API 34+ predictive-Back animation).

Read the relevant requirements through `docs/PROJECT-INDEX.md` before each task: `PROJECT.md:289-314,618-745,795-801`.

### Owner decisions (accepted 2026-11-29)

1. **Gate 6A accepted:** Owner explicitly accepted the [Gate 6A checkpoint](evidence/6a/checkpoint.md) on 2026-11-29, authorizing Gate 6B.
2. **macOS deferred out of v1:** Owner decided to drop/defer macOS from v1 because no Mac device is available to test the application; existing macOS code and CI workflows remain dormant for future work. v1 targets are **Windows x64, Linux x64, and Android `arm64-v8a`**, reducing the exact v1 release allowlist to **10 assets**: `Zownload_<v>_x64-setup.exe`, `Zownload_<v>_x64-setup.exe.sig`, `Zownload_<v>_x64_en-US.msi`, `Zownload_<v>_x64_en-US.msi.sig`, `Zownload_<v>_amd64.AppImage`, `Zownload_<v>_amd64.AppImage.sig`, `Zownload_<v>_amd64.deb`, `Zownload_<v>_amd64.deb.sig`, `latest.json`, and `Zownload_<v>_arm64-v8a.apk`.
3. **Rehearsal release strategy (Option A) & tag prefix:** Publish the full rehearsal as a **GitHub Prerelease** with clean version `0.0.5` and tag prefix `app-v<version>` (`app-v0.0.5`), keeping `/releases/latest` reserved for final `v1.0.0` (`app-v1.0.0`). In-app updater flows are tested via controlled fixture/harness without prematurely moving `/releases/latest`.
4. **Android APK signing in CI (Option A):** Sign and attach `Zownload_<v>_arm64-v8a.apk` inside GitHub Actions (`.github/workflows/android-release.yml`) using four encrypted repository secrets (`ZOWNLOAD_ANDROID_KEYSTORE_BASE64`, `ZOWNLOAD_ANDROID_KEYSTORE_PASSWORD`, `ZOWNLOAD_ANDROID_KEY_ALIAS`, `ZOWNLOAD_ANDROID_KEY_PASSWORD`), removing temporary keystore files after signing and verifying the pinned certificate SHA-256 (`b2260319c0cad655bc1e13646005569966ba28ef307c685182fecdd85ab1d86b`).
5. **Compliance/source bundle placement (Option A):** Keep the app GitHub Release strictly to the **10 allowlisted v1 assets** (`AC-23`), and publish the versioned compliance/source bundle + `SHA256SUMS.txt` under a dedicated compliance tag/release (e.g., `compliance-v0.0.5`) linked from Release notes and [`README.md`](../../README.md).
6. **Pre-public legal & keystore gates preserved:** Public legal review, Microsoft Visual C++/UCRT redistribution entitlement verification, and the off-machine encrypted keystore backup + `keytool` readability drill remain explicit gates before final `v1.0.0` public approval.

### Accepted constraints

- Enforce the strict 10-asset v1 allowlist (zero macOS assets, zero `.aab`, zero extra installer formats, zero compliance files mixed into the app release).
- Never commit keystores, passwords, signing properties, or raw release binaries to Git.
- Keep [`docs/STATE.md`](../STATE.md) at or below 70 lines; never merge, force-push, or publish final releases without explicit owner action and approval.

### Budget and dependencies

Approved budget: **eight tasks (`6B-01` through `6B-08`)**, each planned as one roughly 30-minute coding/docs session (about 4 planned hours, excluding CI runner wait time, manual multi-platform install/update verification, and external legal review).

Dependencies: after `6B-01`, tasks `6B-04` and `6B-05` are independent of each other and of `6B-02`/`6B-03`; `6B-03` follows `6B-02` (sharing the 10-asset allowlist contract in `scripts/gate-5c/release-android.py`); `6B-06` depends on `6B-02` through `6B-05` plus the owner configuring the 4 Android GitHub Actions secrets and creating the empty `app-v0.0.5` draft release; `6B-07` depends on `6B-06`; `6B-08` depends on `6B-02` through `6B-07`.

## Verification

Gate 6B verification cases (`scripts/gate-6b/verify.ps1`) are added by their owning tasks. Keep generated release staging files or compliance archives under ignored `work/` and record committed verification summaries under `docs/gates/evidence/6b/`.

- **V0 (`6B-01` plan):** resolve every relative Markdown link in changed docs, verify `docs/STATE.md` stays at or below 70 lines, run `git diff --check` and `git diff --cached --check`, and confirm zero source, contract, workflow, or binary edits.
- **V1 (`6B-02` v1 scope alignment):** run `python3 scripts/gate-5c/test-release-android.py`, verify `PROJECT.md` / `docs/PROJECT-INDEX.md` / allowlist alignment for 10 v1 assets (macOS deferred), check affected workflow YAML syntax, and run `git diff --check`. Command: `powershell -NoProfile -File scripts/gate-6b/verify.ps1 -Case scope-macos-defer`.
- **V2 (`6B-03` Android CI release & unified verifier):** run `scripts/gate-6b/test-verify-release.py` (exact 10-asset match, rejection of macOS/extra/compliance assets, Minisign signature and `latest.json` validation, Android APK certificate SHA-256 check), `python3 scripts/gate-5c/test-release-android.py`, and `.github/workflows/android-release.yml` policy checks. Command: `powershell -NoProfile -File scripts/gate-6b/verify.ps1 -Case release-ci`.
- **V3 (`6B-04` legal notices & compliance bundle):** run `scripts/gate-6b/test-compliance-bundle.py`, verify transitive Cargo/npm/Kotlin/Android license coverage without unresolved gaps, and check relative links and checksums in `docs/THIRD-PARTY-NOTICES.md` and `docs/gates/evidence/6b/6b-04-legal-compliance.md`. Command: `powershell -NoProfile -File scripts/gate-6b/verify.ps1 -Case compliance`.
- **V4 (`6B-05` README & support docs):** verify all Markdown links and images in `README.md` and `docs/SUPPORT.md`, confirm coverage of Windows/Linux/Android install warnings (`PROJECT.md:303-308`), legal/license notices, compliance links, and exact `<app_data>/logs/zownload.log` paths, and run `git diff --check`. Command: `powershell -NoProfile -File scripts/gate-6b/verify.ps1 -Case docs`.
- **V5 (`6B-06` prerelease rehearsal):** verify 10/10 assets on the `app-v0.0.5` GitHub Prerelease with `scripts/gate-6b/verify-release.py`, verify compliance bundle hashes on `compliance-v0.0.5`, and verify `windows-install-review.yml` passes. Command: `powershell -NoProfile -File scripts/gate-6b/verify.ps1 -Case rehearsal`.
- **V6 (`6B-07` manual install/update matrix & keystore drill):** verify recorded evidence in `docs/gates/evidence/6b/6b-07-install-update-matrix.md` covering Windows NSIS `.exe` and WiX `.msi`, Linux `.AppImage` and `.deb`, Android `OnePlus BE2011` upgrade, and the off-machine encrypted keystore backup + `keytool` readability drill. Command: `powershell -NoProfile -File scripts/gate-6b/verify.ps1 -Case install-matrix`.
- **V7 (`6B-08` Gate 6B checkpoint):** verify `AC-01`–`AC-36` traceability completeness, resolve every Gate 6B evidence link, confirm `docs/STATE.md` stays at or below 70 lines, and run `git diff --check`. Command: `powershell -NoProfile -File scripts/gate-6b/verify.ps1 -Case checkpoint`.

## Tasks

Each task uses its own `task-<id>` branch, work commit, separate `docs/STATE.md` commit, and PR. After `6B-01`, `6B-04` and `6B-05` are independent of each other and of `6B-02`/`6B-03`; `6B-03` follows `6B-02`; `6B-06` depends on `6B-02` through `6B-05`; `6B-07` depends on `6B-06`; `6B-08` depends on `6B-02` through `6B-07`.

### 6B-01 — Gate 6A acceptance, task archival, and Gate 6B plan — ACCEPTED 2026-11-29

- Goal: record Gate 6A acceptance and the owner's decision to defer macOS out of v1, archive `6A-01` through `6A-07` task entries out of `docs/STATE.md`, and publish this scoped Gate 6B plan, V0–V7 verification matrix, eight-session budget, and six owner decisions.
- Files to touch: `docs/gates/gate-6b.md`, `docs/gates/evidence/6a/checkpoint.md`, `docs/gates/evidence/6a/tasks.md`, `docs/STATE.md`.
- Read: `PROJECT.md:289-314,618-745,795-801`; `docs/STATE.md`; `docs/gates/evidence/6a/checkpoint.md`; `docs/gates/evidence/6a/tasks.md`.
- Dependencies: Gate 6A acceptance and owner decisions (received 2026-11-29).
- Acceptance: V0 passes; every relative Markdown link resolves; `docs/STATE.md` stays at or below 70 lines; zero source, contract, workflow, dependency, or binary files change.
- Result: Owner accepted Gate 6A, deferred macOS out of v1, and approved the Gate 6B plan, eight-session budget, and Option A choices on 2026-11-29.
- Exact verification command: `git diff --check`.

### 6B-02 — Align v1 scope and release allowlist after deferring macOS

- Goal: align `PROJECT.md` (Section 8.6, `NFR-09`, `AC-22`, `AC-23`, Open Questions), `docs/PROJECT-INDEX.md`, and `scripts/gate-5c/release-android.py` (plus `scripts/gate-5c/test-release-android.py`) so macOS is recorded as deferred post-v1 while keeping existing macOS code and workflows intact and dormant, establishing the exact 10-asset v1 allowlist.
- Files to touch: `PROJECT.md`, `docs/PROJECT-INDEX.md`, `scripts/gate-5c/release-android.py`, `scripts/gate-5c/test-release-android.py`, `scripts/gate-6b/`, `docs/gates/evidence/6b/`.
- Read: `PROJECT.md:289-314,673-685,715-733,780-801`; `docs/PROJECT-INDEX.md`; `scripts/gate-5c/release-android.py`.
- Dependencies: `6B-01`. Independent of `6B-04` and `6B-05`.
- Acceptance: V1 passes; `PROJECT.md`, `docs/PROJECT-INDEX.md`, and the release allowlist helper agree on the 10 v1 assets (Windows x64, Linux x64, `latest.json`, Android `arm64-v8a`) and post-v1 macOS deferral without deleting macOS source/workflow support.
- Exact verification command: `powershell -NoProfile -File scripts/gate-6b/verify.ps1 -Case scope-macos-defer`.

### 6B-03 — Android CI signed APK release and unified 10-asset verifier (`AC-23`)

- Goal: remove the obsolete `5A-06` distribution blocker guard from `.github/workflows/android-release.yml`, add CI signing and draft-release attachment for `Zownload_<version>_arm64-v8a.apk` using the four `ZOWNLOAD_ANDROID_KEYSTORE_*` secrets with pinned SHA-256 verification and cleanup, and create `scripts/gate-6b/verify-release.py` (plus unit tests) to validate the exact 10-asset release, Minisign signatures, `latest.json`, and APK certificate fingerprint.
- Files to touch: `.github/workflows/android-release.yml`, `scripts/gate-6b/verify-release.py`, `scripts/gate-6b/test-verify-release.py`, `scripts/gate-6b/verify.ps1`, `docs/gates/evidence/6b/`.
- Read: `PROJECT.md:289-302,623-627,673-685`; `.github/workflows/android-release.yml`; `.github/workflows/windows-release.yml`; `scripts/gate-5c/release-android.py`; `scripts/gate-5c/release-config.json`.
- Dependencies: `6B-02`. Independent of `6B-04` and `6B-05`.
- Acceptance: V2 passes; Android CI workflow builds, signs, verifies, and attaches only `Zownload_<version>_arm64-v8a.apk`, and `verify-release.py` rejects any missing, extra, macOS, or compliance asset.
- Exact verification command: `powershell -NoProfile -File scripts/gate-6b/verify.ps1 -Case release-ci`.

### 6B-04 — Third-party notices, compliance/source bundle, and legal dossier (`AC-36`)

- Goal: refresh `docs/THIRD-PARTY-NOTICES.md` (closing stale draft/blocker wording and auditing transitive Cargo/npm/Kotlin/Android dependency licenses), create `scripts/gate-6b/build-compliance-bundle.py` (plus tests) to generate the versioned corresponding-source/notice/relinking archive and `SHA256SUMS.txt` for a dedicated compliance release, and record the pre-public legal review and Microsoft Visual C++/UCRT redistribution entitlement dossier in `docs/gates/evidence/6b/6b-04-legal-compliance.md`.
- Files to touch: `docs/THIRD-PARTY-NOTICES.md`, `scripts/gate-6b/build-compliance-bundle.py`, `scripts/gate-6b/test-compliance-bundle.py`, `scripts/gate-6b/verify.ps1`, `docs/gates/evidence/6b/6b-04-legal-compliance.md`.
- Read: `PROJECT.md:208-211,626-628,684,708`; `docs/THIRD-PARTY-NOTICES.md`; `docs/engine-sources.md`; `docs/engine-builds.md`; `docs/gates/evidence/5a/5a-06-package-provenance.md`.
- Dependencies: `6B-01`. Independent of `6B-02`, `6B-03`, and `6B-05`.
- Acceptance: V3 passes; transitive dependency license audit has zero unresolved gaps, compliance bundle script reproducibly builds manifests and `SHA256SUMS.txt`, and legal/MS entitlement status is clearly documented.
- Exact verification command: `powershell -NoProfile -File scripts/gate-6b/verify.ps1 -Case compliance`.

### 6B-05 — Finalize `README.md` install guide and create `docs/SUPPORT.md`

- Goal: update `README.md` for v1 targets (Windows x64 SmartScreen/WebView2, Linux x64 AppImage FUSE 2/`.deb` admin prompt, Android `arm64-v8a` sideload/Play Protect/same-key requirement, deferred macOS note, copyright/terms disclaimer, GPL-3.0-or-later and dedicated compliance links) and create `docs/SUPPORT.md` with troubleshooting steps and exact per-OS `<app_data>/logs/zownload.log` paths.
- Files to touch: `README.md`, `docs/SUPPORT.md`, `scripts/gate-6b/verify.ps1`, `docs/gates/evidence/6b/6b-05-docs-support.md`.
- Read: `PROJECT.md:196-211,303-308,626-629,800`; `README.md`; `docs/gates/evidence/6a/6a-03-diagnostics-csp.md`; `docs/gates/evidence/6a/checkpoint.md`.
- Dependencies: `6B-01`. Independent of `6B-02`, `6B-03`, and `6B-04`.
- Acceptance: V4 passes; all links resolve, `README.md` covers all confirmed Section 8.6 install and legal warnings without stale `0.0.1` or `5A-06` blocker claims, and `docs/SUPPORT.md` accurately documents local log paths and zero-telemetry diagnostics.
- Exact verification command: `powershell -NoProfile -File scripts/gate-6b/verify.ps1 -Case docs`.

### 6B-06 — Full prerelease rehearsal (`app-v0.0.5`) and Windows upgrade CI review

- Goal: bump app version metadata to `0.0.5` (`src-tauri/tauri.conf.json`, `src-tauri/gen/android/app/tauri.properties`), run the Windows, Linux, and Android release workflows against the owner-created `app-v0.0.5` GitHub Prerelease, publish the matching `compliance-v0.0.5` compliance release, verify 10/10 assets with `verify-release.py`, and run `windows-install-review.yml` (resolving the pending Windows `v0.0.2` resource-mismatch upgrade follow-up).
- Files to touch: `src-tauri/tauri.conf.json`, `src-tauri/gen/android/app/tauri.properties`, `docs/gates/evidence/6b/6b-06-rehearsal-release.md`.
- Read: `PROJECT.md:289-302,636-645,673-685,800`; `.github/workflows/windows-release.yml`; `.github/workflows/android-release.yml`; `.github/workflows/windows-install-review.yml`.
- Dependencies: `6B-02` through `6B-05`, owner setup of the 4 Android Actions secrets, and owner creation of the empty `app-v0.0.5` draft release.
- Acceptance: V5 passes; `app-v0.0.5` is a GitHub Prerelease with exact 10/10 assets passing `verify-release.py`, `compliance-v0.0.5` contains matching `SHA256SUMS.txt` and source bundle, and `windows-install-review.yml` passes.
- Exact verification command: `powershell -NoProfile -File scripts/gate-6b/verify.ps1 -Case rehearsal`.

### 6B-07 — Manual per-artifact install/update matrix and keystore readability drill — ACCEPTED 2026-12-02

- Goal: execute and document the manual install, download, shutdown, and controlled update checks (`PROJECT.md:637-642`, `AC-20..29`) across Windows NSIS `.exe` and WiX `.msi`, Linux `.AppImage` and `.deb`, and physical Android `OnePlus BE2011`, plus complete and record the off-machine encrypted keystore backup and `keytool` readability drill (`docs/toolchain.md`).
- Files to touch: `docs/gates/evidence/6b/6b-07-install-update-matrix.md`.
- Read: `PROJECT.md:289-314,637-645,673-693`; `docs/toolchain.md`; `docs/gates/evidence/6b/6b-06-rehearsal-release.md`.
- Dependencies: `6B-06` and owner manual verification on Windows, Linux, and Android `OnePlus BE2011`.
- Acceptance: V6 passes; every v1 artifact (Windows NSIS/MSI, Linux AppImage/deb, Android arm64 APK) and the `keytool` backup drill are verified with zero open P0/P1 regressions.
- Result: Owner completed manual verification across all three v1 artifact sets and the off-machine `keytool` readability drill on 2026-12-02; V6 passed ([6b-07-install-update-matrix.md](evidence/6b/6b-07-install-update-matrix.md)).
- Exact verification command: `powershell -NoProfile -File scripts/gate-6b/verify.ps1 -Case install-matrix`.

### 6B-08 — `AC-01`–`AC-36` traceability and Gate 6B checkpoint for v1 approval — ACCEPTED 2026-12-02

- Goal: compile complete `AC-01`–`AC-36` traceability (marking macOS-only portions deferred post-v1), confirm closure of pre-public checklist items (or list any owner-held legal sign-off), archive Gate 6B task entries in `docs/gates/evidence/6b/tasks.md`, and prepare `docs/gates/evidence/6b/checkpoint.md` for explicit owner acceptance and `v1.0.0` go/no-go approval.
- Files to touch: `docs/gates/gate-6b.md`, `docs/gates/evidence/6b/checkpoint.md`, `docs/gates/evidence/6b/tasks.md`, `docs/STATE.md`.
- Read: `PROJECT.md:646-745,800`; `docs/gates/evidence/6b/*.md`; `docs/STATE.md`.
- Dependencies: `6B-02` through `6B-07`.
- Acceptance: V7 passes; all `AC-01`–`AC-36` rows map to verified evidence, every Gate 6B link resolves, `docs/STATE.md` stays at or below 70 lines, and work stops for explicit owner acceptance before creating `v1.0.0`.
- Result: Gate 6B and Gate OPT accepted by the owner on 2026-12-02 (Option A) with legal/MS runtime sign-off and `1.0.0` version bump authorized; V7 passed ([checkpoint.md](evidence/6b/checkpoint.md)).
- Exact verification command: `powershell -NoProfile -File scripts/gate-6b/verify.ps1 -Case checkpoint`.

## Delivery

Commit each verified task and the corresponding `docs/STATE.md` update on its `task-<id>` branch, then open a PR with `gh pr create`. Never merge, force-push, or create public releases automatically. Do not publish `v1.0.0` until the owner explicitly accepts the Gate 6B checkpoint.
