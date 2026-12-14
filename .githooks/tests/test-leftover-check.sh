#!/bin/sh
# The leftover process check of checks.sh (T21), seen to catch planted
# leftovers and to leave alone what is not this run's. The real stages run
# from scratch folders with a stand in for cargo that starts copies of sleep
# from a target folder, leaving them running as a test that panics before
# stopping its daemon does. Every process this script plants is recorded and
# killed on exit, whatever the outcome. The checks stage leftover-check runs
# it on macOS and Linux, where the check runs. POSIX sh, from the repository
# root:
#
#     sh .githooks/tests/test-leftover-check.sh

set -eu

repository_root=$(cd "$(dirname "$0")/../.." && pwd)
checks_script="$repository_root/.githooks/checks.sh"

scratch_root=$(mktemp -d "${TMPDIR:-/tmp}/tfii-leftover-check.XXXXXX")
scratch_root=$(cd "$scratch_root" && pwd -P)
planted_list="$scratch_root/planted"
: >"$planted_list"
clean_up() {
    # Waiting reaps a process started here, and keeps the shell from
    # reporting it killed.
    {
        while IFS= read -r planted_number; do
            kill -KILL "$planted_number" 2>/dev/null || true
            wait "$planted_number" 2>/dev/null || true
        done <"$planted_list"
    } 2>/dev/null
    rm -rf "$scratch_root"
}
# A signal ends the script, which runs the EXIT trap.
trap clean_up EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

# A copy of sleep at the path given. A copy of a system executable is
# stopped at launch on macOS unless it is signed again.
plant_executable() {
    mkdir -p "$(dirname "$1")"
    cp /bin/sleep "$1"
    if [ "$(uname -s)" = Darwin ]; then
        codesign --force --sign - "$1" 2>/dev/null
    fi
}

target_folder="$scratch_root/target"
planted_executable="$target_folder/debug/planted-leftover"
plant_executable "$planted_executable"
stand_in_folder="$scratch_root/stand-in"
tree_folder="$scratch_root/tree"
mkdir -p "$stand_in_folder" "$tree_folder"

# The stand in for cargo, for every subcommand: it starts LEFT_EXECUTABLE
# and leaves it running, ignoring TERM when asked; then runs
# FOREGROUND_EXECUTABLE for FOREGROUND_SECONDS, as a test still running;
# then ends with CARGO_STATUS. Every process it starts is recorded.
cat >"$stand_in_folder/cargo" <<'STAND_IN'
#!/bin/sh
if [ -n "${LEFT_EXECUTABLE:-}" ]; then
    if [ "${IGNORE_TERM:-no}" = yes ]; then
        (trap '' TERM; exec "$LEFT_EXECUTABLE" 60) </dev/null >/dev/null 2>&1 &
    else
        "$LEFT_EXECUTABLE" 60 </dev/null >/dev/null 2>&1 &
    fi
    printf '%s\n' "$!" >>"$PLANTED_LIST"
    printf '%s\n' "$!" >>"$RUN_PLANTED_LIST"
fi
if [ -n "${FOREGROUND_EXECUTABLE:-}" ]; then
    "$FOREGROUND_EXECUTABLE" "$FOREGROUND_SECONDS" </dev/null >/dev/null 2>&1 &
    foreground_number=$!
    printf '%s\n' "$foreground_number" >>"$PLANTED_LIST"
    printf '%s\n' "$foreground_number" >>"$RUN_FOREGROUND_LIST"
    wait "$foreground_number"
fi
exit "${CARGO_STATUS:-0}"
STAND_IN
chmod +x "$stand_in_folder/cargo"

failures=0
check() {
    if [ "$1" = yes ]; then
        printf '  ok: %s\n' "$2"
    else
        printf '  FAILED: %s\n' "$2" >&2
        failures=$((failures + 1))
    fi
}
yes_if() {
    if "$@"; then echo yes; else echo no; fi
}
yes_unless() {
    if "$@"; then echo no; else echo yes; fi
}

run_number=0
# Starts `sh checks.sh STAGE` in the background from TREE with the target
# folder TARGET and the stand in's settings that follow, as NAME=VALUE.
# Sets run_output, run_planted, run_foreground and run_pid. Interrupts
# are not ignored in it, as they would be in a background job, so a test
# can send one as Ctrl-C does.
start_stage() {
    run_stage_name=$1
    run_tree=$2
    run_target=$3
    shift 3
    run_number=$((run_number + 1))
    run_output="$scratch_root/output-$run_number"
    run_planted="$scratch_root/planted-$run_number"
    run_foreground="$scratch_root/foreground-$run_number"
    : >"$run_planted"
    : >"$run_foreground"
    (cd "$run_tree" &&
        exec env PATH="$stand_in_folder:$PATH" CARGO_TARGET_DIR="$run_target" \
            PLANTED_LIST="$planted_list" RUN_PLANTED_LIST="$run_planted" \
            RUN_FOREGROUND_LIST="$run_foreground" "$@" \
            perl -e '$SIG{INT} = "DEFAULT"; exec @ARGV' \
            sh "$checks_script" "$run_stage_name") >"$run_output" 2>&1 </dev/null &
    run_pid=$!
    printf '%s\n' "$run_pid" >>"$planted_list"
}

# Waits for the run started last, or the one given; sets stage_status.
finish_stage() {
    if wait "${1:-$run_pid}"; then
        stage_status=0
    else
        stage_status=$?
    fi
}

run_stage() {
    start_stage "$@"
    finish_stage
}

# Whether a process is gone, allowing a moment for it to be reaped once
# killed.
is_gone() {
    waited_tenths=0
    while kill -0 "$1" 2>/dev/null; do
        if [ "$waited_tenths" -ge 30 ]; then
            return 1
        fi
        sleep 0.1
        waited_tenths=$((waited_tenths + 1))
    done
}
is_running() {
    kill -0 "$1" 2>/dev/null
}
# Whether the run's output names the text.
names() {
    grep -qF "$2" "$1"
}
fails() {
    [ "$stage_status" -ne 0 ]
}
status_is() {
    [ "$stage_status" -eq "$1" ]
}
# Waits until the file holds a line, for a process the stand in starts.
wait_for_line() {
    waited_tenths=0
    while [ ! -s "$1" ]; do
        if [ "$waited_tenths" -ge 100 ]; then
            return 1
        fi
        sleep 0.1
        waited_tenths=$((waited_tenths + 1))
    done
}

printf 'a leftover from a stage that passed\n'
run_stage rust-tests "$tree_folder" "$target_folder" LEFT_EXECUTABLE="$planted_executable"
left=$(cat "$run_planted")
check "$(yes_if fails)" "the stage fails"
check "$(yes_if names "$run_output" "$left $planted_executable")" "the leftover is named"
check "$(yes_if is_gone "$left")" "the leftover is stopped"

printf 'a leftover from a stage that failed\n'
run_stage rust-tests "$tree_folder" "$target_folder" LEFT_EXECUTABLE="$planted_executable" \
    CARGO_STATUS=3
left=$(cat "$run_planted")
check "$(yes_if status_is 3)" "the stage keeps its own status"
check "$(yes_if names "$run_output" "$planted_executable")" "the leftover is named"
check "$(yes_if is_gone "$left")" "the leftover is stopped"

printf 'a leftover that ignores TERM\n'
run_stage rust-tests "$tree_folder" "$target_folder" LEFT_EXECUTABLE="$planted_executable" \
    IGNORE_TERM=yes
left=$(cat "$run_planted")
check "$(yes_if fails)" "the stage fails"
check "$(yes_if names "$run_output" "$planted_executable")" "the leftover is named"
check "$(yes_if is_gone "$left")" "the leftover is killed"

printf 'a target folder whose path holds spaces\n'
spaced_target="$scratch_root/a target folder/with spaces"
spaced_executable="$spaced_target/debug/planted leftover"
plant_executable "$spaced_executable"
run_stage rust-tests "$tree_folder" "$spaced_target" LEFT_EXECUTABLE="$spaced_executable"
left=$(cat "$run_planted")
check "$(yes_if fails)" "the stage fails"
check "$(yes_if names "$run_output" "$left $spaced_executable")" "the leftover is named whole"
check "$(yes_if is_gone "$left")" "the leftover is stopped"

printf 'a process of this run in a folder whose name begins with the target'"'"'s\n'
neighbour_executable="$target_folder-dev/debug/planted-leftover"
plant_executable "$neighbour_executable"
run_stage rust-tests "$tree_folder" "$target_folder" LEFT_EXECUTABLE="$neighbour_executable"
left=$(cat "$run_planted")
check "$(yes_if status_is 0)" "the stage passes"
check "$(yes_unless names "$run_output" "$neighbour_executable")" \
    "nothing is named"
check "$(yes_if is_running "$left")" "the process outside the target folder still runs"
kill -KILL "$left" 2>/dev/null || true

printf 'a process started there before the stage\n'
"$planted_executable" 60 </dev/null >/dev/null 2>&1 &
by_hand=$!
printf '%s\n' "$by_hand" >>"$planted_list"
run_stage rust-tests "$tree_folder" "$target_folder"
check "$(yes_if status_is 0)" "the stage passes"
check "$(yes_unless names "$run_output" "$planted_executable")" \
    "nothing is named"
check "$(yes_if is_running "$by_hand")" "the process started by hand still runs"
{
    kill -KILL "$by_hand" || true
    wait "$by_hand" || true
} 2>/dev/null

printf 'two runs at once sharing one target folder, one leaving a leftover\n'
# The first run leaves a leftover, then runs a test of its own; the second
# run's test starts from the same folder while the first run's stage is
# still going, and outlives it.
start_stage rust-tests "$tree_folder" "$target_folder" LEFT_EXECUTABLE="$planted_executable" \
    FOREGROUND_EXECUTABLE="$planted_executable" FOREGROUND_SECONDS=2
leaving_pid=$run_pid
leaving_output=$run_output
leaving_planted=$run_planted
wait_for_line "$run_foreground" || true
start_stage rust-tests "$tree_folder" "$target_folder" \
    FOREGROUND_EXECUTABLE="$planted_executable" FOREGROUND_SECONDS=6
other_pid=$run_pid
other_output=$run_output
wait_for_line "$run_foreground" || true
others_test=$(cat "$run_foreground")
finish_stage "$leaving_pid"
left=$(cat "$leaving_planted")
check "$(yes_if fails)" "the run with the leftover fails"
check "$(yes_if names "$leaving_output" "$left $planted_executable")" "its leftover is named"
check "$(yes_if is_gone "$left")" "its leftover is stopped"
check "$(yes_unless names "$leaving_output" "$others_test ")" \
    "the other run's test is not named"
check "$(yes_if is_running "$others_test")" "the other run's test still runs"
finish_stage "$other_pid"
check "$(yes_if status_is 0)" "the other run passes"
check "$(yes_unless names "$other_output" "left these processes")" \
    "the other run names nothing"

printf 'TERM to the checks while the stage runs\n'
start_stage rust-tests "$tree_folder" "$target_folder" LEFT_EXECUTABLE="$planted_executable" \
    FOREGROUND_EXECUTABLE=/bin/sleep FOREGROUND_SECONDS=20
wait_for_line "$run_foreground" || true
kill -TERM "$run_pid"
finish_stage
left=$(cat "$run_planted")
check "$(yes_if status_is 143)" "the checks end with TERM's status"
check "$(yes_if names "$run_output" "$planted_executable")" "the leftover is named"
check "$(yes_if is_gone "$left")" "the leftover is stopped"
check "$(yes_if is_gone "$(cat "$run_foreground")")" "the test still running is stopped"

printf 'TERM to the checks while a stage runs a command in the foreground\n'
start_stage format "$tree_folder" "$target_folder" \
    FOREGROUND_EXECUTABLE=/bin/sleep FOREGROUND_SECONDS=2
wait_for_line "$run_foreground" || true
kill -TERM "$run_pid"
finish_stage
check "$(yes_if status_is 143)" "the checks end with TERM's status, not the command's"

if [ "$(uname -s)" = Darwin ]; then
    printf 'Ctrl-C while a packaging suite runs in its own process group\n'
    packaging_tree="$scratch_root/packaging-tree"
    mkdir -p "$packaging_tree/packaging/macos/tests"
    suite_executable="$scratch_root/suite/planted-suite-child"
    plant_executable "$suite_executable"
    for suite_name in test-packaging probe-packaging-t10; do
        cat >"$packaging_tree/packaging/macos/tests/$suite_name.sh" <<SUITE
#!/bin/sh
"$suite_executable" 60 </dev/null >/dev/null 2>&1 &
printf '%s\\n' "\$!" >>"$planted_list"
printf '%s\\n' "\$!" >>"\$RUN_FOREGROUND_LIST"
wait
SUITE
    done
    start_stage macos-packaging "$packaging_tree" "$target_folder"
    wait_for_line "$run_foreground" || true
    kill -INT "$run_pid"
    finish_stage
    check "$(yes_if status_is 130)" "the checks end with an interrupt's status"
    check "$(yes_if is_gone "$(head -n 1 "$run_foreground")")" "the suite's child is stopped"
fi

printf 'what a stage says of a leftover:\n'
run_stage rust-tests "$tree_folder" "$target_folder" LEFT_EXECUTABLE="$planted_executable"
sed 's/^/    /' "$run_output"

if [ "$failures" -ne 0 ]; then
    printf 'test-leftover-check: %s failed\n' "$failures" >&2
    exit 1
fi
printf 'test-leftover-check: every check passed\n'
