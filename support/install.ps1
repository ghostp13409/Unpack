<#
Builds Unpack and installs it for the current Windows user. Run from the repo folder:

  powershell -ExecutionPolicy Bypass -File support\install.ps1

Switches:
  -SkipBuild    install what is already built (src-tauri\target\release) and build nothing
  -NoShortcut   do not make the Start menu shortcut

What it does, in this order:
  1. Pre-flight: finds everything that is missing, prints one plain line for each, and stops before changing anything.
  2. Builds the window program (unpack.exe) and the console command (unpack-cli.exe).
  3. Data folder: if exactly one older Unpack data folder exists and the new default has no database,
     writes %LOCALAPPDATA%\Unpack\data-dir.txt so the app keeps using the older folder. A database is never moved or copied.
  4. Backs up the database it will use (tasks.backup-<time>.db next to it, newest five kept).
  5. Installs by rename-then-copy (a running program keeps its old file open):
       %LOCALAPPDATA%\Unpack\unpack.exe       the window program
       %LOCALAPPDATA%\Unpack\bin\unpack.exe   the console command (this folder goes on your user PATH)
  6. Copies the skills in support\skills to ~\.claude\skills.
  7. Makes a Start menu shortcut.
It adds no Defender exclusions and no start-up entries.
#>
param(
    [switch]$SkipBuild,
    [switch]$NoShortcut
)
$ErrorActionPreference = 'Stop'

$repo = Split-Path -Parent $PSScriptRoot
$manifest = Join-Path $repo 'src-tauri\Cargo.toml'
$release = Join-Path $repo 'src-tauri\target\release'
$builtApp = Join-Path $release 'unpack.exe'      # window program (bin "unpack")
$builtCli = Join-Path $release 'unpack-cli.exe'  # console command (bin "unpack-cli")
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$home_ = Join-Path $env:LOCALAPPDATA 'Unpack'
$bin = Join-Path $home_ 'bin'

# ---------------------------------------------------------------- 1. Pre-flight

function Get-Major([string]$text) {
    if ($text -match '(\d+)\.(\d+)') { return @([int]$Matches[1], [int]$Matches[2]) }
    return @(0, 0)
}

$missing = New-Object System.Collections.Generic.List[string]
$notes = New-Object System.Collections.Generic.List[string]

if (-not (Test-Path (Join-Path $repo 'src-tauri\Cargo.toml'))) {
    $missing.Add("This is not the Unpack folder: $manifest was not found. Run the script from a copy of the repo.")
}

if ($SkipBuild) {
    if (-not (Test-Path $builtApp)) { $missing.Add("Nothing is built yet: $builtApp was not found. Run again without -SkipBuild.") }
    if (-not (Test-Path $builtCli)) { $missing.Add("Nothing is built yet: $builtCli was not found. Run again without -SkipBuild.") }
} else {
    $node = Get-Command node -ErrorAction SilentlyContinue
    if (-not $node) {
        $missing.Add('Node.js is missing. Install it: winget install OpenJS.NodeJS.LTS (then open a new terminal).')
    } else {
        $v = Get-Major ((& node --version) -join '')
        if ($v[0] -lt 20) { $missing.Add("Node.js 20 or newer is needed (found $($v[0]).$($v[1])). Install it: winget install OpenJS.NodeJS.LTS") }
    }
    if (-not (Get-Command npm.cmd -ErrorAction SilentlyContinue)) {
        $missing.Add('npm is missing. It comes with Node.js: winget install OpenJS.NodeJS.LTS')
    }
    $cargo = Get-Command cargo -ErrorAction SilentlyContinue
    if (-not $cargo) {
        $missing.Add('Rust is missing. Install it: winget install Rustlang.Rustup, then open a new terminal and run: rustup default stable')
    } else {
        $v = Get-Major ((& rustc --version) -join '')
        if ($v[0] -eq 1 -and $v[1] -lt 90) { $missing.Add("Rust 1.90 or newer is needed (found $($v[0]).$($v[1])). Run: rustup update stable") }
    }
    # The C++ build tools: look for the compiler component with the Visual Studio locator.
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    $tools = $null
    if (Test-Path $vswhere) {
        $tools = & $vswhere -products '*' -latest -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    }
    if (-not $tools) {
        $missing.Add('The Visual Studio C++ build tools are missing (a large download). Install: winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"')
    }
    # WebView2 comes with Windows 10 and 11; only say something when it cannot be found.
    $wv = 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
    $wvUser = 'HKCU:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
    if (-not (Test-Path $wv) -and -not (Test-Path $wvUser)) {
        $notes.Add('The WebView2 runtime was not found. Unpack needs it to show its window: https://developer.microsoft.com/microsoft-edge/webview2/')
    }
}

if (-not (Get-Command claude -ErrorAction SilentlyContinue)) {
    $notes.Add('Claude Code was not found on PATH. Unpack needs it, signed in with a Claude account. Install it from https://claude.com/claude-code and sign in yourself.')
}
$herdrApp = Join-Path $env:LOCALAPPDATA 'Programs\herdr-app\herdr-app.exe'
if (-not (Get-Command herdr -ErrorAction SilentlyContinue) -and -not (Test-Path $herdrApp)) {
    $notes.Add('Herdr was not found (the desktop app or the terminal version). Task sessions run in it. Get it from https://herdr.dev')
}

if ($missing.Count -gt 0) {
    Write-Host ''
    Write-Host 'Unpack cannot be installed yet. Fix these first:' -ForegroundColor Red
    foreach ($m in $missing) { Write-Host "  - $m" }
    foreach ($n in $notes) { Write-Host "  (also) $n" }
    Write-Host ''
    exit 1
}

# ---------------------------------------------------------------- 2. Build

if (-not $SkipBuild) {
    Push-Location $repo
    try {
        if (-not (Test-Path (Join-Path $repo 'node_modules'))) {
            Write-Host 'Installing the front end packages (npm install)...'
            & npm.cmd install
            if ($LASTEXITCODE -ne 0) { throw 'npm install failed.' }
        }
        # The window program has the front end built into it, so it has to come from the Tauri build.
        # --no-bundle: build the programs only and skip the installer package (not needed here, and much faster).
        Write-Host 'Building Unpack (the first build takes several minutes)...'
        & npm.cmd run tauri -- build --no-bundle
        if ($LASTEXITCODE -ne 0) { throw 'The app build failed.' }
        # Tauri builds every program of the package, so the console command is normally there already.
        # Build it on its own only when it is missing (a separate build would rebuild the shared parts with other settings).
        if (-not (Test-Path $builtCli)) {
            Write-Host 'Building the console command...'
            & cargo build --release --bin unpack-cli --manifest-path $manifest
            if ($LASTEXITCODE -ne 0) { throw 'The console command build failed.' }
        }
    } finally {
        Pop-Location
    }
}
if (-not (Test-Path $builtApp)) { throw "Not found: $builtApp" }
if (-not (Test-Path $builtCli)) { throw "Not found: $builtCli" }

# ---------------------------------------------------------------- 3. Data folder

New-Item -ItemType Directory -Force $home_ | Out-Null
$pointer = Join-Path $home_ 'data-dir.txt'
$own = Join-Path $env:APPDATA 'Unpack'
$data = $null
if ($env:UNPACK_DATA_DIR) {
    $data = $env:UNPACK_DATA_DIR
} else {
    if (Test-Path $pointer) {
        $first = (Get-Content $pointer -TotalCount 1)
        if ($first) {
            $first = $first.Trim()
            if ($first -and (Test-Path $first)) { $data = $first }
        }
    }
    if (-not $data) {
        if (-not (Test-Path (Join-Path $own 'tasks.db'))) {
            # An older install may keep its data in another %APPDATA% folder. Point at it; never move or copy it.
            $older = @(Get-ChildItem $env:APPDATA -Directory -Filter '*unpack*' -ErrorAction SilentlyContinue |
                Where-Object { $_.Name -ne 'Unpack' -and (Test-Path (Join-Path $_.FullName 'tasks.db')) })
            if ($older.Count -eq 1) {
                [System.IO.File]::WriteAllText($pointer, $older[0].FullName, (New-Object System.Text.UTF8Encoding($false)))
                $data = $older[0].FullName
                Write-Host "Found your earlier data in $data. Unpack will keep using it (written to $pointer)."
            } elseif ($older.Count -gt 1) {
                Write-Host "More than one earlier data folder was found in $env:APPDATA. Not choosing for you."
                Write-Host "To keep one, write its full path on the first line of $pointer."
            }
        }
        if (-not $data) { $data = $own }
    }
}

# ---------------------------------------------------------------- 4. Back up the database

$dbFile = Join-Path $data 'tasks.db'
if (Test-Path $dbFile) {
    # The new console command makes a consistent copy before anything of the new version opens the database.
    $backup = Join-Path $data "tasks.backup-$stamp.db"
    & $builtCli backup $backup
    if ($LASTEXITCODE -ne 0) { throw 'The backup failed; nothing was installed.' }
    Write-Host "Backed up the database to $backup"
    Get-ChildItem $data -Filter 'tasks.backup-*.db' | Sort-Object Name -Descending | Select-Object -Skip 5 |
        ForEach-Object { try { Remove-Item $_.FullName -ErrorAction Stop } catch { } }
}

# ---------------------------------------------------------------- 5. Install

function Install-Program([string]$from, [string]$to) {
    $dir = Split-Path -Parent $to
    $base = [System.IO.Path]::GetFileNameWithoutExtension($to)
    New-Item -ItemType Directory -Force $dir | Out-Null
    # A running copy cannot be overwritten, but it can be renamed.
    if (Test-Path $to) { Rename-Item $to "$base.old-$stamp.exe" }
    Copy-Item $from $to -Force
    # Delete old copies from more than 7 days ago, unless something still holds them open.
    Get-ChildItem $dir -Filter "$base.old-*.exe" | ForEach-Object {
        if ($_.Name -match '\.old-(\d{8}-\d{6})\.exe$') {
            try {
                $when = [datetime]::ParseExact($Matches[1], 'yyyyMMdd-HHmmss', $null)
                if ($when -lt (Get-Date).AddDays(-7)) { Remove-Item $_.FullName -ErrorAction Stop }
            } catch { }
        }
    }
}

$targetApp = Join-Path $home_ 'unpack.exe'
$targetCli = Join-Path $bin 'unpack.exe'
Install-Program $builtApp $targetApp
Install-Program $builtCli $targetCli

# Add the console folder to the user PATH once, keeping the stored text (with its %VARIABLES%) as it is.
$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
try {
    $raw = [string]$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
    $has = $false
    foreach ($part in ($raw -split ';')) { if ($part.TrimEnd('\') -ieq $bin) { $has = $true } }
    if (-not $has) {
        $kind = [Microsoft.Win32.RegistryValueKind]::ExpandString
        if ($key.GetValueNames() -contains 'Path') { $kind = $key.GetValueKind('Path') }
        $new = $bin
        if ($raw) { $new = $raw.TrimEnd(';') + ';' + $bin }
        $key.SetValue('Path', $new, $kind)
        # Setting and clearing a throwaway variable tells running programs that the environment changed.
        [Environment]::SetEnvironmentVariable('UNPACK_PATH_REFRESH', '1', 'User')
        [Environment]::SetEnvironmentVariable('UNPACK_PATH_REFRESH', $null, 'User')
        Write-Host "Added $bin to your PATH. Terminals that are already open will not see it; open a new one."
    }
} finally {
    $key.Close()
}

# ---------------------------------------------------------------- 6. Skills

$skillsTo = Join-Path $env:USERPROFILE '.claude\skills'
New-Item -ItemType Directory -Force $skillsTo | Out-Null
$skillsFrom = Join-Path $repo 'support\skills'
$copied = @()
if (Test-Path $skillsFrom) {
    foreach ($dir in (Get-ChildItem $skillsFrom -Directory)) {
        Copy-Item $dir.FullName $skillsTo -Recurse -Force
        $copied += $dir.Name
    }
}

# ---------------------------------------------------------------- 7. Start menu shortcut

$shortcut = $null
if (-not $NoShortcut) {
    $programs = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
    New-Item -ItemType Directory -Force $programs | Out-Null
    $shortcut = Join-Path $programs 'Unpack.lnk'
    $shell = New-Object -ComObject WScript.Shell
    $link = $shell.CreateShortcut($shortcut)
    $link.TargetPath = $targetApp
    $link.WorkingDirectory = $home_
    $link.Description = 'Unpack'
    $link.Save()
}

# ---------------------------------------------------------------- Check and report

& $targetCli config get record.default_folder | Out-Null
if ($LASTEXITCODE -ne 0) { throw "The installed command did not run: $targetCli" }

Write-Host ''
Write-Host 'Installed:'
Write-Host "  window program   $targetApp"
Write-Host "  console command  $targetCli   (folder on your PATH: $bin)"
Write-Host "  data folder      $data"
if ($copied.Count -gt 0) { Write-Host "  skills           $($copied -join ', ')  (in $skillsTo)" }
if ($shortcut) { Write-Host "  Start menu       $shortcut" }
foreach ($n in $notes) { Write-Host "  note: $n" }
Write-Host ''
Write-Host 'Open Unpack from the Start menu.'
