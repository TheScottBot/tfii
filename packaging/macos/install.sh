#!/bin/sh
# Installs tfii for the current user on macOS (WE10), from a release that
# assemble-release.sh made, with no administrator rights:
#
#   - into ~/Library/Application Support/tfii/bin, the native host and the
#     command line client bare, and the daemon and the window provider each
#     in its own app bundle, tfiid.app and tfii-provider-macos-windows.app,
#     so System Settings shows them with the interrobang icon; an install
#     from before the bundles has its bare copies of those two removed;
#   - the panel into an Applications folder, the user's own by default
#     (section 15, WF15);
#   - one LaunchAgent for the daemon and one for the window provider, in
#     ~/Library/LaunchAgents, loaded into the user's own launchd domain, so
#     both start at every login and launchd restarts them (section 15, WD2);
#     each writes its structured log lines to ~/Library/Logs/tfii;
#   - the browsers' native messaging manifests, through the native host's
#     own `register`;
#   - when chosen, a symbolic link ~/.local/bin/tfii to the installed
#     command line, so it runs by name (T26).
#
# It never changes a privacy setting: the user grants Accessibility to the
# window provider, and docs/TROUBLESHOOTING.md says what to check. Running it
# again replaces what it installed, so it is safe to repeat. POSIX sh, from
# anywhere:
#
#     sh packaging/macos/install.sh [--from RELEASE] [--applications-folder FOLDER]
#         [--link-command | --no-link-command] [--dry-run]
#
# RELEASE defaults to the folder build-release.sh writes. FOLDER is
# /Applications or ~/Applications (the default). `--link-command` links
# ~/.local/bin/tfii to the installed tfii and `--no-link-command` does not;
# with neither, the installer asks when standard input and output are both a
# terminal, and otherwise does not link. It never edits a shell file: it says
# whether ~/.local/bin is on PATH, and the line to add if not. `--dry-run`
# prints every action and changes nothing. Every folder it creates is written to an
# install receipt, so uninstall.sh can remove exactly those and no others.
#
# In a package from package-release.sh, tfii-setup runs this. It then also
# places the browser extension, and its closing words suit someone who has the
# package and no repository.

set -eu

script_name=install
packaging_folder=$(cd "$(dirname "$0")" && pwd)
repository_root=$(cd "$packaging_folder/../.." && pwd)
. "$packaging_folder/packaging-library.sh"

dry_run=no
release_folder=${CARGO_TARGET_DIR:-$repository_root/target}/tfii-macos-release
requested_applications_folder=
link_choice=

usage() {
    ! is_packaged || fail "usage: tfii-setup [--applications-folder FOLDER] [--dry-run]"
    fail "usage: install.sh [--from RELEASE] [--applications-folder FOLDER] [--link-command | --no-link-command] [--dry-run]"
}

# The two link choices exclude each other; one given twice is the same choice.
choose_link() {
    [ -z "$link_choice" ] || [ "$link_choice" = "$1" ] || usage
    link_choice=$1
}

while [ $# -gt 0 ]; do
    case $1 in
        --from) [ $# -ge 2 ] || usage; release_folder=$2; shift 2 ;;
        --applications-folder) [ $# -ge 2 ] || usage; requested_applications_folder=$2; shift 2 ;;
        --link-command) choose_link yes; shift ;;
        --no-link-command) choose_link no; shift ;;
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
check_release_programs "$release_folder"
if is_signed_ad_hoc "$release_panel"; then
    say "the release is signed ad hoc: macOS keeps a grant only for this exact build, so Accessibility must be granted again after every reinstall (WD12). A certificate, which mise run signing:setup makes, keeps it across rebuilds"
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
# The same for each background bundle's place in bin: another app's bundle,
# or a plain file, there is refused before anything is changed.
for executable in $launch_agent_executables; do
    background_bundle_place_is_ours "$executables_folder" "$executable" ||
        fail "$(background_bundle_in "$executables_folder" "$executable") is not tfii's $executable.app (another app's bundle, or not a bundle), so nothing was changed"
done

if is_packaged; then
    for extension_place in "$browser_extension_folder" "$browser_extension_folder.partial"; do
        extension_place_is_ours "$extension_place" ||
            fail "$extension_place was not put there by tfii, so nothing was changed: move it away"
    done
fi

# macOS keeps a grant for whatever meets the requirement of the program it was
# given to. Whether this release's program meets that of the installed one, if
# any, has to be asked before it is replaced.
grant_carries_over() {
    [ -d "$1" ] || return 0
    installed_requirement=$(codesign --display --requirements - "$1" 2>/dev/null |
        sed -n 's/^.*designated => //p')
    [ -n "$installed_requirement" ] &&
        codesign --verify -R "=$installed_requirement" "$2" 2>/dev/null
}

grants_carry_over=yes
if is_packaged; then
    grant_carries_over "$installed_panel" "$release_panel" &&
        grant_carries_over "$(background_bundle_in "$executables_folder" "$provider_executable")" \
            "$(background_bundle_in "$release_folder/bin" "$provider_executable")" ||
        grants_carry_over=no
fi

# The command line's link (T26): asked about once, only at a terminal, and
# its place checked like every other before anything is changed. Only a
# link already pointing at the installed tfii may stand there.
if [ -z "$link_choice" ]; then
    link_choice=no
    if [ -t 0 ] && [ -t 1 ]; then
        printf 'Link tfii into ~/.local/bin so you can run it by name? [y/N] '
        link_answer=
        read -r link_answer || link_answer=
        case $link_answer in
            [yY] | [yY][eE][sS]) link_choice=yes ;;
        esac
    fi
fi
if [ "$link_choice" = yes ]; then
    for link_parent in "$HOME/.local" "$command_link_folder"; do
        if { [ -e "$link_parent" ] || [ -L "$link_parent" ]; } && [ ! -d "$link_parent" ]; then
            fail "$link_parent is not a folder, so tfii cannot be linked there; nothing was changed"
        fi
    done
    if { [ -e "$command_link_path" ] || [ -L "$command_link_path" ]; } && ! command_link_is_ours; then
        fail "$command_link_path is already there and is not a link to $installed_command_line, so nothing was changed: move it away, or install with --no-link-command"
    fi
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

# A background bundle is copied whole beside its place, then the earlier one
# is removed and the copy moved in. Its LaunchAgent is stopped by then. A
# link in its place is removed, never what it points to.
# Each place is checked before any change too, and checked again here
# immediately before each removal, so nothing put there in the meantime is
# removed unless it is tfii's own.
replace_bundle_checked() {
    place_holds_nothing_but "$2.partial" "$3" ||
        fail "$2.partial is not tfii's, so it is left alone"
    rm -rf "$2.partial"
    ditto "$1" "$2.partial"
    place_holds_nothing_but "$2" "$3" ||
        fail "$2 is not tfii's, so it is left alone"
    rm -rf "$2"
    mv "$2.partial" "$2"
}

place_background_bundle() {
    replace_bundle_checked "$1" "$2" "$(identifier_for_executable "$3")"
}

place_panel() {
    replace_bundle_checked "$release_panel" "$installed_panel" "$panel_identifier"
}

# The marker goes first, so a copy that failed part way is known as ours.
place_browser_extension() {
    extension_place_is_ours "$browser_extension_folder.partial" &&
        extension_place_is_ours "$browser_extension_folder" ||
        fail "$browser_extension_folder was not put there by tfii, so it is left alone"
    rm -rf "$browser_extension_folder.partial"
    mkdir "$browser_extension_folder.partial"
    printf '%s\n' "$extension_marker_text" >"$browser_extension_folder.partial/$extension_marker_name"
    cp -R "$repository_root/$packaged_extension_folder/" "$browser_extension_folder.partial"
    rm -rf "$browser_extension_folder"
    mv "$browser_extension_folder.partial" "$browser_extension_folder"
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
    # The executable inside its bundle, so launchd, System Settings and the
    # privacy grants all see the bundle, its name and its icon.
    plutil -insert ProgramArguments -string \
        "$(background_program_in "$executables_folder" "$agent_executable")" -append "$partial_path"
    if [ "$agent_executable" = "$provider_executable" ]; then
        plutil -insert ProgramArguments -string "$ask_for_permission_option" -append "$partial_path"
    fi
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
    # tfii's own folder is left out: the daemon, started when its LaunchAgent
    # was loaded, may make its socket folder while the host registers, and
    # that folder is the daemon's, removed by the uninstaller as the
    # daemon's, not a folder the registration made.
    support_folders_snapshot | while IFS= read -r present_folder; do
        case $present_folder in
            "$tfii_support_folder" | "$tfii_support_folder"/*) continue ;;
        esac
        if ! list_holds_line "$present_folder" "$folders_before"; then
            record_in_receipt "folder $present_folder"
        fi
    done
    return "$registration_status"
}

# Checked again immediately before the link is made, so nothing put there
# in the meantime is linked into or over. By then the LaunchAgents are
# stopped and the executables replaced, so the link is skipped with a
# warning and the install finishes, rather than stopping half done.
make_command_link() {
    if [ -e "$command_link_path" ] || [ -L "$command_link_path" ]; then
        printf '%s: warning: %s appeared during the install, so it is left alone and no link is made\n' \
            "$script_name" "$command_link_path" >&2
        link_choice=skipped
        return 0
    fi
    ln -s "$installed_command_line" "$command_link_path"
}

link_command_line() {
    if command_link_is_ours; then
        say "left $command_link_path, which already links to $installed_command_line"
        return 0
    fi
    if [ ! -d "$command_link_folder" ]; then
        perform "create $command_link_folder" mkdir -p "$command_link_folder"
    fi
    perform "link $command_link_path to $installed_command_line" make_command_link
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

# The native host is replaced before the daemon stops. A browser starts its
# host again a second after the daemon ends the last one, and a host whose
# file is replaced after that is one macOS can no longer vouch for: a daemon
# signed with a certificate refuses it (WD6), and the browser then waits up to
# a minute before it tries again.
for executable in $bare_executables; do
    perform "install $executable in $executables_folder" \
        place_executable "$release_folder/bin/$executable" "$executables_folder/$executable"
done
for executable in $launch_agent_executables; do
    stop_launch_agent_if_loaded "$executable"
done

for executable in $launch_agent_executables; do
    perform "install $executable.app in $executables_folder" \
        place_background_bundle "$(background_bundle_in "$release_folder/bin" "$executable")" \
        "$(background_bundle_in "$executables_folder" "$executable")" "$executable"
    # An install from before the bundles ran this executable bare; that copy
    # is removed, so nothing stale is left.
    former_bare="$executables_folder/$executable"
    if [ -f "$former_bare" ] || [ -L "$former_bare" ]; then
        perform "remove the former bare $executable from $executables_folder" rm -f "$former_bare"
    fi
done
if [ "$link_choice" = yes ]; then
    link_command_line
fi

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
if is_packaged; then
    perform "place the browser extension in $browser_extension_folder" place_browser_extension
fi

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

# Step 4 of the closing steps: how the command line is run. No shell file is
# ever edited; the line for ~/.zprofile is given instead.
if is_packaged; then
    command_line_step="  4. The command line: tfii runs by name, as every command Homebrew installs does."
elif [ "$link_choice" = yes ]; then
    case ":$PATH:" in
        *":$command_link_folder:"* | *":$command_link_folder/:"*)
            path_advice="     $command_link_folder is on PATH, so tfii runs by name."
            ;;
        *)
            path_advice="     ~/.local/bin is not on PATH yet: add this line to ~/.zprofile, then open a new terminal:
         export PATH=\"\$HOME/.local/bin:\$PATH\""
            ;;
    esac
    command_line_step="  4. The command line: $command_link_path links to $installed_command_line.
$path_advice"
elif [ "$link_choice" = skipped ]; then
    command_line_step="  4. For the command line, run $installed_command_line: $command_link_path
     appeared during the install, so no link was made there."
else
    command_line_step="  4. For the command line, run $installed_command_line, or run install.sh again
     with --link-command to link it into ~/.local/bin and run it by name."
fi

browser_step="  5. Load the browser extension in each browser (products/browser-bridge); its manifests are registered."
troubleshooting_document=docs/TROUBLESHOOTING.md
if is_packaged; then
    packaged_version=$(cat "$package_version_file")
    browser_step="  5. For the tabs of a browser, give it the extension. In Chrome and Edge: open the extensions
     page, switch Developer mode on, choose Load unpacked, press Shift-Command-G and paste
         $browser_extension_folder
     After an upgrade, press Reload on that page. In Firefox: download the file ending in .xpi
     from this page and open it in Firefox:
         $(release_page_for "${packaged_version%"$test_package_ending"}")"
    troubleshooting_document="$repository_root/$troubleshooting_document"
    if [ "$grants_carry_over" = no ]; then
        cat <<OTHER_CERTIFICATE
$script_name: the tfii that was here was signed with another certificate, or with none, so macOS
refuses this one the Accessibility it had. In System Settings, Privacy and Security,
Accessibility, remove $provider_executable with the minus button, then
allow it again as in step 2. If the panel is there too, as "The fuck is it?" or "tfii", remove
it: from macOS 27.3 it needs no permission. Before macOS 27.3, allow it again too.

OTHER_CERTIFICATE
    fi
fi

# Someone who upgrades from a package expects the panel to be there after it, as
# before: it was closed to be replaced. `mise run refresh` opens the other's.
panel_step="  1. Open $installed_panel."
if is_packaged; then
    if open "$installed_panel"; then
        panel_step="  1. The panel is open, with its icon in the menu bar: $installed_panel."
    else
        say "the panel could not be opened, so open it yourself"
    fi
fi

cat <<NEXT_STEPS
$script_name: installed. The daemon and the window provider are running and start at every login.

Next steps, which are yours to take (tfii never changes a privacy setting):
$panel_step
  2. Allow the window provider, $provider_executable, to read and raise windows. The
     panel opens a window that explains this and what macOS will show, with a button for the
     right page of System Settings; "Choose what tfii can see…" in its menu bar menu opens it
     again. That page is Privacy and Security, Accessibility, which macOS 27.3 calls System &
     App Protection Override. If the provider is not listed there, choose the file, for which
     Shift-Command-G takes a path:
         $(background_bundle_in "$executables_folder" "$provider_executable")
     Before macOS 27.3, allow the panel there too, listed as "The fuck is it?" or "tfii", or
     its double tap does nothing. A grant made to the bare
     $executables_folder/$provider_executable
     of an earlier install does not carry over: remove that entry with the minus button.
  3. The panel asks on its first launch whether to start at login; Start at login in its menu
     bar menu changes that later.
$command_line_step
$browser_step

If a permission seems granted but tfii says it is missing, see $troubleshooting_document.
NEXT_STEPS
