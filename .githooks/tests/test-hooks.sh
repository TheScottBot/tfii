#!/bin/sh
# The tests of the three hooks (T87), each rule seen to refuse what breaks it,
# in throwaway repositories with the hooks installed as in any clone. The
# checks themselves are replaced by a stand in, which records the stage it was
# asked for and fails where the copy it is given holds a file named broken: the
# rules for messages are tested in shared/rust/tfii-repository-checks. POSIX sh:
#
#     sh .githooks/tests/test-hooks.sh

set -eu

hooks_directory=$(cd "$(dirname "$0")/.." && pwd)
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_COMMON_DIR
GIT_CONFIG_GLOBAL=/dev/null
GIT_CONFIG_NOSYSTEM=1
export GIT_CONFIG_GLOBAL GIT_CONFIG_NOSYSTEM

scratch_root=$(mktemp -d "${TMPDIR:-/tmp}/tfii-hook-tests.XXXXXX")
trap 'rm -rf "$scratch_root"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
# The copies the hooks make go here, so one left behind is seen.
mkdir "$scratch_root/copies" "$scratch_root/tools"
TMPDIR="$scratch_root/copies"
export TMPDIR
# The hooks ask only that these exist, since the checks are a stand in.
for tool_name in cargo node; do
    printf '#!/bin/sh\nexit 0\n' >"$scratch_root/tools/$tool_name"
    chmod 755 "$scratch_root/tools/$tool_name"
done
PATH="$scratch_root/tools:$PATH"
export PATH

repository="$scratch_root/repository"
remote="$scratch_root/remote"
stages="$scratch_root/stages"
said="$scratch_root/said"
failures=0

passed() { printf '  ok %s\n' "$1"; }
failed() {
    printf '  FAILED %s\n' "$1" >&2
    sed 's/^/    /' "$said" >&2
    failures=$((failures + 1))
}

in_repository() {
    git -C "$repository" -c user.name=Test -c user.email=test@example.org "$@"
}

allowed() {
    description=$1
    shift
    if in_repository "$@" >"$said" 2>&1; then passed "$description"; else failed "$description"; fi
}

# What only sets the scene, silent unless it fails.
given() {
    in_repository "$@" >"$said" 2>&1 || { cat "$said" >&2; exit 1; }
}

# A refusal counts only with the hook's own reason, since git refuses some of
# these itself and a broken hook refuses everything.
refused_saying() {
    description=$1
    reason=$2
    shift 2
    if in_repository "$@" >"$said" 2>&1; then
        failed "$description: was allowed"
    elif grep -q -F "refused: $reason" "$said"; then
        passed "$description"
    else
        failed "$description: refused for another reason"
    fi
}

asked_for() {
    if grep -q "^$2" "$stages"; then passed "$1"; else cp "$stages" "$said"; failed "$1"; fi
}

git init -q --bare -b main "$remote"
git init -q -b main "$repository"
mkdir -p "$repository/.githooks" "$repository/node_modules/.bin"
printf '#!/bin/sh\n' >"$repository/node_modules/.bin/jscpd"
chmod 755 "$repository/node_modules/.bin/jscpd"
printf 'node_modules\ntarget\n' >"$repository/.gitignore"
for tracked_hook in pre-commit commit-msg pre-push hook-library.sh install.sh; do
    cp "$hooks_directory/$tracked_hook" "$repository/.githooks/$tracked_hook"
done
cat >"$repository/.githooks/checks.sh" <<STAND_IN
#!/bin/sh
echo "\$*" >>"$stages"
case \$1 in
    message-file) ! grep -q 'against the rules' "\$2" ;;
    commit-messages) test ! -e refused-message ;;
    *) test ! -e broken ;;
esac
STAND_IN
given add -A
given commit -q -m first
(cd "$repository" && sh .githooks/install.sh) >/dev/null
given remote add origin "$remote"

printf 'pre-commit and commit-msg\n'
allowed "a sound commit is made" commit --allow-empty -m second
asked_for "the staged tree is checked" "commit$"
asked_for "the message is checked" "message-file /"
refused_saying "a message against the rules" "the message-file stage" \
    commit --allow-empty -m "against the rules"
touch "$repository/broken"
allowed "a file that is not staged cannot fail a commit" commit --allow-empty -m third
given add broken
rm "$repository/broken"
refused_saying "a staged file fails one, whatever the working tree holds" "the commit stage" \
    commit -m fourth
given reset -q --hard

printf 'pre-push\n'
allowed "main is pushed" push origin main
asked_for "its messages are checked" "commit-messages "
asked_for "its tree is checked" "push$"
refused_saying "another branch" "only main is pushed" push origin main:other
refused_saying "another kind of ref" "only main and tags are pushed" push origin main:refs/notes/other
refused_saying "deleting main" "deleting main is not allowed" push origin :main

given checkout -q -b aside
given commit -q --allow-empty -m aside
given tag astray
given checkout -q main
refused_saying "a tag on a commit that is not on main" "refs/tags/astray marks" push origin astray
given tag sound
allowed "a tag on main" push origin sound

published=$(in_repository rev-parse main)
given commit -q --amend --allow-empty -m "another history"
refused_saying "overwriting main" "main would not fast forward" push --force origin main
given reset -q --hard "$published"

touch "$repository/refused-message"
given add -A
given commit -q -m "a message only a push refuses"
refused_saying "a message against the rules, already committed" "the commit-messages stage" \
    push origin main
given reset -q --hard "$published"

# Made with the hooks turned off, as a commit that got past them is.
touch "$repository/broken"
given add -A
given -c core.hooksPath=/dev/null commit -q -m "past the hooks"
refused_saying "a commit that got past the hooks" "the push stage" push origin main
given reset -q --hard "$published"

git clone -q "$remote" "$scratch_root/elsewhere"
git -C "$scratch_root/elsewhere" -c user.name=Test -c user.email=test@example.org \
    commit -q --allow-empty -m elsewhere
git -C "$scratch_root/elsewhere" push -q origin HEAD:main
given commit -q --allow-empty -m behind
refused_saying "main when the remote has moved on" "the remote's main is at" push origin main

ls -A "$scratch_root/copies" >"$said"
if [ -s "$said" ]; then failed "a hook left its copy behind"; else passed "no copy is left behind"; fi

if [ "$failures" -ne 0 ]; then
    printf 'test-hooks: %s failed\n' "$failures" >&2
    exit 1
fi
printf 'test-hooks: every check passed\n'
