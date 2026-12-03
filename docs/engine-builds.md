# Engine build recipes

## 0B-04 — Windows x64 QuickJS environment

Use the upstream QuickJS `2026-06-04` source archive locked in
[`engine-sources.md`](engine-sources.md). Its SHA-256 is
`b376e839b322978313d929fd20663b11ba58b75df5a46c126dd19ea2fa70ad2a`.
The [upstream Makefile](https://github.com/bellard/quickjs/blob/master/Makefile)
has a Windows MinGW path. The attested release archive, rather than that
moving GitHub view, is what the script actually builds.

The Windows toolchain is [w64devkit v2.10.1 x64](https://github.com/skeeto/w64devkit/releases/tag/v2.10.1),
using its immutable `w64devkit-x64-2.10.1.7z.exe` asset. Its GitHub release
asset reports SHA-256
`add1edf984ce4d473cfeb7c52e0ab38db73a855bba6c7f564d5e16648eb2896a`;
the downloaded bytes matched. This bundle supplies GCC `16.2.0` targeting
`x86_64-w64-mingw32`, GNU Make `4.4.1`, `ar`, and BusyBox shell utilities.
The extracted `gcc.exe` and `make.exe` SHA-256 values are respectively
`e47ff11a48f1dd4546a0e5ae14913ea582f0c77a4c9a48ceb35ad8d2880fe27d`
and `d852bcfc0c1903aad10b3f7dfb04dce21d1165666d7301ad9f308a1f8900dc3f`;
the checker rejects either mismatch.
It uses the MSVCRT runtime and statically links its own runtime components.
Its [license notes](https://github.com/skeeto/w64devkit/blob/master/README.md#licenses)
require the applicable MinGW-w64 runtime notices with redistributed binaries;
0B-12 must inspect the actual QuickJS binary and include those notices.
The older local `C:\MinGW` GCC targets 32-bit `mingw32` and is not used.

From a Windows PowerShell at the repository root, first obtain and verify
the source using the existing 0B-03 task, then set up the isolated toolchain:

```powershell
powershell -NoProfile -File scripts/gate-0b/fetch-sources.ps1
$toolDir = Join-Path (Get-Location) 'work\engine\toolchains'
New-Item -ItemType Directory -Path $toolDir -Force | Out-Null
$archive = Join-Path $toolDir 'w64devkit-x64-2.10.1.7z.exe'
curl.exe --fail --location --retry 3 --proto '=https' --proto-redir '=https' --output $archive 'https://github.com/skeeto/w64devkit/releases/download/v2.10.1/w64devkit-x64-2.10.1.7z.exe'
if ($LASTEXITCODE -ne 0) { throw 'w64devkit download failed' }
$expected = 'add1edf984ce4d473cfeb7c52e0ab38db73a855bba6c7f564d5e16648eb2896a'
if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant() -ne $expected) { throw 'w64devkit SHA-256 mismatch' }
& $archive -y "-o$toolDir"
if ($LASTEXITCODE -ne 0) { throw 'w64devkit extraction failed' }
powershell -NoProfile -File scripts/gate-0b/build-quickjs.ps1 -Target windows-x64 -CheckEnvironment
```

The self-extracting archive places the toolchain at
`work/engine/toolchains/w64devkit/`. No system PATH or installed compiler
needs to change. The script checks both archive hashes, the QuickJS version,
GCC version and x64 target, Make version, and required tool files. It fixes
these upstream Make variables before compilation:

```text
CONFIG_WIN32=y CROSS_PREFIX= CONFIG_LTO= CONFIG_TEMPORAL_INTL=y CFLAGS_OPT=$(CFLAGS) -Os -g0 LDFLAGS=-s qjs.exe
```

`CONFIG_WIN32=y` selects the Windows link path; the empty `CROSS_PREFIX`
selects this host's x64 GCC rather than a Linux cross-compiler. LTO is
disabled because the pinned toolchain was configured without it. Temporal
and Intl stay enabled as in the upstream x64 default. The build overrides
`CFLAGS_OPT` with `-Os -g0` and `LDFLAGS=-s`, then runs `strip.exe --strip-all`
(OPT-04) while keeping `-fwrapv`, `-D_GNU_SOURCE`, the release's
`CONFIG_VERSION`, and `__USE_MINGW_ANSI_STDIO`; it links with `-lm -lpthread`.
The script prepends only the pinned toolchain's `bin` while Make runs and
builds solely the `qjs.exe` target from a fresh source extraction.

The deterministic output path is
`work/engine/build/quickjs/windows-x64/qjs.exe`; source extraction and the
full build log stay under the same ignored directory. 0B-04 verified the
environment only.

## 0B-05 — Windows x64 QuickJS binary

Run the exact gate verification command from the repository root:

```powershell
powershell -NoProfile -File scripts/gate-0b/build-quickjs.ps1 -Target windows-x64 -Verify
```

This extracts the attested source afresh, builds `qjs.exe` with the pinned
toolchain and flags above, strips debug symbols, checks the executable's reported version, and
executes `print(1 + 1)`. The OPT-04 Windows run exited `0`, reported
`QuickJS version 2026-06-04`, and printed `2`. Its 807,424-byte stripped binary had
SHA-256 `54c14e5daf8165ced474a1e19b7be6e38d56e3d94412867ea6651a1c7cbc074b`
(reduced from the pre-OPT-04 unstripped 5,575,257-byte binary
`bec67f8f87fa22958d3ab8be5508088116b8bff90032323d82c94545e1698b83`).
Pinned-toolchain `objdump -f` identified `pei-x86-64` and `i386:x86-64`.
The exact commands, build-log flags, and output are recorded in
[`gates/evidence/0b/quickjs-windows.txt`](gates/evidence/0b/quickjs-windows.txt).
The binary and full build log remain ignored local artifacts; run the command
above to regenerate them.

## 0B-06 — Linux x64 QuickJS binary

The Linux build uses the same attested upstream QuickJS `2026-06-04` archive
and SHA-256 listed above. The build host is the Gate 0A Ubuntu `24.04` x64 CI
baseline. Its system GCC 13, GNU Make, `curl`, `sha256sum`, `tar`, `strip`, and `file`
are checked before compilation. On a clean Ubuntu 24.04 host, the setup is:

```bash
sudo apt-get update
sudo apt-get install -y gcc-13 make curl coreutils tar xz-utils file binutils
bash scripts/gate-0b/build-quickjs.sh linux-x64 --verify
```

The script downloads the exact locked URL only when its local archive is
absent, rejects a different source hash, and builds from a new extraction at
a fixed path.
It invokes upstream Make with `CC=gcc-13 HOST_CC=gcc-13 CONFIG_LTO=y AR=gcc-ar
CONFIG_TEMPORAL_INTL=y CFLAGS_OPT='$(CFLAGS) -Os -g0 -flto' LDFLAGS='-flto -s' qjs`
and strips the output with `strip --strip-all` (OPT-04). This selects GCC 13,
enables size optimization and LTO, and keeps the upstream x64
Temporal/Intl configuration. The Makefile supplies the
release version define, `-fwrapv`, and its Linux libraries. The script
checks the ELF architecture, built-in QuickJS version, and `print(1 + 1)`.
Its output is `work/engine/build/quickjs/linux-x64/qjs`; the binary and full
build log remain ignored. The GitHub Actions job in
`.github/workflows/gate-0b-engines.yml` runs the exact command on
`ubuntu-24.04` after checkout. The pre-OPT-04 unstripped run output and hash are recorded
in [`gates/evidence/0b/quickjs-linux.txt`](gates/evidence/0b/quickjs-linux.txt).

## 0B-07 — macOS x64 QuickJS binary

The macOS build uses the same attested QuickJS source archive and hash as the
Linux build. GitHub Actions runs the exact gate command on its documented
[`macos-15-intel` runner](https://docs.github.com/en/actions/reference/runners/github-hosted-runners).
The script selects Xcode 16.4 build 16F6 from the
[macOS 15 image](https://github.com/actions/runner-images/blob/main/images/macos/macos-15-Readme.md),
checks the Intel host and Apple Clang target, and uses that Clang for both
`CC` and `HOST_CC`. It selects the macOS 15.5 SDK so Clang finds the system
headers. On a macOS x64 host with that Xcode installed, run:

```bash
bash scripts/gate-0b/build-quickjs.sh macos-x64 --verify
```

The script fetches the locked archive only if absent, checks its SHA-256,
extracts it afresh at a fixed path, and builds the upstream `qjs` target with
`CONFIG_LTO=` and `CONFIG_TEMPORAL_INTL=y`. The Makefile selects its Darwin
Clang settings and supplies the optimization flags. The macOS link keeps `-g`
and passes `-Wl,-reproducible`, as documented by
[Apple's linker](https://keith.github.io/xcode-man-pages/ld.1.html#reproducible).
Verification
checks the Mach-O x86_64 format, reported QuickJS version, and
`print(1 + 1)` result. The output and full log remain ignored at
`work/engine/build/quickjs/macos-x64/`; the observed commands, tool versions,
binary hash, and CI run are in
[`gates/evidence/0b/quickjs-macos-x64.txt`](gates/evidence/0b/quickjs-macos-x64.txt).
Two clean `macos-15-intel` CI attempts with Xcode 16.4 produced the same
1,241,256-byte Mach-O x86_64 binary with SHA-256
`554102a8a9c0d0c5e24cd138ad7a790f330fd926310c01009265589a446ef90a`.

## 0B-08 — macOS arm64 QuickJS binary

GitHub Actions runs the exact gate command on its documented
[`macos-15` arm64 runner](https://docs.github.com/en/actions/reference/runners/github-hosted-runners).
The script uses the same attested upstream source and build settings as the
macOS x64 recipe, selects Xcode 16.4 build 16F6 and its macOS 15.5 SDK, and
requires an arm64 host with Apple Clang targeting arm64. Run on that host:

```bash
bash scripts/gate-0b/build-quickjs.sh macos-arm64 --verify
```

The source is extracted afresh at a fixed path under the ignored
`work/engine/build/quickjs/macos-arm64/` directory. Verification checks the
source SHA-256, Mach-O arm64 format, reported QuickJS version and
`print(1 + 1)` result. The full log and binary stay ignored. The compiler,
flags, output hash and CI run are recorded in
[`gates/evidence/0b/quickjs-macos-arm64.txt`](gates/evidence/0b/quickjs-macos-arm64.txt).
Two clean `macos-15` CI attempts with Xcode 16.4 produced the same
1,158,656-byte Mach-O arm64 binary with SHA-256
`fba79a316a53ed58a17709a39c173218f8bc825831094b6033ce0510a713bb43`.

## 0B-09 — Android arm64 QuickJS binary

The Android build uses the same locked QuickJS `2026-06-04` archive and source
SHA-256 as the desktop builds. Run it on the Gate 0A Ubuntu 24.04 x64 baseline
with Android NDK r30 (`30.0.16248370`), GCC 13, GNU Make, `curl`, `tar`,
`sha256sum`, and `file`. With Android SDK Command-Line Tools 22.0 installed:

```bash
sdkmanager 'ndk;30.0.16248370'
export NDK_HOME="${ANDROID_SDK_ROOT:-$ANDROID_HOME}/ndk/30.0.16248370"
bash scripts/gate-0b/build-quickjs.sh android-arm64 --verify
```

The CI job installs that exact NDK package with `android-actions/setup-android`
and checks `source.properties` before compilation. The recipe follows
[Android's NDK guidance for non-CMake Make projects](https://developer.android.com/ndk/guides/other_build_systems):
NDK Clang targets `aarch64-linux-android24` for the app's minimum API 24.
Upstream Make uses host GCC 13 to generate `repl.c` with `host-qjsc`, then NDK
Clang builds `qjs`. `CONFIG_LTO=` and `CONFIG_TEMPORAL_INTL=y` match the
desktop recipe. Its target link uses `LIBS=-lm -ldl` because [Android includes
pthread functions in `libc`](https://developer.android.com/ndk/guides/stable_apis),
without a separate `libpthread`. The script extracts the source afresh at the stable ignored
path `work/engine/build/quickjs/android-arm64/`, checks ELF AArch64 and the
Android linker path, and lists every linked shared library with the NDK's
`llvm-readelf`. It does not execute the Android binary on the Linux host.
Device execution and Android packaging are Gate 0C work. The exact compiler,
flags, ELF inspection, artifact hash and CI run are recorded in
[`gates/evidence/0b/quickjs-android.txt`](gates/evidence/0b/quickjs-android.txt).

## 5A-05 Android arm64-v8a QuickJS 2026-06-04

Gate 5A reuses the Gate 0B source build without patches. Its archive URL and
SHA-256 are fixed in the source lock and the 5A-02 Android runtime lock. The
build runs on Ubuntu 24.04 x86_64 with GCC 13, GNU Make, and Android NDK r30
(`30.0.16248370`), targeting API 24. Host GCC generates QuickJS's helper C
source; NDK Clang builds the `arm64-v8a` executable. The exact Make inputs are
`CC=<NDK Clang> --target=aarch64-linux-android24`, `HOST_CC=gcc-13`,
`CONFIG_LTO=`, `CONFIG_TEMPORAL_INTL=y`, `CROSS_PREFIX=android-`,
`CFLAGS_OPT=$(CFLAGS) -Os -g0`, `LDFLAGS=-s`, and `LIBS=-lm -ldl`, followed by
`llvm-strip --strip-all` (OPT-04). Android's pthread functions come from `libc`, so the
executable must not link a separate `libpthread`.

Run the task verifier from Windows PowerShell or Ubuntu 24.04:

```powershell
powershell -NoProfile -File scripts/gate-5a/verify.ps1 -Case quickjs
```

The verifier rebuilds from the locked source, requires an AArch64 ELF using
`/system/bin/linker64`, allows only `libc.so`, `libm.so`, and `libdl.so`, and
records the artifact SHA-256. QuickJS is built with debug information that
contains the absolute build path, so the binary hash can differ between
checkout roots; the source archive and compiler inputs remain pinned. Build
flags, checkout root, and output hash are captured in
[`5a-05-quickjs.md`](gates/evidence/5a/5a-05-quickjs.md). The artifact stays in
ignored build output until 5A-06 stages approved runtime files for the APK.
The runtime inputs pair yt-dlp `2026.08.19` and EJS `0.8.0` with QuickJS
`2026-06-04`; the Android YouTube JavaScript challenge test waits for the Gate
5A adapter and device proof.

The previously attested Gate 0B Android build produced SHA-256
`4db3b8aeba709b4907da59a87f1ab3f94585bae3a95f7b02c946b7732cd20185` from its
CI checkout root. The 5A-05 evidence records the hash from its own checkout
root; both builds use the same locked source and flags.

## 5A-06 — Android arm64-v8a package provenance

Stage the local outputs from 5A-03, 5A-04, and 5A-05 with
`scripts/gate-5a/stage-android-package.ps1`. It checks the pinned CPython,
yt-dlp/EJS, QuickJS, FFmpeg, LAME, and zlib source archives against the source
lock; checks each runtime and executable hash against its source-build
manifest; and requires a notice entry for all 22 transitive engine components.
The generated `android-engine-manifest.json` records the package file hashes,
source archive hashes, build record hashes, component licenses, and APK entry
paths. The review copy is
[`5a-06-apk-engine-manifest.json`](gates/evidence/5a/5a-06-apk-engine-manifest.json).

Python's 114 nested extension modules and its standard library/package files
are stored in `assets/python-runtime.zip`; the 5A-07 provider extracts the
archive under app-private storage. A single archive preserves underscore-
prefixed Python package directories that the Android asset merge omitted
when staged as individual assets. The eight top-level CPython libraries plus
the pinned QuickJS, FFmpeg, and ffprobe files are packaged under
`lib/arm64-v8a/`. The verifier checks every runtime archive member and every
native library against the manifest and rejects other APK ABIs or unexpected
native entries.

The `0.18.1` Maven AAR dependencies are removed. Until 5A-07 replaces the
0C spike adapter, the package-only debug variant excludes those four legacy
Kotlin classes from compilation. The debug APK is local inspection output;
it is not a functional engine build and must not be shared. Run the stage
script, set `JAVA_HOME` to the pinned Corretto 21 JDK as recorded in
[`toolchain.md`](toolchain.md#5a-06-android-package-build), run
`npm run android:debug`, then run
`powershell -NoProfile -File scripts/gate-5a/verify.ps1 -Case package-provenance`.

## 0B-10 — Windows x64 LGPL FFmpeg configuration

From the repository root, after the 0B-03/10A source acquisition and 0B-04
w64devkit setup, run:

```powershell
powershell -NoProfile -File scripts/gate-0b/build-ffmpeg.ps1 -CheckConfiguration
```

The script runs the offline source/signature verifier and checks the exact
FFmpeg 8.1.3, LAME 3.100, zlib 1.3.2 and w64devkit 2.10.1 archive hashes. It
checks pinned GCC 16.2.0 targeting `x86_64-w64-mingw32` and GNU Make 4.4.1.
It extracts all three sources afresh under the ignored
`work/engine/build/ffmpeg/windows-x64/recipe/` directory.
The attested source SHA-256 values are FFmpeg
`7138d28c96d9d3e3af4ee3d8cad72741f8ffb40da90c1112235dea3ecd3178a3`,
LAME `ddfe36cab873794038ae2c1210557ad34857a4b6bdc515785d1da9e175b1da1e`
and zlib `bb329a0a2cd0274d05519d61c667c062e06990d72e125ee2dfa8de64f0119d16`.

The LAME 3.100 encoder-only configuration is:

```text
./configure --build=x86_64-w64-mingw32 --disable-decoder --disable-frontend --disable-shared --enable-static --disable-mp3x --disable-mp3rtp CC=gcc.exe CFLAGS=-O2 AR=ar.exe RANLIB=ranlib.exe AWK=awk.exe SED=sed.exe GREP=grep.exe EGREP=egrep.exe FGREP=fgrep.exe NM=nm.exe LD=ld.exe OBJDUMP=objdump.exe
make.exe -C libmp3lame -j2
```

The explicit `.exe` names let LAME's older Autoconf script locate the pinned
Windows tools. LAME compiles with `-O2`. `--disable-decoder` leaves `HAVE_MPGLIB` undefined; the script
inspects the static archive and rejects GPL decoder objects. Only LAME's
`libmp3lame` target is built. zlib's root static library is built with
`make.exe -f win32/Makefile.gcc libz.a` (upstream `-O3 -Wall` flags);
`contrib/` programs and examples are
excluded. Their headers and static archives are copied to the recipe's
`deps/include` and `deps/lib` directories.

With `D` equal to the shell path of the recipe's `deps` directory, FFmpeg is
configured as a minimal LGPL binary using `--disable-programs --disable-everything --enable-ffmpeg --enable-small`
alongside `--disable-autodetect --disable-x86asm --disable-network --disable-doc --disable-debug --enable-static --disable-shared --enable-avdevice --enable-avfilter --enable-swresample --enable-swscale --enable-libmp3lame --enable-zlib`
and the explicit demuxer/muxer/decoder/encoder/parser/bsf/filter allowlist in
[`scripts/gate-0b/build-ffmpeg.ps1`](../scripts/gate-0b/build-ffmpeg.ps1) (OPT-06).

The script sets `PATH` to the pinned w64devkit `bin` for each configure/build
step. `--disable-x86asm` removes an unpinned NASM requirement;
`--pkg-config=false` and `--disable-autodetect` prevent ambient package
detection. The explicit `--enable-libmp3lame` and `--enable-zlib` probes link
against the built static libraries. Generated `ffbuild/config.mak` records
fully expanded paths and flags. The script checks that only LAME and zlib
appear among FFmpeg's enabled external libraries, and that `config.h` has
`CONFIG_GPL=0`, `CONFIG_NONFREE=0` and `CONFIG_VERSION3=0`.
FFmpeg's generated C flags include `-std=c17`, `-O3`, `-fomit-frame-pointer`,
`-Wall` and the warnings/errors in `ffbuild/config.mak`; its MinGW linker
flags include `--nxcompat`, `--dynamicbase` and `--high-entropy-va`.
`--pkg-config=false` prints a warning that the named executable is absent;
the explicit LAME and zlib header/link probes still must pass.

The configure probe must report `License: LGPL version 2.1 or later` and enable
the LAME MP3 encoder, native AAC encoder, MP3/MOV/MP4 muxers, PNG decoder,
MJPEG encoder, image scale filter, `swscale`, and `ffmpeg` (`ffprobe` is not
built or shipped). PNG plus
zlib decodes artwork; MJPEG encodes its JPEG cover. Full
logs, static libraries and configured source stay ignored under the recipe
directory. 0B-12 completes the redistribution license inventory and relinking
plan.

## 0B-11 — Windows x64 FFmpeg build

From the repository root, with the locked archives and pinned w64devkit already
installed, run the complete fresh-extraction recipe:

```powershell
powershell -NoProfile -File scripts/gate-0b/build-ffmpeg.ps1 -Verify
```

`-Verify` repeats the 0B-10 source, signature, toolchain and configuration
checks, then uses `make.exe -j2 V=1 ffmpeg.exe` with the pinned w64devkit
tools and runs `strip.exe --strip-unneeded ffmpeg.exe`. The complete compiler output stays in the ignored
`work/engine/build/ffmpeg/windows-x64/recipe/ffmpeg-build.log`. The built
executable (OPT-06: 5,220,352 bytes, SHA-256 `085792ff4ca417fc5b97a182b7cbe5164f4d40d03db8cd28a2ff8dd468474cdc`) and short smoke outputs stay in the ignored extracted FFmpeg
directory; none is committed as a prebuilt binary.

The verification checks `ffmpeg.exe`'s version, build configuration and
reported LGPL license. It lists enabled MP3/AAC/JPEG encoders, PNG decoder,
MP3/MOV/MP4 muxers and image scaling, then actually encodes a short MP3 with
LAME, embeds a PNG cover as MJPEG, and encodes a scaled MP4 with native AAC;
`ffmpeg.exe -hide_banner -i` inspects the output streams.
Pinned `objdump.exe -p` lists each executable's PE DLL imports, including any
runtime dependency introduced by the static LAME or zlib linkage. The binary
hashes, version lines, import lists and smoke results are recorded in
[`gates/evidence/0b/ffmpeg-windows.txt`](gates/evidence/0b/ffmpeg-windows.txt).
The pinned `ar.exe` writes build-time member timestamps into the LAME and zlib
archives, so their SHA-256 values can change between clean runs even with the
same source and commands. The evidence identifies hashes from its own run;
the recipe does not claim byte-identical archives across runs.
Windows release builds therefore embed the hashes of the staged `ffmpeg.exe`
and `qjs.exe` resources into the Rust app. A release build fails if those
resources are missing, so startup verifies the same files the installer ships.

## 0B-12 — Redistribution license audit

From the repository root, after 0B-03 downloads, 0B-05 QuickJS and 0B-11
FFmpeg outputs have been prepared, run the exact gate command:

```powershell
powershell -NoProfile -File scripts/gate-0b/verify-licenses.ps1
```

The verifier is offline. It needs Windows PowerShell 5.1, `tar.exe`, Python
3 with its standard library, the pinned w64devkit tools, and the ignored
Gate 0B build outputs. Python only inspects the appended PyInstaller CArchive;
no Python package is installed by the verifier or included in Zownload. The
script repeats the 15-file source/signature verifier, checks source license
texts, reads each official yt-dlp executable's actual embedded notice,
compares both embedded EJS scripts against the locked wheel, checks Windows
QuickJS/FFmpeg binary hashes and FFmpeg license/configuration, rejects GPL
LAME decoder objects, and requires the MinGW-w64 runtime notice. It also
checks the release plan and audit evidence. The full embedded notice texts
remain in the signed, ignored executables; short results are committed.

The 0B-11 recipe statically links FFmpeg, the LAME encoder and zlib. For an
actual release, preserve its intermediate object files and link commands or
choose another LGPL-compliant relinking method. Rebuild and check the exact
shipped hashes before publishing matching source/notices. The official
yt-dlp executables use upstream PyInstaller packaging; the yt-dlp tarball is
not their complete corresponding-source bundle. Collect and checksum their
embedded dependency sources and upstream platform build recipe at release
packaging. Microsoft's runtime DLLs inside `yt-dlp.exe` require separate
redistribution terms and entitlement review. These future packaging checks
are not asserted as complete by the Gate 0B script.

## 4A-04 — Linux x64 package engine recipe

Run on the pinned Ubuntu 24.04 x86_64 runner with GCC/G++ 13 and the packages
listed in [toolchain.md](toolchain.md#gate-4a-linux-package-build). From the
repository root, the release workflow runs:

```bash
bash scripts/gate-4a/build-linux-engine.sh --verify
npm ci
mkdir -p /tmp/strip-wrapper
ln -sf "$PWD/scripts/gate-4a/strip-preserve-engine.sh" /tmp/strip-wrapper/strip
PATH="/tmp/strip-wrapper:$PATH" \
  STRIP="$PWD/scripts/gate-4a/strip-preserve-engine.sh" \
  PATCHELF="$PWD/scripts/gate-4a/patchelf-preserve-engine.sh" \
  LDAI_COMP=xz \
  npm run tauri -- build --target x86_64-unknown-linux-gnu --bundles appimage,deb
```

The script stages the official yt-dlp 2026.08.19 `yt-dlp_linux.zip` onedir archive (OPT-12; replacing the onefile `yt-dlp_linux` binary),
builds QuickJS 2026-06-04 using the [Gate 0B Linux recipe](../scripts/gate-0b/build-quickjs.sh),
and builds minimal LGPL FFmpeg 8.1.3 (`ffmpeg` only; `ffprobe` dropped in OPT-06) with LAME 3.100's encoder library and zlib
1.3.2. All four source URLs and SHA-256 values are in the
[source lock](engine-sources.md); the script verifies each download before use.
FFmpeg and zlib have versioned fallback URLs from that lock; a fallback is
accepted only when it matches the same pinned SHA-256.
The official yt-dlp onedir archive contains its matching EJS 0.8.0 scripts and
the upstream PyInstaller notice. Its upstream release checksum is
`32e72032766bef9199d99d15beb69fd52e46df8f8b06f0d8745db59e04d339e9`.
The package run records the actual `qjs` and `ffmpeg` hashes embedded by `build.rs`.

FFmpeg is configured by [`build-linux-engine.sh`](../scripts/gate-4a/build-linux-engine.sh)
with `--target-os=linux --arch=x86_64`, GCC/G++ 13, `--pkg-config=false`,
`--disable-autodetect`, `--disable-x86asm`, `--disable-network`, `--disable-doc`, `--disable-debug`,
`--disable-programs`, `--disable-everything`, `--enable-ffmpeg`, `--enable-small`,
`--enable-static`, `--disable-shared`, `--enable-libmp3lame`, `--enable-zlib`, and the
explicit codec/muxer/filter allowlist (OPT-06). It explicitly sets
`--disable-gpl --disable-nonfree --disable-version3`; the generated
`CONFIG_GPL`, `CONFIG_NONFREE`, and `CONFIG_VERSION3` must each be `0` and
FFmpeg must report LGPL-2.1-or-later. The recipe checks LAME decoder objects
are absent, required MP3/MP4 features are present, and locally generated MP3+cover
and MP4 files inspect cleanly via `ffmpeg -hide_banner -i`. The complete configure and link commands are
retained in ignored `work/engine/build/ffmpeg/linux-x64/` during the build.
Gate 4A's pre-OPT [package evidence](gates/evidence/4a/4a-04.md) records the earlier
unpruned signed-run hashes.

| Linux x64 engine resource | Signed-run SHA-256 |
|---|---|
| `yt-dlp` | `58162f9bfdc27458ea47bfcb311cf47028f17d8154a8bf7d689861d46399230a` |
| `qjs` | `50263177cb921024aabc0807a31d71be7fa3c22f0c5824c3c6a2d1cf920f300c` |
| `ffmpeg` | `9cf7a8b7c78c09d74491cc8d601f88acae33ac50c3f6bbbf86b2b9b5b2fdac38` |
| `ffprobe` | `3cf692569a96f03a4ff848af639a6142ab32706d336386d4fc0f7646e738bd9d` |

The [signed build](https://github.com/zahidzta/zownload_application/actions/runs/41569451429)
printed these four pre-OPT hashes and checked both packages contain byte-identical
executable copies. It used Ubuntu 24.04.5 LTS and GCC 13.3.0.
In OPT-07, global `NO_STRIP=true` was replaced by the selective
[`strip-preserve-engine.sh`](../scripts/gate-4a/strip-preserve-engine.sh) wrapper
so `linuxdeploy` strips bundled shared libraries while preserving the exact bytes
of the audited engine resources (historically PyInstaller's `yt-dlp`, now `yt-dlp_linux.zip`), and
`LDAI_COMP=xz` selects `xz` SquashFS compression for the AppImage. Linuxdeploy also invokes
`patchelf --set-rpath` on staged ELF files, which changes the engine bytes.
The [selective wrapper](../scripts/gate-4a/patchelf-preserve-engine.sh) passes
all normal `patchelf` calls through and skips RPATH changes only for the
audited engine resources inside the AppImage. These resources run from app
data after verification and extraction, not from the AppImage's executable directory. The
package verifier extracts both installers and compares their three engine
resources (`yt-dlp_linux.zip`, `qjs`, `ffmpeg`) byte for byte with the staged inputs (OPT-12).

Linux packages ship the same [third-party notices](THIRD-PARTY-NOTICES.md)
for yt-dlp/EJS, QuickJS, FFmpeg, LAME, and zlib. Static FFmpeg and LAME
linkage still requires matching source and relinking materials in the
versioned compliance bundle before public release; a signed unpublished
draft is not the final compliance bundle.

## 4B-02 — macOS x64 and arm64 runtime engine

Run on the matching `macos-15-intel` x86_64 or `macos-15` arm64 runner with
Xcode 16.4 build 16F6 and SDK 15.5:

```bash
bash scripts/gate-4b/build-macos-engine.sh --verify
```

The script verifies the universal yt-dlp 2026.08.19 release and its published
SHA-256, then runs the pinned Gate 0B QuickJS build and checks its
architecture-specific output hash. It builds FFmpeg/ffprobe 8.1.3 with LAME
3.100's encoder and zlib 1.3.2 from the source archives and hashes in
[`engine-sources.md`](engine-sources.md). FFmpeg is configured for the native
Darwin architecture with autodetection, GPL, nonfree, version-3, shared
libraries, ffplay, docs, and debug output disabled; it must report
LGPL-2.1-or-later and omit the GPL-only LAME decoder. The script verifies the
MP3/MP4 smoke outputs and that the executables have no non-system dynamic
dependencies. X86_64 targets macOS 10.15; arm64 targets macOS 11.0.

The script stages only `yt-dlp`, `ffmpeg`, `ffprobe`, and `qjs` under the
ignored `src-tauri/resources/macos-engine/` directory. `build.rs` verifies the
yt-dlp and QuickJS hashes and embeds the staged FFmpeg/ffprobe/QuickJS hashes
into each native build. The macOS Tauri overlays map these four resources to
`binaries/` inside the app, from which the Rust runtime copies and verifies
them in writable app data before execution. Hosted per-architecture output
hashes and runtime checks are recorded in the [Gate 4B-02 evidence](gates/evidence/4b/4b-02.md).

## 4B-03 — macOS DMG and updater packaging

The [`macOS release workflow`](../.github/workflows/macos-release.yml) builds
on `macos-15-intel` for x86_64 and `macos-15` for arm64. It stages the four
verified engine copies with `build-macos-engine.sh`, then runs the Tauri
bundler for `dmg` only with the matching architecture overlay. Tauri's signed
`.app.tar.gz` and signature are validated alongside the DMG; the workflow
normalizes the six release asset names to:

- `Zownload_<version>_x86_64.dmg` and `Zownload_<version>_aarch64.dmg`
- `Zownload_<version>_x86_64.app.tar.gz` and `Zownload_<version>_x86_64.app.tar.gz.sig`
- `Zownload_<version>_aarch64.app.tar.gz` and `Zownload_<version>_aarch64.app.tar.gz.sig`

`prepare-macos-bundles.py` checks that each app contains only its intended
CPU architecture, has the approved minimum macOS version, and matches the
Tauri version before staging it. `release-macos.py` verifies updater
signatures and tamper rejection, checks the owner-created draft allowlist,
preserves its Windows/Linux updater entries, then adds `darwin-x86_64` and
`darwin-aarch64`. Each run also builds the designated lower version `0.0.3`
for both architectures, signs its updater archives, verifies them, and keeps
those packages only in the Actions artifact `macos-version-pair-<architecture>`.
Only the higher `0.0.4` DMGs and updater archives are attached to the
owner-created draft. The workflow never creates or publishes a release. Exact
runner versions, lower/candidate artifact hashes, draft ID, and final metadata
checks are recorded in the [4B-03 evidence](gates/evidence/4b/4b-03.md).

## 5A-03 — CPython and yt-dlp Android runtime

Build on Ubuntu 24.04 x86_64 with the exact Python, native-source, recipe,
package, and Android toolchain pins in the [Gate 5A lock](engine-sources.md#gate-5a-android-python-runtime-lock--owner-approved-2026-11-22).
Use NDK r30 (`30.0.16248370`) and Android API 24 for the runtime target
`aarch64-linux-android`; keep SDK API 36 for the application. Install the
pinned SDK Command-Line Tools `22.0` and expose a `latest` path alias to that
same versioned directory because CPython's helper looks up `cmdline-tools/latest`.
Do not install a moving SDK tools version to satisfy that path.

For each native dependency, check out the exact
[`cpython-android-source-deps`](https://github.com/beeware/cpython-android-source-deps)
recipe tag and commit from the lock, apply its listed patch files, and build
from the corresponding pinned upstream source archive. Patch both upstream
NDK environment pins to r30. Place only the resulting source-built archives
under CPython's `cross-build/downloads/` using the exact filenames its pinned
helper expects; its downloader reuses a matching cached filename. The source
recipes' prebuilt GitHub release archives are not allowed as build inputs.
5A-03 must record the exact recipe commands, generated filenames, patches,
and output hashes before running CPython's package helper.

In the extracted CPython `3.14.10` source root, run the official helper's
documented discrete steps in this order after the locked dependencies are
cached. The triplet-specific `build` dispatcher does not configure the build
Python before it configures the Android host.

```bash
./android.py configure-build
./android.py make-build
./android.py configure-host aarch64-linux-android
./android.py make-host aarch64-linux-android
env -u STRIP ./android.py package aarch64-linux-android
```

The CPython helper's package step recomputes its Android tool environment and
expects `STRIP` in the returned mapping. The runtime driver temporarily unsets
the previously exported `STRIP` for this command so the helper includes it.

The helper writes package outputs beneath
`cross-build/aarch64-linux-android/dist`. Package only the pinned Python
sources, yt-dlp `2026.08.19`, EJS `0.8.0`, and the default Python dependencies
listed in the lock. Build those package sources against the embedded runtime;
install from the verified local artifacts without allowing `pip` to resolve
or download unpinned dependencies. The EJS source build invokes npm, so use
the pinned Node.js `24.22.0` / npm `11.19.1` host tools. Keep the JNI
entrypoint behind `AndroidEnginePackage`; Rust remains the queue owner. 5A-03
records the resulting runtime/APK size, ABI and ELF dependencies, package
hashes, notices, and source/build bundle. No Android APK may be shared before
the Gate 5A source, build-input, notice, and transitive-dependency checks pass.

Run the repository driver on the pinned Ubuntu host with
`pwsh -NoProfile -File scripts/gate-5a/verify.ps1 -Case python-runtime`.
It verifies each source archive, recipe tag/commit, and the NDK r30 patches;
source-builds the six native inputs; places only those outputs in
`cross-build/downloads/`; then invokes the documented CPython helper commands
above. It installs the locked Python sources with `--no-index`, `--no-deps`,
and `--no-build-isolation`. The checksummed `pythonBuildTools` sources and
wheels provide the PEP 517 backends and their dependencies in the host build
Python; none are installed into the Android runtime. The task workflow builds
a local debug APK for packaging inspection and does not upload APKs or runtime
binaries.

The generated local-only staging tree is
`work/android/gate-5a/5a-03-cpython/android-package/`: shared libraries are
under `jniLibs/arm64-v8a/`, and the Python standard library and package sources
are under `assets/python-runtime/`. The ignored
`runtime-manifest.json` records source, native output, package, and runtime
archive hashes plus ELF dependencies. The full build log stays under the same
ignored work directory. The runtime, source-build hashes, and APK packaging
inspection are recorded in the [5A-03 evidence](gates/evidence/5a/5a-03-cpython-runtime.md).

## 5A-04 — Android arm64-v8a GPL FFmpeg 8.1.3

Run the Android arm64 FFmpeg build on Ubuntu 24.04 with the Gate 5A NDK r30
30.0.16248370 and target API 24. The exact FFmpeg, detached signature, signing
key, LAME and zlib source pins are reused from the machine-readable
[source lock](engine-sources.md). The script downloads into the ignored
work/android/gate-5a/5a-04-ffmpeg/downloads/ directory and checks each SHA-256.
It verifies FFmpeg's signature against key fingerprint
FCF986EA15E6E293A5644F10B4322F04D67658D8 before extracting any source.

The build source-builds the LAME 3.100 encoder library with its GPL-only
mpglib decoder disabled, then source-builds zlib 1.3.2. FFmpeg is cross
configured with the Android NDK Clang wrapper for aarch64-linux-android24,
static FFmpeg libraries, and an explicit minimal feature allowlist. It includes
MP3 output and libmp3lame, MP4/MOV mux and demux, MP3/AAC/Opus/Vorbis/FLAC
audio inputs, H.264/HEVC/VP8/VP9/AV1 video stream inputs, JPEG/PNG cover
processing, and aresample for MP3 encoder sample conversion plus the filters
used for cover conversion. It also enables the wrapped_avframe decoder required
by FFmpeg's lavfi color source in the runtime smoke test. The configure command
starts with --disable-everything and includes --enable-filter=aresample,
--enable-muxer=mp4, and --enable-decoder=wrapped_avframe. Network protocols,
autodetection, ffplay, unrelated codecs, and external libraries
other than LAME and zlib are disabled.

The Android build intentionally uses --enable-gpl, disables nonfree and
version-3 components, and reports GPL version 2 or later. The desktop LGPL
configurations in Gates 0B, 4A and 4B remain separate. x264 and x265 are absent:
neither source is built, and the verifier rejects their encoder
configuration or ELF dependencies.

The build recipe is scripts/gate-5a/build-ffmpeg.sh. Its exact configure
argument vector is written to the ignored ffmpeg-configure-args.txt and the
generated android-ffmpeg-manifest.json records every source hash, configure
argument, tool version, output size and SHA-256. `ffmpeg` (configured with
`--enable-small`; `ffprobe` removed in OPT-06) is a
stripped Android AArch64 PIE executable; the verifier checks the Android
linker, system-only ELF dependencies and GPL/nonfree feature macros. The
device smoke script builds and inspects an MP3, builds and remuxes an MP4, and
checks that x264/x265 encoders are absent.

The ignored relink-materials/ directory retains the exact source-built
libmp3lame.a and libz.a plus their installed headers. Their hashes are included
in the manifest, so Gate 5A-06 can carry the source-built dependencies and
relinking inputs into the Android provenance review without adding binaries
to the repository.

Run the task verifier with:

~~~powershell
powershell -NoProfile -File scripts/gate-5a/verify.ps1 -Case ffmpeg
~~~

Only the two local executables and build evidence are placed under the ignored
work directory. They are not copied into the Android project or attached to a
build, APK, commit, or release. Gate 5A-06 owns APK package provenance and
removal of the opaque Maven payloads.
