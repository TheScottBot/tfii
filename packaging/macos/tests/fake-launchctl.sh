#!/bin/sh
# A stand in for launchctl in the packaging tests: it keeps which labels are
# loaded as files in a folder of its own and records every call, so the
# tests see what the scripts asked launchd to do without launchd doing it.
# Only print, bootstrap and bootout are known; anything else fails, so a
# script that starts using another subcommand fails its tests until this
# stand in learns it. TFII_FAKE_LAUNCHCTL_STATE names the folder.

set -eu

state_folder=${TFII_FAKE_LAUNCHCTL_STATE:?TFII_FAKE_LAUNCHCTL_STATE is not set}
loaded_folder="$state_folder/loaded"
mkdir -p "$loaded_folder"
printf '%s\n' "$*" >>"$state_folder/calls"

expected_domain="gui/$(id -u)"

case ${1:-} in
    print)
        label=${2#"$expected_domain/"}
        # launchctl print reports an unknown service with status 113.
        [ -f "$loaded_folder/$label" ] || exit 113
        printf 'service = %s\n' "$label"
        ;;
    bootstrap)
        [ "$2" = "$expected_domain" ] || { printf 'fake launchctl: domain %s\n' "$2" >&2; exit 2; }
        plutil -lint -s "$3" || exit 5
        label=$(plutil -extract Label raw -o - "$3")
        # A second bootstrap of a loaded label fails, as launchd's does.
        [ ! -f "$loaded_folder/$label" ] || exit 5
        printf '%s\n' "$3" >"$loaded_folder/$label"
        ;;
    bootout)
        label=${2#"$expected_domain/"}
        [ -f "$loaded_folder/$label" ] || exit 113
        rm "$loaded_folder/$label"
        ;;
    *)
        printf 'fake launchctl: unknown subcommand %s\n' "${1:-}" >&2
        exit 64
        ;;
esac
