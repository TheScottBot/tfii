#!/bin/sh
# Makes the README's demonstration, docs/images/tfii-demo.gif, on macOS: the
# real panel and a real daemon in a home folder of its own, holding invented
# windows and tabs (Tests/TfiiPanelInterfaceTests/DemoRecording.swift). Nothing
# is shown on the screen or read from it, and an installed tfii is left alone.
# The icons are those of this Mac's applications, so install Firefox first.
# POSIX sh, from anywhere:
#
#     sh products/tfii-panel/scripts/record-demo.sh [FILE]

set -eu

repository_root=$(cd "$(dirname "$0")/../../.." && pwd)
output_file=${1:-"$repository_root/docs/images/tfii-demo.gif"}
case $output_file in
    /*) ;;
    *) output_file=$PWD/$output_file ;;
esac
cd "$repository_root"

cargo build --locked --package tfiid
sh products/tfii-panel/scripts/build-rust-library.sh

# Short, since a socket's whole path may hold 104 bytes.
demo_home=$(mktemp -d /private/tmp/tfii-demo.XXXXXX)
daemon_process=
clean_up() {
    [ -z "$daemon_process" ] || {
        kill "$daemon_process" 2>/dev/null || true
        wait "$daemon_process" 2>/dev/null || true
    }
    rm -rf "$demo_home"
}
trap clean_up EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

# The daemon's first line says it is listening.
mkfifo "$demo_home/daemon-log"
HOME=$demo_home "${CARGO_TARGET_DIR:-target}/debug/tfiid" 2>"$demo_home/daemon-log" &
daemon_process=$!
exec 3<"$demo_home/daemon-log"
first_line=
read -r first_line <&3 || true
case $first_line in
    *'"event":"daemon_started"'*) ;;
    *)
        printf 'record-demo: the daemon did not start: %s\n' "$first_line" >&2
        exit 1
        ;;
esac

(cd products/tfii-panel &&
    TFII_DEMO_SOCKET="$demo_home/Library/Application Support/tfii/socket/tfiid.sock" \
        TFII_DEMO_OUTPUT="$demo_home/demo.gif" swift test --filter DemoRecording)
[ -s "$demo_home/demo.gif" ] || {
    printf 'record-demo: no demonstration was made\n' >&2
    exit 1
}
mkdir -p "$(dirname "$output_file")"
mv "$demo_home/demo.gif" "$output_file"
printf 'record-demo: made %s\n' "$output_file"
