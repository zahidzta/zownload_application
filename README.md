# Zownload

Zownload is a local, zero-telemetry MP3 and MP4 downloader built with **Tauri 2**, **React**, **TypeScript**, and **Rust**, powered by bundled **yt-dlp**, **FFmpeg**, and **QuickJS**. Paste a video or playlist URL, pick MP3 or MP4, and download in one click with no terminal or extra dependencies.

**Supported v1 platforms:** **Windows x64**, **Linux x64**, and **Android (`arm64-v8a`)**.

**Deferred / excluded:** **macOS** is deferred post-v1 (no Mac testing hardware available for v1 validation); **iOS** is excluded.

**Official distribution:** Zownload is distributed exclusively through [GitHub Releases](https://github.com/zahidzta/zownload_application/releases) (`app-v<version>`).

![Zownload desktop interface](docs/design/desktop/main-input.png)

## Supported platforms and installation

### Windows x64 (Windows 10 1803+ / Windows 11)

Download one installer from [GitHub Releases](https://github.com/zahidzta/zownload_application/releases):

- **`Zownload_<version>_x64-setup.exe`** (NSIS installer — recommended for most users).
- **`Zownload_<version>_x64_en-US.msi`** (WiX installer — for managed/enterprise deployments).

Notes and warnings:

- **Windows SmartScreen:** Release installers are unsigned. If Microsoft Defender SmartScreen warns, choose **More info** → **Run anyway** if you verified the download comes from the official GitHub Releases page.
- **WebView2 Runtime:** If Microsoft Edge WebView2 Runtime is not already installed on your PC, the installer uses Microsoft's bootstrapper to fetch it, so an Internet connection is required during that step.
- **App updates:** Both `.exe` and `.msi` builds check GitHub Releases and verify updates via Zownload's signed in-app updater (`latest.json` + Minisign `.sig`).

### Linux x64 (Ubuntu 24.04 LTS baseline; tested on Debian 13.7 and Fedora 45)

Download one package from [GitHub Releases](https://github.com/zahidzta/zownload_application/releases):

- **`Zownload_<version>_amd64.AppImage`** (portable, recommended):
  1. In your file manager, open **Properties → Permissions** and allow executing the file as a program (or run `chmod +x Zownload_<version>_amd64.AppImage`), then launch it.
  2. **FUSE 2 requirement:** Some distributions (including Ubuntu 22.04+ / 24.04) do not preinstall `libfuse.so.2`. If the AppImage refuses to start because `libfuse.so.2` is missing, install your distribution's FUSE 2 package (for example `libfuse2t64` on Ubuntu 24.04 / Debian 13, or `fuse-libs` on Fedora) and launch it again.
  3. **App updates:** AppImage installations update in-app via signed Minisign `.sig` verification.
- **`Zownload_<version>_amd64.deb`** (Debian / Ubuntu):
  1. Double-click the `.deb` in your graphical software center (or install with `sudo apt install ./Zownload_<version>_amd64.deb`) and approve the administrator prompt.
  2. **App updates:** When a newer release is published, Zownload notifies you with a direct download link to the matching `.deb` package; download and install it with administrator approval.

### Android (`arm64-v8a`, Android 10 / API 29+ required)

Download the single **`Zownload_<version>_arm64-v8a.apk`** from [GitHub Releases](https://github.com/zahidzta/zownload_application/releases) in your mobile browser:

- **Architecture & OS requirement:** Only `arm64-v8a` devices running **Android 10 (API 29) or newer** are supported in v1 (required for zero-permission MediaStore public `Downloads` output and Storage Access Framework custom folders). Non-ARM64 devices and `.aab` / Play Store bundles are not distributed.
- **Install unknown apps:** Enable **Install unknown apps** once for your browser or file manager when Android prompts.
- **Google Play Protect warning:** Because the APK is distributed outside Google Play, Play Protect may show an unrecognized-app warning; choose **More details** → **Install anyway** if you trust the official GitHub Release.
- **Same-keystore upgrade rule:** All official release APKs are signed with the same release certificate (`SHA-256: b2260319c0cad655bc1e13646005569966ba28ef307c685182fecdd85ab1d86b`). In-place updates fail if you mix builds signed with a different key.
- **App updates:** In Settings (and at most once every 24 hours), Zownload checks GitHub Releases and shows **Download new APK** (**Descargar nuevo APK**) when a newer stable release is available, opening the verified `https://` APK link in your browser.

### macOS (deferred post-v1)

macOS builds (`.dmg` / `.app.tar.gz`) are **deferred post-v1** because no Mac testing hardware is currently available to validate installation and updates. Dormant macOS build scripts remain in the repository for future work.

## Privacy and legal notice

- **Zero telemetry:** Zownload sends zero analytics, crash reports, or usage telemetry. Your download history, settings, queue database, and redacted diagnostic logs stay locally on your device.
- **Copyright and terms of service:** Respect copyright law and each website's terms of service when downloading media. Users are responsible for ensuring their downloads comply with applicable laws and site terms.

## License, third-party notices, and compliance releases

- **License:** Zownload source code (from task `0C-01B` onward) is licensed under **GPL-3.0-or-later**; see [LICENSE](LICENSE). Earlier MIT-licensed commits remain under MIT for recipients of those versions.
- **Third-party notices and build recipes:** See [docs/THIRD-PARTY-NOTICES.md](docs/THIRD-PARTY-NOTICES.md), [docs/engine-sources.md](docs/engine-sources.md), and [docs/engine-builds.md](docs/engine-builds.md) for bundled components (`yt-dlp`, `yt-dlp-ejs`, `FFmpeg`, `LAME`, `zlib`, `QuickJS`, `CPython`), transitive dependency audits (`npm`, `Cargo`, `Android`), and Microsoft runtime notes.
- **Dedicated compliance releases:** Every app release `app-v<version>` keeps strictly to the 10 v1 app assets and links to a matching compliance release **`compliance-v<version>`** on [GitHub Releases](https://github.com/zahidzta/zownload_application/releases) containing verbatim notices, build/relinking recipes, corresponding source archives, and `SHA256SUMS.txt`.

## Support and troubleshooting

For local log file paths, redaction details, and platform troubleshooting, see [docs/SUPPORT.md](docs/SUPPORT.md).
