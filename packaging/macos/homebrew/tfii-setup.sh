#!/bin/sh
# The command `tfii-setup` of a package from Homebrew: installs tfii for this
# user, or brings an installed one up to the package's version. Homebrew
# installs a formula with the home folder closed to it, and rewrites and signs
# again some programs it finds in one, so the package holds the signed release
# in an archive Homebrew does not open. This unpacks it into a private
# temporary folder, has install.sh check and install it, and removes the
# folder however it ends.
#
#     tfii-setup [--applications-folder FOLDER] [--dry-run]
#
# The arguments are install.sh's.

set -eu

# sysctl is in a folder some people's PATH leaves out.
PATH="$PATH:/usr/bin:/bin:/usr/sbin:/sbin"
script_name=tfii-setup
package_folder=$(cd "$(dirname "$0")" && pwd)
packaging_folder="$package_folder/packaging/macos"
. "$packaging_folder/packaging-library.sh"

[ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ] ||
    fail "tfii needs a Mac with Apple silicon, and this is not one"
minimum_macos=$(plutil -extract LSMinimumSystemVersion raw -o - \
    "$package_folder/products/tfii-panel/AppBundle/Info.plist")
this_macos=$(sw_vers -productVersion)
version_is_at_least "$this_macos" "$minimum_macos" ||
    fail "tfii needs macOS $minimum_macos or later, and this is $this_macos"
case $(cat "$package_version_file") in
    *"$test_package_ending") say "this is a test package, not a release" ;;
esac

unpacked_folder=
remove_unpacked_folder() {
    [ -z "$unpacked_folder" ] || rm -rf "$unpacked_folder"
    unpacked_folder=
}
clean_up_at_exit remove_unpacked_folder
unpacked_folder=$(mktemp -d "${TMPDIR:-/tmp}/tfii-setup.XXXXXX") ||
    fail "no temporary folder can be made in ${TMPDIR:-/tmp}: set TMPDIR to a folder you can write in"
tar -x -f "$package_folder/$packaged_release_archive" -C "$unpacked_folder" &&
    [ -d "$unpacked_folder/$packaged_release_folder" ] ||
    fail "the package is damaged: run brew reinstall tfii, then this again"

# The package's own `tfii` is on PATH, so no link is made or asked about.
sh "$packaging_folder/install.sh" --from "$unpacked_folder/$packaged_release_folder" \
    --no-link-command "$@" ||
    fail "tfii was not set up; the reason is above"
