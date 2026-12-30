#!/bin/sh
# Prints the path of the signed Firefox add-on of this checkout's version, as
# publish-addon.sh keeps it.
#
#     sh products/browser-bridge/extension/scripts/find-signed-addon.sh
set -eu

extension_directory="$(cd "$(dirname "$0")/.." && pwd)"
version="$(node -p 'JSON.parse(require("node:fs").readFileSync(process.argv[1], "utf8")).extension_version' \
    "$extension_directory/../bridge-values.json")"
for signed_addon in "$extension_directory/signed"/*-"$version".xpi; do
    if [ -f "$signed_addon" ]; then
        printf '%s\n' "$signed_addon"
        exit 0
    fi
done
printf 'find-signed-addon: no signed %s in %s: run mise run firefox:publish\n' \
    "$version" "$extension_directory/signed" >&2
exit 1
