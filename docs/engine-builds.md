# Engine Build Recipes

Concise, reproducible source-build recipes for all bundled engine components. Exact upstream URLs, versions, and SHA-256 locks live in [`engine-sources.md`](engine-sources.md).

## Windows x64

### QuickJS `2026-06-04`

Uses upstream QuickJS `2026-06-04` (SHA-256 `b376e839b322978313d929fd20663b11ba58b75df5a46c126dd19ea2fa70ad2a`) with isolated [w64devkit v2.10.1 x64](https://github.com/skeeto/w64devkit/releases/tag/v2.10.1) (`w64devkit-x64-2.10.1.7z.exe`, SHA-256 `add1edf984ce4d473cfeb7c52e0ab38db73a855bba6c7f564d5e16648eb2896a`; GCC `16.2.0` `x86_64-w64-mingw32`, GNU Make `4.4.1`).

```powershell
powershell -NoProfile -File scripts/engines/fetch-sources.ps1
$toolDir = Join-Path (Get-Location) 'work\engine\toolchains'
New-Item -ItemType Directory -Path $toolDir -Force | Out-Null
$archive = Join-Path $toolDir 'w64devkit-x64-2.10.1.7z.exe'
curl.exe --fail --location --retry 3 --proto '=https' --proto-redir '=https' --output $archive 'https://github.com/skeeto/w64devkit/releases/download/v2.10.1/w64devkit-x64-2.10.1.7z.exe'
if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant() -ne 'add1edf984ce4d473cfeb7c52e0ab38db73a855bba6c7f564d5e16648eb2896a') { throw 'w64devkit SHA-256 mismatch' }
& $archive -y "-o$toolDir"
powershell -NoProfile -File scripts/engines/build-quickjs.ps1 -Target windows-x64 -Verify
```

Make variables: `CONFIG_WIN32=y CROSS_PREFIX= CONFIG_LTO= CONFIG_TEMPORAL_INTL=y CFLAGS_OPT=$(CFLAGS) -Os -g0 LDFLAGS=-s qjs.exe`, followed by `strip.exe --strip-all`. Output: `work/engine/build/quickjs/windows-x64/qjs.exe` (OPT-04 stripped: 807,424 bytes, SHA-256 `54c14e5daf8165ced474a1e19b7be6e38d56e3d94412867ea6651a1c7cbc074b`). Ship MinGW-w64 runtime notices with redistributed binaries.

### 0B-11 — Windows x64 LGPL FFmpeg `8.1.3`

Builds static LAME `3.100` (encoder-only, GPL `mpglib` decoder disabled), static zlib `1.3.2`, and minimal LGPL FFmpeg `8.1.3` (`ffmpeg.exe` only; `ffprobe` omitted) with w64devkit `2.10.1` under `work/engine/build/ffmpeg/windows-x64/recipe/`.

```powershell
powershell -NoProfile -File scripts/engines/build-ffmpeg.ps1 -CheckConfiguration
powershell -NoProfile -File scripts/engines/build-ffmpeg.ps1 -Verify
```

Key dependency and configure flags:
- **LAME `3.100`**: `./configure --build=x86_64-w64-mingw32 --disable-decoder --disable-frontend --disable-shared --enable-static --disable-mp3x --disable-mp3rtp` (`make.exe -C libmp3lame -j2`); script rejects GPL decoder objects in `libmp3lame.a`.
- **zlib `1.3.2`**: `make.exe -f win32/Makefile.gcc libz.a`.
- **FFmpeg `8.1.3`**: `--disable-programs --disable-everything --enable-ffmpeg --enable-small --pkg-config=false --disable-autodetect --disable-x86asm --disable-network --disable-doc --disable-debug --enable-static --disable-shared --enable-avdevice --enable-avfilter --enable-swresample --enable-swscale --enable-libmp3lame --enable-zlib` plus the codec/muxer/filter allowlist in [`scripts/engines/build-ffmpeg.ps1`](../scripts/engines/build-ffmpeg.ps1).
- Verification requires `License: LGPL version 2.1 or later`, `CONFIG_GPL=0`, `CONFIG_NONFREE=0`, `CONFIG_VERSION3=0`, runs `strip.exe --strip-unneeded ffmpeg.exe`, and smoke-tests LAME MP3 + PNG-to-MJPEG cover embedding and scaled MP4/AAC encoding. `build.rs` embeds the staged `ffmpeg.exe` and `qjs.exe` hashes at build time.

### 0B-12 — Redistribution license audit

```powershell
powershell -NoProfile -File scripts/engines/verify-licenses.ps1
```

Offline check that verifies source archives/signatures, license texts, embedded yt-dlp PyInstaller notices and EJS scripts, Windows QuickJS/FFmpeg hashes, LGPL FFmpeg configuration, absence of GPL LAME decoder objects, and MinGW-w64 notices. For public releases, preserve static-link relinking materials and corresponding sources in the versioned compliance bundle (`scripts/release-compliance/build-compliance-bundle.py`).

## 4A-04 — Linux x64 package engine recipe

Run on Ubuntu `24.04` x86_64 with GCC/G++ 13 and the packages in [`toolchain.md`](toolchain.md#gate-4a-linux-package-build):

```bash
bash scripts/linux-release/build-linux-engine.sh --verify
npm ci
mkdir -p /tmp/strip-wrapper
ln -sf "$PWD/scripts/linux-release/strip-preserve-engine.sh" /tmp/strip-wrapper/strip
PATH="/tmp/strip-wrapper:$PATH" \
  STRIP="$PWD/scripts/linux-release/strip-preserve-engine.sh" \
  PATCHELF="$PWD/scripts/linux-release/patchelf-preserve-engine.sh" \
  LDAI_COMP=xz \
  npm run tauri -- build --target x86_64-unknown-linux-gnu --bundles appimage,deb
```

What [`scripts/linux-release/build-linux-engine.sh`](../scripts/linux-release/build-linux-engine.sh) builds and verifies:
- **yt-dlp**: stages pinned `yt-dlp_linux.zip` `2026.08.19` onedir archive (SHA-256 `32e72032766bef9199d99d15beb69fd52e46df8f8b06f0d8745db59e04d339e9`, includes EJS `0.8.0`).
- **QuickJS `2026-06-04`**: invokes [`scripts/engines/build-quickjs.sh`](../scripts/engines/build-quickjs.sh) `linux-x64 --verify` with `CC=gcc-13 HOST_CC=gcc-13 CONFIG_LTO=y AR=gcc-ar CONFIG_TEMPORAL_INTL=y CFLAGS_OPT='$(CFLAGS) -Os -g0 -flto' LDFLAGS='-flto -s' qjs` and `strip --strip-all`.
- **FFmpeg `8.1.3`**: minimal LGPL static build (`--target-os=linux --arch=x86_64 --pkg-config=false --disable-autodetect --disable-x86asm --disable-network --disable-doc --disable-debug --disable-programs --disable-everything --enable-ffmpeg --enable-small --enable-static --disable-shared --enable-libmp3lame --enable-zlib --disable-gpl --disable-nonfree --disable-version3`) with LAME `3.100` encoder and zlib `1.3.2`. Requires `CONFIG_GPL=0`, `CONFIG_NONFREE=0`, `CONFIG_VERSION3=0`, LGPL-2.1-or-later, and passing MP3+cover and MP4 smoke tests.
- **Bundling preservation**: [`strip-preserve-engine.sh`](../scripts/linux-release/strip-preserve-engine.sh) and [`patchelf-preserve-engine.sh`](../scripts/linux-release/patchelf-preserve-engine.sh) allow `linuxdeploy` to strip/patch ordinary libraries while preserving exact bytes of `yt-dlp_linux.zip`, `qjs`, and `ffmpeg`. `LDAI_COMP=xz` selects xz SquashFS compression.

## macOS x64 and arm64

Run on `macos-15-intel` (x86_64, `MACOSX_DEPLOYMENT_TARGET=10.15`) or `macos-15` (arm64, `MACOSX_DEPLOYMENT_TARGET=11.0`) with Xcode `16.4` (build `16F6`) and macOS `15.5` SDK:

```bash
bash scripts/macos-release/build-macos-engine.sh --verify
```

- **yt-dlp**: verifies pinned universal `yt-dlp_macos` `2026.08.19` SHA-256.
- **QuickJS `2026-06-04`**: invokes `scripts/engines/build-quickjs.sh {macos-x64|macos-arm64} --verify` (`CONFIG_LTO=`, `CONFIG_TEMPORAL_INTL=y`, `-Wl,-reproducible`). Verified hashes: x64 `554102a8a9c0d0c5e24cd138ad7a790f330fd926310c01009265589a446ef90a`, arm64 `fba79a316a53ed58a17709a39c173218f8bc825831094b6033ce0510a713bb43`.
- **FFmpeg `8.1.3`**: builds LGPL-2.1-or-later FFmpeg with LAME `3.100` encoder and zlib `1.3.2`, disabling GPL/nonfree/version-3/autodetect/shared libs, verifying no non-system dynamic dependencies and passing MP3/MP4 smoke tests.
- **Packaging**: [`.github/workflows/macos-release.yml`](../.github/workflows/macos-release.yml) stages `src-tauri/resources/macos-engine/`, bundles `dmg` + signed `.app.tar.gz` via `scripts/macos-release/prepare-macos-bundles.py` and `scripts/macos-release/release-macos.py`, normalizing assets to `Zownload_<version>_{x86_64|aarch64}.{dmg|app.tar.gz|app.tar.gz.sig}` and merging `darwin-x86_64` / `darwin-aarch64` into `latest.json`.

## Android arm64-v8a

### 5A-03 — CPython and yt-dlp Android runtime

Build on Ubuntu `24.04` x86_64 using the exact pins in [`engine-sources.md`](engine-sources.md#gate-5a-android-python-runtime-lock--owner-approved-2026-11-22) with NDK r30 (`30.0.16248370`), Android API `24` for `aarch64-linux-android`, SDK API `36`, and `cmdline-tools/latest` symlinked to pinned `22.0`.

1. Check out the locked [`cpython-android-source-deps`](https://github.com/beeware/cpython-android-source-deps) recipe commit, apply its listed patches plus NDK r30 environment pins, and build each native dependency from its pinned upstream source archive.
2. Place only those source-built archives under CPython's `cross-build/downloads/` with the exact expected filenames; prebuilt GitHub release archives are not allowed as build inputs.
3. In the extracted CPython `3.14.10` source root, run the discrete helper steps in order (unsetting `STRIP` for `package` so the helper recomputes its Android tool map):

```bash
./android.py configure-build
./android.py make-build
./android.py configure-host aarch64-linux-android
./android.py make-host aarch64-linux-android
env -u STRIP ./android.py package aarch64-linux-android
```

4. Build and install pinned yt-dlp `2026.08.19`, EJS `0.8.0` (using pinned Node `24.22.0` / npm `11.19.1`), and default Python dependencies from verified local artifacts with `--no-index --no-deps --no-build-isolation`, without allowing `pip` to resolve or download unpinned dependencies.

Driver entrypoint (writes staging tree to `work/android/gate-5a/5a-03-cpython/android-package/` and `runtime-manifest.json`):

```bash
pwsh -NoProfile -File scripts/android-engine/verify.ps1 -Case python-runtime
```

### 5A-04 — Android arm64-v8a GPL FFmpeg 8.1.3

Build on Ubuntu `24.04` x86_64 with NDK r30 (`30.0.16248370`) and API `24` using [`scripts/android-engine/build-ffmpeg.sh`](../scripts/android-engine/build-ffmpeg.sh):

```powershell
powershell -NoProfile -File scripts/android-engine/verify.ps1 -Case ffmpeg
```

- Verifies FFmpeg, LAME `3.100`, and zlib `1.3.2` source SHA-256 hashes and FFmpeg's PGP signature (`FCF986EA15E6E293A5644F10B4322F04D67658D8`) under `work/android/gate-5a/5a-04-ffmpeg/downloads/`.
- Source-builds static LAME `3.100` (encoder-only, `mpglib` disabled) and static zlib `1.3.2`, retaining archives and headers in `relink-materials/`.
- Cross-configures Android arm64-v8a GPL FFmpeg 8.1.3 with NDK Clang for `aarch64-linux-android24`, `--enable-gpl`, `--disable-nonfree`, `--disable-version3`, `--disable-everything`, `--enable-small`, `--enable-ffmpeg`, `--enable-filter=aresample`, `--enable-muxer=mp4`, `--enable-decoder=wrapped_avframe`, plus the minimal audio/video/cover codec and filter allowlist (`ffprobe` omitted in OPT-06).
- `x264 and x265 are absent`: neither is built, and the verifier rejects their encoders or ELF dependencies. Verifier checks AArch64 PIE ELF, `/system/bin/linker64`, system-only ELF dependencies, and runs device smoke tests.

### 5A-05 Android arm64-v8a QuickJS 2026-06-04

Reuses [`scripts/engines/build-quickjs.sh`](../scripts/engines/build-quickjs.sh) `android-arm64 --verify` on Ubuntu `24.04` x86_64 with GCC 13, GNU Make, and NDK r30 (`30.0.16248370`, API 24).

```powershell
powershell -NoProfile -File scripts/android-engine/verify.ps1 -Case quickjs
```

Make inputs: `CC=<NDK Clang> --target=aarch64-linux-android24`, `HOST_CC=gcc-13`, `CONFIG_LTO=`, `CONFIG_TEMPORAL_INTL=y`, `CROSS_PREFIX=android-`, `CFLAGS_OPT=$(CFLAGS) -Os -g0`, `LDFLAGS=-s`, and `LIBS=-lm -ldl` (Android provides pthreads in `libc`), followed by `llvm-strip --strip-all`. Verifier requires an AArch64 ELF using `/system/bin/linker64` and only `libc.so`, `libm.so`, and `libdl.so`. Because debug/build metadata can embed the absolute build path, output hashes may vary across checkout roots while source and compiler pins stay fixed.

### 5A-06 — Android arm64-v8a package provenance

Stage verified 5A-03, 5A-04, and 5A-05 outputs and verify APK provenance (see [`toolchain.md`](toolchain.md#5a-06-android-package-build) for `JAVA_HOME`):

```powershell
powershell -NoProfile -File scripts/android-engine/stage-android-package.ps1
npm run android:debug
powershell -NoProfile -File scripts/android-engine/verify.ps1 -Case package-provenance
```

`stage-android-package.ps1` verifies all source archives, build manifests, and third-party notice entries for the 22 transitive engine components, generating `work/android/gate-5a/5a-06-package/android-engine-manifest.json`. Top-level CPython libraries, QuickJS, and FFmpeg are packaged under `lib/arm64-v8a/`; the Python standard library and nested extension modules are archived in `assets/python-runtime.zip` (extracted at runtime to app-private storage so underscore-prefixed directories are preserved).
