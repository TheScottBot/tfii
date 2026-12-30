#!/bin/sh
# The leftover process check of checks.sh (T21), seen to catch planted
# leftovers and to leave alone what is not this run's. The real stages run
# from scratch folders with a stand in for cargo that starts copies of cat
# from a target folder, leaving them running as a test that panics before
# stopping its daemon does. Nothing here waits for a time: a planted process
# says when it runs, and runs until it is stopped, and its end closes a named
# pipe that is read until then. Every process this script plants is recorded and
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

# A copy of cat at the path given. A copy of a system executable is
# stopped at launch on macOS unless it is signed again.
plant_executable() {
    mkdir -p "$(dirname "$1")"
    cp /bin/cat "$1"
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

# Where the stages find everything but the stand ins: PATH without any folder
# that holds cargo-nextest, so that they do the same where it is installed and
# where it is not. The test of cargo-nextest has a stand in for it.
tools_path=
old_separators=$IFS
IFS=:
for tools_folder in $PATH; do
    [ -e "$tools_folder/cargo-nextest" ] || tools_path="$tools_path:$tools_folder"
done
IFS=$old_separators
tools_path=${tools_path#:}

# Starts EXECUTABLE, which is cat, and returns once it runs, its number in
# planted_number and recorded. It writes one line, which shows that it runs,
# then reads a pipe nothing is written to, so it runs until it is stopped.
# It holds the named pipe LIFE open, so whoever reads that sees its end.
planting_functions="$scratch_root/planting-functions.sh"
PLANTED_LIST=$planted_list
QUIET_PIPE="$scratch_root/quiet"
BEGUN_LINE="$scratch_root/begun-line"
export PLANTED_LIST QUIET_PIPE BEGUN_LINE
mkfifo "$QUIET_PIPE"
printf 'begun\n' >"$BEGUN_LINE"
cat >"$planting_functions" <<'PLANTING'
start_planted() {
    mkfifo "$2.begun"
    if [ "${IGNORE_TERM:-no}" != no ]; then
        (trap '' TERM; exec "$1" "$BEGUN_LINE" -) 0<>"$QUIET_PIPE" >"$2.begun" 2>/dev/null 7>"$2" &
    else
        "$1" "$BEGUN_LINE" - 0<>"$QUIET_PIPE" >"$2.begun" 2>/dev/null 7>"$2" &
    fi
    planted_number=$!
    printf '%s\n' "$planted_number" >>"$PLANTED_LIST"
    read -r begun <"$2.begun"
}
PLANTING
. "$planting_functions"

# The stand in for cargo, for every subcommand: it starts LEFT_EXECUTABLE
# and leaves it running; then runs
# FOREGROUND_EXECUTABLE until it is stopped, as a test still running; then
# ends with CARGO_STATUS. With IGNORE_TERM=yes what it starts ignores TERM,
# and with IGNORE_TERM=all so does it.
cat >"$stand_in_folder/cargo" <<STAND_IN
#!/bin/sh
. "$planting_functions"
STAND_IN
cat >>"$stand_in_folder/cargo" <<'STAND_IN'
# The documentation tests, which run beside cargo-nextest, leave nothing.
case " $* " in *" --doc "*) exit 0 ;; esac
# The program checks.sh asks cargo-nextest to start each test through.
for argument in "$@"; do
    case $argument in
        target.*.runner=*) TEST_RUNNER=$(printf '%s\n' "$argument" | sed 's/.*"\(.*\)"]$/\1/') ;;
    esac
done
export TEST_RUNNER
if [ "${IGNORE_TERM:-no}" = all ]; then
    trap '' TERM
fi
if [ -n "${LEFT_EXECUTABLE:-}" ]; then
    start_planted "$LEFT_EXECUTABLE" "$RUN_LEFT_LIFE"
    printf '%s\n' "$planted_number" >"$RUN_LEFT_NUMBER"
fi
if [ -n "${FOREGROUND_EXECUTABLE:-}" ]; then
    start_planted "$FOREGROUND_EXECUTABLE" "$RUN_FOREGROUND_LIFE"
    printf '%s\n' "$planted_number" >"$RUN_FOREGROUND_TOLD"
    wait "$planted_number"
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

# Reads the named pipe given, into a file or nowhere, until every process
# that holds it open to write has ended. Sets reader_number.
start_reader() {
    mkfifo "$1"
    cat "$1" >"${2:-/dev/null}" &
    reader_number=$!
    printf '%s\n' "$reader_number" >>"$planted_list"
}

# What stands behind a wait, only so that a broken check ends and says so.
backstop_seconds=30

# Waits for a reader to end, which it does by itself once what it waits for
# has happened. Past the backstop it is killed, and this fails. The backstop
# and its sleep are a process group of their own, signalled a second time for
# a sleep that was being started at the first.
has_ended() {
    set -m
    (sleep "$backstop_seconds" && kill -KILL "$1") >/dev/null 2>&1 &
    set +m
    backstop_job=$!
    {
        if wait "$1"; then has_ended_status=0; else has_ended_status=1; fi
        kill -s KILL -- "-$backstop_job" || kill -KILL "$backstop_job" || true
        wait "$backstop_job" || true
        kill -s KILL -- "-$backstop_job" || true
    } 2>/dev/null
    return "$has_ended_status"
}

# The stand in for sleep: one of as many seconds as a pipe in HELD_FOLDER is
# named for says that it has begun, by its reader, and ends when a line is
# written to its pipe, so that the time passes when a test says so. Any other
# is a real one. Each is recorded, so none outlives this test.
cat >"$stand_in_folder/sleep" <<'HELD_SLEEP'
#!/bin/sh
printf '%s\n' "$$" >>"$PLANTED_LIST"
if [ -n "${HELD_FOLDER:-}" ] && [ -p "$HELD_FOLDER/$1" ]; then
    exec 7>"$HELD_FOLDER/$1.life"
    printf 'begun\n' >"$HELD_FOLDER/$1.told"
    read -r held_line <"$HELD_FOLDER/$1"
    exit 0
fi
exec /bin/sleep "$@"
HELD_SLEEP
chmod +x "$stand_in_folder/sleep"

# The stand in for ps: once the file PS_TELLS_OF_ANOTHER names is there, a
# question about one process is answered as if its number were another's. With
# TERM_AT=ps the checks are sent TERM as they ask for a process's parent, which
# they first do to stop the watchdog of a command that has ended.
cat >"$stand_in_folder/ps" <<'OTHER_PS'
#!/bin/sh
[ "${TERM_AT:-}:${2:-}" != ps:ppid= ] || kill -TERM "$CHECKS_NUMBER"
if [ "${3:-}" = -p ] && [ -e "${PS_TELLS_OF_ANOTHER:-}" ]; then
    echo another
    exit 0
fi
exec /bin/ps "$@"
OTHER_PS
chmod +x "$stand_in_folder/ps"

# The stand in for mkfifo: with TERM_AT=mkfifo the checks are sent TERM as they
# start the watchdog.
cat >"$stand_in_folder/mkfifo" <<'TERM_MKFIFO'
#!/bin/sh
[ "${TERM_AT:-}" != mkfifo ] || kill -TERM "$CHECKS_NUMBER"
exec /usr/bin/mkfifo "$@"
TERM_MKFIFO
chmod +x "$stand_in_folder/mkfifo"

# Makes a sleep of the seconds given one that is held, in held_folder. Sets
# held_told, whose reader ends once it has begun, and held_life, whose reader
# ends with it.
hold_sleep() {
    mkfifo "$held_folder/$1"
    start_reader "$held_folder/$1.told"
    held_told=$reader_number
    start_reader "$held_folder/$1.life"
    held_life=$reader_number
}

# Lets the time of a held sleep pass. In the background, since a pipe no one
# reads, as when the sleep has been stopped, would hold the test.
let_pass() {
    printf 'passed\n' >"$held_folder/$1" &
    printf '%s\n' "$!" >>"$planted_list"
}

# Starts the rust-tests stage with a test that never ends and a time limit
# that is held, and returns once both have begun. The settings follow, as
# for start_stage. Sets limit_life, whose reader ends with the limit's sleep.
start_stage_with_held_limit() {
    held_folder="$scratch_root/held-$run_number"
    mkdir "$held_folder"
    hold_sleep 1234
    limit_told=$held_told
    limit_life=$held_life
    for later_sleep in 2 10; do
        hold_sleep "$later_sleep"
        eval "told_$later_sleep=\$held_told"
    done
    start_stage rust-tests "$tree_folder" "$target_folder" \
        FOREGROUND_EXECUTABLE=/bin/cat TFII_TEST_TIME_LIMIT_SECONDS=1234 \
        HELD_FOLDER="$held_folder" "$@"
    wait_for_foreground
    has_ended "$limit_told" || check no "the time limit began"
}

run_number=0
# Starts `sh checks.sh STAGE` in the background from TREE with the target
# folder TARGET and the stand in's settings that follow, as NAME=VALUE.
# Sets run_output and run_pid; for a leftover, run_left_number, a file, and
# run_left_reader, which ends with it; for a foreground process,
# run_foreground, the file its number is in once run_foreground_told has
# ended, and run_foreground_reader, which ends with it. Interrupts
# are not ignored in it, as they would be in a background job, so a test
# can send one as Ctrl-C does; and it has no terminal, wherever this test is
# run. CHECKS_SHELL is the shell to run it in, sh unless given.
start_stage() {
    run_stage_name=$1
    run_tree=$2
    run_target=$3
    shift 3
    run_number=$((run_number + 1))
    run_output="$scratch_root/output-$run_number"
    run_left_number="$scratch_root/left-$run_number"
    run_foreground="$scratch_root/foreground-$run_number"
    for run_setting in "$@"; do
        case $run_setting in
            LEFT_EXECUTABLE=*)
                start_reader "$run_left_number.life"
                run_left_reader=$reader_number
                ;;
            FOREGROUND_EXECUTABLE=* | FOREGROUND_SUITE=*)
                start_reader "$run_foreground.told" "$run_foreground"
                run_foreground_told=$reader_number
                start_reader "$run_foreground.life"
                run_foreground_reader=$reader_number
                ;;
        esac
    done
    (cd "$run_tree" &&
        exec env PATH="$stand_in_folder:$tools_path" CARGO_TARGET_DIR="$run_target" \
            RUN_LEFT_NUMBER="$run_left_number" RUN_LEFT_LIFE="$run_left_number.life" \
            RUN_FOREGROUND_TOLD="$run_foreground.told" \
            RUN_FOREGROUND_LIFE="$run_foreground.life" "$@" \
            perl -MPOSIX -e '$SIG{INT} = "DEFAULT"; POSIX::setsid(); $ENV{CHECKS_NUMBER} = $$;
                exec $ENV{CHECKS_SHELL} || "sh", @ARGV' \
            "$checks_script" "$run_stage_name") >"$run_output" 2>&1 </dev/null &
    run_pid=$!
    printf '%s\n' "$run_pid" >>"$planted_list"
}

# Waits for the run started last, or the one given; sets stage_status.
finish_stage() {
    # The shell says when what it waited for was killed; so does the check.
    {
        if wait "${1:-$run_pid}"; then stage_status=0; else stage_status=$?; fi
    } 2>/dev/null
}

run_stage() {
    start_stage "$@"
    finish_stage
}

# Checks that a planted process has ended, by the reader of its pipe. Not
# through yes_if, whose subshell cannot wait for a process of this one.
check_gone() {
    if has_ended "$1"; then check yes "$2"; else check no "$2"; fi
}
# Waits until the run started last has its foreground process running.
wait_for_foreground() {
    has_ended "$run_foreground_told" || check no "the stand in's own test started"
}
# Ends the foreground process of a run whose own stop has failed. One that was
# stopped may be there still for a moment, or end just before this signal.
stop_foreground() {
    kill -KILL "$(cat "$run_foreground")" 2>/dev/null || true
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

printf 'a leftover from a stage that passed\n'
run_stage rust-tests "$tree_folder" "$target_folder" LEFT_EXECUTABLE="$planted_executable"
left=$(cat "$run_left_number")
check "$(yes_if fails)" "the stage fails"
check "$(yes_if names "$run_output" "$left $planted_executable")" "the leftover is named"
check_gone "$run_left_reader" "the leftover is stopped"

printf 'a leftover from a stage that failed\n'
run_stage rust-tests "$tree_folder" "$target_folder" LEFT_EXECUTABLE="$planted_executable" \
    CARGO_STATUS=3
left=$(cat "$run_left_number")
check "$(yes_if status_is 3)" "the stage keeps its own status"
check "$(yes_if names "$run_output" "$planted_executable")" "the leftover is named"
check_gone "$run_left_reader" "the leftover is stopped"

printf 'a leftover that ignores TERM\n'
run_stage rust-tests "$tree_folder" "$target_folder" LEFT_EXECUTABLE="$planted_executable" \
    IGNORE_TERM=yes
left=$(cat "$run_left_number")
check "$(yes_if fails)" "the stage fails"
check "$(yes_if names "$run_output" "$planted_executable")" "the leftover is named"
check_gone "$run_left_reader" "the leftover is killed"

printf 'a target folder whose path holds spaces\n'
spaced_target="$scratch_root/a target folder/with spaces"
spaced_executable="$spaced_target/debug/planted leftover"
plant_executable "$spaced_executable"
run_stage rust-tests "$tree_folder" "$spaced_target" LEFT_EXECUTABLE="$spaced_executable"
left=$(cat "$run_left_number")
check "$(yes_if fails)" "the stage fails"
check "$(yes_if names "$run_output" "$left $spaced_executable")" "the leftover is named whole"
check_gone "$run_left_reader" "the leftover is stopped"

printf 'a leftover of cargo-nextest, whose tests each have a group of their own\n'
nextest_folder="$scratch_root/with-nextest"
mkdir -p "$nextest_folder" "$tree_folder/.githooks"
cp "$(dirname "$checks_script")/record-test-group.sh" "$tree_folder/.githooks/"
: >"$nextest_folder/cargo-nextest"
cat >"$nextest_folder/in-its-own-group" <<'OWN_GROUP'
#!/bin/sh
exec perl -e 'setpgrp; exec @ARGV' sh "$TEST_RUNNER" "$OWN_GROUP_EXECUTABLE" "$@"
OWN_GROUP
printf '#!/bin/sh\necho "host: stand-in"\n' >"$nextest_folder/rustc"
chmod +x "$nextest_folder/cargo-nextest" "$nextest_folder/rustc" "$nextest_folder/in-its-own-group"
run_stage rust-tests "$tree_folder" "$target_folder" \
    PATH="$nextest_folder:$stand_in_folder:$tools_path" \
    LEFT_EXECUTABLE="$nextest_folder/in-its-own-group" \
    OWN_GROUP_EXECUTABLE="$planted_executable"
left=$(cat "$run_left_number")
check "$(yes_if fails)" "the stage fails"
check "$(yes_if names "$run_output" "$left $planted_executable")" "the leftover is named"
check_gone "$run_left_reader" "the leftover is stopped"

printf 'a process of this run in a folder whose name begins with the target'"'"'s\n'
neighbour_executable="$target_folder-dev/debug/planted-leftover"
plant_executable "$neighbour_executable"
run_stage rust-tests "$tree_folder" "$target_folder" LEFT_EXECUTABLE="$neighbour_executable"
left=$(cat "$run_left_number")
check "$(yes_if status_is 0)" "the stage passes"
check "$(yes_unless names "$run_output" "$neighbour_executable")" \
    "nothing is named"
check "$(yes_if is_running "$left")" "the process outside the target folder still runs"
kill -KILL "$left" 2>/dev/null || true

printf 'a process started there before the stage\n'
start_reader "$scratch_root/by-hand.life"
start_planted "$planted_executable" "$scratch_root/by-hand.life"
by_hand=$planted_number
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
    FOREGROUND_EXECUTABLE="$planted_executable"
leaving_pid=$run_pid
leaving_output=$run_output
leaving_left=$run_left_number
leaving_left_reader=$run_left_reader
wait_for_foreground
leaving_test=$(cat "$run_foreground")
start_stage rust-tests "$tree_folder" "$target_folder" \
    FOREGROUND_EXECUTABLE="$planted_executable"
other_pid=$run_pid
other_output=$run_output
wait_for_foreground
others_test=$(cat "$run_foreground")
kill "$leaving_test"
finish_stage "$leaving_pid"
left=$(cat "$leaving_left")
check "$(yes_if fails)" "the run with the leftover fails"
check "$(yes_if names "$leaving_output" "$left $planted_executable")" "its leftover is named"
check_gone "$leaving_left_reader" "its leftover is stopped"
check "$(yes_unless names "$leaving_output" "$others_test ")" \
    "the other run's test is not named"
check "$(yes_if is_running "$others_test")" "the other run's test still runs"
kill "$others_test"
finish_stage "$other_pid"
check "$(yes_if status_is 0)" "the other run passes"
check "$(yes_unless names "$other_output" "left these processes")" \
    "the other run names nothing"

printf 'a test that outlasts the time limit\n'
start_stage_with_held_limit
check "$(yes_if is_running "$run_pid")" "the stage runs until the limit"
let_pass 1234
check_gone "$run_foreground_reader" "the test is stopped, with all its group"
stop_foreground
let_pass 2
finish_stage
check "$(yes_if status_is 143)" "the stage fails"
check "$(yes_if names "$run_output" "stopped after 1234 seconds")" "the limit is named"

printf 'a test whose child ignores TERM at the time limit\n'
start_stage_with_held_limit IGNORE_TERM=yes
let_pass 1234
if has_ended "$told_2"; then check yes "it has 2 seconds to end"; else check no "it has 2 seconds to end"; fi
check "$(yes_if is_running "$(cat "$run_foreground")")" "it runs until they have passed"
let_pass 2
check_gone "$run_foreground_reader" "it is killed, though the test itself has ended"
stop_foreground
finish_stage
check "$(yes_if status_is 143)" "the stage fails"

printf 'a test that ends before the time limit\n'
start_stage_with_held_limit
kill "$(cat "$run_foreground")"
finish_stage
check "$(yes_if status_is 0)" "the stage passes"
check_gone "$limit_life" "the sleep of the time limit is stopped"

if [ -x /bin/dash ]; then
    printf 'the same in dash without a terminal, which may have no job control\n'
    start_stage_with_held_limit CHECKS_SHELL=/bin/dash
    kill "$(cat "$run_foreground")"
    finish_stage
    check "$(yes_if status_is 0)" "the stage passes"
    check_gone "$limit_life" "the sleep of the time limit is stopped"
fi

printf 'the checks killed outright while a test runs\n'
start_stage_with_held_limit
kill -KILL "$run_pid"
finish_stage
check "$(yes_if status_is 137)" "the checks are gone"
check "$(yes_if is_running "$(cat "$run_foreground")")" "the test runs on"
let_pass 1234
check_gone "$run_foreground_reader" "the test is stopped at the limit"
stop_foreground
let_pass 2

printf 'the number of the test in use by another process at the time limit\n'
another="$scratch_root/another"
start_stage_with_held_limit PS_TELLS_OF_ANOTHER="$another"
: >"$another"
let_pass 1234
check_gone "$limit_life" "the limit passes"
# The stage waits for a watchdog whose time has passed. The test is ended
# here, unless the watchdog has wrongly stopped it, which the checks say.
kill "$(cat "$run_foreground")" 2>/dev/null || true
let_pass 2
finish_stage
check "$(yes_if status_is 0)" "the stage passes"
check "$(yes_unless names "$run_output" "stopped after")" "nothing is stopped"

printf 'TERM to the checks while a test that ignores it runs\n'
start_stage_with_held_limit IGNORE_TERM=all
kill -TERM "$run_pid"
if has_ended "$told_10"; then check yes "it has 10 seconds to end"; else check no "it has 10 seconds to end"; fi
check "$(yes_if is_running "$(cat "$run_foreground")")" "it runs until they have passed"
let_pass 10
check_gone "$run_foreground_reader" "it is killed, with all its group"
stop_foreground
finish_stage
check "$(yes_if status_is 143)" "the checks end with TERM's status"

printf 'TERM to the checks as they start the watchdog\n'
checks_temporary="$scratch_root/checks-temporary"
mkdir "$checks_temporary"
start_stage rust-tests "$tree_folder" "$target_folder" FOREGROUND_EXECUTABLE=/bin/cat \
    TERM_AT=mkfifo TMPDIR="$checks_temporary"
finish_stage
check "$(yes_if status_is 143)" "the checks end with TERM's status"
check "$(yes_if rmdir "$checks_temporary")" "no pipe is left"

printf 'TERM to the checks as they stop the watchdog\n'
start_stage_with_held_limit TERM_AT=ps
kill "$(cat "$run_foreground")"
finish_stage
check "$(yes_if status_is 143)" "the checks end with TERM's status"
check_gone "$limit_life" "the sleep of the time limit is stopped"

printf 'TERM to the checks while the stage runs\n'
start_stage rust-tests "$tree_folder" "$target_folder" LEFT_EXECUTABLE="$planted_executable" \
    FOREGROUND_EXECUTABLE=/bin/cat
wait_for_foreground
kill -TERM "$run_pid"
finish_stage
left=$(cat "$run_left_number")
check "$(yes_if status_is 143)" "the checks end with TERM's status"
check "$(yes_if names "$run_output" "$planted_executable")" "the leftover is named"
check_gone "$run_left_reader" "the leftover is stopped"
check_gone "$run_foreground_reader" "the test still running is stopped"

printf 'TERM to the checks while a stage runs a command in the foreground\n'
start_stage format "$tree_folder" "$target_folder" \
    FOREGROUND_EXECUTABLE=/bin/cat
wait_for_foreground
kill -TERM "$run_pid"
# The shell acts on a signal only once its foreground command has ended.
kill "$(cat "$run_foreground")"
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
. "$planting_functions"
start_planted "$suite_executable" "\$RUN_FOREGROUND_LIFE"
printf '%s\\n' "\$planted_number" >"\$RUN_FOREGROUND_TOLD"
wait
SUITE
    done
    start_stage macos-packaging "$packaging_tree" "$target_folder" FOREGROUND_SUITE=yes
    wait_for_foreground
    kill -INT "$run_pid"
    finish_stage
    check "$(yes_if status_is 130)" "the checks end with an interrupt's status"
    check_gone "$run_foreground_reader" "the suite's child is stopped"
fi

printf 'what a stage says of a leftover:\n'
run_stage rust-tests "$tree_folder" "$target_folder" LEFT_EXECUTABLE="$planted_executable"
sed 's/^/    /' "$run_output"

if [ "$failures" -ne 0 ]; then
    printf 'test-leftover-check: %s failed\n' "$failures" >&2
    exit 1
fi
printf 'test-leftover-check: every check passed\n'
