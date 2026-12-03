# Toolchain and OS Matrix

Reference for pinned tool versions, host setup commands, minimum OS baselines, and platform packaging/signing toolchains.

**Android NDK build pin:** r30 (`30.0.16248370`).

## Exact versions

| Component | Pin | Notes |
|---|---|---|
| Tauri runtime crate | `tauri = 2.12.4` | Stable v2 release (do not use v3 alpha). |
| Tauri build crate | `tauri-build = 2.7.3` | Paired with `tauri 2.12.4`. |
| Tauri npm CLI | `@tauri-apps/cli = 2.12.0` | Pinned in `package.json` / `package-lock.json`. |
| Tauri updater plugin | `tauri-plugin-updater = 2.13.0` | Desktop static `latest.json` updater. |
| Tauri dialog plugin | `@tauri-apps/plugin-dialog = 2.7.3` / `tauri-plugin-dialog = 2.7.3` | Native folder picker (`dialog:allow-open`). |
| Rust and Cargo | `1.99.1` | MSVC host on Windows; add `aarch64-linux-android` for Android. |
| Node.js / npm | `24.22.0` LTS / `npm 11.19.1` | Use `npm ci` on clean checkouts. |
| JDK | Amazon Corretto `21.0.11.10.1` (Java `21.0.11`) | Gradle runtime (`JAVA_HOME`); Linux x64 archive SHA-256 `5b4dc8817df13f88f9bfc434e5d018adb535889ff2fe0ccf758bcebcc216f394`. |
| Android NDK | r30 (`30.0.16248370`) | Clang `21.0.0`, current LTS pin. |
| Android SDK platform | Android 16, API `36` (`platforms;android-36`) | `compileSdk = 36`, `targetSdk = 36`. |
| Android SDK Build-Tools | `36.0.0` (`build-tools;36.0.0`) | Matches AGP 9.3/9.4 compatibility. |
| Android SDK Platform-Tools | `37.0.3` (`platform-tools`) | Verified in CI via `source.properties`. |
| Android SDK Command-Line Tools | `22.0` (`cmdline-tools;22.0`, archive build `15859902`) | Linux archive SHA-256 `4e4c464f145a7512b57d088ac6c278c03c9eea610886b35a5e0804e74eedf583`. |
| Android Gradle / AGP / Kotlin | Gradle `9.6.1`, AGP `9.3.1`, Kotlin Gradle Plugin `2.2.10` | Pinned in `src-tauri/gen/android`. |

## Android project pins

`src-tauri/gen/android/app/build.gradle.kts` sets `compileSdk = 36`, `targetSdk = 36`, `minSdk = 24`, `buildToolsVersion = "36.0.0"`, and `ndkVersion = "30.0.16248370"`. Java and Kotlin compile targets remain 17 while Gradle runs on Corretto `21.0.11.10.1` via `JAVA_HOME`.

Windows debug APK build from the repository root:

```powershell
$env:ANDROID_HOME = Join-Path $env:LOCALAPPDATA 'Android\Sdk'
$env:JAVA_HOME = '<installed Corretto 21.0.11.10.1 JDK directory>'
$env:NDK_HOME = Join-Path $env:ANDROID_HOME 'ndk\30.0.16248370'
npm ci
npm run android:debug
```

## Setup commands

Install vendor Node `24.22.0` and Corretto `21.0.11.10.1`, plus OS prerequisites: Microsoft C++ Build Tools (Desktop development with C++) and WebView2 on Windows, `xcode-select --install` on macOS, or Tauri Linux prerequisites on Ubuntu.

```powershell
rustup toolchain install 1.99.1 --profile minimal
rustup component add rustfmt --toolchain 1.99.1
rustup target add aarch64-linux-android --toolchain 1.99.1
node --version; npm --version; rustc +1.99.1 --version; java -version
```

Android SDK/NDK setup on Windows (extract Command-Line Tools `15859902` into `%LOCALAPPDATA%\Android\Sdk\cmdline-tools\22.0`):

```powershell
$env:ANDROID_HOME = Join-Path $env:LOCALAPPDATA 'Android\Sdk'
& "$env:ANDROID_HOME\cmdline-tools\22.0\bin\sdkmanager.bat" --install 'platforms;android-36' 'build-tools;36.0.0' 'platform-tools' 'cmdline-tools;22.0' 'ndk;30.0.16248370'
& "$env:ANDROID_HOME\cmdline-tools\22.0\bin\sdkmanager.bat" --licenses
$env:NDK_HOME = Join-Path $env:ANDROID_HOME 'ndk\30.0.16248370'
```

Windows engine staging and clean-checkout verification:

```powershell
powershell -NoProfile -File scripts/windows-engine/stage-windows-engine.ps1
powershell -NoProfile -File scripts/windows-engine/test-stage-windows-engine.ps1
powershell -NoProfile -File scripts/verify-clean.ps1
```

Foundation CI runs Rust tests without native resources by setting `TAURI_CONFIG={"bundle":{"resources":null}}`; native development and release builds require staged resources in `src-tauri/resources/windows-engine/`.

## Minimum OS and validation matrix

| Target | Minimum OS / baseline | Packaging and runtime notes |
|---|---|---|
| Windows x64 | Windows 10 1803+ | NSIS and MSI installers with `webviewInstallMode.type = "downloadBootstrapper"`. |
| macOS x64 | macOS 10.15+ | `src-tauri/tauri.macos-x64.conf.json` (`MACOSX_DEPLOYMENT_TARGET=10.15`), DMG + signed `.app.tar.gz`. |
| macOS arm64 | macOS 11.0+ | `src-tauri/tauri.macos-arm64.conf.json` (`MACOSX_DEPLOYMENT_TARGET=11.0`), DMG + signed `.app.tar.gz`. |
| Linux x64 | Ubuntu 24.04 LTS baseline | AppImage (`x86_64`) and `.deb` (`amd64`); validated on Ubuntu 24.04, Debian 13, and Fedora Workstation 45. |
| Android arm64-v8a | Android 7.0 / API 24+ | `minSdk = 24`, `arm64-v8a` only, signed APK (`Zownload_<version>_arm64-v8a.apk`). |

## macOS runtime, signing, and packaging toolchain

Hosted builds run on `macos-15-intel` (x86_64) and `macos-15` (arm64) with Xcode `16.4` (build `16F6`), macOS `15.5` SDK, Apple Clang `17.0.0`, GNU Make `3.81`, Node `24.22.0` / npm `11.19.1`, and Rust `1.99.1`.

```bash
bash scripts/macos-release/build-macos-engine.sh --verify
npm ci
npm run check:contracts
npm run build
npm run test:ui
cargo fmt --check --manifest-path src-tauri/Cargo.toml
ZOWNLOAD_TEST_REAL_ENGINE=1 cargo test --manifest-path src-tauri/Cargo.toml
```

[`.github/workflows/macos-release.yml`](../.github/workflows/macos-release.yml) builds `dmg` and signed `.app.tar.gz` updater archives using `TAURI_SIGNING_PRIVATE_KEY` and Minisign verification, then merges `darwin-x86_64` and `darwin-aarch64` into the owner-created draft release's `latest.json` without creating or publishing releases.

## Gate 4A Linux package build

Linux x86_64 AppImage and `.deb` builds run on `ubuntu-24.04` with Node `24.22.0` / npm `11.19.1`, Rust `1.99.1`, and GCC/G++ 13:

```bash
sudo apt-get update -qq
sudo apt-get install -y --no-install-recommends build-essential curl wget \
  libxdo-dev gcc-13 g++-13 make xz-utils \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev \
  libssl-dev patchelf libfuse2t64 file minisign
rustup toolchain install 1.99.1 --profile minimal
```

[`.github/workflows/windows-release.yml`](../.github/workflows/windows-release.yml) runs an unsigned Linux PR build and an owner-only `linux` dispatch that executes [`scripts/linux-release/build-linux-engine.sh`](../scripts/linux-release/build-linux-engine.sh), builds `appimage,deb` for `x86_64-unknown-linux-gnu` using selective `STRIP` and `PATCHELF` wrappers to preserve audited engine bytes, verifies Minisign signatures, and merges `linux-x86_64` into `latest.json`.

## Android CPython build host

The CPython `3.14.10` runtime builds on Ubuntu `24.04` x86_64 with Corretto `21.0.11.10.1`, SDK API `36`, Build-Tools `36.0.0`, Platform-Tools `37.0.3`, Command-Line Tools `22.0`, NDK r30 (`30.0.16248370`), Node `24.22.0` / npm `11.19.1` (SHA-256 `cc2f601cee82d9a5a233302fe307abc600727035fd7d2c3a3571755989e95008`), Python 3, PowerShell 7 (`pwsh`), and GNU C/C++ build tools.

CPython's helper expects `cmdline-tools/latest`; expose a symlink to the pinned `22.0` installation rather than installing a moving SDK package:

```bash
export ANDROID_HOME="$HOME/Android/Sdk"
export ANDROID_SDK_ROOT="$ANDROID_HOME"
ln -s 22.0 "$ANDROID_HOME/cmdline-tools/latest"
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/30.0.16248370"
export NDK_HOME="$ANDROID_NDK_HOME"
export ANDROID_API_LEVEL=24
```

Run from the repository root inside Ubuntu 24.04 (or `Ubuntu-24.04` WSL on Windows):

```bash
pwsh -NoProfile -File scripts/android-engine/verify.ps1 -Case python-runtime
```

See [`engine-builds.md`](engine-builds.md#5a-03--cpython-and-yt-dlp-android-runtime) for the CPython build steps.

## 5A-04 Android FFmpeg build

Build on Ubuntu `24.04` x86_64 with NDK r30 (`30.0.16248370`, Clang `21.0.0` under `ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin`) and `ANDROID_API_LEVEL=24`.

```bash
sudo apt-get update
sudo apt-get install --yes build-essential ca-certificates curl file git gnupg patch python3 tar unzip xz-utils pkg-config
export ANDROID_HOME="$HOME/Android/Sdk"
export ANDROID_SDK_ROOT="$ANDROID_HOME"
export JAVA_HOME=/opt/corretto-21
export PATH="$JAVA_HOME/bin:$PATH"
"$ANDROID_HOME/cmdline-tools/22.0/bin/sdkmanager" --sdk_root="$ANDROID_HOME" "ndk;30.0.16248370"
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/30.0.16248370"
export NDK_HOME="$ANDROID_NDK_HOME"
export ANDROID_API_LEVEL=24
```

Entrypoint: `powershell -NoProfile -File scripts/android-engine/verify.ps1 -Case ffmpeg`.

## 5A-05 Android QuickJS build

Build on Ubuntu `24.04` x86_64 (or `Ubuntu-24.04` WSL) with GCC 13, GNU Make, `curl`, `tar`, `file`, and Android NDK r30 (`30.0.16248370`, Clang `21.0.0`, API 24 / `arm64-v8a`).

```powershell
powershell -NoProfile -File scripts/android-engine/verify.ps1 -Case quickjs
```

## 5A-06 Android package build

Stage CPython, FFmpeg, and QuickJS outputs before building the APK using the pinned Corretto `21.0.11.10.1` JDK:

```powershell
$jdk = (Resolve-Path 'work/android/gate-5a/5a-03-cpython/host-tools/corretto-windows/jdk21.0.11_10').Path
$env:JAVA_HOME = $jdk
$env:PATH = "$jdk\bin;$env:PATH"
powershell -NoProfile -File scripts/android-engine/stage-android-package.ps1
npm run android:debug
powershell -NoProfile -File scripts/android-engine/verify.ps1 -Case package-provenance
```

Staging generates `work/android/gate-5a/5a-06-package/android-engine-manifest.json`, places the eight top-level CPython libraries plus QuickJS and FFmpeg under `lib/arm64-v8a/`, and bundles the Python standard library and nested extension modules into `assets/python-runtime.zip`.

## Android release signing, R8, and workflow

Release builds (`npm run android:release`) enable AGP `9.3.1` R8 optimization with `src-tauri/gen/android/app/proguard-rules.pro` keeping `@TauriPlugin`, `@Command`, `@InvokeArg`, `MainActivity`, `AndroidEnginePlugin`, `NativePythonBridge`, `DownloadForegroundService`, `MediaStoreOutputKt`, and JNI native methods.

Gradle resolves signing credentials without logging secrets in this order:
1. `ZOWNLOAD_ANDROID_KEYSTORE_PATH`, `ZOWNLOAD_ANDROID_KEYSTORE_PASSWORD`, `ZOWNLOAD_ANDROID_KEY_ALIAS`, `ZOWNLOAD_ANDROID_KEY_PASSWORD`
2. `ZOWNLOAD_ANDROID_SIGNING_PROPERTIES`
3. `~/zownload-signing/signing.properties`
4. Ignored `src-tauri/gen/android/keystore.properties`

Only the public signing certificate SHA-256 fingerprint (`b2260319c0cad655bc1e13646005569966ba28ef307c685182fecdd85ab1d86b`) is recorded in `scripts/android-release/release-config.json`. Keep the PKCS12 keystore (`zownload-release.keystore`) and credentials outside the repository with an encrypted offline backup, and verify backup readability with `keytool -list -v -keystore <backup-copy> -alias zownload-release` before public distribution (losing or changing the keystore breaks in-place upgrades).

[`.github/workflows/android-release.yml`](../.github/workflows/android-release.yml) runs `scripts/android-release/test-release-android.py` and `scripts/release-compliance/verify-release.py` to enforce the `Zownload_<version>_arm64-v8a.apk` allowlist, pinned certificate fingerprint, `arm64-v8a`-only ABI filter, 5A-06 payload hashes, and unchanged desktop `latest.json` / desktop assets.
