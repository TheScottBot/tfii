#!/bin/sh
# Checks a signed Firefox add-on against this checkout's own build: every
# file but the signature Mozilla adds must be byte for byte the same, but for
# the line feed that ends manifest.json, which the signing tool drops.
#
#   sh products/browser-bridge/extension/scripts/check-signed-addon.sh <file.xpi>
#
# Build first (`sh .githooks/checks.sh typescript`), from the commit the add-on
# was built from. Nothing in the add-on is run.
set -eu

if [ "$#" -ne 1 ] || [ ! -f "$1" ]; then
    printf 'usage: check-signed-addon.sh <file.xpi>\n' >&2
    exit 2
fi
extension_directory="$(cd "$(dirname "$0")/.." && pwd)"
build_directory="$extension_directory/build/firefox"
if [ ! -f "$build_directory/manifest.json" ]; then
    printf 'check-signed-addon: no build at %s: build the extension first\n' "$build_directory" >&2
    exit 2
fi

unpacked_directory="$(mktemp -d "${TMPDIR:-/tmp}/tfii-signed-addon.XXXXXX")"
trap 'rm -rf "$unpacked_directory"' EXIT
unzip -q "$1" -d "$unpacked_directory"
if [ ! -d "$unpacked_directory/META-INF" ]; then
    printf 'check-signed-addon: the add-on is not signed: it has no META-INF\n' >&2
    exit 1
fi
rm -rf "$unpacked_directory/META-INF"
signed_manifest="$(cat "$unpacked_directory/manifest.json")"
printf '%s\n' "$signed_manifest" >"$unpacked_directory/manifest.json"
if ! diff -r "$unpacked_directory" "$build_directory"; then
    printf 'check-signed-addon: the add-on is not this build\n' >&2
    exit 1
fi
printf 'check-signed-addon: the add-on is this build, signed\n'
shasum -a 256 "$1"
