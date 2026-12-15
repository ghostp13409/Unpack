<#
Updates Unpack from its repo: pulls the newest version, then builds and installs it.

  powershell -ExecutionPolicy Bypass -File support\update.ps1

Stops with a plain message when the repo has local changes or cannot be fast-forwarded.
-SkipBuild and -NoShortcut are passed on to install.ps1.
#>
param(
    [switch]$SkipBuild,
    [switch]$NoShortcut
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot

if (-not (Get-Command git -ErrorAction SilentlyContinue)) {
    Write-Host 'Git is missing. Install it: winget install Git.Git (then open a new terminal).' -ForegroundColor Red
    exit 1
}

$changes = @(& git -C $repo status --porcelain --untracked-files=no)
if ($changes.Count -gt 0) {
    Write-Host 'This folder has changes that are not saved in git, so Unpack will not pull over them:' -ForegroundColor Red
    foreach ($c in $changes) { Write-Host "  $c" }
    Write-Host 'Commit or stash them (or ask Claude Code to), then run this again.'
    exit 1
}

& git -C $repo pull --ff-only
if ($LASTEXITCODE -ne 0) {
    Write-Host 'The pull did not work. Your copy has its own commits or the network is down. Nothing was installed.' -ForegroundColor Red
    exit 1
}

& (Join-Path $PSScriptRoot 'install.ps1') @PSBoundParameters
