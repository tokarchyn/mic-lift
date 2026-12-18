#!/bin/sh
set -eu
cd "$(dirname "$0")"

application=$(security find-identity -v -p codesigning | awk '/"Developer ID Application/ { print $2; exit }')
installer=$(security find-identity -v | awk '/"Developer ID Installer/ { print $2; exit }')
if [ -n "$application" ] && [ -n "$installer" ]; then
    ./build.sh release
else
    ./build.sh
fi
app="build/Mic Lift.app"
version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
stage="build/disk-image"
image="build/Mic-Lift-$version.dmg"

rm -rf "$stage" "$image"
mkdir -p "$stage"
ditto "$app" "$stage/Mic Lift.app"
ln -s /Applications "$stage/Applications"
# hdiutil on GitHub's macOS runners sometimes fails with "Resource busy".
attempt=1
until hdiutil create -quiet -volname "Mic Lift" -srcfolder "$stage" -fs APFS -format UDZO "$image"; do
    if [ "$attempt" -ge 3 ]; then
        exit 1
    fi
    attempt=$((attempt + 1))
    sleep 5
done
rm -rf "$stage"

if [ -z "$application" ] || [ -z "$installer" ]; then
    echo "Built $image unsigned, because the keychain needs Developer ID Application and Developer ID Installer certificates."
    exit 0
fi
if ! codesign -dvv "$app" 2>&1 | grep -q "^Authority=Developer ID Application"; then
    echo "package: Mic Lift.app isn't signed with a Developer ID Application certificate, so Apple won't notarize it." >&2
    exit 1
fi
codesign --sign "$application" --timestamp "$image"
./notarize.sh "$image"
echo "Built, signed and notarized $image"
