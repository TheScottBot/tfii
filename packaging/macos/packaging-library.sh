# The values and the shared steps of the macOS packaging scripts (WE10),
# sourced by the build, setup, install and uninstall scripts, so every name,
# identifier and path is written once (datum 0.7). POSIX sh; it defines and
# runs nothing on its own.

# The signing identity WD12 names: the self signed certificate The Front
# Buttons already signs with. A certificate belongs to the developer, not to
# one app, so it signs every tfii executable; macOS keys a grant to the
# identifier and the certificate's leaf hash (WF7), so a rebuild signed with
# it keeps its grants, where an ad hoc signature loses them (TN3127).
default_signing_identity="The Front Buttons Signing"

# The certificate setup-signing.sh makes for tfii alone, for anyone without
# the one above or who would rather keep tfii apart from it. It is in a
# keychain of its own, which the build uses whenever it is there and no
# identity is named, and nothing else on the Mac looks in.
own_signing_identity="tfii Signing"
own_signing_keychain_name=tfii-signing.keychain-db

own_signing_keychain_path() {
    printf '%s/Library/Keychains/%s\n' "${HOME:-}" "$own_signing_keychain_name"
}

# Chooses what to sign with when no identity is named: signing_keychain is
# tfii's own keychain, or empty for the certificate WD12 names.
choose_default_signing_identity() {
    signing_keychain=$(own_signing_keychain_path)
    if [ -e "$signing_keychain" ]; then
        signing_identity=$own_signing_identity
    else
        signing_keychain=
        signing_identity=$default_signing_identity
    fi
}

# Asks for one line without showing it, and leaves it in `answer`. The script
# that calls this gives restore_terminal to clean_up_at_exit first.
ask_without_showing() {
    # Unset first, so a variable of the same name in the environment does not
    # pass the answer on to every program started later.
    unset answer
    terminal_settings=$(stty -g)
    # Hidden before it is asked for, so nothing typed or pasted early shows.
    stty -echo
    printf '%s: ' "$1" >&2
    IFS= read -r answer || answer=
    restore_terminal
    printf '\n' >&2
}

restore_terminal() {
    if [ -n "${terminal_settings:-}" ]; then
        stty "$terminal_settings"
        terminal_settings=
    fi
}

# A word as `security -i` reads it: in double quotes, with each quote and
# backslash inside escaped. Bytes are compared, so any character may be there.
quoted_for_security() {
    printf '"%s"' "$(printf '%s' "$1" | LC_ALL=C sed 's/[\\"]/\\&/g')"
}

# Runs one command of security(1), given whole as text, through its standard
# input: a password among its arguments could be read by any program that
# lists the running ones. printf is part of the shell, so it starts nothing.
# What security says is for the caller to keep or drop.
security_from_input() {
    printf '%s\n' "$1" | security -i
}

# Unlocks tfii's own keychain with signing_password. Between this and
# lock_signing_keychain any program of the user's could ask codesign to sign
# with the key, so it is open only while something is signed.
unlock_signing_keychain() {
    signing_keychain_is_open=yes
    security_from_input "unlock-keychain -p $(quoted_for_security "$signing_password") $(quoted_for_security "$signing_keychain")" \
        >/dev/null 2>&1
}

lock_signing_keychain() {
    if [ "${signing_keychain_is_open:-no}" = yes ]; then
        security lock-keychain "$signing_keychain"
        signing_keychain_is_open=no
    fi
}

# Signs with the certificate in tfii's own keychain, given what codesign is to
# do. Up to macOS 26 codesign looks only in keychains on the search list, even
# in the one --keychain names. The list is kept in the home folder, so codesign
# is given one of its own that lists this keychain alone, and the person's list
# is never changed. FOLDER is private, and removed by whoever made it.
make_signing_home() {
    signing_home=$1
    mkdir -p "$signing_home/Library/Preferences"
    HOME=$signing_home security list-keychains -d user -s "$signing_keychain"
}

sign_with_own_keychain() {
    HOME=$signing_home codesign --keychain "$signing_keychain" "$@"
}

# Runs the commands given whatever ends the script, short of a kill that
# cannot be caught. sh carries on after a trap that does not exit. The signals
# are ignored from the first of them, and so by every program the commands
# start: a second Control and C, which the terminal sends to them all, would
# otherwise stop the cleaning up half way.
clean_up_at_exit() {
    trap "ignore_signals; $1" EXIT
    trap 'ignore_signals; exit 129' HUP
    trap 'ignore_signals; exit 130' INT
    trap 'ignore_signals; exit 131' QUIT
    trap 'ignore_signals; exit 143' TERM
}

ignore_signals() {
    trap '' HUP INT QUIT TERM
}

# Whatever ends the script, the terminal shows what is typed again, the
# keychain is locked and the folder codesign was given is removed.
guard_signing_keychain() {
    signing_home=
    clean_up_at_exit 'restore_terminal; lock_signing_keychain; remove_signing_home'
}

remove_signing_home() {
    [ -z "$signing_home" ] || rm -rf "$signing_home"
    signing_home=
}

# Asks for the password of tfii's own keychain and leaves it in
# signing_password. Nothing may touch a locked keychain without it, since
# macOS would then ask in a dialog of its own.
ask_signing_password() {
    [ -t 0 ] ||
        fail "$signing_keychain needs its password, and there is no terminal to ask in: run this in a terminal by itself, or use --identity - to sign ad hoc for a test build"
    [ -f "$signing_keychain" ] ||
        fail "$signing_keychain is not a file, so it is not the keychain setup-signing.sh makes: move it away"
    unset signing_password
    ask_without_showing "password of tfii's signing keychain"
    signing_password=$answer
}

unlock_signing_keychain_or_fail() {
    unlock_signing_keychain || {
        # Locked here, without a word: a file that is no keychain cannot be,
        # and saying so would bury what is said next.
        security lock-keychain "$signing_keychain" >/dev/null 2>&1 || true
        signing_keychain_is_open=no
        fail "$signing_keychain could not be unlocked: is that its password? If it is forgotten, or the setup was cut short, see packaging/macos/README.md"
    }
}

# The SHA-1 of the one certificate in tfii's own keychain, once unlocked.
# codesign is given it in place of the name, which another keychain's
# certificate could share.
own_certificate_hash() {
    certificate_hashes=$(security find-certificate -a -Z "$signing_keychain" | sed -n 's/^SHA-1 hash: //p')
    case $certificate_hashes in
        '' | *[!0-9A-F]*) fail "$signing_keychain does not hold one certificate, so it is not the one setup-signing.sh made" ;;
    esac
    printf '%s\n' "$certificate_hashes"
}

# Each executable's own identifier (WD12). The command line client is not in
# WD12's list; it follows the same pattern, the prefix and the executable's
# name, and holds no permission (T10 decision, awaiting the author).
identifier_prefix=io.github.thescottbot
daemon_executable=tfiid
provider_executable=tfii-provider-macos-windows
native_host_executable=tfii-browser-native-host
command_line_executable=tfii
command_line_executables="$daemon_executable $provider_executable $native_host_executable $command_line_executable"

# The panel's bundle. Its identifier is read from AppBundle/Info.plist, which
# the panel's own tests check, so it is not written here again.
panel_bundle_name=tfii.app
panel_executable=TfiiPanel
# SwiftPM's resource bundle for TfiiPanelModel. In an app, Bundle.module looks
# for it in Contents/Resources, and the panel stops at launch without it
# (products/tfii-panel/README.md).
panel_resource_bundle=TfiiPanel_TfiiPanelModel.bundle

# The executables that run under their own LaunchAgent: the daemon (section
# 15) and each provider whose lifecycle tfii owns (WD2). The native host is
# started by the browser and the panel is an app, so neither has one.
#
# Each of these runs from an app bundle of its own, EXECUTABLE.app, holding
# only the executable, an information property list and the app icon, so
# System Settings shows the interrobang beside it in Login Items and in
# Accessibility rather than the generic icon of a bare executable. The
# bundle carries the executable's own identifier and name (WD12). The
# native host and the command line client stay bare: a browser's manifest
# names the host's own path, and the client is run from a terminal.
launch_agent_executables="$daemon_executable $provider_executable"
bare_executables="$native_host_executable $command_line_executable"

# With it the window provider asks macOS for its permission once a run, if it
# has none, so that System Settings lists it. Only its LaunchAgent passes it:
# nobody running the program by hand meets macOS's dialog. The provider names
# it as ASK_FOR_PERMISSION_OPTION in src/provider_values.rs.
ask_for_permission_option=--ask-for-permission

# The app icon, an .icns file make-app-icon.sh makes from the tray icon's
# drawing, in the Resources of the panel and of each background bundle.
app_icon_name=AppIcon
app_icon_file=$app_icon_name.icns

# The packages the four executables are built from, in one build, and the one
# the panel's Rust library is built from.
command_line_packages="tfiid tfii-cli tfii-provider-macos-windows tfii-browser-native-host"
panel_library_package=tfii-drawn-panel-ffi

identifier_for_executable() {
    printf '%s.%s\n' "$identifier_prefix" "$1"
}

# The browsers added to Edge, Chrome and Firefox with browsers.sh: one on a
# line, as FAMILY TEAM IDENTIFIER. It is an ordinary file that any program of
# the user could write, so whoever uses it reads it once, here, and goes by
# what was read. The native host holds its list to the same rule as it is
# compiled (added_browsers.rs), since both words after the family end up in
# what macOS is asked to match.
added_browsers_file="${repository_root:-}/packaging/macos/added-browsers.txt"
most_added_browsers=8

# Leaves the list in added_browsers, sorted, or stops at one that is not right.
read_added_browsers() {
    added_browsers=
    [ -e "$added_browsers_file" ] || return 0
    [ -f "$added_browsers_file" ] || fail "$added_browsers_file is not a file: move it away"
    # Longer than eight of the longest lines. What is cut off a longer file is
    # neither shown nor built in.
    added_browsers=$(head -c 4096 "$added_browsers_file") || fail "$added_browsers_file cannot be read"
    check_added_browsers
}

check_added_browsers() {
    [ -n "$added_browsers" ] || return 0
    added_browser_is_valid "$added_browsers" ||
        fail "$added_browsers_file holds a line that mise run browser:add did not write: remove the file and add your browsers again"
    added_browsers=$(printf '%s\n' "$added_browsers" | LC_ALL=C sort -u)
    [ "$(printf '%s\n' "$added_browsers" | wc -l)" -le "$most_added_browsers" ] ||
        fail "more than $most_added_browsers browsers are added: take one out with mise run browser:remove"
}

# Whether every line of $1 is right.
added_browser_is_valid() {
    right_lines=$(printf '%s\n' "$1" |
        LC_ALL=C grep -c -x -E '(firefox|chromium) [A-Z0-9]{10} [A-Za-z0-9.-]{1,128}') &&
        [ "$right_lines" -eq "$(printf '%s\n' "$1" | wc -l)" ]
}

described_browsers() {
    printf '%s\n' "$added_browsers" | while read -r _ team identifier; do
        printf '  %s, signed by team %s\n' "$identifier" "$team"
    done
}

# What macOS holds a browser to: a Developer ID certificate Apple issued to the
# team, and the identifier. The native host asks the same of the browser that
# starts it (tfii-program-identity).
developer_id_requirement() {
    printf 'anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists and certificate leaf[field.1.2.840.113635.100.6.1.13] exists and certificate leaf[subject.OU] = "%s" and (identifier "%s")' "$1" "$2"
}

# Whether there is a person to ask, and where they would see it.
can_ask() {
    [ -t 0 ] && [ -t 2 ]
}

confirmed() {
    printf '%s Type yes to agree: ' "$1" >&2
    unset answer
    IFS= read -r answer || answer=
    [ "$answer" = yes ]
}

# A package made by package-release.sh holds these scripts too, with this file
# beside them, which gives its version. What they say to a person then leaves
# out the repository and the tools that build from it.
package_version_file="${packaging_folder:-}/package-version"
test_package_ending=-test

is_packaged() {
    [ -f "$package_version_file" ]
}

# Where a version is downloaded from: Homebrew takes the package from there,
# and a person the signed add-on for Firefox.
repository_address=https://github.com/punkdev-fyi/tfii

release_page_for() {
    printf '%s/releases/tag/v%s\n' "$repository_address" "$1"
}

# What a package holds: the signed release, in an archive of its own, and the
# built extension for browsers made from Chromium.
packaged_release_archive=tfii-macos-release.tar.gz
packaged_release_folder=tfii-macos-release
packaged_extension_folder=browser-extension

# Whether the first version is the second or later.
version_is_at_least() {
    [ "$(printf '%s\n%s\n' "$1" "$2" | sort -V | sed -n 1p)" = "$2" ]
}

# The browser extension of a packaged install goes in tfii's own folder, since
# a browser keeps the real path of an extension loaded unpacked, and Homebrew
# removes the folder of each version it upgrades. The marker says it is ours.
extension_marker_name=.tfii-browser-extension
extension_marker_text="tfii browser extension, replaced whole by tfii-setup"

extension_place_is_ours() {
    if [ ! -e "$1" ] && [ ! -L "$1" ]; then
        return 0
    fi
    [ -d "$1" ] && [ ! -L "$1" ] && [ ! -L "$1/$extension_marker_name" ] &&
        [ "$(cat "$1/$extension_marker_name" 2>/dev/null)" = "$extension_marker_text" ]
}

# Where everything goes, all under the user's own folders, so nothing needs
# administrator rights. HOME must already be checked by check_home_folder.
set_install_paths() {
    support_folder="$HOME/Library/Application Support"
    tfii_support_folder="$support_folder/tfii"
    executables_folder="$tfii_support_folder/bin"
    # The daemon's socket folder and its files (shared/protocol/TRANSPORT.md).
    # The daemon leaves the socket and the lock behind when it ends, and
    # tfiid.new only when it is stopped as it starts.
    socket_folder="$tfii_support_folder/socket"
    socket_files="tfiid.sock tfiid.new tfiid.lock"
    receipt_file="$tfii_support_folder/install-receipt"
    browser_extension_folder="$tfii_support_folder/browser-extension"
    launch_agents_folder="$HOME/Library/LaunchAgents"
    logs_folder="$HOME/Library/Logs/tfii"
    launch_domain="gui/$(id -u)"
    # The optional link that lets the command line run by name, with no
    # administrator rights: ~/.local/bin/tfii, pointing at the installed tfii
    # (T26). The installer makes it only when asked; the uninstaller removes
    # it only when it is that link, and never removes the folder.
    installed_command_line="$executables_folder/$command_line_executable"
    command_link_folder="$HOME/.local/bin"
    command_link_path="$command_link_folder/$command_line_executable"
}

# Whether ~/.local/bin/tfii is a symbolic link to the installed tfii, the
# only thing there either script treats as tfii's own.
command_link_is_ours() {
    [ -L "$command_link_path" ] && [ "$(readlink "$command_link_path")" = "$installed_command_line" ]
}

# The bundle a LaunchAgent's executable runs from, in a bin folder, and the
# executable inside it, which the LaunchAgent names.
background_bundle_in() {
    printf '%s/%s.app\n' "$1" "$2"
}

background_program_in() {
    printf '%s/%s.app/Contents/MacOS/%s\n' "$1" "$2" "$2"
}

# Whether a background bundle's place in a bin folder may be replaced: it
# is empty, a link (replaced, what it points to kept), or a folder carrying
# the executable's own identifier. A plain file there, or another app's
# bundle, is not tfii's to replace.
# A place the installer may replace: nothing there, a link (replaced, its
# target kept), or a bundle carrying the expected identifier.
place_holds_nothing_but() {
    if [ -L "$1" ] || [ ! -e "$1" ]; then
        return 0
    fi
    [ -d "$1" ] && [ "$(bundle_identifier "$1")" = "$2" ]
}

background_bundle_place_is_ours() {
    place_holds_nothing_but "$(background_bundle_in "$1" "$2")" "$(identifier_for_executable "$2")"
}

launch_agent_path() {
    printf '%s/%s.plist\n' "$launch_agents_folder" "$(identifier_for_executable "$1")"
}

log_path_for_executable() {
    printf '%s/%s.log\n' "$logs_folder" "$1"
}

# launchctl is named once, so the tests can put a double in its place; they
# never let the real one run.
launch_control() {
    "${TFII_LAUNCHCTL:-launchctl}" "$@"
}

say() {
    printf '%s: %s\n' "$script_name" "$*"
}

fail() {
    printf '%s: %s\n' "$script_name" "$*" >&2
    exit 1
}

# Every change goes through here: a dry run prints what it would do and does
# nothing, and a real run prints what it does, so both show every action.
perform() {
    action_description=$1
    shift
    if [ "$dry_run" = yes ]; then
        printf '%s: would %s\n' "$script_name" "$action_description"
        return 0
    fi
    printf '%s: %s\n' "$script_name" "$action_description"
    "$@"
}

check_home_folder() {
    case ${HOME:-} in
        /*) ;;
        *) fail "HOME must be an absolute path, not '${HOME:-}'" ;;
    esac
    case $HOME in
        *'
'*) fail "HOME holds a line break, which the install receipt cannot record" ;;
    esac
    [ -d "$HOME" ] || fail "HOME is not a folder: $HOME"
    # Trailing slashes are dropped, so every path built from HOME, and every
    # receipt line, is written one way; a HOME with an empty, `.` or `..`
    # component inside is refused, since the receipt would then refuse its
    # own lines.
    while :; do
        case $HOME in
            ?*/) HOME=${HOME%/} ;;
            *) break ;;
        esac
    done
    [ "$HOME" != / ] || fail "HOME is the root folder, where tfii does not install"
    receipt_path_is_plain "$HOME" ||
        fail "HOME holds an empty, '.' or '..' component: $HOME"
    export HOME
}

# The panel goes in an Applications folder, the system's or the user's own,
# and nowhere else: macOS resolves an app outside one to nothing, so System
# Settings could not list it for the Accessibility grant (section 15, WF15).
check_applications_folder() {
    requested_folder=${1%/}
    case $requested_folder in
        /Applications | "$HOME/Applications") applications_folder=$requested_folder ;;
        *) fail "the panel goes in /Applications or $HOME/Applications, not in $1 (WF15)" ;;
    esac
}

# Every file under the paths given that holds the builder's home folder or this
# repository's, by either name where one is reached through a link. A program
# is given to others, and must not say who built it or where.
files_naming_the_builder() {
    builder_folders=$(for builder_folder in "${HOME:-}" "$repository_root"; do
        # No folder, or the root one, would be found in everything.
        case $builder_folder in
            (/?*)
                printf '%s\n' "$builder_folder"
                (cd "$builder_folder" && pwd -P)
                ;;
        esac
    done)
    # grep ends with 1 when no file holds any of them.
    printf '%s\n' "$builder_folders" | LC_ALL=C grep -r -l -a -F -f - "$@" || [ $? -eq 1 ]
}

# What a repository holds, in one line that build-release.sh keeps in the
# release and package-release.sh compares: the commit, which nothing follows
# only when every file is as committed. A file git was told to stop looking at
# counts as changed, since git would not say.
release_source_name=.tfii-source

describe_source() {
    described_commit=$(git -C "$1" rev-parse HEAD 2>/dev/null) || {
        printf 'no commit\n'
        return 0
    }
    if described_changes=$(git -C "$1" status --porcelain --untracked-files=normal 2>/dev/null) &&
        [ -z "$described_changes" ] && ! git -C "$1" ls-files -v | grep -q '^[a-zS]'; then
        printf '%s\n' "$described_commit"
    else
        printf '%s with changes\n' "$described_commit"
    fi
}

# The identifier an artefact is signed with, or nothing if it is unsigned.
signed_identifier() {
    signature_description "$1" | sed -n 's/^Identifier=//p'
}

# What codesign says of an artefact's signature. A line an identifier or a
# folder's name could forge with a line break is refused by the checks below,
# which take each line only when it is there once.
signature_description() {
    codesign --display --verbose=1 "$1" 2>&1
}

# Whether an artefact is signed with the hardened runtime: without it, any
# program of the same user can start it with a library of its own loaded, and
# use the Accessibility grant macOS gave it. codesign describes one
# architecture of several, so one built for more than one is refused.
has_hardened_runtime() {
    description=$(signature_description "$1") || return 1
    [ "$(printf '%s\n' "$description" | grep -c '^CodeDirectory ')" -eq 1 ] &&
        [ "$(printf '%s\n' "$description" | grep -c '^Format=')" -eq 1 ] &&
        printf '%s\n' "$description" | grep -q '^Format=.*Mach-O thin (' &&
        printf '%s\n' "$description" |
        grep -q '^CodeDirectory .* flags=0x[0-9a-f]*([a-z,-]*runtime[a-z,-]*)'
}

# The entitlements an artefact is signed with, or nothing. Fails when they
# cannot be read.
signed_entitlements() {
    codesign --display --entitlements - "$1" 2>/dev/null
}

# Whether an app bundle holds one program and no more, the one its information
# property list names: the one codesign describes for the bundle.
holds_only_its_own_program() {
    named_program=$(plutil -extract CFBundleExecutable raw -o - "$1/Contents/Info.plist" 2>/dev/null) &&
        [ "$(ls -A "$1/Contents/MacOS")" = "$named_program" ]
}

check_signed_with_identifier() {
    checked_path=$1
    expected_identifier=$2
    codesign --verify --strict "$checked_path" 2>/dev/null ||
        fail "$checked_path is not validly signed"
    found_identifier=$(signed_identifier "$checked_path")
    [ "$found_identifier" = "$expected_identifier" ] ||
        fail "$checked_path is signed as '$found_identifier', not $expected_identifier (WD12)"
    has_hardened_runtime "$checked_path" ||
        fail "$checked_path is signed without the hardened runtime, or for several architectures (WD12): build the release again"
    found_entitlements=$(signed_entitlements "$checked_path") ||
        fail "the entitlements of $checked_path cannot be read"
    [ -z "$found_entitlements" ] ||
        fail "$checked_path is signed with entitlements, and tfii asks for none (WD12)"
    [ ! -d "$checked_path" ] || holds_only_its_own_program "$checked_path" ||
        fail "$checked_path holds a program other than the one it names"
}

# Every program and bundle of a release folder is there, signed as it should
# be and named as it should be, or the script stops. Leaves the panel's path in
# release_panel and its identifier in panel_identifier.
check_release_programs() {
    checked_release=$1
    release_panel="$checked_release/$panel_bundle_name"
    for executable in $bare_executables; do
        [ -f "$checked_release/bin/$executable" ] && [ -x "$checked_release/bin/$executable" ] ||
            fail "$checked_release/bin/$executable is not an executable file"
        check_signed_with_identifier "$checked_release/bin/$executable" \
            "$(identifier_for_executable "$executable")"
    done
    # A release from before the background bundles holds those executables bare,
    # and is refused here: its LaunchAgents would have nothing to run.
    for executable in $launch_agent_executables; do
        release_bundle=$(background_bundle_in "$checked_release/bin" "$executable")
        release_program=$(background_program_in "$checked_release/bin" "$executable")
        [ -d "$release_bundle" ] && [ ! -L "$release_bundle" ] ||
            fail "$release_bundle is missing: rebuild the release with build-release.sh"
        [ -f "$release_program" ] && [ -x "$release_program" ] ||
            fail "$release_program is not an executable file"
        [ "$(bundle_identifier "$release_bundle")" = "$(identifier_for_executable "$executable")" ] ||
            fail "$release_bundle does not carry the identifier $(identifier_for_executable "$executable")"
        check_signed_with_identifier "$release_bundle" "$(identifier_for_executable "$executable")"
    done
    [ -d "$release_panel" ] || fail "$release_panel is missing"
    [ -d "$release_panel/Contents/Resources/$panel_resource_bundle" ] ||
        fail "$release_panel has no $panel_resource_bundle in Contents/Resources, so the panel would stop at launch"
    panel_identifier=$(bundle_identifier "$release_panel")
    [ -n "$panel_identifier" ] || fail "$release_panel has no bundle identifier"
    check_signed_with_identifier "$release_panel" "$panel_identifier"
}

is_signed_ad_hoc() {
    signature_description "$1" | grep -q 'flags=.*adhoc'
}

# What a property list holds at a key, or nothing. Before macOS 26 plutil gives
# its complaint about a missing key as output, where the value would be, so the
# output counts only when it succeeds.
property_list_value() {
    if extracted_value=$(plutil -extract "$2" "${3:-raw}" -o - "$1" 2>/dev/null); then
        printf '%s\n' "$extracted_value"
    fi
}

# The identifier in a bundle's information property list, or nothing.
bundle_identifier() {
    property_list_value "$1/Contents/Info.plist" CFBundleIdentifier
}

launch_agent_is_loaded() {
    launch_control print "$launch_domain/$1" >/dev/null 2>&1
}

# bootout returns before launchd has removed the service, and a bootstrap
# straight after it fails, so this looks for up to ten seconds for it to go,
# as The Front Buttons' installer does. The service is launchd's process and
# not a child of this script, so `wait` cannot be used, and `launchctl bootout
# --wait` may, by its own help, block for ever.
stop_launch_agent() {
    stopped_label=$1
    launch_control bootout "$launch_domain/$stopped_label" || return 1
    wait_rounds=0
    while launch_agent_is_loaded "$stopped_label"; do
        wait_rounds=$((wait_rounds + 1))
        if [ "$wait_rounds" -ge 100 ]; then
            printf '%s: %s did not stop within ten seconds\n' "$script_name" "$stopped_label" >&2
            return 1
        fi
        sleep 0.1
    done
}

stop_launch_agent_if_loaded() {
    stopped_executable=$1
    stopped_label=$(identifier_for_executable "$stopped_executable")
    if launch_agent_is_loaded "$stopped_label"; then
        perform "stop the LaunchAgent $stopped_label" stop_launch_agent "$stopped_label"
    fi
}

# pgrep and pkill read their pattern as an extended regular expression, so
# every character with a meaning there is escaped: a home folder's name may
# hold parentheses, brackets or a plus sign.
literal_pattern() {
    printf '%s\n' "$1" | sed 's/[][\\.*^$+?(){}|]/\\&/g'
}

# Stops a panel running from the given bundle, so its files are not removed
# or replaced under it. Only processes whose whole command line is that
# bundle's executable are signalled.
stop_panel_running_from() {
    running_pattern=$(literal_pattern "$1/Contents/MacOS/$panel_executable")
    if pgrep -f -x "$running_pattern" >/dev/null 2>&1; then
        perform "stop the panel running from $1" pkill -f -x "$running_pattern"
    fi
}

# Whether a list of lines holds the given line exactly. No pipe is used: a
# reader such as grep -q that stops at its first match closes the pipe, and
# where SIGPIPE is ignored, as git ignores it for its hooks, a shell writer
# then fails on every write and keeps its unwritten output buffered, which
# bash flushes into the next command substitution, so a loop's variable
# grows without end.
list_holds_line() {
    case "
$2
" in
        *"
$1
"*) return 0 ;;
    esac
    return 1
}

receipt_holds_line() {
    [ -f "$receipt_file" ] && grep -F -x -q "$1" "$receipt_file"
}

record_in_receipt() {
    if [ "$dry_run" != yes ] && ! receipt_holds_line "$1"; then
        printf '%s\n' "$1" >>"$receipt_file"
    fi
}

# The only places the panel is ever put (section 15, WF15).
panel_places() {
    printf '%s\n' "/Applications/$panel_bundle_name" "$HOME/Applications/$panel_bundle_name"
}

# The receipt is a plain file in the user's folder, so it is trusted only
# for what the installer could have written: a panel line naming one of the
# two panel places, and a folder line naming a folder the installer creates
# or one of its parents below HOME, or a browser's NativeMessagingHosts
# folder under Application Support, or a folder holding one the receipt
# also names.
# A receipt path must be absolute, with no empty, `.` or `..` component, so
# it cannot name one place as text and another on disk.
receipt_path_is_plain() {
    case $1 in
        /*) ;;
        *) return 1 ;;
    esac
    case "$1/" in
        *//* | */./* | */../*) return 1 ;;
    esac
    return 0
}

# Whether any folder on the path below HOME is a symbolic link, so the path
# would lead somewhere other than it reads.
passes_through_a_link_below_home() {
    case $1 in
        "$HOME"/*) remaining_below_home=${1#"$HOME"/} ;;
        *) return 1 ;;
    esac
    walked_so_far=$HOME
    while [ -n "$remaining_below_home" ]; do
        case $remaining_below_home in
            */*)
                walked_so_far="$walked_so_far/${remaining_below_home%%/*}"
                remaining_below_home=${remaining_below_home#*/}
                ;;
            *)
                walked_so_far="$walked_so_far/$remaining_below_home"
                remaining_below_home=
                ;;
        esac
        [ -L "$walked_so_far" ] && return 0
    done
    return 1
}

# A panel line must name one of the two panel places exactly. Its one folder
# below HOME, ~/Applications, may be a link: the installer accepts that as
# the user's Applications folder and places the panel through it, and the
# panel's own place being a link is left alone by both scripts.
receipt_panel_is_allowed() {
    receipt_path_is_plain "$1" && list_holds_line "$1" "$(panel_places)"
}

# Each walk up is bounded: it stops at HOME, at the root, when dirname
# gives back what it was given, or after 64 steps, whichever comes first.
installer_folders_and_parents() {
    for installer_folder in "$tfii_support_folder" "$executables_folder" "$logs_folder" \
        "$launch_agents_folder" "$HOME/Applications"; do
        walk_steps=0
        while [ "$installer_folder" != "$HOME" ] && [ "$installer_folder" != / ] &&
            [ "$walk_steps" -lt 64 ]; do
            printf '%s\n' "$installer_folder"
            parent_folder=$(dirname "$installer_folder")
            [ "$parent_folder" != "$installer_folder" ] || break
            installer_folder=$parent_folder
            walk_steps=$((walk_steps + 1))
        done
    done
}

receipt_folder_is_allowed() {
    allowed_candidate=$1
    receipt_path_is_plain "$allowed_candidate" || return 1
    passes_through_a_link_below_home "$allowed_candidate" && return 1
    list_holds_line "$allowed_candidate" "$(installer_folders_and_parents)" && return 0
    # Installers before T10b's fix recorded the daemon's socket folder when
    # the daemon made it during registration; the line is accepted, and the
    # folder removed once empty, as the uninstaller removes it anyway.
    [ "$allowed_candidate" = "$socket_folder" ] && return 0
    case $allowed_candidate in
        # A case pattern's star also matches a slash, so this is any depth.
        "$support_folder"/*/NativeMessagingHosts) return 0 ;;
        "$support_folder"/*)
            list_holds_line "$allowed_candidate/NativeMessagingHosts" "$(receipt_entries folder)" && return 0
            ;;
    esac
    return 1
}

# The receipt's entries of one kind, one path per line, in the order written.
receipt_entries() {
    entry_kind=$1
    if [ -f "$receipt_file" ]; then
        sed -n "s/^$entry_kind //p" "$receipt_file"
    fi
}
