#!/bin/sh
# Independent probes of the macOS packaging scripts (WE10), written apart
# from test-packaging.sh. Every install and uninstall goes into a temporary
# home folder, launchctl is replaced by fake-launchctl.sh with a tripwire in
# its place on PATH, and signing is ad hoc, so nothing is installed on this
# Mac, no launchd job is loaded and no privacy setting is touched. POSIX sh,
# after the four executables and the app icon's iconset writer are built:
#
#     sh packaging/macos/tests/probe-packaging-t10.sh
#
# TFII_PACKAGING_TEST_EXECUTABLES names the folder holding the four
# executables; it defaults to the debug build under CARGO_TARGET_DIR, or
# target. TFII_PACKAGING_TEST_ICONSET_WRITER names the iconset writer, the
# example `app_iconset` of tfii-tray-icon, by default the debug build's.
# TFII_PROBE_RESOURCE_BUNDLE may name a real SwiftPM resource bundle to
# assemble the panel with, in place of the stand in.

set -eu

tests_folder=$(cd "$(dirname "$0")" && pwd)
packaging_folder=$(cd "$tests_folder/.." && pwd)
repository_root=$(cd "$packaging_folder/../.." && pwd)
executables_source=${TFII_PACKAGING_TEST_EXECUTABLES:-${CARGO_TARGET_DIR:-$repository_root/target}/debug}
iconset_writer=${TFII_PACKAGING_TEST_ICONSET_WRITER:-$executables_source/examples/app_iconset}

script_name=probe-packaging
dry_run=no
. "$packaging_folder/packaging-library.sh"
panel_identifier=$(plutil -extract CFBundleIdentifier raw -o - \
    "$repository_root/products/tfii-panel/AppBundle/Info.plist")

scratch_root=$(mktemp -d "${TMPDIR:-/tmp}/tfii-packaging-probes.XXXXXX")
scratch_root=$(cd "$scratch_root" && pwd -P)
started_processes="$scratch_root/started-processes"
: >"$started_processes"
cleanup() {
    while IFS= read -r started; do kill "$started" 2>/dev/null || true; done <"$started_processes"
    chflags -R nouchg "$scratch_root" 2>/dev/null || true
    rm -rf "$scratch_root"
}
# A signal ends the script, which runs the EXIT trap: sh carries on after a
# trap handler that does not exit, and would probe on with its scratch
# folder gone (T21).
trap cleanup EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

failures_file="$scratch_root/failures"
: >"$failures_file"
current_probe=

record_failure() {
    printf '  FAILED %s: %s\n' "$current_probe" "$*" >&2
    printf '%s\n' "$current_probe" >>"$failures_file"
}

expect() {
    expect_description=$1
    shift
    "$@" || record_failure "$expect_description"
}

expect_equal() {
    [ "$2" = "$3" ] || record_failure "$1: expected [$3], found [$2]"
}

snapshot() {
    (cd "$1" && find . -print | LC_ALL=C sort | while IFS= read -r entry; do
        if [ -L "$entry" ]; then
            printf 'link %s -> %s\n' "$entry" "$(readlink "$entry")"
        elif [ -f "$entry" ]; then
            printf 'file %s %s\n' "$entry" "$(shasum -a 256 <"$entry" | cut -d ' ' -f 1)"
        else
            printf 'other %s\n' "$entry"
        fi
    done)
}

tripwire_folder="$scratch_root/tripwire"
mkdir -p "$tripwire_folder"
cat >"$tripwire_folder/launchctl" <<TRIPWIRE
#!/bin/sh
printf '%s\n' "\$*" >>"$scratch_root/tripwire-calls"
exit 99
TRIPWIRE
chmod +x "$tripwire_folder/launchctl"

# A launchctl double that behaves as the fake but fails every bootstrap.
failing_bootstrap="$scratch_root/failing-bootstrap-launchctl"
cat >"$failing_bootstrap" <<FAILING
#!/bin/sh
if [ "\${1:-}" = bootstrap ]; then
    printf '%s\n' "\$*" >>"\$TFII_FAKE_LAUNCHCTL_STATE/calls"
    exit 5
fi
exec sh "$tests_folder/fake-launchctl.sh" "\$@"
FAILING
chmod +x "$failing_bootstrap"

# A fresh home whose name is given; the default holds a space, a quote, a
# dollar sign and parentheses, as a real home folder can.
new_home() {
    home_name=${1:-}
    if [ -z "$home_name" ]; then
        home_name="$current_probe home (it's \$HOME & co)"
    fi
    test_home="$scratch_root/homes/$home_name"
    launchctl_state="$scratch_root/launchctl/$current_probe"
    mkdir -p "$test_home/Library/Application Support/Firefox" "$launchctl_state"
    launchctl_double="$tests_folder/fake-launchctl.sh"
}

in_test_home() {
    (cd "$scratch_root" && env HOME="$test_home" PATH="$tripwire_folder:$PATH" \
        TFII_LAUNCHCTL="$launchctl_double" \
        TFII_FAKE_LAUNCHCTL_STATE="$launchctl_state" "$@")
}

# Standard input is never a terminal, so the installer never asks whether to
# link the command line (T26).
run_install() {
    in_test_home sh "$packaging_folder/install.sh" --from "$release_folder" "$@" </dev/null
}

run_uninstall() {
    in_test_home sh "$packaging_folder/uninstall.sh" "$@" </dev/null
}

loaded_labels() {
    ls "$launchctl_state/loaded" 2>/dev/null | LC_ALL=C sort | tr '\n' ' '
}

expected_loaded_labels() {
    for executable in $launch_agent_executables; do
        identifier_for_executable "$executable"
    done | LC_ALL=C sort | tr '\n' ' '
}

support() {
    printf '%s/Library/Application Support\n' "$test_home"
}

# An app bundle with the given identifier and nothing else.
make_bundle() {
    mkdir -p "$1/Contents"
    plutil -create xml1 "$1/Contents/Info.plist"
    plutil -insert CFBundleIdentifier -string "$2" "$1/Contents/Info.plist"
}

prepare_release() {
    app_icon="$scratch_root/icon/$app_icon_file"
    sh "$packaging_folder/make-app-icon.sh" --iconset-writer "$iconset_writer" \
        --output "$app_icon" >/dev/null || fail "the app icon for the probes could not be made"
    stand_in_panel="$scratch_root/panel"
    mkdir -p "$stand_in_panel"
    if [ -n "${TFII_PROBE_RESOURCE_BUNDLE:-}" ]; then
        ditto "$TFII_PROBE_RESOURCE_BUNDLE" "$stand_in_panel/$panel_resource_bundle"
    else
        mkdir -p "$stand_in_panel/$panel_resource_bundle/Contents/Resources"
        printf 'resource\n' >"$stand_in_panel/$panel_resource_bundle/Contents/Resources/marker.txt"
    fi
    cp /usr/bin/true "$stand_in_panel/$panel_executable"
    release_folder="$scratch_root/release with space"
    sh "$packaging_folder/assemble-release.sh" --identity - \
        --executables "$executables_source" --app-icon "$app_icon" \
        --panel-executable "$stand_in_panel/$panel_executable" \
        --panel-resources "$stand_in_panel/$panel_resource_bundle" \
        --output "$release_folder" >/dev/null ||
        fail "the release for the probes could not be assembled"
}

# Probes

probe_a_home_with_spaces_quotes_and_parentheses_round_trips() {
    new_home
    before=$(snapshot "$test_home")
    run_install >/dev/null
    agent="$test_home/Library/LaunchAgents/$(identifier_for_executable "$daemon_executable").plist"
    expect_equal "the daemon's program" "$(plutil -extract ProgramArguments.0 raw -o - "$agent")" \
        "$(background_program_in "$(support)/tfii/bin" "$daemon_executable")"
    expect_equal "loaded" "$(loaded_labels)" "$(expected_loaded_labels)"
    run_uninstall >/dev/null
    expect_equal "the home folder is as it was" "$(snapshot "$test_home")" "$before"
}

probe_the_release_verifies_deep_and_strict() {
    expect "the panel verifies with --deep --strict" \
        codesign --verify --deep --strict "$release_folder/$panel_bundle_name"
    for executable in $bare_executables; do
        expect "$executable verifies with --strict" codesign --verify --strict "$release_folder/bin/$executable"
    done
    for executable in $launch_agent_executables; do
        expect "$executable.app verifies with --deep --strict" \
            codesign --verify --deep --strict "$(background_bundle_in "$release_folder/bin" "$executable")"
    done
}

# The installer says it checks everything before it changes anything, but
# another app where the panel goes is found only after the LaunchAgents are
# stopped and the executables replaced.
probe_another_app_in_the_panels_place_is_refused_before_any_change() {
    new_home
    make_bundle "$test_home/Applications/$panel_bundle_name" org.example.another
    before=$(snapshot "$test_home")
    if run_install >/dev/null 2>&1; then
        record_failure "install succeeded over another app"
    fi
    expect_equal "nothing changed" "$(snapshot "$test_home")" "$before"
}

probe_a_refused_reinstall_leaves_the_running_agents_running() {
    new_home
    run_install >/dev/null
    rm -rf "$test_home/Applications/$panel_bundle_name"
    make_bundle "$test_home/Applications/$panel_bundle_name" org.example.another
    if run_install >/dev/null 2>&1; then
        record_failure "install succeeded over another app"
    fi
    expect_equal "the agents still loaded" "$(loaded_labels)" "$(expected_loaded_labels)"
}

# A receipt is a plain file in the user's folder; a panel entry naming a
# folder outside the two Applications folders must never be removed.
probe_a_tampered_receipt_cannot_remove_a_folder_outside_the_applications_folders() {
    new_home
    run_install >/dev/null
    victim="$test_home/Documents/keep"
    make_bundle "$victim" "$panel_identifier"
    printf 'mine\n' >"$victim/precious.txt"
    printf 'panel %s\n' "$victim" >>"$(support)/tfii/install-receipt"
    run_uninstall >/dev/null 2>&1 || true
    expect "the folder the receipt named is kept" test -f "$victim/precious.txt"
}

probe_a_tampered_receipt_cannot_remove_an_empty_folder_of_the_users() {
    new_home
    mkdir -p "$test_home/Desktop"
    run_install >/dev/null
    printf 'folder %s\n' "$test_home/Desktop" >>"$(support)/tfii/install-receipt"
    run_uninstall >/dev/null 2>&1 || true
    expect "the user's empty Desktop is kept" test -d "$test_home/Desktop"
}

probe_a_panel_destination_linked_elsewhere_leaves_the_target_alone() {
    new_home
    elsewhere="$scratch_root/elsewhere-$current_probe"
    ditto "$release_folder/$panel_bundle_name" "$elsewhere/$panel_bundle_name"
    printf 'mine\n' >"$elsewhere/$panel_bundle_name/Contents/Resources/precious.txt"
    mkdir -p "$test_home/Applications"
    ln -s "$elsewhere/$panel_bundle_name" "$test_home/Applications/$panel_bundle_name"
    run_install >/dev/null
    expect "the linked bundle is kept" test -f "$elsewhere/$panel_bundle_name/Contents/Resources/precious.txt"
    expect "the panel is a real bundle now" test ! -L "$test_home/Applications/$panel_bundle_name"
    run_uninstall >/dev/null
    expect "the linked bundle is still kept" test -f "$elsewhere/$panel_bundle_name/Contents/Resources/precious.txt"
}

probe_an_applications_folder_that_is_a_link_is_used_and_kept() {
    new_home
    elsewhere="$scratch_root/linked-applications-$current_probe"
    mkdir -p "$elsewhere"
    ln -s "$elsewhere" "$test_home/Applications"
    run_install >/dev/null
    expect "the panel went through the link" test -d "$elsewhere/$panel_bundle_name"
    run_uninstall >/dev/null
    expect "the link is kept" test -L "$test_home/Applications"
    expect "the panel is gone" test ! -e "$elsewhere/$panel_bundle_name"
}

probe_a_failed_bootstrap_leaves_a_state_uninstall_cleans() {
    new_home
    before=$(snapshot "$test_home")
    launchctl_double=$failing_bootstrap
    if run_install >/dev/null 2>&1; then
        record_failure "install succeeded though bootstrap failed"
    fi
    launchctl_double="$tests_folder/fake-launchctl.sh"
    run_uninstall >/dev/null 2>&1 || record_failure "uninstall failed after a failed install"
    expect_equal "the home folder is as it was" "$(snapshot "$test_home")" "$before"
}

probe_a_failed_registration_leaves_a_state_uninstall_cleans() {
    new_home
    # A file where the Firefox manifest's folder goes makes register fail.
    printf 'not a folder\n' >"$(support)/Mozilla"
    before=$(snapshot "$test_home")
    if run_install >/dev/null 2>&1; then
        record_failure "install succeeded though registration failed"
    fi
    run_uninstall >/dev/null 2>&1 || record_failure "uninstall failed after a failed install"
    expect_equal "the home folder is as it was" "$(snapshot "$test_home")" "$before"
    expect_equal "nothing loaded" "$(loaded_labels)" ""
}

probe_an_unremovable_executable_fails_uninstall_and_a_rerun_finishes() {
    new_home
    before=$(snapshot "$test_home")
    run_install >/dev/null
    locked="$(support)/tfii/bin/$command_line_executable"
    chflags uchg "$locked"
    if run_uninstall >/dev/null 2>&1; then
        record_failure "uninstall succeeded with a locked executable"
    fi
    chflags nouchg "$locked"
    run_uninstall >/dev/null 2>&1 || record_failure "the second uninstall failed"
    expect_equal "the home folder is as it was" "$(snapshot "$test_home")" "$before"
}

# The panel is stopped before its bundle is removed. pgrep -x takes its
# pattern as an extended regular expression, so a home whose name holds
# parentheses or brackets must still match the running panel.
probe_a_running_panel_is_stopped_before_removal_whatever_the_home_name() {
    for probed_name in "plain-$current_probe" "paren (x) [y] +z-$current_probe"; do
        new_home "$probed_name"
        run_install >/dev/null
        running="$test_home/Applications/$panel_bundle_name/Contents/MacOS/$panel_executable"
        # A stand in that runs with no arguments until signalled.
        # A copy of a system executable is stopped at launch unless it is
        # signed again.
        cp /usr/bin/yes "$running"
        codesign --force --sign - "$running" 2>/dev/null
        "$running" >/dev/null &
        panel_process=$!
        printf '%s\n' "$panel_process" >>"$started_processes"
        sleep 0.3
        run_uninstall >/dev/null 2>&1 || true
        sleep 0.3
        if kill -0 "$panel_process" 2>/dev/null; then
            record_failure "the panel running from [$probed_name] was not stopped"
            kill "$panel_process" 2>/dev/null || true
        fi
        wait "$panel_process" 2>/dev/null || true
    done
}

probe_a_dry_run_over_an_install_calls_no_changing_launchctl() {
    new_home
    run_install >/dev/null
    before=$(snapshot "$test_home")
    calls_before=$(grep -c -v '^print' "$launchctl_state/calls" || true)
    run_install --dry-run >/dev/null
    run_uninstall --dry-run >/dev/null
    expect_equal "nothing changed" "$(snapshot "$test_home")" "$before"
    expect_equal "no changing launchctl call" "$(grep -c -v '^print' "$launchctl_state/calls" || true)" "$calls_before"
}

probe_a_relative_release_folder_from_elsewhere_installs() {
    new_home
    (cd "$scratch_root" && env HOME="$test_home" PATH="$tripwire_folder:$PATH" \
        TFII_LAUNCHCTL="$launchctl_double" TFII_FAKE_LAUNCHCTL_STATE="$launchctl_state" \
        sh "$packaging_folder/install.sh" --from "./release with space" >/dev/null) ||
        record_failure "install from a relative release folder failed"
    expect_equal "loaded" "$(loaded_labels)" "$(expected_loaded_labels)"
}

# Round 2 probes (test-T10, 14 December 2026): the receipt's allow list, a
# home that is itself a link, the literal pgrep pattern, and reruns after a
# partial failure.

# Starts a stand in that runs with no arguments from the installed panel's
# executable path, as LaunchServices starts the panel.
start_stand_in_panel() {
    running="$test_home/Applications/$panel_bundle_name/Contents/MacOS/$panel_executable"
    cp /usr/bin/yes "$running"
    codesign --force --sign - "$running" 2>/dev/null
    "$running" >/dev/null &
    panel_process=$!
    printf '%s\n' "$panel_process" >>"$started_processes"
    sleep 0.3
}

probe_a_receipt_folder_line_cannot_climb_out_through_dot_dot() {
    new_home
    mkdir -p "$test_home/Desktop"
    outside="$scratch_root/outside-$current_probe"
    mkdir -p "$outside/NativeMessagingHosts"
    run_install >/dev/null
    receipt="$(support)/tfii/install-receipt"
    {
        printf 'folder %s/../../Desktop/NativeMessagingHosts\n' "$(support)"
        printf 'folder %s/../../Desktop\n' "$(support)"
        printf 'folder %s/../../../../outside-%s/NativeMessagingHosts\n' "$(support)" "$current_probe"
    } >>"$receipt"
    expect "the climb out reaches the folder" test -d "$(support)/../../../../outside-$current_probe/NativeMessagingHosts"
    run_uninstall >/dev/null 2>&1 || true
    expect "the user's empty Desktop is kept" test -d "$test_home/Desktop"
    expect "a folder outside the home is kept" test -d "$outside/NativeMessagingHosts"
}

probe_a_receipt_panel_line_cannot_climb_out_through_dot_dot() {
    new_home
    run_install >/dev/null
    victim="$test_home/Documents/$panel_bundle_name"
    make_bundle "$victim" "$panel_identifier"
    printf 'mine\n' >"$victim/precious.txt"
    printf 'panel %s/Applications/../Documents/%s\n' "$test_home" "$panel_bundle_name" \
        >>"$(support)/tfii/install-receipt"
    run_uninstall >/dev/null 2>&1 || true
    expect "the bundle reached through .. is kept" test -f "$victim/precious.txt"
}

probe_a_home_that_is_a_link_round_trips() {
    new_home
    real_home=$test_home
    before=$(snapshot "$real_home")
    ln -s "$real_home" "$scratch_root/homes/link-$current_probe"
    test_home="$scratch_root/homes/link-$current_probe"
    run_install >/dev/null
    expect_equal "loaded" "$(loaded_labels)" "$(expected_loaded_labels)"
    run_uninstall >/dev/null
    expect_equal "the home is as it was" "$(snapshot "$real_home")" "$before"
    expect "the link is kept" test -L "$test_home"
}

probe_a_home_with_a_trailing_slash_round_trips() {
    new_home
    before=$(snapshot "$test_home")
    test_home="$test_home/"
    run_install >/dev/null
    run_uninstall >/dev/null
    expect_equal "the home is as it was" "$(snapshot "$test_home")" "$before"
}

probe_the_literal_pattern_escapes_every_regular_expression_character() {
    tricky='a.b*c^d$e+f?g(h)i{j}k|l[m]n\o'
    expect_equal "it matches itself" \
        "$(printf '%s\n' "$tricky" | grep -E -x -c "$(literal_pattern "$tricky")")" 1
    expect_equal "it matches nothing else" \
        "$(printf '%s\n' 'aXb*c^d$e+f?g(h)i{j}k|l[m]n\o' 'a.bbbc^d$e+f?g(h)i{j}k|l[m]n\o' | grep -E -x -c "$(literal_pattern "$tricky")" || true)" 0
}

probe_a_running_panel_under_every_regular_expression_character_is_stopped() {
    new_home 'a.b*c^d$e+f?g(h)i{j}k|l[m]n\o'
    run_install >/dev/null
    start_stand_in_panel
    run_uninstall >/dev/null 2>&1 || true
    sleep 0.3
    if kill -0 "$panel_process" 2>/dev/null; then
        record_failure "the panel running under the tricky home was not stopped"
        kill "$panel_process" 2>/dev/null || true
    fi
    wait "$panel_process" 2>/dev/null || true
    expect "the panel is gone" test ! -e "$test_home/Applications/$panel_bundle_name"
}

probe_a_look_alike_process_is_never_stopped() {
    new_home 'dot.home'
    run_install >/dev/null
    look_alike_home="$scratch_root/homes/dotXhome"
    mkdir -p "$look_alike_home/Applications/$panel_bundle_name/Contents/MacOS"
    look_alike="$look_alike_home/Applications/$panel_bundle_name/Contents/MacOS/$panel_executable"
    cp /usr/bin/yes "$look_alike"
    codesign --force --sign - "$look_alike" 2>/dev/null
    "$look_alike" >/dev/null &
    look_alike_process=$!
    printf '%s\n' "$look_alike_process" >>"$started_processes"
    sleep 0.3
    run_uninstall >/dev/null 2>&1 || true
    expect "the look alike still runs" kill -0 "$look_alike_process"
    kill "$look_alike_process" 2>/dev/null || true
    wait "$look_alike_process" 2>/dev/null || true
}

probe_a_failed_unregister_fails_and_a_rerun_after_the_fix_finishes() {
    new_home
    before=$(snapshot "$test_home")
    run_install >/dev/null
    hosts="$(support)/Mozilla/NativeMessagingHosts"
    expect "the manifest folder exists" test -d "$hosts"
    chmod 0555 "$hosts"
    if run_uninstall >/dev/null 2>&1; then
        record_failure "uninstall succeeded though unregister failed"
    fi
    expect "the panel is removed on the first run" test ! -e "$test_home/Applications/$panel_bundle_name"
    expect "the daemon is removed on the first run" \
        test ! -e "$(background_bundle_in "$(support)/tfii/bin" "$daemon_executable")"
    expect "the native host is kept to unregister with" test -x "$(support)/tfii/bin/$native_host_executable"
    expect "the receipt is kept" test -f "$(support)/tfii/install-receipt"
    expect_equal "nothing loaded" "$(loaded_labels)" ""
    # Twice while still broken, then fixed.
    if run_uninstall >/dev/null 2>&1; then
        record_failure "the second uninstall succeeded though unregister still fails"
    fi
    chmod 0755 "$hosts"
    run_uninstall >/dev/null 2>&1 || record_failure "the uninstall after the fix failed"
    expect_equal "the home is as it was" "$(snapshot "$test_home")" "$before"
}

probe_a_registration_that_fails_part_way_records_what_it_made() {
    new_home
    # Firefox's manifest folder cannot be made in a Mozilla folder that is
    # read only, so register fails after any folder it made for others.
    mkdir -p "$(support)/Google/Chrome"
    mkdir -m 0555 "$(support)/Mozilla"
    before=$(snapshot "$test_home")
    if run_install >/dev/null 2>&1; then
        record_failure "install succeeded though registration failed"
    fi
    chmod 0755 "$(support)/Mozilla"
    run_uninstall >/dev/null 2>&1 || record_failure "uninstall after the failed install failed"
    expect_equal "the home is as it was" "$(snapshot "$test_home")" "$before"
}

probe_a_plain_file_in_the_panels_place_is_refused_before_any_change() {
    new_home
    mkdir -p "$test_home/Applications"
    printf 'not an app\n' >"$test_home/Applications/$panel_bundle_name"
    before=$(snapshot "$test_home")
    if run_install >/dev/null 2>&1; then
        record_failure "install replaced a plain file"
    fi
    expect_equal "nothing changed" "$(snapshot "$test_home")" "$before"
    expect_equal "nothing loaded" "$(loaded_labels)" ""
}

probe_a_dry_run_uninstall_after_a_failed_unregister_changes_nothing() {
    new_home
    run_install >/dev/null
    hosts="$(support)/Mozilla/NativeMessagingHosts"
    chmod 0555 "$hosts"
    run_uninstall >/dev/null 2>&1 || true
    chmod 0755 "$hosts"
    before=$(snapshot "$test_home")
    run_uninstall --dry-run >/dev/null 2>&1 || true
    expect_equal "nothing changed" "$(snapshot "$test_home")" "$before"
}

# Round 3 probes (test-T10, 14 December 2026): the plain path rule, links
# below and above HOME, and HOME values the scripts must refuse.

probe_receipt_lines_with_a_double_slash_or_trailing_slash_are_ignored() {
    new_home
    mkdir -p "$test_home/Desktop" "$test_home/Music/NativeMessagingHosts"
    run_install >/dev/null
    {
        printf 'folder %s//Desktop\n' "$test_home"
        printf 'folder %s/Desktop/\n' "$test_home"
        printf 'folder %s/../Music/NativeMessagingHosts/\n' "$(support)"
        printf 'folder %s/./Desktop\n' "$test_home"
        printf 'panel %s/Applications//%s\n' "$test_home" "$panel_bundle_name"
    } >>"$(support)/tfii/install-receipt"
    run_uninstall >/dev/null 2>&1 || true
    expect "the empty Desktop is kept" test -d "$test_home/Desktop"
    expect "the empty Music folder is kept" test -d "$test_home/Music/NativeMessagingHosts"
}

probe_a_native_messaging_folder_that_is_a_link_is_left_with_its_target() {
    new_home
    run_install >/dev/null
    hosts="$(support)/Mozilla/NativeMessagingHosts"
    target="$scratch_root/linked-hosts-$current_probe"
    mkdir -p "$target"
    mv "$hosts"/* "$target"/ 2>/dev/null || true
    rmdir "$hosts"
    ln -s "$target" "$hosts"
    mkdir -p "$target/../linked-hosts-$current_probe-sibling"
    run_uninstall >/dev/null 2>&1 || record_failure "uninstall failed"
    expect "the link's target folder is kept" test -d "$target"
    expect "the link is kept" test -L "$hosts"
}

probe_a_folder_line_through_a_link_further_up_is_ignored() {
    new_home
    outside="$scratch_root/outside-$current_probe"
    mkdir -p "$outside/Victim/NativeMessagingHosts"
    run_install >/dev/null
    ln -s "$outside" "$(support)/LinkedVendor"
    {
        printf 'folder %s/LinkedVendor/Victim/NativeMessagingHosts\n' "$(support)"
        printf 'folder %s/LinkedVendor/Victim\n' "$(support)"
    } >>"$(support)/tfii/install-receipt"
    run_uninstall >/dev/null 2>&1 || true
    expect "the folder reached through the link is kept" test -d "$outside/Victim/NativeMessagingHosts"
}

probe_a_home_under_a_linked_parent_round_trips() {
    new_home
    real_home=$test_home
    before=$(snapshot "$real_home")
    ln -s "$scratch_root/homes" "$scratch_root/linked-parent-$current_probe"
    test_home="$scratch_root/linked-parent-$current_probe/$(basename "$real_home")"
    run_install >/dev/null
    run_uninstall >/dev/null
    expect_equal "the home is as it was" "$(snapshot "$real_home")" "$before"
}

probe_a_home_that_is_a_link_cannot_be_used_to_climb_out() {
    new_home
    real_home=$test_home
    outside="$scratch_root/outside-$current_probe"
    mkdir -p "$outside/NativeMessagingHosts"
    ln -s "$real_home" "$scratch_root/homes/link-$current_probe"
    test_home="$scratch_root/homes/link-$current_probe"
    run_install >/dev/null
    printf 'folder %s/../../outside-%s/NativeMessagingHosts\n' "$test_home" "$current_probe" \
        >>"$(support)/tfii/install-receipt"
    run_uninstall >/dev/null 2>&1 || true
    expect "the folder outside is kept" test -d "$outside/NativeMessagingHosts"
}

# A HOME the scripts must refuse, with nothing made anywhere and no
# launchctl call at all.
refuses_home() {
    refused_state="$scratch_root/launchctl/$current_probe-refused"
    mkdir -p "$refused_state"
    for script in install uninstall; do
        if [ "$script" = install ]; then
            extra="--from $release_folder"
        else
            extra=
        fi
        # shellcheck disable=SC2086
        if (cd "$scratch_root/refusal-cwd" && env "$@" PATH="$tripwire_folder:$PATH" \
            TFII_LAUNCHCTL="$tests_folder/fake-launchctl.sh" \
            TFII_FAKE_LAUNCHCTL_STATE="$refused_state" \
            sh "$packaging_folder/$script.sh" --dry-run >/dev/null 2>&1); then
            record_failure "$script accepted $*"
        fi
    done
    expect_equal "no launchctl call" "$(cat "$refused_state/calls" 2>/dev/null || true)" ""
    expect_equal "nothing made in the working folder" "$(ls -A "$scratch_root/refusal-cwd")" ""
}

probe_an_unset_relative_root_or_dotted_home_is_refused() {
    mkdir -p "$scratch_root/refusal-cwd" "$scratch_root/homes/dotted/inner"
    refuses_home -u HOME
    refuses_home HOME=
    refuses_home HOME=relative-home
    refuses_home HOME=/
    refuses_home HOME=//
    refuses_home "HOME=$scratch_root/homes/dotted/inner/.."
    refuses_home "HOME=$scratch_root/homes/dotted/./inner"
    refuses_home "HOME=$scratch_root//homes/dotted"
}

probe_a_home_with_trailing_slashes_writes_plain_receipt_lines() {
    new_home
    before=$(snapshot "$test_home")
    plain_home=$test_home
    test_home="$test_home///"
    run_install >/dev/null
    expect_equal "no receipt line holds a double slash" \
        "$(grep -c '//' "$plain_home/Library/Application Support/tfii/install-receipt" || true)" 0
    expect_equal "the LaunchAgent names a plain path" \
        "$(plutil -extract ProgramArguments.0 raw -o - "$plain_home/Library/LaunchAgents/$(identifier_for_executable "$daemon_executable").plist")" \
        "$(background_program_in "$plain_home/Library/Application Support/tfii/bin" "$daemon_executable")"
    run_uninstall >/dev/null
    expect_equal "the home is as it was" "$(snapshot "$plain_home")" "$before"
}

# Round 4 probe (test-T10, 14 December 2026): assembly removes its output
# folder first, so a folder of the user's that merely holds a bin folder
# must not pass for an earlier assembly.
probe_assembly_never_removes_a_folder_holding_only_a_users_bin() {
    users_folder="$scratch_root/users-folder-$current_probe"
    mkdir -p "$users_folder/bin"
    printf 'mine\n' >"$users_folder/bin/my-own-tool"
    sh "$packaging_folder/assemble-release.sh" --identity - \
        --executables "$executables_source" --app-icon "$app_icon" \
        --panel-executable "$stand_in_panel/$panel_executable" \
        --panel-resources "$stand_in_panel/$panel_resource_bundle" \
        --output "$users_folder" >/dev/null 2>&1 || true
    expect "the user's own tool is kept" test -f "$users_folder/bin/my-own-tool"
}

# Round 5 probes (test-T10, 14 December 2026): the assembly marker.
assemble_into() {
    sh "$packaging_folder/assemble-release.sh" --identity - \
        --executables "$executables_source" --app-icon "$app_icon" \
        --panel-executable "$stand_in_panel/$panel_executable" \
        --panel-resources "$stand_in_panel/$panel_resource_bundle" \
        --output "$1" >/dev/null 2>&1
}

marker_text="tfii macOS release assembly, replaced whole by assemble-release.sh"

# A folder that would pass for an assembly but for one planted entry; the
# planted user file beside it must survive.
expect_assembly_refused_and_kept() {
    if assemble_into "$1"; then
        record_failure "assembly replaced $2"
    fi
    expect "the user's file is kept ($2)" test -f "$1/../keep-$(basename "$1")/mine.txt"
}

new_marked_folder() {
    marked="$scratch_root/marked-$current_probe-$1"
    keep="$scratch_root/keep-marked-$current_probe-$1"
    mkdir -p "$marked/bin" "$keep"
    printf 'mine\n' >"$keep/mine.txt"
    printf '%s\n' "$marker_text" >"$marked/.tfii-assembly"
}

probe_assembly_refuses_links_and_odd_markers() {
    new_marked_folder bin-link
    rmdir "$marked/bin"
    ln -s "$keep" "$marked/bin"
    expect_assembly_refused_and_kept "$marked" "a bin that is a link"

    new_marked_folder app-link
    ln -s "$keep" "$marked/$panel_bundle_name"
    expect_assembly_refused_and_kept "$marked" "a tfii.app that is a link"

    new_marked_folder marker-link
    rm "$marked/.tfii-assembly"
    printf '%s\n' "$marker_text" >"$keep/marker"
    ln -s "$keep/marker" "$marked/.tfii-assembly"
    mv "$keep/marker" "$keep/marker-kept"
    printf '%s\n' "$marker_text" >"$keep/marker"
    expect_assembly_refused_and_kept "$marked" "a marker that is a link"

    new_marked_folder marker-folder
    rm "$marked/.tfii-assembly"
    mkdir "$marked/.tfii-assembly"
    expect_assembly_refused_and_kept "$marked" "a marker that is a folder"

    new_marked_folder marker-text
    printf 'something else\n' >"$marked/.tfii-assembly"
    expect_assembly_refused_and_kept "$marked" "a marker with other text"

    new_marked_folder link-in-bin
    ln -s "$keep/mine.txt" "$marked/bin/my-tool"
    expect_assembly_refused_and_kept "$marked" "a link of the user's in bin"

    new_marked_folder newline-name
    : >"$marked/bin/tfiid
my-tool"
    : >"$marked/my
bin"
    expect_assembly_refused_and_kept "$marked" "names holding a line break"

    new_marked_folder hidden
    : >"$marked/.hidden-of-mine"
    expect_assembly_refused_and_kept "$marked" "a hidden file"
}

probe_assembly_replaces_its_own_earlier_assembly_and_an_empty_folder() {
    own="$scratch_root/own-$current_probe"
    assemble_into "$own" || record_failure "the first assembly failed"
    assemble_into "$own" || record_failure "assembling over its own earlier assembly failed"
    expect "the marker is there" test -f "$own/.tfii-assembly"
    empty="$scratch_root/empty-$current_probe"
    mkdir -p "$empty"
    assemble_into "$empty" || record_failure "assembling into an empty folder failed"
}

probe_the_real_launchctl_was_never_run() {
    expect "no call reached the tripwire" test ! -e "$scratch_root/tripwire-calls"
}

[ -x "$iconset_writer" ] ||
    fail "$iconset_writer is missing: build it with cargo build -p tfii-tray-icon --example app_iconset"
for executable in $command_line_executables; do
    [ -x "$executables_source/$executable" ] ||
        fail "$executables_source/$executable is missing: build the workspace first"
done
prepare_release

passes=0
failed=0
for probe_name in $(sed -n 's/^\(probe_[a-z0-9_]*\)() {$/\1/p' "$0"); do
    current_probe=$probe_name
    if ! ("$probe_name"); then
        record_failure "it stopped early on a failing step"
    fi
    if grep -F -x -q "$probe_name" "$failures_file"; then
        failed=$((failed + 1))
    else
        passes=$((passes + 1))
        printf '  ok %s\n' "$probe_name"
    fi
done
printf '%s: %s passed, %s failed\n' "$script_name" "$passes" "$failed"
[ "$failed" -eq 0 ]
