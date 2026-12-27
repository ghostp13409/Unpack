#!/bin/bash
# Builds Unpack and installs it for the current person on a Mac. Run from the repo folder:
#
#   bash support/install.sh
#
# Options:
#   --skip-build    install what is already built (src-tauri/target/release) and build nothing
#   --app PATH      install a downloaded Unpack.app or .dmg instead of building (implies --skip-build)
#   --cli PATH      the `unpack` command that goes with --app (else the one inside the app is used)
#   --no-shortcut   accepted for parity with install.ps1; a Mac needs no shortcut
#
# What it does, in this order:
#   1. Pre-flight: finds everything that is missing, prints one plain line for each, and stops before changing anything.
#   2. Builds Unpack.app and the console command (unpack-cli).
#   3. Data folder: UNPACK_DATA_DIR, else the folder named in data-dir.txt, else ~/Library/Application Support/Unpack.
#      A database is never moved or copied.
#   4. Backs up the database it will use (tasks.backup-<time>.db next to it, newest five kept).
#   5. Installs Unpack.app into ~/Applications (or replaces the one in /Applications when that folder is writable),
#      moving the old one aside, and the console command to ~/.local/bin/unpack.
#   6. Adds ~/.local/bin to PATH in ~/.zprofile when it is not there.
#   7. Copies the skills in support/skills to ~/.claude/skills.
# It never stops a running program or Claude session, adds no login item, and does not remove the Mac's download check.

if [ -n "${ZSH_VERSION:-}" ]; then emulate sh; fi
set -eu

say() { printf '%s\n' "$*"; }
die() { printf '%s\n' "$*" >&2; exit 1; }

repo=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
manifest="$repo/src-tauri/Cargo.toml"
target="${CARGO_TARGET_DIR:-$repo/src-tauri/target}"
built_app="$target/release/bundle/macos/Unpack.app"
built_cli="$target/release/unpack-cli"
bin="$HOME/.local/bin"
# Only tests set this, so they never look at the real /Applications.
system_apps="${UNPACK_SYSTEM_APPS:-/Applications}"
stamp=$(date +%Y%m%d-%H%M%S)

skip_build=0
from_app=""
from_cli=""
while [ $# -gt 0 ]; do
    case "$1" in
        --skip-build) skip_build=1 ;;
        --no-shortcut) ;;
        --app) [ $# -ge 2 ] || die "--app needs a path."; from_app="$2"; skip_build=1; shift ;;
        --cli) [ $# -ge 2 ] || die "--cli needs a path."; from_cli="$2"; shift ;;
        -h|--help) sed -n '2,11p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) die "Unknown option: $1 (try --help)" ;;
    esac
    shift
done

[ "$(uname -s)" = Darwin ] || die "This script is for macOS. On Windows run support\\install.ps1."

# Tools installed a moment ago, or missing from this shell's PATH, are still found.
PATH="$PATH:$HOME/.cargo/bin:$bin:/opt/homebrew/bin:/usr/local/bin"
export PATH

tmp=$(mktemp -d)
mounted=""
cleanup() {
    if [ -n "$mounted" ]; then hdiutil detach "$mounted" -quiet >/dev/null 2>&1 || true; fi
    rm -rf "$tmp"
}
trap cleanup EXIT

# ---------------------------------------------------------------- 1. Pre-flight

missing=""
notes=""
need() { missing="$missing  - $1
"; }
note() { notes="$notes  note: $1
"; }

# at_least "v22.12.0" 22 12
at_least() {
    v=${1#v}
    major=${v%%.*}
    rest=${v#*.}
    minor=${rest%%.*}
    case "$major$minor" in ''|*[!0-9]*) return 1 ;; esac
    [ "$major" -gt "$2" ] || { [ "$major" -eq "$2" ] && [ "$minor" -ge "$3" ]; }
}

[ -f "$manifest" ] || need "This is not the Unpack folder: $manifest was not found. Run the script from a copy of the repo."

if [ -n "$from_app" ]; then
    [ -e "$from_app" ] || need "Not found: $from_app"
    if [ -n "$from_cli" ] && [ ! -f "$from_cli" ]; then need "Not found: $from_cli"; fi
elif [ "$skip_build" = 1 ]; then
    [ -d "$built_app" ] || need "Nothing is built yet: $built_app was not found. Run again without --skip-build."
    [ -f "$built_cli" ] || need "Nothing is built yet: $built_cli was not found. Run again without --skip-build."
else
    xcode-select -p >/dev/null 2>&1 || need "The Xcode command line tools are missing. Install them: xcode-select --install (a window opens; press Install)."
    if ! command -v node >/dev/null 2>&1; then
        need "Node.js is missing. Install it: brew install node (or the installer from https://nodejs.org)."
    else
        nv=$(node --version)
        if at_least "$nv" 22 12; then :
        elif at_least "$nv" 20 19 && ! at_least "$nv" 21 0; then :
        else need "Node.js 22.12 or newer is needed (found $nv). Install it: brew install node (or https://nodejs.org)."
        fi
    fi
    command -v npm >/dev/null 2>&1 || need "npm is missing. It comes with Node.js."
    if ! command -v cargo >/dev/null 2>&1 || ! command -v rustc >/dev/null 2>&1; then
        need "Rust is missing. Install it: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
    else
        rv=$(rustc --version | awk '{print $2}')
        at_least "$rv" 1 90 || need "Rust 1.90 or newer is needed (found $rv). Run: rustup update stable"
    fi
fi

command -v claude >/dev/null 2>&1 || [ -x "$HOME/.claude/local/claude" ] ||
    note "Claude Code was not found. Unpack needs it, signed in with a Claude account. See https://claude.com/claude-code and sign in yourself."
if ! command -v herdr >/dev/null 2>&1 && ! command -v herdr-app >/dev/null 2>&1 &&
    [ ! -d "$HOME/Applications/Herdr.app" ] && [ ! -d "$system_apps/Herdr.app" ]; then
    note "Herdr was not found. Task sessions run in it. Get it from https://herdr.dev"
fi

if [ -n "$missing" ]; then
    printf '\nUnpack cannot be installed yet. Fix these first:\n%s%s\n' "$missing" "$notes"
    exit 1
fi

# ---------------------------------------------------------------- 2. Build, or take the download

if [ "$skip_build" = 0 ]; then
    cd "$repo"
    if [ ! -d node_modules ]; then
        say "Installing the front end packages (npm install)..."
        npm install || die "npm install failed."
    fi
    say "Building Unpack (the first build takes several minutes)..."
    npm run tauri -- build --bundles app || die "The app build failed."
    if [ ! -f "$built_cli" ]; then
        say "Building the console command..."
        cargo build --release --bin unpack-cli --manifest-path "$manifest" || die "The console command build failed."
    fi
fi

app_src="$built_app"
cli_src="$built_cli"
if [ -n "$from_app" ]; then
    case "$from_app" in
        *.dmg)
            mkdir "$tmp/mnt"
            hdiutil attach "$from_app" -nobrowse -readonly -mountpoint "$tmp/mnt" -quiet || die "Could not open $from_app"
            mounted="$tmp/mnt"
            app_src="$tmp/mnt/Unpack.app" ;;
        *) app_src="${from_app%/}" ;;
    esac
    cli_src="${from_cli:-$app_src/Contents/MacOS/unpack-cli}"
fi
[ -f "$app_src/Contents/MacOS/unpack" ] || die "Not an Unpack app: $app_src"
[ -f "$cli_src" ] || die "The console command was not found: $cli_src (give it with --cli PATH)"

# A copy of the command that can be run here, whatever permissions the download kept.
cp "$cli_src" "$tmp/unpack-cli"
chmod 755 "$tmp/unpack-cli"

# ---------------------------------------------------------------- 3. Data folder

support_dir="$HOME/Library/Application Support/Unpack"
pointer="$support_dir/data-dir.txt"
data="${UNPACK_DATA_DIR:-}"
if [ -z "$data" ] && [ -f "$pointer" ]; then
    # First line, without a byte order mark, carriage return or surrounding spaces.
    first=$(sed -n "1{s/^$(printf '\357\273\277')//;s/$(printf '\r')\$//;s/^[[:space:]]*//;s/[[:space:]]*\$//;p;}" "$pointer")
    if [ -n "$first" ] && [ -d "$first" ]; then data="$first"; fi
fi
[ -n "$data" ] || data="$support_dir"

# ---------------------------------------------------------------- 4. Back up the database

if [ -f "$data/tasks.db" ]; then
    # The new console command makes a consistent copy before anything of the new version opens the database.
    backup="$data/tasks.backup-$stamp.db"
    "$tmp/unpack-cli" backup "$backup" || die "The backup failed; nothing was installed. If this is a downloaded copy, macOS may have blocked it: see INSTALL.md, \"Installing a downloaded copy\"."
    say "Backed up the database to $backup"
    # The names hold the time, so the glob lists them oldest first. Keep the newest five.
    count=0
    for f in "$data"/tasks.backup-*.db; do [ -e "$f" ] && count=$((count + 1)); done
    for f in "$data"/tasks.backup-*.db; do
        [ "$count" -gt 5 ] || break
        rm -f "$f" || true
        count=$((count - 1))
    done
fi

# ---------------------------------------------------------------- 5. Install

apps="$HOME/Applications"
if [ -d "$system_apps/Unpack.app" ]; then
    if [ -w "$system_apps" ] && [ -w "$system_apps/Unpack.app" ]; then
        apps="$system_apps"
    else
        note "There is also an Unpack.app in $system_apps that this account cannot change. Remove it, so only the new one is opened."
    fi
fi
app="$apps/Unpack.app"
mkdir -p "$apps"

# Copy beside the old one first, then swap: a failed copy leaves the old app as it was.
# The names start with a dot and do not end in .app, so Finder and Spotlight do not show them.
staged="$apps/.Unpack.new-$stamp"
rm -rf "$staged"
if command -v ditto >/dev/null 2>&1; then ditto "$app_src" "$staged"; else cp -R "$app_src" "$staged"; fi
chmod 755 "$staged/Contents/MacOS/unpack"
if [ -e "$app" ]; then
    # A running copy keeps working from the folder it is moved to.
    mv "$app" "$apps/.Unpack.old-$stamp"
fi
mv "$staged" "$app"

# Delete old copies from more than 7 days ago.
week_ago=$(date -v-7d +%Y%m%d-%H%M%S 2>/dev/null || date -d '7 days ago' +%Y%m%d-%H%M%S 2>/dev/null || true)
if [ -n "$week_ago" ]; then
    for old in "$apps"/.Unpack.old-*; do
        [ -d "$old" ] || continue
        when=${old##*.Unpack.old-}
        if [ "$(printf '%s\n%s\n' "$when" "$week_ago" | sort | head -n 1)" = "$when" ] && [ "$when" != "$week_ago" ]; then
            rm -rf "$old" || true
        fi
    done
fi

if command -v codesign >/dev/null 2>&1; then
    codesign --verify --deep --strict "$app" >/dev/null 2>&1 || note "The signature of $app did not check out. If macOS will not open it, build it on this Mac instead."
fi

# A new file that is then renamed into place: macOS can stop a program whose file was overwritten.
mkdir -p "$bin"
rm -f "$bin/.unpack.new"
cp "$tmp/unpack-cli" "$bin/.unpack.new"
chmod 755 "$bin/.unpack.new"
mv -f "$bin/.unpack.new" "$bin/unpack"

# ---------------------------------------------------------------- 6. PATH

zdot="${ZDOTDIR:-$HOME}"
profile="$zdot/.zprofile"
if ! cat "$profile" "$zdot/.zshenv" 2>/dev/null | grep -v '^[[:space:]]*#' | grep 'PATH' | grep -q '\.local/bin'; then
    printf '\n# Added by the Unpack install: where the unpack command lives.\nexport PATH="$HOME/.local/bin:$PATH"\n' >>"$profile"
    say "Added ~/.local/bin to your PATH in $profile. Terminals that are already open will not see it; open a new one."
fi
case "${SHELL:-}" in
    */zsh|"") ;;
    *) note "Your shell is $SHELL, which does not read .zprofile. Make sure ~/.local/bin is on its PATH." ;;
esac

# ---------------------------------------------------------------- 7. Skills

skills_to="$HOME/.claude/skills"
mkdir -p "$skills_to"
copied=""
for dir in "$repo"/support/skills/*/; do
    [ -d "$dir" ] || continue
    name=$(basename "$dir")
    mkdir -p "$skills_to/$name"
    cp -R "${dir%/}/." "$skills_to/$name/"
    copied="$copied $name"
done

# ---------------------------------------------------------------- Check and report

"$bin/unpack" config get record.default_folder >/dev/null ||
    die "The installed command did not run: $bin/unpack. If this is a downloaded copy, macOS may have blocked it: see INSTALL.md, \"Installing a downloaded copy\"."

printf '\nInstalled:\n'
say "  app              $app"
say "  console command  $bin/unpack"
say "  data folder      $data"
[ -z "$copied" ] || say "  skills          $copied  (in $skills_to)"
printf '%s' "$notes"
printf '\nOpen Unpack from %s. If it is already open, quit it and open it again.\n' "$apps"
