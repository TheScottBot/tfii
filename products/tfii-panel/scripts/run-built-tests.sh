#!/bin/sh
# Runs the panel's tests that are already built, on a macOS older than the one
# they were built on (T82). An older Xcode builds them otherwise than the
# release is built: SwiftPM before Swift 6.4 copies the links to the themes,
# not the themes. The build must lie where it was made, since the tests read
# the repository's files. POSIX sh, from anywhere:
#
#     sh products/tfii-panel/scripts/run-built-tests.sh
#
# When they fail they run again in the debugger, which shows where a crash was.

set -eu

panel_directory=$(cd "$(dirname "$0")/.." && pwd)
products_directory="$panel_directory/.build/out/Products/Debug"
[ -d "$products_directory/TfiiPanelInterfaceTests.xctest" ] || {
    printf 'run-built-tests: no built tests in %s\n' "$products_directory" >&2
    exit 1
}
platform_directory="$(xcode-select -p)/Platforms/MacOSX.platform/Developer"
test_program=$(xcrun --find xctest)
# This Mac's own XCTest, where the tests name the one they were built with.
framework_path="$platform_directory/Library/Frameworks:$platform_directory/Library/PrivateFrameworks"
library_path="$platform_directory/usr/lib"

failed_bundles=
for test_bundle in "$products_directory"/*Tests.xctest; do
    status=0
    DYLD_FRAMEWORK_PATH=$framework_path DYLD_LIBRARY_PATH=$library_path \
        "$test_program" "$test_bundle" || status=$?
    [ "$status" -ne 0 ] || continue
    failed_bundles="$failed_bundles ${test_bundle##*/}"
    printf 'run-built-tests: %s failed with status %s; again in the debugger\n' \
        "${test_bundle##*/}" "$status" >&2
    xcrun lldb --batch \
        --one-line "settings set target.env-vars DYLD_FRAMEWORK_PATH=$framework_path DYLD_LIBRARY_PATH=$library_path" \
        --one-line run --one-line-on-crash "thread backtrace" --one-line-on-crash quit \
        -- "$test_program" "$test_bundle" >&2 || true
done
[ -z "$failed_bundles" ] || {
    printf 'run-built-tests: failed:%s\n' "$failed_bundles" >&2
    exit 1
}
