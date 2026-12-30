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
# without being shown. They are given to web-ext in its environment only, and
# are never written down, printed or put on a command line.
#
# web-ext and all it depends on are held at the versions in
# `extension/signing/pnpm-lock.yaml`, since it is given the keys.
# TFII_WEB_EXT names another program in its place, for the tests.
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

if [ -n "${TFII_WEB_EXT:-}" ]; then
    web_ext="$TFII_WEB_EXT"
else
    say "installing the signing tool at its locked versions"
    (cd "$extension_directory/signing" && pnpm install --frozen-lockfile --silent)
    web_ext="$extension_directory/signing/node_modules/.bin/web-ext"
fi

if [ -z "${WEB_EXT_API_KEY:-}" ]; then
    ask_without_showing "JWT issuer, with its user: prefix" WEB_EXT_API_KEY
    WEB_EXT_API_KEY="$answer"
fi
if [ -z "${WEB_EXT_API_SECRET:-}" ]; then
    ask_without_showing "JWT secret" WEB_EXT_API_SECRET
    WEB_EXT_API_SECRET="$answer"
fi
export WEB_EXT_API_KEY WEB_EXT_API_SECRET

say "sending $version to Mozilla, and waiting for it to be signed"
mkdir -p "$signed_directory"
# A configuration file for web-ext in the home folder could change what is
# sent or where, so none is read.
if ! "$web_ext" sign --no-config-discovery --no-input --channel unlisted \
    --source-dir "$build_directory" --artifacts-dir "$signed_directory"; then
    fail "web-ext failed. The upload may still have arrived: look for $version on the Developer Hub before trying again, and if it is signed there, download it into $signed_directory"
fi

for signed_addon in "$signed_directory"/*-"$version".xpi; do
    [ -f "$signed_addon" ] || fail "web-ext left no signed add-on for $version in $signed_directory"
    # web-ext leaves a note of the upload in the build, which is not part of it.
    rm -f "$build_directory/.amo-upload-uuid" "$build_directory/.web-extension-id"
    # One that is something else is kept to look at, under a name nothing installs.
    if ! sh "$extension_directory/scripts/check-signed-addon.sh" "$signed_addon"; then
        mv "$signed_addon" "$signed_addon.refused"
        fail "what came back is not this build: it is kept as $signed_addon.refused, and must not be installed"
    fi
done
say "$version holds the build of commit $commit: record it and the SHA-256 above in products/browser-bridge/CHANGELOG.md"
say "to install it: mise run firefox:install, or open it in Firefox"
