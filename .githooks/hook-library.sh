# Steps shared by the hooks in this directory (T15), sourced by each of them
# after it sets hook_name. POSIX sh.
#
# A hook never changes the repository's files. Its checks run in a fresh
# temporary copy of exactly what is being committed or pushed, because
# several people may edit this checkout at once and its working tree can hold
# their unfinished files. The checks themselves are listed once, in the
# copy's own .githooks/checks.sh, so the rules applied are the rules being
# committed or pushed. The copy is removed on every exit, failure included.

set -eu

repository_root=$(git rev-parse --show-toplevel)

# Git applications such as GitKraken run hooks with the minimal PATH macOS
# gives applications, which leaves out where rustup and Homebrew install
# cargo and node. The usual places are added after whatever PATH already
# holds, so a tool the caller's PATH names still wins, and a tool found in
# none of them is still refused by require_tools below.
for tool_directory in "${CARGO_HOME:-$HOME/.cargo}/bin" /opt/homebrew/bin /usr/local/bin; do
    case ":$PATH:" in
        *":$tool_directory:"*) ;;
        *) [ -d "$tool_directory" ] && PATH="$PATH:$tool_directory" ;;
    esac
done
export PATH

# Git may hand a hook relative paths in its environment, which stop working
# once a step moves into the copy. Absolute paths are taken here and the
# variables cleared, so a check reaches the real repository only where
# checks.sh is told to on purpose, and then only to read.
git_directory=$(git rev-parse --absolute-git-dir)
index_file=$(git rev-parse --path-format=absolute --git-path index)
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE

# Hook builds keep their own target directory. Building a copy into the
# shared one would replace artefacts others in this checkout are using with
# ones built from different sources.
CARGO_TARGET_DIR="$repository_root/target/hooks"
export CARGO_TARGET_DIR
JSCPD="$repository_root/node_modules/.bin/jscpd"
export JSCPD

# One hook at a time per checkout holds this lock, from before it writes its
# copy until it exits. Hooks share target/hooks, and cargo judges freshness
# by modification times, so a copy written before another hook's build could
# be taken as already built; under the lock, every copy is newer than every
# artefact. The directory is made atomically by mkdir, as macOS has no flock
# command, and holds the owner's process id so a lock left by a hook that
# died can be recognised and cleared.
lock_directory="$repository_root/target/hooks.lock"
lock_wait_limit_seconds=${TFII_HOOK_LOCK_WAIT_SECONDS:-1800}
holds_lock=false

temporary_root=${TMPDIR:-/tmp}
temporary_root=${temporary_root%/}
copy_directory=""
tree_directory=""
copy_index_file=""

say() {
    printf '%s: %s\n' "$hook_name" "$*"
}

refuse() {
    printf '%s: refused: %s\n' "$hook_name" "$*" >&2
    exit 1
}

# Checked before any copy or build, so a missing tool is named plainly
# rather than surfacing as a failed check.
require_tools() {
    for tool_name in "$@"; do
        case $tool_name in
            cargo)
                command -v cargo >/dev/null 2>&1 ||
                    refuse "cargo is not installed: install Rust through rustup"
                ;;
            jscpd)
                command -v node >/dev/null 2>&1 ||
                    refuse "node is not installed: install Node.js, then run pnpm install"
                [ -x "$JSCPD" ] ||
                    refuse "jscpd is not installed: run pnpm install in $repository_root"
                ;;
        esac
    done
}

# Removes the copy, then releases the lock. SwiftPM leaves lock files in the
# temporary directory named after the build path, so those carrying this
# copy's unique name go with it.
clean_up() {
    if [ -n "$copy_directory" ]; then
        copy_name=${copy_directory##*/}
        rm -rf "$copy_directory"
        for swift_leftover in "$temporary_root"/*"$copy_name"*; do
            if [ -e "$swift_leftover" ]; then
                rm -f "$swift_leftover"
            fi
        done
    fi
    if [ "$holds_lock" = true ]; then
        rm -rf "$lock_directory"
    fi
}

take_lock() {
    trap clean_up EXIT
    # An interrupted hook exits through the EXIT trap, so the copy and the
    # lock go too.
    trap 'exit 130' INT
    trap 'exit 143' HUP TERM
    mkdir -p "${lock_directory%/*}"
    waited_seconds=0
    ownerless_seconds=0
    while ! mkdir "$lock_directory" 2>/dev/null; do
        owner_id=$(cat "$lock_directory/owner" 2>/dev/null || true)
        if [ -z "$owner_id" ]; then
            # A new owner writes its id straight after mkdir; an owner that
            # never does died in between.
            ownerless_seconds=$((ownerless_seconds + 1))
        fi
        if { [ -n "$owner_id" ] && ! kill -0 "$owner_id" 2>/dev/null; } ||
            [ "$ownerless_seconds" -gt 10 ]; then
            stale_directory="$lock_directory.stale.$$"
            if mv "$lock_directory" "$stale_directory" 2>/dev/null; then
                rm -rf "$stale_directory"
                say "cleared a stale hook lock left by process ${owner_id:-unknown}, which has ended"
            fi
            ownerless_seconds=0
            continue
        fi
        if [ "$waited_seconds" -ge "$lock_wait_limit_seconds" ]; then
            refuse "waited $waited_seconds seconds for the hook lock held by process ${owner_id:-unknown}. If no hook is running, remove $lock_directory"
        fi
        if [ "$waited_seconds" -eq 0 ]; then
            say "waiting for the hook lock held by process ${owner_id:-unknown}"
        fi
        # Looked at again each second, since nothing in plain shell tells of a
        # folder's end. The commands that wait for a lock differ: macOS has
        # lockf, Linux has flock and Git for Windows has neither, while mkdir
        # is the same on all three. A hook starts at most a second late.
        sleep 1
        waited_seconds=$((waited_seconds + 1))
    done
    holds_lock=true
    printf '%s\n' "$$" >"$lock_directory/owner"
    if [ "$waited_seconds" -gt 0 ]; then
        say "took the hook lock after $waited_seconds seconds"
    fi
}

make_copy_directory() {
    take_lock
    copy_directory=$(mktemp -d "$temporary_root/tfii-$hook_name.XXXXXX")
    tree_directory="$copy_directory/tree"
    mkdir "$tree_directory"
}

# The index as git would commit it, including a temporary index git sets up
# for a commit naming paths, and never the working tree.
copy_index() {
    make_copy_directory
    copy_index_file=$index_file
    GIT_INDEX_FILE="$copy_index_file" git checkout-index --all --prefix="$tree_directory/"
}

# The tree of one commit, read into a temporary index of its own and written
# out the same way as the staged tree.
copy_commit() {
    make_copy_directory
    copy_index_file="$copy_directory/index"
    GIT_INDEX_FILE="$copy_index_file" git read-tree "$1"
    GIT_INDEX_FILE="$copy_index_file" git checkout-index --all --prefix="$tree_directory/"
}

# Runs stages of the copy's checks.sh inside the copy, with the working
# tree's node_modules linked in. Input comes from
# nowhere, so no check can swallow what git writes to a hook.
checks_in_copy() {
    # The copy has no node_modules, and the generated file checks and the
    # extension's checks load packages by walking up from the tree, so the
    # working tree's installed packages are linked in, read only in use.
    if [ -d "$repository_root/node_modules" ] && [ ! -e "$tree_directory/node_modules" ]; then
        ln -s "$repository_root/node_modules" "$tree_directory/node_modules"
    fi
    if ! (cd "$tree_directory" &&
        CHECKS_GIT_DIR="$git_directory" CHECKS_GIT_INDEX_FILE="$copy_index_file" \
            sh .githooks/checks.sh "$@" </dev/null); then
        refuse "the $1 stage of .githooks/checks.sh failed"
    fi
}
