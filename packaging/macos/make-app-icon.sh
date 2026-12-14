#!/bin/sh
# Makes the app icon, an .icns file, from the tray icon's own drawing
# (shared/rust/tfii-tray-icon): the interrobang in the Thyme theme's
# colours, active, as Thyme's and Punchline's icons look. The iconset writer
# is the example `app_iconset` of tfii-tray-icon; it writes one PNG for each
# size iconutil names up to the renderer's 256 pixels, and iconutil packs
# them. build-release.sh and the packaging tests call this. POSIX sh, from
# anywhere:
#
#     sh packaging/macos/make-app-icon.sh --iconset-writer EXECUTABLE --output FILE.icns
#
# FILE.icns is replaced if it exists; its folder is created if missing.

set -eu

script_name=make-app-icon
packaging_folder=$(cd "$(dirname "$0")" && pwd)
repository_root=$(cd "$packaging_folder/../.." && pwd)
. "$packaging_folder/packaging-library.sh"

theme_file="$repository_root/shared/theme/thyme.json"
iconset_writer=
output_file=

usage() {
    fail "usage: make-app-icon.sh --iconset-writer EXECUTABLE --output FILE.icns"
}

while [ $# -gt 0 ]; do
    case $1 in
        --iconset-writer) [ $# -ge 2 ] || usage; iconset_writer=$2; shift 2 ;;
        --output) [ $# -ge 2 ] || usage; output_file=$2; shift 2 ;;
        *) usage ;;
    esac
done
[ -n "$iconset_writer" ] && [ -n "$output_file" ] || usage
[ -f "$iconset_writer" ] && [ -x "$iconset_writer" ] ||
    fail "$iconset_writer is not an executable file: build it with cargo build -p tfii-tray-icon --example app_iconset"
case $output_file in
    *.icns) ;;
    *) fail "$output_file does not end in .icns" ;;
esac

work_folder=$(mktemp -d "${TMPDIR:-/tmp}/tfii-app-icon.XXXXXX")
trap 'rm -rf "$work_folder"' EXIT INT TERM HUP
"$iconset_writer" "$theme_file" "$work_folder/$app_icon_name.iconset"
mkdir -p "$(dirname "$output_file")"
iconutil --convert icns --output "$work_folder/$app_icon_file" "$work_folder/$app_icon_name.iconset"
mv -f "$work_folder/$app_icon_file" "$output_file"
say "made $output_file"
