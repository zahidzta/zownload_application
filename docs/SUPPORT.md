<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Zownload Support and Troubleshooting

## Local Diagnostics and Privacy

Zownload collects **zero telemetry**. Nothing leaves your device automatically.

When diagnosing errors locally, Zownload writes rotating plain-text diagnostics
to `<app_data>/logs/zownload.log`:

- **Rotation:** Up to **3 files × 2 MiB** (`zownload.log`, `zownload.log.1`, `zownload.log.2`), capped at 4,096 characters per log line.
- **Automatic redaction:** Before writing any log entry, Zownload redacts URL credentials (`http(s)://[REDACTED]@...`), `Bearer`/`Basic` auth headers, 28 sensitive key names (`token`, `cookie`, `password`, `secret`, `api_key`, `keystore_password`, `private_key`, etc.), 5 CLI authentication flags (`--cookies`, `--cookies-from-browser`, `--password`, `--username`, `--netrc-location`), and newline/control-character log injection.

### Exact Local Log Paths

| Platform | Exact Log Path (`<app_data>/logs/zownload.log`) | Notes |
|---|---|---|
| **Windows x64** | `%LOCALAPPDATA%\com.zownload.app\logs\zownload.log` | Resolves to `C:\Users\<username>\AppData\Local\com.zownload.app\logs\zownload.log` (**Local**, not Roaming `%APPDATA%`). |
| **Linux x64** | `$XDG_DATA_HOME/com.zownload.app/logs/zownload.log` | Defaults to `~/.local/share/com.zownload.app/logs/zownload.log` when `XDG_DATA_HOME` is unset. |
| **Android (`arm64-v8a`)** | `/data/user/0/com.zownload.app/logs/zownload.log` | Also symlinked at `/data/data/com.zownload.app/logs/zownload.log` (directly under `logs/`, not `files/logs/`). Non-rooted retail devices cannot browse app-private storage in standard file managers; capture logs via `adb logcat` (or `adb shell run-as com.zownload.app` on debug builds). |

## Platform Troubleshooting

### Windows x64

- **SmartScreen says "Windows protected your PC":** Release installers are unsigned. Choose **More info** → **Run anyway** after confirming the file came from the official GitHub Releases page.
- **Installer asks for Internet / WebView2:** Zownload uses Microsoft Edge WebView2 Runtime. If WebView2 is missing on your system, the installer runs Microsoft's WebView2 bootstrapper and requires Internet connectivity for that step.
- **Antivirus or Smart App Control quarantines the engine:** Zownload executes verified copies of `yt-dlp.exe`, `ffmpeg.exe`, and `qjs.exe` from `%LOCALAPPDATA%\com.zownload.app\engine\`. If security software blocks them, restore from quarantine or reinstall the package.

### Linux x64

- **AppImage fails with `dlopen(): error loading libfuse.so.2`:** Install FUSE 2 compatibility for your distribution (`sudo apt install libfuse2t64` on Ubuntu 24.04 / Debian 13, `sudo apt install libfuse2` on older Ubuntu/Debian, or `sudo dnf install fuse-libs` on Fedora) and make sure the `.AppImage` has execute permission (`chmod +x`).
- **`.deb` install asks for a password or does not auto-update in-app:** Installing `.deb` packages requires administrator privileges. By design (`FR-75`), `.deb` installations do not run silent background upgrades; when an update appears, follow the direct `.deb` download link and install it through your software center or `sudo apt install`.

### Android (`arm64-v8a`)

- **"App not installed" or conflict error during upgrade:**
  1. Confirm your device is `arm64-v8a` running **Android 10 (API 29) or newer**.
  2. Confirm the APK came from the official GitHub Release signed with the pinned release certificate (`SHA-256: b2260319c0cad655bc1e13646005569966ba28ef307c685182fecdd85ab1d86b`). Mixing debug or differently signed APKs prevents in-place upgrades.
- **Browser blocks APK download or Play Protect warns:** Allow **Install unknown apps** once for your browser/file manager, and if Play Protect prompts, tap **More details** → **Install anyway**.
- **Downloads pause or stop after swiping the app away:** Pressing **Home** keeps active downloads running in the foreground service, whereas swiping Zownload out of Android **Recents** intentionally cancels active downloads and stops the foreground service. Reopening Zownload restores interrupted items as **Paused** so you can tap **Continue**.
- **Custom output folder:** By default on API 29+, files save to public **Downloads** via MediaStore. You can pick a custom folder in **Settings** via Android's folder picker (SAF) or reset back to system Downloads.

## Downloads, Queue, and Engine Updates

- **Interrupted items never auto-resume:** Closing the desktop window or terminating the app persists active queue items as **Paused** (preserving `.part` files on desktop) so work only resumes when you click **Continue**.
- **URL with both a video and a playlist parameter:** Zownload treats URLs containing a specific video ID as a single-item download to prevent unintended bulk playlist downloads; paste a pure playlist URL to download an entire playlist.
- **yt-dlp update reverted to bundled version:** If a newly updated `yt-dlp` crashes or fails its health check during probation, Zownload automatically reverts to the bundled baseline, records the broken tag so automatic daily checks skip it, and explains the revert in **Settings**. You can still retry manually later from **Settings**.

## Reporting a Bug

When opening a [GitHub Issue](https://github.com/zahidzta/zownload_application/issues), please include:

1. Zownload version (shown in **Settings → Developer information**) and installer format (`.exe`, `.msi`, `.AppImage`, `.deb`, or `.apk`).
2. Operating system / distribution / Android API version.
3. Exact steps to reproduce and whether it affects a single URL or a playlist (with ZIP on/off).
4. Relevant redacted lines from `<app_data>/logs/zownload.log` (never paste private cookies or account tokens).
