# SPDX-License-Identifier: GPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 zahidzta

param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('release-apk', 'app-update')]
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
    $env:PATH = "$env:JAVA_HOME\bin;$env:PATH"
    $env:ANDROID_HOME = $sdk
    $env:ANDROID_SDK_ROOT = $sdk
    $env:NDK_HOME = Join-Path $sdk 'ndk\30.0.16248370'
    New-Item -ItemType Directory -Force -Path $logDir | Out-Null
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
        & powershell -NoProfile -File (Join-Path $root 'scripts\gate-5a\stage-android-package.ps1')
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
        $cargoCurrentText = [System.IO.File]::ReadAllText($cargoToml)
        if ($cargoCurrentText -ceq $tauriGeneratedCargoText) {
            [System.IO.File]::WriteAllBytes($cargoToml, $cargoOriginalBytes)
        }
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

        $hasWinResources = Test-Path -LiteralPath (Join-Path $root 'src-tauri\resources\windows-engine\yt-dlp.exe') -PathType Leaf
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
