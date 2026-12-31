#!/bin/sh
# Starts each program of an assembled release on this Mac, to see that the
# release runs on this version of macOS (T82). It is for continuous
# integration's older Macs, where nobody is at the screen: the panel opens and
# macOS may show its own dialogs. POSIX sh, from anywhere:
#
#     CI=true sh packaging/macos/tests/start-release.sh RELEASE_FOLDER
#
# Each program has a temporary home folder. The panel and the window provider
# pass once they have sent their hello to a stand in for the daemon, and fail
# if they end first. Nothing here ends a wait by the clock: a program that
# does neither is stopped by the job's own time limit.

set -eu

fail() {
    printf 'start-release: %s\n' "$1" >&2
    exit 1
}

[ "${CI:-}" = true ] || fail "it opens the panel, so it runs in continuous integration only"
[ $# = 1 ] || fail "give the release folder"
release_folder=$(cd "$1" && pwd)

# Short, because the path of a socket is limited to 104 bytes.
scratch_root=$(mktemp -d /private/tmp/tfii.XXXXXX)
started_processes=
cleanup() {
    for started in $started_processes; do kill "$started" 2>/dev/null || true; done
    rm -rf "$scratch_root"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
umask 077

background_app() {
    printf '%s/bin/%s.app/Contents/MacOS/%s\n' "$release_folder" "$1" "$1"
}

# Makes a home folder whose socket folder is ready, and names it.
new_home() {
    mkdir -p "$scratch_root/$1/Library/Application Support/tfii/socket"
    printf '%s/%s\n' "$scratch_root" "$1"
}

# The program connects, and says hello first, as every client does.
check_says_hello() {
    program_name=$1
    program_path=$2
    program_home=$(new_home "$3")
    heard="$scratch_root/heard-$3"
    mkfifo "$heard"
    nc -lU "$program_home/Library/Application Support/tfii/socket/tfiid.sock" >"$heard" &
    listener=$!
    # The listener ends with the program, so a program that ends unheard
    # closes the pipe and the read below ends too.
    {
        HOME=$program_home "$program_path" >"$scratch_root/output-$3" 2>&1 &
        program=$!
        trap 'kill "$program" 2>/dev/null || true' EXIT
        trap 'exit 143' TERM
        status=0
        wait "$program" || status=$?
        printf 'ended with status %s\n' "$status" >>"$scratch_root/output-$3"
        kill "$listener" 2>/dev/null || true
    } &
    watcher=$!
    started_processes="$started_processes $listener $watcher"
    first_line=
    IFS= read -r first_line <"$heard" || true
    kill "$watcher" "$listener" 2>/dev/null || true
    case $first_line in
        *'"method":"hello"'*) printf 'start-release: %s started and said hello\n' "$program_name" ;;
        *)
            cat "$scratch_root/output-$3" >&2
            fail "$program_name did not say hello: it sent '$first_line'"
            ;;
    esac
}

check_daemon_answers() {
    daemon_home=$(new_home daemon)
    daemon_lines="$scratch_root/daemon-lines"
    mkfifo "$daemon_lines"
    HOME=$daemon_home "$(background_app tfiid)" 2>"$daemon_lines" &
    started_processes="$started_processes $!"
    # Kept open, so the daemon can go on writing.
    exec 3<"$daemon_lines"
    started_line=
    IFS= read -r started_line <&3 || true
    case $started_line in
        *'"event":"daemon_started"'*) ;;
        *) fail "tfiid did not start: it wrote '$started_line'" ;;
    esac
    HOME=$daemon_home "$release_folder/bin/tfii" providers || fail "tfii could not ask tfiid for its providers"
    printf 'start-release: tfiid started and answered tfii\n'
}

printf 'start-release: macOS %s\n' "$(sw_vers -productVersion)"
for signed in "$release_folder/tfii.app" "$release_folder"/bin/*; do
    codesign --verify --strict "$signed" || fail "$signed has no valid signature on this macOS"
done
# Each states the panel's minimum, however new the macOS it was built on.
minimum_macos=$(plutil -extract LSMinimumSystemVersion raw -o - "$release_folder/tfii.app/Contents/Info.plist")
for program_path in "$release_folder/tfii.app/Contents/MacOS/TfiiPanel" "$release_folder/bin/tfii" \
    "$release_folder/bin/tfii-browser-native-host" "$(background_app tfiid)" \
    "$(background_app tfii-provider-macos-windows)"; do
    built_for=$(vtool -show-build "$program_path" | awk '$1 == "minos" { print $2 }')
    [ "$built_for" = "$minimum_macos" ] ||
        fail "$program_path is built for macOS $built_for, not $minimum_macos"
done
"$release_folder/bin/tfii-browser-native-host" added-browsers >/dev/null ||
    fail "the native host did not run"
check_daemon_answers
check_says_hello "the window provider" "$(background_app tfii-provider-macos-windows)" provider
check_says_hello "the panel" "$release_folder/tfii.app/Contents/MacOS/TfiiPanel" panel
