#!/bin/sh
# Tests publish-addon.sh, find-signed-addon.sh and check-signed-addon.sh in a
# scratch repository, with a stand in for web-ext: nothing is sent anywhere
# and no real key is used. Run by the checks stage `typescript`.
#
#     sh products/browser-bridge/extension/scripts/test-publish-addon.sh
set -eu

scripts_directory="$(cd "$(dirname "$0")" && pwd)"
scratch="$(mktemp -d "${TMPDIR:-/tmp}/tfii-publish-addon.XXXXXX")"
trap 'rm -rf "$scratch"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

# A git hook runs this with the real repository named in the environment.
unset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE WEB_EXT_API_KEY WEB_EXT_API_SECRET

bridge="$scratch/repository/bridge"
extension="$bridge/extension"
mkdir -p "$extension/scripts" "$extension/build/firefox"
cp "$scripts_directory/publish-addon.sh" "$scripts_directory/find-signed-addon.sh" \
    "$scripts_directory/check-signed-addon.sh" "$extension/scripts/"
printf '{ "extension_version": "9.8.7" }\n' >"$bridge/bridge-values.json"
printf '{ "version": "9.8.7" }\n' >"$extension/build/firefox/manifest.json"
printf 'const built = true;\n' >"$extension/build/firefox/background.js"
printf 'build/\nsigned/\n' >"$scratch/repository/.gitignore"
git -C "$scratch/repository" init -q
git -C "$scratch/repository" add -A
git -C "$scratch/repository" -c user.name=Test -c user.email=test@example.invalid \
    -c commit.gpgsign=false -c core.hooksPath=/dev/null commit -q -m "test(scratch): a build"

# Records what it was given, then packs the build as Mozilla returns it.
cat >"$scratch/web-ext" <<'STAND_IN'
#!/bin/sh
set -eu
printf '%s\n' "$@" >"$SCRATCH/arguments"
printf '%s %s\n' "$WEB_EXT_API_KEY" "$WEB_EXT_API_SECRET" >"$SCRATCH/keys"
[ "${STAND_IN_FAILS:-no}" = no ] || exit 1
while [ $# -gt 0 ]; do
    case $1 in
        --source-dir) source_directory=$2 ;;
        --artifacts-dir) artifacts_directory=$2 ;;
    esac
    shift
done
printf 'upload\n' >"$source_directory/.amo-upload-uuid"
mkdir "$SCRATCH/packed" "$SCRATCH/packed/META-INF"
cp "$source_directory"/* "$SCRATCH/packed/"
printf 'signature\n' >"$SCRATCH/packed/META-INF/mozilla.rsa"
[ "${STAND_IN_CHANGES:-no}" = no ] || printf 'changed\n' >"$SCRATCH/packed/background.js"
(cd "$SCRATCH/packed" && zip -q -r "$artifacts_directory/abc-9.8.7.xpi" .)
rm -r "$SCRATCH/packed"
STAND_IN
chmod +x "$scratch/web-ext"
SCRATCH="$scratch"
export SCRATCH

failures=0
expect() {
    description=$1
    shift
    if ! "$@"; then
        printf 'test-publish-addon: FAILED: %s\n' "$description" >&2
        cat "$scratch/output" >&2
        failures=$((failures + 1))
    fi
}
publish() {
    publish_status=0
    TFII_WEB_EXT="$scratch/web-ext" sh "$extension/scripts/publish-addon.sh" \
        >"$scratch/output" 2>&1 </dev/null || publish_status=$?
}
publish_with_keys() {
    publish_status=0
    env WEB_EXT_API_KEY=user:1 WEB_EXT_API_SECRET=not-a-secret "$@" TFII_WEB_EXT="$scratch/web-ext" \
        sh "$extension/scripts/publish-addon.sh" >"$scratch/output" 2>&1 </dev/null || publish_status=$?
}
refused() { [ "$publish_status" -ne 0 ]; }
accepted() { [ "$publish_status" -eq 0 ]; }
says() { grep -q -F -e "$1" "$scratch/output"; }
nothing_sent() { [ ! -e "$scratch/arguments" ]; }
without() { ! "$@"; }

publish
expect "no keys and no terminal is refused" refused
expect "it names the missing key" says "WEB_EXT_API_KEY is not set"
expect "nothing is sent without keys" nothing_sent

printf 'changed\n' >"$scratch/repository/note"
publish_with_keys
expect "a change not committed is refused" refused
expect "nothing is sent with a change not committed" nothing_sent
rm "$scratch/repository/note"

publish_with_keys STAND_IN_FAILS=yes
expect "a failure of web-ext is a failure" refused
expect "it says where to look" says "Developer Hub"

publish_with_keys STAND_IN_CHANGES=yes
expect "an add-on that is not the build is refused" refused
expect "it says so" says "the add-on is not this build"
expect "it is not found as one to install" without sh "$extension/scripts/find-signed-addon.sh" 2>/dev/null
expect "it is kept to look at" [ -f "$extension/signed/abc-9.8.7.xpi.refused" ]

publish_with_keys
expect "a build is signed" accepted
expect "the commit is named" says "$(git -C "$scratch/repository" rev-parse HEAD)"
expect "the add-on is unlisted" grep -q -x unlisted "$scratch/arguments"
expect "no configuration file is read" grep -q -x -e --no-config-discovery "$scratch/arguments"
expect "the keys reach web-ext" grep -q -x "user:1 not-a-secret" "$scratch/keys"
expect "no key is an argument" without grep -q -e user:1 -e not-a-secret "$scratch/arguments"
expect "no key is printed" without grep -q -e user:1 -e not-a-secret "$scratch/output"
expect "the note of the upload is gone" [ ! -e "$extension/build/firefox/.amo-upload-uuid" ]
expect "the add-on is found" [ "$(sh "$extension/scripts/find-signed-addon.sh")" = "$(cd "$extension" && pwd)/signed/abc-9.8.7.xpi" ]

rm "$scratch/arguments"
publish_with_keys
expect "a version signed already is refused" refused
expect "nothing is sent for it" nothing_sent

[ "$failures" -eq 0 ] || exit 1
printf 'test-publish-addon: passed\n'
