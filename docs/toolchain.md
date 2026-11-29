# Gate 0A toolchain and OS matrix

Selected 2026-10-17 for the empty Tauri 2 foundation. The JavaScript/Rust scaffold and Android project are present. The Android debug APK build passed in 0A-09, hosted CI passed in 0A-10 and 0A-12, and a clean Windows checkout passed in 0A-11. Gate 0A awaits the owner's checkpoint review and explicit acceptance.

**Android NDK build pin: r30 (`30.0.16248370`).** The r27c version in the NDK review is a dated local-installation observation. The setup and verification commands below use r30.

## Exact versions

| Component | Pin | Evidence / use |
|---|---|---|
| Tauri runtime crate | `tauri = 2.12.4` | Latest stable v2 release at selection; [Tauri release](https://github.com/tauri-apps/tauri/releases/tag/tauri-v2.12.4). Do not use the v3 alpha. |
| Tauri build crate | `tauri-build = 2.7.3` | [Tauri build release](https://github.com/tauri-apps/tauri/releases/tag/tauri-build-v2.7.3). |
| Tauri npm CLI | `@tauri-apps/cli = 2.12.0` | [Tauri CLI release](https://github.com/tauri-apps/tauri/releases/tag/tauri-cli-v2.12.0). Pin exactly in `package.json`/lockfile in 0A-03. |
| Rust and Cargo | `1.99.1` | [Rust 1.99.1 release notes](https://doc.rust-lang.org/releases.html#version-1991-2026-10-15); install with rustup and select the MSVC host on Windows per [Tauri prerequisites](https://tauri.app/start/prerequisites/). |
| Node.js | `24.22.0` LTS | [Node 24.22.0 release](https://nodejs.org/en/blog/release/v24.22.0); Tauri recommends Node LTS for a JavaScript frontend in its [prerequisites](https://tauri.app/start/prerequisites/). |
| Package manager | `npm 11.19.1` | Bundled with Node 24.22.0 per its [release notes](https://nodejs.org/en/blog/release/v24.22.0). Use `npm ci` after 0A-02 commits its lockfile. |
| JDK | Amazon Corretto `21.0.11.10.1` (Java `21.0.11`) | [Corretto release](https://github.com/corretto/corretto-21/releases/tag/21.0.11.10.1). The owner selected Corretto 21 for 0A-09, superseding the earlier Temurin 17 pin. [Gradle's compatibility matrix](https://docs.gradle.org/current/userguide/compatibility.html) supports running Gradle 9.6.1 on Java 21; [AGP 9.3](https://developer.android.com/build/releases/agp-9-3-0-release-notes) requires at least JDK 17. |
| Android NDK | r30, `30.0.16248370` | Google's [NDK download page](https://developer.android.com/ndk/downloads) identifies r30 as its current LTS and gives this `ndkVersion`. |
| Android SDK platform | Android 16, API `36` (`platforms;android-36`) | [Stable Android 16 SDK platform](https://developer.android.com/tools/releases/platforms). Set `compileSdk = 36`; set `targetSdk = 36` for the skeleton, subject to Android behavior checks in later gates. |
| Android SDK Build-Tools | `36.0.0` (`build-tools;36.0.0`) | [AGP 9.4 compatibility table](https://developer.android.com/build/releases/agp-9-4-0-release-notes) lists Build-Tools 36.0.0. |
| Android SDK Platform-Tools | `37.0.3` (`platform-tools`) | Google's [Platform-Tools release notes](https://developer.android.com/tools/releases/platform-tools) list 37.0.3 as the November 2026 release. The CI action installs the current package, so the workflow checks this resolved revision. |
| Android SDK Command-Line Tools | `22.0` (`cmdline-tools;22.0`, standalone archive build `15859902`) | Google's [current standalone download](https://developer.android.com/studio#command-line-tools-only) names archive build `15859902`; install the versioned SDK package to avoid a moving `latest` path. |
| Tauri updater plugin | `2.13.0` | Already required by `PROJECT.md:385`; [updater release](https://github.com/tauri-apps/plugins-workspace/releases/tag/updater-v2.13.0). No updater code belongs in Gate 0A. |

### NDK version review (2026-10-17)

The local SDK initially had r27c (`27.2.12479018`), a dated observation of this Windows machine. Within the r27 series, r27d (`27.3.13750724`) is the better choice: Android's [r27 changelog](https://github.com/android/ndk/wiki/Changelog-r27#r27d) records a newer Clang build and fixes for `lldb.sh` on paths with spaces and for Python lookup on macOS. Android's [unsupported downloads list](https://github.com/android/ndk/wiki/Unsupported-Downloads#r27d) confirms the exact r27d version and classifies it as obsolete. The [NDK release page](https://github.com/android/ndk/wiki#ndk-r30-2026-lts) lists r30 (`30.0.16248370`) as the supported LTS. Keep r30 as the Gate 0A pin, consistent with the current stable toolchain rule in `PROJECT.md:389`.

## Android project pins (0A-08)

`npm run tauri -- android init --ci --skip-targets-install` with Tauri CLI 2.12.0 generated `src-tauri/gen/android`. The generated wrapper pins **Gradle 9.6.1**, and both generated build scripts pin **Android Gradle Plugin 9.3.1**; the root build script pins **Kotlin Gradle Plugin 2.2.10**. These generated versions are retained. [Tauri 2.12's Android template notes](https://github.com/tauri-apps/tauri-docs/blob/v2/src/content/docs/blog/tauri-2.12.mdx) describe the move to Gradle 9 and Kotlin 2; [Android's AGP compatibility guidance](https://developer.android.com/build/releases/about-agp) documents the Gradle/JDK relationship.

The generated app module explicitly sets `compileSdk = 36`, `targetSdk = 36`, `minSdk = 24`, `buildToolsVersion = "36.0.0"`, and `ndkVersion = "30.0.16248370"`, matching the selected SDK, Build-Tools, NDK and OS pins above. The template's API 37 defaults were changed to API 36 because API 36 is the Gate 0A platform pin. Java and Kotlin compile targets remain 17 while Gradle runs on pinned Corretto 21 through `JAVA_HOME`; [Android's JDK guidance](https://developer.android.com/build/jdks) distinguishes the Gradle runtime from source and target compatibility. The existing 0C spike bridge is not the production engine; 5A-06 excludes its four AAR-dependent Kotlin classes from the package-only debug variant.

After installing the pinned Corretto JDK/SDK and running the Rust target setup above, use these commands from the repository root on Windows:

```powershell
$env:ANDROID_HOME = Join-Path $env:LOCALAPPDATA 'Android\Sdk'
$env:JAVA_HOME = '<installed Corretto 21.0.11.10.1 JDK directory>'
$env:NDK_HOME = Join-Path $env:ANDROID_HOME 'ndk\30.0.16248370'
npm ci
npm run android:debug
```

`android:debug` requests one `aarch64` debug APK through the Tauri CLI. The APK build and resulting path are **0A-09** evidence; 0A-08 only initializes and checks the generated project. Command-Line Tools 22.0 and Platform-Tools 37.0.1 were installed on 2026-10-18.

## Setup commands

Use the linked vendor downloads for the exact Node and Corretto releases; install Microsoft C++ Build Tools with the **Desktop development with C++** workload and WebView2 for Windows development, as described by [Tauri](https://tauri.app/start/prerequisites/). On macOS, run `xcode-select --install`. On Ubuntu, install the [Tauri Linux prerequisites](https://tauri.app/start/prerequisites/#linux) for the chosen runner image.

From the repository root, after installing Rust via [rustup](https://rustup.rs/) and the vendor Node/JDK packages:

```powershell
rustup toolchain install 1.99.1 --profile minimal
rustup component add rustfmt --toolchain 1.99.1
rustup target add aarch64-linux-android --toolchain 1.99.1
node --version
npm --version
rustc +1.99.1 --version
java -version
```

For Android on Windows, download Google's Command-Line Tools archive linked above and place its inner `cmdline-tools` contents under `%LOCALAPPDATA%\Android\Sdk\cmdline-tools\22.0` so `22.0\bin\sdkmanager.bat` exists. Set `ANDROID_HOME` to `%LOCALAPPDATA%\Android\Sdk` and `JAVA_HOME` to the installed Corretto 21 directory. Then run in PowerShell (use the equivalent SDK path on macOS/Linux):

```powershell
$env:ANDROID_HOME = Join-Path $env:LOCALAPPDATA 'Android\Sdk'
& "$env:ANDROID_HOME\cmdline-tools\22.0\bin\sdkmanager.bat" --install 'platforms;android-36' 'build-tools;36.0.0' 'platform-tools' 'cmdline-tools;22.0' 'ndk;30.0.16248370'
& "$env:ANDROID_HOME\cmdline-tools\22.0\bin\sdkmanager.bat" --licenses
$env:NDK_HOME = Join-Path $env:ANDROID_HOME 'ndk\30.0.16248370'
& "$env:ANDROID_HOME\cmdline-tools\22.0\bin\sdkmanager.bat" --list_installed
```

Verify `source.properties` reports Platform-Tools `37.0.3`, Command-Line Tools `22.0`, NDK `30.0.16248370`, and Build-Tools `36.0.0`. The exact Android install and build results belong in 0A-08/0A-09, after the scaffold exists.

## Minimum OS and validation matrix

| Target | Selected minimum / test baseline | Evidence and later proof |
|---|---|---|
| Windows x64 | Windows 10 version 1803 or later | [Tauri prerequisites](https://tauri.app/start/prerequisites/#windows) identify WebView2 availability from 1803. Test clean Windows 10/11 installs before release. Set Tauri `bundle.windows.webviewInstallMode.type` to `downloadBootstrapper` for both NSIS and MSI to keep the WebView2 payload out of the installers; Internet is required only if the runtime is absent. See [Tauri installer options](https://tauri.app/distribute/windows-installer/#webview2-installation-options). |
| macOS x64 | macOS 10.15 or later | Set `bundle.macOS.minimumSystemVersion` to `10.15` with `src-tauri/tauri.macos-x64.conf.json`; Gate 4B-02 builds and tests the x86_64 engine, with minimum-OS install proof in 4B-04. |
| macOS arm64 | macOS 11.0 or later | Set `bundle.macOS.minimumSystemVersion` to `11.0` with `src-tauri/tauri.macos-arm64.conf.json`; Gate 4B-02 builds and tests the arm64 engine, with minimum-OS install proof in 4B-04. |
| Android arm64-v8a | Android 7.0 / API 24 or later | [Tauri Android minimum](https://tauri.app/distribute/google-play/) and [config default](https://tauri.app/reference/config/#minsdkversion) are API 24. Set `bundle.android.minSdkVersion = 24`; build the skeleton in 0A-09 and test an API 24 device/emulator and a current Android version in the Android spike. |
| Linux x64 | Ubuntu 24.04 LTS is the Gate 0A CI build baseline; minimum user distribution is set in Stage 4A | `PROJECT.md:208` explicitly defers the Linux support matrix to Stage 4A. [Tauri Linux prerequisites](https://tauri.app/start/prerequisites/#linux) vary by distribution. Gate 0A CI can prove this build baseline, not a portable minimum. |

The macOS minima are the per-architecture baselines approved in Gate 4B-01; the two Tauri overlays enforce them independently. Gate 4B native clean-install proof is still required on the corresponding minimum OS versions. The selected Windows `downloadBootstrapper` mode keeps WebView2 payloads out of the installers; Internet is required only when the runtime is absent, as documented in `PROJECT.md:200` and the Windows installation instructions.

## Gate 4B-02 macOS runtime builds

The hosted runtime matrix uses `macos-15-intel` for x86_64 and `macos-15`
for arm64. Gate 4B-02 run [43355603828](https://github.com/zahidzta/zownload_application/actions/runs/43355603828)
reported macOS 15.7.9 on the Intel runner and macOS 15.8.2 on the arm64 runner.
Both used Xcode 16.4 build 16F6, the macOS 15.5 SDK, Apple clang 17.0.0
(`clang-1700.0.13.5`), and GNU Make 3.81. These match the clean Gate 0B
QuickJS builds. The runner supplies Xcode/Command Line Tools (`clang`, `ar`,
`ranlib`, `nm`, `strip`), `make`, `curl`, `tar`, `file`, `shasum`, and `otool`;
the macOS engine script fails if any required tool or pinned version is absent.
Node/npm and Rust versions are the same pins as Foundation CI: Node 24.22.0/npm
11.19.1 and Rust 1.99.1. The [4B-02 evidence](gates/evidence/4b/4b-02.md)
records each runner architecture, baseline, engine hash, and result.

From the repository root on each matching runner, run:

```bash
bash scripts/gate-4b/build-macos-engine.sh --verify
npm ci
npm run check:contracts
npm run build
npm run test:ui
cargo fmt --check --manifest-path src-tauri/Cargo.toml
ZOWNLOAD_TEST_REAL_ENGINE=1 cargo test --manifest-path src-tauri/Cargo.toml
```

The build pins x86_64 to macOS 10.15 and arm64 to macOS 11.0 using
`MACOSX_DEPLOYMENT_TARGET`. Hosted build/test success on macOS 15 does not by
itself prove execution on those minimum versions; Gate 4B-04 owns that native
install review.

## Gate 4B-03 macOS package and updater builds

The [`macOS release workflow`](../.github/workflows/macos-release.yml) uses
the same pinned Node `24.22.0` / npm `11.19.1`, Rust `1.99.1`, Xcode 16.4,
and macOS 15.5 SDK recorded for Gate 4B-02. It builds x86_64 on
`macos-15-intel` and arm64 on `macos-15`, using `dmg` as the only installer
format. The owner-dispatched release job uses the configured
`TAURI_SIGNING_PRIVATE_KEY` Actions secret and installs Minisign to verify
each updater signature and reject modified archives. It builds the designated
lower version `0.0.3` on both architectures as an unpublished Actions
artifact, then adds the higher `0.0.4` packages and updater entries to an
owner-created draft whose tag matches `src-tauri/tauri.conf.json`. The workflow
does not create or publish releases. Exact runner/tool versions, both
versions' package hashes, and the candidate ID/tag are recorded in the
[4B-03 evidence](gates/evidence/4b/4b-03.md) after the hosted run.

## Local installation evidence on 2026-10-17

Before scaffold work, this Windows checkout reported Node `24.14.0`, npm `11.21.0`, Rust/Cargo `1.99.0`, and Oracle JDK `26.0.2`; its SDK had Command-Line Tools `19.0`, Platform-Tools `37.0.0`, Build-Tools `36.0.0`, and API 36. These are observations, not accepted pins.

The owner subsequently installed the pinned Android NDK r30 (`30.0.16248370`) in `%LOCALAPPDATA%\Android\Sdk\ndk\30.0.16248370`. Its `source.properties` reports `Pkg.Revision = 30.0.16248370`, and its Windows `clang.exe --version` runs and reports Clang `21.0.0`. The SDK still contains the earlier r27c installation. An Android skeleton build remains part of 0A-09.

## 0A-09 local attempt on 2026-10-18

- Installed Rust target `aarch64-linux-android` for toolchain `1.99.1`. Installed SDK Command-Line Tools `22.0` and Platform-Tools `37.0.1`; the existing SDK platform API 36, Build-Tools `36.0.0`, and NDK `30.0.16248370` were confirmed by `source.properties`.
- The first exact `npm run android:debug` attempt failed because Tauri does not allow the scaffold's `0.0.0` Android app version. `src-tauri/tauri.conf.json` was changed to `0.0.1` for the next attempt.
- The next exact command used available Corretto JDK `21.0.11`, local Node `24.14.0`/npm `11.21.0`, Rust `1.99.1`, Tauri CLI `2.12.0`, and the SDK versions above. The frontend built, and the Android Rust library compiled in 8m 47s. Tauri then failed while creating the `libzownload_lib.so` symlink under `src-tauri/gen/android/app/src/main/jniLibs/arm64-v8a`: Windows reports that symbolic-link creation is not allowed. The machine's `AllowDevelopmentWithoutDevLicense` registry value is `0x0`; Gradle packaging did not run in that attempt.
- A continuation ran the exact `npm run android:debug` command outside the sandbox with `JAVA_HOME` set to Amazon Corretto `21.0.11.10.1`, Node `24.14.0`/npm `11.21.0`, Rust `1.99.1`, Tauri CLI `2.12.0`, Gradle `9.6.1`, AGP `9.3.1`, SDK API `36`, Build-Tools `36.0.0`, Platform-Tools `37.0.1`, Command-Line Tools `22.0`, and NDK `30.0.16248370`. Tauri created the native-library symlink, Gradle packaged the debug APK, and the command exited `0`. The earlier Temurin 17 requirement was superseded by the owner's Corretto 21 choice. The build did not require Windows Developer Mode when run with symbolic-link privilege.
- APK: `src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk` (136,162,644 bytes; SHA-256 `11B696468F8B586E5C3EBE48BBB38887210EE619B826879DF5475B8494D7D25A`). Although Gradle names the variant `universalDebug`, the APK contains the single requested native ABI, `lib/arm64-v8a/libzownload_lib.so`. The Android version name is `0.0.1`.

## Gate 0A CI setup (0A-10)

`.github/workflows/ci.yml` runs on pushes and pull requests with read-only repository permission. Its Windows 2025 job uses Node `24.22.0` with bundled npm `11.19.1`, installs Rust `1.99.1`, runs `npm ci`, and invokes `powershell -NoProfile -File scripts/verify-foundation.ps1`. That script runs `npm run build`, `npm run check:contracts`, `cargo test --manifest-path src-tauri/Cargo.toml`, and `powershell -NoProfile -File scripts/check-design.ps1`, stopping at the first failure.

The Ubuntu 24.04 Android job uses the same Node/npm and Rust pins, adds Rust target `aarch64-linux-android`, and installs SDK platform API 36, Build-Tools `36.0.0`, Platform-Tools `37.0.3`, Command-Line Tools `22.0` (archive build `15859902`), and NDK `30.0.16248370`. It checks each installed SDK revision before running `npm ci` and `npm run android:debug`. Google's unversioned `platform-tools` package is checked against the recorded `37.0.3` revision so an upstream change fails instead of silently changing the build. The generated Gradle wrapper is marked executable on the Linux runner; its committed file currently lacks the executable bit.

The Android job downloads the exact [Corretto 21.0.11.10.1 Linux x64 archive](https://github.com/corretto/corretto-21/releases/tag/21.0.11.10.1) and checks the vendor's SHA-256 `5b4dc8817df13f88f9bfc434e5d018adb535889ff2fe0ccf758bcebcc216f394` before extracting it to the runner's temporary directory and setting `JAVA_HOME`. Workflow setup uses [setup-node](https://github.com/actions/setup-node), [setup-android](https://github.com/android-actions/setup-android), and Tauri's [Linux prerequisites](https://tauri.app/start/prerequisites/). No installer, release, publish, or artifact-upload step is configured. Hosted-run evidence is assigned to 0A-12.

## 0A-11 clean-checkout Windows proof (2026-10-18)

`scripts/verify-clean.ps1` clones the current named branch into a unique system temporary directory with `git clone --no-local --single-branch --branch`, confirms that the clone is clean and its HEAD matches the source commit, runs `npm ci`, then invokes the existing foundation verifier from inside the clone. It checks the exact Node, npm, Rust, and Cargo pins before installation and removes only its validated temporary clone path afterward. Run from the repository root with the pinned tools on `PATH`:

```powershell
powershell -NoProfile -File scripts/verify-clean.ps1
```

The command passed on Windows NT `10.0.26200.0` from branch `task-0a-11` at source and clone commit `a6c52810274c729a6b8fef1f9633e7d4abd14770`. Node `v24.22.0` and bundled npm `11.19.1` came from the [official Windows x64 archive](https://nodejs.org/dist/v24.22.0/node-v24.22.0-win-x64.zip), checked against its [release checksum file](https://nodejs.org/dist/v24.22.0/SHASUMS256.txt): SHA-256 `f9683a19877e12a9b167305c8db71040d812876359de21f0d2e97c3f321f80c3`. Rust and Cargo both reported `1.99.1`.

The fresh clone's `npm ci` installed 47 packages and reported zero vulnerabilities. `npm run build` passed TypeScript checking and Vite (16 modules transformed); `npm run check:contracts` matched the shared JSON fixture; `cargo test --manifest-path src-tauri/Cargo.toml` passed three contract unit tests and one parity integration test after a 7m 06s clean Rust test build; and `scripts/check-design.ps1` confirmed all nine tracked PNG dimensions. The first sandboxed attempt was blocked by npm registry/cache access; the completed run had the required network and filesystem access and exited `0`. The temporary clone was removed.

## 0A-12 hosted CI and checkpoint evidence (2026-10-18)

The exact `gh run list --limit 5` command showed [Foundation CI run 39177425523](https://github.com/zahidzta/zownload_application/actions/runs/39177425523) on `main` at merge commit `f51aeb63538da39e6161d26953b33fbff402e7d8` as `completed/success` (started 2026-10-18 23:39:19 UTC; duration 4m 16s). `gh run view` confirmed both jobs completed successfully:

| Hosted job | Runner | Successful checks |
|---|---|---|
| `foundation` | `windows-2025` | Node `24.22.0` and npm `11.19.1` pin checks, Rust `1.99.1` setup, `npm ci`, then `scripts/verify-foundation.ps1`: frontend build/type-check, TypeScript JSON contract fixtures, Rust unit and parity tests, and the nine indexed design PNGs. |
| `android` | `ubuntu-24.04` | Same Node/npm and Rust pins, Corretto `21.0.11.10.1`, SDK API `36`, Build-Tools `36.0.0`, Platform-Tools `37.0.1`, Command-Line Tools `22.0`, NDK `30.0.16248370`, `npm ci`, then `npm run android:debug` for `aarch64`. |

The exact selected tool versions, source links and setup commands are in the tables and sections above. The generated Android project additionally pins Gradle `9.6.1`, Android Gradle Plugin `9.3.1`, and Kotlin Gradle Plugin `2.2.10`; `src-tauri/Cargo.lock` and `package-lock.json` record the dependency trees.

At 0A-12, the local APK at `src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk` was 136,162,644 bytes, SHA-256 `11B696468F8B586E5C3EBE48BBB38887210EE619B826879DF5475B8494D7D25A`. Hosted CI also completed its Android build, but the workflow does not upload the APK as an artifact; the checked file and hash are from the local 0A-09/0A-10 build. The 0A-11 section above records the independent clean-checkout Windows proof. Gate 0A owner acceptance is pending; Android device behavior and release installers are later-stage checks.

## 0C-05 Android runtime package setup

On the pinned Ubuntu 24.04 host with NDK r30 installed at the CI path, prepare
the ignored local Android engine package before `npm run android:debug`:

```bash
export NDK_HOME=/usr/local/lib/android/sdk/ndk/30.0.16248370
bash scripts/gate-0b/build-quickjs.sh android-arm64 --verify
pwsh -NoProfile -File scripts/gate-0c/package-quickjs.ps1 -QuickJsPath work/engine/build/quickjs/android-arm64/qjs
```

The packaging script checks the Gate 0B QuickJS hash, downloads and checks the
official yt-dlp 2026.08.19 zipapp, checks its yt-dlp and EJS version files,
then writes the pinned native and raw-resource inputs under ignored
`work/android/0c-05/`. Gradle keeps the original pinned youtubedl-android
0.18.1 Maven modules and includes those two inputs in the APK. The Android CI
job runs these commands before its debug build and does not upload the APK or
native output. On Windows, use an Ubuntu 24.04 build environment for the
QuickJS ELF; pass its local path to the same PowerShell packaging command.

## 1B-03 interactive test harness (2026-10-22)

From the repository root, install the approved, exact dev dependency versions:

```powershell
npm install --save-dev --save-exact vitest@5.0.5 @testing-library/react@16.3.3 @testing-library/user-event@14.6.8 jsdom@29.0.1
```

The command added 72 packages and reported zero vulnerabilities. It ran locally
with Node `24.14.0` and npm `11.21.0`, so npm warned that they differ from the
repository's Node `24.22.0` and npm `11.19.1` pins. jsdom `29.0.1` accepts both
the local Node version and the pinned CI version. The exact versions are recorded
in `package.json` and `package-lock.json`; clean checkouts use `npm ci`.

`npm run test:ui` runs only `tests/interactive/**/*.test.ts` and `.test.tsx` in
jsdom with Testing Library cleanup after each test. Keep the existing `node
--test --test-concurrency=1` suite separate; its Vite SSR tests remain under
`tests/ui/*.test.mjs`.

## 1C-09 desktop folder picker (2026-10-24)

The approved native folder picker uses Tauri's dialog plugin. Context7 was
consulted first but returned a monthly-quota error, so setup and the
`open({ directory: true, multiple: false })` API were checked against the
[official Tauri dialog documentation](https://v2.tauri.app/plugin/dialog/).
The JavaScript and Rust plugin versions are both pinned to `2.7.3`. Setup:

```powershell
npm install --save --save-exact @tauri-apps/plugin-dialog@2.7.3
# After adding tauri-plugin-dialog = { version = "=2.7.3" } to Cargo.toml:
cargo check --manifest-path src-tauri/Cargo.toml
```

`npm install` added one package and reported zero vulnerabilities. It warned
that the local Node `24.14.0` and npm `11.21.0` differ from the repository's
exact `24.22.0`/`11.19.1` pins. Cargo locked the exact Rust plugin and its
transitive dependencies. The app grants only `dialog:allow-open` in its main
window capability.

## 2B-02 Windows engine resource staging (2026-10-25)

Run from the repository root after Gate 0B's locked artifacts have been acquired
or built at the paths in [engine-sources](engine-sources.md) and the
[0B checkpoint](gates/evidence/0b/checkpoint.md):

```powershell
powershell -NoProfile -File scripts/gate-2b/stage-windows-engine.ps1
powershell -NoProfile -File scripts/gate-2b/test-stage-windows-engine.ps1
```

The first command verifies input SHA-256 values, copies into ignored
`src-tauri/resources/windows-engine/`, verifies the output again, and only then
replaces the staged resource directory. Tauri's Windows configuration maps the
three files to `binaries/` in the resource directory. Run staging before
`npm run tauri -- dev` or `npm run tauri -- build`; builds do not use a system
yt-dlp, FFmpeg, or QuickJS. Other platforms do not include these resources.

| Staged Windows x64 file | SHA-256 | Locked origin |
|---|---|---|
| `yt-dlp.exe` | `66674953fe251b89f4d08c5f0e35e0728679bd67ab3d7d05c0562af101dd3e7a` | Official yt-dlp 2026.08.19 release |
| `ffmpeg.exe` | `fa050630ddf5b7c3303d8dab5e5a42e7023547fb78ec9b90b5be0a4f788a7e66` | Gate 0B FFmpeg 8.1.3/LAME 3.100/zlib 1.3.2 build |
| `qjs.exe` | `bec67f8f87fa22958d3ab8be5508088116b8bff90032323d82c94545e1698b83` | Gate 0B QuickJS 2026-06-04 build |

The FFmpeg and QuickJS hashes above identify the Gate 0B evidence outputs.
Windows app builds embed hashes from the actual staged files because rebuilt
FFmpeg outputs may vary between runs.

Context7 was consulted before this Tauri configuration change but returned a
quota error. The resource mapping and platform configuration were checked
against the [official resource](https://v2.tauri.app/develop/resources/) and
[configuration](https://v2.tauri.app/reference/config/) documentation.

The 2B-02 no-bundle Windows build also succeeded with
`npm run tauri -- build --no-bundle`. Its release resource directory contained
`binaries/yt-dlp.exe`, `binaries/ffmpeg.exe`, and `binaries/qjs.exe`, each with
the exact staged hash above.

Foundation CI runs Rust tests from a clean checkout without packaging native
resources. Its test step overlays `TAURI_CONFIG={"bundle":{"resources":null}}`
only for that verification process; native development/build commands retain
the Windows resource map and require verified staging. A clean local
`cargo check` with resources temporarily absent failed on the missing FFmpeg
path, then passed with this test-only overlay. This follows Tauri's documented
[`TAURI_CONFIG` merge behavior](https://docs.rs/tauri-build/latest/tauri_build/#environment-variables).

## 2B-03 app-data bootstrap (2026-10-25)

Rust uses the already locked `sha2 0.10.9` for streaming checksum verification
and `time 0.3.55` for the manifest's RFC 3339 install timestamp. Cargo's lock
file already contained both crates transitively; adding them as direct
dependencies changed only the app dependency list. The Tauri setup code
resolves `binaries/` through Tauri's resource directory and uses the existing
app-local data directory. The bootstrap checks hashes before running bounded
health probes on staged app-data copies. A healthy prior directory is retained
if preparation or activation fails.

The exact Gate 2B V1 command is in [gate-2b](gates/gate-2b.md). To run the
additional real-binary health test after staging:

```powershell
$env:ZOWNLOAD_TEST_REAL_ENGINE = '1'
cargo test --manifest-path src-tauri/Cargo.toml real_pinned_resources_pass_health_checks_only_after_app_data_copy
Remove-Item Env:ZOWNLOAD_TEST_REAL_ENGINE
```

The focused real-binary test passed with all three processes launched from a
temporary app-data directory. Context7 returned a quota error when consulted;
the implementation used the [official Tauri resource documentation](https://v2.tauri.app/develop/resources/),
[RustCrypto SHA-2 documentation](https://docs.rs/sha2/0.10.9/sha2/), and
[time RFC 3339 documentation](https://docs.rs/time/0.3.55/time/format_description/well_known/struct.Rfc3339.html).

## 2B-08 native review verification setup (2026-10-26)

The native review used the locked Windows resources staged by 2B-02. Before
the live runs, these commands passed from the repository root:

```powershell
powershell -NoProfile -File scripts/gate-0b/verify-fixtures.ps1
npm run tauri -- build --debug --no-bundle
```

The first exact V3 attempt in the generated working checkout passed the UI
suite but hit Vite SSR module-loading timeouts in the Node suite. Reinstalling
with `npm ci` and trying pinned Node `24.22.0` did not clear that local
checkout's timeout. A clean detached worktree at the same source commit passed
the isolated header test in five seconds. Its first full V3 attempt hit a
Vitest fork startup timeout; the exact V3 rerun passed. No test or product
source was changed to get that pass.

The pinned [Node 24.22.0 Windows archive](https://nodejs.org/dist/v24.22.0/node-v24.22.0-win-x64.zip)
was downloaded into ignored `work/engine/2b-08/`, checked against the SHA-256
`f9683a19877e12a9b167305c8db71040d812876359de21f0d2e97c3f321f80c3`,
then extracted. The clean verification setup was:

```powershell
$repo = (Resolve-Path .).Path
$archive = Join-Path $repo 'work\engine\2b-08\node-v24.22.0-win-x64.zip'
Invoke-WebRequest -Uri 'https://nodejs.org/dist/v24.22.0/node-v24.22.0-win-x64.zip' -OutFile $archive
if ((Get-FileHash $archive -Algorithm SHA256).Hash.ToLowerInvariant() -ne 'f9683a19877e12a9b167305c8db71040d812876359de21f0d2e97c3f321f80c3') { throw 'Node archive hash mismatch' }
Expand-Archive -LiteralPath $archive -DestinationPath (Join-Path $repo 'work\engine\2b-08\node')
$check = Join-Path $repo 'work\engine\2b-08\clean'
$nodeDir = Join-Path $repo 'work\engine\2b-08\node\node-v24.22.0-win-x64'
git worktree add --detach $check HEAD
$env:PATH = "$nodeDir;$env:PATH"
Push-Location $check
npm ci
New-Item -ItemType Directory -Path src-tauri/resources/windows-engine -Force | Out-Null
foreach ($name in @('yt-dlp.exe', 'ffmpeg.exe', 'qjs.exe')) {
    Copy-Item -LiteralPath (Join-Path $repo "src-tauri\resources\windows-engine\$name") -Destination (Join-Path $check "src-tauri\resources\windows-engine\$name")
}
$env:CARGO_TARGET_DIR = Join-Path $repo 'src-tauri\target'
# Run the exact V3 command from docs/gates/gate-2b.md here.
Pop-Location
```

The copied resource hashes matched the 2B-02 table above. The clean checkout
was detached at `1ebddb8`; `task-2b-08` had only documentation and screenshot
changes relative to that commit. See the [native evidence](gates/evidence/2b/native-analysis.md)
for the exact V3 result and the separate active-window-close observation.

## Gate 2C-03 clean verification

The first exact V2 run in the working checkout reached `node --test`, which
discovered an ignored nested old checkout under `work/engine/2b-09/clean`.
For the passing run on 2026-10-27, a detached checkout at `65ee158` received
the task files without that nested directory. These were the setup commands
from the repository root (the pinned Node archive and Windows engine resources
were already present from Gate 2B):

```powershell
$repo = (Resolve-Path .).Path
$check = Join-Path $env:TEMP ('zownload-2c03-verify-' + [guid]::NewGuid().ToString('N'))
git worktree add --detach $check HEAD
$files = @(
  'src-tauri/src/commands/mod.rs', 'src-tauri/src/engine/mod.rs',
  'src-tauri/src/engine/queue.rs', 'src-tauri/src/lib.rs',
  'src-tauri/src/persistence/mod.rs', 'src-tauri/src/persistence/notifications.rs',
  'src-tauri/src/persistence/queue.rs', 'src-tauri/tests/queue_lifecycle.rs',
  'src-tauri/tests/support/queue_stub.rs', 'tests/interactive/nativeRuntime.test.tsx'
)
foreach ($file in $files) {
  Copy-Item -LiteralPath (Join-Path $repo $file) -Destination (Join-Path $check $file) -Force
}
New-Item -ItemType Directory -Path (Join-Path $check 'src-tauri/resources/windows-engine') -Force | Out-Null
foreach ($name in @('yt-dlp.exe', 'ffmpeg.exe', 'qjs.exe')) {
  Copy-Item -LiteralPath (Join-Path $repo "src-tauri/resources/windows-engine/$name") -Destination (Join-Path $check "src-tauri/resources/windows-engine/$name") -Force
}
$nodeDir = Join-Path $repo 'work/engine/2b-08/node/node-v24.22.0-win-x64'
$env:PATH = "$nodeDir;$env:PATH"
$env:CARGO_TARGET_DIR = Join-Path $repo 'src-tauri/target'
Push-Location $check
npm ci
# Run exact V2 from docs/gates/gate-2c.md, then the focused process-tree test.
Pop-Location
```

The exact V2 and focused process-tree commands passed. Details and limits are
in [2C-03 evidence](gates/evidence/2c/native-queue.md).

## Gate 2C-04 clean verification

The native review used `npm run tauri -- build --debug --no-bundle` so the
debug executable embedded the production `tauri.localhost` WebView origin.
Plain `cargo build` uses the development URL and is unsuitable for this
standalone native review. The Tauri CLI transiently added `features = []` to
`src-tauri/Cargo.toml`; that generated change was restored after the build.
WebView2 remote debugging was enabled only in the review launch through
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9223`.

The exact Gate 2C V3 command ran in a detached checkout so Node did not
discover ignored older checkouts under `work/engine`. These were the setup
commands from the repository root; the three pinned Windows resources and
Node `24.22.0` archive were already present:

```powershell
$repo = (Resolve-Path .).Path
$check = Join-Path $env:TEMP ('zownload-2c04-verify-' + [guid]::NewGuid().ToString('N'))
git worktree add --detach $check HEAD
$files = @(
  'src-tauri/src/engine/single.rs', 'src-tauri/src/engine/queue.rs',
  'src-tauri/tests/queue_lifecycle.rs', 'src-tauri/tests/support/queue_stub.rs',
  'src/App.tsx', 'src/components/AppShell.tsx',
  'src/components/NotificationCard.tsx', 'src/styles.css',
  'tests/interactive/notificationCard.test.tsx'
)
foreach ($file in $files) {
  Copy-Item -LiteralPath (Join-Path $repo $file) -Destination (Join-Path $check $file) -Force
}
New-Item -ItemType Directory -Path (Join-Path $check 'src-tauri/resources/windows-engine') -Force | Out-Null
foreach ($name in @('yt-dlp.exe', 'ffmpeg.exe', 'qjs.exe')) {
  Copy-Item -LiteralPath (Join-Path $repo "src-tauri/resources/windows-engine/$name") -Destination (Join-Path $check "src-tauri/resources/windows-engine/$name") -Force
}
$nodeDir = Join-Path $repo 'work/engine/2b-08/node/node-v24.22.0-win-x64'
$env:PATH = "$nodeDir;$env:PATH"
$env:CARGO_TARGET_DIR = Join-Path $repo 'src-tauri/target'
Push-Location $check
npm ci
# Run the exact V3 command from docs/gates/gate-2c.md, then the focused tests.
Pop-Location
```

`npm ci` installed 120 packages and reported zero vulnerabilities. The native
media fixture, run logs, and temporary database backup are under ignored
`work/engine/2c-04/`; only the reviewed captures are committed. See the
[2C-04 native review](gates/evidence/2c/native-downloads.md) for outputs and
lifecycle observations.

## Gate 2D-02 through 2D-04 Windows updater setup

The approved HTTPS client is pinned as `reqwest = 0.13.5` with `blocking` and
`rustls` features in `src-tauri/Cargo.toml`; Cargo updated `Cargo.lock` when the
direct dependency was added. No separate installer or service was needed.
Context7 was queried for reqwest, Serde, and Tauri documentation but returned
`Monthly quota exceeded`; the implementation used the current official
[reqwest blocking client](https://docs.rs/reqwest/0.13.5/reqwest/blocking/),
[redirect policy](https://docs.rs/reqwest/0.13.5/reqwest/redirect/struct.Policy.html),
and [Serde field attributes](https://serde.rs/field-attrs.html) documentation.

The local update fixture binds `127.0.0.1` on an OS-assigned port and serves
`/latest`, `/SHA2-256SUMS`, and `/yt-dlp.exe`. The Windows activation and
fallback tests use the existing pinned `src-tauri/resources/windows-engine`
files and compile a local yt-dlp stub with the installed Rust toolchain. Exact
setup: `cargo fmt --manifest-path src-tauri/Cargo.toml`, followed by the Gate
2D V1 command and focused `cargo test --manifest-path src-tauri/Cargo.toml
--test probation_queue`, `--test process_tree`, and `--test queue_lifecycle`.
The [engine-update evidence](gates/evidence/2d/engine-update.md) records the
official asset hash, local fixture behavior, native results, and limits.
Foundation CI omits the ignored pinned binaries. To reproduce its fixture
mode locally, set `ZOWNLOAD_TEST_NO_PINNED_ENGINE=1` for
`cargo test --manifest-path src-tauri/Cargo.toml --test probation_queue`;
the site-error and missing-baseline cases still run. With the binaries
present, the same test also runs crash and malformed-JSON baseline retries.

## Gate 2D-05 and 2D-06 desktop updater setup

The app updater is pinned to `tauri-plugin-updater = 2.13.0`. Its release
endpoint is the static `latest.json` from the repository's latest GitHub
release, with distinct `windows-x86_64-nsis` and `windows-x86_64-msi` targets.
The implementation follows Tauri's [static updater format](https://v2.tauri.app/plugin/updater/).
The test fixture server binds `127.0.0.1` on an OS-assigned port and serves
`/latest.json` plus the selected installer asset. The test verifies that the
signed fixture downloads for both targets and that changed artifact bytes are
rejected.

The public test key and signed artifact fixtures are under
`tests/fixtures/app-updates/`; SHA-256 values are:

- `update-fixture.bin`: `D3E0F8C2BB269586791EA0E78ED990EF3B6B8D63A6B04DB19623726CBFF77A54`
- `update-fixture.bin.sig`: `D5B822112FD2906F7C6E629B52B8943A119F502CADD222B3726CB3586E85994A`
- `test-key.pub`: `45B3D65461A62151C0028B9E3C60C8AC82101594406D48CE19EBE09E9A3D2710`

The test signing key was created in the OS temporary directory, used to sign
the fixture with app version `1.2.0`, then deleted. The updater public key in
`tauri.conf.json` is only for the test fixture; 3C must replace it with the
production release key. `src-tauri/build.rs` embeds the Common Controls v6
manifest into Windows test binaries because they lack the packaged app
manifest used by the dialog dependency.

Exact V2 passed in a detached clean checkout using the pinned Node `24.22.0`,
`npm ci`, the copied ignored Windows engine fixtures, and
`CARGO_TARGET_DIR` pointing at the main checkout's `src-tauri/target`. Results:
production build, 60 interactive tests, contract checks, 18 Node tests, Rust
format check, 75 Rust unit tests, signed NSIS/MSI fixture integration, the
Windows probation/process-tree/queue integrations, and `cargo check` passed.
The working checkout's first exact V2 attempt hit the existing Node test
discovery and Vite SSR timeout recorded under Gate 2C-03; the clean-checkout
rerun passed.

For 3A-02/03, a cached `src-tauri/build.rs` invocation still pointed the
Windows test linker at a removed Gate 2D temporary worktree manifest.
Refreshing its timestamp with `(Get-Item src-tauri/build.rs).LastWriteTime =
Get-Date` rebuilt the linker arguments from this checkout; the focused Rust
tests and Gate 3A V1 then passed. The command changes no tracked file content.

## Gate 3B Windows ZIP verification

The 3B-03 native fixture compiled `tests/support/queue_stub.rs` with Rust
1.99.1 into temporary `yt-dlp.exe` and `ffmpeg.exe` files. Both had SHA-256
`7C0E9A9BD81F2C10C475DFD15168EFFA274A7A18B68A9BC6D87BCAAEE5486C51`.
The ignored production resources retained their verified SHA-256 values:
yt-dlp `66674953FE251B89F4D08C5F0E35E0728679BD67AB3D7D05C0562AF101DD3E7A`,
FFmpeg `FA050630DDF5B7C3303D8DAB5E5A42E7023547FB78EC9B90B5BE0A4F788A7E66`, and
QuickJS `BEC67F8F87FA22958D3AB8BE5508088116B8BFF90032323D82C94545E1698B83`.
The synthetic ZIP fixture used 2 MiB per entry under unique OS temporary roots;
it did not use the owner's Downloads folder.

The first exact V2 run in the working checkout again stalled in the existing
Node/Vite SSR test and was interrupted. The passing V2 setup followed the
Gate 2C clean-checkout method:

```powershell
$repo = (Resolve-Path .).Path
$check = Join-Path $env:TEMP ('zownload-3b-verify-' + [guid]::NewGuid().ToString('N'))
git worktree add --detach $check HEAD
foreach ($file in (git diff --name-only -- src-tauri)) {
  Copy-Item -LiteralPath (Join-Path $repo $file) -Destination (Join-Path $check $file) -Force
}
New-Item -ItemType Directory -Path (Join-Path $check 'src-tauri/resources/windows-engine') -Force | Out-Null
foreach ($name in @('yt-dlp.exe', 'ffmpeg.exe', 'qjs.exe')) {
  Copy-Item -LiteralPath (Join-Path $repo "src-tauri/resources/windows-engine/$name") -Destination (Join-Path $check "src-tauri/resources/windows-engine/$name") -Force
}
(Get-Item (Join-Path $check 'src-tauri/build.rs')).LastWriteTime = Get-Date
$nodeDir = Join-Path $repo 'work/engine/2b-08/node/node-v24.22.0-win-x64'
$env:PATH = "$nodeDir;$env:PATH"
$env:CARGO_TARGET_DIR = Join-Path $repo 'src-tauri/target'
Push-Location $check
npm ci
# Run the exact V2 and V3 commands from docs/gates/gate-3b.md.
Pop-Location
```

The focused [3B evidence](gates/evidence/3b/3b-03.md) records V2 results and
the ZIP queue scenarios. The V3 and native review results are recorded in the
same evidence directory.

## Gate 3C signature verifier regression

The exit-status regression uses Minisign 0.9 from the existing pinned installer
script and the signed bytes/public key in `tests/fixtures/app-updates`. Its
temporary `.exe` and `.msi` files are signature fixtures and are never executed.
The child PowerShell script reproduces the Actions exit-code footer. Run from
the repository root:

```powershell
$minisign = ./scripts/install-minisign.ps1
powershell -NoProfile -File scripts/test-windows-release-exit.ps1 -MinisignPath $minisign
pwsh -NoProfile -File scripts/test-windows-release-exit.ps1 -MinisignPath $minisign
```

Both shells passed: valid packages and rejected tampering returned 0; invalid
metadata after signature checks and invalid package signatures returned 1.

## Gate 4A Linux package build

The x86_64 AppImage and `.deb` build runs on `ubuntu-24.04` with pinned Node
`24.22.0` / npm `11.19.1`, Rust `1.99.1`, and GCC/G++ 13. The workflow installs
`build-essential`, `curl`, `wget`, `libxdo-dev`, `gcc-13`, `g++-13`, `make`,
`xz-utils`, `libwebkit2gtk-4.1-dev`,
`libayatana-appindicator3-dev`, `librsvg2-dev`, `libssl-dev`, `patchelf`,
`libfuse2t64`, `file`, and `minisign` using `apt-get --no-install-recommends`.
The signed run stores resolved Debian package versions as a workflow artifact
so the precise runner image and dependency revisions remain traceable. The
minimum user baseline remains Ubuntu 24.04 LTS; the Gate 4A-05 matrix must
record the exact Debian stable and Fedora releases it tests.

```bash
sudo apt-get update -qq
sudo apt-get install -y --no-install-recommends build-essential curl wget \
  libxdo-dev gcc-13 g++-13 make xz-utils \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev \
  libssl-dev patchelf libfuse2t64 file minisign
rustup toolchain install 1.99.1 --profile minimal
```

The [desktop release workflow](../.github/workflows/windows-release.yml) has
an unsigned Linux pull-request build and an owner-only `linux` dispatch mode.
The latter requires the existing owner-created Windows draft and its signing
secret, runs the pinned [engine recipe](../scripts/gate-4a/build-linux-engine.sh),
and builds only `appimage,deb` for `x86_64-unknown-linux-gnu`. It verifies the
two signatures and rejects altered packages, uploads only those packages and
signatures, then merges the `linux-x86_64` AppImage entry into `latest.json`.
The AppImage build sets `NO_STRIP=true` and uses a selective `PATCHELF` wrapper
to keep the four verified engine resource files byte-identical; other ELF
files still receive their normal linuxdeploy RPATH handling.
The script checks that all three Windows entries, the `.deb` direct asset URL,
and the complete draft allowlist remain correct. The draft stays unpublished.

The signed Gate 4A-04 runner reported **Ubuntu 24.04.5 LTS x86_64** and GCC
`13.3.0-6ubuntu2~24.04.1`. Its resolved packages included WebKitGTK
`libwebkit2gtk-4.1-0` and `-dev` `2.52.6-0ubuntu0.24.04.1`,
`libayatana-appindicator3-1` and `-dev` `0.5.93-1build3`,
`librsvg2-2` and `-dev` `2.58.0+dfsg-1ubuntu0.1`, `libfuse2t64`
`2.9.9-8.1build1`, `patchelf` `0.18.0-1.1build1`, `minisign` `0.11-1`,
and OpenSSL development headers `3.0.13-0ubuntu3.16`. The
[V2 evidence](gates/evidence/4a/4a-04.md) records the package and engine
hashes. Fedora and Debian native compatibility were scheduled for Gate 4A-05.

### Gate 4A-05 Ubuntu native review

On 2026-11-05, the graphical host reported **Ubuntu 24.04.5 LTS (Noble),
x86_64 / amd64**, kernel `7.0.0-42-generic`, WebKitGTK
`2.52.6-0ubuntu0.24.04.1`, and GTK `3.24.41-4ubuntu1.3`. Neither
`libfuse2t64` nor `libfuse2` was installed, yet the AppImage mounted and ran.
The host system packages were not changed.

A disposable QEMU/KVM guest reported **Ubuntu 24.04.5 LTS x86_64 / amd64**,
kernel `6.8.0-147-generic`, the same WebKitGTK and GTK versions, and
`libfuse2t64 2.9.9-8.1build1`. It came from the official Noble cloud image,
SHA-256 `04e8f2461a16a44e78a370284471f29616cdd9baf1893df25807b71f985b6c94`
(matching Ubuntu's `SHA256SUMS`). The AppImage mounted and downloaded in that
guest. The `.deb` installed with an administrator prompt, opened its GUI,
and completed a clean graphical installation through GDebi. The guest was
powered off after testing.

The authenticated GitHub release list identified the unpublished
`app-v0.0.1` draft as release ID `431050689`; the by-tag API returned 404 for
this draft. The following SHA-256 values were recomputed from the downloaded
files and matched the release asset digests:

| Draft asset | Locally verified SHA-256 |
|---|---|
| `Zownload_0.0.1_amd64.AppImage` | `f5275e1bd3166a189ab1f64a63b0a39483c1b42ef7967bf618a12048378e788d` |
| `Zownload_0.0.1_amd64.AppImage.sig` | `a54b2893d997d58f932e09c8977494a91f54c5e4d7d2229aba2f4a3ea86c0e9e` |
| `Zownload_0.0.1_amd64.deb` | `95852e7124feb90e1acc6da34cb2d2e37fbacf290ba632639348637ce145bde2` |
| `Zownload_0.0.1_amd64.deb.sig` | `1372f753250f443ca71031d40d86fd096b2e339f7318e55b3a0db49e5bf7b0ae` |
| `latest.json` | `35443f232d5cedf822842bf07eed519580ca769c1280dc2624ff78832a50850a` |

The [4A-05 evidence](gates/evidence/4a/4a-05.md) records output hashes,
engine hashes, screenshots, the `.deb` dependency and prompt observations,
AppImage MP3/MP4/playlist results, and shutdown/queue restoration. The final
read-only release check found the exact nine-asset allowlist and unchanged
Windows metadata. Fedora Workstation 45 native smoke tests are recorded below;
Ubuntu's stock App Center flow and real app upgrades remain pending. No update
was simulated, and Gate 4A remains open.

### Gate 4A-05 Debian native review

On 2026-11-05, the native Oracle VirtualBox guest reported **Debian GNU/Linux
13.7 (trixie), x86_64 / amd64**, kernel `6.12.115+deb13.1-amd64`, GNOME on
Wayland/Xwayland, and no WSL. The installed runtime packages were
`libwebkit2gtk-4.1-0 2.54.0-1~deb13u3`,
`libjavascriptcoregtk-4.1-0 2.54.0-1~deb13u3`,
`libgtk-3-0t64 3.24.49-3`, `libsoup-3.0-0 3.6.5-3`, and
`libadwaita-1-0 1.7.6-1~deb13u1`. GNOME Software was `48.3-2`; the second
clean graphical installation used GDebi `0.9.5.8`.

Debian's `/usr/bin/gh` read unpublished release ID `431050689` after the
release-by-tag endpoint returned 404. The downloaded `.deb` SHA-256 was
`95852e7124feb90e1acc6da34cb2d2e37fbacf290ba632639348637ce145bde2`;
the downloaded `latest.json` SHA-256 was
`35443f232d5cedf822842bf07eed519580ca769c1280dc2624ff78832a50850a`.
The installed app opened with an isolated XDG profile and produced a local
MP3, an Archive.org MP4, and a two-entry local playlist. Engine copies in
app data retained the V2 hashes and executable permissions. Closing the app
during a throttled local download removed its engine processes; the queue
reopened paused. The [Debian evidence](gates/evidence/4a/4a-05.md#native-debian-137-deb-review)
records output hashes, screenshots, graphical install observations, and
remaining V3 limits.

### Gate 4A-05 Fedora Workstation 45 follow-up

On 2026-11-06, the owner approved **Fedora Workstation 45 x86_64** as the
non-Debian V3 target; the earlier Fedora 44 WSL trial is historical. The
available graphical guest was **Fedora Linux 45 (Workstation Edition),
x86_64**, kernel `7.2.11-300.fc45.x86_64`, GNOME on Wayland under Oracle
virtualization, not WSL. The installed host diagnostic RPMs were
`fuse 2.9.9-26.fc45.x86_64`, `fuse3 3.18.3-1.fc45.x86_64`,
`fuse3-libs 3.18.3-1.fc45.x86_64`,
`webkit2gtk4.1 2.54.1-2.fc45.x86_64`,
`gtk3 3.24.52-6.fc45.x86_64`, and `glibc 2.44-1.fc45.x86_64`.
`fuse-libs` and `libfuse.so.2` were absent; `/dev/fuse` was present.
These are host package versions, separate from the app results. `/usr/bin/fusermount`
reported `2.9.9`; the verified AppImage mounted and opened without
`fuse-libs` or `libfuse.so.2`. No system package was installed.

On the owner's instruction, Linux `gh --version` reported `2.103.3`, and
`gh auth status` confirmed the `zahidzta` account with `repo` scope. The
authenticated release list identified draft `app-v0.0.1`, ID `431050689`,
with nine assets and no later version. Asset ID `704068643` supplied the
150,657,528-byte AppImage; its locally recomputed SHA-256 was
`f5275e1bd3166a189ab1f64a63b0a39483c1b42ef7967bf618a12048378e788d`,
matching V2. An interrupted initial transfer was resumed using authenticated
byte ranges. The draft remained unpublished and unchanged.

A fresh isolated XDG profile launched the AppImage from a test desktop entry;
its four app-data engines matched V2 hashes and mode `755`. A second isolated
profile completed MP3, MP4, and a two-entry MP3 playlist. Closing during a
throttled download removed yt-dlp and the AppImage mount; the queue reopened
paused without automatic work. The AppImage's daily update check reported
`Could not fetch a valid release JSON from the remote`; no later version was
confirmed or installed. [4A-05 evidence](gates/evidence/4a/4a-05.md#fedora-workstation-45-native-follow-up-2026-11-06)
contains output/source hashes and screenshots. Real upgrades remain pending.

## Gate 5A CPython Android build host

The approved CPython `3.14.10` runtime is built on Ubuntu `24.04` x86_64.
Keep the Android SDK and NDK on the existing project pins: Corretto JDK
`21.0.11.10.1`, SDK platform API `36`, Build-Tools `36.0.0`, Platform-Tools
`37.0.3`, Command-Line Tools `22.0` (archive build `15859902`), and NDK r30
`30.0.16248370`. CPython's helper uses Android API `24` for the
`aarch64-linux-android` runtime, matching the app's minimum API; this does not
change the app's compile or target API `36`.

The CPython Android helper searches for `cmdline-tools/latest`. Keep the
versioned `22.0` installation as the actual SDK package and, on a fresh Linux
builder, provide the expected path alias:

```bash
export ANDROID_HOME="$HOME/Android/Sdk"
export ANDROID_SDK_ROOT="$ANDROID_HOME"
ln -s 22.0 "$ANDROID_HOME/cmdline-tools/latest"
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/30.0.16248370"
export NDK_HOME="$ANDROID_NDK_HOME"
export ANDROID_API_LEVEL=24
```

The host needs Java 21, Node.js `24.22.0` with npm `11.19.1` (the locked EJS
source build invokes npm), Python 3 for CPython's helper, Git, curl, archive and
patch tools, and GNU C/C++ build tools for the pinned source recipes. Install
the official Linux x64 Node archive and verify its published SHA-256 before
using it:

```bash
mkdir -p "$HOME/host-tools"
curl --fail --location --retry 3 --retry-all-errors --silent --show-error \
  --output "$HOME/host-tools/node-v24.22.0-linux-x64.tar.xz" \
  https://nodejs.org/dist/v24.22.0/node-v24.22.0-linux-x64.tar.xz
printf '%s  %s\n' \
  cc2f601cee82d9a5a233302fe307abc600727035fd7d2c3a3571755989e95008 \
  "$HOME/host-tools/node-v24.22.0-linux-x64.tar.xz" | sha256sum --check
tar -xJf "$HOME/host-tools/node-v24.22.0-linux-x64.tar.xz" -C "$HOME/host-tools"
export PATH="$HOME/host-tools/node-v24.22.0-linux-x64/bin:$PATH"
test "$(node --version)" = 'v24.22.0'
test "$(npm --version)" = '11.19.1'
```

Use the Ubuntu 24.04 build environment and record the resolved host package
versions and SDK `source.properties` in 5A-03 evidence; do not substitute a
different JDK, SDK package, NDK, or runtime API to make a failing build pass. The official
[CPython Android build instructions](https://github.com/python/cpython/blob/v3.14.10/Android/README.md)
are the command reference; the locked dependency cache and invocation are in
the [Gate 5A runtime recipe](engine-builds.md#5a-03--cpython-and-yt-dlp-android-runtime).

The exact build and verification entrypoint is
`pwsh -NoProfile -File scripts/gate-5a/verify.ps1 -Case python-runtime`.
It requires the pinned Ubuntu 24.04 x86_64 host and uses the SDK, NDK, and JDK
checks above. The `Gate 5A-03 CPython runtime` workflow installs the host
compiler and library headers and runs this entrypoint on pushes to
`task-5a-03`. The workflow builds a local APK for inspection but does not
upload build artifacts.

When running locally under Windows, invoke the verifier inside the
`Ubuntu-24.04` WSL distribution with PowerShell 7 (`pwsh`), so its Linux host
check sees the Ubuntu runtime. On a fresh Ubuntu 24.04 environment, install
PowerShell from Microsoft's package repository using the
[official setup instructions](https://learn.microsoft.com/powershell/scripting/install/install-ubuntu):

```bash
sudo apt-get update
sudo apt-get install -y curl
curl --fail --location --silent --show-error \
  https://packages.microsoft.com/config/ubuntu/24.04/packages-microsoft-prod.deb \
  --output /tmp/packages-microsoft-prod.deb
sudo dpkg -i /tmp/packages-microsoft-prod.deb
rm /tmp/packages-microsoft-prod.deb
sudo apt-get update
sudo apt-get install -y powershell
```

Run `pwsh -NoProfile -File scripts/gate-5a/verify.ps1 -Case python-runtime`
from the repository root inside Ubuntu/WSL.

## 5A-04 Android FFmpeg build

Build FFmpeg on Ubuntu 24.04 x86_64 with the existing Android ABI pins:
NDK r30 30.0.16248370 and Android API 24. The FFmpeg cross compiler is
NDK Clang 21.0.0 at
ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin. Do not use the
Windows NDK host tools for this Linux cross-build.

Install the Ubuntu host utilities used by the source recipe:

~~~bash
sudo apt-get update
sudo apt-get install --yes build-essential ca-certificates curl file git gnupg patch python3 tar unzip xz-utils pkg-config
~~~

Install the same pinned Corretto and Android command-line tools as the Gate
5A-03 workflow. Corretto 21.0.11.10.1 is downloaded from the
[Corretto archive](https://corretto.aws/downloads/resources/21.0.11.10.1/amazon-corretto-21.0.11.10.1-linux-x64.tar.gz)
and verified against SHA-256
5b4dc8817df13f88f9bfc434e5d018adb535889ff2fe0ccf758bcebcc216f394.
Command-line tools archive build 15859902 (version 22.0) is downloaded from
the [official Android SDK tools archive](https://dl.google.com/android/repository/commandlinetools-linux-15859902_latest.zip)
and verified against SHA-256
4e4c464f145a7512b57d088ac6c278c03c9eea610886b35a5e0804e74eedf583.
Install that archive as ANDROID_HOME/cmdline-tools/22.0. The Linux NDK package
is installed with:

~~~bash
export ANDROID_HOME="$HOME/Android/Sdk"
export ANDROID_SDK_ROOT="$ANDROID_HOME"
export JAVA_HOME=/opt/corretto-21
export PATH="$JAVA_HOME/bin:$PATH"
"$ANDROID_HOME/cmdline-tools/22.0/bin/sdkmanager" --sdk_root="$ANDROID_HOME" "ndk;30.0.16248370"
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/30.0.16248370"
export NDK_HOME="$ANDROID_NDK_HOME"
export ANDROID_API_LEVEL=24
~~~

Record the Ubuntu host, Corretto, GNU Make/GCC, NDK source.properties, Clang
version, and SDK package revisions with the task evidence. The build verifier
checks Ubuntu 24.04, NDK 30.0.16248370, Clang 21.0.0 and API 24 before it
downloads or compiles any source. Its exact entrypoint is
powershell -NoProfile -File scripts/gate-5a/verify.ps1 -Case ffmpeg.

## 5A-05 Android QuickJS build

Use Ubuntu 24.04 x86_64, GCC 13, GNU Make, `curl`, `tar`, `file`, and Android
NDK r30 (`30.0.16248370`). The source builder verifies NDK Clang 21.0.0 and
targets Android API 24 / `arm64-v8a`; install the pinned NDK with the SDK
setup documented above. On Windows, run the verifier from PowerShell with the
`Ubuntu-24.04` WSL distribution and that distribution's Android SDK/NDK setup.

The task verifier first checks the QuickJS, yt-dlp, and EJS source lock values,
then invokes the established Gate 0B build recipe, verifies the resulting ELF,
and records its SHA-256. QuickJS debug information contains the absolute build
path, so that binary hash can vary by checkout root:

~~~powershell
powershell -NoProfile -File scripts/gate-5a/verify.ps1 -Case quickjs
~~~

Build evidence is recorded in
[`gates/evidence/5a/5a-05-quickjs.md`](gates/evidence/5a/5a-05-quickjs.md).

## 5A-06 Android package build

On Windows, stage the built CPython, FFmpeg, and QuickJS outputs before
building the local debug APK. Use the Corretto 21.0.11.10.1 JDK unpacked by
5A-03 under `work/android/gate-5a/5a-03-cpython/host-tools/`; do not inherit a
stale Android Studio `JAVA_HOME`.

```powershell
$jdk = (Resolve-Path 'work/android/gate-5a/5a-03-cpython/host-tools/corretto-windows/jdk21.0.11_10').Path
$env:JAVA_HOME = $jdk
$env:PATH = "$jdk\bin;$env:PATH"
powershell -NoProfile -File scripts/gate-5a/stage-android-package.ps1
npm run android:debug
powershell -NoProfile -File scripts/gate-5a/verify.ps1 -Case package-provenance
```

The stage script checks every locked source archive and build manifest, then
generates `work/android/gate-5a/5a-06-package/android-engine-manifest.json`.
The APK keeps the eight top-level CPython libraries, pinned QuickJS, FFmpeg,
and ffprobe in `arm64-v8a`; Python's full runtime tree, including nested
native extension modules, is in `assets/python-runtime.zip`. The 5A-07 provider
extracts that archive to app-private storage. The package verifier compares
every ZIP member hash and every direct native library against the manifest,
checks the ABI allowlist, and rejects the old 0.18.1 package payloads.

## 5C-02 Android release signing, R8, and keystore backup

Release builds (`npm run android:release`, invoking `tauri android build --apk --target aarch64 --ci`) use AGP `9.3.1` R8 optimization (`optimization { enable = true }`) with `src-tauri/gen/android/app/proguard-rules.pro` keeping `@TauriPlugin`, `@Command`, `@InvokeArg`, `MainActivity`, `AndroidEnginePlugin`, `NativePythonBridge`, `DownloadForegroundService`, `MediaStoreOutputKt`, and JNI native methods.

Context7 MCP was unavailable in this session; AGP 9 R8 / `signingConfigs` / Tauri Android CLI behavior was verified against official documentation and the installed Corretto `21.0.11.10.1` + AGP `9.3.1` + SDK `36.0.0` toolchain.

Gradle resolves release signing credentials in this order without logging secrets:

1. `ZOWNLOAD_ANDROID_KEYSTORE_PATH`, `ZOWNLOAD_ANDROID_KEYSTORE_PASSWORD`, `ZOWNLOAD_ANDROID_KEY_ALIAS`, `ZOWNLOAD_ANDROID_KEY_PASSWORD`
2. `ZOWNLOAD_ANDROID_SIGNING_PROPERTIES`
3. `~/zownload-signing/signing.properties`
4. Ignored `src-tauri/gen/android/keystore.properties`

Only the public signing certificate SHA-256 fingerprint (`b2260319c0cad655bc1e13646005569966ba28ef307c685182fecdd85ab1d86b`) is recorded in `scripts/gate-5c/release-config.json`.

### Keystore backup and readability drill procedure

1. Store the PKCS12 keystore (`zownload-release.keystore`) and its credentials (`signing.properties`) exclusively outside the repository (e.g., `%USERPROFILE%\zownload-signing\` plus an encrypted offline backup medium such as an encrypted USB drive or password-manager vault).
2. Perform a backup readability drill from the offline copy before any public distribution: copy the backup keystore to a temporary directory and verify it with `keytool -list -v -keystore <backup-copy> -alias zownload-release`, confirming the certificate SHA-256 fingerprint matches `B2:26:03:19:C0:CA:D6:55:BC:1E:13:64:60:05:56:99:66:BA:28:EF:30:7C:68:51:82:FE:CD:D8:5A:B1:D8:6B`, then remove the temporary copy.
3. All future Android release APKs must be signed with this same keystore; losing or changing it breaks in-place upgrades (`5C-04`).

## 5C-05 Android release workflow and allowlist guard

[`.github/workflows/android-release.yml`](../.github/workflows/android-release.yml) runs with read-only `contents: read` permission on Android/Gate 5C pull requests and owner-restricted `workflow_dispatch`. It runs `scripts/gate-5c/test-release-android.py` to enforce the `Zownload_<version>_arm64-v8a.apk` allowlist, pinned certificate fingerprint, `arm64-v8a`-only ABI filter, 5A-06 payload hashes, and unchanged desktop `latest.json` / desktop assets. While the 5A-06 Android distribution blocker remains open, the workflow performs no CI artifact uploads or draft release attachments.
