#!/bin/bash
# Kept so both systems have the same three scripts. Everything happens in install.sh, which installs the app,
# the console command and the skills.
#
#   bash support/install-cli.sh
if [ -n "${ZSH_VERSION:-}" ]; then emulate sh; fi
set -eu
exec /bin/bash "$(dirname -- "$0")/install.sh" "$@"
