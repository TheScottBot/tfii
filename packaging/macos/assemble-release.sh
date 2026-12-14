#!/bin/sh
# Assembles and signs the macOS release from executables already built: the
# four command line executables, each signed with its own identifier, and the
# panel's app bundle, with its resource bundle in Contents/Resources (WE10,
# WD12). build-release.sh builds them and calls this; the tests call it with
# debug builds and a stand in panel, signed ad hoc. POSIX sh, from anywhere:
#
#     sh packaging/macos/assemble-release.sh --executables FOLDER
#         --panel-executable FILE --panel-resources BUNDLE --output FOLDER
#         [--identity NAME] [--dry-run]
#
# The identity defaults to WD12's certificate; `--identity -` signs ad hoc,
# for tests and continuous integration, which do not hold the certificate.
# No hardened runtime and no entitlements are asked for, since the
# specification names neither. The output folder is replaced whole, so no
# file from an earlier assembly is carried into this one.

set -eu

script_name=assemble-release
packaging_folder=$(cd "$(dirname "$0")" && pwd)
repository_root=$(cd "$packaging_folder/../.." && pwd)
. "$packaging_folder/packaging-library.sh"

panel_information_list="$repository_root/products/tfii-panel/AppBundle/Info.plist"

signing_identity=$default_signing_identity
dry_run=no
executables_source=
panel_executable_source=
panel_resources_source=
output_folder=

usage() {
    fail "usage: assemble-release.sh --executables FOLDER --panel-executable FILE --panel-resources BUNDLE --output FOLDER [--identity NAME] [--dry-run]"
}

while [ $# -gt 0 ]; do
    case $1 in
        --executables) [ $# -ge 2 ] || usage; executables_source=$2; shift 2 ;;
        --panel-executable) [ $# -ge 2 ] || usage; panel_executable_source=$2; shift 2 ;;
        --panel-resources) [ $# -ge 2 ] || usage; panel_resources_source=$2; shift 2 ;;
        --output) [ $# -ge 2 ] || usage; output_folder=$2; shift 2 ;;
        --identity) [ $# -ge 2 ] || usage; signing_identity=$2; shift 2 ;;
        --dry-run) dry_run=yes; shift ;;
        *) usage ;;
    esac
done
[ -n "$executables_source" ] && [ -n "$panel_executable_source" ] &&
    [ -n "$panel_resources_source" ] && [ -n "$output_folder" ] || usage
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
case $output_folder in
    /*) ;;
    *) output_folder="$PWD/$output_folder" ;;
esac

# The output folder is removed before assembling, so it must be new, empty,
# or an earlier assembly: one holding the marker file below with its fixed
# text, and nothing else but bin, holding only the four executables, and the
# panel. Any other folder, such as a user's own with a bin of their tools, is
# refused and never removed. The marker is written before anything else, so
# an assembly that failed part way can be assembled over.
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
                "$assembly_marker_name") ;;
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
                list_holds_line "$bin_entry" "$(printf '%s\n' $command_line_executables)" ||
                    refuse_output "holds bin/$bin_entry"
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
# whose identifier is only the file name.
sign_with_identifier() {
    codesign --force --sign "$signing_identity" --identifier "$2" "$1"
}

assemble_panel_bundle() {
    mkdir -p "$assembled_panel/Contents/MacOS" "$assembled_panel/Contents/Resources"
    cp "$panel_information_list" "$assembled_panel/Contents/Info.plist"
    cp "$panel_executable_source" "$assembled_panel/Contents/MacOS/$panel_executable"
    # Copied whole, as SwiftPM built it, so Bundle.module finds it.
    ditto "$panel_resources_source" "$assembled_panel/Contents/Resources/$panel_resource_bundle"
}

write_assembly_marker() {
    printf '%s\n' "$assembly_marker_text" >"$output_folder/$assembly_marker_name"
}

perform "remove the earlier assembly in $output_folder" rm -rf "$output_folder"
perform "create $assembled_executables" mkdir -p "$assembled_executables"
perform "mark $output_folder as an assembly" write_assembly_marker
for executable in $command_line_executables; do
    identifier=$(identifier_for_executable "$executable")
    perform "copy $executable into $assembled_executables" \
        cp "$executables_source/$executable" "$assembled_executables/$executable"
    perform "sign $executable as $identifier with '$signing_identity'" \
        sign_with_identifier "$assembled_executables/$executable" "$identifier"
done
perform "assemble $assembled_panel" assemble_panel_bundle
perform "sign $panel_bundle_name as $panel_identifier with '$signing_identity'" \
    sign_with_identifier "$assembled_panel" "$panel_identifier"

if [ "$dry_run" != yes ]; then
    for executable in $command_line_executables; do
        check_signed_with_identifier "$assembled_executables/$executable" \
            "$(identifier_for_executable "$executable")"
    done
    check_signed_with_identifier "$assembled_panel" "$panel_identifier"
    say "assembled and signed in $output_folder"
fi
