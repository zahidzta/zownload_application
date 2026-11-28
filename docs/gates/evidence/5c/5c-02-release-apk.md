<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 5C-02 — Keystore backup, Gradle release signing, R8 rules, and signed arm64 APK

## Result

V1 passed locally on 2026-11-28 with `powershell -NoProfile -File scripts/gate-5c/verify.ps1 -Case release-apk`.

- Artifact (strictly local, ignored under `work/android/gate-5c/`): `work/android/gate-5c/Zownload_0.0.4_arm64-v8a.apk`
- Version: `0.0.4` (`versionCode 4`), `minSdk = 24`, `targetSdk = 36`, ABI: `arm64-v8a` only
- Release APK size: `43,446,239` bytes (updated after `5C-03`/`5C-04` Android HTTPS update bridge; initial `5C-02` build was `43,402,679` bytes)
- APK SHA-256: `cd5bf40a275c2bcb85e7d3952dacf7c528b7c5a5a3755a42761a37e7db5d5f71`
- Signing certificate SHA-256 (public): `b2260319c0cad655bc1e13646005569966ba28ef307c685182fecdd85ab1d86b`
- Signing algorithm: RSA-4096 PKCS12 (`alias = zownload-release`) stored outside the repository at `C:\Users\zahid\zownload-signing\zownload-release.keystore`

## Verified checks

- **V1 (`scripts/gate-5c/verify.ps1 -Case release-apk`):**
  - Confirmed zero `.apk`, `.aab`, `.keystore`, `.jks`, `.p12`, or `signing.properties` files are tracked in Git.
  - Built release APK via `npm run android:release` (`tauri android build --apk --target aarch64 --ci`) using pinned Corretto `21.0.11.10.1`, AGP `9.3.1` R8 optimization, and `src-tauri/gen/android/app/proguard-rules.pro`.
  - Confirmed zero `.aab` files were produced.
  - Confirmed `apksigner verify --verbose --print-certs` matches the pinned public SHA-256 fingerprint in `scripts/gate-5c/release-config.json`.
  - Confirmed `lib/` contains only `lib/arm64-v8a/` native libraries (zero `armeabi-v7a`, `x86`, `x86_64`) and all 4,230 staged 5A-06 payload files (including all 4,219 members of `assets/python-runtime.zip`) match exact byte sizes and SHA-256 hashes with no legacy `0.18.1` artifacts.

## Keystore backup posture and limits

- Signing credentials and the PKCS12 keystore live outside the repository under `C:\Users\zahid\zownload-signing\` with restricted user ACLs and are excluded via `.gitignore`.
- The backup and readability drill procedure is documented in [`docs/toolchain.md`](../../../toolchain.md#keystore-backup-and-readability-drill-procedure). Owner confirmation of the offline backup copy and readability drill remains required before closing the Gate 5C checkpoint.
- The 5A-06 Android distribution blocker remains open; this APK stays strictly local.
