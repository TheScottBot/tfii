#!/bin/sh
# The checks every commit and push must pass, as named stages (T15). The
# hooks run them in a temporary copy of what is committed or pushed, and
# continuous integration runs them in its checkout one stage per step, so
# the list of checks is kept here once. POSIX sh, run from the root of the
# tree to check:
#
#     sh .githooks/checks.sh STAGE [ARGUMENTS]
#
# Stages:
#   format            cargo fmt, checking only
#   repository        the tree wide repository checks, and the Thyme theme
#                     against the digest of the release it comes from
#   duplicate-code    jscpd with .jscpd.json
#   swift-format      swift format lint, strict, on the panel
#   typescript        the browser extension: tsc, eslint with no warnings,
#                     its tests, its build for each browser family, and
#                     its signing script against a stand in for Mozilla
#   clippy            clippy over the workspace, and for Windows too where
#                     its Rust target is installed
#   rust-tests        the workspace's tests, side by side where cargo-nextest
#                     is installed, else one test program after another
#   swift-build       the panel
#   swift-tests       the panel's tests
#   swift-release     the panel's release build, checking that it links the
#                     release Rust library and never the debug one
#   csharp-tests      the Windows panel's C#: every project compiled with
#                     warnings as errors, those that call Windows included,
#                     and the portable core's tests run, on any platform
#                     with the .NET SDK global.json names
#   hook-install      the hooks' installer and every rule of the hooks, in
#                     scratch repositories
#   macos-packaging   the macOS packaging scripts, on macOS: the four
#                     executables and the app icon's iconset writer built,
#                     then assembled and signed ad hoc,
#                     installed into and uninstalled from temporary home
#                     folders with launchctl replaced by a stand in
#   leftover-check    the leftover process check below, against planted
#                     leftovers, through the real stages with a stand in for
#                     cargo; skipped where the check is
#   macos-release     the whole macOS release built and signed ad hoc, as
#                     packaging/macos/build-release.sh builds it; in
#                     continuous integration, not in push, as it builds
#                     everything again for release
#   experiment-kit    the Windows experiment kit, on Windows: every script
#                     parsed by Windows PowerShell 5.1 and PowerShell 7, no
#                     file write outside the allowed ones, the probe built
#                     by the kit's own build function, the redaction fed
#                     the strings that once leaked, and the test build
#                     kit's process record, stop, output and bundle (T25),
#                     with hidden PowerShell processes of its own; in
#                     continuous integration only (GITHUB_ACTIONS set),
#                     also the probe's modes run, the hook checked with
#                     keys sent to it,
#                     experiment 13's task removal checked on a planted
#                     failure, the reruns' probe modes run with windows and
#                     keys of the test's own, and the rerun of experiment
#                     13 run with a real task, since they install a
#                     keyboard hook, send keys and register scheduled tasks
#   commit-messages   the message of every commit after BASE up to TIP, as
#                     recorded; TIP defaults to HEAD and BASE to the commit
#                     in .githooks/history-baseline
#   message-file      one message file, as the commit-msg hook is given it
#   commit            format, repository, duplicate-code, and swift-format
#                     where swift is installed
#   push              commit, then clippy, leftover-check, rust-tests,
#                     typescript, on
#                     macOS with swift, swift-build, swift-tests and
#                     swift-release, where the .NET SDK is installed,
#                     csharp-tests, on macOS, macos-packaging, and on
#                     Windows with PowerShell 7,
#                     experiment-kit
#
# Every Rust build treats warnings as errors through RUSTFLAGS, as in
# continuous integration, so all stages share one build, and passes --locked,
# so a lock file out of step with a manifest fails rather than being
# rewritten. When the hooks set CHECKS_GIT_DIR and CHECKS_GIT_INDEX_FILE, the
# values are taken and the variables cleared at once: only the stages that
# read git are pointed at that repository and index, with this directory as
# the work tree, and no other stage, and no test, inherits them.
#
# The stages that run tests, rust-tests, swift-tests, csharp-tests and
# macos-packaging,
# must leave no process behind (T21). Each runs its tests in process groups
# of their own, under a time limit; a process a test starts stays in its
# group even once its parent has gone. After each stage, passed or failed,
# every process still in one of this run's groups whose executable lies
# under the stage's folders (CARGO_TARGET_DIR, or target, and the panel's
# .build) is named, stopped, and fails the stage. A process another run
# started, from the same folders or not, is in another group and left
# alone. On the way out, a signal included, the group still running is
# stopped whole.

set -eu

RUSTFLAGS="-D warnings"
export RUSTFLAGS

# The tests of random input draw the same input on every run, so a push cannot
# fail over what it did not change. Each night they draw other input
# (`.github/workflows/nightly.yml`). `PROPTEST_RNG_SEED` set to another whole
# number draws other input here too.
PROPTEST_RNG_SEED=${PROPTEST_RNG_SEED:-20261230}
export PROPTEST_RNG_SEED

checks_git_directory=${CHECKS_GIT_DIR:-}
checks_git_index_file=${CHECKS_GIT_INDEX_FILE:-}
unset CHECKS_GIT_DIR CHECKS_GIT_INDEX_FILE

checks_binary="${CARGO_TARGET_DIR:-target}/debug/tfii-repository-checks"
history_baseline_file=.githooks/history-baseline
panel_directory=products/tfii-panel
windows_panel_directory=products/tfii-panel-windows
extension_directory=products/browser-bridge/extension
experiment_kit_tests=shared/experiments/windows/tests

say() {
    printf 'checks: %s\n' "$*"
}

fail() {
    printf 'checks: %s\n' "$*" >&2
    exit 1
}

require() {
    if ! command -v "$1" >/dev/null 2>&1; then
        fail "$1 is not installed: $2"
    fi
}

# Runs a command with a limit in seconds, so a hang fails the stage instead of
# holding it for ever. The command runs in its own process group (job
# control, `set -m`, which the macOS sh allows in a script), so everything it
# started is stopped with it when the limit passes.
run_with_time_limit() {
    time_limit_seconds=$1
    shift
    hold_signals
    set -m
    "$@" </dev/null &
    limited_job=$!
    set +m
    # Its group, which is the job's own number, is kept for the leftover
    # check, and stopped on the way out if the job still runs then.
    stage_process_groups="$stage_process_groups $limited_job"
    running_process_group=$limited_job
    limited_start=$(start_of "$limited_job")
    # The command's end is waited for below, and stops the watchdog, whose
    # only time is the limit itself.
    start_watchdog "$time_limit_seconds" stop_at_limit "$time_limit_seconds" "$@"
    heed_signals
    limited_status=0
    wait "$limited_job" || limited_status=$?
    running_process_group=
    stop_watchdog
    return "$limited_status"
}

# When a process started, or nothing once it has ended.
start_of() {
    ps -o lstart= -p "$1" 2>/dev/null || true
}

# Whether the command under the limit still runs. The number of an ended one
# can be used again, so it must still be this script's child or, should this
# script have been killed outright, have started when the command did.
limited_job_runs() {
    if [ "$(ps -o ppid= -p "$limited_job" 2>/dev/null | tr -d ' ')" = "$$" ]; then
        return 0
    fi
    [ -n "$limited_start" ] && [ "$(start_of "$limited_job")" = "$limited_start" ]
}

# Sends a signal to the group of the command under the limit, or to the
# command alone where the shell could not give it a group, as dash before
# 0.5.11 without a terminal cannot.
signal_limited_job() {
    kill -s "$1" -- "-$limited_job" 2>/dev/null ||
        { limited_job_runs && kill -s "$1" "$limited_job" 2>/dev/null; } || true
}

# What the watchdog does at the limit, given in seconds before the command.
stop_at_limit() {
    limited_job_runs || return 0
    passed_seconds=$1
    shift
    printf 'checks: stopped after %s seconds: %s\n' "$passed_seconds" "$*" >&2
    signal_limited_job TERM
    # What does not end by itself in this time is killed.
    sleep 2
    signal_limited_job KILL
}

# Each signal ends the script with its own status, through the EXIT trap,
# since sh carries on after a trap handler that does not exit.
heed_signals() {
    trap 'exit 129' HUP
    trap 'exit 130' INT
    trap 'exit 143' TERM
    [ -z "$held_status" ] || exit "$held_status"
}

# Keeps a signal until `heed_signals`, while a process is started and its
# number not yet known.
held_status=
hold_signals() {
    trap 'held_status=129' HUP
    trap 'held_status=130' INT
    trap 'held_status=143' TERM
}

# Starts a watchdog, which runs a command once the seconds given have passed,
# unless `stop_watchdog` comes first. Its own process group keeps a Ctrl-C
# from ending it before what it watches. It says, by a pipe, which process its
# sleep is, for `stop_watchdog`. The pipe is open at both ends before the
# start, so neither side can be left waiting for the other to open it. Signals
# to this script must be held, by `hold_signals`, or one could end it before
# it knows the watchdog.
start_watchdog() {
    pipe_folder=$(mktemp -d "${TMPDIR:-/tmp}/tfii-checks.XXXXXX")
    mkfifo "$pipe_folder/sleep"
    exec 8<>"$pipe_folder/sleep"
    rm -rf "$pipe_folder"
    set -m
    (
        sleep "$1" 8>&- &
        printf '%s\n' "$!" >&8
        exec 8>&-
        # Not zero for a sleep that was stopped.
        wait "$!" 2>/dev/null || exit 0
        shift
        "$@"
    ) &
    watchdog_job=$!
    set +m
    # A signal that is held can cut a read short.
    until read -r watchdog_sleep <&8; do :; done
    exec 8>&-
}

# Stops the watchdog, if any, by stopping its sleep, so that none is left in
# any shell. One whose time has passed has no sleep any more, and is waited
# for, so that what it has begun is done whole. The watchdog is not sent a
# signal to trap: a shell can miss one that comes just before its `wait`, and
# would then wait the whole time out.
stop_watchdog() {
    if [ -n "$watchdog_job" ]; then
        if [ "$(ps -o ppid= -p "$watchdog_sleep" 2>/dev/null | tr -d ' ')" = "$watchdog_job" ]; then
            kill -s KILL "$watchdog_sleep" 2>/dev/null || true
        fi
        # A signal that is held can cut a wait short. 127 is the answer for
        # one that has been waited for to its end.
        watchdog_status=0
        while [ "$watchdog_status" -ne 127 ]; do
            watchdog_status=0
            wait "$watchdog_job" 2>/dev/null || watchdog_status=$?
            kill -s 0 "$watchdog_job" 2>/dev/null || break
        done
        watchdog_job=
    fi
}

with_git_pointers() {
    if [ -n "$checks_git_directory" ]; then
        env GIT_DIR="$checks_git_directory" GIT_INDEX_FILE="$checks_git_index_file" \
            GIT_WORK_TREE="$PWD" "$@"
    else
        "$@"
    fi
}

# The folders the test stages build into and run from, one per line,
# resolved through links as lsof and /proc report executables. A folder not
# made yet holds nothing to run.
watched_folders() {
    for watched_folder in "${CARGO_TARGET_DIR:-target}" "$panel_directory/.build"; do
        if [ -d "$watched_folder" ]; then
            (cd "$watched_folder" && pwd -P)
        fi
    done
}

# The executable of each listed process, as PID PATH lines.
executables_of() {
    if [ -z "$*" ]; then
        return 0
    fi
    case $(uname -s) in
        Darwin)
            # The first text file lsof lists for a process is its executable.
            lsof -nP -w -a -p "$(printf '%s\n' "$@" | paste -s -d , -)" -d txt -Fpn 2>/dev/null |
                awk '/^p/ { pid = substr($0, 2); first = 1; next }
                    /^n/ { if (first) { print pid, substr($0, 2); first = 0 } }' || true
            ;;
        Linux)
            for listed_number in "$@"; do
                if executable_path=$(readlink "/proc/$listed_number/exe" 2>/dev/null); then
                    printf '%s %s\n' "$listed_number" "$executable_path"
                fi
            done
            ;;
    esac
}

# Every process still in one of this run's process groups whose executable
# lies under a watched folder, as PID PATH lines. A folder matches only as a
# whole name: target does not hold target-dev.
processes_left_in_stage_groups() {
    if [ -n "$test_groups_file" ] && [ -f "$test_groups_file" ]; then
        stage_process_groups="$stage_process_groups $(cat "$test_groups_file")"
    fi
    if [ -z "$stage_process_groups" ]; then
        return 0
    fi
    folders_to_watch=$(watched_folders)
    if [ -z "$folders_to_watch" ]; then
        return 0
    fi
    # shellcheck disable=SC2086 # the numbers are split on purpose
    executables_of $(ps -axo pid=,pgid= | GROUPS_OF_RUN="$stage_process_groups" awk '
        BEGIN { count = split(ENVIRON["GROUPS_OF_RUN"], groups, " ")
                for (group_index = 1; group_index <= count; group_index++) wanted[groups[group_index]] = 1 }
        ($2 in wanted) { print $1 }') |
        WATCHED="$folders_to_watch" awk '
        BEGIN { count = split(ENVIRON["WATCHED"], folders, "\n") }
        {
            path = substr($0, index($0, " ") + 1)
            for (folder_index = 1; folder_index <= count; folder_index++) {
                if (index(path, folders[folder_index] "/") == 1) { print; next }
            }
        }'
}

# Where the leftover check runs: lsof on macOS and /proc on Linux. Elsewhere,
# Windows' shells among them, the test stages run as they always did.
leftovers_are_checked() {
    case $(uname -s) in
        Darwin) command -v lsof >/dev/null 2>&1 ;;
        Linux) [ -d /proc/self ] ;;
        *) return 1 ;;
    esac
}

# The stage whose leftovers are checked when it ends, empty outside one, the
# process groups its tests ran in, and the group and the watchdog running
# now, if any.
watched_stage=
stage_process_groups=
running_process_group=
watchdog_job=
# Where cargo-nextest's tests record their process groups, or nothing.
test_groups_file=

# Runs one test command of a watched stage in a process group of its own,
# with a limit in seconds that TFII_TEST_TIME_LIMIT_SECONDS may change, so a
# hung test fails the stage rather than holding it for ever.
run_tests() {
    if leftovers_are_checked; then
        run_with_time_limit "${TFII_TEST_TIME_LIMIT_SECONDS:-1800}" "$@"
    else
        "$@"
    fi
}

# cargo-nextest runs every test of the workspace, each in a process of its
# own, and no documentation tests, so cargo runs those. The groups its tests
# run in are recorded where leftovers are checked.
run_rust_tests() {
    if ! command -v cargo-nextest >/dev/null 2>&1; then
        say "cargo-nextest is not installed, so the test programs run one after another"
        run_tests cargo test --locked --workspace
        return
    fi
    set -- cargo nextest run --locked --workspace --no-fail-fast \
        --status-level slow --final-status-level slow
    if leftovers_are_checked; then
        test_groups_file=$(mktemp "${TMPDIR:-/tmp}/tfii-test-groups.XXXXXX")
        export TFII_TEST_GROUPS_FILE="$test_groups_file"
        test_host=$(rustc -vV | sed -n 's/^host: //p')
        set -- "$@" --config \
            "target.$test_host.runner=[\"sh\", \"$PWD/.githooks/record-test-group.sh\"]"
    fi
    run_tests "$@"
    run_tests cargo test --locked --workspace --doc
}

begin_watching_stage() {
    watched_stage=$1
    stage_process_groups=
    if ! leftovers_are_checked; then
        say "leftover processes are not checked on $(uname -s)"
    fi
}

# Names and stops every process the watched stage left running. Returns 1
# when there were any.
stop_processes_left_by_stage() {
    stopped_stage=$watched_stage
    watched_stage=
    if ! leftovers_are_checked; then
        return 0
    fi
    left_processes=$(processes_left_in_stage_groups)
    stage_process_groups=
    if [ -n "$test_groups_file" ]; then
        rm -f "$test_groups_file"
        test_groups_file=
    fi
    if [ -z "$left_processes" ]; then
        return 0
    fi
    printf 'checks: %s left these processes running; they are stopped:\n' "$stopped_stage" >&2
    printf '%s\n' "$left_processes" | while read -r left_number left_path; do
        printf '  %s %s\n' "$left_number" "$left_path" >&2
        kill -TERM "$left_number" 2>/dev/null || true
    done
    left_numbers=$(printf '%s\n' "$left_processes" | cut -d ' ' -f 1)
    # They are not this script's children, so it cannot `wait` for them, and
    # macOS has no command that waits for another's process. So it looks, for
    # at most two seconds, and only once a stage has failed by leaving them.
    stop_wait_tenths=0
    while [ "$stop_wait_tenths" -lt 20 ]; do
        still_running=no
        for left_number in $left_numbers; do
            if kill -0 "$left_number" 2>/dev/null; then
                still_running=yes
            fi
        done
        if [ "$still_running" = no ]; then
            break
        fi
        sleep 0.1
        stop_wait_tenths=$((stop_wait_tenths + 1))
    done
    # One that ignored TERM is killed.
    for left_number in $left_numbers; do
        kill -KILL "$left_number" 2>/dev/null || true
    done
    return 1
}

# On the way out, after a failed stage or a signal: the leftovers of the
# watched stage are named and stopped, then the group still running, such as
# a packaging suite in its own group, which a Ctrl-C does not reach, is
# stopped whole. The exit status stays what it was.
clean_up_on_exit() {
    exit_status=$?
    hold_signals
    if [ -n "$watched_stage" ]; then
        stop_processes_left_by_stage || true
    fi
    # Also when the command has just ended and its watchdog not yet.
    stop_watchdog
    if [ -n "$running_process_group" ]; then
        signal_limited_job TERM
        # Its first process is this script's child, so its end is waited for.
        # The time is only for one that ignores TERM.
        start_watchdog 10 signal_limited_job KILL
        wait "$running_process_group" 2>/dev/null || true
        stop_watchdog
        kill -s KILL -- "-$running_process_group" 2>/dev/null || true
    fi
    exit "$exit_status"
}
trap clean_up_on_exit EXIT
heed_signals

swift_is_installed() {
    command -v swift >/dev/null 2>&1
}

build_repository_checks() {
    require cargo "install Rust through rustup"
    say "building the repository checks"
    if ! cargo build --quiet --locked -p tfii-repository-checks; then
        fail "the repository checks did not build"
    fi
}

check_stage() {
    stage_name=$1
    shift
    case $stage_name in
        rust-tests | swift-tests | csharp-tests | macos-packaging) begin_watching_stage "$stage_name" ;;
    esac
    case $stage_name in
        format)
            require cargo "install Rust through rustup"
            say "format: cargo fmt"
            cargo fmt --all --check
            ;;
        repository)
            build_repository_checks
            say "repository: the tree wide checks"
            with_git_pointers "$checks_binary" all || return 1
            require shasum "install Perl, which brings it"
            say "repository: the Thyme theme against its release's digest"
            if ! (cd shared/theme && shasum -a 256 --strict -c SHA256SUMS); then
                fail "shared/theme/thyme.json is not the release's copy: shared/theme/README.md says how it is replaced"
            fi
            ;;
        duplicate-code)
            duplicate_code_detector=${JSCPD:-node_modules/.bin/jscpd}
            require node "install Node.js, then run pnpm install"
            if [ ! -x "$duplicate_code_detector" ]; then
                fail "jscpd is not at $duplicate_code_detector: run pnpm install"
            fi
            say "duplicate-code: jscpd"
            "$duplicate_code_detector" .
            ;;
        typescript)
            require node "install Node.js, then run pnpm install"
            node_tools="$PWD/node_modules/.bin"
            if [ ! -x "$node_tools/tsc" ] || [ ! -x "$node_tools/eslint" ]; then
                fail "tsc and eslint are not in $node_tools: run pnpm install"
            fi
            say "typescript: the browser extension"
            # A fresh build, so no compiled file left from a removed source is
            # tested or packaged.
            (cd "$extension_directory" &&
                rm -rf build &&
                "$node_tools/tsc" -p tsconfig.json &&
                "$node_tools/eslint" --max-warnings 0 . &&
                node --test 'build/compiled/tests/**/*.test.js' &&
                node scripts/build-extension.mjs &&
                sh scripts/test-publish-addon.sh)
            ;;
        swift-format)
            require swift "install Xcode or a Swift toolchain"
            say "swift-format: swift format lint"
            (cd "$panel_directory" &&
                swift format lint --strict --recursive Package.swift Sources)
            ;;
        hook-install)
            require git "install git"
            say "hook-install: only this repository's three hooks are run"
            sh .githooks/tests/test-install.sh
            say "hook-install: each rule of the hooks refuses what breaks it"
            sh .githooks/tests/test-hooks.sh
            ;;
        clippy)
            require cargo "install Rust through rustup"
            say "clippy: the workspace"
            cargo clippy --locked --workspace --all-targets
            # Code that only one platform compiles is otherwise first seen by
            # continuous integration.
            windows_target=x86_64-pc-windows-msvc
            if rustc --version --verbose | grep -q "^host: $windows_target\$"; then
                :
            elif command -v rustup >/dev/null 2>&1 &&
                rustup target list --installed | grep -q -x "$windows_target"; then
                say "clippy: the workspace, for Windows"
                cargo clippy --locked --workspace --all-targets --target "$windows_target"
            else
                say "the Windows target is not installed (rustup target add $windows_target): clippy for Windows skipped"
            fi
            ;;
        rust-tests)
            require cargo "install Rust through rustup"
            say "rust-tests: the workspace"
            run_rust_tests
            ;;
        leftover-check)
            if leftovers_are_checked; then
                say "leftover-check: planted leftovers are caught and stopped"
                # It takes about five seconds; the limit makes a hang fail.
                run_with_time_limit 600 sh .githooks/tests/test-leftover-check.sh
            else
                say "leftover-check: leftover processes are not checked on $(uname -s), so not tested"
            fi
            ;;
        swift-build)
            require swift "install Xcode or a Swift toolchain"
            say "swift-build: the panel"
            # The panel links the tray icon renderer's Rust static library, which
            # SwiftPM cannot build itself.
            sh "$panel_directory/scripts/build-rust-library.sh"
            (cd "$panel_directory" && swift build -Xswiftc -warnings-as-errors)
            ;;
        swift-tests)
            require swift "install Xcode or a Swift toolchain"
            say "swift-tests: the panel"
            # The panel links the tray icon renderer's Rust static library, which
            # SwiftPM cannot build itself.
            sh "$panel_directory/scripts/build-rust-library.sh"
            run_tests sh -c 'cd "$1" && swift test' sh "$panel_directory"
            ;;
        swift-release)
            require swift "install Xcode or a Swift toolchain"
            say "swift-release: the panel's release build and its library"
            # SwiftPM ignores configuration conditions on linker settings, so
            # this proves the release build links only the release library.
            sh "$panel_directory/scripts/build-rust-library.sh"
            sh "$panel_directory/scripts/build-rust-library.sh" release
            sh "$panel_directory/scripts/check-release-link.sh"
            ;;
        csharp-tests)
            require dotnet "install the .NET SDK that $windows_panel_directory/global.json names"
            say "csharp-tests: the Windows panel's C# and its portable core's tests"
            run_tests sh -c '
                set -eu
                # No build server or compiler server outlives the stage.
                export MSBUILDDISABLENODEREUSE=1 DOTNET_CLI_USE_MSBUILD_SERVER=0
                export DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1
                # global.json is looked for from the working folder up. The
                # real path: through a symbolic link, as in the temporary
                # folder on macOS, NuGet takes each project for two and
                # sometimes fails writing both at once.
                cd -P "$1"
                dotnet restore Tfii.PanelWindows.slnx --locked-mode \
                    -p:EnableWindowsTargeting=true
                # Compiled only: running these needs Windows and the C ABI
                # library, which the build target asks for.
                dotnet build tests/Tfii.PanelWin32.Tests -t:Compile --no-restore \
                    --configuration Release -p:EnableWindowsTargeting=true \
                    -p:UseSharedCompilation=false
                dotnet test tests/Tfii.PanelCore.Tests --no-restore \
                    --configuration Release -p:UseSharedCompilation=false
            ' sh "$windows_panel_directory"
            ;;
        macos-packaging)
            require cargo "install Rust through rustup"
            if [ "$(uname -s)" != Darwin ]; then
                fail "macos-packaging runs on macOS only"
            fi
            say "macos-packaging: the executables the scripts install"
            cargo build --quiet --locked -p tfiid -p tfii-cli \
                -p tfii-provider-macos-windows -p tfii-browser-native-host
            say "macos-packaging: the app icon's iconset writer"
            cargo build --quiet --locked -p tfii-tray-icon --example app_iconset
            # Each suite takes under two minutes; the limit, which
            # TFII_PACKAGING_TIME_LIMIT_SECONDS may change, makes a hang
            # fail fast.
            packaging_time_limit=${TFII_PACKAGING_TIME_LIMIT_SECONDS:-600}
            say "macos-packaging: assemble, install and uninstall in temporary home folders"
            run_with_time_limit "$packaging_time_limit" sh packaging/macos/tests/test-packaging.sh
            say "macos-packaging: the edge cases the T10 test round probed"
            run_with_time_limit "$packaging_time_limit" sh packaging/macos/tests/probe-packaging-t10.sh
            ;;
        macos-release)
            require cargo "install Rust through rustup"
            require swift "install Xcode or a Swift toolchain"
            say "macos-release: the whole release, signed ad hoc"
            sh packaging/macos/build-release.sh --identity -
            ;;
        experiment-kit)
            require powershell.exe "run it on Windows, which has Windows PowerShell 5.1 built in"
            require pwsh "install PowerShell 7"
            say "experiment-kit: parse in Windows PowerShell 5.1"
            powershell.exe -NoProfile -NonInteractive -File "$experiment_kit_tests/Test-KitParse.ps1"
            say "experiment-kit: parse in PowerShell 7"
            pwsh -NoProfile -NonInteractive -File "$experiment_kit_tests/Test-KitParse.ps1"
            say "experiment-kit: every file write is an allowed one"
            powershell.exe -NoProfile -NonInteractive -File "$experiment_kit_tests/Test-KitWrites.ps1"
            # The work machine runs Windows PowerShell 5.1, so the build and the
            # redaction are checked there.
            say "experiment-kit: the probe, built by the kit's own build function"
            powershell.exe -NoProfile -NonInteractive -File "$experiment_kit_tests/Test-ProbeBuild.ps1"
            say "experiment-kit: the redaction and the title description"
            powershell.exe -NoProfile -NonInteractive -File "$experiment_kit_tests/Test-KitFunctions.ps1"
            # It starts only hidden Windows PowerShell processes of its own,
            # which sleep or write one line, and stops every one, so it runs
            # on any Windows machine.
            say "experiment-kit: the test build kit's process record, stop, output and bundle"
            powershell.exe -NoProfile -NonInteractive -File "$experiment_kit_tests/Test-TestBuildKit.ps1"
            # These install a keyboard hook, send keys and register a
            # scheduled task, so they run on a CI runner only, never from a
            # push on someone's own Windows machine.
            if [ -n "${GITHUB_ACTIONS:-}" ]; then
                say "experiment-kit: the probe's modes that need no one at the keyboard"
                powershell.exe -NoProfile -NonInteractive -File "$experiment_kit_tests/Test-ProbeModes.ps1"
                say "experiment-kit: the hook stores modifiers only"
                powershell.exe -NoProfile -NonInteractive -File "$experiment_kit_tests/Test-HookKeepsModifiersOnly.ps1"
                say "experiment-kit: experiment 13 removes its task after a failure"
                powershell.exe -NoProfile -NonInteractive -File "$experiment_kit_tests/Test-ScheduledTaskCleanup.ps1"
                say "experiment-kit: the probe's modes the reruns added"
                powershell.exe -NoProfile -NonInteractive -File "$experiment_kit_tests/Test-RerunModes.ps1"
                say "experiment-kit: the rerun of experiment 13 with a real task"
                powershell.exe -NoProfile -NonInteractive -File "$experiment_kit_tests/Test-RerunScheduledTask.ps1"
            else
                say "not in continuous integration: the probe mode, hook, task and rerun tests skipped"
            fi
            ;;
        commit-messages)
            require git "install git"
            if [ $# -gt 2 ]; then
                fail "commit-messages takes at most TIP and BASE, not: $*"
            fi
            message_tip=${1:-HEAD}
            if [ -n "${2:-}" ]; then
                message_base=$2
            else
                if [ ! -r "$history_baseline_file" ]; then
                    fail "$history_baseline_file is missing"
                fi
                message_base=$(tr -d '[:space:]' <"$history_baseline_file")
                if [ -z "$message_base" ]; then
                    fail "$history_baseline_file is blank: it must hold one commit id"
                fi
            fi
            if ! with_git_pointers git rev-parse --verify --quiet "$message_base^{commit}" >/dev/null; then
                fail "the base $message_base is not a commit here"
            fi
            if ! with_git_pointers git rev-parse --verify --quiet "$message_tip^{commit}" >/dev/null; then
                fail "the tip $message_tip is not a commit here"
            fi
            if ! with_git_pointers git merge-base --is-ancestor "$message_base" "$message_tip"; then
                fail "the base $message_base is not an ancestor of $message_tip, so the commits between them are not a range"
            fi
            build_repository_checks
            say "commit-messages: after $message_base up to $message_tip"
            with_git_pointers "$checks_binary" commit-message \
                --revisions "$message_base..$message_tip"
            ;;
        message-file)
            if [ $# -ne 1 ] || [ -z "$1" ]; then
                fail "message-file takes exactly the path of the message file"
            fi
            build_repository_checks
            say "message-file: $1"
            with_git_pointers "$checks_binary" commit-message --file "$1"
            ;;
        commit)
            check_stage format
            check_stage repository
            check_stage duplicate-code
            if swift_is_installed; then
                check_stage swift-format
            else
                say "swift is not installed: swift-format skipped"
            fi
            ;;
        push)
            check_stage commit
            check_stage hook-install
            check_stage clippy
            check_stage leftover-check
            check_stage rust-tests
            check_stage typescript
            if [ "$(uname -s)" = Darwin ] && swift_is_installed; then
                check_stage swift-build
                check_stage swift-tests
                check_stage swift-release
            else
                say "not macOS with swift: swift-build, swift-tests and swift-release skipped"
            fi
            if command -v dotnet >/dev/null 2>&1; then
                check_stage csharp-tests
            else
                say "the .NET SDK is not installed: csharp-tests skipped"
            fi
            if [ "$(uname -s)" = Darwin ]; then
                check_stage macos-packaging
            else
                say "not macOS: macos-packaging skipped"
            fi
            if command -v powershell.exe >/dev/null 2>&1 && command -v pwsh >/dev/null 2>&1; then
                check_stage experiment-kit
            else
                say "not Windows with PowerShell 7: experiment-kit skipped"
            fi
            ;;
        *)
            printf 'usage: sh .githooks/checks.sh STAGE [ARGUMENTS]; see the comment at its top\n' >&2
            exit 2
            ;;
    esac
    if [ -n "$watched_stage" ] && [ "$watched_stage" = "$stage_name" ]; then
        if ! stop_processes_left_by_stage; then
            fail "$stage_name left processes running, named above"
        fi
    fi
}

if [ $# -eq 0 ]; then
    check_stage usage
fi
check_stage "$@"
