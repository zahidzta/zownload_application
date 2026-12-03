# SPDX-License-Identifier: GPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 zahidzta

param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('a11y', 'diagnostics', 'performance', 'i18n', 'visuals-device', 'checkpoint')]
    [string]$Case
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path

function Assert-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) { throw $Message }
}

if ($Case -eq 'a11y') {
    $stylesPath = Join-Path $root 'src\styles.css'
    $stylesText = Get-Content -LiteralPath $stylesPath -Raw -Encoding UTF8
    Assert-True ($stylesText -notmatch '--color-text-muted:\s*#737373') `
        'src/styles.css still uses low-contrast #737373 for --color-text-muted.'
    Assert-True ($stylesText -match '@media\s*\(\s*prefers-reduced-motion\s*:\s*reduce\s*\)') `
        'src/styles.css is missing @media (prefers-reduced-motion: reduce).'
    Assert-True (Test-Path -LiteralPath (Join-Path $root 'tests\interactive\accessibility.test.tsx') -PathType Leaf) `
        'Missing tests/interactive/accessibility.test.tsx.'

    Push-Location $root
    try {
        & npm.cmd run build
        Assert-True ($LASTEXITCODE -eq 0) "npm run build failed with exit code $LASTEXITCODE."

        & npm.cmd run test:ui
        Assert-True ($LASTEXITCODE -eq 0) "npm run test:ui failed with exit code $LASTEXITCODE."

        $uiTests = @(
            'tests/ui/header.test.mjs',
            'tests/ui/i18n.test.mjs',
            'tests/ui/navigation.test.mjs',
            'tests/ui/primitives.test.mjs',
            'tests/ui/shell.test.mjs',
            'tests/ui/transport.test.mjs'
        )
        & node --test --test-concurrency=1 @uiTests
        Assert-True ($LASTEXITCODE -eq 0) "node --test UI suite failed with exit code $LASTEXITCODE."
    }
    finally {
        Pop-Location
    }

    Write-Output 'PASS: Gate 6A V1 accessibility baseline (contrast, keyboard, Escape, focus, ARIA, reduced-motion) passed.'
}
elseif ($Case -eq 'diagnostics') {
    Push-Location $root
    try {
        & cargo fmt --check --manifest-path src-tauri/Cargo.toml
        Assert-True ($LASTEXITCODE -eq 0) "cargo fmt --check failed with exit code $LASTEXITCODE."

        $hasWinResources = Test-Path -LiteralPath (Join-Path $root 'src-tauri\resources\windows-engine\yt-dlp_win.zip') -PathType Leaf
        $hadTauriConfig = Test-Path Env:TAURI_CONFIG
        $prevTauriConfig = $env:TAURI_CONFIG
        if (-not $hasWinResources) {
            $env:TAURI_CONFIG = '{"bundle":{"resources":null}}'
        }
        try {
            $prevPref = $ErrorActionPreference
            $ErrorActionPreference = 'Continue'
            $diagTestOut = ((& cargo test --manifest-path src-tauri/Cargo.toml diagnostics::tests 2>&1 | ForEach-Object { "$_" }) -join [Environment]::NewLine)
            $diagExit = $LASTEXITCODE
            $ErrorActionPreference = $prevPref
            Write-Output $diagTestOut
            Assert-True ($diagExit -eq 0) "cargo test diagnostics::tests failed with exit code $diagExit."
            Assert-True ($diagTestOut -match '3 passed') 'Expected 3 passing diagnostics::tests.'

            & cargo test --manifest-path src-tauri/Cargo.toml
            Assert-True ($LASTEXITCODE -eq 0) "cargo test failed with exit code $LASTEXITCODE."
        }
        finally {
            if (-not $hasWinResources) {
                if ($hadTauriConfig) { $env:TAURI_CONFIG = $prevTauriConfig } else { Remove-Item Env:TAURI_CONFIG -ErrorAction SilentlyContinue }
            }
        }

        $ndkHome = Join-Path $env:LOCALAPPDATA 'Android\Sdk\ndk\30.0.16248370'
        if (Test-Path -LiteralPath $ndkHome -PathType Container) {
            $ndkPrebuilt = if ($env:OS -eq 'Windows_NT') { 'windows-x86_64' } else { 'linux-x86_64' }
            $clangSuffix = if ($env:OS -eq 'Windows_NT') { '.cmd' } else { '' }
            $arSuffix = if ($env:OS -eq 'Windows_NT') { '.exe' } else { '' }
            $ndkBin = Join-Path $ndkHome "toolchains\llvm\prebuilt\$ndkPrebuilt\bin"
            $env:CC_aarch64_linux_android = Join-Path $ndkBin "aarch64-linux-android24-clang$clangSuffix"
            $env:CXX_aarch64_linux_android = Join-Path $ndkBin "aarch64-linux-android24-clang++$clangSuffix"
            $env:AR_aarch64_linux_android = Join-Path $ndkBin "llvm-ar$arSuffix"
            $env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = $env:CC_aarch64_linux_android

            & cargo check --manifest-path src-tauri/Cargo.toml --target aarch64-linux-android
            Assert-True ($LASTEXITCODE -eq 0) "Android cargo check failed with exit code $LASTEXITCODE."
        }

        & npm.cmd run build
        Assert-True ($LASTEXITCODE -eq 0) "npm run build failed with exit code $LASTEXITCODE."
    }
    finally {
        Pop-Location
    }

    # Strict CSP validation
    $tauriConf = Get-Content -LiteralPath (Join-Path $root 'src-tauri\tauri.conf.json') -Raw | ConvertFrom-Json
    $csp = [string]$tauriConf.app.security.csp
    Assert-True (-not [string]::IsNullOrWhiteSpace($csp)) 'app.security.csp must not be null or empty.'
    foreach ($required in @(
        "default-src 'self'",
        "script-src 'self'",
        "connect-src",
        "ipc:",
        "http://ipc.localhost",
        "img-src",
        "https:",
        "object-src 'none'",
        "frame-ancestors 'none'"
    )) {
        Assert-True ($csp.Contains($required)) "Strict CSP is missing required directive fragment: $required"
    }
    Assert-True ($csp -notmatch "unsafe-eval|\*") 'Strict CSP must not allow unsafe-eval or wildcard *.'
    Assert-True ($csp -notmatch "script-src[^;]*unsafe-inline") 'Strict CSP must not allow unsafe-inline in script-src.'

    # Static zero-telemetry and no-outbound-fetch audit
    $bannedTelemetry = '(?i)\b(sentry|posthog|mixpanel|amplitude|segmentio|google-analytics|gtag|googletagmanager|firebase|crashlytics|bugsnag|datadog|plausible|matomo|newrelic|rollbar|raygun|appcenter|flurry|umami|sendBeacon)\b|@segment/|clarity\.ms'
    $scanTargets = @(
        (Join-Path $root 'package.json'),
        (Join-Path $root 'index.html'),
        (Join-Path $root 'src-tauri\Cargo.toml'),
        (Join-Path $root 'src-tauri\gen\android\app\build.gradle.kts')
    )
    $scanDirs = @(
        (Join-Path $root 'src'),
        (Join-Path $root 'shared'),
        (Join-Path $root 'src-tauri\src'),
        (Join-Path $root 'src-tauri\gen\android\app\src\main\java\com\zownload\app')
    )
    foreach ($dir in $scanDirs) {
        if (Test-Path -LiteralPath $dir -PathType Container) {
            $scanTargets += @(Get-ChildItem -LiteralPath $dir -File | Select-Object -ExpandProperty FullName)
        }
        if ($dir -eq (Join-Path $root 'src') -or $dir -eq (Join-Path $root 'shared') -or $dir -eq (Join-Path $root 'src-tauri\src')) {
            $scanTargets += @(Get-ChildItem -LiteralPath $dir -Recurse -File | Select-Object -ExpandProperty FullName)
        }
    }
    $scanTargets = @($scanTargets | Select-Object -Unique)
    foreach ($file in $scanTargets) {
        if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { continue }
        $ext = [System.IO.Path]::GetExtension($file)
        if ($ext -notin @('.ts', '.tsx', '.js', '.mjs', '.rs', '.kt', '.json', '.toml', '.kts', '.html', '.css')) { continue }
        $content = Get-Content -LiteralPath $file -Raw -Encoding UTF8
        Assert-True ($content -notmatch $bannedTelemetry) "Banned telemetry/analytics token found in $file"
    }

    $srcFiles = @(Get-ChildItem -LiteralPath (Join-Path $root 'src') -Recurse -File -Include *.ts,*.tsx)
    foreach ($file in $srcFiles) {
        $content = Get-Content -LiteralPath $file.FullName -Raw -Encoding UTF8
        Assert-True ($content -notmatch '\bfetch\s*\(|XMLHttpRequest|new\s+WebSocket|new\s+EventSource') `
            "Disallowed browser network API found in $($file.FullName)"
    }

    foreach ($preview in @('src\components\SinglePreview.tsx', 'src\components\PlaylistPreview.tsx')) {
        $previewText = Get-Content -LiteralPath (Join-Path $root $preview) -Raw -Encoding UTF8
        Assert-True ($previewText.Contains('referrerPolicy="no-referrer"')) "$preview must keep referrerPolicy=`"no-referrer`" on remote thumbnails."
    }

    foreach ($prodFile in @(
        'src-tauri\src\lib.rs',
        'src-tauri\src\commands\mod.rs',
        'src-tauri\src\engine\queue.rs',
        'src-tauri\src\engine\android.rs',
        'src-tauri\src\engine\android_queue.rs'
    )) {
        $prodText = Get-Content -LiteralPath (Join-Path $root $prodFile) -Raw -Encoding UTF8
        Assert-True ($prodText -notmatch '\beprintln!\s*\(') "Unrouted eprintln! found in $prodFile; use diagnostics logger."
    }

    Write-Output 'PASS: Gate 6A V2 local rotating diagnostics, strict CSP, and zero-telemetry audit passed.'
}
elseif ($Case -eq 'performance') {
    Assert-True (Test-Path -LiteralPath (Join-Path $root 'tests\interactive\performance.test.tsx') -PathType Leaf) `
        'Missing tests/interactive/performance.test.tsx.'

    Push-Location $root
    try {
        & npm.cmd run test:ui
        Assert-True ($LASTEXITCODE -eq 0) "npm run test:ui failed with exit code $LASTEXITCODE."

        $hasWinResources = Test-Path -LiteralPath (Join-Path $root 'src-tauri\resources\windows-engine\yt-dlp_win.zip') -PathType Leaf
        $hadTauriConfig = Test-Path Env:TAURI_CONFIG
        $prevTauriConfig = $env:TAURI_CONFIG
        if (-not $hasWinResources) {
            $env:TAURI_CONFIG = '{"bundle":{"resources":null}}'
        }
        try {
            $prevPref = $ErrorActionPreference
            $ErrorActionPreference = 'Continue'
            $perfRustOut = ((& cargo test --manifest-path src-tauri/Cargo.toml 2>&1 | ForEach-Object { "$_" }) -join [Environment]::NewLine)
            $perfRustExit = $LASTEXITCODE
            $ErrorActionPreference = $prevPref
            Write-Output $perfRustOut
            Assert-True ($perfRustExit -eq 0) "cargo test failed with exit code $perfRustExit."
            foreach ($expectedTest in @(
                'single_progress_bursts_are_throttled_to_200ms_and_phase_changes_bypass_throttle',
                'playlist_progress_bursts_are_throttled_to_200ms',
                'android_progress_bursts_are_throttled_to_200ms',
                'handles_120_queue_items_and_500_entry_playlist_snapshot_within_budget'
            )) {
                Assert-True ($perfRustOut.Contains($expectedTest)) "Missing expected Rust performance/stress test in output: $expectedTest"
            }
        }
        finally {
            if (-not $hasWinResources) {
                if ($hadTauriConfig) { $env:TAURI_CONFIG = $prevTauriConfig } else { Remove-Item Env:TAURI_CONFIG -ErrorAction SilentlyContinue }
            }
        }

        & npm.cmd run build
        Assert-True ($LASTEXITCODE -eq 0) "npm run build failed with exit code $LASTEXITCODE."
    }
    finally {
        Pop-Location
    }

    function Get-GzipLength {
        param([string]$FilePath)
        $bytes = [System.IO.File]::ReadAllBytes($FilePath)
        $ms = [System.IO.MemoryStream]::new()
        try {
            $gz = [System.IO.Compression.GZipStream]::new($ms, [System.IO.Compression.CompressionLevel]::Optimal, $true)
            try { $gz.Write($bytes, 0, $bytes.Length) } finally { $gz.Dispose() }
            return $ms.Length
        }
        finally {
            $ms.Dispose()
        }
    }

    $assetsDir = Join-Path $root 'dist\assets'
    Assert-True (Test-Path -LiteralPath $assetsDir -PathType Container) 'Missing dist/assets after build.'
    $jsFiles = @(Get-ChildItem -LiteralPath $assetsDir -Filter '*.js' -File)
    $cssFiles = @(Get-ChildItem -LiteralPath $assetsDir -Filter '*.css' -File)
    Assert-True ($jsFiles.Count -gt 0 -and $cssFiles.Count -gt 0) 'Expected JS and CSS bundles in dist/assets.'

    $jsRaw = 0L; $jsGzip = 0L
    foreach ($f in $jsFiles) { $jsRaw += $f.Length; $jsGzip += (Get-GzipLength $f.FullName) }
    $cssRaw = 0L; $cssGzip = 0L
    foreach ($f in $cssFiles) { $cssRaw += $f.Length; $cssGzip += (Get-GzipLength $f.FullName) }

    Write-Output ("Bundle sizes: JS raw={0} B gzip={1} B | CSS raw={2} B gzip={3} B" -f $jsRaw, $jsGzip, $cssRaw, $cssGzip)
    Assert-True ($jsRaw -le 358400) "JS raw bundle exceeded 350 KiB budget: $jsRaw B"
    Assert-True ($jsGzip -le 117760) "JS gzip bundle exceeded 115 KiB budget: $jsGzip B"
    Assert-True ($cssRaw -le 40960) "CSS raw bundle exceeded 40 KiB budget: $cssRaw B"
    Assert-True ($cssGzip -le 12288) "CSS gzip bundle exceeded 12 KiB budget: $cssGzip B"

    $pkg = Get-Content -LiteralPath (Join-Path $root 'package.json') -Raw | ConvertFrom-Json
    $allDeps = @()
    if ($pkg.dependencies) { $allDeps += @($pkg.dependencies.PSObject.Properties.Name) }
    if ($pkg.devDependencies) { $allDeps += @($pkg.devDependencies.PSObject.Properties.Name) }
    $forbiddenAnim = @('framer-motion', 'motion', 'gsap', 'lottie-web', 'lottie-react', 'animejs', 'react-spring', 'popmotion', 'three', 'pixi.js')
    foreach ($dep in $allDeps) {
        Assert-True ($dep -notin $forbiddenAnim -and -not $dep.StartsWith('@react-spring/')) `
            "Forbidden heavy animation library found in package.json: $dep"
    }

    Write-Output 'PASS: Gate 6A V3 performance, render-isolation, stress (120 queue / 500+ playlist), 200 ms throttle, and bundle budget checks passed.'
}
elseif ($Case -eq 'i18n') {
    Push-Location $root
    try {
        & npm.cmd run check:contracts
        Assert-True ($LASTEXITCODE -eq 0) "npm run check:contracts failed with exit code $LASTEXITCODE."

        & npm.cmd run build
        Assert-True ($LASTEXITCODE -eq 0) "npm run build failed with exit code $LASTEXITCODE."

        & npm.cmd run test:ui
        Assert-True ($LASTEXITCODE -eq 0) "npm run test:ui failed with exit code $LASTEXITCODE."

        & node --test tests/ui/i18n.test.mjs
        Assert-True ($LASTEXITCODE -eq 0) "tests/ui/i18n.test.mjs failed with exit code $LASTEXITCODE."

        & cargo fmt --check --manifest-path src-tauri/Cargo.toml
        Assert-True ($LASTEXITCODE -eq 0) "cargo fmt --check failed with exit code $LASTEXITCODE."

        $hasWinResources = Test-Path -LiteralPath (Join-Path $root 'src-tauri\resources\windows-engine\yt-dlp_win.zip') -PathType Leaf
        $hadTauriConfig = Test-Path Env:TAURI_CONFIG
        $prevTauriConfig = $env:TAURI_CONFIG
        if (-not $hasWinResources) {
            $env:TAURI_CONFIG = '{"bundle":{"resources":null}}'
        }
        try {
            & cargo test --manifest-path src-tauri/Cargo.toml
            Assert-True ($LASTEXITCODE -eq 0) "cargo test failed with exit code $LASTEXITCODE."
        }
        finally {
            if (-not $hasWinResources) {
                if ($hadTauriConfig) { $env:TAURI_CONFIG = $prevTauriConfig } else { Remove-Item Env:TAURI_CONFIG -ErrorAction SilentlyContinue }
            }
        }

        $ndkHome = Join-Path $env:LOCALAPPDATA 'Android\Sdk\ndk\30.0.16248370'
        if (Test-Path -LiteralPath $ndkHome -PathType Container) {
            $ndkPrebuilt = if ($env:OS -eq 'Windows_NT') { 'windows-x86_64' } else { 'linux-x86_64' }
            $clangSuffix = if ($env:OS -eq 'Windows_NT') { '.cmd' } else { '' }
            $arSuffix = if ($env:OS -eq 'Windows_NT') { '.exe' } else { '' }
            $ndkBin = Join-Path $ndkHome "toolchains\llvm\prebuilt\$ndkPrebuilt\bin"
            $env:CC_aarch64_linux_android = Join-Path $ndkBin "aarch64-linux-android24-clang$clangSuffix"
            $env:CXX_aarch64_linux_android = Join-Path $ndkBin "aarch64-linux-android24-clang++$clangSuffix"
            $env:AR_aarch64_linux_android = Join-Path $ndkBin "llvm-ar$arSuffix"
            $env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = $env:CC_aarch64_linux_android

            & cargo check --manifest-path src-tauri/Cargo.toml --target aarch64-linux-android
            Assert-True ($LASTEXITCODE -eq 0) "Android cargo check failed with exit code $LASTEXITCODE."
        }

        $androidDir = Join-Path $root 'src-tauri\gen\android'
        $gradlew = Join-Path $androidDir 'gradlew.bat'
        if (Test-Path -LiteralPath $gradlew -PathType Leaf) {
            if (-not $env:ANDROID_HOME) {
                $env:ANDROID_HOME = Join-Path $env:LOCALAPPDATA 'Android\Sdk'
            }
            if (-not $env:NDK_HOME -and (Test-Path -LiteralPath $ndkHome -PathType Container)) {
                $env:NDK_HOME = $ndkHome
            }
            $hasValidJava = ($env:JAVA_HOME -and (Test-Path -LiteralPath (Join-Path $env:JAVA_HOME 'bin\java.exe') -PathType Leaf) -and (Test-Path -LiteralPath (Join-Path $env:JAVA_HOME 'lib\jvm.cfg') -PathType Leaf))
            if (-not $hasValidJava) {
                $javaCandidates = @(
                    (Join-Path $env:USERPROFILE '.gradle\jdks\amazon_com_inc_-21-amd64-windows.2'),
                    'C:\Program Files\Java\jdk-26.0.2'
                )
                foreach ($candidate in $javaCandidates) {
                    if ((Test-Path -LiteralPath (Join-Path $candidate 'bin\java.exe') -PathType Leaf) -and (Test-Path -LiteralPath (Join-Path $candidate 'lib\jvm.cfg') -PathType Leaf)) {
                        $env:JAVA_HOME = $candidate
                        break
                    }
                }
            }
            Push-Location $androidDir
            try {
                & .\gradlew.bat :app:testArmDebugUnitTest --no-daemon
                Assert-True ($LASTEXITCODE -eq 0) "Gradle :app:testArmDebugUnitTest failed with exit code $LASTEXITCODE."
            }
            finally {
                Pop-Location
            }
        }
    }
    finally {
        Pop-Location
    }

    Write-Output 'PASS: Gate 6A V4 i18n parity, FR-62 developer info, external links, and Android notification localization checks passed.'
}
elseif ($Case -eq 'visuals-device') {
    Add-Type -AssemblyName System.Drawing
    function Assert-PngDimensions {
        param([string]$RelPath, [int]$ExpectedWidth, [int]$ExpectedHeight)
        $fullPath = Join-Path $root $RelPath
        Assert-True (Test-Path -LiteralPath $fullPath -PathType Leaf) "Missing PNG asset: $RelPath"
        $img = [System.Drawing.Image]::FromFile($fullPath)
        try {
            Assert-True ($img.Width -eq $ExpectedWidth -and $img.Height -eq $ExpectedHeight) `
                "Dimension mismatch for ${RelPath}: expected ${ExpectedWidth}x${ExpectedHeight}, found $($img.Width)x$($img.Height)."
        }
        finally {
            $img.Dispose()
        }
    }

    Assert-PngDimensions 'src\assets\zownload-icon.png' 256 256
    Assert-PngDimensions 'src-tauri\icons\32x32.png' 32 32
    Assert-PngDimensions 'src-tauri\icons\64x64.png' 64 64
    Assert-PngDimensions 'src-tauri\icons\128x128.png' 128 128
    Assert-PngDimensions 'src-tauri\icons\128x128@2x.png' 256 256
    Assert-PngDimensions 'src-tauri\icons\icon.png' 512 512
    Assert-PngDimensions 'src-tauri\icons\StoreLogo.png' 50 50
    Assert-True (Test-Path -LiteralPath (Join-Path $root 'src-tauri\icons\icon.ico') -PathType Leaf) 'Missing src-tauri/icons/icon.ico.'
    Assert-True (Test-Path -LiteralPath (Join-Path $root 'src-tauri\icons\icon.icns') -PathType Leaf) 'Missing src-tauri/icons/icon.icns.'

    Assert-True (-not (Test-Path -LiteralPath (Join-Path $root 'public\zownload-icon.png'))) 'Duplicate public/zownload-icon.png must remain deleted.'
    Assert-True (-not (Test-Path -LiteralPath (Join-Path $root 'src-tauri\icons\ios'))) 'Unused src-tauri/icons/ios/ directory must remain deleted.'

    $densities = @{
        'mipmap-mdpi' = @(48, 108)
        'mipmap-hdpi' = @(72, 162)
        'mipmap-xhdpi' = @(96, 216)
        'mipmap-xxhdpi' = @(144, 324)
        'mipmap-xxxhdpi' = @(192, 432)
    }
    foreach ($density in $densities.Keys) {
        $launcherDim = $densities[$density][0]
        $fgDim = $densities[$density][1]
        foreach ($pair in @(
            @("ic_launcher.png", $launcherDim),
            @("ic_launcher_round.png", $launcherDim),
            @("ic_launcher_foreground.png", $fgDim)
        )) {
            $fileName = $pair[0]
            $dim = [int]$pair[1]
            $resRel = "src-tauri\gen\android\app\src\main\res\$density\$fileName"
            $iconsRel = "src-tauri\icons\android\$density\$fileName"
            Assert-PngDimensions $resRel $dim $dim
            Assert-PngDimensions $iconsRel $dim $dim
            $resHash = (Get-FileHash -LiteralPath (Join-Path $root $resRel) -Algorithm SHA256).Hash
            $iconsHash = (Get-FileHash -LiteralPath (Join-Path $root $iconsRel) -Algorithm SHA256).Hash
            Assert-True ($resHash -eq $iconsHash) "Android icon mismatch between $resRel and $iconsRel"
        }
    }

    foreach ($xmlRel in @(
        'mipmap-anydpi-v26\ic_launcher.xml',
        'mipmap-anydpi-v26\ic_launcher_round.xml',
        'values\ic_launcher_background.xml'
    )) {
        $resPath = Join-Path $root "src-tauri\gen\android\app\src\main\res\$xmlRel"
        $iconsPath = Join-Path $root "src-tauri\icons\android\$xmlRel"
        Assert-True (Test-Path -LiteralPath $resPath -PathType Leaf) "Missing Android adaptive resource: $resPath"
        Assert-True (Test-Path -LiteralPath $iconsPath -PathType Leaf) "Missing synced Android icon XML: $iconsPath"
        Assert-True ((Get-FileHash -LiteralPath $resPath -Algorithm SHA256).Hash -eq (Get-FileHash -LiteralPath $iconsPath -Algorithm SHA256).Hash) `
            "Android XML mismatch for $xmlRel"
    }

    $fgsText = Get-Content -LiteralPath (Join-Path $root 'src-tauri\gen\android\app\src\main\java\com\zownload\app\DownloadForegroundService.kt') -Raw -Encoding UTF8
    Assert-True ($fgsText.Contains('.setSmallIcon(android.R.drawable.stat_sys_download)')) `
        'DownloadForegroundService.kt must set a valid Android notification small icon.'

    $evidence6a06 = Join-Path $root 'docs\gates\evidence\6a\6a-06-visuals-device.md'
    Assert-True (Test-Path -LiteralPath $evidence6a06 -PathType Leaf) 'Missing docs/gates/evidence/6a/6a-06-visuals-device.md.'

    Push-Location $root
    try {
        & powershell -NoProfile -File 'scripts\check-design.ps1'
        Assert-True ($LASTEXITCODE -eq 0) "scripts/check-design.ps1 failed with exit code $LASTEXITCODE."

        & npm.cmd run build
        Assert-True ($LASTEXITCODE -eq 0) "npm run build failed with exit code $LASTEXITCODE."

        $distHtml = Get-Content -LiteralPath (Join-Path $root 'dist\index.html') -Raw -Encoding UTF8
        Assert-True ($distHtml -match 'href="/assets/zownload-icon-[^"]+\.png"') 'dist/index.html must reference the bundled zownload-icon asset.'
        Assert-True (-not (Test-Path -LiteralPath (Join-Path $root 'dist\zownload-icon.png'))) 'dist/ must not contain duplicate root zownload-icon.png.'
        $designCopy = @(Get-ChildItem -LiteralPath (Join-Path $root 'dist') -Recurse -File -Filter '*main-input*' -ErrorAction SilentlyContinue)
        Assert-True ($designCopy.Count -eq 0) 'dist/ must not bundle docs/design screenshots.'

        & npm.cmd run test:ui
        Assert-True ($LASTEXITCODE -eq 0) "npm run test:ui failed with exit code $LASTEXITCODE."
    }
    finally {
        Pop-Location
    }

    Write-Output 'PASS: Gate 6A V5 visual asset audit, responsive en/es consistency, and physical-device evidence checks passed.'
}
elseif ($Case -eq 'checkpoint') {
    $projectLines = @(Get-Content -LiteralPath (Join-Path $root 'PROJECT.md') -Encoding UTF8)
    $projectText = $projectLines -join "`n"
    $indexText = Get-Content -LiteralPath (Join-Path $root 'docs\PROJECT-INDEX.md') -Raw -Encoding UTF8

    Assert-True ($indexText -match "current $($projectLines.Count)-line ``PROJECT\.md``") `
        "docs/PROJECT-INDEX.md line count does not match PROJECT.md ($($projectLines.Count) lines)."

    Assert-True ($projectText -match 'CPython 3\.14\.10 \(JNI\)') 'PROJECT.md must reflect CPython 3.14.10 (JNI) in D-09.'
    Assert-True ($projectText -match 'OpenDocumentTree') 'PROJECT.md must reflect Android SAF OpenDocumentTree in FR-53/D-29.'
    Assert-True ($projectText -match 'API 29\+ required for MediaStore public Downloads \+ SAF folder output') `
        'PROJECT.md NFR-09 must reflect minSdk 24 packaging with API 29+ MediaStore + SAF.'
    Assert-True ($projectText -match 'FR-62 \| Developer information section \(author `zahidzta`') `
        'PROJECT.md FR-62 must reflect confirmed Developer information details.'
    Assert-True ($projectText -notmatch 'Content \[PENDING\]|developerPlaceholder') `
        'PROJECT.md still contains unaligned FR-62 pending content.'

    # Spot-check key section headings against docs/PROJECT-INDEX.md
    Assert-True ($projectLines[95] -eq '## 5. Functional requirements') 'PROJECT.md line 96 heading shifted.'
    Assert-True ($projectLines[195] -eq '## 6. Non-functional requirements') 'PROJECT.md line 196 heading shifted.'
    Assert-True ($projectLines[358] -eq '## 11. Technical decisions made') 'PROJECT.md line 359 heading shifted.'
    Assert-True ($projectLines[645] -eq '## 19. Acceptance criteria') 'PROJECT.md line 646 heading shifted.'
    Assert-True ($projectLines[693] -eq '## 20. Open questions and pending decisions') 'PROJECT.md line 694 heading shifted.'

    $statePath = Join-Path $root 'docs\STATE.md'
    $stateLines = @(Get-Content -LiteralPath $statePath -Encoding UTF8)
    Assert-True ($stateLines.Count -le 70) "docs/STATE.md exceeds 70 lines ($($stateLines.Count))."
    $stateWords = ([regex]::Matches(($stateLines -join ' '), '\S+')).Count
    Assert-True ($stateWords -le 1550) "docs/STATE.md exceeds word budget ($stateWords words)."

    $markdownTargets = @(
        (Join-Path $root 'docs\STATE.md'),
        (Join-Path $root 'docs\gates\gate-6a.md'),
        (Join-Path $root 'docs\gates\evidence\6a\checkpoint.md'),
        (Join-Path $root 'docs\gates\evidence\6a\tasks.md'),
        (Join-Path $root 'docs\gates\evidence\6a\6a-02-a11y.md'),
        (Join-Path $root 'docs\gates\evidence\6a\6a-03-diagnostics-csp.md'),
        (Join-Path $root 'docs\gates\evidence\6a\6a-04-performance.md'),
        (Join-Path $root 'docs\gates\evidence\6a\6a-05-i18n.md'),
        (Join-Path $root 'docs\gates\evidence\6a\6a-06-visuals-device.md')
    )
    foreach ($mdFile in $markdownTargets) {
        Assert-True (Test-Path -LiteralPath $mdFile -PathType Leaf) "Missing Gate 6A doc: $mdFile"
        $dir = Split-Path -Parent $mdFile
        $raw = Get-Content -LiteralPath $mdFile -Raw -Encoding UTF8
        foreach ($match in [regex]::Matches($raw, '\[[^\]]+\]\(([^)]+)\)')) {
            $target = $match.Groups[1].Value
            if ($target -match '^(https?://|mailto:|#)') { continue }
            $rel = ($target -split '#', 2)[0]
            if ([string]::IsNullOrWhiteSpace($rel)) { continue }
            $resolved = Join-Path $dir ($rel -replace '/', [IO.Path]::DirectorySeparatorChar)
            Assert-True (Test-Path -LiteralPath $resolved) "Broken Markdown link in ${mdFile}: $target"
        }
    }

    Push-Location $root
    try {
        & git diff --check
        Assert-True ($LASTEXITCODE -eq 0) "git diff --check failed with exit code $LASTEXITCODE."
        & git diff --cached --check
        Assert-True ($LASTEXITCODE -eq 0) "git diff --cached --check failed with exit code $LASTEXITCODE."
    }
    finally {
        Pop-Location
    }

    Write-Output 'PASS: Gate 6A V6 specification alignment, PROJECT-INDEX, links, STATE.md budget, and diff checks passed.'
}
