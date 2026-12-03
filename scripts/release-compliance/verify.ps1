# SPDX-License-Identifier: GPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 zahidzta

param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('scope-macos-defer', 'release-ci', 'compliance', 'docs', 'rehearsal', 'install-matrix', 'checkpoint')]
    [string]$Case
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path

function Assert-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) { throw $Message }
}

function Resolve-PythonCommand {
    foreach ($candidate in @('python3', 'python')) {
        $cmd = Get-Command $candidate -ErrorAction SilentlyContinue
        if ($null -eq $cmd) { continue }
        $prev = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        & $cmd.Source --version *> $null
        $code = $LASTEXITCODE
        $ErrorActionPreference = $prev
        if ($code -eq 0) {
            return $cmd.Source
        }
    }
    throw 'A working python3/python executable is required.'
}

function Assert-MarkdownLinks {
    param([string[]]$Files)
    foreach ($mdFile in $Files) {
        Assert-True (Test-Path -LiteralPath $mdFile -PathType Leaf) "Missing Markdown doc: $mdFile"
        $dir = Split-Path -Parent $mdFile
        $raw = Get-Content -LiteralPath $mdFile -Raw -Encoding UTF8
        foreach ($match in [regex]::Matches($raw, '!?\[[^\]]*\]\(([^)]+)\)')) {
            $target = $match.Groups[1].Value.Trim()
            if ($target -match '^(https?://|mailto:|#)') { continue }
            $rel = ($target -split '#', 2)[0].Trim()
            if ([string]::IsNullOrWhiteSpace($rel)) { continue }
            $resolved = Join-Path $dir ($rel -replace '/', [IO.Path]::DirectorySeparatorChar)
            Assert-True (Test-Path -LiteralPath $resolved) "Broken Markdown link in ${mdFile}: $target"
        }
    }
}

function Assert-WorkflowYaml {
    param([string]$PythonExe, [string[]]$WorkflowPaths)
    $code = @'
import sys
from pathlib import Path

try:
    import yaml
except ImportError:
    yaml = None

for raw_path in sys.argv[1:]:
    p = Path(raw_path)
    text = p.read_text(encoding='utf-8')
    if chr(9) in text:
        raise SystemExit(f'Tab indentation found in YAML: {p}')
    if yaml is not None:
        data = yaml.safe_load(text)
        if not isinstance(data, dict) or 'jobs' not in data:
            raise SystemExit(f'Unexpected workflow YAML structure: {p}')
'@
    $tmpPy = Join-Path ([System.IO.Path]::GetTempPath()) ("zownload-yaml-check-" + [guid]::NewGuid().ToString('N') + '.py')
    try {
        [System.IO.File]::WriteAllText($tmpPy, $code, [System.Text.Encoding]::UTF8)
        & $PythonExe -B $tmpPy @WorkflowPaths
        Assert-True ($LASTEXITCODE -eq 0) 'Workflow YAML validation failed.'
    }
    finally {
        if (Test-Path -LiteralPath $tmpPy) { Remove-Item -LiteralPath $tmpPy -Force -ErrorAction SilentlyContinue }
    }
}

function Assert-GitDiffClean {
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
}

$pythonExe = Resolve-PythonCommand

if ($Case -eq 'scope-macos-defer') {
    & $pythonExe -B (Join-Path $root 'scripts\android-release\test-release-android.py')
    Assert-True ($LASTEXITCODE -eq 0) 'test-release-android.py failed.'

    $projectLines = @(Get-Content -LiteralPath (Join-Path $root 'PROJECT.md') -Encoding UTF8)
    $projectText = $projectLines -join "`n"
    $indexText = Get-Content -LiteralPath (Join-Path $root 'docs\PROJECT-INDEX.md') -Raw -Encoding UTF8

    Assert-True ($indexText -match "current $($projectLines.Count)-line ``PROJECT\.md``") `
        "docs/PROJECT-INDEX.md line count does not match PROJECT.md ($($projectLines.Count) lines)."
    Assert-True ($projectLines[95] -eq '## 5. Functional requirements') 'PROJECT.md line 96 heading shifted.'
    Assert-True ($projectLines[195] -eq '## 6. Non-functional requirements') 'PROJECT.md line 196 heading shifted.'
    Assert-True ($projectLines[358] -eq '## 11. Technical decisions made') 'PROJECT.md line 359 heading shifted.'
    Assert-True ($projectLines[645] -eq '## 19. Acceptance criteria') 'PROJECT.md line 646 heading shifted.'
    Assert-True ($projectLines[693] -eq '## 20. Open questions and pending decisions') 'PROJECT.md line 694 heading shifted.'
    Assert-True ($projectText -match 'API 29\+ required for MediaStore public Downloads \+ SAF folder output') `
        'PROJECT.md NFR-09 MediaStore/SAF string must stay intact.'

    Assert-True ($projectText -match 'macOS deferred post-v1') 'PROJECT.md must record macOS post-v1 deferral.'
    Assert-True ($projectText -match '\[DEFERRED POST-V1\]') 'PROJECT.md Section 8.6 must mark macOS [DEFERRED POST-V1].'
    Assert-True ($projectText -match '10 exact assets') 'PROJECT.md Section 8.6 must specify the 10 exact v1 assets.'
    Assert-True ($projectText -match 'AC-23: CI builds exactly the 10 v1 assets') 'PROJECT.md AC-23 must enforce the 10-asset v1 allowlist.'
    Assert-True ($indexText -match 'macOS deferred post-v1') 'docs/PROJECT-INDEX.md must record macOS post-v1 deferral.'

    $macosWf = Join-Path $root '.github\workflows\macos-release.yml'
    Assert-True (Test-Path -LiteralPath $macosWf -PathType Leaf) 'Dormant .github/workflows/macos-release.yml must remain intact.'
    $macosWfText = Get-Content -LiteralPath $macosWf -Raw -Encoding UTF8
    Assert-True ($macosWfText -match 'pull_request:' -and $macosWfText -match 'workflow_dispatch:') 'macos-release.yml trigger posture changed unexpectedly.'
    Assert-True ($macosWfText -notmatch '(?m)^\s*(push|release):') 'macos-release.yml must remain dormant (no automatic push/release trigger).'

    Assert-WorkflowYaml -PythonExe $pythonExe -WorkflowPaths @(
        (Join-Path $root '.github\workflows\android-release.yml'),
        (Join-Path $root '.github\workflows\windows-release.yml'),
        $macosWf
    )

    Assert-MarkdownLinks -Files @(
        (Join-Path $root 'PROJECT.md'),
        (Join-Path $root 'docs\PROJECT-INDEX.md'),
        (Join-Path $root 'docs\gates\evidence\6b\6b-02-scope-macos-defer.md')
    )

    Assert-GitDiffClean
    Write-Output 'PASS: Gate 6B scope-macos-defer verification succeeded.'
}
elseif ($Case -eq 'release-ci') {
    & $pythonExe -B (Join-Path $root 'scripts\release-compliance\test-verify-release.py')
    Assert-True ($LASTEXITCODE -eq 0) 'test-verify-release.py failed.'
    & $pythonExe -B (Join-Path $root 'scripts\android-release\test-release-android.py')
    Assert-True ($LASTEXITCODE -eq 0) 'test-release-android.py failed.'

    $androidWf = Join-Path $root '.github\workflows\android-release.yml'
    Assert-WorkflowYaml -PythonExe $pythonExe -WorkflowPaths @($androidWf)
    $wfText = Get-Content -LiteralPath $androidWf -Raw -Encoding UTF8
    Assert-True ($wfText -notmatch '5A-06.*blocker|android-release-blocker-guard') 'Obsolete 5A-06 blocker guard still exists in android-release.yml.'
    foreach ($secret in @(
        'ZOWNLOAD_ANDROID_KEYSTORE_BASE64',
        'ZOWNLOAD_ANDROID_KEYSTORE_PASSWORD',
        'ZOWNLOAD_ANDROID_KEY_ALIAS',
        'ZOWNLOAD_ANDROID_KEY_PASSWORD'
    )) {
        Assert-True ($wfText.Contains($secret)) "android-release.yml is missing secret reference: $secret"
    }
    Assert-True ($wfText -match 'if:\s*always\(\)') 'android-release.yml must clean up decoded keystore under if: always().'
    Assert-True ($wfText -match 'apksigner' -and $wfText -match 'release-config\.json') 'android-release.yml must verify signed APK with apksigner and release-config.json.'
    Assert-True ($wfText -match '\*\.aab') 'android-release.yml must reject any generated .aab output.'
    Assert-True ($wfText -match 'scripts/release-compliance/verify-release\.py') 'android-release.yml must run unified verify-release.py.'

    $stageScript = Get-Content -LiteralPath (Join-Path $root 'scripts\android-engine\stage-android-package.ps1') -Raw -Encoding UTF8
    Assert-True ($stageScript -notmatch "-replace '/', '\\'") 'stage-android-package.ps1 must use cross-platform DirectorySeparatorChar instead of hardcoded backslash.'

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
    Assert-True ($forbidden.Count -eq 0) "Forbidden signing or Android binary tracked in git: $($forbidden -join ', ')"

    Assert-MarkdownLinks -Files @(
        (Join-Path $root 'docs\gates\evidence\6b\6b-03-release-ci.md')
    )
    Assert-GitDiffClean
    Write-Output 'PASS: Gate 6B release-ci verification succeeded.'
}
elseif ($Case -eq 'compliance') {
    $builder = Join-Path $root 'scripts\release-compliance\build-compliance-bundle.py'
    $tester = Join-Path $root 'scripts\release-compliance\test-compliance-bundle.py'
    & $pythonExe -B $tester
    Assert-True ($LASTEXITCODE -eq 0) 'test-compliance-bundle.py failed.'
    & $pythonExe -B $builder audit-licenses --repo-root $root
    Assert-True ($LASTEXITCODE -eq 0) 'build-compliance-bundle.py audit-licenses failed.'

    $smokeDir = Join-Path $root 'work\gate-6b\v3-smoke'
    if (Test-Path -LiteralPath $smokeDir) { Remove-Item -LiteralPath $smokeDir -Recurse -Force }
    & $pythonExe -B $builder build --repo-root $root --version '0.0.5' --output-dir $smokeDir
    Assert-True ($LASTEXITCODE -eq 0) 'build-compliance-bundle.py build smoke failed.'
    & $pythonExe -B $builder verify --dir $smokeDir
    Assert-True ($LASTEXITCODE -eq 0) 'build-compliance-bundle.py verify smoke failed.'

    $noticesPath = Join-Path $root 'docs\THIRD-PARTY-NOTICES.md'
    $noticesText = Get-Content -LiteralPath $noticesPath -Raw -Encoding UTF8
    Assert-True ($noticesText -notmatch 'Gate 0B redistribution plan|remain Gate 0C work|The unpublished draft is not a public compliance release|Before an Android package is assembled, Gate 5A-06 must record|Owner review is still required before any Android APK/build is shared') `
        'docs/THIRD-PARTY-NOTICES.md still contains stale draft/blocker wording.'
    Assert-True ($noticesText.Contains('Meriyah ISC') -and $noticesText.Contains('Astring MIT')) 'Meriyah ISC / Astring MIT notices missing from docs/THIRD-PARTY-NOTICES.md.'
    Assert-True ($noticesText.Contains('Android arm64/API 24') -and $noticesText.Contains('QuickJS 2026-06-04')) 'Android QuickJS notice wording missing from docs/THIRD-PARTY-NOTICES.md.'
    foreach ($comp in @(
        'CPython', 'bzip2', 'libffi', 'OpenSSL', 'SQLite', 'xz', 'zstd',
        'Brotli', 'certifi', 'charset-normalizer', 'idna', 'mutagen',
        'pycryptodomex', 'requests', 'urllib3', 'websockets',
        'yt-dlp', 'yt-dlp-ejs', 'QuickJS', 'FFmpeg', 'LAME', 'zlib'
    )) {
        Assert-True ($noticesText.IndexOf($comp, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) `
            "docs/THIRD-PARTY-NOTICES.md is missing Android engine component: $comp"
    }

    Assert-MarkdownLinks -Files @(
        $noticesPath,
        (Join-Path $root 'docs\gates\evidence\6b\6b-04-legal-compliance.md')
    )
    Assert-GitDiffClean
    Write-Output 'PASS: Gate 6B compliance verification succeeded.'
}
elseif ($Case -eq 'docs') {
    $readmePath = Join-Path $root 'README.md'
    $supportPath = Join-Path $root 'docs\SUPPORT.md'
    $evidencePath = Join-Path $root 'docs\gates\evidence\6b\6b-05-docs-support.md'

    $readmeText = Get-Content -LiteralPath $readmePath -Raw -Encoding UTF8
    $supportText = Get-Content -LiteralPath $supportPath -Raw -Encoding UTF8

    foreach ($stale in @(
        'not ready for a public release',
        'Android builds are experimental',
        'unpublished 0\.0\.1 draft',
        '5A-06'
    )) {
        Assert-True ($readmeText -notmatch $stale) "README.md contains stale text matching: $stale"
    }

    foreach ($required in @(
        'SmartScreen',
        'WebView2',
        'libfuse2',
        '\.deb',
        'arm64-v8a',
        'Install unknown apps',
        'Play Protect',
        'b2260319c0cad655bc1e13646005569966ba28ef307c685182fecdd85ab1d86b',
        'deferred post-v1',
        'copyright',
        'terms of service',
        'GPL-3\.0-or-later',
        'docs/THIRD-PARTY-NOTICES\.md',
        'docs/SUPPORT\.md',
        'compliance-v'
    )) {
        Assert-True ($readmeText -match $required) "README.md is missing required Section 8.6 / legal / compliance detail: $required"
    }

    foreach ($supportReq in @(
        'zero telemetry',
        '3 files',
        '2 MiB',
        'zownload\.log',
        '%LOCALAPPDATA%\\com\.zownload\.app\\logs\\zownload\.log',
        '\$XDG_DATA_HOME/com\.zownload\.app/logs/zownload\.log',
        '/data/user/0/com\.zownload\.app/logs/zownload\.log',
        'b2260319c0cad655bc1e13646005569966ba28ef307c685182fecdd85ab1d86b'
    )) {
        Assert-True ($supportText -match $supportReq) "docs/SUPPORT.md is missing required diagnostics/path detail: $supportReq"
    }

    Assert-MarkdownLinks -Files @($readmePath, $supportPath, $evidencePath)
    Assert-GitDiffClean
    Write-Output 'PASS: Gate 6B docs verification succeeded.'
}
elseif ($Case -eq 'rehearsal') {
    $tauriConf = Get-Content -LiteralPath (Join-Path $root 'src-tauri\tauri.conf.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    Assert-True ([string]$tauriConf.version -in @('0.0.5', '1.0.0')) "Expected tauri.conf.json version 0.0.5 or 1.0.0, found $($tauriConf.version)."

    $ghExe = 'C:\Program Files\GitHub CLI\gh.exe'
    Assert-True (Test-Path -LiteralPath $ghExe -PathType Leaf) "GitHub CLI missing at $ghExe"

    $verifyScript = Join-Path $root 'scripts\release-compliance\verify-release.py'
    $downloadDir = Join-Path $root 'work\gate-6b\rehearsal-0.0.5'
    $verifyArgs = @(
        '-B', $verifyScript, 'verify-github',
        '--tag', 'app-v0.0.5',
        '--draft-release-id', '462839830',
        '--version', '0.0.5',
        '--expected-state', 'prerelease',
        '--gh-path', $ghExe,
        '--download-dir', $downloadDir
    )
    $apksigner = Join-Path $env:LOCALAPPDATA 'Android\Sdk\build-tools\36.0.0\apksigner.bat'
    $pinnedJdk = Join-Path $root 'work\android\gate-5a\5a-03-cpython\host-tools\corretto-windows\jdk21.0.11_10'
    if (Test-Path -LiteralPath (Join-Path $pinnedJdk 'bin\java.exe') -PathType Leaf) {
        $env:JAVA_HOME = (Resolve-Path -LiteralPath $pinnedJdk).Path
        $env:PATH = "$env:JAVA_HOME\bin;$env:PATH"
    }
    if ((Test-Path -LiteralPath $apksigner -PathType Leaf) -and $env:JAVA_HOME -and (Test-Path -LiteralPath (Join-Path $env:JAVA_HOME 'bin\java.exe') -PathType Leaf)) {
        $verifyArgs += @('--apksigner', $apksigner)
    }
    & $pythonExe @verifyArgs
    Assert-True ($LASTEXITCODE -eq 0) 'verify-release.py verify-github failed for app-v0.0.5.'

    $complianceDir = Join-Path $root 'work\gate-6b\compliance-v0.0.5'
    if (Test-Path -LiteralPath $complianceDir -PathType Container) {
        & $pythonExe -B (Join-Path $root 'scripts\release-compliance\build-compliance-bundle.py') verify --dir $complianceDir
        Assert-True ($LASTEXITCODE -eq 0) 'Local compliance-v0.0.5 SHA256SUMS verification failed.'
    }

    $evidencePath = Join-Path $root 'docs\gates\evidence\6b\6b-06-rehearsal-release.md'
    $evidenceText = Get-Content -LiteralPath $evidencePath -Raw -Encoding UTF8
    foreach ($runId in @('46340691555', '46345789250', '46348855545', '46341809854')) {
        Assert-True ($evidenceText.Contains($runId)) "6b-06-rehearsal-release.md is missing CI run ID $runId."
    }

    Assert-MarkdownLinks -Files @($evidencePath)
    Assert-GitDiffClean
    Write-Output 'PASS: Gate 6B rehearsal verification succeeded.'
}
elseif ($Case -eq 'install-matrix') {
    $matrixPath = Join-Path $root 'docs\gates\evidence\6b\6b-07-install-update-matrix.md'
    Assert-True (Test-Path -LiteralPath $matrixPath -PathType Leaf) "Missing $matrixPath"
    $matrixText = Get-Content -LiteralPath $matrixPath -Raw -Encoding UTF8
    foreach ($required in @(
        'NSIS',
        'WiX',
        '\.exe',
        '\.msi',
        '\.AppImage',
        '\.deb',
        'OnePlus BE2011',
        'keytool',
        'B2:26:03:19:C0:CA:D6:55:BC:1E:13:64:60:05:56:99:66:BA:28:EF:30:7C:68:51:82:FE:CD:D8:5A:B1:D8:6B'
    )) {
        Assert-True ($matrixText -match $required) "6b-07-install-update-matrix.md is missing required entry: $required"
    }
    Assert-MarkdownLinks -Files @($matrixPath)
    Assert-GitDiffClean
    Write-Output 'PASS: Gate 6B install-matrix verification succeeded.'
}
elseif ($Case -eq 'checkpoint') {
    $checkpointPath = Join-Path $root 'docs\gates\evidence\6b\checkpoint.md'
    $tasksPath = Join-Path $root 'docs\gates\evidence\6b\tasks.md'
    $optCheckpointPath = Join-Path $root 'docs\gates\evidence\opt\checkpoint.md'
    $statePath = Join-Path $root 'docs\STATE.md'
    $gate6bPath = Join-Path $root 'docs\gates\gate-6b.md'
    $gateOptPath = Join-Path $root 'docs\gates\gate-optimization.md'

    foreach ($reqFile in @($checkpointPath, $tasksPath, $optCheckpointPath, $statePath, $gate6bPath, $gateOptPath)) {
        Assert-True (Test-Path -LiteralPath $reqFile -PathType Leaf) "Missing checkpoint document: $reqFile"
    }

    $checkpointText = Get-Content -LiteralPath $checkpointPath -Raw -Encoding UTF8
    foreach ($n in 1..36) {
        $acId = 'AC-{0:D2}' -f $n
        Assert-True ($checkpointText.Contains($acId)) "docs/gates/evidence/6b/checkpoint.md is missing traceability row for $acId."
    }

    $tauriConf = Get-Content -LiteralPath (Join-Path $root 'src-tauri\tauri.conf.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    $tauriProps = Get-Content -LiteralPath (Join-Path $root 'src-tauri\gen\android\app\tauri.properties') -Raw -Encoding UTF8
    $propMatch = [regex]::Match($tauriProps, '(?m)^tauri\.android\.versionName=(.+)$')
    Assert-True $propMatch.Success 'Missing tauri.android.versionName in tauri.properties.'
    Assert-True ($propMatch.Groups[1].Value.Trim() -ceq [string]$tauriConf.version) `
        "Version mismatch between tauri.conf.json ($($tauriConf.version)) and tauri.properties ($($propMatch.Groups[1].Value.Trim()))."

    $stateLines = @(Get-Content -LiteralPath $statePath -Encoding UTF8)
    Assert-True ($stateLines.Count -le 70) "docs/STATE.md exceeds 70 lines ($($stateLines.Count) lines)."

    $all6bMd = @(Get-ChildItem -LiteralPath (Join-Path $root 'docs\gates\evidence\6b') -Filter '*.md' | ForEach-Object { $_.FullName })
    Assert-MarkdownLinks -Files (@($statePath, $gate6bPath, $gateOptPath, $optCheckpointPath) + $all6bMd)
    Assert-GitDiffClean
    Write-Output 'PASS: Gate 6B checkpoint verification succeeded.'
}
else {
    throw "Verification case '$Case' is not implemented yet in scripts/release-compliance/verify.ps1."
}
