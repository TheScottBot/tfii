#!/bin/sh
# Chooses which browsers, besides Edge, Chrome and Firefox, may start a tfii
# signed with a certificate (WD6). macOS, POSIX sh, from anywhere:
#
#     sh packaging/macos/browsers.sh add [/Applications/NAME.app]
#     sh packaging/macos/browsers.sh list
#     sh packaging/macos/browsers.sh remove IDENTIFIER
#
# or mise run browser:add, browser:list and browser:remove. The app is only
# read. The choice is kept in added-browsers.txt beside this script, which git
# ignores, and changes nothing by itself: the next build shows it, asks again
# and makes it part of tfii (build-release.sh).

set -eu

script_name=browsers
packaging_folder=$(cd "$(dirname "$0")" && pwd)
repository_root=$(cd "$packaging_folder/../.." && pwd)
. "$packaging_folder/packaging-library.sh"

usage() {
    fail "usage: browsers.sh add [APP] | list | remove IDENTIFIER"
}

# Text of an app's own choosing, for the screen: at most 60 bytes, and nothing
# but plain ASCII, so it cannot start a line, move about or hide.
shown() {
    printf '%s' "$1" | LC_ALL=C tr -c ' -~' '?' | cut -c 1-60
}

from_information_list() {
    plutil -extract "$1" "${2:-raw}" -o - "$app_path/Contents/Info.plist" 2>/dev/null || true
}

# The rest of the one line of codesign's description that starts with $1. A
# name with a line break in it could add a second, which is refused.
signature_line() {
    [ "$(printf '%s\n' "$signature" | grep -c "^$1")" -eq 1 ] || return 0
    printf '%s\n' "$signature" | sed -n "s/^$1//p"
}

# Leaves family, team, identifier and signer, or stops. What is shown is what
# macOS then finds true of the app, and what the native host will ask for.
read_signature() {
    signature=$(codesign --display --verbose=2 "$app_path" 2>&1) ||
        fail "that app is not signed, so nothing can show it is the same one later"
    identifier=$(signature_line Identifier=)
    team=$(signature_line TeamIdentifier=)
    signer=$(signature_line 'Authority=Developer ID Application: ')
    [ -n "$signer" ] ||
        fail "that app is not signed with a Developer ID, which Apple gives to other makers it knows and is how tfii tells a browser from an imitation"
    # Quoted in what macOS is asked below, so it may not end the quotation.
    case $signer in
        *[\"\\]*) fail "that app's maker has a name that tfii does not take" ;;
    esac
    added_browser_is_valid "firefox $team $identifier" ||
        fail "that app's signature holds an identifier or a team that tfii does not take"
    check_no_other_code_gets_in
    # The maker's name with the rest, so the one shown is the certificate's.
    codesign --verify --strict -R "=$(developer_id_requirement "$team" "$identifier") and certificate leaf[subject.CN] = \"Developer ID Application: $signer\"" \
        "$app_path" 2>/dev/null ||
        fail "that app is not as its maker signed it: download it again from its maker"
}

# Stops for an app any program could put its own code in, and so speak as.
# Each processor's part of an app has flags and entitlements of its own. Asked
# for a part that is not there, codesign gives the nearest one that is.
check_no_other_code_gets_in() {
    parts_checked=0
    for architecture in arm64 arm64e x86_64 x86_64h; do
        architecture_signature=$(codesign --display --verbose=2 --architecture "$architecture" "$app_path" 2>&1) || continue
        printf '%s\n' "$architecture_signature" |
            grep -q '^CodeDirectory .* flags=0x[0-9a-f]*([a-z,-]*runtime[a-z,-]*)' ||
            fail "that app is signed without the hardened runtime, so any program could put its own code in it"
        entitlements=$(codesign --display --entitlements - --xml --architecture "$architecture" "$app_path" 2>/dev/null) ||
            fail "what that app's signature allows cannot be read"
        case $entitlements in
            *com.apple.security.get-task-allow*) lets_code_in=yes ;;
            *com.apple.security.cs.allow-dyld-environment-variables*)
                case $entitlements in
                    *com.apple.security.cs.disable-library-validation*) lets_code_in=yes ;;
                    *) lets_code_in=no ;;
                esac
                ;;
            *) lets_code_in=no ;;
        esac
        [ "$lets_code_in" = no ] ||
            fail "that app is signed to let other programs put their own code in it, so tfii could not tell it from them"
        parts_checked=$((parts_checked + 1))
    done
    [ "$parts_checked" -gt 0 ] || fail "that app is not made for this Mac's processors"
}

# Leaves the family, or stops for an app that would never start tfii's helper.
# A browser starts it from a manifest in a folder of its own choosing, and
# tfii registers in three. Browsers made from Firefox read Mozilla's; those made
# from Chromium read their own, which Info.plist names, but for Brave, which
# reads Chrome's.
read_family() {
    url_types=$(from_information_list CFBundleURLTypes json)
    case $url_types in
        *'"http"'*'"https"'* | *'"https"'*'"http"'*) ;;
        *) fail "that app does not open web pages, so it is not a browser" ;;
    esac
    if [ -f "$app_path/Contents/Resources/application.ini" ] && [ -f "$app_path/Contents/MacOS/XUL" ]; then
        family=firefox
        registered_folder=Firefox
        return
    fi
    family=chromium
    registered_folder=$(from_information_list CrProductDirName)
    case $identifier in
        com.brave.Browser | com.brave.Browser.*) registered_folder=Google/Chrome ;;
    esac
    case $registered_folder in
        'Google/Chrome' | 'Microsoft Edge') ;;
        '') fail "that app is not made from Firefox or Chromium in a way tfii knows, so tfii cannot work with it" ;;
        *) fail "that browser looks for helpers in a folder of its own ($(shown "$registered_folder")), where tfii does not put one, so adding it would do nothing" ;;
    esac
}

# Whether the native host's own list, before its tests, names the word.
is_built_in() {
    sed '/^#\[cfg(test)\]/,$d' "$repository_root/products/browser-bridge/native-host/src/browser_program.rs" |
        grep -F "\"$1\"" >/dev/null
}

add_browser() {
    can_ask || fail "a browser is added only by a person at a terminal"
    app_path=${1:-}
    if [ -z "$app_path" ]; then
        printf 'Drag the browser here from Applications, then press Return: ' >&2
        # Without -r, since Terminal puts a backslash before each space.
        # shellcheck disable=SC2162
        read app_path || app_path=
    fi
    # Some terminals put quotes round a path dragged into them.
    case $app_path in
        "'"*"'") app_path=${app_path#?} && app_path=${app_path%?} ;;
    esac
    case $app_path in
        /*) ;;
        *) fail "give the browser's whole path, such as /Applications/NAME.app" ;;
    esac
    [ -f "$app_path/Contents/Info.plist" ] || fail "there is no app at $(shown "$app_path")"
    read_added_browsers
    read_signature
    read_family
    if is_built_in "$team" && is_built_in "$identifier"; then
        say "$identifier is always allowed, so there is nothing to add"
        return
    fi
    added_browser="$family $team $identifier"
    if list_holds_line "$added_browser" "$added_browsers"; then
        say "$identifier was added already: mise run refresh brings it in"
        return
    fi
    added_browsers=$(printf '%s\n%s\n' "$added_browsers" "$added_browser" | sed '/^$/d')
    check_added_browsers

    # tfii registers only where that folder is, and the browser whose folder it
    # is may never have been on this Mac.
    folder_to_make="$HOME/Library/Application Support/$registered_folder"
    [ ! -d "$folder_to_make" ] || folder_to_make=
    cat >&2 <<QUESTION

  It calls itself:   "$(shown "$(from_information_list CFBundleName)")"
  It is signed by:   $(shown "$signer")
  In the build:      $identifier, signed by team $team

The first line is only what the app says. The second is from the certificate
Apple gave its maker. Say yes if you know that maker: whatever they sign with
this identifier will be able to tell tfii which tabs are open. The build shows
the third line again.

QUESTION
    [ "$(shown "$signer")" = "$signer" ] || cat >&2 <<NAME
The maker's name has letters that are not shown here, each as a question mark.
Its team is $team: say yes only if the maker gives that as theirs.

NAME
    [ -z "$folder_to_make" ] || cat >&2 <<FOLDER
This browser looks for tfii in $registered_folder's folder, which this Mac does
not have. Saying yes also makes it, empty:
  ~/Library/Application Support/$registered_folder

FOLDER
    confirmed "Let it start tfii's helper?" || fail "nothing was added"
    [ -z "$folder_to_make" ] || mkdir -p "$folder_to_make" 2>/dev/null ||
        fail "~/Library/Application Support/$registered_folder could not be made, so nothing was added"
    write_added_browsers
    say "added. The tfii you have is unchanged: mise run refresh builds it in, and asks once more"
}

remove_browser() {
    read_added_browsers
    kept_browsers=$(printf '%s\n' "$added_browsers" | awk -v identifier="$1" '$3 != identifier')
    [ "$kept_browsers" != "$added_browsers" ] || fail "no browser of that identifier was added: see mise run browser:list"
    added_browsers=$kept_browsers
    write_added_browsers
    say "removed. mise run refresh builds tfii without it"
}

# Written whole beside its place and moved into it.
write_added_browsers() {
    printf '%s\n' "$added_browsers" | sed '/^$/d' >"$added_browsers_file.partial"
    mv -f "$added_browsers_file.partial" "$added_browsers_file"
}

case ${1:-} in
    add) [ $# -le 2 ] || usage; add_browser "${2:-}" ;;
    list)
        [ $# -eq 1 ] || usage
        read_added_browsers
        printf 'Always allowed: Edge, Chrome and Firefox.\n'
        [ -z "$added_browsers" ] || printf 'Added, for the next build:\n%s\n' "$(described_browsers)"
        ;;
    remove) [ $# -eq 2 ] || usage; remove_browser "$2" ;;
    *) usage ;;
esac
