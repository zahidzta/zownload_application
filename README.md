![Zownload banner](docs/readme/zownload_banner.png)

# Zownload

Zownload is a simple, local, zero-telemetry app to download videos and audio as **MP3** or **MP4**. Just paste a link to a video or playlist, choose your format, and download in one click—no extra setup or external tools required.

![Zownload in action](docs/readme/test.gif)

## Supported platforms

- **Desktop & Mobile app:** Windows, Linux, and Android.
- **CLI (Terminal):** Windows x64, Linux x64, and macOS (Apple Silicon & Intel).
- **macOS desktop app:** No GUI build is available yet (deferred post-v1 due to lack of Mac hardware for testing). macOS users can already use the CLI via Homebrew or npm. If you would like to help create and validate a macOS desktop release, see [Contributing](#contributing).
- **iOS:** Excluded.

## Supported sites

Zownload supports hundreds of sites, including:

- YouTube & YouTube Music (tracks, albums, and playlists)
- Spotify (tracks, albums, and playlists)
- Instagram
- TikTok
- Vimeo
- Reddit
- X (Twitter)
- Twitch
- Facebook
- Bandcamp
- Dailymotion
- ...and many more.

## Download

- **Official download page:** [Download Zownload](https://zahidzta.github.io/zownload_application/)
- **GitHub Releases:** [All releases](https://github.com/zahidzta/zownload_application/releases) (`app-v<version>` for desktop/Android, `cli-v<version>` for CLI)
- **CLI package managers:** Homebrew (`brew install zahidzta/zownload/zownload`) and npm (`npm install -g @zahidzta/zownload`)

## Installation

### CLI (Windows, macOS, Linux)

Install the standalone terminal version of Zownload with a package manager:

- **Homebrew (macOS & Linux):**
  ```sh
  brew install zahidzta/zownload/zownload
  ```
  *(or `brew tap zahidzta/zownload && brew install zownload`)*

- **npm (Windows, macOS & Linux — requires Node.js 18+):**
  ```sh
  npm install -g @zahidzta/zownload
  ```

- **Direct binaries:** Download `zownload-cli-<platform>` from [GitHub Releases](https://github.com/zahidzta/zownload_application/releases) (`cli-v<version>`).

**CLI usage:**

```sh
# Full interactive mode (prompts for URL, then arrow keys + Enter for format and quality)
zownload

# Analyze a URL and prompt for format and quality
zownload "https://..."

# Analyze a URL with audio or video preselected (prompts only for quality)
zownload "https://..." audio
zownload "https://..." video

# Save to a specific output folder (defaults to current working directory)
# Playlists prompt whether to save as a folder or a .zip archive
zownload "https://...playlist..." -o ./downloads

# Check, install, or update local engine binaries
zownload engine status
zownload engine install
zownload engine update
```

> **First run:** The first time you run `zownload`, it automatically downloads and SHA-256 verifies the required local engine components (`yt-dlp`, `ffmpeg`, and `QuickJS`) once if they are not already present (reusing an installed Zownload Desktop engine read-only when available). Subsequent runs start immediately; you can also check, install, or update them manually anytime with `zownload engine status|install|update`.

### Windows x64 (Windows 10 1803+ / Windows 11)

Download one installer from [GitHub Releases](https://github.com/zahidzta/zownload_application/releases):

- **`Zownload_<version>_x64-setup.exe`** (NSIS installer — recommended for most users).
- **`Zownload_<version>_x64_en-US.msi`** (WiX installer — for managed/enterprise deployments).

Notes and warnings:

- **Windows SmartScreen:** Release installers are unsigned. If Microsoft Defender SmartScreen warns, choose **More info** → **Run anyway** if you verified the download comes from the official GitHub Releases page.
- **Windows 11 Smart App Control:** Because Zownload does not currently have a code-signing certificate, Windows 11's **Smart App Control** may block the installer or `zownload.exe` (CLI). To allow it, disable Smart App Control in **Windows Security → App & browser control → Smart App Control settings → Off**.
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

## Contributing

Contributions are welcome! To get started quickly:

- **Architecture & contributor guide:** Read [architecture.md](architecture.md) — or pass [architecture.md](architecture.md) directly to your favorite AI coding assistant — to understand the project layout, contracts, desktop/Android engines, and test commands so you can start building right away.
- Build environment and pinned versions: [docs/toolchain.md](docs/toolchain.md)
- Engine build recipes: [docs/engine-builds.md](docs/engine-builds.md)
- macOS packaging scripts: `scripts/macos-release/`

### macOS checks (disabled by default)

Because a macOS build is deferred post-v1 (lack of Mac hardware for testing), **macOS CI checks are disabled for automatic `push` and `pull_request` triggers** and must be activated manually:

- **Run once via GitHub UI:** Open **Actions → `Gate 4B macOS runtime` → Run workflow** and choose your branch (see [.github/workflows/gate-4b-runtime.yml](.github/workflows/gate-4b-runtime.yml)).
- **Run once via GitHub CLI:** `gh workflow run gate-4b-runtime.yml --ref <branch>` (or trigger [.github/workflows/macos-release.yml](.github/workflows/macos-release.yml) for macOS `.dmg`/`.app` packaging checks).
- **Re-enable automatic CI:** Add `push:` and/or `pull_request:` under `on:` in [.github/workflows/gate-4b-runtime.yml](.github/workflows/gate-4b-runtime.yml) (see [architecture.md](architecture.md#5-ci-workflows--macos-checks-disabled-by-default) for full details and remaining macOS release touchpoints).

## Privacy and legal notice

- **Zero telemetry:** Zownload collects no analytics, crash reports, or usage data. Everything stays locally on your device.
- **Copyright and terms of service:** Respect copyright law and each website's terms of service when downloading media.

## License, third-party notices, and compliance releases

- **License:** Zownload is licensed under **GPL-3.0-or-later**; see [LICENSE](LICENSE).
- **Third-party notices and build recipes:** See [docs/THIRD-PARTY-NOTICES.md](docs/THIRD-PARTY-NOTICES.md), [docs/engine-sources.md](docs/engine-sources.md), and [docs/engine-builds.md](docs/engine-builds.md) for bundled components (`yt-dlp`, `yt-dlp-ejs`, `FFmpeg`, `LAME`, `zlib`, `QuickJS`, `CPython`) and dependency audits.
- **Compliance releases:** Each release `app-v<version>` has a matching **`compliance-v<version>`** release on [GitHub Releases](https://github.com/zahidzta/zownload_application/releases) with full notices, build recipes, corresponding source archives, and `SHA256SUMS.txt`.

## Support

For troubleshooting and log locations, see [docs/SUPPORT.md](docs/SUPPORT.md).
