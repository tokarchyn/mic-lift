#!/bin/sh
set -eu
cd "$(dirname "$0")"

./build.sh
app="build/Mic Lift.app"
version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
root="build/package"
components="build/components.plist"
component="build/component.pkg"
package="build/Mic-Lift-$version.pkg"
installer=${MIC_LIFT_INSTALLER_IDENTITY:-$(security find-identity -v | awk '/"Developer ID Installer/ { print $2; exit }')}
profile=${MIC_LIFT_NOTARY_PROFILE:-mic-lift}

rm -rf "$root" "$components" "$component" "$package"
mkdir -p "$root"
ditto "$app" "$root/Mic Lift.app"
pkgbuild --quiet --analyze --root "$root" "$components"
plutil -replace 0.BundleIsRelocatable -bool NO "$components"
pkgbuild --quiet --root "$root" --component-plist "$components" --scripts installer \
    --identifier local.miclift.wirelessgo.pkg --version "$version" \
    --install-location /Applications "$component"
if [ -z "$installer" ]; then
    productbuild --quiet --package "$component" "$package"
    rm -rf "$root" "$components" "$component"
    echo "Built $package unsigned, because the keychain has no Developer ID Installer certificate."
    exit 0
fi
if ! codesign -dvv "$app" 2>&1 | grep -q "^Authority=Developer ID Application"; then
    echo "package: Mic Lift.app isn't signed with a Developer ID Application certificate, so Apple won't notarize it." >&2
    exit 1
fi
productbuild --quiet --sign "$installer" --timestamp --package "$component" "$package"
rm -rf "$root" "$components" "$component"

echo "Notarizing $package. This takes a few minutes."
result=$(xcrun notarytool submit "$package" --keychain-profile "$profile" --wait --output-format json)
status=$(printf '%s' "$result" | plutil -extract status raw -o - -)
if [ "$status" != Accepted ]; then
    xcrun notarytool log "$(printf '%s' "$result" | plutil -extract id raw -o - -)" --keychain-profile "$profile" || true
    echo "package: notarization ended with status $status." >&2
    exit 1
fi
xcrun stapler staple "$package"
echo "Built, signed and notarized $package"
