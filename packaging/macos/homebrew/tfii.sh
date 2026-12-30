#!/bin/sh
# The command `tfii` of a package from Homebrew: runs the tfii that tfii-setup
# installed for this user, with the arguments given.

set -eu

installed_command_line="${HOME:-}/Library/Application Support/tfii/bin/tfii"
if [ ! -x "$installed_command_line" ]; then
    printf 'tfii: tfii is not set up for you yet: run tfii-setup\n' >&2
    exit 1
fi
exec "$installed_command_line" "$@"
