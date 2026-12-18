#!/bin/sh
set -eu
file=$1
profile=${MIC_LIFT_NOTARY_PROFILE:-mic-lift}

echo "Notarizing $file. This takes a few minutes."
result=$(xcrun notarytool submit "$file" --keychain-profile "$profile" --wait --output-format json)
status=$(printf '%s' "$result" | plutil -extract status raw -o - -)
if [ "$status" != Accepted ]; then
    xcrun notarytool log "$(printf '%s' "$result" | plutil -extract id raw -o - -)" --keychain-profile "$profile" || true
    echo "notarize: $file ended with status $status." >&2
    exit 1
fi
xcrun stapler staple "$file"
