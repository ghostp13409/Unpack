<#
Kept so older notes still work. Everything now happens in install.ps1, which installs the window program,
the console command, the skills and a Start menu shortcut.

  powershell -ExecutionPolicy Bypass -File support\install-cli.ps1
#>
param(
    [switch]$SkipBuild,
    [switch]$NoShortcut
)
$ErrorActionPreference = 'Stop'
& (Join-Path $PSScriptRoot 'install.ps1') @PSBoundParameters
