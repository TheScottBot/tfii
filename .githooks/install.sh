#!/bin/sh
# Installs this repository's git hooks (T59), once per clone, from anywhere
# in it:
#
#     sh .githooks/install.sh
#
# Three small files go in git's own hooks folder, which no commit can change:
# each runs the tracked hook of its own name and nothing else. Pointing
# core.hooksPath at this folder instead would let a branch add a hook of
# another name, such as post-checkout, and have it run by being checked out.
# A core.hooksPath naming this folder, as this repository once asked for, is
# removed; one naming any other is refused. POSIX sh.

set -eu

hook_mark="# Installed by .githooks/install.sh"

fail() {
    printf 'install-hooks: %s\n' "$*" >&2
    exit 1
}

work_tree=$(git rev-parse --show-toplevel)
cd "$work_tree"
hooks_folder="$(git rev-parse --path-format=absolute --git-common-dir)/hooks"

configured_folder=$(git config --get core.hooksPath || true)
case $configured_folder in
    '' | .githooks | */.githooks) ;;
    *) fail "core.hooksPath is $configured_folder, which is not this repository's: unset it first" ;;
esac

# Everything is checked before anything is written.
for hook in pre-commit commit-msg pre-push; do
    installed="$hooks_folder/$hook"
    if [ -e "$installed" ] || [ -L "$installed" ]; then
        [ ! -L "$installed" ] && grep -q -F "$hook_mark" "$installed" 2>/dev/null ||
            fail "$installed is not one this script wrote: move it away first"
    fi
done

mkdir -p "$hooks_folder"
for hook in pre-commit commit-msg pre-push; do
    cat >"$hooks_folder/$hook" <<HOOK
#!/bin/sh
$hook_mark
tracked_hook="\$(git rev-parse --show-toplevel)/.githooks/$hook"
if [ ! -x "\$tracked_hook" ]; then
    printf '%s\n' "$hook: \$tracked_hook is missing, so nothing was checked: refused" >&2
    exit 1
fi
exec "\$tracked_hook" "\$@"
HOOK
    chmod 755 "$hooks_folder/$hook"
done

if [ -n "$configured_folder" ]; then
    git config --local --unset-all core.hooksPath ||
        fail "the hooks are in place, but core.hooksPath is not set in this clone's own configuration: unset it by hand"
fi
printf 'install-hooks: pre-commit, commit-msg and pre-push are in %s\n' "$hooks_folder"
