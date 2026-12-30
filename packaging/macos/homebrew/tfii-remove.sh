#!/bin/sh
# The command `tfii-remove` of a package from Homebrew: removes what tfii-setup
# installed for this user, before `brew uninstall tfii` removes the package.
#
#     tfii-remove [--applications-folder FOLDER] [--dry-run]
#
# The arguments are uninstall.sh's.

set -eu

exec sh "$(dirname "$0")/packaging/macos/uninstall.sh" "$@"
