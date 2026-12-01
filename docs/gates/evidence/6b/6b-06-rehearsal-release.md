<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 6B-06 — Full Prerelease Rehearsal (`app-v0.0.5`) and Windows Upgrade CI Review

- **Task:** `6B-06`
- **Version:** `0.0.5` (`app-v0.0.5`, GitHub Prerelease ID `462839830`)
- **Targets:** Windows x64, Linux x64, Android `arm64-v8a` (macOS deferred post-v1)

## 1. Passing CI Workflow Runs

| Workflow | Scope | Run URL | Conclusion |
|---|---|---|---|
| `windows-release.yml` (`windows`) | Signed Windows NSIS `.exe` + WiX `.msi` + `.sig`s + baseline `latest.json` | [46340691555](https://github.com/zahidzta/zownload_application/actions/runs/46340691555) | `success` |
| `windows-release.yml` (`linux`) | Signed Linux `.AppImage` + `.deb` + `.sig`s + merged `latest.json` | [46345789250](https://github.com/zahidzta/zownload_application/actions/runs/46345789250) | `success` |
| `android-release.yml` | Signed `arm64-v8a` APK (`b2260319c0cad655bc1e13646005569966ba28ef307c685182fecdd85ab1d86b`) + unified `verify-release.py` 10/10 verification (`Minisign` + `apksigner`) | [46348855545](https://github.com/zahidzta/zownload_application/actions/runs/46348855545) | `success` (`release-helper-test`, `owner-android-draft-release`, `owner-v1-release-verify`) |
| `windows-install-review.yml` | Controlled installed Windows upgrade review (`0.0.4` -> `0.0.5` across `main` -> `task-6b-02-08`) | [46341809854](https://github.com/zahidzta/zownload_application/actions/runs/46341809854) | `success` |

The passing `windows-install-review.yml` run ([46341809854](https://github.com/zahidzta/zownload_application/actions/runs/46341809854)) closes the pending Windows `v0.0.2` resource-mismatch upgrade follow-up recorded in `docs/STATE.md` using a clean signed `0.0.4 -> 0.0.5` build.

## 2. Verified 10/10 Assets on `app-v0.0.5` (Prerelease `462839830`)

| Asset ID | Filename | Bytes | SHA-256 |
|---:|---|---:|---|
| `810935945` | `latest.json` | `2497` | `fd8bd60c22106fd09a69aa29d88a1e6a3d7404d53104dbba601700684968cc17` |
| `810825799` | `Zownload_0.0.5_x64-setup.exe` | `33994567` | `7ad31dbdc75970b47984f4f98a7c6fa581ca83d10e17d1054437dc40ac6922a8` |
| `810825876` | `Zownload_0.0.5_x64-setup.exe.sig` | `436` | `a4b4d965add9690915619847503f28bf1fb3e04095d467da788ea840717c740b` |
| `810825642` | `Zownload_0.0.5_x64_en-US.msi` | `39460864` | `e74934e46b92efc3e910cb81e215bc4ea390b1f197ceb217eb72fec5d99fa462` |
| `810825766` | `Zownload_0.0.5_x64_en-US.msi.sig` | `436` | `f58033a5585d1150a70ba5e1890317b53ef78760e4eebeeee695d6e4ebf7b222` |
| `810935621` | `Zownload_0.0.5_amd64.AppImage` | `150788600` | `f4947d536b78107f6b8801c278ab5687bdca944a3082d3412ae3241be79e029f` |
| `810935623` | `Zownload_0.0.5_amd64.AppImage.sig` | `440` | `a6e2ca31fafb34465f5162d55b9038be5c191d7bea27d3c6a593eb36cfee6110` |
| `810935625` | `Zownload_0.0.5_amd64.deb` | `75114490` | `7efe0d54c20ba5bf3f8ecb42f53023a329c1b711e380a3bad0a962dc54b1ce90` |
| `810935620` | `Zownload_0.0.5_amd64.deb.sig` | `432` | `8d93039abc7b62405f304e6f0e975f671cfc8bf88e0da87c3fa2cfb9f50b7d78` |
| `811030795` | `Zownload_0.0.5_arm64-v8a.apk` | `43861939` | `0b3922a7f5b9f6b80578b0e7d385ba41184cf19e7131385527f21d00964fc2ef` |

## 3. Compliance Bundle (`compliance-v0.0.5`)

Built and verified locally under ignored `work/gate-6b/compliance-v0.0.5/` using `scripts/gate-6b/build-compliance-bundle.py build --version 0.0.5 --include-local-sources` (manifest, notices/recipes archive, and all 24 corresponding source archives):

```text
0bb0cdebf910584c7c6d235b573c739c56ace14a54148da75ef4260aa3095183  zownload-0.0.5-compliance-manifest.json
2b6e5cb669cae9964c5ebabadbfe31b19075e5ef20d2606b21984cb0c1177bb2  zownload-0.0.5-corresponding-sources.tar.gz
db590d76a38be469b3981c47a9d85e1957a2268e5f32570053e470281500a809  zownload-0.0.5-notices-and-recipes.tar.gz
```

*(Publishing the `compliance-v0.0.5` GitHub Release remains an owner-executed step per repository release policy.)*

## 4. Verification (`V5`)

- Command: `powershell -NoProfile -File scripts/gate-6b/verify.ps1 -Case rehearsal`
- Result: `PASS` (`app-v0.0.5` verified at 10/10 assets via [scripts/gate-6b/verify-release.py](../../../../scripts/gate-6b/verify-release.py) with local `apksigner.bat` and CI `Minisign` + `apksigner`; `compliance-v0.0.5` `SHA256SUMS.txt` verified; Markdown links and `git diff --check` passed).
