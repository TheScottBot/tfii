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
#   repository        the tree wide repository checks
#   duplicate-code    jscpd with .jscpd.json
#   swift-format      swift format lint, strict, on the panel
#   typescript        the browser extension: tsc, eslint with no warnings,
#                     its tests, and its build for each browser family
#   clippy            clippy over the workspace
#   rust-tests        the workspace's tests
#   swift-build       the panel
#   swift-tests       the panel's tests
#   swift-release     the panel's release build, checking that it links the
#                     release Rust library and never the debug one
#   macos-packaging   the macOS packaging scripts, on macOS: the four
#                     executables and the app icon's iconset writer built,
#                     then assembled and signed ad hoc,
#                     installed into and uninstalled from temporary home
#                     folders with launchctl replaced by a stand in
#   macos-release     the whole macOS release built and signed ad hoc, as
#                     packaging/macos/build-release.sh builds it; in
#                     continuous integration, not in push, as it builds
#                     everything again for release
#   experiment-kit    the Windows experiment kit, on Windows: every script
#                     parsed by Windows PowerShell 5.1 and PowerShell 7, no
#                     file write outside the allowed ones, the probe built
#                     by the kit's own build function, and the redaction fed
#                     the strings that once leaked; in continuous
#                     integration only (GITHUB_ACTIONS set), also the probe's
#                     modes run, the hook checked with keys sent to it, and
#                     experiment 13's task removal checked on a planted
#                     failure, since they install a keyboard hook and
#                     register a scheduled task
#   commit-messages   the message of every commit after BASE up to TIP, as
#                     recorded; TIP defaults to HEAD and BASE to the commit
#                     in .githooks/history-baseline
#   message-file      one message file, as the commit-msg hook is given it
#   commit            format, repository, duplicate-code, and swift-format
#                     where swift is installed
#   push              commit, then clippy, rust-tests, typescript, on
#                     macOS with swift, swift-build, swift-tests and
#                     swift-release, on macOS, macos-packaging, and on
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

set -eu

RUSTFLAGS="-D warnings"
export RUSTFLAGS

checks_git_directory=${CHECKS_GIT_DIR:-}
checks_git_index_file=${CHECKS_GIT_INDEX_FILE:-}
unset CHECKS_GIT_DIR CHECKS_GIT_INDEX_FILE

checks_binary="${CARGO_TARGET_DIR:-target}/debug/tfii-repository-checks"
history_baseline_file=.githooks/history-baseline
panel_directory=products/tfii-panel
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
    set -m
    "$@" </dev/null &
    limited_job=$!
    set +m
    (
        waited_seconds=0
        while kill -0 "$limited_job" 2>/dev/null; do
            if [ "$waited_seconds" -ge "$time_limit_seconds" ]; then
                printf 'checks: stopped after %s seconds: %s\n' "$time_limit_seconds" "$*" >&2
                kill -TERM -- "-$limited_job" 2>/dev/null || true
                sleep 2
                kill -KILL -- "-$limited_job" 2>/dev/null || true
                exit 0
            fi
            sleep 1
            waited_seconds=$((waited_seconds + 1))
        done
    ) &
    watchdog_job=$!
    limited_status=0
    wait "$limited_job" || limited_status=$?
    kill "$watchdog_job" 2>/dev/null || true
    wait "$watchdog_job" 2>/dev/null || true
    return "$limited_status"
}

with_git_pointers() {
    if [ -n "$checks_git_directory" ]; then
        env GIT_DIR="$checks_git_directory" GIT_INDEX_FILE="$checks_git_index_file" \
            GIT_WORK_TREE="$PWD" "$@"
    else
        "$@"
    fi
}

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
        format)
            require cargo "install Rust through rustup"
            say "format: cargo fmt"
            cargo fmt --all --check
            ;;
        repository)
            build_repository_checks
            say "repository: the tree wide checks"
            with_git_pointers "$checks_binary" all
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
                node scripts/build-extension.mjs)
            ;;
        swift-format)
            require swift "install Xcode or a Swift toolchain"
            say "swift-format: swift format lint"
            (cd "$panel_directory" &&
                swift format lint --strict --recursive Package.swift Sources)
            ;;
        clippy)
            require cargo "install Rust through rustup"
            say "clippy: the workspace"
            cargo clippy --locked --workspace --all-targets
            ;;
        rust-tests)
            require cargo "install Rust through rustup"
            say "rust-tests: the workspace"
            cargo test --locked --workspace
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
            (cd "$panel_directory" && swift test)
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
            else
                say "not in continuous integration: the probe mode, hook and task tests skipped"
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
            check_stage clippy
            check_stage rust-tests
            check_stage typescript
            if [ "$(uname -s)" = Darwin ] && swift_is_installed; then
                check_stage swift-build
                check_stage swift-tests
                check_stage swift-release
            else
                say "not macOS with swift: swift-build, swift-tests and swift-release skipped"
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
}

if [ $# -eq 0 ]; then
    check_stage usage
fi
check_stage "$@"
