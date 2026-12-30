#!/bin/sh
# Has Mozilla sign the Firefox add-on, unlisted, and checks that what comes
# back is this checkout's build. macOS, POSIX sh, from anywhere:
#
#     sh products/browser-bridge/extension/scripts/publish-addon.sh
#
# Build first (`sh .githooks/checks.sh typescript`); `mise run firefox:publish`
# does both. The signed add-on goes in `extension/signed`, which git ignores.
#
# The keys come from https://addons.mozilla.org/developers/addon/api/key/.
# They are taken from WEB_EXT_API_KEY and WEB_EXT_API_SECRET, or else asked for
# without being shown. They are given to sign-addon.mjs in its environment
# only, and are never written down, printed or put on a command line. That
# script needs nothing but Node, so no package is near the keys.
# TFII_SIGN_ADDON names another program in its place, for the tests.
#
# A run that was stopped is taken up by the next: a version Mozilla already
# has is downloaded and checked, not sent again.
set -eu

fail() {
    printf 'publish-addon: %s\n' "$*" >&2
    exit 1
}

say() {
    printf 'publish-addon: %s\n' "$*"
}

extension_directory="$(cd "$(dirname "$0")/.." && pwd)"
build_directory="$extension_directory/build/firefox"
signed_directory="$extension_directory/signed"

[ -f "$build_directory/manifest.json" ] ||
    fail "no build at $build_directory: build the extension first"
version="$(node -p 'JSON.parse(require("node:fs").readFileSync(process.argv[1], "utf8")).version' \
    "$build_directory/manifest.json")"

# The changelog records which commit a signed add-on holds, so there must be
# one that does.
[ -z "$(git -C "$extension_directory" status --porcelain)" ] ||
    fail "there are changes not committed: commit them first, so the add-on is the build of a commit"
commit="$(git -C "$extension_directory" rev-parse HEAD)"

# Mozilla signs each version once.
for earlier in "$signed_directory"/*-"$version".xpi; do
    [ ! -e "$earlier" ] ||
        fail "$version is signed already, at $earlier: raise extension_version in products/browser-bridge/bridge-values.json"
done

ask_without_showing() {
    [ -t 0 ] || fail "$2 is not set, and there is no terminal to ask in"
    terminal_settings="$(stty -g)"
    trap 'stty "$terminal_settings"' EXIT
    trap 'exit 130' INT
    trap 'exit 143' TERM
    # Hidden before it is asked for, so nothing typed or pasted early shows.
    stty -echo
    printf '%s: ' "$1" >&2
    IFS= read -r answer
    stty "$terminal_settings"
    trap - EXIT INT TERM
    printf '\n' >&2
    [ -n "$answer" ] || fail "nothing was entered"
}

if [ -z "${WEB_EXT_API_KEY:-}" ]; then
    ask_without_showing "JWT issuer, with its user: prefix" WEB_EXT_API_KEY
    WEB_EXT_API_KEY="$answer"
fi
if [ -z "${WEB_EXT_API_SECRET:-}" ]; then
    ask_without_showing "JWT secret" WEB_EXT_API_SECRET
    WEB_EXT_API_SECRET="$answer"
fi
export WEB_EXT_API_KEY WEB_EXT_API_SECRET

packing_directory="$(mktemp -d "${TMPDIR:-/tmp}/tfii-publish-addon.XXXXXX")"
trap 'rm -rf "$packing_directory"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
(cd "$build_directory" && zip -q -X -r "$packing_directory/build.zip" .)
signed_addon="$packing_directory/signed.xpi"
if [ -n "${TFII_SIGN_ADDON:-}" ]; then
    "$TFII_SIGN_ADDON" "$packing_directory/build.zip" "$signed_addon"
else
    node "$extension_directory/scripts/sign-addon.mjs" "$packing_directory/build.zip" "$signed_addon"
fi || fail "$version was not signed. Run this again to go on from where Mozilla is, or look for it on the Developer Hub"

mkdir -p "$signed_directory"
kept_addon="$signed_directory/tfii-browser-bridge-$version.xpi"
# One that is something else is kept to look at, under a name nothing installs.
if ! sh "$extension_directory/scripts/check-signed-addon.sh" "$signed_addon"; then
    mv "$signed_addon" "$kept_addon.refused"
    fail "what came back is not this build: it is kept as $kept_addon.refused, and must not be installed"
fi
mv "$signed_addon" "$kept_addon"
say "kept as $kept_addon"
say "$version holds the build of commit $commit: record it and the SHA-256 above in products/browser-bridge/CHANGELOG.md"
say "to install it: mise run firefox:install, or open it in Firefox"
