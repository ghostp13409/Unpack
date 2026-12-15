# Installing Unpack (for a Claude Code session)

You are installing Unpack for the person in front of you. Work in this folder (the repo root). Use Windows PowerShell.
Do each step, check the result, and say in plain words what you are doing. macOS is not supported yet.

Rules for you:

- Install small tools without asking (section 3). Ask first for the big or personal ones.
- Never sign in to Claude Code for the person. They do that themselves.
- Do not skip a failed step. Read the message, fix the cause, run the step again.

## 1. What Unpack needs

| Need | Why |
|---|---|
| Windows 10 or 11 | the only supported system |
| git | to get and update the code |
| Node.js 20 or newer | builds the window |
| Rust 1.90 or newer (rustup) | builds the program |
| Visual Studio C++ build tools | Rust needs them to link on Windows |
| WebView2 runtime | draws the window (already on Windows 10 and 11) |
| Claude Code, signed in with a Claude account | runs the front desks and task sessions |
| Herdr (desktop app or terminal version) | where each task's session runs |

## 2. Check what is there

Run each line. After it, the good answer is written.

```powershell
[Environment]::OSVersion.Version          # Major 10
git --version                             # git version 2.x
node --version                            # v20 or higher
npm.cmd --version                         # any version
rustc --version                           # rustc 1.90 or higher
& "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -products * -latest -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath   # prints a folder
(Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}' -ErrorAction SilentlyContinue).pv   # prints a version
claude --version                          # prints a version
claude auth status                        # JSON with "loggedIn": true and "authMethod": "claude.ai"
Get-Command herdr -ErrorAction SilentlyContinue; Test-Path "$env:LOCALAPPDATA\Programs\herdr-app\herdr-app.exe"   # a command, or True
```

A command that is "not recognized" means it is missing (or installed but not yet on this window's PATH; see section 3).
Make a list of what is missing, then go on.

## 3. What to install, and what to ask first

**You may install these without asking.** Use `winget`:

```powershell
winget install --id Git.Git -e --accept-package-agreements --accept-source-agreements
winget install --id OpenJS.NodeJS.LTS -e --accept-package-agreements --accept-source-agreements
winget install --id Rustlang.Rustup -e --accept-package-agreements --accept-source-agreements
rustup default stable          # if "rustup" is not found, run rustup-init -y first
```

A program installed a moment ago is not on the PATH of the window you are in. Refresh it, then check again:

```powershell
$env:Path = [Environment]::GetEnvironmentVariable('Path','Machine') + ';' + [Environment]::GetEnvironmentVariable('Path','User')
```

**Ask first.** Say what it is, how big it is, and wait for a yes:

- **The Visual Studio C++ build tools.** A large download (several GB) that takes a while. Only when the check above printed nothing.
  After a yes:
  `winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"`
- **Herdr.** The person chooses the desktop app or the terminal version. Both are at https://herdr.dev. Do not pick for them.
  Unpack finds out which one is there (Settings, "Where sessions run", can change it).
- **Claude Code.** If it is missing, tell the person to install it from https://claude.com/claude-code, then run `claude`
  and sign in with their Claude account (not an API key). Wait until `claude auth status` shows `"loggedIn": true`.
  You never type their login for them.

## 4. Build and install

From the repo root:

```powershell
powershell -ExecutionPolicy Bypass -File support\install.ps1
```

This checks everything first and prints one line for each thing that is missing (fix them, run it again). Then it builds
the window program and the console command (the first build takes several minutes), backs up the database if there is one,
and installs:

- `%LOCALAPPDATA%\Unpack\unpack.exe`: the window program
- `%LOCALAPPDATA%\Unpack\bin\unpack.exe`: the console command (`bin` is added to the user PATH)
- the skills from `support\skills` into `%USERPROFILE%\.claude\skills`
- a Start menu shortcut (add `-NoShortcut` to skip it)

If the person had an older install, the script keeps using its data folder. It never moves or copies a database.
It ends with "Open Unpack from the Start menu." To install what is already built, add `-SkipBuild`.

## 5. First open

Tell the person to open Unpack from the Start menu (or start `"$env:LOCALAPPDATA\Unpack\unpack.exe"` for them).
The first time, a welcome sheet asks four short things. Each has Skip, and there is "Skip all":

1. their name, and whether Claude is ready;
2. where sessions run (Herdr app or terminal version, with a link to get Herdr when neither is found);
3. how they work: where asks reach them, what they run their work with, anything a front desk should always or never do,
   and where their projects are;
4. bringing in the sessions they already have in Herdr.

Everything can be changed later in Settings.

## 6. Register the MCP server (optional)

This lets any Claude Code session read and change the person's tasks. Ask first; it is optional.

```powershell
claude mcp add --scope user unpack -- "$env:LOCALAPPDATA\Unpack\unpack.exe" --mcp
```

Check with `claude mcp list`: `unpack` should be listed.

## 7. What to tell the person at the end

Five lines at most. For example:

1. Unpack is installed. Open it from the Start menu.
2. Type or paste anything into the box on Home; the front desk finds the right task and hands it on.
3. Each task gets its own Claude Code session in Herdr. Questions and results come back to the Needs you button.
4. Your data is in `<the data folder the script printed>`; it keeps five backups there.
5. To update later, ask me: "update Unpack".

## 8. Updating

```powershell
powershell -ExecutionPolicy Bypass -File support\update.ps1
```

It runs `git pull --ff-only`, then `support\install.ps1`. If the folder has local changes it stops and says so; show
the person what changed and ask what to do. It never discards anything. A copy of the database is made first. Running
sessions keep working: the old program file is renamed, not overwritten, and old copies are deleted after 7 days.

## 9. Removing

Ask the person to confirm. The data folder (their tasks and records) is **kept** unless they say to delete it.

```powershell
claude mcp remove unpack --scope user                        # only if it was registered
Remove-Item "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Unpack.lnk" -ErrorAction SilentlyContinue
Remove-Item "$env:USERPROFILE\.claude\skills\unpack-front-desk","$env:USERPROFILE\.claude\skills\right-size" -Recurse -ErrorAction SilentlyContinue
# the programs; data-dir.txt (if it exists) stays, because it says where the data is
Get-ChildItem "$env:LOCALAPPDATA\Unpack" | Where-Object { $_.Name -ne 'data-dir.txt' } | Remove-Item -Recurse -Force
```

Then take `%LOCALAPPDATA%\Unpack\bin` out of the user PATH (Settings, System, About, Advanced system settings,
Environment Variables), or run:

```powershell
$p = [Environment]::GetEnvironmentVariable('Path','User') -split ';' | Where-Object { $_ -and $_ -ne "$env:LOCALAPPDATA\Unpack\bin" }
[Environment]::SetEnvironmentVariable('Path', ($p -join ';'), 'User')
```

Not removed: the data folder (`%APPDATA%\Unpack`, or the folder named in `data-dir.txt`), the person's own `Unpack` folder in
their user folder (work copies), and Claude Code and Herdr. Delete the data folder only if the person asks you to.

## 10. Troubleshooting

- **Defender flags or quarantines `unpack.exe`.** The program is not signed, so Defender's machine-learning check can
  guess wrong. Open Windows Security, Protection history, restore it, and allow it. Do not add folder-wide exclusions without
  asking. Run `support\install.ps1 -SkipBuild` afterwards to put the file back.
- **`unpack` is not found in a terminal.** The PATH change is only seen by terminals opened after the install. Open a
  new one, or for this window run the PATH refresh line from section 3. Check: `Get-Command unpack`.
- **"Herdr is not running. Open Herdr, then try again."** Start the Herdr desktop app (or the terminal version) and try
  again. If the person has both, pick one in Settings, "Where sessions run", and press Re-check.
- **"Herdr is not installed."** Get it from https://herdr.dev, or set its program path in Settings.
- **Claude Code not found.** Install it from https://claude.com/claude-code, open a new terminal, run `claude`, and let the
  person sign in. If it is installed in an odd place, set its path in Settings, "Set the path".
- **The build fails on `link.exe` or "linker not found".** The C++ build tools are missing: see section 3.
- **`npm run tauri` fails with a missing package.** Run `npm install` in the repo root, then run the install again.
- **The install says the earlier data folder was not chosen.** More than one old folder was found. Ask the person which
  one is theirs and write its full path on the first line of `%LOCALAPPDATA%\Unpack\data-dir.txt`.
