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
# `--identity -` signs ad hoc, as continuous integration does. FOLDER
# defaults to tfii-macos-release under CARGO_TARGET_DIR, or target. Warnings
# are errors and the lock file is used as recorded, as in the checks.

set -eu

script_name=build-release
packaging_folder=$(cd "$(dirname "$0")" && pwd)
repository_root=$(cd "$packaging_folder/../.." && pwd)
. "$packaging_folder/packaging-library.sh"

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

[ "$identity_is_named" = yes ] || choose_default_signing_identity
if [ -n "$signing_keychain" ]; then
    # Asked for and tried now, so a wrong password or a missing terminal is
    # not found out at the end of a long build. The keychain is locked again
    # at once, and assemble-release.sh unlocks it only while it signs.
    guard_signing_keychain
    ask_signing_password
    unlock_signing_keychain_or_fail
    lock_signing_keychain
elif [ "$signing_identity" != - ] &&
    ! security find-identity -p codesigning | grep -q -F "\"$signing_identity\""; then
    fail "no code signing certificate named '$signing_identity' is in the keychain (WD12). Make one for tfii alone, once, with mise run signing:setup (or sh packaging/macos/setup-signing.sh), or use --identity - to sign ad hoc for a test build"
fi

RUSTFLAGS=${RUSTFLAGS:-"-D warnings"}
export RUSTFLAGS
# The panel's own minimum macOS, so every executable is built for it.
MACOSX_DEPLOYMENT_TARGET=27.2
export MACOSX_DEPLOYMENT_TARGET

cd "$repository_root"
say "building the four executables for release"
cargo build --quiet --locked --release -p tfiid -p tfii-cli \
    -p tfii-provider-macos-windows -p tfii-browser-native-host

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
(cd "$panel_folder" && swift build -c release -Xswiftc -warnings-as-errors)
sh "$panel_folder/scripts/check-release-link.sh"
panel_binaries=$(cd "$panel_folder" && swift build -c release --show-bin-path)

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
