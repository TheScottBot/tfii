#!/bin/sh
# Makes a certificate for signing tfii on this Mac, once, so that every later
# build keeps its Accessibility grants: macOS keys a grant to the certificate
# (WF7), and a build signed ad hoc has none. macOS, POSIX sh, from anywhere:
#
#     sh packaging/macos/setup-signing.sh
#
# `mise run signing:setup` runs it. It is a choice: without it a build signs
# as it always has (build-release.sh).
#
# The certificate is self signed, signs nothing but code, and is trusted by
# nothing: no trust setting is changed and no administrator is asked for. It
# and its key go in a keychain of their own,
# ~/Library/Keychains/tfii-signing.keychain-db, with a password chosen here,
# which each build then asks for. Whoever can sign with the key can make a
# program that macOS takes for tfii and gives its grants, so the key is not
# left open: the keychain is unlocked only while a build signs, and locks by
# itself when the Mac sleeps or after five minutes. The keychain is not added
# to the ones macOS searches, so nothing else finds it or asks for it.
#
# The password is never an argument of a program, written down or printed.

set -eu

script_name=setup-signing
packaging_folder=$(cd "$(dirname "$0")" && pwd)
. "$packaging_folder/packaging-library.sh"

# Ten years: a new certificate means granting everything again.
certificate_days=3650
seconds_until_locked=300
# macOS's own openssl. Another on PATH, such as Homebrew's, writes a file
# that `security import` may not read.
certificate_maker=/usr/bin/openssl

[ $# -eq 0 ] || fail "usage: setup-signing.sh"
check_home_folder
signing_keychain=$(own_signing_keychain_path)
if [ -L "$signing_keychain" ] || { [ -e "$signing_keychain" ] && [ ! -f "$signing_keychain" ]; }; then
    fail "$signing_keychain is a link or a folder, not a keychain this made. Move it away, then run this again"
fi
if [ -e "$signing_keychain" ]; then
    fail "$signing_keychain is already there, and builds use it. It is left alone, since a new certificate would lose every grant given to tfii. If its password is forgotten, or an earlier setup was cut short, so that nobody knows it, remove it with
    security delete-keychain \"$signing_keychain\"
and run this again; then grant Accessibility once more (docs/TROUBLESHOOTING.md)"
fi
[ -t 0 ] || fail "the new password is asked for in a terminal, and there is none: run this in one"

# Everything that can be found wrong is found before a password is asked for.
keychains_folder=$(dirname "$signing_keychain")
nearest_folder=$keychains_folder
while [ ! -e "$nearest_folder" ] && [ ! -L "$nearest_folder" ]; do
    nearest_folder=$(dirname "$nearest_folder")
done
[ -d "$nearest_folder" ] && [ -w "$nearest_folder" ] && [ -x "$nearest_folder" ] ||
    fail "$nearest_folder is not a folder you can write in, so no keychain can be made in $keychains_folder"

# A run that fails or is stopped takes away the keychain it was making, which
# holds nothing yet that was ever granted anything, so it can be run again.
work_folder=
keychain_is_unfinished=no
clean_up() {
    restore_terminal
    if [ "$keychain_is_unfinished" = yes ] && [ -e "$signing_keychain" ]; then
        security delete-keychain "$signing_keychain" || true
    fi
    [ -z "$work_folder" ] || rm -rf "$work_folder"
}
clean_up_at_exit clean_up
umask 077
work_folder=$(mktemp -d "${TMPDIR:-/tmp}/tfii-setup-signing.XXXXXX") ||
    fail "no temporary folder can be made in ${TMPDIR:-/tmp}: set TMPDIR to a folder you can write in"

# Variables of these names in the environment would pass the passwords on to
# every program started here, and an OPENSSL_CONF of the person's own can stop
# openssl from working at all.
unset chosen_password passing_password signing_password OPENSSL_CONF

say "this makes a certificate to sign tfii with, in a keychain of its own"
say "choose a password for it: each build will ask for it, and it cannot be recovered"
ask_without_showing "new password"
chosen_password=$answer
[ -n "$chosen_password" ] || fail "nothing was entered, so nothing was made"
# security reads a command of at most 4096 bytes.
[ "${#chosen_password}" -le 200 ] || fail "that is longer than 200 characters, so nothing was made"
ask_without_showing "the same password again"
[ "$answer" = "$chosen_password" ] || fail "the two passwords are not the same, so nothing was made"

# openssl can print nothing and still say it succeeded.
random_password() {
    made_password=$("$certificate_maker" rand -hex 32) && [ "${#made_password}" -eq 64 ] ||
        fail "$certificate_maker made no random password, so nothing was made"
    printf '%s\n' "$made_password"
}

# Two passwords for this run alone. The key is written to disk only under the
# first. The keychain is made under the second and given the chosen one last,
# since `security set-key-partition-list` refuses a right password that holds
# a character outside ASCII, such as a pound sign.
passing_password=$(random_password)
signing_password=$(random_password)

cat >"$work_folder/certificate.conf" <<CERTIFICATE
[req]
prompt = no
distinguished_name = name
x509_extensions = extensions
[name]
CN = $own_signing_identity
[extensions]
basicConstraints = critical, CA:false
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
CERTIFICATE

# Runs a step whose own words are only of use when it fails.
make_quietly() {
    step_description=$1
    shift
    "$@" >"$work_folder/output" 2>&1 || {
        cat "$work_folder/output" >&2
        fail "$step_description failed, so nothing was made"
    }
}

security_step() {
    security_from_input "$2" >/dev/null 2>&1 || fail "$1 failed, so nothing was made"
}

say "making the certificate"
printf '%s\n' "$passing_password" |
    make_quietly "making the certificate" "$certificate_maker" req -x509 -newkey rsa:2048 -sha256 \
        -days "$certificate_days" -config "$work_folder/certificate.conf" \
        -keyout "$work_folder/key.pem" -out "$work_folder/certificate.pem" -passout stdin
# macOS cannot read a key as openssl encrypts a new one, so it is encrypted
# again in a way it can.
printf '%s\n%s\n' "$passing_password" "$passing_password" |
    make_quietly "encrypting the key for macOS" "$certificate_maker" pkcs8 -topk8 -v1 PBE-SHA1-3DES \
        -in "$work_folder/key.pem" -out "$work_folder/key-for-macos.pem" -passin stdin -passout stdin

say "making its keychain"
mkdir -p "$keychains_folder"
quoted_keychain=$(quoted_for_security "$signing_keychain")
# Made in its place, not made elsewhere and moved there: macOS rewrites a
# keychain moved into that folder and leaves a second copy beside it.
keychain_is_unfinished=yes
security_from_input "create-keychain -p $signing_password $quoted_keychain" \
    >"$work_folder/output" 2>&1 || {
    # It may be there because something else made it meanwhile.
    keychain_is_unfinished=no
    # The shell looks for the password itself, as grep would be given it.
    security_words=$(cat "$work_folder/output")
    case $security_words in
        *"$signing_password"*) ;;
        *) printf '%s\n' "$security_words" >&2 ;;
    esac
    fail "making $signing_keychain failed, so nothing was made"
}
signing_keychain_is_open=yes
make_quietly "setting when the keychain locks" \
    security set-keychain-settings -l -u -t "$seconds_until_locked" "$signing_keychain"
# Only codesign may use the key, and nothing may export it (-x). The key and
# the certificate go in one at a time: given both in one PKCS 12 file,
# `security import` leaves the key open to export and says nothing.
security_step "putting the key in the keychain" \
    "import $(quoted_for_security "$work_folder/key-for-macos.pem") -k $quoted_keychain -t priv -f pkcs8 -w -x -P $passing_password -T /usr/bin/codesign"
make_quietly "putting the certificate in the keychain" \
    security import "$work_folder/certificate.pem" -k "$signing_keychain" -t cert -f openssl
# Without this, macOS asks in a dialog the first time codesign uses the key.
security_step "letting codesign use the key" \
    "set-key-partition-list -S apple-tool:,apple:,codesign: -s -k $signing_password $quoted_keychain"

# Signing something shows it works before anything depends on it.
printf 'tfii\n' >"$work_folder/signed"
signing_certificate=$(own_certificate_hash)
make_signing_home "$work_folder/home"
# What macOS finds in the keychain is said if codesign cannot use it.
try_signing() {
    sign_with_own_keychain "$@" || {
        HOME=$signing_home security find-identity -p codesigning "$signing_keychain"
        return 1
    }
}
make_quietly "signing with the certificate" try_signing \
    --sign "$signing_certificate" --identifier "$identifier_prefix.signing-setup" "$work_folder/signed"

security_step "setting the password" \
    "set-keychain-password -o $signing_password -p $(quoted_for_security "$chosen_password") $quoted_keychain"
lock_signing_keychain
signing_password=$chosen_password
unlock_signing_keychain || fail "the keychain does not open with the password chosen, so nothing was made"
lock_signing_keychain

keychain_is_unfinished=no

cat <<NEXT_STEPS
$script_name: made '$own_signing_identity' in $signing_keychain.

From now on a build with no --identity signs with it, and asks for the password you chose:
  mise run refresh     (or sh packaging/macos/build-release.sh, then install.sh)

If tfii is installed already and signed another way, macOS refuses its Accessibility grants
after the next install, though System Settings still shows them switched on. Remove the window
provider's entry with the minus button and grant it once more, and remove the panel's if it has
one; before macOS 27.3 grant that once more too. docs/TROUBLESHOOTING.md says how. Builds after that keep them.
NEXT_STEPS
