# SPDX-License-Identifier: GPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 zahidzta

param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('a11y', 'diagnostics', 'performance')]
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
