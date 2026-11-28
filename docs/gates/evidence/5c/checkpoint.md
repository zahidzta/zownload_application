<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 5C — Signed Android APK release checkpoint

## Status

**Ready for owner review (not yet accepted).** All implementation and verification tasks (`5C-02` through `5C-06`) passed locally on branch `task-5c-02-06`; explicit owner acceptance is required before Phase 6 (`Gate 6A`). The [5A-06 Android distribution blocker](../5a/5a-06-package-provenance.md) remains open, so all APKs stay strictly local.

## Release APK measurements and signing identity

- **Canonical asset name:** `Zownload_<version>_arm64-v8a.apk`
- **Release APK size (`0.0.4`, `versionCode 4`, `arm64-v8a`):** `43,446,239` bytes (`41.43 MiB`)
- **Candidate `0.0.4` APK SHA-256:** `cd5bf40a275c2bcb85e7d3952dacf7c528b7c5a5a3755a42761a37e7db5d5f71`
- **Lower `0.0.3` APK SHA-256 (`versionCode 3`):** `5ec0047a810648426959c588352d71d4a3bce2ccc5778faf7332dafad90dafa0` (`43,446,239` bytes)
- **Public signing certificate SHA-256:** `b2260319c0cad655bc1e13646005569966ba28ef307c685182fecdd85ab1d86b`

## Acceptance criteria review (Android)

| Criterion | Evidence and observed outcome | Status |
|---|---|---|
| **AC-20** | [5C-02](5c-02-release-apk.md), [5C-04](5c-04-device-upgrade.md), and [`README.md`](../../../../README.md#android-installation) prove one signed `arm64-v8a` APK (`43,446,239` bytes) installs cleanly on `OnePlus BE2011` (API 29) with no terminal or extra dependency downloads, and document sideload/Play Protect/same-key upgrade steps. | Passes Gate 5C local and device verification. |
| **AC-22** | [5C-03](5c-03-app-update.md) and [5C-04](5c-04-device-upgrade.md) verify 24h-throttled GitHub `releases/latest` discovery, real HTTPS check (`Zownload is up to date.`) in release `0.0.3`/`0.0.4`, Android en/es **Download new APK** / **Descargar nuevo APK** copy, and `Intent.ACTION_VIEW` browser handoff against controlled fixture `0.0.9`. | Passes Gate 5C unit, UI, and device verification. |
| **AC-23** | [5C-05](5c-05-release-workflow.md) and [`.github/workflows/android-release.yml`](../../../../.github/workflows/android-release.yml) enforce the single `Zownload_<version>_arm64-v8a.apk` allowlist, pinned signing fingerprint, 5A-06 payload hashes, zero `.aab`/extra ABIs, and unchanged desktop assets/`latest.json`, with no CI APK uploads while 5A-06 stays open. | Passes Gate 5C local workflow/allowlist verification. |
| **AC-36** | [5C-02](5c-02-release-apk.md), [5C-05](5c-05-release-workflow.md), [5A-06 provenance](../5a/5a-06-package-provenance.md), [engine sources](../../../engine-sources.md), [engine builds](../../../engine-builds.md), and [third-party notices](../../../THIRD-PARTY-NOTICES.md) preserve GPL-3.0-or-later, notices, pinned toolchains, and verified payload/source checksums inside the signed release APK. | Passes Gate 5C Android package compliance (legal review before public release remains open). |

## Open release items and limits

- **Owner offline keystore backup drill confirmation:** The RSA-4096 PKCS12 keystore was created outside the repository (`C:\Users\zahid\zownload-signing\zownload-release.keystore`); the owner must confirm copying it to an offline backup medium and completing the readability drill in [`docs/toolchain.md`](../../../toolchain.md#keystore-backup-and-readability-drill-procedure).
- **5A-06 Android distribution blocker remains OPEN:** No APK/build may be uploaded or shared until the owner explicitly closes the 5A-06 blocker.
- **API 24–28 MediaStore limitation:** `minSdk = 24` stays as approved in 5C-01, while public MediaStore Downloads output targets Android 10 / API 29+ (`NFR-09` cleanup deferred to Phase 6).
- **Pre-release items outside Gate 5C:** Legal review before first public release, Windows v0.0.2 resource rebuild/review, physical-device touch/AT review (`6A`), and full multi-platform release rehearsal (`6B`).
