#!/bin/sh
# Builds every macOS executable for release and assembles them, signed,
# into one folder that install.sh installs from (WE10): tfiid, tfii,
# tfii-provider-macos-windows and tfii-browser-native-host with cargo, the
# app icon from the tray icon's drawing (make-app-icon.sh), and the panel's
# app bundle with SwiftPM. POSIX sh, from anywhere:
#
#     sh packaging/macos/build-release.sh [--identity NAME] [--output FOLDER]
#
# NAME defaults to tfii's own certificate when setup-signing.sh has made one,
# whose keychain's password is asked for before anything is built, and
# otherwise to WD12's, The Front Buttons Signing, which must be in the
# keychain; the first signing with that may ask, once, to use its key.
# Browsers added with browsers.sh are then shown and agreed to, unless the
# installed tfii has the same ones, and built in.
# `--identity -` signs ad hoc, as continuous integration does. FOLDER
# defaults to tfii-macos-release under CARGO_TARGET_DIR, or target. Warnings
# are errors and the lock file is used as recorded, as in the checks.

set -eu

script_name=build-release
packaging_folder=$(cd "$(dirname "$0")" && pwd)
repository_root=$(cd "$packaging_folder/../.." && pwd)
. "$packaging_folder/packaging-library.sh"
. "$repository_root/shared/rust/remap-builder-paths.sh"

signing_identity=
signing_keychain=
identity_is_named=no
target_folder=${CARGO_TARGET_DIR:-$repository_root/target}
case $target_folder in
    /*) ;;
    *) target_folder="$repository_root/$target_folder" ;;
esac
output_folder="$target_folder/tfii-macos-release"

usage() {
    fail "usage: build-release.sh [--identity NAME] [--output FOLDER]"
}

while [ $# -gt 0 ]; do
    case $1 in
        --identity) [ $# -ge 2 ] || usage; signing_identity=$2; identity_is_named=yes; shift 2 ;;
        --output) [ $# -ge 2 ] || usage; output_folder=$2; shift 2 ;;
        *) usage ;;
    esac
done

# The list is an ordinary file. The browsers installed last are read from the
# native host itself, once macOS says it is signed as this build will be, so
# nothing but a build someone agreed to can have put them there. A host that
# is missing, or signed otherwise, counts as having none.
installed_added_browsers() {
    installed_host="$executables_folder/$native_host_executable"
    codesign --verify --strict -R "=identifier \"$(identifier_for_executable "$native_host_executable")\" and certificate leaf = H\"$1\"" \
        "$installed_host" 2>/dev/null || return 0
    env -i "$installed_host" added-browsers </dev/null 2>/dev/null || true
}

# Shows the browsers added since the last install and asks, before anything is
# built. Given the SHA-1 of the certificate the build will be signed with.
confirm_added_browsers() {
    check_home_folder
    set_install_paths
    [ "$added_browsers" != "$(installed_added_browsers "$1")" ] || return 0
    can_ask ||
        fail "the added browsers are not those of the installed tfii, and there is no terminal to ask about them in: run this in a terminal by itself, or with mise run --raw"
    printf '\nBesides Edge, Chrome and Firefox, this build lets these browsers tell tfii\nwhich tabs are open:\n\n%s\n\n' "$(described_browsers)" >&2
    printf 'Each line must be as mise run browser:add showed it, the team too.\n\n' >&2
    confirmed "Did you add every one of them?" ||
        fail "nothing was built: mise run browser:remove IDENTIFIER takes one out"
}

read_added_browsers
[ "$identity_is_named" = yes ] || choose_default_signing_identity
signing_certificate=
if [ -n "$signing_keychain" ]; then
    # Asked for and tried now, so a wrong password or a missing terminal is
    # not found out at the end of a long build. The keychain is locked again
    # at once, and assemble-release.sh unlocks it only while it signs.
    guard_signing_keychain
    ask_signing_password
    unlock_signing_keychain_or_fail
    [ -z "$added_browsers" ] || signing_certificate=$(own_certificate_hash)
    lock_signing_keychain
elif [ "$signing_identity" != - ] &&
    ! security find-identity -p codesigning | grep -q -F "\"$signing_identity\""; then
    fail "no code signing certificate named '$signing_identity' is in the keychain (WD12). Make one for tfii alone, once, with mise run signing:setup (or sh packaging/macos/setup-signing.sh), or use --identity - to sign ad hoc for a test build"
elif [ -n "$added_browsers" ] && [ "$signing_identity" != - ]; then
    signing_certificate=$(security find-identity -p codesigning |
        grep -F "\"$signing_identity\"" | awk '{ print $2 }' | sort -u)
fi
# An ad hoc build checks no browser, so it has nothing to ask about.
if [ -n "$added_browsers" ] && [ "$signing_identity" != - ]; then
    confirm_added_browsers "$signing_certificate"
fi
# Set even when there are none, so one in the environment is never built in.
TFII_ADDED_BROWSERS=$added_browsers
export TFII_ADDED_BROWSERS

RUSTFLAGS=${RUSTFLAGS:-"-D warnings"}
export RUSTFLAGS
remap_builder_paths "$repository_root"
# The panel's own minimum macOS, so every executable is built for it.
MACOSX_DEPLOYMENT_TARGET=27.2
export MACOSX_DEPLOYMENT_TARGET

cd "$repository_root"
source_before_building=$(describe_source "$repository_root")
say "building the four executables for release"
# shellcheck disable=SC2046,SC2086 # the names are divided on purpose
cargo build --quiet --locked --release $(printf ' -p %s' $command_line_packages)
[ "$("$target_folder/release/$native_host_executable" added-browsers)" = "$added_browsers" ] ||
    fail "the native host was not built with the added browsers, so nothing was signed"

say "making the app icon"
cargo build --quiet --locked --release -p tfii-tray-icon --example app_iconset
app_icon="$target_folder/release/$app_icon_file"
sh "$packaging_folder/make-app-icon.sh" \
    --iconset-writer "$target_folder/release/examples/app_iconset" --output "$app_icon"

say "building the panel for release"
panel_folder="$repository_root/products/tfii-panel"
# Both of the drawn panel library's profiles are built, so the check below
# can prove the release app links the release library and never the debug
# one (products/tfii-panel/README.md).
sh "$panel_folder/scripts/build-rust-library.sh" debug
sh "$panel_folder/scripts/build-rust-library.sh" release
# Linked without its debugging records, which name every source and object
# file by its full path in the builder's folders. The check links it again.
panel_build_options="-Xswiftc -warnings-as-errors -Xlinker -S"
# shellcheck disable=SC2086 # the options are divided on purpose
(cd "$panel_folder" && swift build -c release $panel_build_options)
# shellcheck disable=SC2086
sh "$panel_folder/scripts/check-release-link.sh" $panel_build_options
panel_binaries=$(cd "$panel_folder" && swift build -c release --show-bin-path)
set -- "$panel_binaries/$panel_executable" "$panel_binaries/$panel_resource_bundle"
for executable in $command_line_executables; do
    set -- "$@" "$target_folder/release/$executable"
done
naming_files=$(files_naming_the_builder "$@")
[ -z "$naming_files" ] ||
    fail "these hold the path of your home folder or of this repository, so nothing was signed: $naming_files"

assemble() {
    sh "$packaging_folder/assemble-release.sh" "$@" \
        --executables "$target_folder/release" --app-icon "$app_icon" \
        --panel-executable "$panel_binaries/$panel_executable" \
        --panel-resources "$panel_binaries/$panel_resource_bundle" \
        --output "$output_folder"
}

if [ -n "$signing_keychain" ]; then
    printf '%s\n' "$signing_password" | assemble --password-on-input
else
    assemble --identity "$signing_identity"
fi
# What it was built from, unless that changed meanwhile.
if [ "$(describe_source "$repository_root")" = "$source_before_building" ]; then
    printf '%s\n' "$source_before_building" >"$output_folder/$release_source_name"
else
    printf 'changed while it was built\n' >"$output_folder/$release_source_name"
fi
