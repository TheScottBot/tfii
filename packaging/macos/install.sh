#!/bin/sh
# Installs tfii for the current user on macOS (WE10), from a release that
# assemble-release.sh made, with no administrator rights:
#
#   - the four executables into ~/Library/Application Support/tfii/bin;
#   - the panel into an Applications folder, the user's own by default
#     (section 15, WF15);
#   - one LaunchAgent for the daemon and one for the window provider, in
#     ~/Library/LaunchAgents, loaded into the user's own launchd domain, so
#     both start at every login and launchd restarts them (section 15, WD2);
#     each writes its structured log lines to ~/Library/Logs/tfii;
#   - the browsers' native messaging manifests, through the native host's
#     own `register`.
#
# It never changes a privacy setting: macOS asks the user to grant
# Accessibility, and docs/TROUBLESHOOTING.md says what to check. Running it
# again replaces what it installed, so it is safe to repeat. POSIX sh, from
# anywhere:
#
#     sh packaging/macos/install.sh [--from RELEASE] [--applications-folder FOLDER] [--dry-run]
#
# RELEASE defaults to the folder build-release.sh writes. FOLDER is
# /Applications or ~/Applications (the default). `--dry-run` prints every
# action and changes nothing. Every folder it creates is written to an
# install receipt, so uninstall.sh can remove exactly those and no others.

set -eu

script_name=install
packaging_folder=$(cd "$(dirname "$0")" && pwd)
repository_root=$(cd "$packaging_folder/../.." && pwd)
. "$packaging_folder/packaging-library.sh"

dry_run=no
release_folder=${CARGO_TARGET_DIR:-$repository_root/target}/tfii-macos-release
requested_applications_folder=

usage() {
    fail "usage: install.sh [--from RELEASE] [--applications-folder FOLDER] [--dry-run]"
}

while [ $# -gt 0 ]; do
    case $1 in
        --from) [ $# -ge 2 ] || usage; release_folder=$2; shift 2 ;;
        --applications-folder) [ $# -ge 2 ] || usage; requested_applications_folder=$2; shift 2 ;;
        --dry-run) dry_run=yes; shift ;;
        *) usage ;;
    esac
done

# Everything is checked before anything is changed, so a bad path or a
# wrongly signed release fails with nothing done.
check_home_folder
set_install_paths
check_applications_folder "${requested_applications_folder:-$HOME/Applications}"
[ -d "$release_folder" ] || fail "the release folder $release_folder does not exist: run build-release.sh"
release_panel="$release_folder/$panel_bundle_name"
for executable in $command_line_executables; do
    [ -f "$release_folder/bin/$executable" ] && [ -x "$release_folder/bin/$executable" ] ||
        fail "$release_folder/bin/$executable is not an executable file"
    check_signed_with_identifier "$release_folder/bin/$executable" \
        "$(identifier_for_executable "$executable")"
done
[ -d "$release_panel" ] || fail "$release_panel is missing"
[ -d "$release_panel/Contents/Resources/$panel_resource_bundle" ] ||
    fail "$release_panel has no $panel_resource_bundle in Contents/Resources, so the panel would stop at launch"
panel_identifier=$(bundle_identifier "$release_panel")
[ -n "$panel_identifier" ] || fail "$release_panel has no bundle identifier"
check_signed_with_identifier "$release_panel" "$panel_identifier"
if codesign --display --verbose=1 "$release_panel" 2>&1 | grep -q 'flags=.*adhoc'; then
    say "the release is signed ad hoc: macOS keeps a grant only for this exact build, so Accessibility must be granted again after every reinstall (WD12)"
fi
installed_panel="$applications_folder/$panel_bundle_name"
for executable in $launch_agent_executables; do
    agent_path=$(launch_agent_path "$executable")
    if [ -e "$agent_path" ] && [ ! -f "$agent_path" ]; then
        fail "$agent_path is not a file, so the LaunchAgent cannot be written there"
    fi
done
# Another app where the panel goes is refused here, before the LaunchAgents
# are stopped or anything replaced. A link there is replaced by the bundle,
# and whatever it points to is left alone.
if [ -e "$installed_panel" ] && [ ! -L "$installed_panel" ]; then
    existing_identifier=$(bundle_identifier "$installed_panel")
    [ "$existing_identifier" = "$panel_identifier" ] ||
        fail "$installed_panel belongs to another app ('$existing_identifier'), so nothing was changed"
fi

# Creates a folder and its missing parents, recording each one it creates in
# the receipt, outermost first, so the uninstaller removes only those.
create_recorded_folder() {
    wanted_folder=$1
    missing_folders=
    probe_folder=$wanted_folder
    while [ ! -d "$probe_folder" ]; do
        missing_folders="$probe_folder
$missing_folders"
        probe_folder=$(dirname "$probe_folder")
    done
    [ -n "$missing_folders" ] || return 0
    perform "create $wanted_folder" mkdir -p "$wanted_folder"
    printf '%s' "$missing_folders" | while IFS= read -r created_folder; do
        [ -n "$created_folder" ] && record_in_receipt "folder $created_folder"
    done
}

# Copied beside its final name and moved into place, so a running copy keeps
# its own file until it is stopped, and nothing ever runs half a file.
place_executable() {
    cp "$1" "$2.partial"
    mv -f "$2.partial" "$2"
}

place_panel() {
    # Checked before any change too; checked again here, beside the removal.
    if [ -e "$installed_panel" ] && [ ! -L "$installed_panel" ] &&
        [ "$(bundle_identifier "$installed_panel")" != "$panel_identifier" ]; then
        fail "$installed_panel belongs to another app, so it is left alone"
    fi
    rm -rf "$installed_panel.partial"
    ditto "$release_panel" "$installed_panel.partial"
    rm -rf "$installed_panel"
    mv "$installed_panel.partial" "$installed_panel"
}

# The LaunchAgent is built with plutil, which escapes every value, and
# checked before it is moved into place.
write_launch_agent() {
    agent_executable=$1
    agent_path=$(launch_agent_path "$agent_executable")
    partial_path="$agent_path.partial"
    rm -f "$partial_path"
    plutil -create xml1 "$partial_path"
    plutil -insert Label -string "$(identifier_for_executable "$agent_executable")" "$partial_path"
    plutil -insert ProgramArguments -array "$partial_path"
    plutil -insert ProgramArguments -string "$executables_folder/$agent_executable" -append "$partial_path"
    # Started at login and kept running: launchd restarts it after any end,
    # throttled to once every ten seconds by default (section 15, WD2).
    plutil -insert RunAtLoad -bool true "$partial_path"
    plutil -insert KeepAlive -bool true "$partial_path"
    # Both executables write one structured line per event to standard
    # error, never a title, URL, path or query (section 21).
    plutil -insert StandardErrorPath -string "$(log_path_for_executable "$agent_executable")" "$partial_path"
    plutil -lint -s "$partial_path"
    mv -f "$partial_path" "$agent_path"
}

# The folders under Application Support, three deep, which is where every
# browser's NativeMessagingHosts folder is.
support_folders_snapshot() {
    find "$support_folder" -maxdepth 3 -type d 2>/dev/null | LC_ALL=C sort
}

# The native host writes a manifest for each browser present, naming its
# own installed path, and creates any manifest folder that is missing; the
# folders it created are recorded so the uninstaller can remove them.
register_native_host() {
    folders_before=$(support_folders_snapshot)
    # The folders it created are recorded whether or not it succeeded, so a
    # registration that fails part way still leaves a state uninstall.sh
    # cleans; its failure is then the installer's.
    if "$executables_folder/$native_host_executable" register; then
        registration_status=0
    else
        registration_status=$?
    fi
    support_folders_snapshot | while IFS= read -r present_folder; do
        if ! printf '%s\n' "$folders_before" | grep -F -x -q "$present_folder"; then
            record_in_receipt "folder $present_folder"
        fi
    done
    return "$registration_status"
}

remove_earlier_panel() {
    stop_panel_running_from "$1"
    perform "remove the earlier panel at $1" rm -rf "$1"
}

create_recorded_folder "$tfii_support_folder"
create_recorded_folder "$executables_folder"
create_recorded_folder "$logs_folder"
create_recorded_folder "$launch_agents_folder"
create_recorded_folder "$applications_folder"

for executable in $launch_agent_executables; do
    stop_launch_agent_if_loaded "$executable"
done

for executable in $command_line_executables; do
    perform "install $executable in $executables_folder" \
        place_executable "$release_folder/bin/$executable" "$executables_folder/$executable"
done

# A panel installed earlier in the other Applications folder is removed, so
# only one copy is ever installed.
receipt_entries panel | while IFS= read -r earlier_panel; do
    if [ "$earlier_panel" != "$installed_panel" ] && receipt_panel_is_allowed "$earlier_panel" &&
        [ -d "$earlier_panel" ] && [ ! -L "$earlier_panel" ] &&
        [ "$(bundle_identifier "$earlier_panel")" = "$panel_identifier" ]; then
        remove_earlier_panel "$earlier_panel"
    fi
done
if [ -d "$installed_panel" ] && [ ! -L "$installed_panel" ]; then
    stop_panel_running_from "$installed_panel"
fi
perform "place $panel_bundle_name in $applications_folder" place_panel
record_in_receipt "panel $installed_panel"

for executable in $launch_agent_executables; do
    perform "write the LaunchAgent $(launch_agent_path "$executable")" write_launch_agent "$executable"
done
for executable in $launch_agent_executables; do
    perform "load the LaunchAgent $(identifier_for_executable "$executable") into $launch_domain" \
        launch_control bootstrap "$launch_domain" "$(launch_agent_path "$executable")"
done

perform "register the browser native messaging manifests with $native_host_executable register" \
    register_native_host

if [ "$dry_run" = yes ]; then
    say "dry run: nothing was changed"
    exit 0
fi

cat <<NEXT_STEPS
$script_name: installed. The daemon and the window provider are running and start at every login.

Next steps, which are yours to take (tfii never changes a privacy setting):
  1. Open $installed_panel.
  2. When macOS asks, allow Accessibility for the panel (the summon key; System Settings lists
     it as "The fuck is it?" or "tfii"). Add $provider_executable (reading and raising
     windows) with the plus button there, since it never asks. Nothing else needs a permission.
  3. Choose Start at login from the panel's menu bar icon, so the panel starts at login too.
  4. For the command line, add $executables_folder to PATH.
  5. Load the browser extension in each browser (products/browser-bridge); its manifests are registered.

If a permission seems granted but tfii says it is missing, see docs/TROUBLESHOOTING.md.
NEXT_STEPS
