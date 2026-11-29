<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 6A-06 Evidence — Visual Asset Audit, Responsive Consistency, and Physical-Device Android Review

## Visual Asset Audit

1. **Web favicon deduplication (`index.html`, `src/assets/zownload-icon.png`):**
   - Removed the duplicate `public/zownload-icon.png` (`256×256`, `39,066` B) and updated `index.html` to reference `/src/assets/zownload-icon.png` directly so Vite emits a single hashed icon asset in `dist/assets/` (`dist/index.html` links `/assets/zownload-icon-*.png`).
2. **Desktop & cross-platform icon inventory (`src-tauri/icons/`):**
   - Verified `32x32.png` (`32×32`), `64x64.png` (`64×64`), `128x128.png` (`128×128`), `128x128@2x.png` (`256×256`), `icon.png` (`512×512`), `icon.ico`, `icon.icns`, and Windows Store PNGs (`Square30x30Logo.png` through `Square310x310Logo.png`, `StoreLogo.png`).
   - Removed the unused untracked `src-tauri/icons/ios/` directory (iOS is excluded in v1 per `PROJECT.md:37`).
3. **Android launcher, adaptive icon, and notification small icon (`src-tauri/gen/android/app/src/main/res/`, `src-tauri/icons/android/`):**
   - Synced `src-tauri/icons/android/` with the updated `2026-11-28` mipmaps and adaptive icon XMLs in `src-tauri/gen/android/app/src/main/res/` (`mipmap-mdpi` 48×48 / 108×108 foreground, `mipmap-hdpi` 72×72 / 162×162, `mipmap-xhdpi` 96×96 / 216×216, `mipmap-xxhdpi` 144×144 / 324×324, `mipmap-xxxhdpi` 192×192 / 432×432, `mipmap-anydpi-v26/ic_launcher*.xml`, `values/ic_launcher_background.xml`).
   - Confirmed `DownloadForegroundService.kt` uses `android.R.drawable.stat_sys_download` as the foreground-service small icon.
4. **Confirmed design references (`docs/design/README.md`):**
   - Verified all nine indexed screenshots (`desktop/` 6 files, `mobile/` 3 files) match their recorded dimensions via `scripts/check-design.ps1` and none are bundled into `src/assets/` or `dist/`.

## Responsive `en`/`es` Consistency

- Added `tests/interactive/responsiveVisuals.test.tsx` verifying every screen and card (`AppView` Main/Settings, `SinglePreview`, `PlaylistPreview`, `QueueCard`, `HistoryCard`, `NotificationCard`) across `en` and `es` preserves `>= 44 px` hit-target classes (`min-h-11` / `min-h-12` / `min-h-14`), non-empty accessible names, and wrapping guards (`min-w-0`, `break-all`, `wrap-break-word`, `flex-wrap`).

## Physical-Device Android Verification (`OnePlus BE2011` / `b1c28e0d`)

- **Device & build tested:** `OnePlus BE2011` (`b1c28e0d`, Android 10 / API 29, `720×1600`, `280 dpi`, scale `1.75 px/dp`), upgraded in-place via `adb -s b1c28e0d install -r` with the locally signed release APK (`versionCode 4`, `versionName 0.0.4`, `targetSdk 36`).
- **Responsive `en`/`es` visual inspection:** Captured Main Input and Settings (including `FR-62` Developer information) in both `en` and `es` (`work/gate-6a/6a-06/`). Confirmed dark-theme layout, `flex-wrap` stacking of Spanish engine buttons (`Buscar actualización del motor` / `Actualizar motor`), and zero text clipping or horizontal overflow.
- **`FR-62` external link handoff & strict CSP:** Tapping `zahidzta` in Settings opened `https://github.com/zahidzta` in the external Android app (`logcat`: `Zownload6A: OPEN_DEVELOPER_URL url=https://github.com/zahidzta`, window focus moved to `com.github.android/.main.MainActivity`). Returning to Zownload kept Settings active without WebView navigation. `adb -s b1c28e0d logcat -d` recorded zero CSP or console errors.
- **Touch targets & Android accessibility node tree (`uiautomator dump`):**
  - Header controls: `Go to home` (`149.7×45.1 dp`), `Switch to Spanish` / `Cambiar a inglés` (`71.4×45.1 dp` / `70.3×45.1 dp`), `Settings` / `Configuración` (`45.1×45.1 dp`).
  - Form & Settings controls: URL `EditText` (`314.3×45.1 dp`), `Convert`/`Convertir` (`314.3×45.1 dp`), `Back to downloads` (`45.1×45.1 dp`), `Language` select (`330.3×46.3 dp`), `Choose folder` (`134.3×46.3 dp` / `132.0×45.7 dp`), `Use system Downloads` (`201.1×46.3 dp` / `233.1×45.7 dp`), `Check engine update` (`183.4×45.1 dp` / `254.3×46.3 dp`), `Update engine` (`137.1×45.1 dp` / `152.0×46.3 dp`), `zahidzta` link (`82.3×46.3 dp`), and repository link (`316.0×46.3 dp`).
  - Note: `<input type="checkbox">` (`21.1×22.3 dp` visual indicator) and `sr-only` `<input type="radio">` (`1.7×1.7 dp` / `3.4×1.7 dp` DOM node) sit inside `min-h-11` (`>= 44 dp`) `<label>` hit targets. `enabled_accessibility_services` on `BE2011` was empty during the ADB session, so live Android accessibility tree labels (`text`/`content-desc`) and DOM ARIA checks were verified programmatically while interactive human TalkBack swipe testing remains optional for final owner review.
- **WebView Back / predictive Back (`targetSdk 36`):**
  - Pressing Android system Back (`keyevent 4`) while Settings was open returned in-app to Main Input (`zownload-after-back.xml`). Pressing Back on Main Input root (`setCanGoBack(false)`) handed Back cleanly to Android without trapping navigation.
  - Because `BE2011` runs Android 10 (API 29), functional `OnBackPressedCallback` WebView Back (`targetSdk 36` in `MainActivity.kt`) was verified live; OS-level Android 14+ predictive-Back animation requires an API 34+ physical device.

## Verification (`V5`)

- Command: `powershell -NoProfile -File scripts/gate-6a/verify.ps1 -Case visuals-device`
- `scripts/check-design.ps1`: 9/9 tracked design screenshots verified with matching dimensions.
- `npm run build`: passed (`tsc --noEmit && vite build`), single bundled favicon emitted in `dist/assets/zownload-icon-*.png` and linked in `dist/index.html`.
- `npm run test:ui`: 16 test files passed, 81 tests passed (including `tests/interactive/responsiveVisuals.test.tsx`).
- Icon/asset audit: desktop/Android PNG dimensions, adaptive icons, notification small icon, absence of `public/zownload-icon.png` and `src-tauri/icons/ios/`, and byte-for-byte parity between `src-tauri/icons/android/` and `src-tauri/gen/android/app/src/main/res/` passed.
