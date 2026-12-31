#!/bin/sh
# The tests of the macOS packaging scripts (WE10). Every install and
# uninstall here goes into a temporary home folder, with launchctl replaced
# by fake-launchctl.sh and a tripwire in its place on PATH, so nothing is
# installed on this Mac, no launchd job is loaded, and no privacy setting is
# touched. Signing is ad hoc, since the certificate is only on the author's
# Mac, or with a certificate setup-signing.sh makes in a temporary home
# folder, where no keychain of this Mac's is looked in. POSIX sh, from the root of the tree, after the four executables and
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

# The real launchctl and open must never run. Their place on PATH is taken by a
# tripwire that records the call and fails.
tripwire_folder="$scratch_root/tripwire"
mkdir -p "$tripwire_folder"
cat >"$tripwire_folder/launchctl" <<TRIPWIRE
#!/bin/sh
printf '%s\n' "\$*" >>"$scratch_root/tripwire-calls"
exit 99
TRIPWIRE
chmod +x "$tripwire_folder/launchctl"
cp "$tripwire_folder/launchctl" "$tripwire_folder/open"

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

# What the tests of tfii's own signing certificate share: a home folder with
# the keychain setup-signing.sh made in it, a copy of the scripts in a tree of
# their own whose compilers are stand ins, and stand ins on PATH that write
# down their arguments before they run the real program.
#
# The password holds what a shell, `security -i` and a character set could
# each spoil, and ends with the character that could take a closing quote.
signing_password='tfii £5 "two\words" $HOME `x` \'
signing_home="$scratch_root/signing/home"
signing_repository="$scratch_root/signing/repository"
signing_target="$scratch_root/signing/target"
signing_programs="$scratch_root/signing/programs"
recorded_arguments="$scratch_root/signing/arguments"
seen_by_cargo="$scratch_root/signing/seen-by-cargo"
seen_by_setup_signing="$scratch_root/signing/seen-by-setup-signing"
searched_by_codesign="$scratch_root/signing/searched-by-codesign"
signing_temporary="$scratch_root/signing/temporary"

# Types each line of TFII_TEST_ANSWERS at a question for a password, in turn;
# the line INTERRUPT is Control and C, and QUIT is Control and backslash.
passwords_at_a_terminal_program='
set timeout 120
set answers [split $env(TFII_TEST_ANSWERS) "\n"]
unset env(TFII_TEST_ANSWERS)
spawn -noecho {*}$argv
expect {
    -re {(new password|same password again|signing keychain|press Return|yes to agree): $} {
        set next_answer [lindex $answers 0]
        set answers [lrange $answers 1 end]
        switch -- $next_answer {
            INTERRUPT { send -- "\003" }
            QUIT { send -- "\034" }
            default { send -- "$next_answer\r" }
        }
        exp_continue
    }
    timeout { exit 124 }
    eof
}
exit [lindex [wait] 3]
'

# Runs COMMAND in the home folder named, with the stand ins first on PATH.
in_signing_home() {
    used_signing_home=$1
    shift
    (cd "$scratch_root" && env HOME="$used_signing_home" CARGO_TARGET_DIR="$signing_target" \
        TMPDIR="$signing_temporary" PATH="$signing_programs:$tripwire_folder:$PATH" "$@")
}

# The same at a terminal of its own. What it shows is in $signing_transcript.
in_signing_home_at_a_terminal() {
    typed_answers=$1
    terminal_home=$2
    shift 2
    signing_transcript="$scratch_root/transcript-$current_test"
    printf '%s' "$passwords_at_a_terminal_program" >"$scratch_root/passwords-at-a-terminal.exp"
    in_signing_home "$terminal_home" env TFII_TEST_ANSWERS="$typed_answers" \
        expect -f "$scratch_root/passwords-at-a-terminal.exp" "$@" \
        </dev/null >"$signing_transcript"
}

signing_keychain_in() {
    printf '%s/Library/Keychains/tfii-signing.keychain-db\n' "$1"
}

# "locked" or "unlocked", asked in a way that can raise no dialog.
signing_keychain_state() {
    env HOME="$1" "$scratch_root/signing/keychain-state" "$(signing_keychain_in "$1")"
}

prepare_signing() {
    mkdir -p "$signing_home/Library/Preferences" "$signing_programs" "$signing_temporary" \
        "$signing_repository/packaging/macos" "$signing_target/release/examples" \
        "$signing_repository/products/tfii-panel/scripts" "$signing_repository/shared/rust"
    cp "$repository_root/shared/rust/remap-builder-paths.sh" "$signing_repository/shared/rust/"
    : >"$recorded_arguments"
    cat >"$scratch_root/signing/keychain-state.c" <<'KEYCHAIN_STATE'
#include <Security/Security.h>
#include <stdio.h>
// Prints whether the keychain's private key may be exported, and each
// program that may sign with it.
static int print_key_access(SecKeychainRef keychain) {
    SecKeychainSearchRef search = NULL;
    SecKeychainItemRef key = NULL;
    SecAccessRef access = NULL;
    CFArrayRef rules = NULL;
    UInt32 tag = kSecKeyExtractable, format = 0;
    SecKeychainAttributeInfo wanted = {1, &tag, &format};
    SecKeychainAttributeList *found = NULL;
    if (SecKeychainSearchCreateFromAttributes(keychain, CSSM_DL_DB_RECORD_PRIVATE_KEY, NULL, &search) != errSecSuccess) return 1;
    if (SecKeychainSearchCopyNext(search, &key) != errSecSuccess) return 1;
    if (SecKeychainItemCopyAttributesAndData(key, &wanted, NULL, &found, NULL, NULL) != errSecSuccess) return 1;
    puts(*(UInt32 *)found->attr[0].data ? "may be exported" : "may not be exported");
    if (SecKeychainItemCopyAccess(key, &access) != errSecSuccess) return 1;
    if (SecAccessCopyACLList(access, &rules) != errSecSuccess) return 1;
    for (CFIndex rule = 0; rule < CFArrayGetCount(rules); rule++) {
        SecACLRef list = (SecACLRef)CFArrayGetValueAtIndex(rules, rule);
        CFArrayRef uses = SecACLCopyAuthorizations(list), programs = NULL;
        CFStringRef description = NULL;
        SecKeychainPromptSelector prompt;
        if (!CFArrayContainsValue(uses, CFRangeMake(0, CFArrayGetCount(uses)), kSecACLAuthorizationSign)) continue;
        if (SecACLCopyContents(list, &programs, &description, &prompt) != errSecSuccess) return 1;
        if (programs == NULL) puts("signs for any program");
        for (CFIndex program = 0; programs != NULL && program < CFArrayGetCount(programs); program++) {
            CFDataRef location = NULL;
            SecTrustedApplicationCopyData((SecTrustedApplicationRef)CFArrayGetValueAtIndex(programs, program), &location);
            printf("signs for %s\n", (const char *)CFDataGetBytePtr(location));
        }
    }
    return 0;
}
int main(int count, char **arguments) {
    SecKeychainRef keychain = NULL;
    SecKeychainStatus state = 0;
    if (count < 2) return 2;
    SecKeychainSetUserInteractionAllowed(false);
    if (SecKeychainOpen(arguments[1], &keychain) != errSecSuccess) return 1;
    if (count > 2) return print_key_access(keychain);
    if (SecKeychainGetStatus(keychain, &state) != errSecSuccess) return 1;
    puts((state & kSecUnlockStateStatus) ? "unlocked" : "locked");
    return 0;
}
KEYCHAIN_STATE
    cc -Wno-deprecated-declarations -framework Security -framework CoreFoundation \
        -o "$scratch_root/signing/keychain-state" "$scratch_root/signing/keychain-state.c" ||
        fail "the program that reads a keychain's state could not be built"

    for recorded_program in security openssl codesign; do
        cat >"$signing_programs/$recorded_program" <<RECORDER
#!/bin/sh
printf '$recorded_program' >>"$recorded_arguments"
printf ' [%s]' "\$@" >>"$recorded_arguments"
printf '\n' >>"$recorded_arguments"
[ -z "\${TFII_TEST_RECORD_ENVIRONMENT:-}" ] || env >>"\$TFII_TEST_RECORD_ENVIRONMENT"
if [ $recorded_program = codesign ] && [ "\$1" != --display ] && [ "\$1" != --verify ]; then
    case "\$*" in
        *signing-setup*)
            # The trial signing: what is in the folder the setup works in.
            for signed_path in "\$@"; do :; done
            cd "\${signed_path%/*}"
            {
                stat -f 'mode %Lp' .
                find . -type f -exec stat -f 'mode %Lp' {} +
                grep -r -h PRIVATE .
            } >"$seen_by_setup_signing"
            cd "$scratch_root"
            ;;
    esac
    case "\$*" in
        *"-keychain "*) /usr/bin/security list-keychains -d user >>"$searched_by_codesign" ;;
    esac
    case \${TFII_TEST_CODESIGN:-} in
        '') ;;
        fails) exit 1 ;;
        *) kill -"\$TFII_TEST_CODESIGN" \$PPID; exit 0 ;;
    esac
fi
# With codesign stopping the script, the keychain is next locked or removed by
# its cleaning up. Control and C pressed again then reaches both the script
# and this.
if [ $recorded_program = security ] && [ "\${TFII_TEST_SECOND_INTERRUPT:-}" = yes ]; then
    case \$1 in
        lock-keychain | delete-keychain) kill -INT \$PPID; kill -INT \$\$ ;;
    esac
fi
exec /usr/bin/$recorded_program "\$@"
RECORDER
    done
    # The real compilers would take minutes, and are not what is tested.
    cat >"$signing_programs/cargo" <<CARGO
#!/bin/sh
{
    printf 'keychain %s\n' "\$("$scratch_root/signing/keychain-state" "\$HOME/Library/Keychains/tfii-signing.keychain-db")"
    env
} >>"$seen_by_cargo"
CARGO
    cat >"$signing_programs/swift" <<SWIFT
#!/bin/sh
case " \$* " in *" --show-bin-path "*) printf '%s\n' "$stand_in_panel" ;; esac
SWIFT
    # A shell cannot trap a signal its starter ignored, as the starter of a job
    # in the background does, so this runs a command with none ignored.
    cat >"$signing_programs/heed-signals" <<'HEED_SIGNALS'
#!/usr/bin/perl
$SIG{$_} = "DEFAULT" for qw(HUP INT QUIT TERM);
exec @ARGV or die;
HEED_SIGNALS
    chmod +x "$signing_programs"/*
    for panel_script in build-rust-library.sh check-release-link.sh; do
        printf 'exit 0\n' >"$signing_repository/products/tfii-panel/scripts/$panel_script"
    done
    cp -R "$repository_root/products/tfii-panel/AppBundle" "$signing_repository/products/tfii-panel/"
    # The theme whose colours the app icon is drawn in.
    ditto "$repository_root/shared/theme" "$signing_repository/shared/theme"
    cp "$packaging_folder"/*.sh "$signing_repository/packaging/macos/"
    mkdir -p "$signing_repository/products/browser-bridge/native-host/src"
    cp "$repository_root/products/browser-bridge/native-host/src/browser_program.rs" \
        "$signing_repository/products/browser-bridge/native-host/src/"
    # setup-signing.sh names macOS's openssl by its path, so the copy is
    # pointed at the one that writes down its arguments.
    sed "s|^certificate_maker=.*|certificate_maker=$signing_programs/openssl|" \
        "$packaging_folder/setup-signing.sh" >"$signing_repository/packaging/macos/setup-signing.sh"
    for executable in $command_line_executables; do
        cp "$executables_source/$executable" "$signing_target/release/$executable"
    done
    cp "$iconset_writer" "$signing_target/release/examples/app_iconset"

    current_test=prepare-signing
    in_signing_home_at_a_terminal "$signing_password
$signing_password" "$signing_home" sh "$signing_repository/packaging/macos/setup-signing.sh" || {
        cat "$signing_transcript" >&2
        fail "the signing keychain for the tests could not be made"
    }
}

# A build with the certificate, typing the answer given.
build_with_the_signing_keychain() {
    in_signing_home_at_a_terminal "$1" "$signing_home" \
        sh "$signing_repository/packaging/macos/build-release.sh" --output "$2"
}

# An assembly given the password on standard input, as the build gives it.
assemble_with_the_signing_keychain() {
    printf '%s\n' "$1" | in_signing_home "$signing_home" env TFII_TEST_CODESIGN="$2" \
        TFII_TEST_SECOND_INTERRUPT="${4:-}" heed-signals sh "$packaging_folder/assemble-release.sh" --password-on-input \
        --executables "$executables_source" --app-icon "$app_icon" \
        --panel-executable "$stand_in_panel/$panel_executable" \
        --panel-resources "$stand_in_panel/$panel_resource_bundle" --output "$3" 2>&1
}

# Opens a home folder's signing keychain with its password as `security`
# takes it from a command line, so not by the scripts' own quoting.
open_keychain_directly() {
    env HOME="$1" /usr/bin/security unlock-keychain -p "$2" "$(signing_keychain_in "$1")" 2>/dev/null
}

close_keychain_directly() {
    env HOME="$1" /usr/bin/security lock-keychain "$(signing_keychain_in "$1")"
}

# What a grant is keyed to (WF7).
designated_requirement() {
    codesign --display --requirements - "$1" 2>/dev/null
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
    new_home
    dry_output=$(in_test_home sh "$packaging_folder/assemble-release.sh" --dry-run \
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
    check_contains "the next steps point to the panel's window about the permission" \
        "$install_output" "Choose what tfii can see…"
    check_not_contains "the warnings are left to that window" "$install_output" "red warnings"
    check_not_contains "the panel is not said to ask" "$install_output" "When macOS asks"
    check_contains "what the panel needs before macOS 27.3" "$install_output" \
        "Before macOS 27.3, allow the panel there too"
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
        if [ "$executable" = "$provider_executable" ]; then
            check_equal "$label, and one option" "$(plutil -extract ProgramArguments raw -o - "$agent")" 2
            check_equal "$label asks for its permission" \
                "$(plutil -extract ProgramArguments.1 raw -o - "$agent")" "$ask_for_permission_option"
        else
            check_equal "$label one argument" "$(plutil -extract ProgramArguments raw -o - "$agent")" 1
        fi
        check_equal "$label starts at login" "$(plutil -extract RunAtLoad raw -o - "$agent")" true
        check_equal "$label kept alive" "$(plutil -extract KeepAlive raw -o - "$agent")" true
        check_equal "$label log" "$(plutil -extract StandardErrorPath raw -o - "$agent")" \
            "$test_home/Library/Logs/tfii/$executable.log"
        check_contains "$label bootstrapped in the user's domain" "$(launchctl_calls)" \
            "bootstrap gui/$(id -u) $agent"
    done
    check "the window provider knows the option its LaunchAgent passes" \
        grep -q "ASK_FOR_PERMISSION_OPTION: &str = \"$ask_for_permission_option\"" \
        "$repository_root/products/provider-macos-windows/src/provider_values.rs"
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

# An install from before the option wrote a LaunchAgent without it.
test_an_upgrade_gives_the_window_provider_its_option() {
    new_home
    run_install >/dev/null
    fresh_snapshot=$(snapshot "$test_home")
    agent="$test_home/Library/LaunchAgents/$(identifier_for_executable "$provider_executable").plist"
    plutil -remove ProgramArguments.1 "$agent"
    check_equal "the earlier LaunchAgent has no option" \
        "$(plutil -extract ProgramArguments raw -o - "$agent")" 1
    run_install >/dev/null
    check_equal "the upgrade leaves what a fresh install leaves" "$(snapshot "$test_home")" "$fresh_snapshot"
}

# A browser starts its host again as soon as the daemon stops, so by then the
# new host has to be in place (WD6).
test_an_install_replaces_the_native_host_before_it_stops_the_daemon() {
    new_home
    run_install >/dev/null
    actions=$(run_install --dry-run)
    host_replaced=$(line_number_of "$actions" "would install $native_host_executable in")
    daemon_stopped=$(line_number_of "$actions" "would stop the LaunchAgent $(identifier_for_executable "$daemon_executable")")
    check "the host ($host_replaced) comes before the stop ($daemon_stopped)" \
        test "${host_replaced:-0}" -gt 0 -a "${host_replaced:-0}" -lt "${daemon_stopped:-0}"
}

line_number_of() {
    printf '%s\n' "$1" | grep -n -F "$2" | head -n 1 | cut -d : -f 1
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
    check_contains "an older grant to the panel is named" "$uninstall_output" "the panel's entry if there is"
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

test_the_signing_setup_makes_a_locked_keychain_only_codesign_may_use() {
    keychain=$(signing_keychain_in "$signing_home")
    check "the keychain is there" test -f "$keychain"
    check_equal "only its owner may read it" "$(stat -f %Lp "$keychain")" 600
    check_equal "it is locked" "$(signing_keychain_state "$signing_home")" locked
    check_equal "nothing else is left in its folder" "$(ls "$(dirname "$keychain")")" \
        "$(basename "$keychain")"
    check_equal "macOS is not told to search it" \
        "$(in_signing_home "$signing_home" security list-keychains -d user)" ""
    check_equal "no preference is written" "$(ls -A "$signing_home/Library/Preferences")" ""
    recorded=$(cat "$recorded_arguments")
    check_equal "what codesign was told to search" "$(tr -d ' ' <"$searched_by_codesign")" "\"$keychain\""
    check_contains "it locks by itself" "$recorded" "[set-keychain-settings] [-l] [-u] [-t] [300]"
    check_not_contains "no trust setting" "$recorded" trust
    check "its password is the one typed" open_keychain_directly "$signing_home" "$signing_password"
    check_equal "what may use the key" \
        "$(env HOME="$signing_home" "$scratch_root/signing/keychain-state" "$keychain" key)" \
        "may not be exported
signs for /usr/bin/codesign"
    close_keychain_directly "$signing_home"
}

test_the_signing_setup_keeps_the_key_private_while_it_works() {
    check_equal "the folder is its owner's alone" "$(head -n 1 "$seen_by_setup_signing")" "mode 700"
    check_equal "and each file in it" \
        "$(sed 1d "$seen_by_setup_signing" | grep '^mode' | sort -u)" "mode 600"
    check_equal "the key is written encrypted" "$(grep PRIVATE "$seen_by_setup_signing" | tr -d - | sort -u)" \
        "BEGIN ENCRYPTED PRIVATE KEY
END ENCRYPTED PRIVATE KEY"
}

# security reads a command of a limited length, and each of these characters
# takes two.
test_the_longest_signing_password_works_and_a_longer_one_is_refused() {
    new_home
    longest=$(printf '%200s' '' | tr ' ' '\\')
    if in_signing_home_at_a_terminal "x$longest" "$test_home" sh "$packaging_folder/setup-signing.sh"; then
        record_failure "a password of 201 characters was taken"
    fi
    check_contains "it says why" "$(cat "$signing_transcript")" "longer than 200 characters"
    in_signing_home_at_a_terminal "$longest
$longest" "$test_home" sh "$packaging_folder/setup-signing.sh" ||
        record_failure "a password of 200 characters was refused"
    check "its password is the one typed" open_keychain_directly "$test_home" "$longest"
    close_keychain_directly "$test_home"
}

# A setting for openssl, and variables of the names the setup uses.
test_the_signing_setup_is_not_changed_by_the_environment() {
    new_home
    in_signing_home_at_a_terminal "one
one" "$test_home" env OPENSSL_CONF="$scratch_root/no-such-file" chosen_password=planted \
        passing_password=planted signing_password=planted answer=planted \
        TFII_TEST_RECORD_ENVIRONMENT="$scratch_root/setup-environment" \
        sh "$signing_repository/packaging/macos/setup-signing.sh" ||
        record_failure "the setup failed"
    check "its password is the one typed" open_keychain_directly "$test_home" one
    close_keychain_directly "$test_home"
    check_contains "the environment was seen" "$(cat "$scratch_root/setup-environment")" "HOME="
    check_equal "passwords in it" \
        "$(grep -E '^(chosen_password|passing_password|signing_password|answer|OPENSSL_CONF)=' "$scratch_root/setup-environment")" ""

    new_home
    silent_programs="$scratch_root/silent-programs"
    mkdir -p "$silent_programs"
    printf '#!/bin/sh\nexit 0\n' >"$silent_programs/openssl"
    chmod +x "$silent_programs/openssl"
    sed "s|^certificate_maker=.*|certificate_maker=$silent_programs/openssl|" \
        "$packaging_folder/setup-signing.sh" >"$signing_repository/packaging/macos/setup-silent.sh"
    rm -rf "$(signing_keychain_in "$test_home")"
    if in_signing_home_at_a_terminal "one
one" "$test_home" sh "$signing_repository/packaging/macos/setup-silent.sh"; then
        record_failure "a setup with no random passwords succeeded"
    fi
    check_contains "it says why" "$(cat "$signing_transcript")" "made no random password"
    # The copies above name another openssl, so the real script is read.
    check_equal "the openssl the setup names" \
        "$(grep '^certificate_maker=' "$packaging_folder/setup-signing.sh")" "certificate_maker=/usr/bin/openssl"
}

test_the_signing_setup_finds_a_bad_folder_before_it_asks() {
    refuse_before_asking() {
        if in_signing_home_at_a_terminal "one
one" "$test_home" env TMPDIR="$3" sh "$packaging_folder/setup-signing.sh"; then
            record_failure "$1: the setup succeeded"
        fi
        check_contains "$1" "$(cat "$signing_transcript")" "$2"
        check_not_contains "$1: a password is asked for" "$(cat "$signing_transcript")" "new password: "
    }
    new_home
    refuse_before_asking "no temporary folder" "set TMPDIR" "$scratch_root/no-such-folder"
    printf 'a file\n' >"$test_home/Library/Keychains"
    refuse_before_asking "a file for a folder" "is not a folder you can write in" "$scratch_root"
    rm "$test_home/Library/Keychains"
    mkdir -p "$(signing_keychain_in "$test_home")"
    refuse_before_asking "a folder for a keychain" "Move it away" "$scratch_root"
    if in_signing_home_at_a_terminal "one" "$test_home" \
        sh "$signing_repository/packaging/macos/build-release.sh"; then
        record_failure "a build with a folder for a keychain succeeded"
    fi
    check_contains "the build says so too" "$(cat "$signing_transcript")" "move it away"
}

# security's own words are shown when the keychain cannot be made, unless they
# hold the password.
test_the_signing_setup_shows_why_no_keychain_is_made() {
    for refused_words in "planted reason" with-password; do
        new_home
        refusing_programs="$scratch_root/refusing-programs"
        mkdir -p "$refusing_programs"
        cat >"$refusing_programs/security" <<REFUSING
#!/bin/sh
if [ "$refused_words" = with-password ]; then echo "planted reason"; cat; else echo "$refused_words"; fi
exit 1
REFUSING
        chmod +x "$refusing_programs/security"
        if in_signing_home_at_a_terminal "one
one" "$test_home" env PATH="$refusing_programs:$PATH" sh "$packaging_folder/setup-signing.sh"; then
            record_failure "a setup with no keychain succeeded"
        fi
        check_contains "it says what failed" "$(cat "$signing_transcript")" "failed, so nothing was made"
        if [ "$refused_words" = with-password ]; then
            check_not_contains "words holding the password" "$(cat "$signing_transcript")" "create-keychain"
        else
            check_contains "and why" "$(cat "$signing_transcript")" "planted reason"
        fi
    done
}

# The stand ins write down what every program is given, and the compiler's
# writes down its environment too, so a password in either would be found.
test_a_build_signs_with_tfiis_own_certificate_and_locks_its_keychain() {
    : >"$seen_by_cargo"
    : >"$searched_by_codesign"
    built="$scratch_root/signed-by-build"
    check "the build finishes" build_with_the_signing_keychain "$signing_password" "$built"
    check_equal "the keychain is locked afterwards" "$(signing_keychain_state "$signing_home")" locked
    check_contains "it was asked for once, before compiling" \
        "$(cat "$signing_transcript")" "password of tfii's signing keychain"
    check_equal "questions asked" "$(grep -c "password of tfii's" "$signing_transcript")" 1
    # macOS 27 signs without this, and macOS 26 finds no identity.
    check_equal "what each codesign was told to search" \
        "$(tr -d ' ' <"$searched_by_codesign" | sort -u)" "\"$(signing_keychain_in "$signing_home")\""
    check_equal "the person's own list" "$(in_signing_home "$signing_home" security list-keychains -d user)" ""
    check_equal "temporary folders left" "$(ls "$signing_temporary")" ""
    check_equal "the keychain while it compiles" \
        "$(grep '^keychain ' "$seen_by_cargo" | sort -u)" "keychain locked"
    check_not_contains "the password in the compiler's environment" \
        "$(cat "$seen_by_cargo")" "$signing_password"
    check_not_contains "the password on the terminal" "$(cat "$signing_transcript")" "$signing_password"
    check_not_contains "the password on the setup's terminal" \
        "$(cat "$scratch_root/transcript-prepare-signing")" "$signing_password"
    in_signing_home "$signing_home" security help "planted $signing_password" >/dev/null 2>&1 || true
    check_equal "times the password was an argument, but for one planted" \
        "$(grep -c -F "$signing_password" "$recorded_arguments")" 1

    for executable in $command_line_executables; do
        signed_path=$(signed_artefact_in "$built/bin" "$executable")
        identifier=$(identifier_for_executable "$executable")
        requirement=$(designated_requirement "$signed_path")
        check_contains "$executable is known by its identifier and certificate" "$requirement" \
            "identifier \"$identifier\" and certificate leaf = H\""
        check "$executable has the hardened runtime" has_hardened_runtime "$signed_path"
    done
    # The certificate alone decides it, so the next build keeps the grants.
    assemble_with_the_signing_keychain "$signing_password" "" "$scratch_root/signed-again" >/dev/null ||
        record_failure "a second release could not be signed"
    for grant_holder in "bin/$provider_executable.app" "$panel_bundle_name"; do
        check_equal "$grant_holder is the same to macOS after a rebuild" \
            "$(designated_requirement "$scratch_root/signed-again/$grant_holder")" \
            "$(designated_requirement "$built/$grant_holder")"
    done

    new_home
    install_output=$(in_test_home sh "$packaging_folder/install.sh" --from "$built" --no-link-command </dev/null) ||
        record_failure "the release was not installed"
    check_not_contains "it is not called ad hoc" "$install_output" "ad hoc"
}

# A release signed with tfii's certificate, in which the window provider and
# the command line are a small program that says one hello and prints the
# answer. The daemon and the native host are the real ones, asking macOS.
test_a_signed_release_knows_its_own_programs() {
    cat >"$scratch_root/say-hello.c" <<'SAY_HELLO'
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>
int main(int count, char **arguments) {
    struct sockaddr_un place = {.sun_family = AF_UNIX};
    int connection = socket(AF_UNIX, SOCK_STREAM, 0);
    char letter = 0;
    if (count != 3 || strlen(arguments[1]) >= sizeof place.sun_path) return 2;
    strcpy(place.sun_path, arguments[1]);
    if (connect(connection, (struct sockaddr *)&place, sizeof place) != 0) return 3;
    dprintf(connection, "%s\n", arguments[2]);
    while (letter != '\n' && read(connection, &letter, 1) == 1) putchar(letter);
    return 0;
}
SAY_HELLO
    peers="$scratch_root/peers"
    mkdir -p "$peers"
    cc -o "$peers/$provider_executable" "$scratch_root/say-hello.c" ||
        fail "the program that says hello could not be built"
    cp "$peers/$provider_executable" "$peers/$command_line_executable"
    cp "$executables_source/$daemon_executable" "$executables_source/$native_host_executable" "$peers/"
    signed_release="$scratch_root/signed-peers"
    (executables_source=$peers && assemble_with_the_signing_keychain "$signing_password" "" "$signed_release") \
        >/dev/null || record_failure "the release could not be signed"

    # The certificate alone is missing.
    imitation="$scratch_root/imitation"
    cp "$peers/$provider_executable" "$imitation"
    codesign --force --sign - --identifier "$(identifier_for_executable "$provider_executable")" "$imitation" 2>/dev/null

    # A socket's path has room for no more than a short home folder.
    daemon_home=$(mktemp -d /tmp/tfii-signed.XXXXXX)
    daemon_process=
    trap '[ -z "$daemon_process" ] || kill "$daemon_process" 2>/dev/null; rm -rf "$daemon_home"' EXIT
    trap 'exit 129' HUP
    trap 'exit 130' INT
    trap 'exit 143' TERM
    mkfifo "$daemon_home/log"
    HOME="$daemon_home" "$(program_in "$signed_release/bin" "$daemon_executable")" \
        2>"$daemon_home/log" >/dev/null &
    daemon_process=$!
    # The first line comes once the daemon listens, or the log ends.
    exec 3<"$daemon_home/log"
    IFS= read -r daemon_started <&3 || true
    check_contains "the signed daemon says it checks" "$daemon_started" \
        '"provider_programs":"signature_checked"'

    signed_provider=$(program_in "$signed_release/bin" "$provider_executable")
    signed_command_line=$(program_in "$signed_release/bin" "$command_line_executable")
    check_contains "the program for the id" \
        "$(say_hello_as_provider "$signed_provider" macos-windows)" '"role":"provider"'
    check_contains "tfii's program for another id" \
        "$(say_hello_as_provider "$signed_provider" browser-bridge)" role_not_permitted
    check_contains "a program of tfii's that is no provider" \
        "$(say_hello_as_provider "$signed_command_line" macos-windows)" role_not_permitted
    check_contains "the right identifier without the certificate" \
        "$(say_hello_as_provider "$imitation" macos-windows)" role_not_permitted
    check_contains "any program as a consumer" "$(say_hello "$imitation" \
        '{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"packaging-test"}')" \
        '"role":"consumer"'

    # As Firefox starts it: its manifest, named after the host, and the add-on.
    bridge_values="$repository_root/products/browser-bridge/bridge-values.json"
    manifest="$daemon_home/$(plutil -extract native_host_name raw -o - "$bridge_values").json"
    add_on=$(plutil -extract firefox_extension_id raw -o - "$bridge_values")
    if host_log=$(HOME="$daemon_home" "$signed_release/bin/$native_host_executable" \
        "$manifest" "$add_on" </dev/null 2>&1); then
        record_failure "a signed native host ran for a shell"
    fi
    check_contains "the signed host says why" "$host_log" '"category":"browser_not_recognised"'
    host_log=$(HOME="$daemon_home" "$peers/$native_host_executable" \
        "$manifest" "$add_on" </dev/null 2>&1) || true
    check_contains "one without a certificate runs as before" "$host_log" \
        '"browser_signature_checked":false'
}

say_hello() {
    "$1" "$daemon_home/Library/Application Support/tfii/socket/tfiid.sock" \
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"hello\",\"params\":$2}"
}

say_hello_as_provider() {
    say_hello "$1" "{\"role\":\"provider\",\"protocol\":{\"major\":0,\"minor\":1},\"provider_id\":\"$2\",\"display_name\":\"Test\",\"instance_label\":\"Test\",\"can_focus\":true,\"kinds\":[{\"kind\":\"test.thing\",\"continuity\":\"session\"}]}"
}

test_the_signing_keychain_is_locked_when_signing_fails_or_is_stopped() {
    for codesign_ending in fails:1 HUP:129 INT:130 QUIT:131 TERM:143; do
        for second_interrupt in no yes; do
            assembly_status=0
            assemble_with_the_signing_keychain "$signing_password" "${codesign_ending%:*}" \
                "$scratch_root/never-signed" "$second_interrupt" >/dev/null || assembly_status=$?
            ending="${codesign_ending%:*}, interrupted while cleaning up: $second_interrupt"
            check_equal "how it ends at $ending" "$assembly_status" "${codesign_ending#*:}"
            check_equal "the keychain at $ending" "$(signing_keychain_state "$signing_home")" locked
            check_equal "temporary folders left at $ending" "$(ls "$signing_temporary")" ""
            # Locked again here, so that one failure is not counted twice.
            close_keychain_directly "$signing_home"
        done
    done
}

test_a_wrong_signing_password_stops_a_build_before_it_compiles() {
    : >"$seen_by_cargo"
    if build_with_the_signing_keychain "not it" "$scratch_root/never-built"; then
        record_failure "a build with a wrong password succeeded"
    fi
    check_contains "it says why" "$(cat "$signing_transcript")" "could not be unlocked"
    check_equal "nothing was compiled" "$(cat "$seen_by_cargo")" ""
    check_equal "the keychain" "$(signing_keychain_state "$signing_home")" locked

    kept="$scratch_root/kept-assembly"
    ditto "$release_folder" "$kept"
    before=$(snapshot "$kept")
    if assemble_with_the_signing_keychain "not it" "" "$kept" >/dev/null; then
        record_failure "an assembly with a wrong password succeeded"
    fi
    check_equal "the earlier assembly is kept" "$(snapshot "$kept")" "$before"
}

test_a_damaged_signing_keychain_is_named_and_nothing_else_is_said() {
    new_home
    mkdir -p "$test_home/Library/Keychains"
    : >"$(signing_keychain_in "$test_home")"
    if in_signing_home_at_a_terminal "one" "$test_home" \
        sh "$signing_repository/packaging/macos/build-release.sh" --output "$scratch_root/never-built"; then
        record_failure "a build with a damaged keychain succeeded"
    fi
    check_contains "it says why" "$(cat "$signing_transcript")" "could not be unlocked"
    check_not_contains "security's own words" "$(cat "$signing_transcript")" "SecKeychain"
}

test_a_build_with_no_terminal_to_ask_in_stops_before_it_compiles() {
    : >"$seen_by_cargo"
    if build_output=$(in_signing_home "$signing_home" \
        sh "$signing_repository/packaging/macos/build-release.sh" </dev/null 2>&1); then
        record_failure "a build with nowhere to ask succeeded"
    fi
    check_contains "it says why" "$build_output" "no terminal to ask in"
    check_equal "nothing was compiled" "$(cat "$seen_by_cargo")" ""
}

test_a_named_identity_wins_over_the_signing_keychain() {
    : >"$recorded_arguments"
    in_signing_home "$signing_home" sh "$signing_repository/packaging/macos/build-release.sh" \
        --identity - --output "$scratch_root/named-identity" </dev/null >/dev/null ||
        record_failure "an ad hoc build with the keychain there failed"
    check_equal "no keychain is touched" "$(grep -c '^security' "$recorded_arguments")" 0
    check_contains "signed ad hoc" "$(cat "$recorded_arguments")" \
        "codesign [--force] [--options] [runtime] [--sign] [-] [--identifier]"
    check_not_contains "no keychain is named" "$(cat "$recorded_arguments")" "[--keychain]"
}

# security and codesign stand in here and never reach the real ones, so no
# keychain of this Mac's is asked about.
test_without_the_setup_a_build_signs_as_it_always_has() {
    new_home
    closed_programs="$scratch_root/closed-programs"
    closed_calls="$scratch_root/closed-calls"
    mkdir -p "$closed_programs"
    for closed_program in security codesign; do
        cat >"$closed_programs/$closed_program" <<CLOSED
#!/bin/sh
printf '$closed_program' >>"$closed_calls"
printf ' [%s]' "\$@" >>"$closed_calls"
printf '\n' >>"$closed_calls"
[ $closed_program = security ] && printf '%s\n' "\${TFII_TEST_IDENTITIES:-}"
CLOSED
        chmod +x "$closed_programs/$closed_program"
    done
    : >"$closed_calls"
    : >"$seen_by_cargo"
    build_without_the_setup() {
        in_signing_home "$test_home" env PATH="$closed_programs:$signing_programs:$PATH" \
            TFII_TEST_IDENTITIES="$1" sh "$signing_repository/packaging/macos/build-release.sh" \
            --output "$scratch_root/closed-release" </dev/null 2>&1
    }
    if build_output=$(build_without_the_setup ""); then
        record_failure "a build with no certificate at all succeeded"
    fi
    check_contains "the certificate looked for" "$build_output" "named 'The Front Buttons Signing'"
    check_contains "the setup is offered" "$build_output" "mise run signing:setup"
    check_contains "and its script" "$build_output" "sh packaging/macos/setup-signing.sh"
    check_contains "and ad hoc" "$build_output" "--identity -"
    check_equal "nothing was compiled" "$(cat "$seen_by_cargo")" ""

    # The stand in signs nothing, so the assembly's own check then fails; what
    # matters is what was asked of it, with no password asked for.
    build_output=$(build_without_the_setup '  1) 0 "The Front Buttons Signing"') || true
    check_not_contains "no password is asked for" "$build_output" "password of tfii's"
    check_equal "security is only asked for identities" \
        "$(grep '^security' "$closed_calls" | sort -u)" "security [find-identity] [-p] [codesigning]"
    check_equal "the first thing signed" "$(grep '^codesign \[--force\]' "$closed_calls" | head -n 1)" \
        "codesign [--force] [--options] [runtime] [--sign] [The Front Buttons Signing] [--identifier] [$(identifier_for_executable "$native_host_executable")] [$scratch_root/closed-release/bin/$native_host_executable]"
}

# An app folder that looks like a browser made from Firefox. What a stand in
# codesign says of it is in its file `signature`, since a Developer ID cannot be
# made here; `altered` in it makes the check of it fail.
make_browser() {
    made_app="$scratch_root/$1.app"
    rm -rf "$made_app"
    mkdir -p "$made_app/Contents/Resources" "$made_app/Contents/MacOS"
    touch "$made_app/Contents/Resources/application.ini" "$made_app/Contents/MacOS/XUL"
    plutil -create xml1 "$made_app/Contents/Info.plist"
    plutil -insert CFBundleName -string "$2" "$made_app/Contents/Info.plist"
    plutil -insert CFBundleURLTypes -json '[{"CFBundleURLSchemes":["http","https"]}]' \
        "$made_app/Contents/Info.plist"
    describe_signature org.example.fork ABCDE12345 >"$made_app/signature"
    mkdir -p "$signing_home/Library/Application Support/Firefox" "$scratch_root/developer-id"
    cat >"$scratch_root/developer-id/codesign" <<'DEVELOPER_ID'
#!/bin/sh
for app in "$@"; do :; done
case $1 in
    --display)
        case $* in
            *' --entitlements '*) cat "$app/entitlements" 2>/dev/null || true ;;
            *' --architecture x86_64 '*) cat "$app/signature-x86_64" >&2 2>/dev/null || cat "$app/signature" >&2 ;;
            *) cat "$app/signature" >&2 ;;
        esac
        ;;
    --verify)
        [ ! -d "$app" ] || printf '%s\n' "$*" >"$app/asked"
        [ ! -e "$app/altered" ]
        ;;
esac
DEVELOPER_ID
    # As before macOS 26, where a complaint is given as output.
    cat >"$scratch_root/developer-id/plutil" <<'OLDER_PLUTIL'
#!/bin/sh
exec /usr/bin/plutil "$@" 2>&1
OLDER_PLUTIL
    chmod +x "$scratch_root/developer-id/codesign" "$scratch_root/developer-id/plutil"
}

describe_signature() {
    cat <<SIGNATURE
Executable=/Applications/Fork.app/Contents/MacOS/fork
Identifier=$1
CodeDirectory v=20500 size=927 flags=0x10000(runtime) hashes=18+7 location=embedded
Authority=Developer ID Application: Example Maker ($2)
Authority=Developer ID Certification Authority
Authority=Apple Root CA
TeamIdentifier=$2
SIGNATURE
}

added_list="$signing_repository/packaging/macos/added-browsers.txt"

# Adds the app made last, giving each line of $1 as an answer. Its signature is
# what the stand in says, or macOS's own answer when $2 is `real`.
add_made_browser() {
    codesign_folder="$scratch_root/developer-id:"
    [ "${2:-}" != real ] || codesign_folder=
    in_signing_home_at_a_terminal "$1" "$signing_home" \
        env PATH="$codesign_folder$PATH" \
        sh "$signing_repository/packaging/macos/browsers.sh" add ${3-"$made_app"}
}

check_not_added() {
    if add_made_browser yes "${3:-}"; then
        record_failure "$1: it was added"
    fi
    check_contains "$1" "$(cat "$signing_transcript")" "$2"
    check "$1: nothing is kept" test ! -e "$added_list"
}

test_a_browser_is_added_once_a_person_says_yes() {
    make_browser "A Fork" "Example Fork"
    if add_made_browser no; then
        record_failure "it was added after a no"
    fi
    check "a no keeps nothing" test ! -e "$added_list"
    if in_signing_home "$signing_home" env PATH="$scratch_root/developer-id:$PATH" \
        sh "$signing_repository/packaging/macos/browsers.sh" add "$made_app" </dev/null >/dev/null 2>&1; then
        record_failure "it was added with no one to ask"
    fi
    # As Terminal writes a file dragged into it.
    dragged=$(printf '%s' "$made_app" | sed 's/ /\\ /g')
    check "it is added after a yes" add_made_browser "$dragged 
yes" "" ""
    rm "$added_list"
    check "a quoted path is taken" add_made_browser "'$made_app'
yes" "" ""
    check_contains "who signed it" "$(cat "$signing_transcript")" \
        "It is signed by:   Example Maker (ABCDE12345)"
    check_contains "what it calls itself" "$(cat "$signing_transcript")" '"Example Fork"'
    check_equal "what is kept" "$(cat "$added_list")" "firefox ABCDE12345 org.example.fork"
    check "adding it again changes nothing" add_made_browser yes
    check_not_contains "and asks nothing" "$(cat "$signing_transcript")" "Type yes"
    check_contains "it is listed" \
        "$(in_signing_home "$signing_home" sh "$signing_repository/packaging/macos/browsers.sh" list)" \
        "org.example.fork, signed by team ABCDE12345"
    in_signing_home "$signing_home" sh "$signing_repository/packaging/macos/browsers.sh" \
        remove org.example.fork >/dev/null || record_failure "it could not be taken out"
    check_equal "what is kept once it is taken out" "$(cat "$added_list")" ""
    rm -f "$added_list"
}

test_a_crafted_name_cannot_change_what_is_shown() {
    make_browser crafted "$(printf 'Firefox"\n  It is signed by:   Mozilla Corporation\n\033[2A\342\200\256x')"
    check "it is added" add_made_browser yes
    check_equal "lines that say who signed it" \
        "$(grep -c '^  It is signed by:' "$signing_transcript")" 1
    check_not_contains "a name shown whole needs no word about it" "$(cat "$signing_transcript")" "not shown here"
    check_equal "characters that could hide or move text" \
        "$(LC_ALL=C tr -d '\r\n -~' <"$signing_transcript" | wc -c | tr -d ' ')" 0
    rm -f "$added_list"

    describe_signature org.example.fork ABCDE12345 | sed 's/Example Maker/例/' >"$made_app/signature"
    check "a maker's name in other letters" add_made_browser yes
    check_contains "it says to go by the team" "$(cat "$signing_transcript")" "Its team is ABCDE12345"
    rm -f "$added_list"

    # A line break in what codesign prints before the certificate's own line.
    { printf 'Authority=Developer ID Application: Mozilla Corporation (43AQ936H96)\n'
        describe_signature org.example.fork ABCDE12345; } >"$made_app/signature"
    check_not_added "a second signer's line" "not signed with a Developer ID"
}

test_what_is_not_a_browser_someone_vouches_for_is_not_added() {
    make_browser refused Refused
    touch "$made_app/altered"
    check_not_added "an app altered since it was signed" "not as its maker signed it"
    rm "$made_app/altered"
    sed 's/runtime/none/' "$made_app/signature" >"$scratch_root/described" && cp "$scratch_root/described" "$made_app/signature"
    check_not_added "no hardened runtime" "without the hardened runtime"
    describe_signature org.example.fork ABCDE12345 | sed 's/Example Maker/A" or anchor apple/' >"$made_app/signature"
    check_not_added "a maker's name that would change the question" "tfii does not take"
    describe_signature org.example.fork ABCDE12345 >"$made_app/signature"
    printf '%s' com.apple.security.get-task-allow >"$made_app/entitlements"
    check_not_added "one that lets a debugger in" "put their own code in it"
    printf '%s %s' com.apple.security.cs.allow-dyld-environment-variables \
        com.apple.security.cs.disable-library-validation >"$made_app/entitlements"
    check_not_added "one that lets a library in" "put their own code in it"
    rm "$made_app/entitlements"
    sed 's/runtime/none/' "$made_app/signature" >"$made_app/signature-x86_64"
    check_not_added "one processor's part without the hardened runtime" "without the hardened runtime"
    rm "$made_app/signature-x86_64"
    describe_signature 'org.example" or anchor apple' ABCDE12345 >"$made_app/signature"
    check_not_added "an identifier that would change the question" "tfii does not take"
    describe_signature org.example.fork ABCDE12345 >"$made_app/signature"

    rm "$made_app/Contents/MacOS/XUL"
    check_not_added "made from neither" "not made from Firefox or Chromium"
    plutil -insert CrProductDirName -string Vivaldi "$made_app/Contents/Info.plist"
    check_not_added "one that would never find tfii" "a folder of its own (Vivaldi)"
    plutil -replace CFBundleURLTypes -json '[{"CFBundleURLSchemes":["ssh"]}]' "$made_app/Contents/Info.plist"
    check_not_added "a terminal" "not a browser"

    # macOS's own answers from here.
    make_browser refused Refused
    cp "$executables_source/$command_line_executable" "$made_app/Contents/MacOS/refused"
    codesign --remove-signature "$made_app/Contents/MacOS/refused"
    plutil -insert CFBundleExecutable -string refused "$made_app/Contents/Info.plist"
    rm "$made_app/signature" "$made_app/Contents/MacOS/XUL"
    check_not_added "an unsigned app" "not signed" real
    codesign --force --sign - --options runtime "$made_app" 2>/dev/null
    check_not_added "an app signed ad hoc" "not signed with a Developer ID" real
    # Read only, where there is one: a real Developer ID, through every check.
    if [ -d /Applications/Firefox.app ]; then
        made_app=/Applications/Firefox.app
        check "Firefox needs no adding" add_made_browser yes real
        check_contains "and it says so" "$(cat "$signing_transcript")" "always allowed"
    fi
}

test_a_list_with_anything_else_in_it_stops_the_build() {
    nine=$(for number in 1 2 3 4 5 6 7 8 9; do echo "firefox ABCDE12345 org.example.$number"; done)
    for bad_list in 'firefox ABCDE12345 a" or anchor apple' 'firefox abcde12345 org.example' \
        'safari ABCDE12345 org.example' 'firefox ABCDE12345 org.example extra' "firefox ABCDE12345 org.example

firefox ABCDE12345 org.other" "$nine"; do
        printf '%s\n' "$bad_list" >"$added_list"
        : >"$seen_by_cargo"
        # Also for an ad hoc build, which asks nothing.
        if refused_output=$(in_signing_home "$signing_home" \
            sh "$signing_repository/packaging/macos/build-release.sh" --identity - \
            --output "$scratch_root/never-written-list" </dev/null 2>&1); then
            record_failure "a build took the list [$bad_list]"
        fi
        check_contains "[$bad_list] is named" "$refused_output" "browser:"
        check_equal "nothing was compiled for [$bad_list]" "$(cat "$seen_by_cargo")" ""
    done
    rm -f "$added_list"
}

# The compiler stands in, so a small program stands for the native host it
# makes: it prints the browsers it was built with, as the real one does.
test_a_build_asks_about_added_browsers_only_when_they_are_new() {
    cp "$signing_target/release/$native_host_executable" "$scratch_root/kept-host"
    cp "$signing_programs/cargo" "$scratch_root/kept-cargo"
    cat >>"$signing_programs/cargo" <<'BUILT_HOST'
{
    printf 'char browsers[] = {'
    printf '%s\0' "$TFII_ADDED_BROWSERS" | xxd -i
    printf '}; int puts(const char *); int main(void) { return puts(browsers) < 0; }\n'
} | cc -x c -o "$CARGO_TARGET_DIR/release/tfii-browser-native-host" -
BUILT_HOST
    installed_folder="$signing_home/Library/Application Support/tfii/bin"
    mkdir -p "$installed_folder"
    installed_host="$installed_folder/$native_host_executable"
    built="$scratch_root/with-browsers"
    printf 'firefox ABCDE12345 org.example.fork\n' >"$added_list"
    build_answering() {
        : >"$seen_by_cargo"
        build_with_the_signing_keychain "$signing_password
$1" "$built"
    }
    check_asked_and_stopped() {
        if build_answering no; then
            record_failure "$1: it built after a no"
        fi
        check_contains "$1: it asks" "$(cat "$signing_transcript")" "org.example.fork, signed by team ABCDE12345"
        check_contains "$1: it says what to compare" "$(cat "$signing_transcript")" "as mise run browser:add showed it"
        check_equal "$1: nothing was compiled" "$(cat "$seen_by_cargo")" ""
    }

    check_asked_and_stopped "nothing installed"
    check "it builds after a yes" build_answering yes
    check_equal "the browsers in the signed host" \
        "$("$built/bin/$native_host_executable" added-browsers)" "$(cat "$added_list")"

    # A program that claims the same list, but not signed with the certificate.
    cp "$signing_target/release/$native_host_executable" "$installed_host"
    codesign --force --options runtime --sign - \
        --identifier "$(identifier_for_executable "$native_host_executable")" "$installed_host" 2>/dev/null
    check_asked_and_stopped "a host signed by no one"
    # One of tfii's own programs, but another, that claims the same list.
    cp "$signing_target/release/$command_line_executable" "$scratch_root/kept-client"
    cp "$signing_target/release/$native_host_executable" "$signing_target/release/$command_line_executable"
    check "a client that claims a list builds" build_answering yes
    cp "$scratch_root/kept-client" "$signing_target/release/$command_line_executable"
    cp "$built/bin/$command_line_executable" "$installed_host"
    check_asked_and_stopped "another of tfii's programs"

    cp "$built/bin/$native_host_executable" "$installed_host"
    check "the installed list builds" build_answering unused
    check_not_contains "and is not asked about" "$(cat "$signing_transcript")" "Type yes"
    check_contains "but is shown" "$(cat "$signing_transcript")" "org.example.fork, signed by team ABCDE12345"
    printf 'chromium KL8N8XSYF4 com.brave.Browser\n' >>"$added_list"
    check_asked_and_stopped "one more browser"

    # With a certificate that needs no password, and no terminal.
    cat >"$scratch_root/developer-id/security" <<'IDENTITIES'
#!/bin/sh
echo '  1) 0123456789ABCDEF0123456789ABCDEF01234567 "Stand In"'
IDENTITIES
    chmod +x "$scratch_root/developer-id/security"
    : >"$seen_by_cargo"
    if refused_output=$(in_signing_home "$signing_home" env PATH="$scratch_root/developer-id:$PATH" \
        sh "$signing_repository/packaging/macos/build-release.sh" --identity "Stand In" \
        --output "$built" </dev/null 2>&1); then
        record_failure "a new list was built with no one to ask"
    fi
    check_contains "it says why" "$refused_output" "no terminal to ask about them in"
    check_equal "nothing was compiled" "$(cat "$seen_by_cargo")" ""
    rm "$scratch_root/developer-id/security"

    # No browsers added, though the environment names one: as ever.
    rm "$added_list"
    TFII_ADDED_BROWSERS="firefox ABCDE12345 org.planted"
    export TFII_ADDED_BROWSERS
    check "a build with none" build_answering unused
    unset TFII_ADDED_BROWSERS
    check_not_contains "it asks nothing" "$(cat "$signing_transcript")" "yes"
    check_equal "it says only what it always has" \
        "$(grep -v '^make-app-icon: \|^build-release: \|^assemble-release: \|replacing existing signature' "$signing_transcript" | tr -d '\r' | sed '/^$/d')" \
        "password of tfii's signing keychain: "
    check_equal "the host has none" "$("$built/bin/$native_host_executable" added-browsers)" ""

    cp "$scratch_root/kept-host" "$signing_target/release/$native_host_executable"
    cp "$scratch_root/kept-cargo" "$signing_programs/cargo"
    rm -rf "$signing_home/Library/Application Support"
}

# What macOS is asked of the app, and the answers and signatures that must not do.
test_a_browser_is_held_to_its_makers_developer_id() {
    make_browser asked Asked
    for answer in y "" "yes please"; do
        check_answer_adds_nothing "$answer"
    done
    check_equal "what macOS was asked" "$(cat "$made_app/asked")" "--verify --strict -R =anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists and certificate leaf[field.1.2.840.113635.100.6.1.13] exists and certificate leaf[subject.OU] = \"ABCDE12345\" and (identifier \"org.example.fork\") and certificate leaf[subject.CN] = \"Developer ID Application: Example Maker (ABCDE12345)\" $made_app"
    describe_signature org.example.fork "not set" >"$made_app/signature"
    check_not_added "no team" "tfii does not take"

    # Brave reads Chrome's folder, though its Info.plist names its own.
    make_browser Brave Brave
    rm "$made_app/Contents/MacOS/XUL"
    plutil -insert CrProductDirName -string "$(printf 'Own\033[2AFolder')" "$made_app/Contents/Info.plist"
    check_not_added "a crafted folder name" "(Own?[2AFolder)"
    describe_signature com.brave.Browser KL8N8XSYF4 >"$made_app/signature"
    chrome_folder="$signing_home/Library/Application Support/Google/Chrome"
    if add_made_browser no; then
        record_failure "Brave was added after a no"
    fi
    check "a no makes no folder" test ! -e "$chrome_folder"
    check_contains "the folder is asked about" "$(cat "$signing_transcript")" "Saying yes also makes it"
    touch "$signing_home/Library/Application Support/Google"
    if add_made_browser yes; then
        record_failure "Brave was added with nowhere to look"
    fi
    check_contains "a folder that cannot be made" "$(cat "$signing_transcript")" "so nothing was added"
    check "it keeps nothing" test ! -e "$added_list"
    rm "$signing_home/Library/Application Support/Google"
    check "Brave is added" add_made_browser yes
    check "with the folder it looks in" test -d "$chrome_folder"
    check_equal "as made from Chromium" "$(cat "$added_list")" "chromium KL8N8XSYF4 com.brave.Browser"
    rm -f "$added_list"
}

check_answer_adds_nothing() {
    if add_made_browser "$1"; then
        record_failure "the answer [$1] added it"
    fi
    check "the answer [$1] keeps nothing" test ! -e "$added_list"
}

# The stand in compiler does nothing here, as cargo would if it missed a change.
test_a_host_built_without_the_added_browsers_is_not_signed() {
    printf 'firefox ABCDE12345 org.example.fork\n' >"$added_list"
    if build_with_the_signing_keychain "$signing_password
yes" "$scratch_root/never-with-browsers"; then
        record_failure "a host without them was signed"
    fi
    check_contains "it says why" "$(cat "$signing_transcript")" "so nothing was signed"
    check "nothing is assembled" test ! -e "$scratch_root/never-with-browsers"
    rm -f "$added_list"
}

test_a_second_signing_setup_is_refused_and_changes_nothing() {
    before=$(snapshot "$signing_home")
    if in_signing_home_at_a_terminal "another
another" "$signing_home" sh "$packaging_folder/setup-signing.sh"; then
        record_failure "a second setup succeeded"
    fi
    check_contains "it says why" "$(cat "$signing_transcript")" "already there"
    check_contains "it covers one left half made" "$(cat "$signing_transcript")" "cut short"
    check_not_contains "it asks nothing" "$(cat "$signing_transcript")" "new password"
    check_equal "the home folder is as it was" "$(snapshot "$signing_home")" "$before"
}

test_a_signing_setup_that_does_not_finish_leaves_nothing() {
    new_home
    before=$(snapshot "$test_home")
    refuse_setup() {
        refused_description=$1
        expected_words=$2
        codesign_ending=$3
        if in_signing_home_at_a_terminal "$4" "$test_home" env TFII_TEST_CODESIGN="$codesign_ending" \
            TFII_TEST_SECOND_INTERRUPT="${5:-no}" \
            TMPDIR="$scratch_root/setup-temporary" sh -c 'trap : INT QUIT; sh "$1"; ended=$?; stty -a; exit "$ended"' \
            sh "$packaging_folder/setup-signing.sh"; then
            record_failure "$refused_description: the setup succeeded"
        fi
        check_contains "$refused_description" "$(cat "$signing_transcript")" "$expected_words"
        check_not_contains "$refused_description: the terminal hides what is typed" \
            "$(cat "$signing_transcript")" " -echo "
        check "$refused_description: no keychain is left" \
            test ! -e "$(signing_keychain_in "$test_home")"
        check_equal "$refused_description: no temporary folder is left" \
            "$(ls -A "$scratch_root/setup-temporary")" ""
    }
    mkdir -p "$scratch_root/setup-temporary"
    refuse_setup "two different passwords" "not the same" "" "one
two"
    refuse_setup "no password" "nothing was entered" "" ""
    refuse_setup "stopped at the question" "new password: " "" INTERRUPT
    refuse_setup "quit at the question" "new password: " "" QUIT
    check_equal "the home folder is as it was" "$(snapshot "$test_home")" "$before"
    refuse_setup "a certificate that does not sign" "signing with the certificate failed" fails "one
one"
    for stopping_signal in HUP INT QUIT TERM; do
        for second_interrupt in no yes; do
            refuse_setup "$stopping_signal part way, interrupted again: $second_interrupt" \
                "making its keychain" "$stopping_signal" "one
one" "$second_interrupt"
            rm -rf "$scratch_root/setup-temporary" "$(signing_keychain_in "$test_home")"
            mkdir -p "$scratch_root/setup-temporary"
        done
    done
    if in_signing_home "$test_home" sh "$packaging_folder/setup-signing.sh" </dev/null >/dev/null 2>&1; then
        record_failure "a setup with no terminal succeeded"
    fi
}

test_uninstall_keeps_and_names_the_signing_keychain() {
    new_home
    keychain=$(signing_keychain_in "$test_home")
    check_not_contains "it is not named when it is not there" "$(run_uninstall)" "$keychain"
    mkdir -p "$(dirname "$keychain")"
    printf 'kept\n' >"$keychain"
    check_contains "it is named" "$(run_uninstall)" "kept $keychain"
    check_equal "it is kept" "$(cat "$keychain")" kept
}

# The first line the compiler's flags are on, one flag on a line.
flags_given_to_cargo() {
    sed -n 's/^CARGO_ENCODED_RUSTFLAGS=//p' "$seen_by_cargo" | sort -u | tr '\037' '\n'
}

test_a_build_leaves_the_builders_folders_out() {
    : >"$seen_by_cargo"
    built="$scratch_root/built-without-paths"
    check "the build finishes" build_with_the_signing_keychain "$signing_password" "$built"
    expected_flags="-D
warnings
--remap-path-prefix=$signing_home=/home
--remap-path-prefix=$signing_home/.cargo=/cargo
--remap-path-prefix=$signing_home/.rustup=/rustup
--remap-path-prefix=$signing_target=/target
--remap-path-prefix=$signing_repository=/tfii"
    check_equal "the compiler's flags" "$(flags_given_to_cargo)" "$expected_flags"
    check_equal "what it was built from" "$(cat "$built/$release_source_name")" "no commit"
    planted_program="$signing_target/release/$command_line_executable"
    for builders_folder in "$signing_home" "$signing_repository"; do
        cp "$executables_source/$command_line_executable" "$planted_program"
        printf '%s/planted.rs' "$builders_folder" >>"$planted_program"
        if build_with_the_signing_keychain "$signing_password" "$scratch_root/never-with-paths"; then
            record_failure "a program holding $builders_folder was signed"
        fi
        check_contains "it says why" "$(cat "$signing_transcript")" "so nothing was signed"
    done
    check "nothing is assembled" test ! -e "$scratch_root/never-with-paths"
    cp "$executables_source/$command_line_executable" "$planted_program"
}

# The names hold what a shell or cargo could divide or expand, and one is
# reached through a link. A second call changes nothing, so that cargo does
# not build everything again.
test_the_compilers_flags_hold_any_folder_name() {
    awkward="$scratch_root/a folder * with 'quotes' = signs"
    mkdir -p "$awkward/repository" "$awkward/home"
    ln -s "$awkward/home" "$awkward/linked"
    flags=$(
        HOME="$awkward/linked"
        RUSTFLAGS="-D warnings"
        CARGO_TARGET_DIR=relative
        unset CARGO_HOME RUSTUP_HOME CARGO_ENCODED_RUSTFLAGS
        . "$repository_root/shared/rust/remap-builder-paths.sh"
        cd "$awkward/repository"
        remap_builder_paths "$awkward/repository"
        first_flags=$CARGO_ENCODED_RUSTFLAGS
        remap_builder_paths "$awkward/repository"
        [ "$first_flags" = "$CARGO_ENCODED_RUSTFLAGS" ] || printf 'changed the second time\n'
        printf '%s\n' "$CARGO_ENCODED_RUSTFLAGS" | tr '\037' '\n'
    )
    check_equal "the flags" "$flags" "-D
warnings
--remap-path-prefix=$awkward/home=/home
--remap-path-prefix=$awkward/linked=/home
--remap-path-prefix=$awkward/linked/.cargo=/cargo
--remap-path-prefix=$awkward/linked/.rustup=/rustup
--remap-path-prefix=$awkward/repository=/tfii"
}

# The package for Homebrew (T81). It is made in a copy of this repository with
# a commit and a tag of its own, from a release signed with the test's
# certificate, and installed by a stand in for Homebrew that does what the
# formula says. The extension is a stand in, as building it needs Node.js.
package_scratch="$scratch_root/package"
package_repository="$package_scratch/repository"
package_extension="$package_scratch/extension"
package_programs="$package_scratch/programs"
signed_release="$package_scratch/signed-release"
packages_made="$package_scratch/made"
package_version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$repository_root/Cargo.toml" | head -n 1)
cargo_home=${CARGO_HOME:-$HOME/.cargo}
rustup_home=${RUSTUP_HOME:-$HOME/.rustup}

in_package_repository() {
    git -C "$package_repository" -c user.name=example -c user.email=example@example.org \
        -c commit.gpgsign=false -c tag.gpgsign=false -c core.hooksPath=/dev/null "$@"
}

prepare_package() {
    mkdir -p "$package_repository" "$package_extension/fonts" "$package_programs" "$packages_made"
    # Notes what it was to open, and whether that was there yet, and opens nothing.
    cat >"$package_programs/open" <<'OPEN'
#!/bin/sh
[ -d "$1/Contents" ] && printf '%s\n' "$*" >>"$TFII_TEST_OPENED"
exit "${TFII_TEST_OPEN_STATUS:-0}"
OPEN
    chmod +x "$package_programs/open"
    (cd "$repository_root" && COPYFILE_DISABLE=1 tar -c -f - --exclude ./.git --exclude ./target \
        --exclude node_modules --exclude .build --exclude ./products/browser-bridge/extension/build \
        --exclude ./products/browser-bridge/extension/signed --exclude '*/bin/*' --exclude '*/obj/*' .) |
        tar -x -f - -C "$package_repository"
    assemble_with_the_signing_keychain "$signing_password" "" "$signed_release" >/dev/null ||
        fail "the signed release for the package could not be assembled"
    codesign --display --extract-certificates="$package_scratch/certificate" \
        "$signed_release/$panel_bundle_name" 2>/dev/null
    shasum -a 256 "$package_scratch/certificate0" | cut -d ' ' -f 1 \
        >"$package_repository/packaging/macos/homebrew/release-certificate.sha256"
    in_package_repository init --quiet
    in_package_repository add --all
    in_package_repository commit --quiet --message "test"
    in_package_repository tag "v$package_version"
    # A release is built from the commit, and this one names its certificate.
    in_package_repository rev-parse HEAD >"$signed_release/$release_source_name"
    cat >"$package_extension/manifest.json" <<MANIFEST
{"name": "tfii", "minimum_chrome_version": "111", "version": "$(plutil -extract extension_version raw -o - \
        "$repository_root/products/browser-bridge/bridge-values.json")"}
MANIFEST
    (
        cd "$package_repository/products/browser-bridge/extension"
        find pages src -type d
    ) | while IFS= read -r extension_subfolder; do
        mkdir -p "$package_extension/$extension_subfolder"
    done
    (
        printf 'fonts/%s\n' JetBrainsMono-Regular.woff2 OFL.txt
        cd "$package_repository/products/browser-bridge/extension"
        find pages src -type f ! -name '*.d.ts' | sed 's/\.ts$/.js/'
    ) | while IFS= read -r extension_file; do
        printf 'export {};\n' >"$package_extension/$extension_file"
    done
    for described_program in sw_vers sysctl; do
        printf '#!/bin/sh\nprintf "%%s\\n" "$TFII_TEST_%s"\n' "$described_program" \
            >"$package_programs/$described_program"
    done
    chmod +x "$package_programs"/*
}

# Its output, also when it fails, is in package_output.
make_package() {
    made_from=$1
    shift
    if package_output=$(cd "$scratch_root" && env HOME="$signing_home" CARGO_HOME="$cargo_home" \
        RUSTUP_HOME="$rustup_home" CARGO_TARGET_DIR="$package_scratch/target" TMPDIR="$signing_temporary" \
        sh "$package_repository/packaging/macos/package-release.sh" --from "$made_from" \
        --extension "$package_extension" "$@" </dev/null 2>&1); then
        return 0
    fi
    return 1
}

check_package_refused() {
    refused_description=$1
    expected_words=$2
    shift 2
    if make_package "$@" --output "$package_scratch/never"; then
        record_failure "$refused_description: a package was made"
    fi
    check_contains "$refused_description" "$package_output" "$expected_words"
    check "$refused_description: nothing is written" test ! -e "$package_scratch/never"
    check_equal "$refused_description: temporary folders left" "$(ls -A "$signing_temporary")" ""
}

# The release with one program in the place of another, signed as it was.
release_with_program() {
    planted_executables="$scratch_root/planted-for-$current_test"
    rm -rf "$planted_executables"
    mkdir -p "$planted_executables"
    for executable in $command_line_executables; do
        cp "$executables_source/$executable" "$planted_executables/$executable"
    done
    cc -x c $3 -o "$planted_executables/$1" "$2" || record_failure "the program for $1 was not built"
    planted_release="$scratch_root/planted-release-$current_test"
    (
        executables_source=$planted_executables
        assemble_with_the_signing_keychain "$signing_password" "" "$planted_release"
    ) >/dev/null || record_failure "the release with another $1 was not assembled"
}

# The first of the package's tests prepares what they all use.
test_a_package_is_refused_when_it_is_not_the_release_it_says() {
    prepare_package
    check_package_refused "an ad hoc release" "signed ad hoc" "$release_folder" --test-package
    mixed_release="$scratch_root/mixed-release"
    ditto "$signed_release" "$mixed_release"
    codesign --force --options runtime --sign - \
        --identifier "$(identifier_for_executable "$command_line_executable")" \
        "$mixed_release/bin/$command_line_executable" 2>/dev/null
    check_package_refused "one program signed ad hoc" "bin/$command_line_executable is signed ad hoc" \
        "$mixed_release" --test-package

    printf '#include <stdio.h>\nint main(void) { puts("firefox ABCDE12345 org.example.fork"); }\n' \
        >"$scratch_root/planted.c"
    release_with_program "$native_host_executable" "$scratch_root/planted.c" ""
    check_package_refused "added browsers" "org.example.fork" "$planted_release" --test-package
    printf 'int main(void) { return 3; }\n' >"$scratch_root/planted.c"
    release_with_program "$native_host_executable" "$scratch_root/planted.c" ""
    check_package_refused "a host that does not answer" "does not say which browsers" \
        "$planted_release" --test-package
    printf 'int main(void) { return 0; }\n' >"$scratch_root/planted.c"
    release_with_program "$command_line_executable" "$scratch_root/planted.c" "-arch x86_64"
    check_package_refused "another processor" "not built for Apple silicon" "$planted_release" --test-package
    for builders_folder in "$signing_home" "$package_repository"; do
        printf '#include <stdio.h>\nint main(void) { puts("%s/planted.rs"); }\n' "$builders_folder" \
            >"$scratch_root/planted.c"
        release_with_program "$command_line_executable" "$scratch_root/planted.c" ""
        check_package_refused "a path of the builder's" "so nothing was packaged" \
            "$planted_release" --test-package
    done
    printf '#include <stdio.h>\nint main(void) { puts("/cargo/registry/src/index/nowhere-9.9.9/src/lib.rs"); }\n' \
        >"$scratch_root/planted.c"
    release_with_program "$command_line_executable" "$scratch_root/planted.c" ""
    check_package_refused "a crate the lock file does not link" "hold the crate nowhere 9.9.9" \
        "$planted_release" --test-package
}

# Changes a file of the copy for one check, and puts it back, as a newer file:
# cargo would take one with its old date for what it has already built.
with_changed_file() {
    changed_file="$package_repository/$1"
    cp "$changed_file" "$scratch_root/unchanged"
    sed "$2" "$scratch_root/unchanged" >"$changed_file"
    shift 2
    "$@"
    cp "$scratch_root/unchanged" "$changed_file"
}

test_a_package_is_refused_when_versions_differ_or_a_licence_is_unknown() {
    with_changed_file Cargo.toml "s/^version = .*/version = \"9.9.9\"/" \
        check_package_refused "another version in Cargo.toml" "and Cargo.toml of 9.9.9" \
        "$signed_release" --test-package
    with_changed_file products/tfii-panel/AppBundle/Info.plist \
        "s|<string>$package_version</string>|<string>9.9.9</string>|" \
        check_package_refused "another version in the panel's Info.plist" "is of version 9.9.9" \
        "$signed_release" --test-package
    older_release="$scratch_root/older-release"
    # The version is taken from the panel's list, so an older release has both.
    (
        repository_root=$package_repository
        packaging_folder="$package_repository/packaging/macos"
        with_changed_file products/tfii-panel/AppBundle/Info.plist \
            "s|<string>$package_version</string>|<string>0.0.1</string>|" \
            assemble_with_the_signing_keychain "$signing_password" "" "$older_release"
    ) >/dev/null || record_failure "the older release was not assembled"
    check_package_refused "a release of another version" "is of version 0.0.1" "$older_release" --test-package
    with_changed_file products/browser-bridge/bridge-values.json \
        's/"extension_version": "[^"]*"/"extension_version": "9.9.9"/' \
        check_package_refused "another extension" "not 9.9.9" "$signed_release" --test-package
    with_changed_file shared/rust/tfii-licence-notices/src/reviewed_texts.rs \
        's/objc2_crate("objc2-encode", "MIT"),//' \
        check_package_refused "a crate with no known licence" "objc2-encode 4.1.0 holds no licence text" \
        "$signed_release" --test-package
}

test_a_release_package_is_made_only_from_its_tagged_commit() {
    printf 'planted\n' >"$package_repository/planted"
    check_package_refused "a file git does not know" "changes not committed" "$signed_release"
    rm "$package_repository/planted"
    in_package_repository tag --delete "v$package_version" >/dev/null
    check_package_refused "no tag" "does not have the tag v$package_version" "$signed_release"
    in_package_repository tag "v$package_version"
    in_package_repository commit --quiet --allow-empty --message "after the tag"
    check_package_refused "a commit after the tag" "does not have the tag v$package_version" "$signed_release"
    in_package_repository reset --quiet --hard "v$package_version"
    certificate_file=packaging/macos/homebrew/release-certificate.sha256
    cp "$repository_root/$certificate_file" "$package_repository/$certificate_file"
    in_package_repository commit --quiet --all --message "another certificate"
    in_package_repository tag --force "v$package_version" >/dev/null
    in_package_repository rev-parse HEAD >"$signed_release/$release_source_name"
    touch "$package_extension/manifest.json"
    check_package_refused "another certificate" "not signed with the certificate every release has" \
        "$signed_release"
    in_package_repository reset --quiet --hard HEAD~1
    in_package_repository tag --force "v$package_version" >/dev/null
    in_package_repository rev-parse HEAD >"$signed_release/$release_source_name"
    other_release="$scratch_root/other-release"
    ditto "$signed_release" "$other_release"
    for other_source in "0123456789012345678901234567890123456789" \
        "$(in_package_repository rev-parse HEAD) with changes" ""; do
        printf '%s\n' "$other_source" >"$other_release/$release_source_name"
        check_package_refused "a release built from '$other_source'" "was not built from the commit" "$other_release"
    done
    rm "$other_release/$release_source_name"
    check_package_refused "a release that does not say" "was not built from the commit" "$other_release"
}

install_with_homebrew() {
    TFII_TEST_MACOS=${3:-15.0} ruby "$tests_folder/stand-in-homebrew.rb" "$1" "$2" "$homebrew_prefix"
}

# As a person runs a command of the package, on an Apple silicon Mac.
in_packaged_home() {
    in_test_home env TMPDIR="$package_temporary" PATH="$package_programs:$tripwire_folder:$PATH" \
        TFII_TEST_OPENED="$opened_list" \
        TFII_TEST_sw_vers="${described_macos:-15.0}" TFII_TEST_sysctl="${described_arm64:-1}" "$@" </dev/null
}

new_packaged_home() {
    new_home
    homebrew_prefix="$scratch_root/homebrew/$current_test"
    package_temporary="$scratch_root/temporary-$current_test"
    opened_list="$scratch_root/opened-$current_test"
    mkdir -p "$package_temporary"
    : >"$opened_list"
}

test_a_package_installs_the_signed_release_and_removes_it() {
    release_package="$packages_made/tfii-$package_version-macos-arm64.tar.gz"
    make_package "$signed_release" --output "$packages_made" ||
        record_failure "no package was made: $package_output"
    package_digest=$(shasum -a 256 "$release_package" | cut -d ' ' -f 1)
    check_contains "the digest is printed" "$package_output" "$package_digest"
    formula="$packages_made/Formula/tfii.rb"
    check "the formula is Ruby" ruby -c "$formula" >/dev/null
    check_equal "its version, address and digest" \
        "$(sed -n 's/^  url //p; s/^  version //p; s/^  sha256 //p' "$formula")" \
        "\"https://github.com/TheScottBot/tfii/releases/download/v$package_version/tfii-$package_version-macos-arm64.tar.gz\"
\"$package_version\"
\"$package_digest\""
    check_not_contains "nothing is left to fill in" "$(cat "$formula")" "@"
    listing=$(tar -t -v -z -f "$release_package")
    check_equal "whose files they are" "$(printf '%s\n' "$listing" | awk '{ print $3, $4 }' | sort -u)" "root wheel"
    check_equal "what macOS notes beside a file" "$(printf '%s\n' "$listing" | grep -c '/\._')" 0

    new_packaged_home
    before=$(snapshot "$test_home")
    caveats=$(install_with_homebrew "$formula" "$release_package") || record_failure "the formula did not install"
    check_contains "the caveats say how to finish" "$caveats" "tfii-setup"
    check_contains "the caveats say how to remove it" "$caveats" "tfii-remove"
    check_not_contains "it is no test package" "$caveats" "test package"
    if early_answer=$(in_packaged_home "$homebrew_prefix/bin/tfii" providers 2>&1); then
        record_failure "tfii ran before tfii-setup"
    fi
    check_contains "tfii before tfii-setup" "$early_answer" "run tfii-setup"
    package="$homebrew_prefix/opt/tfii/libexec"
    check_package_licences
    check_equal "programs that Homebrew would find and sign again" \
        "$(find "$package/" -type f -exec file -b {} + | grep -c Mach-O)" 0

    dry_output=$(in_packaged_home "$homebrew_prefix/bin/tfii-setup" --dry-run) ||
        record_failure "the dry run failed"
    check_contains "a dry run names the extension" "$dry_output" "would place the browser extension"
    check_equal "a dry run changes nothing" "$(snapshot "$test_home")" "$before"
    check_equal "and opens nothing" "$(cat "$opened_list")" ""
    setup_output=$(in_packaged_home "$homebrew_prefix/bin/tfii-setup") || record_failure "tfii-setup failed"
    placed_panel="$test_home/Applications/$panel_bundle_name"
    check_equal "the panel is opened, once and in place" "$(cat "$opened_list")" "$placed_panel"
    check_contains "the closing words say so" "$setup_output" "1. The panel is open"
    check_equal "temporary folders left" "$(ls -A "$package_temporary")" ""
    installed_bin="$test_home/Library/Application Support/tfii/bin"
    check "every program is the signed one, byte for byte" diff -r "$signed_release/bin" "$installed_bin"
    check "so is the panel" diff -r "$signed_release/$panel_bundle_name" "$test_home/Applications/$panel_bundle_name"
    check_equal "loaded LaunchAgents" "$(loaded_labels)" "$(expected_loaded_labels)"
    check "no link is made" test ! -e "$(command_link)"
    placed_extension="$test_home/Library/Application Support/tfii/browser-extension"
    check "the extension is placed" cmp -s "$package_extension/src/background.js" "$placed_extension/src/background.js"
    check_contains "the closing words name it" "$setup_output" "$placed_extension"
    check_contains "and where Firefox's is" "$setup_output" \
        "https://github.com/TheScottBot/tfii/releases/tag/v$package_version"
    check_contains "and the package's own document" "$setup_output" "$package/docs/TROUBLESHOOTING.md"
    check "which is there" test -f "$package/docs/TROUBLESHOOTING.md"
    for builders_word in repository Rust rust mise products/ .sh ad\ hoc "another certificate" "test package"; do
        check_not_contains "the words of a package" "$setup_output" "$builders_word"
    done

    # The installed client is put aside for one that says what it was given.
    printf '#!/bin/sh\nprintf "[%%s]" "$@"\nexit 7\n' >"$(installed_command_line)"
    status=0
    given=$(in_packaged_home "$homebrew_prefix/bin/tfii" "two words" "" '$HOME *') || status=$?
    check_equal "tfii passes its arguments on" "$given" '[two words][][$HOME *]'
    check_equal "and the exit status back" "$status" 7

    touch "$placed_extension/from-an-older-version"
    setup_output=$(in_packaged_home env TFII_TEST_OPEN_STATUS=1 "$homebrew_prefix/bin/tfii-setup") ||
        record_failure "a second tfii-setup failed"
    check_equal "an upgrade opens the panel again" "$(cat "$opened_list")" "$placed_panel
$placed_panel"
    check_contains "one that does not open is said" "$setup_output" "1. Open $placed_panel."
    check "an upgrade replaces the extension whole" test ! -e "$placed_extension/from-an-older-version"
    removal_output=$(in_packaged_home "$homebrew_prefix/bin/tfii-remove") || record_failure "tfii-remove failed"
    check_contains "it says how to remove the package" "$removal_output" "brew uninstall tfii"
    check_equal "the home folder is as it was" "$(snapshot "$test_home")" "$before"
}

# Every crate the lock file links has a licence in the package; the crates are
# asked of cargo here in another way, with macros and what they need left in,
# and those are the only ones that may be missing.
check_package_licences() {
    licences="$package/THIRD_PARTY_LICENCES"
    for expected_crate in tokio serde_json harfrust objc2 security-framework; do
        check "a licence for $expected_crate" grep -q "^$expected_crate [0-9]" "$licences"
    done
    for packaged_file in LICENSE THIRD_PARTY_NOTICES.md third_party/jetbrainsmono/OFL.txt \
        shared/rust/tfii-displayable-text/data/license.txt; do
        check "$packaged_file is in the package" cmp -s "$repository_root/$packaged_file" "$package/$packaged_file"
    done
    check "Rust's own notices are in the package" \
        grep -q "Rust Standard Library" "$package/RUST_STANDARD_LIBRARY_LICENCES.html"
    linked_crates=$(cd "$repository_root" && cargo tree --locked --target aarch64-apple-darwin --edges normal \
        --prefix none --format '{p}' $(printf ' --package %s' $command_line_packages $panel_library_package) |
        awk 'NF && !/\(\// && !/\(proc-macro\)/ { sub(/^v/, "", $2); print $1, $2 }' | sort -u)
    missing_crates=$(printf '%s\n' "$linked_crates" | while read -r linked_crate; do
        grep -q -F -x "$linked_crate" "$licences" || printf '%s ' "${linked_crate% *}"
    done)
    check_equal "crates with no licence, which only macros use" "$missing_crates" \
        "proc-macro2 quote syn synstructure unicode-ident "
}

test_a_test_package_says_that_it_is_one() {
    printf 'planted\n' >"$package_repository/planted"
    make_package "$signed_release" --test-package --output "$package_scratch/for a test" ||
        record_failure "no test package was made: $package_output"
    rm "$package_repository/planted"
    check_contains "the script says so" "$package_output" "not to be published"
    test_package="$package_scratch/for a test/tfii-$package_version-test-macos-arm64.tar.gz"
    formula="$package_scratch/for a test/Formula/tfii.rb"
    check "the formula is Ruby" ruby -c "$formula" >/dev/null
    check_contains "its version" "$(cat "$formula")" "version \"$package_version-test\""
    check_contains "it is only on this Mac" "$(cat "$formula")" "url \"file://"
    check_not_contains "nothing is to be fetched" "$(cat "$formula")" "releases/download"
    new_packaged_home
    check_contains "Homebrew says so" "$(install_with_homebrew "$formula" "$test_package")" "a test package"
    setup_output=$(in_packaged_home "$homebrew_prefix/bin/tfii-setup") || record_failure "tfii-setup failed"
    check_contains "tfii-setup says so" "$setup_output" "test package"
    check_contains "the release page is a real one" "$setup_output" "/releases/tag/v$package_version
"
}

# Uses the package the test before it made.
test_a_source_install_moves_to_the_package_and_back() {
    formula="$packages_made/Formula/tfii.rb"
    release_package="$packages_made/tfii-$package_version-macos-arm64.tar.gz"
    new_packaged_home
    before=$(snapshot "$test_home")
    install_with_homebrew "$formula" "$release_package" >/dev/null
    in_test_home sh "$packaging_folder/install.sh" --from "$signed_release" </dev/null >/dev/null
    from_source=$(snapshot "$test_home")
    setup_output=$(in_packaged_home "$homebrew_prefix/bin/tfii-setup") || record_failure "tfii-setup failed"
    check_not_contains "the same certificate keeps its grants" "$setup_output" "another certificate"
    in_test_home sh "$packaging_folder/install.sh" --from "$signed_release" </dev/null >/dev/null
    check_equal "back again, all but the extension is as it was" \
        "$(snapshot "$test_home" | grep -v '/browser-extension')" "$from_source"

    run_install >/dev/null
    setup_output=$(in_packaged_home "$homebrew_prefix/bin/tfii-setup") || record_failure "tfii-setup failed"
    check_contains "another certificate loses them, and it says so" "$setup_output" "another certificate"
    check_contains "the provider is to be allowed again" "$setup_output" \
        "remove $provider_executable with the minus button"
    check_contains "the panel's old entry is to go" "$setup_output" "from macOS 27.3 it needs no permission"
    check_contains "but not before macOS 27.3" "$setup_output" "Before macOS 27.3, allow it again too"
    run_uninstall >/dev/null
    check_equal "the source's uninstaller removes all of it" "$(snapshot "$test_home")" "$before"
}

test_tfii_setup_refuses_what_it_cannot_install_on() {
    new_packaged_home
    install_with_homebrew "$packages_made/Formula/tfii.rb" \
        "$packages_made/tfii-$package_version-macos-arm64.tar.gz" >/dev/null
    before=$(snapshot "$test_home")
    check_setup_refused() {
        if setup_output=$(in_packaged_home "$homebrew_prefix/bin/tfii-setup" 2>&1); then
            record_failure "$1: it was installed"
        fi
        check_contains "$1" "$setup_output" "$2"
        check_equal "$1: nothing changed" "$(snapshot "$test_home")" "$before"
        check_equal "$1: temporary folders left" "$(ls -A "$package_temporary")" ""
    }
    for old_macos in 14.8.3 14.10 13.7; do
        described_macos=$old_macos
        check_setup_refused "macOS $old_macos" "needs macOS 15.0 or later, and this is $old_macos"
        if install_with_homebrew "$packages_made/Formula/tfii.rb" \
            "$packages_made/tfii-$package_version-macos-arm64.tar.gz" "$old_macos" >/dev/null 2>&1; then
            record_failure "the formula installed on macOS $old_macos"
        fi
    done
    described_macos=15.10
    described_arm64=0
    check_setup_refused "another processor" "Apple silicon"
    described_arm64=1
    foreign_extension="$test_home/Library/Application Support/tfii/browser-extension"
    mkdir -p "$foreign_extension"
    printf 'mine\n' >"$foreign_extension/precious.txt"
    before=$(snapshot "$test_home")
    check_setup_refused "a folder of the person's own" "nothing was changed"
    check_contains "the uninstaller leaves it" "$(run_uninstall 2>&1)" "left $foreign_extension"
    check "it is kept" test -f "$foreign_extension/precious.txt"
    rm -r "$test_home/Library/Application Support/tfii"
    before=$(snapshot "$test_home")
    package="$homebrew_prefix/opt/tfii/libexec"
    printf 'damaged\n' >"$package/$packaged_release_archive"
    check_setup_refused "a damaged package" "brew reinstall tfii"
    : >"$package/$packaged_release_archive"
    check_setup_refused "an empty package" "brew reinstall tfii"
    check_contains "its own usage" "$(in_packaged_home "$homebrew_prefix/bin/tfii-remove" --help 2>&1)" \
        "usage: tfii-remove"
}


test_a_package_is_refused_for_a_second_certificate_or_an_old_extension() {
    second_home="$scratch_root/second-signing-home"
    mkdir -p "$second_home/Library/Preferences"
    in_signing_home_at_a_terminal "$signing_password
$signing_password" "$second_home" sh "$signing_repository/packaging/macos/setup-signing.sh" ||
        record_failure "a second certificate was not made"
    (
        signing_home=$second_home
        assemble_with_the_signing_keychain "$signing_password" "" "$scratch_root/second-release"
    ) >/dev/null || record_failure "the release with the second certificate was not assembled"
    ditto "$signed_release" "$scratch_root/two-certificates"
    cp "$scratch_root/second-release/bin/$command_line_executable" \
        "$scratch_root/two-certificates/bin/$command_line_executable"
    check_package_refused "two certificates" "is not signed with the panel's certificate" \
        "$scratch_root/two-certificates" --test-package

    built_extension=$package_extension
    package_extension="$scratch_root/changed-extension"
    ditto "$built_extension" "$package_extension"
    touch -t 200001010000 "$package_extension/manifest.json"
    check_package_refused "an extension built before the commit" "was made before the commit" "$signed_release"
    printf '// %s/planted.ts\n' "$signing_home" >>"$package_extension/src/background.js"
    check_package_refused "an extension that names the builder" "so nothing was packaged" \
        "$signed_release" --test-package
}

test_tfii_setup_stopped_part_way_leaves_no_temporary_folder() {
    new_packaged_home
    install_with_homebrew "$packages_made/Formula/tfii.rb" \
        "$packages_made/tfii-$package_version-macos-arm64.tar.gz" >/dev/null
    before=$(snapshot "$test_home")
    stopping_programs="$scratch_root/stopping-programs"
    mkdir -p "$stopping_programs"
    # Unpacks, then stops tfii-setup, whose child it is.
    printf '#!/bin/sh\n/usr/bin/tar "$@"\nkill -TERM "$PPID"\n' >"$stopping_programs/tar"
    chmod +x "$stopping_programs/tar"
    status=0
    in_packaged_home env PATH="$stopping_programs:$package_programs:$tripwire_folder:$PATH" \
        "$signing_programs/heed-signals" "$homebrew_prefix/bin/tfii-setup" >/dev/null 2>&1 || status=$?
    check_equal "the signal ends it" "$status" 143
    check_equal "temporary folders left" "$(ls -A "$package_temporary")" ""
    check_equal "nothing is installed" "$(snapshot "$test_home")" "$before"
}

test_a_half_placed_extension_is_known_by_its_marker() {
    new_packaged_home
    install_with_homebrew "$packages_made/Formula/tfii.rb" \
        "$packages_made/tfii-$package_version-macos-arm64.tar.gz" >/dev/null
    half_placed="$test_home/Library/Application Support/tfii/browser-extension.partial"
    mkdir -p "$half_placed"
    printf 'mine\n' >"$half_placed/precious.txt"
    before=$(snapshot "$test_home")
    if refusal=$(in_packaged_home "$homebrew_prefix/bin/tfii-setup" 2>&1); then
        record_failure "it was installed beside a folder of the person's own"
    fi
    check_contains "it says why" "$refusal" "nothing was changed"
    check_equal "nothing changed" "$(snapshot "$test_home")" "$before"
    rm "$half_placed/precious.txt"
    printf '%s\n' "$extension_marker_text" >"$half_placed/$extension_marker_name"
    run_uninstall >/dev/null
    check "tfii's own half placed copy is removed" test ! -e "$half_placed"
}

test_another_certificate_on_the_provider_alone_is_told() {
    new_packaged_home
    install_with_homebrew "$packages_made/Formula/tfii.rb" \
        "$packages_made/tfii-$package_version-macos-arm64.tar.gz" >/dev/null
    run_install >/dev/null
    rm -r "$test_home/Applications/$panel_bundle_name"
    ditto "$signed_release/$panel_bundle_name" "$test_home/Applications/$panel_bundle_name"
    check_contains "it says so" "$(in_packaged_home "$homebrew_prefix/bin/tfii-setup")" "another certificate"
}

test_a_package_holds_nothing_a_release_does_not_have() {
    built_release=$signed_release
    built_extension=$package_extension
    for planted_entry in notes.txt bin/planted "bin/$daemon_executable"; do
        stray_release="$scratch_root/stray-release"
        rm -rf "$stray_release"
        ditto "$built_release" "$stray_release"
        printf 'planted\n' >"$stray_release/$planted_entry"
        check_package_refused "$planted_entry in the release" "nothing was packaged: $planted_entry" \
            "$stray_release" --test-package
    done
    rm "$stray_release/bin/$daemon_executable"
    ln -s /etc/hosts "$stray_release/bin/planted"
    check_package_refused "a link in the release" "holds no links" "$stray_release" --test-package
    rm "$stray_release/bin/planted"
    mkdir "$stray_release/$panel_bundle_name/Contents/Resources/planted"
    check_package_refused "an empty folder in a bundle" "holds no empty folders" "$stray_release" --test-package
    rmdir "$stray_release/$panel_bundle_name/Contents/Resources/planted"
    for shown_folder in . bin "$panel_bundle_name/Contents/Resources"; do
        printf 'planted\n' >"$stray_release/$shown_folder/.DS_Store"
    done
    make_package "$stray_release" --test-package --output "$scratch_root/shown-in-finder" ||
        record_failure "folders shown in Finder were refused: $package_output"
    mkdir "$scratch_root/shown-contents"
    tar -x -f "$scratch_root/shown-in-finder"/*.tar.gz -C "$scratch_root/shown-contents"
    tar -x -f "$scratch_root/shown-contents"/*/"$packaged_release_archive" -C "$scratch_root/shown-contents"
    check_equal "what Finder left is not packed" "$(find "$scratch_root/shown-contents" -name .DS_Store)" ""
    package_extension="$scratch_root/stray-extension"
    ditto "$built_extension" "$package_extension"
    printf 'planted\n' >"$package_extension/src/planted.js"
    check_package_refused "a stray file in the extension" "nothing was packaged: ./src/planted.js" \
        "$built_release" --test-package
    rm "$package_extension/src/planted.js"
    ln -sf /etc/hosts "$package_extension/src/browser-api.js"
    check_package_refused "a link in the extension" "holds no links" "$built_release" --test-package
    rm "$package_extension/src/browser-api.js"
    check_package_refused "an extension with a file missing" "it has no ./src/browser-api.js" \
        "$built_release" --test-package
    sed 's/"minimum_chrome_version": "111", //' "$built_extension/manifest.json" \
        >"$package_extension/manifest.json"
    check_package_refused "the extension for Firefox" "not the one for browsers made from Chromium" \
        "$built_release" --test-package
    package_extension=$built_extension
}

test_a_release_says_what_it_was_built_from() {
    described_repository="$scratch_root/described-repository"
    mkdir -p "$described_repository"
    check_equal "no repository" "$(describe_source "$described_repository")" "no commit"
    in_described_repository() {
        git -C "$described_repository" -c user.name=example -c user.email=example@example.org \
            -c commit.gpgsign=false -c core.hooksPath=/dev/null "$@"
    }
    in_described_repository init --quiet
    printf 'one\n' >"$described_repository/tracked"
    in_described_repository add --all
    in_described_repository commit --quiet --message "test"
    described=$(in_described_repository rev-parse HEAD)
    check_equal "as committed" "$(describe_source "$described_repository")" "$described"
    in_described_repository config status.showUntrackedFiles no
    printf 'new\n' >"$described_repository/untracked"
    check_equal "a new file" "$(describe_source "$described_repository")" "$described with changes"
    rm "$described_repository/untracked"
    printf 'two\n' >"$described_repository/tracked"
    check_equal "changed" "$(describe_source "$described_repository")" "$described with changes"
    in_described_repository update-index --assume-unchanged tracked
    check_equal "changed unseen by git" "$(describe_source "$described_repository")" "$described with changes"
}

# A build says so when the commit moved under it, and one over its own earlier
# release, which says what it was built from, replaces it.
test_a_build_says_when_the_source_changed_under_it() {
    in_signing_repository() {
        git -C "$signing_repository" -c user.name=example -c user.email=example@example.org \
            -c commit.gpgsign=false -c core.hooksPath=/dev/null "$@"
    }
    in_signing_repository init --quiet
    in_signing_repository add --all
    in_signing_repository commit --quiet --message "test"
    built="$scratch_root/built-from-a-commit"
    check "the build finishes" build_with_the_signing_keychain "$signing_password" "$built"
    check_equal "what it was built from" "$(cat "$built/$release_source_name")" \
        "$(in_signing_repository rev-parse HEAD)"
    cp "$signing_programs/cargo" "$scratch_root/unchanged-cargo"
    cat >>"$signing_programs/cargo" <<COMMITTING
git -C "$signing_repository" -c user.name=example -c user.email=example@example.org \
    -c commit.gpgsign=false -c core.hooksPath=/dev/null commit --quiet --allow-empty --message "meanwhile"
COMMITTING
    check "it builds over its earlier release" build_with_the_signing_keychain "$signing_password" "$built"
    cp "$scratch_root/unchanged-cargo" "$signing_programs/cargo"
    check_equal "a commit made meanwhile" "$(cat "$built/$release_source_name")" "changed while it was built"
    rm -rf "$signing_repository/.git"
}

test_a_file_git_was_told_to_skip_counts_as_changed() {
    skipping_repository="$scratch_root/skipping-repository"
    mkdir -p "$skipping_repository"
    git -C "$skipping_repository" init --quiet
    printf 'one\n' >"$skipping_repository/tracked"
    git -C "$skipping_repository" add --all
    git -C "$skipping_repository" -c user.name=example -c user.email=example@example.org \
        -c commit.gpgsign=false -c core.hooksPath=/dev/null commit --quiet --message "test"
    git -C "$skipping_repository" update-index --skip-worktree tracked
    printf 'two\n' >"$skipping_repository/tracked"
    check_contains "skipped by git" "$(describe_source "$skipping_repository")" "with changes"
}

# The real sysctl is asked, as a stand in would have to be on PATH.
test_tfii_setup_needs_no_system_folder_on_path_and_gives_its_own_usage() {
    new_packaged_home
    install_with_homebrew "$packages_made/Formula/tfii.rb" \
        "$packages_made/tfii-$package_version-macos-arm64.tar.gz" >/dev/null
    check_contains "its own usage" "$(in_packaged_home "$homebrew_prefix/bin/tfii-setup" --help 2>&1)" \
        "usage: tfii-setup"
    [ "$(/usr/sbin/sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ] || return 0
    only_sw_vers="$scratch_root/only-sw-vers"
    mkdir -p "$only_sw_vers"
    cp "$package_programs/sw_vers" "$only_sw_vers/"
    check "a dry run with neither sbin folder on PATH" in_packaged_home \
        env PATH="$only_sw_vers:$tripwire_folder:/usr/bin:/bin" "$homebrew_prefix/bin/tfii-setup" --dry-run >/dev/null
}

# The words for whoever built tfii from source are as they were.
test_the_closing_words_of_a_source_install_are_unchanged() {
    new_home
    install_output=$(run_install)
    check_contains "the extension's step" "$install_output" \
        "  5. Load the browser extension in each browser (products/browser-bridge); its manifests are registered.

If a permission seems granted but tfii says it is missing, see docs/TROUBLESHOOTING.md."
    check_contains "the command line's step" "$install_output" "or run install.sh again
     with --link-command to link it into ~/.local/bin and run it by name."
    check_contains "the panel's step, which opens nothing" "$install_output" \
        "  1. Open $test_home/Applications/$panel_bundle_name."
    check_not_contains "no extension is placed" "$install_output" "browser extension in $test_home"
    run_install >/dev/null
    check_not_contains "nothing is said of another certificate" "$(run_install)" "another certificate"
}

test_no_script_can_change_a_privacy_setting() {
    found=$(scan_for_privacy_setting_commands "$packaging_folder"/*.sh "$packaging_folder"/homebrew/*)
    check_equal "privacy setting commands in the scripts" "$found" ""
    planted="$scratch_root/planted-script.sh"
    printf 'tccutil reset Accessibility\n' >"$planted"
    check_contains "the scan sees a planted command" "$(scan_for_privacy_setting_commands "$planted")" tccutil
}

test_the_real_launchctl_and_open_were_never_run() {
    check "no call reached the tripwire" test ! -e "$scratch_root/tripwire-calls"
}

for executable in $command_line_executables; do
    [ -x "$executables_source/$executable" ] ||
        fail "$executables_source/$executable is missing: build the workspace first"
done
[ -x "$iconset_writer" ] ||
    fail "$iconset_writer is missing: build it with cargo build -p tfii-tray-icon --example app_iconset"
prepare_release
prepare_signing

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
