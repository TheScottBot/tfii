#!/bin/sh
# Makes the package that Homebrew installs tfii from, and the formula that
# names it, out of a signed release build-release.sh made. It publishes
# nothing. macOS, POSIX sh, from anywhere:
#
#     sh packaging/macos/package-release.sh [--from RELEASE] [--extension FOLDER]
#         [--output FOLDER] [--test-package]
#
# RELEASE defaults to the folder build-release.sh writes, and the extension to
# the built one for browsers made from Chromium. In the output folder, by
# default tfii-macos-package under CARGO_TARGET_DIR, or target, it writes
# tfii-VERSION-macos-arm64.tar.gz and Formula/tfii.rb, and prints the
# archive's SHA-256.
#
# A package is for people who cannot look at what is in it, so this refuses
# one that is not the release it says it is: signed ad hoc, by more than one
# certificate, or by another than homebrew/release-certificate.sha256 names; with browsers added, which are the builder's own choice; of
# another version than the repository's; for another processor; built from
# another commit, or from a repository with changes, or from a commit without
# the tag vVERSION; holding a link, a file a release does not have, or a path
# of the builder's; or with a crate whose licence is
# not known. `--test-package` lifts only what the commit and the tag ask and
# which certificate it has to be, and says in the package that it is a test.

set -eu

script_name=package-release
packaging_folder=$(cd "$(dirname "$0")" && pwd)
repository_root=$(cd "$packaging_folder/../.." && pwd)
. "$packaging_folder/packaging-library.sh"

target_folder=${CARGO_TARGET_DIR:-$repository_root/target}
case $target_folder in
    /*) ;;
    *) target_folder="$repository_root/$target_folder" ;;
esac
release_folder="$target_folder/tfii-macos-release"
extension_folder="$repository_root/products/browser-bridge/extension/build/chromium"
output_folder="$target_folder/tfii-macos-package"
is_test=no

usage() {
    fail "usage: package-release.sh [--from RELEASE] [--extension FOLDER] [--output FOLDER] [--test-package]"
}

while [ $# -gt 0 ]; do
    case $1 in
        --from) [ $# -ge 2 ] || usage; release_folder=$2; shift 2 ;;
        --extension) [ $# -ge 2 ] || usage; extension_folder=$2; shift 2 ;;
        --output) [ $# -ge 2 ] || usage; output_folder=$2; shift 2 ;;
        --test-package) is_test=yes; shift ;;
        *) usage ;;
    esac
done
case $output_folder in
    /*) ;;
    *) output_folder="$PWD/$output_folder" ;;
esac
[ -d "$release_folder" ] || fail "the release folder $release_folder does not exist: run build-release.sh"
[ -f "$extension_folder/manifest.json" ] ||
    fail "there is no built extension at $extension_folder: run sh .githooks/checks.sh typescript"

# The version, which everything in the package has to agree on.
version=$(sed -n '/^\[workspace\.package\]$/,/^\[/s/^version = "\(.*\)"$/\1/p' "$repository_root/Cargo.toml")
printf '%s\n' "$version" | grep -q -x -E '[0-9]+\.[0-9]+\.[0-9]+' ||
    fail "Cargo.toml gives no version of three numbers, but '$version'"

check_bundle_version() {
    bundle_version=$(plutil -extract CFBundleShortVersionString raw -o - "$1") ||
        fail "$1 gives no version"
    [ "$bundle_version" = "$version" ] ||
        fail "$1 is of version $bundle_version, and Cargo.toml of $version"
}

panel_information_list="$repository_root/products/tfii-panel/AppBundle/Info.plist"
check_bundle_version "$panel_information_list"
extension_version=$(plutil -extract extension_version raw -o - \
    "$repository_root/products/browser-bridge/bridge-values.json")
built_extension_version=$(plutil -extract version raw -o - "$extension_folder/manifest.json")
[ "$built_extension_version" = "$extension_version" ] ||
    fail "the extension at $extension_folder is of version $built_extension_version, not $extension_version: build it again"
plutil -extract minimum_chrome_version raw -o - "$extension_folder/manifest.json" >/dev/null 2>&1 ||
    fail "the extension at $extension_folder is not the one for browsers made from Chromium"

# All that is in the two folders is given away, so a file left in one, or a
# link, which names a place on this Mac, stops the package. What is inside an
# app bundle is held by its signature, which says nothing of an empty folder.
# Finder leaves a .DS_Store in a folder it shows, which is never packed.
check_holds_only() {
    unexpected_entries=$(printf '%s\n' "$2" | grep -v -E '(^|/)\.DS_Store$' | grep -v -x -F -e "$3") || return 0
    fail "$1 holds what a package does not have, so nothing was packaged: $unexpected_entries"
}

package_links=$(find "$release_folder/" "$extension_folder/" -type l)
[ -z "$package_links" ] || fail "a package holds no links, so nothing was packaged: $package_links"
empty_folders=$(find "$release_folder/" "$extension_folder/" -type d -empty)
[ -z "$empty_folders" ] || fail "a package holds no empty folders, so nothing was packaged: $empty_folders"
check_holds_only "$release_folder" "$(ls -A "$release_folder" && cd "$release_folder" && find bin -maxdepth 1)" \
    "$(printf '%s\n' .tfii-assembly "$release_source_name" "$panel_bundle_name" bin
        printf 'bin/%s\n' $bare_executables
        printf 'bin/%s.app\n' $launch_agent_executables)"
extension_entries=$(cd "$extension_folder" && find .)
expected_extension_entries=$(
    printf '%s\n' . ./manifest.json ./fonts ./fonts/JetBrainsMono-Regular.woff2 ./fonts/OFL.txt
    cd "$repository_root/products/browser-bridge/extension" &&
        find ./pages ./src ! -name '*.d.ts' ! -name .DS_Store | sed 's/\.ts$/.js/'
)
check_holds_only "$extension_folder" "$extension_entries" "$expected_extension_entries"
missing_entries=$(printf '%s\n' "$expected_extension_entries" | grep -v -x -F -e "$extension_entries") || missing_entries=
[ -z "$missing_entries" ] || fail "the extension at $extension_folder is not whole, build it again: it has no $missing_entries"

# A release is what one tagged commit builds, so anyone can look at its
# source. The release says which commit it was built from. The extension does
# not, so it is held to be newer than the commit; mise builds it each time.
if [ "$is_test" = yes ]; then
    package_version="$version$test_package_ending"
    say "making a test package: it is not checked against a commit, and is not to be published"
else
    package_version=$version
    commit=$(git -C "$repository_root" rev-parse HEAD) || fail "$repository_root has no commit"
    [ "$(describe_source "$repository_root")" = "$commit" ] ||
        fail "there are changes not committed: commit them, build again, or make a test package with --test-package"
    [ "$(git -C "$repository_root" rev-parse --verify --quiet "refs/tags/v$version^{commit}")" = "$commit" ] ||
        fail "the commit $commit does not have the tag v$version: tag it first, or make a test package with --test-package"
    commit_time=$(git -C "$repository_root" log --max-count=1 --format=%ct "$commit")
    [ "$(cat "$release_folder/$release_source_name" 2>/dev/null)" = "$commit" ] ||
        fail "the release was not built from the commit $commit with nothing changed: build it again"
    [ "$(stat -f %m "$extension_folder/manifest.json")" -ge "$commit_time" ] ||
        fail "the extension at $extension_folder was made before the commit $commit: build it again"
fi

# Everything is put together in a private folder, removed however this ends.
working_folder=
remove_working_folder() {
    [ -z "$working_folder" ] || rm -rf "$working_folder"
    working_folder=
}
clean_up_at_exit remove_working_folder
working_folder=$(mktemp -d "${TMPDIR:-/tmp}/tfii-package.XXXXXX") ||
    fail "no temporary folder can be made in ${TMPDIR:-/tmp}: set TMPDIR to a folder you can write in"

# The certificate is told by its SHA-256. A bare program and a
# bundle are both named by what codesign is given.
signing_certificate_of() {
    rm -f "$working_folder"/certificate*
    codesign --display --extract-certificates="$working_folder/certificate" "$1" 2>/dev/null || true
    [ ! -f "$working_folder/certificate0" ] || shasum -a 256 "$working_folder/certificate0" | cut -d ' ' -f 1
}

check_release_programs "$release_folder"
release_certificate=$(signing_certificate_of "$release_panel")
set -- "$release_panel"
for executable in $bare_executables; do
    set -- "$@" "$release_folder/bin/$executable"
done
for executable in $launch_agent_executables; do
    set -- "$@" "$(background_bundle_in "$release_folder/bin" "$executable")"
done
for signed_path in "$@"; do
    if is_signed_ad_hoc "$signed_path"; then
        fail "$signed_path is signed ad hoc, so nobody could keep a grant given to it: build the release with a certificate"
    fi
    [ -n "$release_certificate" ] &&
        [ "$(signing_certificate_of "$signed_path")" = "$release_certificate" ] ||
        fail "$signed_path is not signed with the panel's certificate: build the release again"
    signature_description "$signed_path" | grep -q '^Format=.*Mach-O thin (arm64)$' ||
        fail "$signed_path is not built for Apple silicon, the only processor a package is for"
    [ ! -d "$signed_path" ] || check_bundle_version "$signed_path/Contents/Info.plist"
done

# Everyone who has tfii gave Accessibility to programs of one certificate, and
# would have to give it again for another.
release_certificate_file="$packaging_folder/homebrew/release-certificate.sha256"
[ "$is_test" = yes ] || [ "$release_certificate" = "$(cat "$release_certificate_file" 2>/dev/null)" ] ||
    fail "the release is not signed with the certificate every release has, which $release_certificate_file names: build it again with that one"

# Asked of the program itself, with nothing of this environment.
added_browsers=$(env -i "$release_folder/bin/$native_host_executable" added-browsers </dev/null) ||
    fail "the native host does not say which browsers it was built with"
[ -z "$added_browsers" ] ||
    fail "the release works with browsers added on this Mac, which a package for everyone must not: take each out with mise run browser:remove and build again: $added_browsers"

# The package's one folder, laid out as the scripts in it look for things.
package_name="tfii-$package_version-macos-arm64"
package_folder="$working_folder/$package_name"
mkdir -p "$package_folder/packaging/macos" "$package_folder/products/tfii-panel/AppBundle" \
    "$package_folder/docs"
for command_name in tfii tfii-setup tfii-remove; do
    cp "$packaging_folder/homebrew/$command_name.sh" "$package_folder/$command_name"
    chmod +x "$package_folder/$command_name"
done
for packaged_script in install.sh uninstall.sh packaging-library.sh; do
    cp "$packaging_folder/$packaged_script" "$package_folder/packaging/macos/$packaged_script"
done
printf '%s\n' "$package_version" >"$package_folder/packaging/macos/$(basename "$package_version_file")"
cp "$panel_information_list" "$package_folder/products/tfii-panel/AppBundle/Info.plist"
cp -R "$extension_folder" "$package_folder/$packaged_extension_folder"
for packaged_document in LICENSE THIRD_PARTY_NOTICES.md SECURITY.md PRIVACY.md docs/TROUBLESHOOTING.md; do
    cp "$repository_root/$packaged_document" "$package_folder/$packaged_document"
done

# The licences: each file THIRD_PARTY_NOTICES.md links to, in its own place;
# Rust's own library's, as the Rust project gives them; and every crate's.
sed -n 's/^|//p' "$repository_root/THIRD_PARTY_NOTICES.md" | tr '(' '\n' | sed -n 's/^\([^)]*\)).*/\1/p' |
    while IFS= read -r noticed_file; do
        mkdir -p "$package_folder/$(dirname "$noticed_file")"
        cp "$repository_root/$noticed_file" "$package_folder/$noticed_file"
    done
cp "$(cd "$repository_root" && rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" \
    "$package_folder/RUST_STANDARD_LIBRARY_LICENCES.html" ||
    fail "the Rust toolchain holds no notices for its own library"
say "gathering the licence of every crate in the programs"
(cd "$repository_root" && RUSTFLAGS=${RUSTFLAGS:-"-D warnings"} \
    cargo run --quiet --locked -p tfii-licence-notices aarch64-apple-darwin \
    "$command_line_packages" "$panel_library_package") >"$package_folder/THIRD_PARTY_LICENCES" ||
    fail "the licences of the crates are not all known, so nothing was packaged"

# The programs name the crates that can panic, so a release built from other
# crates than this repository's lock file is found out.
find "$release_folder" -type f -perm -u+x -exec strings -a - {} \; |
    LC_ALL=C sed -n 's|.*/registry/src/[^/]*/\([A-Za-z0-9_-]*\)-\([0-9][^/]*\)/.*|\1 \2|p' |
    sort -u >"$working_folder/crates-in-the-programs"
while IFS= read -r named_crate; do
    grep -q -F -x "$named_crate" "$package_folder/THIRD_PARTY_LICENCES" ||
        fail "the programs hold the crate $named_crate, and Cargo.lock does not link it: build the release again"
done <"$working_folder/crates-in-the-programs"

# Neither the name nor the number of whoever packs is kept, nor anything macOS
# notes beside a file.
pack_folder() {
    chmod -R u+rwX,go+rX,go-w "$1/$2"
    COPYFILE_DISABLE=1 tar -c -z -f "$3" --no-xattrs --no-acls --no-fflags --exclude .DS_Store \
        --uid 0 --gid 0 --uname root --gname wheel -C "$1" "$2"
}

ditto "$release_folder" "$working_folder/$packaged_release_folder"
naming_files=$(files_naming_the_builder "$working_folder/$packaged_release_folder" "$package_folder")
[ -z "$naming_files" ] ||
    fail "these hold the path of your home folder or of this repository, so nothing was packaged: $naming_files"
pack_folder "$working_folder" "$packaged_release_folder" "$package_folder/$packaged_release_archive"

package_file_name="$package_name.tar.gz"
pack_folder "$working_folder" "$package_name" "$working_folder/$package_file_name"
package_digest=$(shasum -a 256 "$working_folder/$package_file_name" | cut -d ' ' -f 1)
mkdir -p "$output_folder/Formula"
if [ "$is_test" = yes ]; then
    # Homebrew can fetch it from this Mac, and nobody else can.
    package_address="file://$(printf '%s\n' "$output_folder/$package_file_name" |
        sed 's/%/%25/g; s/ /%20/g; s/"/%22/g; s/#/%23/g; s/?/%3F/g')"
    package_kind="tfii, as a test package and not a release,"
else
    package_address="$repository_address/releases/download/v$version/$package_file_name"
    package_kind=tfii
fi
minimum_macos=$(plutil -extract LSMinimumSystemVersion raw -o - "$panel_information_list")

# The values are read from the environment, where awk takes none of their
# characters for its own.
URL=$package_address VERSION=$package_version SHA256=$package_digest \
    MINIMUM_MACOS=$minimum_macos PACKAGE_KIND=$package_kind \
    awk '{
        filled = ""
        while (match($0, /@[A-Z0-9_]+@/)) {
            filled = filled substr($0, 1, RSTART - 1) ENVIRON[substr($0, RSTART + 1, RLENGTH - 2)]
            $0 = substr($0, RSTART + RLENGTH)
        }
        print filled $0
    }' "$packaging_folder/homebrew/tfii.rb" >"$working_folder/tfii.rb"
mv -f "$working_folder/$package_file_name" "$output_folder/$package_file_name"
mv -f "$working_folder/tfii.rb" "$output_folder/Formula/tfii.rb"

say "made $output_folder/$package_file_name"
say "its SHA-256 is $package_digest"
say "made the formula that names it, $output_folder/Formula/tfii.rb"
if [ "$is_test" = no ]; then
    say "publish the archive in the release v$version, with the signed Firefox add-on of $extension_version beside it, and only then the formula"
fi
