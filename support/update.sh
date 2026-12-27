#!/bin/bash
# Updates Unpack from its repo: pulls the newest version, then builds and installs it.
#
#   bash support/update.sh
#
# Stops with a plain message when the repo has local changes or cannot be fast-forwarded.
# Options (for example --skip-build) are passed on to install.sh.
if [ -n "${ZSH_VERSION:-}" ]; then emulate sh; fi
set -eu

# All in one function, so the pull can replace this file while it runs.
main() {
    repo=$(CDPATH= cd -- "$(dirname -- "$script")/.." && pwd)

    if ! command -v git >/dev/null 2>&1; then
        echo "Git is missing. Install the Xcode command line tools: xcode-select --install" >&2
        exit 1
    fi

    changes=$(git -C "$repo" status --porcelain --untracked-files=no) || { echo "git could not read $repo. Nothing was installed." >&2; exit 1; }
    if [ -n "$changes" ]; then
        echo "This folder has changes that are not saved in git, so Unpack will not pull over them:" >&2
        printf '%s\n' "$changes" >&2
        echo "Commit or stash them (or ask Claude Code to), then run this again." >&2
        exit 1
    fi

    if ! git -C "$repo" pull --ff-only; then
        echo "The pull did not work. Your copy has its own commits or the network is down. Nothing was installed." >&2
        exit 1
    fi

    exec /bin/bash "$repo/support/install.sh" "$@"
}

# $0 inside a zsh function is the function's name, so it is kept here.
script=$0
main "$@"
