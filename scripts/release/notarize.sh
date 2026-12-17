#!/bin/sh
# Has Apple check a package signed with a Developer ID (notarization), then attaches the answer
# to it (stapling): it opens without a warning, even offline.
#
#   notarize.sh <Mirador.app | Mirador.dmg>
#
# Who asks: an App Store Connect API key, by NOTARY_KEY_ID and NOTARY_ISSUER_ID. Its text is in
# NOTARY_KEY (GitHub's secrets), else in its file, ~/.private_keys/AuthKey_<id>.p8, where Apple's
# tools look for it too.
set -eu
PACKAGE="$1"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

KEY_FILE="$HOME/.private_keys/AuthKey_$NOTARY_KEY_ID.p8"
if [ -n "${NOTARY_KEY:-}" ]; then
    KEY_FILE="$WORK/key.p8"
    (umask 077 && printf '%s\n' "$NOTARY_KEY" > "$KEY_FILE")
fi
set -- --key "$KEY_FILE" --key-id "$NOTARY_KEY_ID" --issuer "$NOTARY_ISSUER_ID"

# An app goes as an archive; a disk image as it is.
SENT="$PACKAGE"
if [ -d "$PACKAGE" ]; then
    SENT="$WORK/$(basename "$PACKAGE").zip"
    ditto -c -k --keepParent "$PACKAGE" "$SENT"
fi

# Minutes as a rule; the first one took 29.
ANSWER="$WORK/answer.plist"
xcrun notarytool submit "$SENT" "$@" --wait --timeout 2h --output-format plist > "$ANSWER" || true
STATUS=$(/usr/libexec/PlistBuddy -c "Print :status" "$ANSWER" 2>/dev/null || echo "no answer")
ID=$(/usr/libexec/PlistBuddy -c "Print :id" "$ANSWER" 2>/dev/null || true)
echo "notarize.sh: $(basename "$PACKAGE"): $STATUS ${ID:+($ID)}"
if [ "$STATUS" != "Accepted" ]; then
    # Apple's log names each file refused and why.
    [ -z "$ID" ] || xcrun notarytool log "$ID" "$@" >&2 || true
    exit 1
fi

xcrun stapler staple "$PACKAGE"
xcrun stapler validate "$PACKAGE"
