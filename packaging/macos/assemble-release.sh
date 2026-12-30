#!/bin/sh
# Assembles and signs the macOS release from executables already built, each
# signed with its own identifier (WE10, WD12): in bin, the native host and
# the command line client bare, and the daemon and the window provider each
# in an app bundle of its own, EXECUTABLE.app, which its LaunchAgent runs;
# beside bin, the panel's app bundle, with its resource bundle in
# Contents/Resources. Every bundle holds the app icon, so System Settings
# shows the interrobang for each. build-release.sh builds them and calls
# this; the tests call it with debug builds and a stand in panel, signed ad
# hoc. POSIX sh, from anywhere:
#
#     sh packaging/macos/assemble-release.sh --executables FOLDER
#         --app-icon FILE.icns --panel-executable FILE --panel-resources BUNDLE
#         --output FOLDER [--identity NAME | --password-on-input] [--dry-run]
#
# The identity defaults to tfii's own certificate when setup-signing.sh has
# made one, and otherwise to WD12's; `--identity -` signs ad hoc, for tests
# and continuous integration, which hold neither. tfii's own is in a keychain
# whose password is asked for, or with `--password-on-input` read from the
# first line of standard input, as build-release.sh gives it; the keychain is
# unlocked only while this signs.
# Each is signed with the hardened runtime and no entitlements, so macOS lets
# no other program's code be loaded into it (WD12). The output folder is
# replaced whole, so no file from an earlier assembly is carried into this
# one.

set -eu

script_name=assemble-release
packaging_folder=$(cd "$(dirname "$0")" && pwd)
repository_root=$(cd "$packaging_folder/../.." && pwd)
. "$packaging_folder/packaging-library.sh"

panel_information_list="$repository_root/products/tfii-panel/AppBundle/Info.plist"

signing_identity=
signing_keychain=
identity_is_named=no
password_on_input=no
dry_run=no
executables_source=
panel_executable_source=
panel_resources_source=
app_icon_source=
output_folder=

usage() {
    fail "usage: assemble-release.sh --executables FOLDER --app-icon FILE.icns --panel-executable FILE --panel-resources BUNDLE --output FOLDER [--identity NAME | --password-on-input] [--dry-run]"
}

while [ $# -gt 0 ]; do
    case $1 in
        --executables) [ $# -ge 2 ] || usage; executables_source=$2; shift 2 ;;
        --app-icon) [ $# -ge 2 ] || usage; app_icon_source=$2; shift 2 ;;
        --panel-executable) [ $# -ge 2 ] || usage; panel_executable_source=$2; shift 2 ;;
        --panel-resources) [ $# -ge 2 ] || usage; panel_resources_source=$2; shift 2 ;;
        --output) [ $# -ge 2 ] || usage; output_folder=$2; shift 2 ;;
        --identity) [ $# -ge 2 ] || usage; signing_identity=$2; identity_is_named=yes; shift 2 ;;
        --password-on-input) password_on_input=yes; shift ;;
        --dry-run) dry_run=yes; shift ;;
        *) usage ;;
    esac
done
[ -n "$executables_source" ] && [ -n "$app_icon_source" ] && [ -n "$panel_executable_source" ] &&
    [ -n "$panel_resources_source" ] && [ -n "$output_folder" ] || usage
[ "$identity_is_named" = no ] || [ "$password_on_input" = no ] || usage
[ "$identity_is_named" = yes ] || choose_default_signing_identity
[ "$password_on_input" = no ] || [ -n "$signing_keychain" ] ||
    fail "$(own_signing_keychain_path) is not there, so there is nothing for the password to unlock"
[ -n "$signing_identity" ] || fail "the signing identity is empty: name a certificate, or - for ad hoc"

# Everything is checked before anything is written, so a bad path fails
# with nothing changed.
for executable in $command_line_executables; do
    [ -f "$executables_source/$executable" ] && [ -x "$executables_source/$executable" ] ||
        fail "$executables_source/$executable is not an executable file"
done
[ -f "$panel_executable_source" ] && [ -x "$panel_executable_source" ] ||
    fail "$panel_executable_source is not an executable file"
[ -d "$panel_resources_source" ] || fail "$panel_resources_source is not a folder"
[ "$(basename "$panel_resources_source")" = "$panel_resource_bundle" ] ||
    fail "$panel_resources_source is not $panel_resource_bundle"
plutil -lint -s "$panel_information_list" || fail "$panel_information_list is not a valid property list"
panel_identifier=$(plutil -extract CFBundleIdentifier raw -o - "$panel_information_list")
[ "$(plutil -extract CFBundleExecutable raw -o - "$panel_information_list")" = "$panel_executable" ] ||
    fail "$panel_information_list does not name $panel_executable as the executable"
[ "$(plutil -extract CFBundleIconFile raw -o - "$panel_information_list" 2>/dev/null)" = "$app_icon_name" ] ||
    fail "$panel_information_list does not name $app_icon_name as the icon file"
# An .icns file opens with its four byte type, `icns`.
[ -f "$app_icon_source" ] && [ "$(head -c 4 "$app_icon_source")" = icns ] ||
    fail "$app_icon_source is not an icns file: make it with make-app-icon.sh"
# The background bundles take their version and minimum macOS from the
# panel's, so every bundle of one release states the same.
release_version=$(plutil -extract CFBundleShortVersionString raw -o - "$panel_information_list")
release_build=$(plutil -extract CFBundleVersion raw -o - "$panel_information_list")
minimum_macos=$(plutil -extract LSMinimumSystemVersion raw -o - "$panel_information_list")
case $output_folder in
    /*) ;;
    *) output_folder="$PWD/$output_folder" ;;
esac

# The output folder is removed before assembling, so it must be new, empty,
# or an earlier assembly: one holding the marker file below with its fixed
# text, and nothing else but bin, the panel and the name of the commit it was
# built from. bin may hold only what an
# assembly puts there: each of the four executables bare as a file, as an
# assembly before the background bundles held them, and each background
# bundle as a folder; none of them a link. Any other folder, such as a
# user's own with a bin of their tools, is refused and never removed. The
# marker is written before anything else, so an assembly that failed part
# way can be assembled over.
assembly_marker_name=.tfii-assembly
assembly_marker_text="tfii macOS release assembly, replaced whole by assemble-release.sh"

# Prints each entry of a folder, hidden ones included, one name a line.
folder_entry_names() {
    for present_entry in "$1"/* "$1"/.[!.]* "$1"/..?*; do
        if [ -e "$present_entry" ] || [ -L "$present_entry" ]; then
            basename "$present_entry"
        fi
    done
}

refuse_output() {
    fail "$output_folder $1, so it is not an earlier assembly and is left alone"
}

if [ -e "$output_folder" ] || [ -L "$output_folder" ]; then
    [ -d "$output_folder" ] && [ ! -L "$output_folder" ] ||
        fail "$output_folder is not a folder, so it is left alone"
    output_entries=$(folder_entry_names "$output_folder")
    if [ -n "$output_entries" ]; then
        marker_path="$output_folder/$assembly_marker_name"
        [ -f "$marker_path" ] && [ ! -L "$marker_path" ] &&
            [ "$(cat "$marker_path")" = "$assembly_marker_text" ] ||
            refuse_output "has no $assembly_marker_name marker"
        # Read a line at a time, never split or globbed, so a name with a
        # space or a wildcard is compared as written.
        while IFS= read -r output_entry; do
            case $output_entry in
                "$assembly_marker_name" | "$release_source_name") ;;
                bin | "$panel_bundle_name")
                    [ -d "$output_folder/$output_entry" ] && [ ! -L "$output_folder/$output_entry" ] ||
                        refuse_output "holds $output_entry, which is not a folder"
                    ;;
                *) refuse_output "holds $output_entry" ;;
            esac
        done <<OUTPUT_ENTRIES
$output_entries
OUTPUT_ENTRIES
        if [ -d "$output_folder/bin" ]; then
            bin_entries=$(folder_entry_names "$output_folder/bin")
            while IFS= read -r bin_entry; do
                [ -n "$bin_entry" ] || continue
                bin_entry_path="$output_folder/bin/$bin_entry"
                [ ! -L "$bin_entry_path" ] || refuse_output "holds bin/$bin_entry, a link"
                if list_holds_line "$bin_entry" "$(printf '%s\n' $command_line_executables)"; then
                    [ -f "$bin_entry_path" ] || refuse_output "holds bin/$bin_entry, which is not a file"
                elif list_holds_line "$bin_entry" "$(printf '%s.app\n' $launch_agent_executables)"; then
                    [ -d "$bin_entry_path" ] || refuse_output "holds bin/$bin_entry, which is not a folder"
                else
                    refuse_output "holds bin/$bin_entry"
                fi
            done <<BIN_ENTRIES
$bin_entries
BIN_ENTRIES
        fi
    fi
fi

if [ "$signing_identity" = - ]; then
    say "signing ad hoc: macOS ties a grant to one exact ad hoc build, so this release is for tests only"
fi

assembled_executables="$output_folder/bin"
assembled_panel="$output_folder/$panel_bundle_name"

# --force replaces the signature the linker already gave each executable,
# whose identifier is only the file name. Entitlements the build gave it, such
# as the one that lets a debugger attach, are not carried over. tfii's own
# keychain is named to codesign, as macOS is never told to look in it.
sign_with_identifier() {
    if [ -n "$signing_keychain" ]; then
        sign_with_own_keychain --force --options runtime \
            --sign "$signing_certificate" --identifier "$2" "$1"
    else
        codesign --force --options runtime --sign "$signing_certificate" --identifier "$2" "$1"
    fi
}

open_signing_keychain() {
    signing_home=$(mktemp -d "${TMPDIR:-/tmp}/tfii-signing-home.XXXXXX") ||
        fail "no temporary folder can be made in ${TMPDIR:-/tmp}: set TMPDIR to a folder you can write in"
    make_signing_home "$signing_home"
    unlock_signing_keychain_or_fail
    signing_certificate=$(own_certificate_hash)
}

assemble_panel_bundle() {
    mkdir -p "$assembled_panel/Contents/MacOS" "$assembled_panel/Contents/Resources"
    cp "$panel_information_list" "$assembled_panel/Contents/Info.plist"
    cp "$panel_executable_source" "$assembled_panel/Contents/MacOS/$panel_executable"
    cp "$app_icon_source" "$assembled_panel/Contents/Resources/$app_icon_file"
    # Copied whole, as SwiftPM built it, so Bundle.module finds it.
    ditto "$panel_resources_source" "$assembled_panel/Contents/Resources/$panel_resource_bundle"
}

# A background executable's bundle: the executable, the app icon, and an
# information property list built with plutil, which escapes every value.
# Its identifier is the executable's own and its name the executable's
# name, so System Settings lists it as before (WD12). It runs in the
# background only: launchd starts it, it has no window, menu or Dock icon.
assemble_background_bundle() {
    bundled_executable=$1
    bundle=$(background_bundle_in "$assembled_executables" "$bundled_executable")
    information_list="$bundle/Contents/Info.plist"
    mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
    cp "$executables_source/$bundled_executable" "$bundle/Contents/MacOS/$bundled_executable"
    cp "$app_icon_source" "$bundle/Contents/Resources/$app_icon_file"
    plutil -create xml1 "$information_list"
    plutil -insert CFBundleDevelopmentRegion -string en-GB "$information_list"
    plutil -insert CFBundleExecutable -string "$bundled_executable" "$information_list"
    plutil -insert CFBundleIconFile -string "$app_icon_name" "$information_list"
    plutil -insert CFBundleIdentifier -string "$(identifier_for_executable "$bundled_executable")" \
        "$information_list"
    plutil -insert CFBundleInfoDictionaryVersion -string 6.0 "$information_list"
    plutil -insert CFBundleName -string "$bundled_executable" "$information_list"
    plutil -insert CFBundlePackageType -string APPL "$information_list"
    plutil -insert CFBundleShortVersionString -string "$release_version" "$information_list"
    plutil -insert CFBundleVersion -string "$release_build" "$information_list"
    plutil -insert LSBackgroundOnly -bool true "$information_list"
    plutil -insert LSMinimumSystemVersion -string "$minimum_macos" "$information_list"
    plutil -insert NSHumanReadableCopyright -string "MIT licence" "$information_list"
    plutil -lint -s "$information_list"
}

write_assembly_marker() {
    printf '%s\n' "$assembly_marker_text" >"$output_folder/$assembly_marker_name"
}

signing_certificate=$signing_identity
if [ -n "$signing_keychain" ]; then
    if [ "$dry_run" != yes ]; then
        guard_signing_keychain
        if [ "$password_on_input" = yes ]; then
            unset signing_password
            IFS= read -r signing_password || fail "no password was given on standard input"
        else
            ask_signing_password
        fi
    fi
    # Before the earlier assembly is removed, so a wrong password keeps it.
    perform "unlock $signing_keychain" open_signing_keychain
fi

perform "remove the earlier assembly in $output_folder" rm -rf "$output_folder"
perform "create $assembled_executables" mkdir -p "$assembled_executables"
perform "mark $output_folder as an assembly" write_assembly_marker
for executable in $bare_executables; do
    identifier=$(identifier_for_executable "$executable")
    perform "copy $executable into $assembled_executables" \
        cp "$executables_source/$executable" "$assembled_executables/$executable"
    perform "sign $executable as $identifier with '$signing_identity'" \
        sign_with_identifier "$assembled_executables/$executable" "$identifier"
done
for executable in $launch_agent_executables; do
    identifier=$(identifier_for_executable "$executable")
    perform "assemble $executable.app in $assembled_executables" \
        assemble_background_bundle "$executable"
    perform "sign $executable.app as $identifier with '$signing_identity'" \
        sign_with_identifier "$(background_bundle_in "$assembled_executables" "$executable")" "$identifier"
done
perform "assemble $assembled_panel" assemble_panel_bundle
perform "sign $panel_bundle_name as $panel_identifier with '$signing_identity'" \
    sign_with_identifier "$assembled_panel" "$panel_identifier"
if [ -n "$signing_keychain" ]; then
    perform "lock $signing_keychain" lock_signing_keychain
    [ "$dry_run" = yes ] || remove_signing_home
fi

if [ "$dry_run" != yes ]; then
    for executable in $bare_executables; do
        check_signed_with_identifier "$assembled_executables/$executable" \
            "$(identifier_for_executable "$executable")"
    done
    for executable in $launch_agent_executables; do
        check_signed_with_identifier "$(background_bundle_in "$assembled_executables" "$executable")" \
            "$(identifier_for_executable "$executable")"
    done
    check_signed_with_identifier "$assembled_panel" "$panel_identifier"
    # Said even when nobody was asked, so no browser is let in unseen.
    added_browsers=$("$assembled_executables/$native_host_executable" added-browsers </dev/null 2>/dev/null) || added_browsers=
    if [ -n "$added_browsers" ]; then
        added_browser_is_valid "$added_browsers" || fail "the native host gives a list of added browsers that is not one"
        say "besides Edge, Chrome and Firefox, this tfii works with:"
        described_browsers
    fi
    say "assembled and signed in $output_folder"
fi
