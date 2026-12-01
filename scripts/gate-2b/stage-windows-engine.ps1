# SPDX-License-Identifier: GPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 zahidzta
param(
    [string]$YtDlpPath = 'work/engine/downloads/yt-dlp_win.zip',
    [string]$FfmpegPath = 'work/engine/build/ffmpeg/windows-x64/recipe/ffmpeg-8.1.3/ffmpeg.exe',
    [string]$QuickJsPath = 'work/engine/build/quickjs/windows-x64/qjs.exe',
    [string]$Destination = 'src-tauri/resources/windows-engine',
    [ValidatePattern('^[a-f0-9]{64}$')]
    [string]$ExpectedFfmpegSha256 = '085792ff4ca417fc5b97a182b7cbe5164f4d40d03db8cd28a2ff8dd468474cdc',
    [ValidatePattern('^[a-f0-9]{64}$')]
    [string]$ExpectedQuickJsSha256 = '54c14e5daf8165ced474a1e19b7be6e38d56e3d94412867ea6651a1c7cbc074b'
)
$ErrorActionPreference = 'Stop'

$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../..'))
function Resolve-Input([string]$value) {
    if ([IO.Path]::IsPathRooted($value)) { return [IO.Path]::GetFullPath($value) }
    return [IO.Path]::GetFullPath((Join-Path $root $value))
}
function Assert-Hash([string]$path, [string]$expected) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "Missing locked artifact: $path" }
    $actual = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $expected) { throw "SHA-256 mismatch for $path`: $actual" }
}

$artifacts = @(
    @{ Name='yt-dlp_win.zip'; Source=(Resolve-Input $YtDlpPath); Hash='30b4c14aafab6082becff7881e41b76df46dc43ea7633479410a91e29da492bf' },
    @{ Name='ffmpeg.exe'; Source=(Resolve-Input $FfmpegPath); Hash=$ExpectedFfmpegSha256 },
    @{ Name='qjs.exe'; Source=(Resolve-Input $QuickJsPath); Hash=$ExpectedQuickJsSha256 }
)
foreach ($artifact in $artifacts) { Assert-Hash $artifact.Source $artifact.Hash }

$target = Resolve-Input $Destination
$parent = Split-Path $target -Parent
if (-not (Test-Path -LiteralPath $parent -PathType Container)) {
    New-Item -ItemType Directory -Path $parent -Force | Out-Null
}
$temp = Join-Path $parent ('.windows-engine-stage-' + [guid]::NewGuid().ToString('N'))
$backup = Join-Path $parent ('.windows-engine-backup-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $temp | Out-Null
try {
    foreach ($artifact in $artifacts) {
        $output = Join-Path $temp $artifact.Name
        Copy-Item -LiteralPath $artifact.Source -Destination $output
        Assert-Hash $output $artifact.Hash
    }
    if (Test-Path -LiteralPath $target) { Move-Item -LiteralPath $target -Destination $backup }
    try { Move-Item -LiteralPath $temp -Destination $target }
    catch {
        if (Test-Path -LiteralPath $backup) { Move-Item -LiteralPath $backup -Destination $target }
        throw
    }
    Write-Output 'Verified Windows resources staged for Tauri:'
    foreach ($artifact in $artifacts) { Write-Output "$($artifact.Name) $($artifact.Hash)" }
}
finally {
    # These paths are newly generated siblings of the configured destination.
    foreach ($path in @($temp, $backup)) {
        if ((Split-Path ([IO.Path]::GetFullPath($path)) -Parent) -ne $parent) { throw 'Unsafe staging cleanup path' }
        if ((Test-Path -LiteralPath $path) -and ($path -ne $backup -or (Test-Path -LiteralPath $target))) {
            Remove-Item -LiteralPath $path -Recurse -Force
        }
    }
}
