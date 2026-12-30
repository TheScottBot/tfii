#!/bin/sh
# Removes what install.sh installed for the current user on macOS (WE10),
# in reverse: the LaunchAgents are stopped and removed, the browsers'
# native messaging manifests unregistered through the native host's own
# `unregister`, the panel stopped and removed, the executables and the
# background bundles removed (and the bare copies an install from before the
# bundles left), with the command line's link ~/.local/bin/tfii when it is
# the installer's (T26; its folder is always kept), then
# the logs and what the daemon leaves in its socket folder, and last every
# folder the install receipt says the installer created, if it is empty.
#
# The user's own files are kept: a configuration file or a theme in
# ~/Library/Application Support/tfii is theirs, and the folder is named so
# they can remove it. Privacy grants are kept too: tfii never changes a
# privacy setting, and macOS gives no way to remove a grant for a bare
# executable except the minus button in System Settings (WF14), so the
# uninstaller says what to remove there. Running it again does nothing
# more. POSIX sh, from anywhere:
#
#     sh packaging/macos/uninstall.sh [--applications-folder FOLDER] [--dry-run]
#
# The panel is removed from where the receipt says it was placed; with no
# receipt, from FOLDER, /Applications or ~/Applications (the default).
# `--dry-run` prints every action and changes nothing.

set -eu

script_name=uninstall
packaging_folder=$(cd "$(dirname "$0")" && pwd)
. "$packaging_folder/packaging-library.sh"

dry_run=no
requested_applications_folder=

usage() {
    ! is_packaged || fail "usage: tfii-remove [--applications-folder FOLDER] [--dry-run]"
    fail "usage: uninstall.sh [--applications-folder FOLDER] [--dry-run]"
}

while [ $# -gt 0 ]; do
    case $1 in
        --applications-folder) [ $# -ge 2 ] || usage; requested_applications_folder=$2; shift 2 ;;
        --dry-run) dry_run=yes; shift ;;
        *) usage ;;
    esac
done

check_home_folder
set_install_paths
check_applications_folder "${requested_applications_folder:-$HOME/Applications}"
panel_identifier=$(plutil -extract CFBundleIdentifier raw -o - \
    "$packaging_folder/../../products/tfii-panel/AppBundle/Info.plist")

# The panels to remove: each the receipt names, or the one in the chosen
# Applications folder when there is no receipt.
panels_to_remove() {
    if [ -f "$receipt_file" ]; then
        # A line naming anything but one of the two panel places is ignored.
        receipt_entries panel | while IFS= read -r receipt_panel; do
            if receipt_panel_is_allowed "$receipt_panel"; then
                printf '%s\n' "$receipt_panel"
            else
                printf '%s: ignored the receipt line naming %s, which is not a place the panel goes\n' \
                    "$script_name" "$receipt_panel" >&2
            fi
        done
    else
        printf '%s\n' "$applications_folder/$panel_bundle_name"
    fi
}

# Every candidate is checked before anything is changed: a bundle in the
# panel's place that is another app is never touched.
panels_to_remove | while IFS= read -r candidate_panel; do
    if [ -e "$candidate_panel" ] && [ ! -L "$candidate_panel" ]; then
        found_identifier=$(bundle_identifier "$candidate_panel")
        [ "$found_identifier" = "$panel_identifier" ] ||
            fail "$candidate_panel belongs to another app ('$found_identifier'), so nothing was removed"
    fi
done

remove_file_if_present() {
    if [ -e "$1" ] || [ -L "$1" ]; then
        perform "remove $2" rm -f "$1"
    fi
}

for executable in $launch_agent_executables; do
    stop_launch_agent_if_loaded "$executable"
done
for executable in $launch_agent_executables; do
    remove_file_if_present "$(launch_agent_path "$executable")" \
        "the LaunchAgent $(launch_agent_path "$executable")"
done

# Unregistered by the installed host itself, which knows every browser's
# manifest path; once it is gone there is nothing left to unregister with,
# which is why this comes before the executables are removed.
# A failure here must not leave the rest installed, so it is reported, the
# uninstaller carries on, and it ends with a failure; running it again once
# the cause is fixed finishes the job.
unfinished_steps=
if [ -x "$executables_folder/$native_host_executable" ]; then
    if ! perform "unregister the browser native messaging manifests with $native_host_executable unregister" \
        "$executables_folder/$native_host_executable" unregister; then
        printf '%s: unregistering failed; the manifests it names above may remain\n' "$script_name" >&2
        unfinished_steps="$unfinished_steps unregister"
    fi
fi

panels_to_remove | while IFS= read -r installed_panel; do
    if [ -L "$installed_panel" ]; then
        # A link is the user's own; the bundle it points to is left alone.
        say "left $installed_panel, a link, and what it points to"
    elif [ -d "$installed_panel" ]; then
        stop_panel_running_from "$installed_panel"
        perform "remove $installed_panel" rm -rf "$installed_panel"
    fi
done

# The command line's link is removed only when it is a symbolic link to the
# installed tfii; anything else there is the user's, left and named.
if command_link_is_ours; then
    perform "remove the link $command_link_path" rm -f "$command_link_path"
elif [ -e "$command_link_path" ] || [ -L "$command_link_path" ]; then
    printf '%s: left %s, which is not a link to %s\n' "$script_name" \
        "$command_link_path" "$installed_command_line" >&2
fi

for executable in $bare_executables; do
    # After a failed unregister the host and the receipt are kept, so a
    # second run has the host to unregister with and the folders to remove.
    if [ "$executable" = "$native_host_executable" ] && [ -n "$unfinished_steps" ]; then
        say "kept $executables_folder/$executable to unregister with on the next run"
        continue
    fi
    remove_file_if_present "$executables_folder/$executable" "$executable from $executables_folder"
done
# Each background bundle is removed when it carries its executable's
# identifier; a link in its place is removed and what it points to kept.
# The bare copy an install from before the bundles left is removed too.
for executable in $launch_agent_executables; do
    installed_bundle=$(background_bundle_in "$executables_folder" "$executable")
    if [ -L "$installed_bundle" ]; then
        perform "remove the link $installed_bundle" rm -f "$installed_bundle"
    elif [ -d "$installed_bundle" ]; then
        if [ "$(bundle_identifier "$installed_bundle")" = "$(identifier_for_executable "$executable")" ]; then
            perform "remove $executable.app from $executables_folder" rm -rf "$installed_bundle"
        else
            printf '%s: left %s, which does not carry the identifier %s\n' "$script_name" \
                "$installed_bundle" "$(identifier_for_executable "$executable")" >&2
        fi
    elif [ -e "$installed_bundle" ]; then
        printf '%s: left %s, which is not a bundle\n' "$script_name" "$installed_bundle" >&2
    fi
    remove_file_if_present "$executables_folder/$executable" \
        "the former bare $executable from $executables_folder"
done
# The browser extension a packaged install placed, whichever uninstaller runs.
for extension_place in "$browser_extension_folder" "$browser_extension_folder.partial"; do
    if [ ! -e "$extension_place" ] && [ ! -L "$extension_place" ]; then
        continue
    elif extension_place_is_ours "$extension_place"; then
        perform "remove the browser extension $extension_place" rm -rf "$extension_place"
    else
        printf '%s: left %s, which tfii did not put there\n' "$script_name" "$extension_place" >&2
    fi
done
for executable in $launch_agent_executables; do
    remove_file_if_present "$(log_path_for_executable "$executable")" \
        "the log $(log_path_for_executable "$executable")"
done
# A socket folder that is a link is not the daemon's own folder: neither it
# nor what it points to is touched, and it is reported.
if [ -L "$socket_folder" ]; then
    say "left $socket_folder, a link, and what it points to"
else
    for socket_file in $socket_files; do
        remove_file_if_present "$socket_folder/$socket_file" "the daemon's $socket_folder/$socket_file"
    done
fi
# A dry run has removed nothing, so a folder it would empty is not empty
# yet; it says what it would remove once empty. A link is never a folder to
# remove here.
remove_folder_once_empty() {
    if [ -d "$1" ] && [ ! -L "$1" ] && { [ "$dry_run" = yes ] || [ -z "$(ls -A "$1")" ]; }; then
        perform "remove the folder $1 once empty" rmdir "$1"
    fi
}

remove_folder_once_empty "$socket_folder"

# The receipt's folders are checked while it is still there, then it is
# removed, then the folders go innermost first, and only when empty.
created_folders=$(receipt_entries folder | sed -n '1!G;h;$p' | while IFS= read -r created_folder; do
    if receipt_folder_is_allowed "$created_folder"; then
        printf '%s\n' "$created_folder"
    else
        printf '%s: ignored the receipt line naming %s, which is not a folder the installer makes\n' \
            "$script_name" "$created_folder" >&2
    fi
done)
if [ -z "$unfinished_steps" ]; then
    remove_file_if_present "$receipt_file" "the install receipt"
fi
if [ -n "$created_folders" ]; then
    printf '%s\n' "$created_folders" | while IFS= read -r created_folder; do
        remove_folder_once_empty "$created_folder"
    done
fi

if [ "$dry_run" = yes ]; then
    say "dry run: nothing was changed"
    exit 0
fi

if [ -d "$tfii_support_folder" ]; then
    say "kept $tfii_support_folder, which holds your own files: remove it yourself if you no longer want them"
fi
own_signing_keychain=$(own_signing_keychain_path)
if [ -e "$own_signing_keychain" ]; then
    say "kept $own_signing_keychain, which setup-signing.sh made to sign builds with: if you will build no more, remove it with security delete-keychain \"$own_signing_keychain\""
fi
cat <<GRANTS
$script_name: removed. Some things are yours to finish, since tfii never changes a privacy setting:
  - In System Settings, Privacy and Security, Accessibility, remove
    $provider_executable with the minus button, the panel's entry if there is
    one (shown as "The fuck is it?" or "tfii"), and any entry left from an earlier install that ran the provider bare from
    $executables_folder/$provider_executable. macOS offers no other way to remove a grant (WF14).
  - If the panel's Start at login was on, System Settings, General, Login Items may still list
    the panel; remove it there.
  - The panel's settings are kept in ~/Library/Preferences/$panel_identifier.plist; delete
    that file if you no longer want them.
GRANTS
rerun_command=uninstall.sh
if is_packaged; then
    rerun_command=tfii-remove
    cat <<PACKAGE_STEPS
  - Remove the extension from each browser you gave it to.
  - The package itself is Homebrew's: brew uninstall tfii removes it.
PACKAGE_STEPS
fi
if [ -n "$unfinished_steps" ]; then
    fail "not finished:$unfinished_steps failed; fix the cause above and run $rerun_command again"
fi
