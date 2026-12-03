# SPDX-License-Identifier: GPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 zahidzta

param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('release-apk', 'app-update', 'device-upgrade', 'release-workflow', 'checkpoint')]
    [string]$Case
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$androidProject = Join-Path $root 'src-tauri\gen\android'
$logDir = Join-Path $root 'work\android\gate-5c'
$sdk = Join-Path $env:LOCALAPPDATA 'Android\Sdk'
$apksigner = Join-Path $sdk 'build-tools\36.0.0\apksigner.bat'
$pinnedJdk = Join-Path $root 'work\android\gate-5a\5a-03-cpython\host-tools\corretto-windows\jdk21.0.11_10'

function Assert-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) { throw $Message }
}

function Get-Sha256 {
    param([string]$Path)
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-ZipEntrySha256 {
    param([System.IO.Compression.ZipArchiveEntry]$Entry)
    $sha = [System.Security.Cryptography.SHA256]::Create()
    $stream = $Entry.Open()
    try {
        $hashBytes = $sha.ComputeHash($stream)
        return ([System.BitConverter]::ToString($hashBytes) -replace '-', '').ToLowerInvariant()
    }
    finally {
        $stream.Dispose()
        $sha.Dispose()
    }
}

function Initialize-PinnedToolchain {
    Assert-True (Test-Path -LiteralPath (Join-Path $pinnedJdk 'bin\java.exe') -PathType Leaf) `
        'The Gate 5A Corretto 21 JDK is missing; follow docs/toolchain.md.'
    Assert-True (Test-Path -LiteralPath $apksigner -PathType Leaf) `
        "apksigner.bat is missing at $apksigner"
    $env:JAVA_HOME = (Resolve-Path -LiteralPath $pinnedJdk).Path
    $env:PATH = "$env:JAVA_HOME\bin;$(Join-Path $sdk 'platform-tools');$env:PATH"
    $env:ANDROID_HOME = $sdk
    $env:ANDROID_SDK_ROOT = $sdk
    $env:NDK_HOME = Join-Path $sdk 'ndk\30.0.16248370'
    New-Item -ItemType Directory -Force -Path $logDir | Out-Null
}

function Restore-CargoToml {
    param([string]$CargoToml, [byte[]]$OriginalBytes, [string]$GeneratedText)
    $currentText = [System.IO.File]::ReadAllText($CargoToml)
    if ($currentText -cne $GeneratedText) {
        return
    }
    for ($attempt = 0; $attempt -lt 10; $attempt++) {
        try {
            [System.IO.File]::WriteAllBytes($CargoToml, $OriginalBytes)
            return
        }
        catch [System.IO.IOException] {
            if ($attempt -eq 9) { throw }
            Start-Sleep -Milliseconds 400
        }
    }
}

function Assert-NoTrackedSecretsOrBinaries {
    Push-Location $root
    try {
        $tracked = @(& git ls-files)
    }
    finally {
        Pop-Location
    }
    $forbidden = @($tracked | Where-Object {
        $_ -match '\.(apk|aab|keystore|jks|p12)$' -or
        $_ -match '(^|/)signing\.properties$' -or
        $_ -eq 'src-tauri/gen/android/keystore.properties'
    })
    Assert-True ($forbidden.Count -eq 0) `
        "Forbidden signing secret or Android binary tracked in git: $($forbidden -join ', ')"
}

function Assert-ApkProvenanceAndSigning {
    param(
        [string]$ApkPath,
        [string]$ExpectedCertSha256,
        [string]$ManifestPath
    )

    Assert-True (Test-Path -LiteralPath $ApkPath -PathType Leaf) "APK not found: $ApkPath"
    $prev = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $verifyOut = (& $apksigner verify --verbose --print-certs $ApkPath 2>&1 | Out-String)
    $verifyExit = $LASTEXITCODE
    $ErrorActionPreference = $prev
    Assert-True ($verifyExit -eq 0) "apksigner verify failed ($verifyExit):`n$verifyOut"

    $certMatch = [regex]::Match($verifyOut, 'Signer #1 certificate SHA-256 digest:\s*([0-9a-fA-F]{64})')
    Assert-True $certMatch.Success "Could not read Signer #1 SHA-256 from apksigner output:`n$verifyOut"
    $actualCert = $certMatch.Groups[1].Value.ToLowerInvariant()
    Assert-True ($actualCert -ceq $ExpectedCertSha256.ToLowerInvariant()) `
        "APK signer cert SHA-256 $actualCert does not match pinned $ExpectedCertSha256"

    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $manifest = Get-Content -LiteralPath $ManifestPath -Raw | ConvertFrom-Json
    $zip = [System.IO.Compression.ZipFile]::OpenRead($ApkPath)
    try {
        $entries = [System.Collections.Generic.Dictionary[string, System.IO.Compression.ZipArchiveEntry]]::new(
            [System.StringComparer]::Ordinal
        )
        foreach ($entry in $zip.Entries) {
            if (-not $entry.FullName.EndsWith('/')) {
                $entries[$entry.FullName] = $entry
            }
        }

        $libEntries = @($entries.Keys | Where-Object { $_.StartsWith('lib/', [System.StringComparison]::Ordinal) })
        Assert-True ($libEntries.Count -gt 0) 'APK contains no native libraries under lib/'
        $badLibs = @($libEntries | Where-Object { -not $_.StartsWith('lib/arm64-v8a/', [System.StringComparison]::Ordinal) })
        Assert-True ($badLibs.Count -eq 0) "APK contains disallowed non-arm64-v8a libraries: $($badLibs -join ', ')"

        $opaqueEntries = @($entries.Keys | Where-Object { $_ -match 'youtubedl|0\.18\.1|libpython\.zip\.so' })
        Assert-True ($opaqueEntries.Count -eq 0) "APK contains disallowed legacy 0.18.1 entries: $($opaqueEntries -join ', ')"

        Assert-True ($entries.ContainsKey($manifest.assetArchive.apkPath)) 'APK is missing assets/python-runtime.zip'
        $archiveEntry = $entries[$manifest.assetArchive.apkPath]
        Assert-True ($archiveEntry.Length -eq $manifest.assetArchive.bytes) 'python-runtime.zip length mismatch'
        Assert-True ((Get-ZipEntrySha256 $archiveEntry) -ceq $manifest.assetArchive.sha256) 'python-runtime.zip SHA-256 mismatch'

        $archiveStream = $archiveEntry.Open()
        $archiveMemory = [System.IO.MemoryStream]::new()
        try {
            $archiveStream.CopyTo($archiveMemory)
            $archiveMemory.Position = 0
            $runtimeZip = [System.IO.Compression.ZipArchive]::new($archiveMemory, [System.IO.Compression.ZipArchiveMode]::Read, $true)
        }
        finally {
            $archiveStream.Dispose()
        }

        try {
            $runtimeEntries = [System.Collections.Generic.Dictionary[string, System.IO.Compression.ZipArchiveEntry]]::new(
                [System.StringComparer]::Ordinal
            )
            foreach ($entry in $runtimeZip.Entries) {
                if (-not $entry.FullName.EndsWith('/')) {
                    $runtimeEntries[$entry.FullName] = $entry
                }
            }
            Assert-True ($runtimeEntries.Count -eq $manifest.assetArchive.entryCount) 'python-runtime.zip entry count mismatch'

            foreach ($file in $manifest.stagedFiles) {
                $archivePathProp = $file.PSObject.Properties['archivePath']
                if ($null -ne $archivePathProp -and -not [string]::IsNullOrEmpty([string]$archivePathProp.Value)) {
                    $memberPath = [string]$archivePathProp.Value
                    Assert-True ($runtimeEntries.ContainsKey($memberPath)) "Missing runtime archive member: $memberPath"
                    $payloadEntry = $runtimeEntries[$memberPath]
                }
                else {
                    Assert-True ($entries.ContainsKey($file.apkPath)) "Missing APK native payload: $($file.apkPath)"
                    $payloadEntry = $entries[$file.apkPath]
                }
                Assert-True ($payloadEntry.Length -eq $file.bytes) "Byte length mismatch for $($file.apkPath)"
                Assert-True ((Get-ZipEntrySha256 $payloadEntry) -ceq $file.sha256) "SHA-256 mismatch for $($file.apkPath)"
            }
        }
        finally {
            $runtimeZip.Dispose()
            $archiveMemory.Dispose()
        }
    }
    finally {
        $zip.Dispose()
    }
}

Initialize-PinnedToolchain
Assert-NoTrackedSecretsOrBinaries

if ($Case -eq 'release-apk') {
    $releaseConfig = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'release-config.json') -Raw | ConvertFrom-Json
    $tauriConf = Get-Content -LiteralPath (Join-Path $root 'src-tauri\tauri.conf.json') -Raw | ConvertFrom-Json
    $version = [string]$tauriConf.version
    $proguardText = Get-Content -LiteralPath (Join-Path $androidProject 'app\proguard-rules.pro') -Raw
    foreach ($rule in @(
        '-keep @app.tauri.annotation.TauriPlugin class *',
        '-keep @app.tauri.annotation.InvokeArg class *',
        'com.zownload.app.NativePythonBridge',
        'com.zownload.app.DownloadForegroundService',
        'com.zownload.app.MediaStoreOutputKt',
        'com.zownload.app.AndroidEnginePlugin'
    )) {
        Assert-True ($proguardText.Contains($rule)) "Missing R8 keep rule in proguard-rules.pro: $rule"
    }

    $manifestPath = Join-Path $root 'work\android\gate-5a\5a-06-package\android-engine-manifest.json'
    if (-not (Test-Path -LiteralPath $manifestPath -PathType Leaf)) {
        & powershell -NoProfile -File (Join-Path $root 'scripts\android-engine\stage-android-package.ps1')
        Assert-True ($LASTEXITCODE -eq 0) 'stage-android-package.ps1 failed.'
    }

    $outputsRoot = Join-Path $androidProject 'app\build\outputs'
    $bundleRoot = Join-Path $outputsRoot 'bundle'
    if (Test-Path -LiteralPath $bundleRoot -PathType Container) {
        Remove-Item -LiteralPath $bundleRoot -Recurse -Force
    }

    $cargoToml = Join-Path $root 'src-tauri\Cargo.toml'
    $cargoOriginalBytes = [System.IO.File]::ReadAllBytes($cargoToml)
    $cargoOriginalText = [System.Text.Encoding]::UTF8.GetString($cargoOriginalBytes)
    $tauriGeneratedCargoText = $cargoOriginalText.Replace(
        'tauri-build = { version = "=2.7.3" }',
        'tauri-build = { version = "=2.7.3", features = [] }'
    ).Replace(
        'tauri = { version = "=2.12.4" }',
        'tauri = { version = "=2.12.4", features = [] }'
    )

    $buildLog = Join-Path $logDir '5c-02-release-build.log'
    Push-Location $root
    try {
        $prev = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        & npm.cmd run android:release 2>&1 | Out-File -LiteralPath $buildLog -Encoding utf8
        $buildExit = $LASTEXITCODE
        $ErrorActionPreference = $prev
        if ($buildExit -ne 0) {
            Get-Content -LiteralPath $buildLog -Tail 50
            throw "android:release failed with exit code $buildExit. Full log: $buildLog"
        }
    }
    finally {
        Pop-Location
        Restore-CargoToml -CargoToml $cargoToml -OriginalBytes $cargoOriginalBytes -GeneratedText $tauriGeneratedCargoText
    }

    $aabs = @(Get-ChildItem -LiteralPath $outputsRoot -Recurse -Filter '*.aab' -ErrorAction SilentlyContinue)
    if ($aabs.Count -ne 0) {
        $aabNames = @($aabs | ForEach-Object { $_.FullName }) -join ', '
        throw "Disallowed AAB output found: $aabNames"
    }

    $builtApks = @(Get-ChildItem -LiteralPath (Join-Path $outputsRoot 'apk') -Recurse -Filter '*-release*.apk' |
        Where-Object { $_.Name -notlike '*-unsigned*' })
    if ($builtApks.Count -ne 1) {
        $apkNames = @($builtApks | ForEach-Object { $_.FullName }) -join ', '
        throw "Expected 1 signed release APK, found $($builtApks.Count): $apkNames"
    }
    $builtApk = $builtApks[0]

    $canonicalName = "Zownload_${version}_arm64-v8a.apk"
    $stagedApk = Join-Path $logDir $canonicalName
    Copy-Item -LiteralPath $builtApk.FullName -Destination $stagedApk -Force

    Assert-ApkProvenanceAndSigning `
        -ApkPath $stagedApk `
        -ExpectedCertSha256 $releaseConfig.signing.certSha256 `
        -ManifestPath $manifestPath

    $apkBytes = (Get-Item -LiteralPath $stagedApk).Length
    $apkSha256 = Get-Sha256 $stagedApk
    Write-Output "PASS: Gate 5C V1 signed arm64-v8a release APK verified."
    Write-Output "Artifact: $stagedApk"
    Write-Output "Size (bytes): $apkBytes"
    Write-Output "APK SHA-256: $apkSha256"
    Write-Output "Signer cert SHA-256: $($releaseConfig.signing.certSha256)"
}
elseif ($Case -eq 'app-update') {
    $gradle = Join-Path $androidProject 'gradlew.bat'
    function Invoke-LoggedStep {
        param([string]$Name, [string]$Exe, [string[]]$Arguments)
        $log = Join-Path $logDir "5c-03-$Name.log"
        $prev = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        & $Exe @Arguments 2>&1 | Out-File -LiteralPath $log -Encoding utf8
        $code = $LASTEXITCODE
        $ErrorActionPreference = $prev
        if ($code -ne 0) {
            Get-Content -LiteralPath $log -Tail 50
            throw "$Name failed with exit code $code. Full log: $log"
        }
        Get-Content -LiteralPath $log -Tail 8
    }

    Push-Location $root
    try {
        Invoke-LoggedStep -Name 'contracts' -Exe 'npm.cmd' -Arguments @('run', 'check:contracts')
        Invoke-LoggedStep -Name 'build' -Exe 'npm.cmd' -Arguments @('run', 'build')
        Invoke-LoggedStep -Name 'ui-tests' -Exe 'npm.cmd' -Arguments @('run', 'test:ui')
        Invoke-LoggedStep -Name 'cargo-fmt' -Exe 'cargo' -Arguments @('fmt', '--check', '--manifest-path', 'src-tauri/Cargo.toml')

        $hasWinResources = Test-Path -LiteralPath (Join-Path $root 'src-tauri\resources\windows-engine\yt-dlp_win.zip') -PathType Leaf
        $hadTauriConfig = Test-Path Env:TAURI_CONFIG
        $prevTauriConfig = $env:TAURI_CONFIG
        if (-not $hasWinResources) {
            $env:TAURI_CONFIG = '{"bundle":{"resources":null}}'
        }
        try {
            Invoke-LoggedStep -Name 'cargo-test' -Exe 'cargo' -Arguments @('test', '--manifest-path', 'src-tauri/Cargo.toml')
        }
        finally {
            if (-not $hasWinResources) {
                if ($hadTauriConfig) { $env:TAURI_CONFIG = $prevTauriConfig } else { Remove-Item Env:TAURI_CONFIG -ErrorAction SilentlyContinue }
            }
        }

        $ndkPrebuilt = if ($env:OS -eq 'Windows_NT') { 'windows-x86_64' } else { 'linux-x86_64' }
        $clangSuffix = if ($env:OS -eq 'Windows_NT') { '.cmd' } else { '' }
        $arSuffix = if ($env:OS -eq 'Windows_NT') { '.exe' } else { '' }
        $ndkBin = Join-Path $env:NDK_HOME "toolchains\llvm\prebuilt\$ndkPrebuilt\bin"
        $env:CC_aarch64_linux_android = Join-Path $ndkBin "aarch64-linux-android24-clang$clangSuffix"
        $env:CXX_aarch64_linux_android = Join-Path $ndkBin "aarch64-linux-android24-clang++$clangSuffix"
        $env:AR_aarch64_linux_android = Join-Path $ndkBin "llvm-ar$arSuffix"
        $env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = $env:CC_aarch64_linux_android

        Invoke-LoggedStep -Name 'android-rust-check' -Exe 'cargo' -Arguments @('check', '--manifest-path', 'src-tauri/Cargo.toml', '--target', 'aarch64-linux-android')
        Invoke-LoggedStep -Name 'kotlin-unit' -Exe $gradle -Arguments @('--no-daemon', '--project-dir', $androidProject, ':app:testArmDebugUnitTest')
    }
    finally {
        Pop-Location
    }
    Write-Output 'PASS: Gate 5C V2 Android app-update checks passed.'
}
elseif ($Case -eq 'device-upgrade') {
    $releaseConfig = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'release-config.json') -Raw | ConvertFrom-Json
    $manifestPath = Join-Path $root 'work\android\gate-5a\5a-06-package\android-engine-manifest.json'
    if (-not (Test-Path -LiteralPath $manifestPath -PathType Leaf)) {
        & powershell -NoProfile -File (Join-Path $root 'scripts\android-engine\stage-android-package.ps1')
        Assert-True ($LASTEXITCODE -eq 0) 'stage-android-package.ps1 failed.'
    }

    $adb = Join-Path $sdk 'platform-tools\adb.exe'
    $aapt2 = Join-Path $sdk 'build-tools\36.0.0\aapt2.exe'
    $gradle = Join-Path $androidProject 'gradlew.bat'
    Assert-True (Test-Path -LiteralPath $adb -PathType Leaf) 'adb.exe is required for Gate 5C device verification.'
    Assert-True (Test-Path -LiteralPath $aapt2 -PathType Leaf) 'aapt2.exe is required for Gate 5C device verification.'

    $connected = @(& $adb devices | Where-Object { $_ -match '^\S+\s+device$' })
    Assert-True ($connected.Count -gt 0) 'Connect a physical arm64-v8a Android 10+ device to run Gate 5C V3.'
    $device = $null
    foreach ($row in $connected) {
        $candidate = ($row -split '\s+')[0]
        $candidateApi = [int]((& $adb -s $candidate shell getprop ro.build.version.sdk | Out-String).Trim())
        $candidateAbi = (& $adb -s $candidate shell getprop ro.product.cpu.abi | Out-String).Trim()
        $candidateQemu = (& $adb -s $candidate shell getprop ro.kernel.qemu | Out-String).Trim()
        if ($candidateQemu -ne '1' -and $candidateApi -ge 29 -and $candidateAbi -eq 'arm64-v8a') {
            $device = @{ Serial = $candidate; Api = $candidateApi; Abi = $candidateAbi }
            break
        }
    }
    Assert-True ($null -ne $device) 'No physical arm64-v8a Android 10+ (API 29+) device is attached.'
    $serial = $device.Serial
    $api = $device.Api
    $abi = $device.Abi
    $model = (& $adb -s $serial shell getprop ro.product.model | Out-String).Trim()
    $fingerprint = (& $adb -s $serial shell getprop ro.build.fingerprint | Out-String).Trim()
    Write-Output "Selected physical device: $model serial=$serial API=$api ABI=$abi"
    Write-Output "Device fingerprint: $fingerprint"

    $trustDump = (& $adb -s $serial shell dumpsys trust | Out-String)
    if ($trustDump -match 'deviceLocked=1') {
        throw "Physical device $model ($serial) screen is locked. Unlock the device screen and keep it unlocked while plugged in, then re-run."
    }
    $stayAwakeOriginal = (& $adb -s $serial shell settings get global stay_on_while_plugged_in | Out-String).Trim()
    & $adb -s $serial shell svc power stayon usb | Out-Null
    & $adb -s $serial shell input keyevent 224 | Out-Null
    & $adb -s $serial shell wm dismiss-keyguard | Out-Null
    & $adb -s $serial shell input keyevent 3 | Out-Null

    function Invoke-ReleaseBuildForVersion {
        param([string]$TargetVersion, [string]$ConfigOverlayPath, [string]$OutApkPath)
        $outputsRoot = Join-Path $androidProject 'app\build\outputs'
        $bundleRoot = Join-Path $outputsRoot 'bundle'
        if (Test-Path -LiteralPath $bundleRoot -PathType Container) {
            Remove-Item -LiteralPath $bundleRoot -Recurse -Force
        }

        $cargoToml = Join-Path $root 'src-tauri\Cargo.toml'
        $cargoOriginalBytes = [System.IO.File]::ReadAllBytes($cargoToml)
        $cargoOriginalText = [System.Text.Encoding]::UTF8.GetString($cargoOriginalBytes)
        $tauriGeneratedCargoText = $cargoOriginalText.Replace(
            'tauri-build = { version = "=2.7.3" }',
            'tauri-build = { version = "=2.7.3", features = [] }'
        ).Replace(
            'tauri = { version = "=2.12.4" }',
            'tauri = { version = "=2.12.4", features = [] }'
        )

        $buildLog = Join-Path $logDir "5c-04-release-build-$TargetVersion.log"
        Push-Location $root
        try {
            $prev = $ErrorActionPreference
            $ErrorActionPreference = 'Continue'
            if ($ConfigOverlayPath) {
                & npm.cmd run tauri -- android build --apk --target aarch64 --ci --config $ConfigOverlayPath 2>&1 | Out-File -LiteralPath $buildLog -Encoding utf8
            }
            else {
                & npm.cmd run android:release 2>&1 | Out-File -LiteralPath $buildLog -Encoding utf8
            }
            $buildExit = $LASTEXITCODE
            $ErrorActionPreference = $prev
            if ($buildExit -ne 0) {
                Get-Content -LiteralPath $buildLog -Tail 50
                throw "Release build for $TargetVersion failed ($buildExit). Full log: $buildLog"
            }
        }
        finally {
            Pop-Location
            Restore-CargoToml -CargoToml $cargoToml -OriginalBytes $cargoOriginalBytes -GeneratedText $tauriGeneratedCargoText
        }

        $aabs = @(Get-ChildItem -LiteralPath $outputsRoot -Recurse -Filter '*.aab' -ErrorAction SilentlyContinue)
        Assert-True ($aabs.Count -eq 0) "Disallowed AAB output found during $TargetVersion build"
        $builtApks = @(Get-ChildItem -LiteralPath (Join-Path $outputsRoot 'apk') -Recurse -Filter '*-release*.apk' |
            Where-Object { $_.Name -notlike '*-unsigned*' })
        Assert-True ($builtApks.Count -eq 1) "Expected 1 signed release APK for $TargetVersion, found $($builtApks.Count)"
        Copy-Item -LiteralPath $builtApks[0].FullName -Destination $OutApkPath -Force

        Assert-ApkProvenanceAndSigning `
            -ApkPath $OutApkPath `
            -ExpectedCertSha256 $releaseConfig.signing.certSha256 `
            -ManifestPath $manifestPath

        $badging = (& $aapt2 dump badging $OutApkPath 2>&1 | Out-String)
        Assert-True ($badging.Contains("versionName='$TargetVersion'")) "APK $OutApkPath does not have versionName='$TargetVersion'"
    }

    $tauriConfPath = Join-Path $root 'src-tauri\tauri.conf.json'
    $tauriConfObj = Get-Content -LiteralPath $tauriConfPath -Raw | ConvertFrom-Json
    $candidateVersion = [string]$tauriConfObj.version
    Assert-True ($candidateVersion -ceq '0.0.4') "Expected src-tauri/tauri.conf.json version 0.0.4, found $candidateVersion"

    $lowerConfPath = Join-Path $logDir 'tauri-0.0.3.json'
    $lowerConfObj = Get-Content -LiteralPath $tauriConfPath -Raw | ConvertFrom-Json
    $lowerConfObj.version = '0.0.3'
    [System.IO.File]::WriteAllText($lowerConfPath, ($lowerConfObj | ConvertTo-Json -Depth 10), [System.Text.UTF8Encoding]::new($false))

    $apk003 = Join-Path $logDir 'Zownload_0.0.3_arm64-v8a.apk'
    $apk004 = Join-Path $logDir 'Zownload_0.0.4_arm64-v8a.apk'

    # Build 0.0.3 first, then 0.0.4 so generated tauri.properties returns to 0.0.4 / versionCode 4.
    Invoke-ReleaseBuildForVersion -TargetVersion '0.0.3' -ConfigOverlayPath $lowerConfPath -OutApkPath $apk003
    Invoke-ReleaseBuildForVersion -TargetVersion '0.0.4' -ConfigOverlayPath $null -OutApkPath $apk004

    $apk003Bytes = (Get-Item -LiteralPath $apk003).Length
    $apk003Sha = Get-Sha256 $apk003
    $apk004Bytes = (Get-Item -LiteralPath $apk004).Length
    $apk004Sha = Get-Sha256 $apk004
    Write-Output "0.0.3 release APK: bytes=$apk003Bytes sha256=$apk003Sha"
    Write-Output "0.0.4 release APK: bytes=$apk004Bytes sha256=$apk004Sha"

    $fixturePort = 18550
    $fixtureLog = Join-Path $logDir '5c-04-fixture-http.log'
    if (Test-Path -LiteralPath $fixtureLog) { Remove-Item -LiteralPath $fixtureLog -Force }
    $fixtureErrLog = Join-Path $logDir '5c-04-fixture-err.log'
    $fixtureProc = Start-Process -FilePath 'python' -ArgumentList @(
        (Join-Path $PSScriptRoot 'fixture-server.py'),
        '--port', "$fixturePort",
        '--rate-bps', '120000',
        '--release-version', '0.0.9',
        '--log', $fixtureLog
    ) -PassThru -RedirectStandardOutput (Join-Path $logDir '5c-04-fixture-stdout.log') `
      -RedirectStandardError $fixtureErrLog -WindowStyle Hidden

    try {
        & $adb -s $serial shell input keyevent 224 | Out-Null
        & $adb -s $serial shell wm dismiss-keyguard | Out-Null
        & $adb -s $serial shell input keyevent 3 | Out-Null
        Start-Sleep -Seconds 1
        if ($fixtureProc.HasExited) {
            Get-Content -LiteralPath $fixtureErrLog -Tail 30
            throw 'Gate 5C fixture server failed to start.'
        }
        & $adb -s $serial reverse "tcp:$fixturePort" "tcp:$fixturePort" | Out-Null
        Assert-True ($LASTEXITCODE -eq 0) 'adb reverse failed for Gate 5C fixture port.'

        # Phase A: Controlled FR-76 fixture check + browser Intent.ACTION_VIEW handoff (debug instrumentation)
        Write-Output '=== Phase A: FR-76 controlled fixture & browser handoff ==='
        $prev = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        & $adb -s $serial uninstall com.zownload.app 2>&1 | Out-Null
        & $adb -s $serial uninstall com.zownload.app.test 2>&1 | Out-Null
        $ErrorActionPreference = $prev

        $cargoTomlDbg = Join-Path $root 'src-tauri\Cargo.toml'
        $cargoOrigDbgBytes = [System.IO.File]::ReadAllBytes($cargoTomlDbg)
        $cargoOrigDbgText = [System.Text.Encoding]::UTF8.GetString($cargoOrigDbgBytes)
        $cargoGenDbgText = $cargoOrigDbgText.Replace(
            'tauri-build = { version = "=2.7.3" }',
            'tauri-build = { version = "=2.7.3", features = [] }'
        ).Replace(
            'tauri = { version = "=2.12.4" }',
            'tauri = { version = "=2.12.4", features = [] }'
        )
        Push-Location $root
        try {
            $dbgLog = Join-Path $logDir '5c-04-debug-build.log'
            $prev = $ErrorActionPreference
            $ErrorActionPreference = 'Continue'
            & npm.cmd run android:debug 2>&1 | Out-File -LiteralPath $dbgLog -Encoding utf8
            $dbgExit = $LASTEXITCODE
            $ErrorActionPreference = $prev
            if ($dbgExit -ne 0) {
                Get-Content -LiteralPath $dbgLog -Tail 40
                throw "Debug build for Phase A failed ($dbgExit)"
            }
        }
        finally {
            Pop-Location
            Restore-CargoToml -CargoToml $cargoTomlDbg -OriginalBytes $cargoOrigDbgBytes -GeneratedText $cargoGenDbgText
        }
        $testBuildLog = Join-Path $logDir '5c-04-test-apk.log'
        $prev = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        & $gradle --no-daemon --project-dir $androidProject --no-configuration-cache `
            :app:assembleUniversalDebugAndroidTest `
            -x :app:rustBuildUniversalDebug `
            -x :app:rustBuildArm64Debug `
            -x :app:rustBuildArmDebug `
            -x :app:rustBuildX86Debug `
            -x :app:rustBuildX86_64Debug 2>&1 | Out-File -LiteralPath $testBuildLog -Encoding utf8
        $testBuildExit = $LASTEXITCODE
        $ErrorActionPreference = $prev
        if ($testBuildExit -ne 0) {
            Get-Content -LiteralPath $testBuildLog -Tail 40
            throw "assembleUniversalDebugAndroidTest failed ($testBuildExit)"
        }

        $dbgApk = Join-Path $androidProject 'app\build\outputs\apk\universal\debug\app-universal-debug.apk'
        $testApk = Join-Path $androidProject 'app\build\outputs\apk\androidTest\universal\debug\app-universal-debug-androidTest.apk'
        foreach ($pkg in @($dbgApk, $testApk)) {
            $inst = (& $adb -s $serial install -r $pkg 2>&1 | Out-String).Trim()
            Assert-True ($LASTEXITCODE -eq 0 -and $inst.Contains('Success')) "Failed to install $(Split-Path $pkg -Leaf): $inst"
        }

        & $adb -s $serial logcat -c | Out-Null
        $releasesFixtureB64 = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes("http://127.0.0.1:$fixturePort/releases/latest"))
        $instrLog = Join-Path $logDir '5c-04-fr76-instr.log'
        $prev = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        & $adb -s $serial shell am instrument -w -r `
            -e class 'com.zownload.app.AndroidAppUpdateDeviceTest' `
            -e releasesFixtureUrlB64 $releasesFixtureB64 `
            'com.zownload.app.test/androidx.test.runner.AndroidJUnitRunner' 2>&1 | Out-File -LiteralPath $instrLog -Encoding utf8
        $instrExit = $LASTEXITCODE
        $ErrorActionPreference = $prev
        $instrRaw = Get-Content -LiteralPath $instrLog -Raw
        if ($instrExit -ne 0 -or -not $instrRaw.Contains('OK (1 test)')) {
            Get-Content -LiteralPath $instrLog -Tail 40
            throw 'AndroidAppUpdateDeviceTest failed.'
        }
        $logcatFr76 = (& $adb -s $serial logcat -d -s 'Zownload5C:I' 'Zownload5C04:I' '*:S' | Out-String)
        Assert-True ($logcatFr76.Contains('OPEN_EXTERNAL_URL url=https://github.com/zahidzta/zownload_application/releases/download/app-v0.0.9/Zownload_0.0.9_arm64-v8a.apk')) `
            'Missing OPEN_EXTERNAL_URL log entry.'
        Assert-True ($logcatFr76.Contains('FR76_HANDOFF_VERIFIED')) 'Missing FR76_HANDOFF_VERIFIED log entry.'

        $prev = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        & $adb -s $serial uninstall com.zownload.app 2>&1 | Out-Null
        & $adb -s $serial uninstall com.zownload.app.test 2>&1 | Out-Null
        $ErrorActionPreference = $prev

        # Phase B: Clean install signed release 0.0.3
        Write-Output '=== Phase B: Clean install signed release 0.0.3 ==='
        $install003 = (& $adb -s $serial install $apk003 2>&1 | Out-String).Trim()
        Assert-True ($LASTEXITCODE -eq 0 -and $install003.Contains('Success')) "Clean install 0.0.3 failed: $install003"
        $pkgDump003 = (& $adb -s $serial shell dumpsys package com.zownload.app | Out-String)
        $firstInstallMatch = [regex]::Match($pkgDump003, 'firstInstallTime=([^\r\n]+)')
        Assert-True $firstInstallMatch.Success 'Could not read firstInstallTime after 0.0.3 clean install.'
        $firstInstall003 = $firstInstallMatch.Groups[1].Value.Trim()

        & python (Join-Path $PSScriptRoot 'drive-release-device.py') `
            --adb $adb --serial $serial --phase clean-003 --base-url "http://127.0.0.1:$fixturePort"
        Assert-True ($LASTEXITCODE -eq 0) 'Phase B release 0.0.3 device check failed.'

        # Phase C: Same-key in-place upgrade to signed release 0.0.4
        Write-Output '=== Phase C: Same-key in-place upgrade to 0.0.4 ==='
        $upgrade004 = (& $adb -s $serial install -r $apk004 2>&1 | Out-String).Trim()
        Assert-True ($LASTEXITCODE -eq 0 -and $upgrade004.Contains('Success')) "In-place upgrade to 0.0.4 failed: $upgrade004"

        & python (Join-Path $PSScriptRoot 'drive-release-device.py') `
            --adb $adb --serial $serial --phase upgrade-004 --base-url "http://127.0.0.1:$fixturePort" `
            --prior-first-install $firstInstall003
        Assert-True ($LASTEXITCODE -eq 0) 'Phase C release 0.0.4 upgrade device check failed.'

        Write-Output "PASS: Gate 5C V3 clean install (0.0.3) and same-key upgrade (0.0.4) passed on $model (API $api, $abi)."
    }
    finally {
        if ($stayAwakeOriginal -eq '0' -or $stayAwakeOriginal -eq 'null' -or [string]::IsNullOrWhiteSpace($stayAwakeOriginal)) {
            try { & $adb -s $serial shell svc power stayon false | Out-Null } catch {}
        }
        else {
            try { & $adb -s $serial shell settings put global stay_on_while_plugged_in $stayAwakeOriginal | Out-Null } catch {}
        }
        try { & $adb -s $serial reverse --remove "tcp:$fixturePort" | Out-Null } catch {}
        if ($fixtureProc -and -not $fixtureProc.HasExited) {
            try { $fixtureProc.Kill() } catch {}
        }
    }
}
elseif ($Case -eq 'release-workflow') {
    $releaseConfig = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'release-config.json') -Raw | ConvertFrom-Json
    $tauriConf = Get-Content -LiteralPath (Join-Path $root 'src-tauri\tauri.conf.json') -Raw | ConvertFrom-Json
    $version = [string]$tauriConf.version
    $manifestPath = Join-Path $root 'work\android\gate-5a\5a-06-package\android-engine-manifest.json'
    $stagedApk = Join-Path $logDir "Zownload_${version}_arm64-v8a.apk"
    Assert-True (Test-Path -LiteralPath $manifestPath -PathType Leaf) 'Missing 5A-06 manifest; run stage-android-package.ps1.'
    Assert-True (Test-Path -LiteralPath $stagedApk -PathType Leaf) "Missing local signed release APK $stagedApk; run -Case release-apk first."

    $workflowPath = Join-Path $root '.github\workflows\android-release.yml'
    Assert-True (Test-Path -LiteralPath $workflowPath -PathType Leaf) 'Missing .github/workflows/android-release.yml'
    $workflowText = Get-Content -LiteralPath $workflowPath -Raw
    Assert-True ($workflowText.Contains('permissions:') -and $workflowText.Contains('contents: read')) 'Android release workflow must default to read-only contents permission.'
    Assert-True ($workflowText.Contains('scripts/android-release/test-release-android.py')) 'Android release workflow must run test-release-android.py.'
    Assert-True ($workflowText.Contains('5A-06')) 'Android release workflow must enforce the 5A-06 distribution blocker guard.'
    Assert-True ($workflowText -notmatch 'upload-artifact|gh\s+release\s+upload') 'Android release workflow must not upload APKs while 5A-06 blocker stays open.'
    Assert-True ($workflowText -notmatch 'echo\s+["\x27]?\$ZOWNLOAD_ANDROID_KEYSTORE_PASSWORD|echo\s+["\x27]?\$ZOWNLOAD_ANDROID_KEY_PASSWORD') 'Workflow must never echo signing passwords.'

    & python -B (Join-Path $PSScriptRoot 'test-release-android.py') `
        --apk $stagedApk `
        --version $version `
        --cert-sha256 $releaseConfig.signing.certSha256 `
        --manifest $manifestPath `
        --apksigner $apksigner
    Assert-True ($LASTEXITCODE -eq 0) 'test-release-android.py failed.'
    Write-Output 'PASS: Gate 5C V4 Android release workflow, allowlist, and provenance checks passed.'
}
elseif ($Case -eq 'checkpoint') {
    $readmePath = Join-Path $root 'README.md'
    $checkpointPath = Join-Path $root 'docs\gates\evidence\5c\checkpoint.md'
    $tasksPath = Join-Path $root 'docs\gates\evidence\5c\tasks.md'
    $gatePlanPath = Join-Path $root 'docs\gates\gate-5c.md'
    $statePath = Join-Path $root 'docs\STATE.md'

    foreach ($p in @($readmePath, $checkpointPath, $tasksPath, $gatePlanPath, $statePath)) {
        Assert-True (Test-Path -LiteralPath $p -PathType Leaf) "Missing Gate 5C checkpoint document: $p"
    }

    $readmeText = Get-Content -LiteralPath $readmePath -Raw
    foreach ($term in @('## Android installation', 'arm64-v8a', 'Install unknown apps', 'Play Protect', 'same keystore')) {
        Assert-True ($readmeText.Contains($term)) "README.md is missing Android install requirement: $term"
    }

    $checkpointText = Get-Content -LiteralPath $checkpointPath -Raw
    foreach ($term in @('AC-20', 'AC-22', 'AC-23', 'AC-36', '43,446,239')) {
        Assert-True ($checkpointText.Contains($term)) "Gate 5C checkpoint.md is missing required item: $term"
    }

    $stateLines = @(Get-Content -LiteralPath $statePath)
    Assert-True ($stateLines.Count -le 70) "docs/STATE.md exceeds 70 lines ($($stateLines.Count))."

    $mdFiles = @($readmePath, $statePath, $gatePlanPath) +
        @(Get-ChildItem -LiteralPath (Join-Path $root 'docs\gates\evidence\5c') -Filter '*.md' | ForEach-Object { $_.FullName })
    $linkRegex = [regex]'\[[^\]]+\]\(([^)#]+)(?:#[^)]+)?\)'
    foreach ($mdFile in $mdFiles) {
        $dir = Split-Path -Parent $mdFile
        $text = Get-Content -LiteralPath $mdFile -Raw
        foreach ($m in $linkRegex.Matches($text)) {
            $target = $m.Groups[1].Value.Trim()
            if ($target -match '^[a-zA-Z]+://') { continue }
            $resolved = Join-Path $dir ($target -replace '/', '\')
            Assert-True (Test-Path -LiteralPath $resolved) "Broken relative Markdown link '$target' in $mdFile"
        }
    }

    Push-Location $root
    try {
        & git diff --check
        Assert-True ($LASTEXITCODE -eq 0) 'git diff --check reported whitespace/conflict errors.'
    }
    finally {
        Pop-Location
    }

    Write-Output "PASS: Gate 5C V5 documentation, compliance links, STATE.md ($($stateLines.Count)/70 lines), and hygiene checks passed."
}
