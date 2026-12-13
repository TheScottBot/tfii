#!/bin/sh
# Builds the Rust static library the panel links, the tray icon renderer's C
# ABI in shared/rust/tfii-drawn-panel-ffi, and places it where Package.swift
# looks for it, under a name carrying the profile. SwiftPM cannot run cargo,
# so this runs before every swift build or swift test of the panel. POSIX
# sh, from anywhere:
#
#     sh products/tfii-panel/scripts/build-rust-library.sh [debug|release]
#
# The profile defaults to debug. CARGO_TARGET_DIR is honoured, as cargo
# honours it, and RUSTFLAGS is passed through unchanged, so the checks' -D
# warnings applies here too. The lock file is used as recorded (--locked).

set -eu

profile=${1:-debug}
case $profile in
    debug) cargo_profile_flag= ;;
    release) cargo_profile_flag=--release ;;
    *)
        printf 'build-rust-library: the profile is debug or release, not %s\n' "$profile" >&2
        exit 2
        ;;
esac

panel_directory=$(cd "$(dirname "$0")/.." && pwd)
repository_root=$(cd "$panel_directory/../.." && pwd)
library_file_name=libtfii_drawn_panel_ffi.a
destination_directory="$panel_directory/.build/tfii-drawn-panel-ffi"
# Each profile's library has its own name in one folder, so Package.swift
# links it by name for that configuration: SwiftPM honours a configuration
# condition on a linked library but not on a library search path, so two
# folders with one name would let the release build link the debug
# library. scripts/check-release-link.sh checks this.
placed_file_name=libtfii_drawn_panel_ffi_$profile.a

if ! command -v cargo >/dev/null 2>&1; then
    printf 'build-rust-library: cargo is not installed: install Rust through rustup\n' >&2
    exit 1
fi

# The library is built for the panel's own minimum macOS (Package.swift), so
# the linker never meets objects built for a newer one.
MACOSX_DEPLOYMENT_TARGET=27.2
export MACOSX_DEPLOYMENT_TARGET

cd "$repository_root"
# shellcheck disable=SC2086 # the empty profile flag must vanish, not be passed as ''
cargo build --quiet --locked -p tfii-drawn-panel-ffi $cargo_profile_flag

target_directory=${CARGO_TARGET_DIR:-$repository_root/target}
built_library="$target_directory/$profile/$library_file_name"
if [ ! -f "$built_library" ]; then
    printf 'build-rust-library: cargo finished but %s is missing\n' "$built_library" >&2
    exit 1
fi

mkdir -p "$destination_directory"
# Only the static library is placed, never the dynamic one beside it, so the
# linker cannot choose a library the app bundle would not carry.
cp "$built_library" "$destination_directory/$placed_file_name"
printf 'build-rust-library: %s placed in %s\n' "$placed_file_name" "$destination_directory"
