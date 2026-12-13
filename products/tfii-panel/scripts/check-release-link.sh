#!/bin/sh
# Checks that a release build of the panel links the release Rust library
# and never the debug one. SwiftPM's default build system ignores a
# configuration condition on linker settings, so a mistake here would fail
# no build: the release app would quietly carry the debug library. POSIX sh,
# from anywhere, after scripts/build-rust-library.sh has built both
# profiles:
#
#     sh products/tfii-panel/scripts/check-release-link.sh [swift build options]
#
# Options such as --scratch-path are passed to swift build. The release
# build is linked twice: with the debug library hidden it must link, and
# with the release library hidden it must not.

set -eu

panel_directory=$(cd "$(dirname "$0")/.." && pwd)
library_directory="$panel_directory/.build/tfii-drawn-panel-ffi"

fail() {
    printf 'check-release-link: %s\n' "$1" >&2
    exit 1
}

for profile in debug release; do
    [ -f "$library_directory/libtfii_drawn_panel_ffi_$profile.a" ] ||
        fail "the $profile library is missing: run build-rust-library.sh debug and release"
done

cd "$panel_directory"
binary_directory=$(swift build -c release "$@" --show-bin-path)

hidden_profile=
restore_hidden_library() {
    if [ -n "$hidden_profile" ]; then
        library="$library_directory/libtfii_drawn_panel_ffi_$hidden_profile.a"
        mv "$library.hidden" "$library"
        hidden_profile=
    fi
}
trap restore_hidden_library EXIT

# Links the release executable afresh with one profile's library hidden,
# and says whether that worked. Removing the executable makes the build
# link again even when nothing else changed.
links_without() {
    hidden_profile=$1
    shift
    mv "$library_directory/libtfii_drawn_panel_ffi_$hidden_profile.a" \
        "$library_directory/libtfii_drawn_panel_ffi_$hidden_profile.a.hidden"
    rm -f "$binary_directory/TfiiPanel"
    linked=yes
    swift build -c release "$@" >/dev/null 2>&1 || linked=no
    restore_hidden_library
    [ "$linked" = yes ]
}

links_without debug "$@" ||
    fail "the release build does not link without the debug Rust library"
if links_without release "$@"; then
    fail "the release build links without the release Rust library, so it uses another"
fi
# The executable is left linked against the release library.
rm -f "$binary_directory/TfiiPanel"
swift build -c release "$@" >/dev/null 2>&1 || fail "the release build fails"
printf 'check-release-link: the release build links only the release Rust library\n'
