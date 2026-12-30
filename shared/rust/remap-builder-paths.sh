# Keeps the builder's own folders out of what a build makes, sourced by the
# scripts that make one. The Rust compiler writes the path of a source file
# into a program wherever that file can panic, and for a crate that is under
# the builder's home folder, so a program given to anyone else would name
# whoever built it. POSIX sh; it defines and runs nothing on its own.

# Tells every later cargo to write a fixed name in place of each folder, given
# the repository's. The flags already in RUSTFLAGS are kept. All go in
# CARGO_ENCODED_RUSTFLAGS, which cargo reads first and which divides them by a
# character no path holds, so a folder's name may have a space. Of several
# folders that match, the compiler takes the one given last, so the home
# folder comes first and only catches what the others miss. Asked twice for
# one repository, it changes nothing the second time, so cargo builds once.
remap_builder_paths() {
    remapped_repository=$1
    flag_separator=$(printf '\037')
    case ${CARGO_ENCODED_RUSTFLAGS:-} in
        *"--remap-path-prefix=$remapped_repository=/tfii"*) return 0 ;;
        '')
            # Divided at its spaces, as cargo divides it, and no wildcard in
            # it is taken for the names of files.
            set -f
            # shellcheck disable=SC2086 # the flags are divided on purpose
            for compiler_flag in ${RUSTFLAGS:-}; do
                add_compiler_flag "$compiler_flag"
            done
            set +f
            ;;
    esac
    remap_folder "${HOME:-}" /home
    remap_folder "${CARGO_HOME:-${HOME:-}/.cargo}" /cargo
    remap_folder "${RUSTUP_HOME:-${HOME:-}/.rustup}" /rustup
    remap_folder "${CARGO_TARGET_DIR:-$remapped_repository/target}" /target
    remap_folder "$remapped_repository" /tfii
    export CARGO_ENCODED_RUSTFLAGS
}

# A folder reached through a link has two paths, and either may be written.
remap_folder() {
    case $1 in
        /?*) ;;
        *) return 0 ;;
    esac
    linked_folder=$(cd "$1" 2>/dev/null && pwd -P) || linked_folder=$1
    [ "$linked_folder" = "$1" ] || add_compiler_flag "--remap-path-prefix=$linked_folder=$2"
    add_compiler_flag "--remap-path-prefix=$1=$2"
}

add_compiler_flag() {
    CARGO_ENCODED_RUSTFLAGS="${CARGO_ENCODED_RUSTFLAGS:+$CARGO_ENCODED_RUSTFLAGS$flag_separator}$1"
}
