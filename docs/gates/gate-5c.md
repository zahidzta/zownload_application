<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 5C — Signed Android APK release

## Scope and checkpoint

Gate 5B was accepted by the owner on 2026-11-28; see the [Gate 5B checkpoint](evidence/5b/checkpoint.md) and [task evidence](evidence/5b/tasks.md). On 2026-11-28, the owner accepted this Gate 5C plan, six-session budget checkpoint, and all four decisions below, authorizing implementation to begin with `5C-02` (or independent `5C-03`) in a fresh session while keeping all APKs strictly local.

Gate 5C delivers (`PROJECT.md:793`): one signed `arm64-v8a` release `.apk`, stable GitHub Releases update discovery with browser APK link handoff (`FR-76`, `UC-14`, `AC-22`), a verified keystore backup procedure, clean-install and same-key upgrade proof over an older APK signed with the same keystore, an Android release workflow with strict allowlist enforcement (`AC-23`), Android install documentation (`PROJECT.md:307`), and release compliance evidence (`AC-36`).

Strict out-of-scope and non-release boundary: no `.aab`, no `armeabi-v7a`, `x86`, or `x86_64` ABIs, no silent APK self-installation, no app-store packaging, no public release publication (Gate 6B owns the full multi-platform release rehearsal), and no public contract (`shared/contract.ts` / `src-tauri/src/contract.rs`) or desktop runtime changes.

Read the relevant requirements through `docs/PROJECT-INDEX.md` before each task: `PROJECT.md:180-211,228-233,289-308,341-358,618-629,630-645,646-693,734-745,787-793`.

### Android distribution blocker (hard stop)

See the [5A-06 package evidence](evidence/5a/5a-06-package-provenance.md) and [machine manifest](evidence/5a/5a-06-apk-engine-manifest.json).

**Hard stop:** do not upload, share, attach to CI artifacts or draft releases, or publish any Android APK or build output until the owner reviews the 5A-06 evidence and explicitly records closure of the Android distribution blocker.

Local-only signed release APKs may be built and tested on the owner's physical device under Gate 5C once this plan is accepted, while remaining ignored under `work/android/` or `src-tauri/gen/android/app/build/`.

### Owner decisions (accepted 2026-11-28)

1. **5A-06 distribution blocker kept open during Gate 5C:** Keep the [5A-06 package provenance](evidence/5a/5a-06-package-provenance.md) distribution blocker open during Gate 5C so all signed APKs stay strictly local and `5C-05` verifies workflow, allowlist, and provenance locally with no CI artifact uploads or draft-release APK attachments.
2. **Release keystore ownership and backup confirmed:** The owner will generate, retain, and back up the Android release keystore outside the repository (never committed or logged), complete the backup-readability drill, and provide only the public signing certificate SHA-256 fingerprint for repository verification (and Actions secrets only if CI signing is enabled later).
3. **Canonical APK asset name and upgrade version pair approved:** Use `Zownload_<version>_arm64-v8a.apk` as the single canonical Android release asset name (matching `Zownload_<version>_amd64.deb` / `Zownload_<version>_aarch64.dmg` and consumed by `src-tauri/src/app_update.rs`), and use the unpublished same-key test pair `0.0.3` (`versionCode 3`) -> `0.0.4` (`versionCode 4`), keeping `src-tauri/tauri.conf.json` at `0.0.4` and leaving published releases untouched.
4. **Minimum Android SDK confirmed:** Keep `minSdk = 24` with the documented Android 10 / API 29+ MediaStore Downloads limitation (deferred to Phase 6 / `PROJECT.md` NFR-09 cleanup).

### Accepted constraints

- One signed `arm64-v8a` APK only; zero `.aab` and zero extra ABIs (`armeabi-v7a`, `x86`, `x86_64`).
- All release APKs must be signed with the same owner-backed-up keystore; signing credentials enter Gradle only through environment variables or an ignored local file outside Git, never committed or printed in logs/evidence.
- R8/ProGuard optimization in `release` must preserve Tauri `@TauriPlugin`, `@Command`, and `@InvokeArg` classes, `NativePythonBridge` JNI methods, `DownloadForegroundService`, and `MediaStoreOutput`; never assume debug-APK passes imply release-APK correctness.
- Android app-update discovery (`FR-76`, `UC-14`, `AC-22`) queries the stable GitHub Releases API (`releases/latest`) at startup at most once per 24 hours (persisted in `app-update.json` independently of engine updates), rejects drafts, prereleases, wrong-ABI assets, multiple-APK releases, and untrusted URLs, shows the Android-specific **Download new APK** / **Descargar nuevo APK** button only when a newer stable version exists, and opens the verified `https://` APK link in the browser via `Intent.ACTION_VIEW` through `AndroidEnginePlugin`. Add no silent install, no `REQUEST_INSTALL_PACKAGES` permission, no new Rust/Gradle/npm dependencies, and no changes to `shared/contract.ts` or `src-tauri/src/contract.rs`.
- Preserve existing Windows, Linux, and macOS release artifacts and `latest.json` metadata unchanged (Android does not use Tauri's `latest.json` updater).

### Budget and dependencies

Approved budget: **six tasks (`5C-01` through `5C-06`)**, each planned as one roughly 30-minute session (about three planned hours). Keystore backup drills, release R8/NDK builds, and physical-device upgrade runs can extend elapsed time. This estimate is not a time guarantee.

Prerequisites before `5C-04`: any owner-provided physical `arm64-v8a` Android 10+ (API 29+) device (for example `OnePlus BE2011` API 29 or `CUBOT P90` API 35) and an owner-provisioned release keystore with a verified offline backup.

Stop for owner review if any task would require new contract fields, a new dependency, a `minSdk` change not approved above, a licensing change, or an architecture change.

## Verification

Gate 5C verification cases (`scripts/gate-5c/verify.ps1`) are added by their owning tasks. Keep full build logs and local APKs under ignored `work/android/`; do not commit or publish Android build outputs.

- **V0 (`5C-01` plan):** resolve every changed relative Markdown link, verify `docs/STATE.md` stays at or below 70 lines, run `git diff --check`, and, after staging, run `git diff --cached --check`.
- **V1 (`5C-02` signed release APK and keystore backup):** confirm the owner keystore backup drill record (public SHA-256 fingerprint only, zero secrets in repo/logs); build the signed `arm64-v8a` release APK (`tauri android build --apk --target aarch64 --ci`); verify `apksigner verify` matches the pinned certificate SHA-256 fingerprint; confirm `lib/` contains only `arm64-v8a`, zero `.aab` exists, 5A-06 payload hashes match inside the release APK, R8 keep rules are present, and record release APK size in bytes. Command: `powershell -NoProfile -File scripts/gate-5c/verify.ps1 -Case release-apk`.
- **V2 (`5C-03` Android app-update discovery and link handoff):** run `npm run check:contracts`, `npm run build`, `npm run test:ui`, `cargo fmt --check --manifest-path src-tauri/Cargo.toml`, `cargo test --manifest-path src-tauri/Cargo.toml`, and focused Android Rust/Kotlin/UI update tests verifying 24h throttle, stable-only semver comparison, exact `Zownload_<version>_arm64-v8a.apk` selection, draft/prerelease/wrong-ABI/duplicate/untrusted-URL rejection, `Intent.ACTION_VIEW` handoff, and Android **Download new APK** en/es labels without desktop regression. Command: `powershell -NoProfile -File scripts/gate-5c/verify.ps1 -Case app-update`.
- **V3 (`5C-04` physical-device clean install, release runtime, and same-key upgrade):** on any physical `arm64-v8a` Android 10+ (API 29+) device (for example `OnePlus BE2011` API 29 or `CUBOT P90` API 35), clean-install the signed lower-version release APK (`0.0.3` / `versionCode 3`), verify the R8 release runtime (single download to MediaStore Downloads + foreground service + persisted history/settings), verify FR-76 update notice and **Download new APK** browser handoff against a controlled fixture, perform an in-place upgrade to the signed candidate APK (`0.0.4` / `versionCode 4`) signed with the same keystore, and verify upgraded version, persisted data survival, and post-upgrade download. Record device/API/ABI, both APK SHA-256 hashes, signing certificate fingerprint, sizes, outcomes, and limits. Command: `powershell -NoProfile -File scripts/gate-5c/verify.ps1 -Case device-upgrade`.
- **V4 (`5C-05` release workflow and allowlist guard):** run workflow/helper unit tests proving the allowlist accepts only `Zownload_<version>_arm64-v8a.apk`, rejects `.aab`, extra ABIs, wrong signing fingerprint, or mismatched engine payload hashes, and leaves desktop assets/`latest.json` untouched. Because the 5A-06 blocker stays open during Gate 5C, verify workflow and packaging locally without uploading APKs to CI artifacts or draft releases. Command: `powershell -NoProfile -File scripts/gate-5c/verify.ps1 -Case release-workflow`.
- **V5 (`5C-06` docs, compliance, and checkpoint):** verify `README.md` Android install instructions match `PROJECT.md:307`, verify AC-20/AC-22/AC-23/AC-36 Android evidence links and release APK size record, run `git diff --check`, and confirm no secret or APK is tracked. Command: `powershell -NoProfile -File scripts/gate-5c/verify.ps1 -Case checkpoint`.

## Tasks

Each task uses its own `task-<id>` branch, work commit, separate `docs/STATE.md` commit, and PR. Tasks `5C-02` and `5C-03` are independent now that `5C-01` is accepted; `5C-04` and `5C-05` depend on both `5C-02` and `5C-03`; `5C-06` depends on `5C-02` through `5C-05`.

### 5C-01 — Gate 5C plan, budget, and owner decisions — ACCEPTED 2026-11-28

- Goal: record Gate 5B acceptance posture and prepare this scoped Gate 5C plan, verification matrix, budget, and owner decision checklist.
- Files to touch: `docs/gates/gate-5c.md`, `docs/STATE.md`.
- Read: `PROJECT.md:180-211,228-233,289-308,341-358,618-629,630-645,646-693,734-745,787-793`; `docs/STATE.md`; `docs/gates/evidence/5b/checkpoint.md`; `docs/gates/evidence/5a/5a-06-package-provenance.md`.
- Dependencies: Gate 5B acceptance (received 2026-11-28).
- Acceptance: V0 passes; relative Markdown links resolve; `docs/STATE.md` remains at or below 70 lines; no source, workflow, dependency, binary, or public contract files change.
- Result: Owner accepted the Gate 5C plan, six-session budget checkpoint, and all four decisions on 2026-11-28.
- Exact verification command: `git diff --check`.

### 5C-02 — Keystore backup procedure, Gradle signing, R8 rules, and signed arm64 APK build

- Goal: establish the owner-held release keystore backup procedure, wire environment-driven Gradle release signing and R8 keep rules, and verify the signed `arm64-v8a` release APK locally.
- Files to touch: `src-tauri/gen/android/app/build.gradle.kts`, `src-tauri/gen/android/app/proguard-rules.pro`, `package.json`, `docs/toolchain.md`, `scripts/gate-5c/`, `docs/gates/evidence/5c/`.
- Read: `PROJECT.md:289-308,341-358,618-629,630-645,673-684,787-793`; `docs/gates/evidence/5a/5a-06-package-provenance.md`; consult current Android Gradle signing, R8/ProGuard, and Tauri Android build documentation through Context7 before code changes.
- Dependencies: `5C-01` plan and owner decisions accepted; owner-provisioned release keystore and backup verification. Independent of `5C-03`.
- Acceptance: V1 passes; `apksigner verify` matches the owner's public signing certificate SHA-256 fingerprint; APK contains only `arm64-v8a` native libraries and verified 5A-06 payloads; zero `.aab` or secrets are stored or logged; release APK size is recorded.
- Result: Completed on 2026-11-28 (`V1` passed; `43,446,239` bytes after `5C-03`/`5C-04` update); see [5C-02 evidence](evidence/5c/5c-02-release-apk.md).
- Exact verification command: `powershell -NoProfile -File scripts/gate-5c/verify.ps1 -Case release-apk`.

### 5C-03 — Android stable GitHub release check and APK link handoff (FR-76)

- Goal: implement Android stable GitHub Releases API discovery (24-hour throttle, strict `Zownload_<version>_arm64-v8a.apk` validation), Android-specific **Download new APK** UI copy, and browser link handoff via `Intent.ACTION_VIEW`.
- Files to touch: `src-tauri/src/lib.rs`, `src-tauri/src/app_update.rs`, `src-tauri/src/commands/mod.rs`, `src-tauri/src/engine/android.rs`, `src-tauri/gen/android/app/src/main/java/com/zownload/app/AndroidEnginePlugin.kt`, `src/components/SettingsShell.tsx`, `shared/i18n/en.ts`, `shared/i18n/es.ts`, focused Rust/UI tests, `scripts/gate-5c/`, `docs/gates/evidence/5c/`.
- Read: `PROJECT.md:180-195,228-233,289-308,555-597,618-645,673-684`; consult current Tauri mobile-plugin and Android `Intent.ACTION_VIEW` documentation through Context7 before code changes.
- Dependencies: `5C-01` plan and canonical asset name decision accepted; no contract or dependency changes. Independent of `5C-02`.
- Acceptance: V2 passes; 24-hour throttle, stable semver check, asset validation, browser handoff, and en/es **Download new APK** UI copy pass without desktop regression.
- Result: Completed on 2026-11-28 (`V2` passed, with Android HTTPS via Kotlin `HttpsURLConnection` verified in `5C-04`); see [5C-03 evidence](evidence/5c/5c-03-app-update.md).
- Exact verification command: `powershell -NoProfile -File scripts/gate-5c/verify.ps1 -Case app-update`.

### 5C-04 — Physical-device clean install, release-build smoke, and same-key upgrade

- Goal: prove clean installation, R8 release runtime behavior, FR-76 update link handoff, and in-place upgrade over an older release APK signed with the same keystore on any physical `arm64-v8a` Android 10+ (API 29+) device.
- Files to touch: focused release fixes if needed, `scripts/gate-5c/`, `docs/gates/evidence/5c/`.
- Read: `PROJECT.md:289-308,630-645,673-684,787-793`; `5C-02` and `5C-03` evidence.
- Dependencies: `5C-02` and `5C-03`; any owner-provided physical `arm64-v8a` Android 10+ (API 29+) device (for example `OnePlus BE2011` API 29 or `CUBOT P90` API 35) and approved upgrade version pair.
- Acceptance: V3 passes; clean install, MediaStore single download, FR-76 browser handoff, same-key upgrade preserving persisted data, and post-upgrade download pass with device/hash/size evidence recorded.
- Result: Completed on 2026-11-28 (`V3` passed on physical `OnePlus BE2011` API 29, `0.0.3` -> `0.0.4`); see [5C-04 evidence](evidence/5c/5c-04-device-upgrade.md).
- Exact verification command: `powershell -NoProfile -File scripts/gate-5c/verify.ps1 -Case device-upgrade`.

### 5C-05 — Android release workflow, allowlist guard, and provenance verification

- Goal: add the Android release CI workflow and allowlist/provenance guard enforcing one signed `Zownload_<version>_arm64-v8a.apk`, matching certificate fingerprint, and verified 5A-06 payloads without disturbing desktop artifacts or `latest.json`.
- Files to touch: `.github/workflows/android-release.yml`, `scripts/gate-5c/`, `docs/toolchain.md`, `docs/gates/evidence/5c/`.
- Read: `PROJECT.md:289-308,618-629,630-645,673-684,787-793`; `.github/workflows/macos-release.yml`; `5C-02` and `5C-03` evidence; consult current GitHub Actions and Tauri Android CI documentation through Context7 before workflow changes.
- Dependencies: `5C-02` and `5C-03`. Because the 5A-06 distribution blocker stays open during Gate 5C, this task runs local-only validation with no APK uploads to CI artifacts or draft releases.
- Acceptance: V4 passes; allowlist accepts only `Zownload_<version>_arm64-v8a.apk`, rejects `.aab`/extra ABIs/wrong cert/mismatched payload hashes, preserves desktop assets/`latest.json`, and keeps signing secrets out of logs and repo.
- Result: Completed on 2026-11-28 (`V4` passed); see [5C-05 evidence](evidence/5c/5c-05-release-workflow.md).
- Exact verification command: `powershell -NoProfile -File scripts/gate-5c/verify.ps1 -Case release-workflow`.

### 5C-06 — Android install documentation, compliance summary, and Gate 5C checkpoint

- Goal: document Android sideload and same-key upgrade requirements in `README.md`, consolidate AC-20/AC-22/AC-23/AC-36 Android evidence, and record the Gate 5C checkpoint for owner review.
- Files to touch: `README.md`, `docs/gates/evidence/5c/checkpoint.md`, `docs/gates/evidence/5c/tasks.md`, `docs/gates/gate-5c.md`, `docs/STATE.md`.
- Read: `PROJECT.md:289-308,618-629,646-693,734-745,787-793`; `5C-02` through `5C-05` evidence.
- Dependencies: `5C-02` through `5C-05`.
- Acceptance: V5 passes; `README.md` covers `arm64-v8a` sideload, unknown-apps/Play Protect steps, and same-key update behavior; checkpoint maps AC-20, AC-22, AC-23, and AC-36 Android status and any open release items. Stop for explicit owner acceptance before Phase 6.
- Result: Completed on 2026-11-28 (`V5` passed; ready for owner review); see [Gate 5C checkpoint](evidence/5c/checkpoint.md) and [task evidence](evidence/5c/tasks.md).
- Exact verification command: `powershell -NoProfile -File scripts/gate-5c/verify.ps1 -Case checkpoint`.

## Delivery

Commit each verified task and the corresponding `docs/STATE.md` update on its `task-<id>` branch, then open a PR. Never merge, force-push, publish a release, commit signing secrets, or upload/share Android APKs while the 5A-06 distribution blocker remains open. Do not start Phase 6 (`Gate 6A`) until the owner explicitly accepts the Gate 5C checkpoint.
