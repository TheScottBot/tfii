#!/bin/sh
# The tests of the macOS packaging scripts (WE10). Every install and
# uninstall here goes into a temporary home folder, with launchctl replaced
# by fake-launchctl.sh and a tripwire in its place on PATH, so nothing is
# installed on this Mac, no launchd job is loaded, and no privacy setting is
# touched. Signing is ad hoc, since the certificate is only on the author's
# Mac. POSIX sh, from the root of the tree, after the four executables and
# the app icon's iconset writer are built (the checks stage
# `macos-packaging` builds them first):
#
#     sh packaging/macos/tests/test-packaging.sh
#
# TFII_PACKAGING_TEST_EXECUTABLES names the folder holding tfiid, tfii,
# tfii-provider-macos-windows and tfii-browser-native-host; it defaults to
# the debug build under CARGO_TARGET_DIR, or target.
# TFII_PACKAGING_TEST_ICONSET_WRITER names the iconset writer, the example
# `app_iconset` of tfii-tray-icon; it defaults to the debug build's.

set -eu

# git runs its hooks with SIGPIPE ignored, and the pre-push hook runs this
# suite, so it is ignored here too: a writer whose reader has gone then sees
# a write error instead of ending, which once made a loop never finish.
trap '' PIPE

tests_folder=$(cd "$(dirname "$0")" && pwd)
packaging_folder=$(cd "$tests_folder/.." && pwd)
repository_root=$(cd "$packaging_folder/../.." && pwd)
executables_source=${TFII_PACKAGING_TEST_EXECUTABLES:-${CARGO_TARGET_DIR:-$repository_root/target}/debug}
case $executables_source in
    /*) ;;
    *) executables_source="$repository_root/$executables_source" ;;
esac
iconset_writer=${TFII_PACKAGING_TEST_ICONSET_WRITER:-$executables_source/examples/app_iconset}

script_name=test-packaging
dry_run=no
. "$packaging_folder/packaging-library.sh"
panel_identifier=$(plutil -extract CFBundleIdentifier raw -o - \
    "$repository_root/products/tfii-panel/AppBundle/Info.plist")

scratch_root=$(mktemp -d "${TMPDIR:-/tmp}/tfii-packaging-tests.XXXXXX")
scratch_root=$(cd "$scratch_root" && pwd -P)
# A test may lock a folder against change; the lock is lifted before the
# scratch folder is removed. A signal ends the script, which runs the EXIT
# trap: sh carries on after a trap handler that does not exit (T21).
trap 'chflags -R nouchg "$scratch_root" 2>/dev/null; rm -rf "$scratch_root"' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

current_test=
# Each test runs in a subshell, so a step that stops it early fails that
# test alone; its failures reach the summary through this file.
failures_file="$scratch_root/failures"
: >"$failures_file"

record_failure() {
    printf '  FAILED %s: %s\n' "$current_test" "$*" >&2
    printf '%s\n' "$current_test" >>"$failures_file"
}

check() {
    check_description=$1
    shift
    if ! "$@"; then
        record_failure "$check_description"
    fi
}

check_equal() {
    if [ "$2" != "$3" ]; then
        record_failure "$1: expected [$3], found [$2]"
    fi
}

check_contains() {
    case $2 in
        *"$3"*) ;;
        *) record_failure "$1: [$3] not in the output" ;;
    esac
}

check_not_contains() {
    case $2 in
        *"$3"*) record_failure "$1: [$3] found in the output" ;;
        *) ;;
    esac
}

# Where an executable is in a release's or an install's bin folder: a bare
# file, or the executable inside its own app bundle for those a LaunchAgent
# runs; and the path its signature and identifier are read from.
program_in() {
    if list_holds_line "$2" "$(printf '%s\n' $launch_agent_executables)"; then
        printf '%s/%s.app/Contents/MacOS/%s\n' "$1" "$2" "$2"
    else
        printf '%s/%s\n' "$1" "$2"
    fi
}

signed_artefact_in() {
    if list_holds_line "$2" "$(printf '%s\n' $launch_agent_executables)"; then
        printf '%s/%s.app\n' "$1" "$2"
    else
        printf '%s/%s\n' "$1" "$2"
    fi
}

# Every path under a folder with its kind, and each file's digest, so two
# snapshots are equal only if nothing was added, removed or changed.
snapshot() {
    (cd "$1" && find . -print | LC_ALL=C sort | while IFS= read -r entry; do
        if [ -L "$entry" ]; then
            printf 'link %s\n' "$entry"
        elif [ -f "$entry" ]; then
            printf 'file %s %s\n' "$entry" "$(shasum -a 256 <"$entry" | cut -d ' ' -f 1)"
        elif [ -d "$entry" ]; then
            printf 'folder %s\n' "$entry"
        else
            printf 'other %s\n' "$entry"
        fi
    done)
}

# The real launchctl must never run. Its place on PATH is taken by a
# tripwire that records the call and fails.
tripwire_folder="$scratch_root/tripwire"
mkdir -p "$tripwire_folder"
cat >"$tripwire_folder/launchctl" <<TRIPWIRE
#!/bin/sh
printf '%s\n' "\$*" >>"$scratch_root/tripwire-calls"
exit 99
TRIPWIRE
chmod +x "$tripwire_folder/launchctl"

# A fresh home for the running test, with only a Firefox profile folder, so
# the native host's registration has one browser to write a manifest for.
new_home() {
    test_home="$scratch_root/homes/$current_test"
    launchctl_state="$scratch_root/launchctl/$current_test"
    mkdir -p "$test_home/Library/Application Support/Firefox" "$launchctl_state"
}

# Run from inside the scratch folder, so a script that wrongly took a
# relative path writes there and never into the repository.
in_test_home() {
    (cd "$scratch_root" && env HOME="$test_home" PATH="$tripwire_folder:$PATH" \
        TFII_LAUNCHCTL="$tests_folder/fake-launchctl.sh" \
        TFII_FAKE_LAUNCHCTL_STATE="$launchctl_state" "$@")
}

# Standard input is never the terminal the suite was started from, so the
# installer never stops to ask whether to link the command line (T26).
run_install() {
    in_test_home sh "$packaging_folder/install.sh" --from "$release_folder" "$@" </dev/null
}

run_uninstall() {
    in_test_home sh "$packaging_folder/uninstall.sh" "$@" </dev/null
}

# The command line's link (T26) and the installed executable it points to.
command_link() {
    printf '%s\n' "$test_home/.local/bin/$command_line_executable"
}

installed_command_line() {
    printf '%s\n' "$test_home/Library/Application Support/tfii/bin/$command_line_executable"
}

# Runs COMMAND at a terminal of its own, through expect(1), which ships with
# macOS, and types ANSWER and Return once: when a [y/N] question appears, or
# when the command has written nothing for ten seconds (so a question whose
# output goes elsewhere is answered too). Everything the terminal shows is
# in TRANSCRIPT. Gives the command's exit status.
answer_at_a_terminal_program='
set timeout 10
spawn -noecho {*}$argv
set answered 0
set quiet_rounds 0
expect {
    -re {\[y/N\] $} {
        if {!$answered} { send -- "$env(TFII_TEST_ANSWER)\r"; set answered 1 }
        exp_continue
    }
    timeout {
        incr quiet_rounds
        if {$quiet_rounds > 30} { exit 124 }
        if {!$answered} { send -- "$env(TFII_TEST_ANSWER)\r"; set answered 1 }
        exp_continue
    }
    eof
}
exit [lindex [wait] 3]
'

run_at_a_terminal() {
    (
        TFII_TEST_ANSWER=$1
        TFII_TEST_TRANSCRIPT=$2
        export TFII_TEST_ANSWER TFII_TEST_TRANSCRIPT
        shift 2
        printf '%s' "$answer_at_a_terminal_program" >"$scratch_root/answer-at-a-terminal.exp"
        in_test_home expect -f "$scratch_root/answer-at-a-terminal.exp" "$@" \
            </dev/null >"$TFII_TEST_TRANSCRIPT"
    )
}

# Runs the installer at a terminal and gives ANSWER to its question. Its
# output is in $terminal_transcript.
run_install_at_a_terminal() {
    terminal_answer=$1
    shift
    terminal_transcript="$scratch_root/transcript-$current_test"
    run_at_a_terminal "$terminal_answer" "$terminal_transcript" \
        sh "$packaging_folder/install.sh" --from "$release_folder" "$@"
}

loaded_labels() {
    ls "$launchctl_state/loaded" 2>/dev/null | LC_ALL=C sort | tr '\n' ' '
}

expected_loaded_labels() {
    for executable in $launch_agent_executables; do
        identifier_for_executable "$executable"
    done | LC_ALL=C sort | tr '\n' ' '
}

launchctl_calls() {
    cat "$launchctl_state/calls" 2>/dev/null || true
}

firefox_manifest() {
    printf '%s\n' "$test_home/Library/Application Support/Mozilla/NativeMessagingHosts/io.github.thescottbot.tfii_browser_bridge.json"
}

# Builds the app icon, the stand in panel and the release every install
# test shares.
prepare_release() {
    app_icon="$scratch_root/icon/$app_icon_file"
    sh "$packaging_folder/make-app-icon.sh" --iconset-writer "$iconset_writer" \
        --output "$app_icon" >/dev/null || fail "the app icon for the tests could not be made"
    stand_in_panel="$scratch_root/panel"
    mkdir -p "$stand_in_panel/$panel_resource_bundle/Contents/Resources"
    printf 'resource\n' >"$stand_in_panel/$panel_resource_bundle/Contents/Resources/marker.txt"
    # Built here, since the system's own programs are for several
    # architectures, which a release never is.
    printf 'int main(void) { return 0; }\n' |
        cc -x c -o "$stand_in_panel/$panel_executable" - ||
        fail "the stand in panel could not be built"
    # As a debug build of the panel is, signed so that a debugger may attach.
    entitlements="$scratch_root/debugged.plist"
    plutil -create xml1 "$entitlements"
    plutil -insert 'com\.apple\.security\.get-task-allow' -bool true "$entitlements"
    codesign --force --entitlements "$entitlements" --sign - \
        "$stand_in_panel/$panel_executable" 2>/dev/null
    release_folder="$scratch_root/release"
    assemble_into "$release_folder" >/dev/null ||
        fail "the release for the tests could not be assembled"
    # Assembling again over an earlier assembly replaces it.
    assemble_into "$release_folder" >/dev/null ||
        fail "the release could not be assembled over the earlier one"
}

assemble_into() {
    sh "$packaging_folder/assemble-release.sh" --identity - \
        --executables "$executables_source" --app-icon "$app_icon" \
        --panel-executable "$stand_in_panel/$panel_executable" \
        --panel-resources "$stand_in_panel/$panel_resource_bundle" \
        --output "$1"
}

# Tests

test_assembly_signs_every_executable_with_its_own_identifier() {
    for executable in $command_line_executables; do
        signed_path=$(signed_artefact_in "$release_folder/bin" "$executable")
        check "$executable verifies" codesign --verify --strict "$signed_path"
        check_equal "$executable identifier" "$(signed_identifier "$signed_path")" \
            "$(identifier_for_executable "$executable")"
    done
    check "the panel bundle verifies" codesign --verify --strict "$release_folder/$panel_bundle_name"
    check_equal "panel identifier" "$(signed_identifier "$release_folder/$panel_bundle_name")" \
        "$panel_identifier"
}

test_assembly_signs_everything_with_the_hardened_runtime() {
    for executable in $command_line_executables; do
        signed_path=$(signed_artefact_in "$release_folder/bin" "$executable")
        check "$executable has the hardened runtime" has_hardened_runtime "$signed_path"
        check_equal "$executable entitlements" "$(signed_entitlements "$signed_path")" ""
    done
    check "the panel has the hardened runtime" \
        has_hardened_runtime "$release_folder/$panel_bundle_name"
    check_equal "panel entitlements" "$(signed_entitlements "$release_folder/$panel_bundle_name")" ""
}

# What the hardened runtime is for: a library named in the environment is
# loaded into the build's own client, and not into the release's. Both are
# started from this shell itself, since a system program between them, such
# as env, would drop the variable. macOS enforces it only while System
# Integrity Protection is on, which it is not on every machine that runs the
# tests: with it off, only the signature itself can be checked, as above.
test_a_released_executable_loads_no_library_named_in_its_environment() {
    new_home
    inserted_library="$scratch_root/inserted.dylib"
    cat >"$scratch_root/inserted.c" <<'INSERTED'
#include <fcntl.h>
#include <stdlib.h>
__attribute__((constructor)) static void mark_loaded(void) {
    const char *path = getenv("TFII_TEST_LOADED_MARKER");
    if (path) open(path, O_CREAT | O_WRONLY, 0600);
}
INSERTED
    cc -dynamiclib -o "$inserted_library" "$scratch_root/inserted.c" ||
        fail "the library for the test could not be built"
    HOME="$test_home" DYLD_INSERT_LIBRARIES="$inserted_library" \
        TFII_TEST_LOADED_MARKER="$scratch_root/loaded-by-build" \
        "$executables_source/$command_line_executable" --help >/dev/null
    check "the build's own client loads it" test -e "$scratch_root/loaded-by-build"
    HOME="$test_home" DYLD_INSERT_LIBRARIES="$inserted_library" \
        TFII_TEST_LOADED_MARKER="$scratch_root/loaded-by-release" \
        "$release_folder/bin/$command_line_executable" --help >/dev/null
    integrity_protection=$(csrutil status)
    case "$integrity_protection" in
        *"status: disabled"*)
            printf '  note: %s Not checked: that the released client does not load it\n' \
                "$integrity_protection"
            ;;
        *)
            check "the released client does not ($integrity_protection)" \
                test ! -e "$scratch_root/loaded-by-release"
            ;;
    esac
}

test_assembly_wraps_each_background_executable_in_an_app_bundle() {
    for executable in $launch_agent_executables; do
        bundle="$release_folder/bin/$executable.app"
        information_list="$bundle/Contents/Info.plist"
        check "$executable has no bare copy" test ! -e "$release_folder/bin/$executable"
        check "$executable is in its bundle" test -x "$bundle/Contents/MacOS/$executable"
        check "$executable's bundle lints" plutil -lint -s "$information_list"
        check_equal "$executable bundle identifier" \
            "$(plutil -extract CFBundleIdentifier raw -o - "$information_list")" \
            "$(identifier_for_executable "$executable")"
        check_equal "$executable bundle name" \
            "$(plutil -extract CFBundleName raw -o - "$information_list")" "$executable"
        check_equal "$executable bundle executable" \
            "$(plutil -extract CFBundleExecutable raw -o - "$information_list")" "$executable"
        check_equal "$executable bundle type" \
            "$(plutil -extract CFBundlePackageType raw -o - "$information_list")" APPL
        check_equal "$executable runs in the background only" \
            "$(plutil -extract LSBackgroundOnly raw -o - "$information_list")" true
        check_equal "$executable icon file" \
            "$(plutil -extract CFBundleIconFile raw -o - "$information_list")" "$app_icon_name"
        check "$executable's bundle holds the app icon" \
            cmp -s "$app_icon" "$bundle/Contents/Resources/$app_icon_file"
        check "$executable's bundle verifies deep and strict" \
            codesign --verify --deep --strict "$bundle"
    done
}

test_assembly_gives_the_panel_the_app_icon() {
    information_list="$release_folder/$panel_bundle_name/Contents/Info.plist"
    check_equal "the panel's icon file" \
        "$(plutil -extract CFBundleIconFile raw -o - "$information_list")" "$app_icon_name"
    check "the panel holds the app icon" \
        cmp -s "$app_icon" "$release_folder/$panel_bundle_name/Contents/Resources/$app_icon_file"
}

# iconutil names each image by its size in points and its scale; the
# renderer stops at 256 pixels, so 256 at 2x and both 512s are left out.
test_the_app_icon_holds_every_size_the_renderer_draws() {
    extracted="$scratch_root/extracted-$current_test.iconset"
    check "the icon is an icns file" iconutil -c iconset -o "$extracted" "$app_icon"
    check_equal "the images in the icon" "$(ls "$extracted" | LC_ALL=C sort | tr '\n' ' ')" \
        "icon_128x128.png icon_128x128@2x.png icon_16x16.png icon_16x16@2x.png icon_256x256.png icon_32x32.png icon_32x32@2x.png "
    for image_and_pixels in 16x16:16 16x16@2x:32 32x32:32 32x32@2x:64 128x128:128 \
        128x128@2x:256 256x256:256; do
        image="$extracted/icon_${image_and_pixels%%:*}.png"
        check_equal "the width of $image" \
            "$(sips -g pixelWidth "$image" 2>/dev/null | sed -n 's/^ *pixelWidth: //p')" \
            "${image_and_pixels#*:}"
    done
}

test_assembly_refuses_an_app_icon_that_is_not_an_icns_file() {
    not_an_icon="$scratch_root/not-an-icon-$current_test.icns"
    printf 'not an icon\n' >"$not_an_icon"
    if sh "$packaging_folder/assemble-release.sh" --identity - \
        --executables "$executables_source" --app-icon "$not_an_icon" \
        --panel-executable "$stand_in_panel/$panel_executable" \
        --panel-resources "$stand_in_panel/$panel_resource_bundle" \
        --output "$scratch_root/never-written-$current_test" >/dev/null 2>&1; then
        record_failure "assembly accepted a file that is not an icns file"
    fi
    check "nothing written" test ! -e "$scratch_root/never-written-$current_test"
}

test_wd12_identifiers_are_the_ones_the_specification_names() {
    check_equal "daemon" "$(identifier_for_executable tfiid)" io.github.thescottbot.tfiid
    check_equal "provider" "$(identifier_for_executable tfii-provider-macos-windows)" \
        io.github.thescottbot.tfii-provider-macos-windows
    check_equal "native host" "$(identifier_for_executable tfii-browser-native-host)" \
        io.github.thescottbot.tfii-browser-native-host
    check_equal "panel" "$panel_identifier" io.github.thescottbot.tfii-panel
}

test_assembly_puts_the_resource_bundle_in_contents_resources() {
    assembled="$release_folder/$panel_bundle_name/Contents"
    check "the resource bundle is in Contents/Resources" \
        test -f "$assembled/Resources/$panel_resource_bundle/Contents/Resources/marker.txt"
    check "the executable is in Contents/MacOS" test -x "$assembled/MacOS/$panel_executable"
    check "the information property list is valid" plutil -lint -s "$assembled/Info.plist"
}

test_assembly_signs_with_the_wd12_identity_by_default() {
    dry_output=$(sh "$packaging_folder/assemble-release.sh" --dry-run \
        --executables "$executables_source" --app-icon "$app_icon" \
        --panel-executable "$stand_in_panel/$panel_executable" \
        --panel-resources "$stand_in_panel/$panel_resource_bundle" \
        --output "$scratch_root/never-written")
    check_contains "default identity" "$dry_output" "with 'The Front Buttons Signing'"
    check "a dry run writes nothing" test ! -e "$scratch_root/never-written"
}

test_assembly_fails_on_a_missing_executable_and_writes_nothing() {
    planted="$scratch_root/planted-executables"
    mkdir -p "$planted"
    for executable in $command_line_executables; do
        cp "$executables_source/$executable" "$planted/$executable"
    done
    rm "$planted/$provider_executable"
    if sh "$packaging_folder/assemble-release.sh" --identity - --executables "$planted" \
        --app-icon "$app_icon" --panel-executable "$stand_in_panel/$panel_executable" \
        --panel-resources "$stand_in_panel/$panel_resource_bundle" \
        --output "$scratch_root/planted-output" 2>/dev/null; then
        record_failure "assembly succeeded without the provider"
    fi
    check "nothing written" test ! -e "$scratch_root/planted-output"
}

test_assembly_refuses_an_output_folder_that_is_not_an_earlier_assembly() {
    users_folder="$scratch_root/users-folder-$current_test"
    mkdir -p "$users_folder"
    printf 'mine\n' >"$users_folder/precious.txt"
    if assemble_into "$users_folder" >/dev/null 2>&1; then
        record_failure "assembly succeeded into a folder of the user's"
    fi
    check "the user's file is kept" test -f "$users_folder/precious.txt"
}

test_assembly_refuses_a_folder_like_an_assembly_without_its_marker() {
    users_folder="$scratch_root/users-folder-$current_test"
    mkdir -p "$users_folder/bin" "$users_folder/$panel_bundle_name"
    cp "$executables_source/$daemon_executable" "$users_folder/bin/$daemon_executable"
    if assemble_into "$users_folder" >/dev/null 2>&1; then
        record_failure "assembly succeeded into an unmarked folder"
    fi
    check "the unmarked folder's bin is kept" test -f "$users_folder/bin/$daemon_executable"
}

test_assembly_refuses_a_marked_assembly_holding_a_foreign_file() {
    marked_folder="$scratch_root/marked-$current_test"
    assemble_into "$marked_folder" >/dev/null || record_failure "the first assembly failed"
    check "the assembly is marked" test -f "$marked_folder/.tfii-assembly"
    printf 'mine\n' >"$marked_folder/bin/my own tool"
    if assemble_into "$marked_folder" >/dev/null 2>&1; then
        record_failure "assembly replaced a marked folder holding a foreign file"
    fi
    check "the foreign file is kept" test -f "$marked_folder/bin/my own tool"
}

test_install_places_everything_and_loads_every_launch_agent() {
    new_home
    install_output=$(run_install)
    installed_bin="$test_home/Library/Application Support/tfii/bin"
    for executable in $command_line_executables; do
        check "$executable installed" test -x "$(program_in "$installed_bin" "$executable")"
        check_equal "$executable keeps its identifier" \
            "$(signed_identifier "$(signed_artefact_in "$installed_bin" "$executable")")" \
            "$(identifier_for_executable "$executable")"
    done
    check_equal "the bin folder holds the bare executables and the bundles" \
        "$(ls "$installed_bin" | LC_ALL=C sort | tr '\n' ' ')" \
        "tfii tfii-browser-native-host tfii-provider-macos-windows.app tfiid.app "
    for executable in $launch_agent_executables; do
        check "$executable's installed bundle verifies" \
            codesign --verify --deep --strict "$installed_bin/$executable.app"
    done
    check "the panel is in the user's Applications folder" \
        test -x "$test_home/Applications/$panel_bundle_name/Contents/MacOS/$panel_executable"
    check "the panel still verifies" codesign --verify --strict "$test_home/Applications/$panel_bundle_name"
    check_equal "loaded LaunchAgents" "$(loaded_labels)" "$(expected_loaded_labels)"
    check "the Firefox manifest is written" test -f "$(firefox_manifest)"
    check_equal "the manifest names the installed host" \
        "$(plutil -extract path raw -o - "$(firefox_manifest)" 2>/dev/null)" \
        "$test_home/Library/Application Support/tfii/bin/$native_host_executable"
    check_contains "the next steps name Accessibility" "$install_output" "Accessibility"
    check_contains "the next steps name the provider's bundle for its grant" "$install_output" \
        "bin/$provider_executable.app"
}

test_every_launch_agent_is_a_valid_property_list_in_the_user_domain() {
    new_home
    run_install >/dev/null
    for executable in $launch_agent_executables; do
        label=$(identifier_for_executable "$executable")
        agent="$test_home/Library/LaunchAgents/$label.plist"
        check "$label lints" plutil -lint -s "$agent"
        check_equal "$label label" "$(plutil -extract Label raw -o - "$agent")" "$label"
        check_equal "$label program, inside its bundle" \
            "$(plutil -extract ProgramArguments.0 raw -o - "$agent")" \
            "$test_home/Library/Application Support/tfii/bin/$executable.app/Contents/MacOS/$executable"
        check_equal "$label one argument" "$(plutil -extract ProgramArguments raw -o - "$agent")" 1
        check_equal "$label starts at login" "$(plutil -extract RunAtLoad raw -o - "$agent")" true
        check_equal "$label kept alive" "$(plutil -extract KeepAlive raw -o - "$agent")" true
        check_equal "$label log" "$(plutil -extract StandardErrorPath raw -o - "$agent")" \
            "$test_home/Library/Logs/tfii/$executable.log"
        check_contains "$label bootstrapped in the user's domain" "$(launchctl_calls)" \
            "bootstrap gui/$(id -u) $agent"
    done
    check_not_contains "the native host has no LaunchAgent" \
        "$(ls "$test_home/Library/LaunchAgents")" "$native_host_executable"
}

test_install_twice_leaves_the_same_result() {
    new_home
    run_install >/dev/null
    first_snapshot=$(snapshot "$test_home")
    run_install >/dev/null
    check_equal "the second install changes nothing" "$(snapshot "$test_home")" "$first_snapshot"
    check_equal "loaded LaunchAgents" "$(loaded_labels)" "$(expected_loaded_labels)"
    check_contains "the running agent is stopped first" "$(launchctl_calls)" \
        "bootout gui/$(id -u)/$(identifier_for_executable "$daemon_executable")"
}

test_a_dry_run_install_prints_every_action_and_changes_nothing() {
    new_home
    before=$(snapshot "$test_home")
    dry_output=$(run_install --dry-run)
    check_equal "nothing changed" "$(snapshot "$test_home")" "$before"
    check_not_contains "no bootstrap" "$(launchctl_calls)" bootstrap
    check_not_contains "no bootout" "$(launchctl_calls)" bootout
    for executable in $native_host_executable $command_line_executable; do
        check_contains "copy of $executable" "$dry_output" "would install $executable in"
    done
    for executable in $launch_agent_executables; do
        check_contains "copy of $executable's bundle" "$dry_output" "would install $executable.app in"
    done
    for executable in $launch_agent_executables; do
        check_contains "agent for $executable" "$dry_output" \
            "would load the LaunchAgent $(identifier_for_executable "$executable")"
    done
    check_contains "panel" "$dry_output" "would place $panel_bundle_name in $test_home/Applications"
    check_contains "registration" "$dry_output" "would register the browser native messaging manifests"
}

test_install_refuses_a_panel_outside_an_applications_folder() {
    new_home
    before=$(snapshot "$test_home")
    for refused_folder in "$test_home/Desktop" "$test_home/Applications/Nested" \
        "$scratch_root/Applications" "Applications"; do
        if run_install --applications-folder "$refused_folder" >/dev/null 2>&1; then
            record_failure "the panel was placed in $refused_folder"
        fi
    done
    check_equal "nothing changed" "$(snapshot "$test_home")" "$before"
    check_equal "nothing loaded" "$(loaded_labels)" ""
    check "nothing placed in a relative Applications folder" test ! -e "$scratch_root/Applications/$panel_bundle_name"
}

test_install_fails_on_a_missing_release_and_changes_nothing() {
    new_home
    before=$(snapshot "$test_home")
    if in_test_home sh "$packaging_folder/install.sh" --from "$scratch_root/no-such-release" \
        >/dev/null 2>&1; then
        record_failure "install succeeded from a missing release"
    fi
    check_equal "nothing changed" "$(snapshot "$test_home")" "$before"
}

test_install_refuses_an_executable_signed_with_another_identifier() {
    new_home
    planted_release="$scratch_root/planted-release"
    rm -rf "$planted_release"
    ditto "$release_folder" "$planted_release"
    codesign --force --options runtime --sign - --identifier io.github.thescottbot.not-tfiid \
        "$planted_release/bin/$daemon_executable.app" 2>/dev/null
    before=$(snapshot "$test_home")
    if in_test_home sh "$packaging_folder/install.sh" --from "$planted_release" >/dev/null 2>&1; then
        record_failure "install accepted a daemon signed as another identifier"
    fi
    check_equal "nothing changed" "$(snapshot "$test_home")" "$before"
}

# A release from before the hardened runtime, or one signed with an
# entitlement, is refused, whichever artefact it is.
test_install_refuses_a_release_without_the_hardened_runtime() {
    new_home
    before=$(snapshot "$test_home")
    for planted in "bin/$command_line_executable" "bin/$native_host_executable" \
        "bin/$daemon_executable.app" "bin/$provider_executable.app" "$panel_bundle_name"; do
        for fault in plain entitled; do
            planted_release="$scratch_root/planted-release-$current_test"
            rm -rf "$planted_release"
            ditto "$release_folder" "$planted_release"
            planted_identifier=$(signed_identifier "$planted_release/$planted")
            if [ "$fault" = plain ]; then
                codesign --force --sign - --identifier "$planted_identifier" \
                    "$planted_release/$planted" 2>/dev/null
                expected_reason="without the hardened runtime"
            else
                codesign --force --options runtime --entitlements "$entitlements" --sign - \
                    --identifier "$planted_identifier" "$planted_release/$planted" 2>/dev/null
                expected_reason="with entitlements"
            fi
            if refusal=$(in_test_home sh "$packaging_folder/install.sh" \
                --from "$planted_release" 2>&1); then
                record_failure "install accepted $planted, $fault"
            fi
            check_contains "the refusal of $planted, $fault" "$refusal" "$expected_reason"
        done
    done
    check_equal "nothing changed" "$(snapshot "$test_home")" "$before"
}

# The LaunchAgent runs the program by its own name, so one hidden behind
# another that the bundle names is refused.
test_install_refuses_a_bundle_holding_another_program() {
    new_home
    planted_release="$scratch_root/planted-release-$current_test"
    rm -rf "$planted_release"
    ditto "$release_folder" "$planted_release"
    planted_bundle="$planted_release/bin/$provider_executable.app"
    cp "$stand_in_panel/$panel_executable" "$planted_bundle/Contents/MacOS/decoy"
    plutil -replace CFBundleExecutable -string decoy "$planted_bundle/Contents/Info.plist"
    codesign --force --sign - "$planted_bundle/Contents/MacOS/$provider_executable" 2>/dev/null
    codesign --force --options runtime --sign - \
        --identifier "$(identifier_for_executable "$provider_executable")" "$planted_bundle" 2>/dev/null
    before=$(snapshot "$test_home")
    if refusal=$(in_test_home sh "$packaging_folder/install.sh" --from "$planted_release" 2>&1); then
        record_failure "install accepted a bundle holding another program"
    fi
    check_contains "the refusal" "$refusal" "holds a program other than the one it names"
    check_equal "nothing changed" "$(snapshot "$test_home")" "$before"
}

# What codesign prints of a signature is read line by line, and an
# identifier may hold a line break.
test_a_forged_signature_line_is_not_taken_for_the_hardened_runtime() {
    forged="$scratch_root/forged"
    cp "$stand_in_panel/$panel_executable" "$forged"
    codesign --force --sign - --identifier "io.github.thescottbot.tfii
CodeDirectory v=1 flags=0x1(runtime)" "$forged" 2>/dev/null
    if has_hardened_runtime "$forged"; then
        record_failure "a forged line passed for the hardened runtime"
    fi
}

test_an_executable_of_several_architectures_is_refused() {
    universal="$scratch_root/universal"
    cp /usr/bin/true "$universal"
    codesign --force --options runtime --sign - "$universal" 2>/dev/null
    check_contains "the system's own is universal" "$(signature_description "$universal")" "universal"
    if has_hardened_runtime "$universal"; then
        record_failure "an executable of several architectures passed"
    fi
}

# codesign stands in for one that signs badly: the assembly must notice.
test_assembly_refuses_what_was_signed_without_the_hardened_runtime() {
    careless="$scratch_root/careless"
    mkdir -p "$careless"
    cat >"$careless/codesign" <<'CARELESS'
#!/bin/sh
for argument in "$@"; do
    shift
    case $argument in
        --options | runtime) ;;
        *) set -- "$@" "$argument" ;;
    esac
done
exec /usr/bin/codesign "$@"
CARELESS
    chmod +x "$careless/codesign"
    if refusal=$(PATH="$careless:$PATH" assemble_into "$scratch_root/careless-release" 2>&1); then
        record_failure "the assembly accepted executables without the hardened runtime"
    fi
    check_contains "the refusal" "$refusal" "without the hardened runtime"
}

# A release assembled before the background executables had bundles holds
# them bare; installing from it would leave the LaunchAgents nothing to run.
test_install_refuses_a_release_of_the_former_layout() {
    new_home
    former_release="$scratch_root/former-release"
    rm -rf "$former_release"
    ditto "$release_folder" "$former_release"
    rm -rf "$former_release/bin/$provider_executable.app"
    cp "$executables_source/$provider_executable" "$former_release/bin/$provider_executable"
    codesign --force --options runtime --sign - --identifier "$(identifier_for_executable "$provider_executable")" \
        "$former_release/bin/$provider_executable" 2>/dev/null
    before=$(snapshot "$test_home")
    if in_test_home sh "$packaging_folder/install.sh" --from "$former_release" >/dev/null 2>&1; then
        record_failure "install accepted a release with a bare provider"
    fi
    check_equal "nothing changed" "$(snapshot "$test_home")" "$before"
}

# An install made before the background executables had bundles: each of
# them bare in bin, and its LaunchAgent naming that bare file.
make_former_layout_install() {
    installed_bin="$test_home/Library/Application Support/tfii/bin"
    for executable in $launch_agent_executables; do
        rm -rf "$installed_bin/$executable.app"
        cp "$executables_source/$executable" "$installed_bin/$executable"
        agent="$test_home/Library/LaunchAgents/$(identifier_for_executable "$executable").plist"
        plutil -replace ProgramArguments.0 -string "$installed_bin/$executable" "$agent"
    done
}

test_an_install_over_the_former_layout_replaces_the_bare_executables() {
    new_home
    before=$(snapshot "$test_home")
    run_install >/dev/null
    fresh_snapshot=$(snapshot "$test_home")
    make_former_layout_install
    upgrade_output=$(run_install)
    check_equal "the upgrade leaves what a fresh install leaves" "$(snapshot "$test_home")" "$fresh_snapshot"
    for executable in $launch_agent_executables; do
        check "the bare $executable is gone" test ! -e "$installed_bin/$executable"
        check_contains "the bare $executable's removal is said" "$upgrade_output" \
            "remove the former bare $executable"
    done
    check_equal "loaded LaunchAgents" "$(loaded_labels)" "$(expected_loaded_labels)"
    run_uninstall >/dev/null
    check_equal "the home folder is as it was" "$(snapshot "$test_home")" "$before"
}

test_uninstall_removes_an_install_of_the_former_layout() {
    new_home
    before=$(snapshot "$test_home")
    run_install >/dev/null
    make_former_layout_install
    run_uninstall >/dev/null
    check_equal "the home folder is as it was" "$(snapshot "$test_home")" "$before"
    check_equal "nothing loaded" "$(loaded_labels)" ""
}

# Assembling over an assembly made before the bundles, whose bin holds all
# four executables bare, replaces it as any earlier assembly.
test_assembly_replaces_an_earlier_assembly_of_the_former_layout() {
    former_assembly="$scratch_root/former-assembly-$current_test"
    assemble_into "$former_assembly" >/dev/null || record_failure "the first assembly failed"
    for executable in $launch_agent_executables; do
        rm -rf "$former_assembly/bin/$executable.app"
        cp "$executables_source/$executable" "$former_assembly/bin/$executable"
    done
    assemble_into "$former_assembly" >/dev/null ||
        record_failure "assembly over the former layout failed"
    for executable in $launch_agent_executables; do
        check "the bare $executable is gone" test ! -e "$former_assembly/bin/$executable"
        check "$executable's bundle is there" test -d "$former_assembly/bin/$executable.app"
    done
}

test_assembly_refuses_a_marked_assembly_whose_bundle_is_a_link() {
    marked_folder="$scratch_root/marked-$current_test"
    kept_folder="$scratch_root/kept-$current_test"
    assemble_into "$marked_folder" >/dev/null || record_failure "the first assembly failed"
    mkdir -p "$kept_folder"
    printf 'mine\n' >"$kept_folder/mine.txt"
    rm -rf "$marked_folder/bin/$daemon_executable.app"
    ln -s "$kept_folder" "$marked_folder/bin/$daemon_executable.app"
    if assemble_into "$marked_folder" >/dev/null 2>&1; then
        record_failure "assembly replaced a marked folder whose bundle is a link"
    fi
    check "the linked folder's file is kept" test -f "$kept_folder/mine.txt"
}

# On a real Mac the daemon starts as soon as its LaunchAgent is loaded, and
# makes its socket folder while the native host registers, so that folder
# appears in the installer's before and after look at Application Support.
# A native host that makes it, as the daemon would, stands in for that race.
release_whose_registration_meets_the_daemon() {
    racing_release="$scratch_root/racing-release"
    rm -rf "$racing_release"
    ditto "$release_folder" "$racing_release"
    racing_host="$racing_release/bin/$native_host_executable"
    racing_script="$scratch_root/racing-host.sh"
    cat >"$racing_script" <<RACING_HOST
if [ "\${1:-}" = register ]; then
    mkdir -p -m 0700 "\$HOME/Library/Application Support/tfii/socket"
fi
exec "$executables_source/$native_host_executable" "\$@"
RACING_HOST
    # The installer takes no script for an executable, so a program runs it.
    cc -x c -o "$racing_host" - <<RACING_PROGRAM || fail "the racing host could not be built"
#include <unistd.h>
int main(int count, char **arguments) {
    char *command[16] = {"sh", "$racing_script"};
    for (int index = 1; index < count && index < 14; index++) command[index + 1] = arguments[index];
    return execv("/bin/sh", command);
}
RACING_PROGRAM
    codesign --force --options runtime --sign - --identifier "$(identifier_for_executable "$native_host_executable")" \
        "$racing_host" 2>/dev/null
}

test_a_real_shaped_install_writes_no_receipt_line_uninstall_ignores() {
    new_home
    release_whose_registration_meets_the_daemon
    before=$(snapshot "$test_home")
    in_test_home sh "$packaging_folder/install.sh" --from "$racing_release" >/dev/null ||
        record_failure "the install failed"
    check "the daemon's socket folder is there" \
        test -d "$test_home/Library/Application Support/tfii/socket"
    check_not_contains "the receipt names no socket folder" \
        "$(cat "$test_home/Library/Application Support/tfii/install-receipt")" "/socket"
    uninstall_output=$(run_uninstall 2>&1)
    check_not_contains "no receipt line is ignored" "$uninstall_output" "ignored the receipt line"
    check_equal "the home folder is as it was" "$(snapshot "$test_home")" "$before"
}

# A receipt written by an earlier installer may name the socket folder; the
# uninstaller accepts that line rather than reporting it.
test_a_receipt_naming_the_socket_folder_is_accepted() {
    new_home
    before=$(snapshot "$test_home")
    run_install >/dev/null
    mkdir -m 0700 "$test_home/Library/Application Support/tfii/socket"
    printf 'folder %s\n' "$test_home/Library/Application Support/tfii/socket" \
        >>"$test_home/Library/Application Support/tfii/install-receipt"
    uninstall_output=$(run_uninstall 2>&1)
    check_not_contains "no receipt line is ignored" "$uninstall_output" "ignored the receipt line"
    check_equal "the home folder is as it was" "$(snapshot "$test_home")" "$before"
}

# Makes the installed bundle of an executable another app's: its
# identifier changed, and a file of that app's inside.
make_installed_bundle_another_apps() {
    other_bundle="$test_home/Library/Application Support/tfii/bin/$1.app"
    plutil -replace CFBundleIdentifier -string com.example.other "$other_bundle/Contents/Info.plist"
    printf 'mine\n' >"$other_bundle/Contents/Resources/precious.txt"
}

test_install_refuses_another_app_where_a_background_bundle_goes() {
    new_home
    run_install >/dev/null
    make_installed_bundle_another_apps "$provider_executable"
    before=$(snapshot "$test_home")
    if run_install >/dev/null 2>&1; then
        record_failure "install replaced another app's bundle"
    fi
    check_equal "nothing changed" "$(snapshot "$test_home")" "$before"
    check_equal "the agents still loaded" "$(loaded_labels)" "$(expected_loaded_labels)"
}

test_install_refuses_a_plain_file_where_a_background_bundle_goes() {
    new_home
    mkdir -p "$test_home/Library/Application Support/tfii/bin"
    printf 'mine\n' >"$test_home/Library/Application Support/tfii/bin/$daemon_executable.app"
    before=$(snapshot "$test_home")
    if run_install >/dev/null 2>&1; then
        record_failure "install replaced a plain file where a bundle goes"
    fi
    check_equal "nothing changed" "$(snapshot "$test_home")" "$before"
}

# A link where a bundle goes is replaced by the bundle, and what it points
# to is left alone.
test_install_replaces_a_link_where_a_background_bundle_goes() {
    new_home
    linked_target="$scratch_root/linked-target-$current_test"
    mkdir -p "$linked_target" "$test_home/Library/Application Support/tfii/bin"
    printf 'mine\n' >"$linked_target/mine.txt"
    ln -s "$linked_target" "$test_home/Library/Application Support/tfii/bin/$daemon_executable.app"
    check "install over the link" run_install
    check "the bundle is real now" \
        test ! -L "$test_home/Library/Application Support/tfii/bin/$daemon_executable.app"
    check "what the link pointed to is kept" test -f "$linked_target/mine.txt"
}

test_uninstall_keeps_and_reports_another_app_where_a_background_bundle_goes() {
    new_home
    run_install >/dev/null
    make_installed_bundle_another_apps "$daemon_executable"
    uninstall_output=$(run_uninstall 2>&1)
    check "the other app's file is kept" test -f "$other_bundle/Contents/Resources/precious.txt"
    check_contains "it is reported" "$uninstall_output" "left $other_bundle"
}

test_uninstall_reports_a_plain_file_where_a_background_bundle_goes() {
    new_home
    run_install >/dev/null
    plain_file="$test_home/Library/Application Support/tfii/bin/$daemon_executable.app"
    rm -rf "$plain_file"
    printf 'mine\n' >"$plain_file"
    uninstall_output=$(run_uninstall 2>&1)
    check "the plain file is kept" test -f "$plain_file"
    check_contains "it is reported" "$uninstall_output" "left $plain_file"
}

# The signature's identifier and the bundle's own must both be the WD12 one.
test_install_refuses_a_bundle_whose_information_list_names_another_identifier() {
    new_home
    planted_release="$scratch_root/planted-release-$current_test"
    rm -rf "$planted_release"
    ditto "$release_folder" "$planted_release"
    planted_bundle="$planted_release/bin/$provider_executable.app"
    plutil -replace CFBundleIdentifier -string com.example.other "$planted_bundle/Contents/Info.plist"
    codesign --force --options runtime --sign - --identifier "$(identifier_for_executable "$provider_executable")" \
        "$planted_bundle" 2>/dev/null
    check_equal "the signature still names the WD12 identifier" "$(signed_identifier "$planted_bundle")" \
        "$(identifier_for_executable "$provider_executable")"
    before=$(snapshot "$test_home")
    if in_test_home sh "$packaging_folder/install.sh" --from "$planted_release" >/dev/null 2>&1; then
        record_failure "install accepted a bundle naming another identifier"
    fi
    check_equal "nothing changed" "$(snapshot "$test_home")" "$before"
}

# A socket folder that is a link is the user's doing: neither it nor what it
# points to is touched, it is reported, and uninstall still succeeds.
test_uninstall_leaves_and_reports_a_linked_socket_folder() {
    new_home
    run_install >/dev/null
    socket_target="$scratch_root/socket-target-$current_test"
    mkdir -p "$socket_target"
    : >"$socket_target/tfiid.sock"
    : >"$socket_target/tfiid.lock"
    linked_socket="$test_home/Library/Application Support/tfii/socket"
    ln -s "$socket_target" "$linked_socket"
    for run_number in 1 2; do
        if ! uninstall_output=$(run_uninstall 2>&1); then
            record_failure "uninstall run $run_number failed"
        fi
        check_contains "the link is reported, run $run_number" "$uninstall_output" "left $linked_socket"
    done
    check "the link is kept" test -L "$linked_socket"
    check "the files it points to are kept" test -f "$socket_target/tfiid.sock"
    check "the lock it points to is kept" test -f "$socket_target/tfiid.lock"
}

# An empty target is the case the link guard alone protects: rmdir on the
# link would fail and stop the uninstall.
test_uninstall_leaves_a_linked_socket_folder_with_an_empty_target() {
    new_home
    run_install >/dev/null
    socket_target="$scratch_root/socket-target-$current_test"
    mkdir -p "$socket_target"
    linked_socket="$test_home/Library/Application Support/tfii/socket"
    ln -s "$socket_target" "$linked_socket"
    for run_number in 1 2; do
        if ! run_uninstall >/dev/null 2>&1; then
            record_failure "uninstall run $run_number failed"
        fi
    done
    check "the link is kept" test -L "$linked_socket"
    check "the empty folder it points to is kept" test -d "$socket_target"
}

# Another app's bundle put in place while the installer copies is never
# removed: each place is checked again immediately before its removal.
test_install_keeps_another_app_put_in_place_during_the_copy() {
    new_home
    run_install >/dev/null
    racing_folder="$scratch_root/racing-$current_test"
    mkdir -p "$racing_folder"
    cat >"$racing_folder/ditto" <<'RACING'
#!/bin/sh
/usr/bin/ditto "$@" || exit
destination=$(eval "printf '%s' \"\${$#}\"")
case $destination in
*/tfiid.app.partial)
    raced=${destination%.partial}
    rm -rf "$raced"
    mkdir -p "$raced/Contents"
    plutil -create xml1 "$raced/Contents/Info.plist"
    plutil -insert CFBundleIdentifier -string com.example.raced "$raced/Contents/Info.plist"
    printf 'mine\n' >"$raced/Contents/user-file"
    ;;
esac
RACING
    chmod +x "$racing_folder/ditto"
    if (PATH="$racing_folder:$PATH" && export PATH && run_install >/dev/null 2>&1); then
        record_failure "install succeeded over a bundle put in place during the copy"
    fi
    raced="$test_home/Library/Application Support/tfii/bin/tfiid.app"
    check_equal "the raced bundle is kept" "$(plutil -extract CFBundleIdentifier raw -o - "$raced/Contents/Info.plist" 2>/dev/null)" com.example.raced
    check "the file inside it is kept" test -f "$raced/Contents/user-file"
}

test_install_fails_on_a_planted_bad_path() {
    new_home
    mkdir -p "$test_home/Library/LaunchAgents/$(identifier_for_executable "$daemon_executable").plist/planted"
    before=$(snapshot "$test_home")
    if run_install >/dev/null 2>&1; then
        record_failure "install succeeded with a folder where the daemon's LaunchAgent goes"
    fi
    check_equal "it failed before changing anything" "$(snapshot "$test_home")" "$before"
}

test_uninstall_leaves_the_home_folder_as_it_was() {
    new_home
    before=$(snapshot "$test_home")
    run_install >/dev/null
    uninstall_output=$(run_uninstall)
    check_equal "the home folder is as it was" "$(snapshot "$test_home")" "$before"
    check_equal "nothing loaded" "$(loaded_labels)" ""
    check_contains "the grants are left to the user" "$uninstall_output" "minus button"
    check_contains "the provider's grant is named" "$uninstall_output" "$provider_executable"
    check_contains "a grant made to the former bare provider is named" "$uninstall_output" \
        "bin/$provider_executable"
}

# macOS's own temporary folders are under /var, a link to /private/var, so
# a home folder, and the scripts, reached through a linked folder must work
# as any other, and leave the home folder as it was.
test_a_home_and_scripts_under_a_linked_folder_round_trip() {
    new_home
    real_parent="$scratch_root/real-parent-$current_test"
    linked_parent="$scratch_root/linked-parent-$current_test"
    mkdir -p "$real_parent/home/Library/Application Support/Firefox"
    ln -s "$real_parent" "$linked_parent"
    ln -s "$repository_root" "$scratch_root/linked-tree-$current_test"
    linked_packaging="$scratch_root/linked-tree-$current_test/packaging/macos"
    test_home="$linked_parent/home"
    before=$(snapshot "$real_parent/home")
    check "install through the links" \
        in_test_home sh "$linked_packaging/install.sh" --from "$release_folder"
    check_equal "loaded" "$(loaded_labels)" "$(expected_loaded_labels)"
    check "uninstall through the links" in_test_home sh "$linked_packaging/uninstall.sh"
    check_equal "the home folder is as it was" "$(snapshot "$real_parent/home")" "$before"
    check_equal "nothing loaded" "$(loaded_labels)" ""
    check "the linked folder is kept" test -L "$linked_parent"
}

test_uninstall_also_removes_what_the_daemon_left() {
    new_home
    before=$(snapshot "$test_home")
    run_install >/dev/null
    # As a daemon that ran would leave them (shared/protocol/TRANSPORT.md),
    # with logs written through the LaunchAgents.
    mkdir -m 0700 "$test_home/Library/Application Support/tfii/socket"
    : >"$test_home/Library/Application Support/tfii/socket/tfiid.lock"
    : >"$test_home/Library/Application Support/tfii/socket/tfiid.sock"
    : >"$test_home/Library/Application Support/tfii/socket/tfiid.new"
    for executable in $launch_agent_executables; do
        printf '{"event":"started"}\n' >"$test_home/Library/Logs/tfii/$executable.log"
    done
    run_uninstall >/dev/null
    check_equal "the home folder is as it was" "$(snapshot "$test_home")" "$before"
}

test_uninstall_keeps_the_users_own_files() {
    new_home
    run_install >/dev/null
    mkdir -p "$test_home/Library/Application Support/tfii/themes"
    printf '{}\n' >"$test_home/Library/Application Support/tfii/themes/mine.json"
    uninstall_output=$(run_uninstall)
    check "the user's theme is kept" test -f "$test_home/Library/Application Support/tfii/themes/mine.json"
    check_contains "the kept folder is named" "$uninstall_output" "kept $test_home/Library/Application Support/tfii"
    check "the executables are gone" test ! -e "$test_home/Library/Application Support/tfii/bin"
}

test_uninstall_twice_is_harmless() {
    new_home
    before=$(snapshot "$test_home")
    run_install >/dev/null
    run_uninstall >/dev/null
    check "a second uninstall succeeds" run_uninstall
    check_equal "the home folder is as it was" "$(snapshot "$test_home")" "$before"
}

test_a_dry_run_uninstall_prints_every_action_and_changes_nothing() {
    new_home
    run_install >/dev/null
    before=$(snapshot "$test_home")
    calls_before=$(launchctl_calls | grep -c -v '^print' || true)
    dry_output=$(run_uninstall --dry-run)
    check_equal "nothing changed" "$(snapshot "$test_home")" "$before"
    check_equal "no launchd change" "$(launchctl_calls | grep -c -v '^print' || true)" "$calls_before"
    check_equal "still loaded" "$(loaded_labels)" "$(expected_loaded_labels)"
    for executable in $launch_agent_executables; do
        check_contains "stop $executable" "$dry_output" \
            "would stop the LaunchAgent $(identifier_for_executable "$executable")"
    done
    check_contains "unregister" "$dry_output" "would unregister the browser native messaging manifests"
    check_contains "panel" "$dry_output" "would remove $test_home/Applications/$panel_bundle_name"
    for executable in $command_line_executables; do
        check_contains "remove $executable" "$dry_output" "would remove $executable"
    done
}

test_a_failed_unregistration_is_reported_and_the_rest_still_removed() {
    new_home
    before=$(snapshot "$test_home")
    run_install >/dev/null
    manifest_folder=$(dirname "$(firefox_manifest)")
    chflags uchg "$manifest_folder"
    if run_uninstall >/dev/null 2>&1; then
        record_failure "uninstall succeeded though unregistering failed"
    fi
    check "the panel is removed all the same" test ! -e "$test_home/Applications/$panel_bundle_name"
    check "the executables are removed all the same" \
        test ! -e "$test_home/Library/Application Support/tfii/bin/$daemon_executable.app"
    check_equal "nothing loaded" "$(loaded_labels)" ""
    chflags nouchg "$manifest_folder"
    check "a second uninstall finishes" run_uninstall
    check_equal "the home folder is as it was" "$(snapshot "$test_home")" "$before"
}

# A folder line that reads as a manifest folder under Application Support
# but passes through a link must not reach the folder the link leads to.
test_a_receipt_folder_line_through_a_link_is_ignored() {
    new_home
    outside="$scratch_root/outside-$current_test"
    mkdir -p "$outside/NativeMessagingHosts"
    run_install >/dev/null
    support_folder_of_test="$test_home/Library/Application Support"
    ln -s "$outside" "$support_folder_of_test/Linked Browser"
    printf 'folder %s\n' "$support_folder_of_test/Linked Browser/NativeMessagingHosts" \
        >>"$support_folder_of_test/tfii/install-receipt"
    run_uninstall >/dev/null 2>&1 || true
    check "the folder the link leads to is kept" test -d "$outside/NativeMessagingHosts"
    check "the link itself is kept" test -L "$support_folder_of_test/Linked Browser"
}

test_uninstall_fails_on_a_planted_bad_path() {
    new_home
    run_install >/dev/null
    executable_path="$test_home/Library/Application Support/tfii/bin/$command_line_executable"
    rm "$executable_path"
    mkdir -p "$executable_path/planted"
    if run_uninstall >/dev/null 2>&1; then
        record_failure "uninstall succeeded with a folder where the daemon goes"
    fi
}

test_uninstall_never_removes_another_app_in_the_panels_place() {
    new_home
    impostor="$test_home/Applications/$panel_bundle_name"
    mkdir -p "$impostor/Contents"
    plutil -create xml1 "$impostor/Contents/Info.plist"
    plutil -insert CFBundleIdentifier -string org.example.another "$impostor/Contents/Info.plist"
    if run_uninstall >/dev/null 2>&1; then
        record_failure "uninstall succeeded over another app"
    fi
    check "the other app is kept" test -f "$impostor/Contents/Info.plist"
}

# The command line's link, ~/.local/bin/tfii (T26).

test_install_links_the_command_line_with_link_command() {
    new_home
    install_output=$(run_install --link-command)
    check "the link is made" test -L "$(command_link)"
    check_equal "the link points to the installed command line" \
        "$(readlink "$(command_link)")" "$(installed_command_line)"
    check "the link runs" test -x "$(command_link)"
    check_contains "the link is said" "$install_output" "link $(command_link) to $(installed_command_line)"
    # The suite's PATH does not hold the test home's ~/.local/bin.
    check_contains "the PATH line is given" "$install_output" \
        'export PATH="$HOME/.local/bin:$PATH"'
    check_contains "the file it goes in is named" "$install_output" "~/.zprofile"
    check "no shell file is written" test ! -e "$test_home/.zprofile"
    check_equal "nothing else in the home folder's top" \
        "$(ls -A "$test_home" | LC_ALL=C sort | tr '\n' ' ')" ".local Applications Library "
}

test_install_says_when_the_link_folder_is_already_on_path() {
    new_home
    install_output=$(PATH="$test_home/.local/bin:$PATH" && export PATH && run_install --link-command)
    check "the link is made" test -L "$(command_link)"
    check_contains "it says the folder is on PATH" "$install_output" "is on PATH"
    check_not_contains "no PATH line is given" "$install_output" "export PATH="
}

test_install_with_no_link_command_makes_no_link() {
    new_home
    install_output=$(run_install --no-link-command)
    check "no link" test ! -e "$(command_link)"
    check "no ~/.local folder" test ! -e "$test_home/.local"
    check_contains "how to link later is said" "$install_output" "--link-command"
}

test_install_without_a_terminal_or_a_choice_makes_no_link_and_says_how() {
    new_home
    install_output=$(run_install)
    check "no link" test ! -e "$(command_link)"
    check "no ~/.local folder" test ! -e "$test_home/.local"
    check_not_contains "nothing is asked" "$install_output" "Link tfii into"
    check_contains "how to link later is said" "$install_output" "--link-command"
}

test_install_at_a_terminal_asks_once_and_links_on_yes() {
    new_home
    run_install_at_a_terminal y || record_failure "the install failed"
    transcript=$(cat "$terminal_transcript")
    check_contains "it asks" "$transcript" "Link tfii into ~/.local/bin so you can run it by name? [y/N]"
    check_equal "it asks once" "$(grep -c -F 'Link tfii into' "$terminal_transcript")" 1
    check "the link is made" test -L "$(command_link)"
    check_equal "the link points to the installed command line" \
        "$(readlink "$(command_link)")" "$(installed_command_line)"
}

test_install_at_a_terminal_makes_no_link_by_default() {
    new_home
    run_install_at_a_terminal '' || record_failure "the install failed"
    transcript=$(cat "$terminal_transcript")
    check_contains "it asks" "$transcript" "Link tfii into ~/.local/bin"
    check "no link" test ! -e "$(command_link)"
    check_contains "how to link later is said" "$transcript" "--link-command"
}

# Standard input a terminal but standard output a file, as when the install
# is logged: nothing is asked. An answer of y is typed once the installer has
# been quiet for ten seconds, so an installer that asked would link.
test_install_with_only_input_at_a_terminal_does_not_ask() {
    new_home
    logged_output="$scratch_root/logged-$current_test"
    terminal_transcript="$scratch_root/transcript-$current_test"
    run_at_a_terminal y "$terminal_transcript" \
        sh -c 'sh "$1" --from "$2" >"$3" 2>&1' sh \
        "$packaging_folder/install.sh" "$release_folder" "$logged_output" ||
        record_failure "the install failed"
    logged=$(cat "$logged_output")
    check_not_contains "nothing is asked" "$logged" "Link tfii into"
    check "no link" test ! -e "$(command_link)"
}

test_install_at_a_terminal_with_a_choice_does_not_ask() {
    new_home
    run_install_at_a_terminal y --no-link-command || record_failure "the install failed"
    check_not_contains "nothing is asked" "$(cat "$terminal_transcript")" "Link tfii into"
    check "no link" test ! -e "$(command_link)"
}

test_both_link_choices_together_are_a_usage_error() {
    new_home
    before=$(snapshot "$test_home")
    for flags in "--link-command --no-link-command" "--no-link-command --link-command"; do
        # shellcheck disable=SC2086 # the two flags are split on purpose
        if refused_output=$(run_install $flags 2>&1); then
            record_failure "install accepted $flags"
        fi
        check_contains "usage is given for $flags" "$refused_output" "usage:"
        check_contains "the usage names the choice for $flags" "$refused_output" \
            "[--link-command | --no-link-command]"
    done
    check_equal "nothing changed" "$(snapshot "$test_home")" "$before"
    check_equal "nothing loaded" "$(loaded_labels)" ""
}

# Anything at ~/.local/bin/tfii but tfii's own link is refused before any
# change: a file, a link elsewhere, a broken link, a folder.
test_install_refuses_anything_else_where_the_link_goes() {
    new_home
    link_place=$(command_link)
    mkdir -p "$(dirname "$link_place")"
    for planted in file elsewhere broken folder; do
        rm -rf "$link_place"
        case $planted in
            file) printf 'mine\n' >"$link_place" ;;
            elsewhere) ln -s /usr/bin/true "$link_place" ;;
            broken) ln -s "$scratch_root/no-such-file" "$link_place" ;;
            folder) mkdir "$link_place" ;;
        esac
        before=$(snapshot "$test_home")
        if refused_output=$(run_install --link-command 2>&1); then
            record_failure "install linked over a $planted"
        fi
        check_contains "the $planted is named" "$refused_output" "$link_place"
        check_equal "nothing changed over a $planted" "$(snapshot "$test_home")" "$before"
        check_equal "nothing loaded over a $planted" "$(loaded_labels)" ""
    done
    check "the last planted folder is kept" test -d "$link_place"
}

test_install_refuses_a_link_folder_that_is_not_a_folder() {
    new_home
    mkdir -p "$test_home/.local"
    printf 'mine\n' >"$test_home/.local/bin"
    before=$(snapshot "$test_home")
    if refused_output=$(run_install --link-command 2>&1); then
        record_failure "install went on with a file where ~/.local/bin goes"
    fi
    check_contains "the file is named" "$refused_output" "$test_home/.local/bin is not a folder"
    check_equal "nothing changed" "$(snapshot "$test_home")" "$before"
    check_equal "nothing loaded" "$(loaded_labels)" ""
}

# A refused link leaves a running install running.
test_a_refused_link_leaves_a_running_install_running() {
    new_home
    run_install >/dev/null
    mkdir -p "$(dirname "$(command_link)")"
    ln -s /usr/bin/true "$(command_link)"
    before=$(snapshot "$test_home")
    if refused_output=$(run_install --link-command 2>&1); then
        record_failure "install linked over a link elsewhere"
    fi
    check_contains "the link elsewhere is named" "$refused_output" "$(command_link)"
    check_equal "nothing changed" "$(snapshot "$test_home")" "$before"
    check_equal "the agents still loaded" "$(loaded_labels)" "$(expected_loaded_labels)"
    check_not_contains "nothing was stopped" "$(launchctl_calls)" "bootout"
}

test_install_keeps_an_existing_link_to_the_installed_command_line() {
    new_home
    run_install --link-command >/dev/null
    first_snapshot=$(snapshot "$test_home")
    second_output=$(run_install --link-command)
    check_equal "the second install changes nothing" "$(snapshot "$test_home")" "$first_snapshot"
    check_contains "the link is said to be kept" "$second_output" "left $(command_link)"
}

test_a_dry_run_install_with_link_command_changes_nothing() {
    new_home
    before=$(snapshot "$test_home")
    dry_output=$(run_install --dry-run --link-command)
    check_equal "nothing changed" "$(snapshot "$test_home")" "$before"
    check_contains "the folder it would create" "$dry_output" "would create $test_home/.local/bin"
    check_contains "the link it would make" "$dry_output" \
        "would link $(command_link) to $(installed_command_line)"
}

test_a_dry_run_install_refuses_anything_else_where_the_link_goes() {
    new_home
    mkdir -p "$(dirname "$(command_link)")"
    printf 'mine\n' >"$(command_link)"
    before=$(snapshot "$test_home")
    if refused_output=$(run_install --dry-run --link-command 2>&1); then
        record_failure "a dry run accepted a file where the link goes"
    fi
    check_contains "the file is named" "$refused_output" "$(command_link)"
    check_equal "nothing changed" "$(snapshot "$test_home")" "$before"
}

test_uninstall_removes_the_command_line_link_and_keeps_its_folder() {
    new_home
    run_install --link-command >/dev/null
    uninstall_output=$(run_uninstall)
    check "the link is removed" test ! -e "$(command_link)"
    check "the link is removed, not only broken" test ! -L "$(command_link)"
    check "~/.local/bin is kept" test -d "$test_home/.local/bin"
    check_contains "the removal is said" "$uninstall_output" "remove the link $(command_link)"
}

test_uninstall_leaves_and_names_anything_else_where_the_link_goes() {
    new_home
    run_install >/dev/null
    link_place=$(command_link)
    mkdir -p "$(dirname "$link_place")"
    ln -s /usr/bin/true "$link_place"
    uninstall_output=$(run_uninstall 2>&1)
    check_equal "the link elsewhere is kept" "$(readlink "$link_place")" /usr/bin/true
    check_contains "it is named" "$uninstall_output" "left $link_place"
    rm "$link_place"
    printf 'mine\n' >"$link_place"
    uninstall_output=$(run_uninstall 2>&1)
    check "the file is kept" test -f "$link_place"
    check_contains "the file is named" "$uninstall_output" "left $link_place"
}

test_a_dry_run_uninstall_keeps_the_command_line_link() {
    new_home
    run_install --link-command >/dev/null
    before=$(snapshot "$test_home")
    dry_output=$(run_uninstall --dry-run)
    check_equal "nothing changed" "$(snapshot "$test_home")" "$before"
    check "the link is kept" test -L "$(command_link)"
    check_contains "the removal it would make" "$dry_output" "would remove the link $(command_link)"
}

test_the_closing_steps_say_the_panel_asks_about_start_at_login() {
    new_home
    install_output=$(run_install)
    check_contains "the panel asks on its first launch" "$install_output" "first launch"
    check_contains "the menu changes it later" "$install_output" "Start at login"
    check_not_contains "the old step is gone" "$install_output" "Choose Start at login"
}

# Privacy settings belong to the user (section 22): no script may reset,
# grant or edit them, so none may name the tools or files that do.
privacy_setting_commands='tccutil TCC.db sqlite3 osascript defaults systemsetup spctl sfltool profiles'

scan_for_privacy_setting_commands() {
    for command_name in $privacy_setting_commands; do
        grep -n -w -F "$command_name" "$@" | grep -v '^[^:]*:[0-9]*:[[:space:]]*#' || true
    done
}

test_no_script_can_change_a_privacy_setting() {
    found=$(scan_for_privacy_setting_commands "$packaging_folder"/*.sh)
    check_equal "privacy setting commands in the scripts" "$found" ""
    planted="$scratch_root/planted-script.sh"
    printf 'tccutil reset Accessibility\n' >"$planted"
    check_contains "the scan sees a planted command" "$(scan_for_privacy_setting_commands "$planted")" tccutil
}

test_the_real_launchctl_was_never_run() {
    check "no call reached the tripwire" test ! -e "$scratch_root/tripwire-calls"
}

for executable in $command_line_executables; do
    [ -x "$executables_source/$executable" ] ||
        fail "$executables_source/$executable is missing: build the workspace first"
done
[ -x "$iconset_writer" ] ||
    fail "$iconset_writer is missing: build it with cargo build -p tfii-tray-icon --example app_iconset"
prepare_release

passes=0
failed_tests=0
for test_name in $(sed -n 's/^\(test_[a-z0-9_]*\)() {$/\1/p' "$0"); do
    current_test=$test_name
    if ! ("$test_name"); then
        record_failure "it stopped early on a failing step"
    fi
    if grep -F -x -q "$test_name" "$failures_file"; then
        failed_tests=$((failed_tests + 1))
    else
        passes=$((passes + 1))
        printf '  ok %s\n' "$test_name"
    fi
done

printf '%s: %s passed, %s failed\n' "$script_name" "$passes" "$failed_tests"
[ "$failed_tests" -eq 0 ]
