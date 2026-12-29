#!/bin/sh
# The tests of install.sh (T59), each in a scratch repository whose tracked
# hooks only record that they ran. POSIX sh:
#
#     sh .githooks/tests/test-install.sh

set -eu

install_script=$(cd "$(dirname "$0")/.." && pwd)/install.sh
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_COMMON_DIR
# No configuration of the machine's or the user's reaches these repositories.
GIT_CONFIG_GLOBAL=/dev/null
GIT_CONFIG_NOSYSTEM=1
export GIT_CONFIG_GLOBAL GIT_CONFIG_NOSYSTEM

scratch_root=$(mktemp -d "${TMPDIR:-/tmp}/tfii-hook-tests.XXXXXX")
trap 'rm -rf "$scratch_root"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
failures=0

check() {
    description=$1
    shift
    if "$@"; then
        printf '  ok %s\n' "$description"
    else
        printf '  FAILED %s\n' "$description" >&2
        failures=$((failures + 1))
    fi
}

refused() {
    ! "$@" >/dev/null 2>&1
}

in_repository() {
    git -C "$repository" -c user.name=Test -c user.email=test@example.org "$@"
}

ran() {
    grep -q -x -F "$1" "$scratch_root/ran" 2>/dev/null
}

# A repository with the three tracked hooks and install.sh, committed.
new_repository() {
    repository="$scratch_root/$1"
    rm -f "$scratch_root/ran"
    mkdir -p "$repository/.githooks"
    git init -q -b main "$repository"
    for hook in pre-commit commit-msg pre-push; do
        printf '#!/bin/sh\necho "%s $#" >>"%s"\n' "$hook" "$scratch_root/ran" >"$repository/.githooks/$hook"
        chmod 755 "$repository/.githooks/$hook"
    done
    cp "$install_script" "$repository/.githooks/install.sh"
    in_repository add -A
    in_repository commit -q -m first
}

install_hooks() {
    (cd "$repository" && sh .githooks/install.sh)
}

new_repository "runs the tracked hooks"
in_repository config core.hooksPath "$repository/.githooks"
install_hooks >/dev/null
check "the former setting is removed" refused in_repository config --get core.hooksPath
in_repository commit -q --allow-empty -m second
check "a commit runs pre-commit" ran "pre-commit 0"
check "a commit runs commit-msg with its file" ran "commit-msg 1"
git init -q --bare "$scratch_root/remote"
in_repository push -q "$scratch_root/remote" main
check "a push runs pre-push with its remote" ran "pre-push 2"
check "installing again is allowed" install_hooks

# The reason for it all: a branch that adds a hook does not have it run.
in_repository checkout -q -b visitor
printf '#!/bin/sh\necho planted >>"%s"\n' "$scratch_root/ran" >"$repository/.githooks/post-checkout"
chmod 755 "$repository/.githooks/post-checkout"
in_repository add -A
in_repository commit -q -m planted
in_repository checkout -q main
in_repository checkout -q visitor
check "a hook a branch adds is not run by checking it out" refused ran planted
in_repository config core.hooksPath .githooks
in_repository checkout -q main
in_repository checkout -q visitor
check "with the former setting it was" ran planted

new_repository "refuses when a tracked hook fails or is missing"
install_hooks >/dev/null
printf '#!/bin/sh\nexit 1\n' >"$repository/.githooks/pre-commit"
check "a hook that fails refuses the commit" refused in_repository commit --allow-empty -m refused
rm "$repository/.githooks/pre-commit"
check "a missing hook refuses the commit" refused in_repository commit --allow-empty -m refused

new_repository "leaves others' hooks"
mkdir -p "$repository/.git/hooks"
printf '#!/bin/sh\n' >"$repository/.git/hooks/pre-push"
check "a hook of the user's own is refused" refused install_hooks
check "and nothing is written" test ! -e "$repository/.git/hooks/pre-commit"
rm "$repository/.git/hooks/pre-push"
in_repository config core.hooksPath /elsewhere/hooks
check "another hooks folder is refused" refused install_hooks

new_repository "a worktree"
install_hooks >/dev/null
in_repository worktree add -q "$scratch_root/linked" -b linked
rm -f "$scratch_root/ran"
git -C "$scratch_root/linked" -c user.name=Test -c user.email=test@example.org \
    commit -q --allow-empty -m linked
check "a linked worktree runs them too" ran "pre-commit 0"

if [ "$failures" -ne 0 ]; then
    printf 'test-install: %s failed\n' "$failures" >&2
    exit 1
fi
printf 'test-install: every check passed\n'
