# Zownload

Zownload is an in-progress local media downloader built with Tauri, React, and Rust. The application is not ready for a public release.

**Android builds are experimental and are not distributed.**

## Windows installation

When a Windows release is available, download it from [GitHub Releases](https://github.com/zahidzta/zownload_application/releases). Most users should choose the NSIS `*-setup.exe`; managed environments may use the WiX `.msi`. These installers are unsigned, so if Windows SmartScreen warns, choose **More info** and then **Run anyway** if you trust the download.

The installer uses Microsoft's WebView2 bootstrapper. If the WebView2 Runtime is not already present, an Internet connection is required during installation so the bootstrapper can download it.

## Linux x86_64 installation

When a Linux release is available, choose one of its two packages from [GitHub Releases](https://github.com/zahidzta/zownload_application/releases):

- **AppImage (portable):** Download `Zownload_<version>_amd64.AppImage`. In the file manager, open **Properties → Permissions**, allow the file to run as a program, then double-click it. If your distribution reports that `libfuse.so.2` is missing, install its FUSE 2 compatibility package (`libfuse2t64` on Ubuntu 24.04) through the distribution's package manager and open the AppImage again.
- **Debian package (Ubuntu/Debian):** Download `Zownload_<version>_amd64.deb`, double-click it, and install it through the graphical software installer. Approve the administrator prompt when asked.

For a later app release, the AppImage uses Zownload's in-app updater. A `.deb` installation instead shows a link to the matching new `.deb`; download it and install it through the graphical installer, approving its administrator prompt. The unpublished 0.0.1 draft has no earlier version, so an actual upgrade has not yet been verified.

## macOS installation

Choose the DMG for your Mac: `Zownload_<version>_aarch64.dmg` is for Apple Silicon and `Zownload_<version>_x86_64.dmg` is for Intel. Open the DMG and drag Zownload to Applications. The app is not Apple-signed or notarized. After trying to open it, go to **Apple menu → System Settings → Privacy & Security**, then choose **Open Anyway** for Zownload and confirm the prompt. Recent macOS versions do not allow bypassing this warning with right-click → Open.

Tauri's updater uses a separate signed `.app.tar.gz` archive. The DMG is for installation; the updater archive and its `.sig` file are not manual installers.

## Android installation

Android builds remain local until the [5A-06 package provenance review](docs/gates/evidence/5a/5a-06-package-provenance.md) distribution blocker is explicitly closed. When an Android release is published on [GitHub Releases](https://github.com/zahidzta/zownload_application/releases):

- Download the single `Zownload_<version>_arm64-v8a.apk` asset in the browser (`arm64-v8a` Android 10 / API 29+ only; non-ARM64 devices are unsupported in v1, and no `.aab` or app-store package is distributed).
- Allow **Install unknown apps** once for your browser or file manager when Android prompts.
- If Google Play Protect warns that the app is unrecognized, choose **More details** → **Install anyway** if you trust the download.
- In Settings, Zownload checks GitHub Releases at most once per 24 hours and shows **Download new APK** (**Descargar nuevo APK**) when a newer stable release is available, opening the verified `https://` APK link in your browser (there is no silent background self-install).
- **Same-keystore requirement:** All release APKs must be signed with the same keystore (`SHA-256: b2260319c0cad655bc1e13646005569966ba28ef307c685182fecdd85ab1d86b`); installing an APK signed with a different key fails in-place updates. Keep an offline backup of the release keystore outside the repository.

## Legal notice

Respect copyright and each website's terms of service when downloading media.

## Licence

Zownload source from this change onward is licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE) for the unmodified GPLv3 text and [third-party notices](docs/THIRD-PARTY-NOTICES.md) for dependencies and engine components, which retain their own licences.

Copies of the repository's earlier MIT-licensed history remain available under the MIT terms to people who received those versions. This change does not revoke those grants.
