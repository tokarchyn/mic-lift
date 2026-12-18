#!/bin/sh
set -eu
cd "$(dirname "$0")"

./build.sh
version=$(plutil -extract CFBundleShortVersionString raw Info.plist)
build="build/$version"
root="$build/package"
components="$build/components.plist"
component="$build/component.pkg"
package="$build/Mic-Lift-$version.pkg"

rm -rf "$root" "$components" "$component" "$package"
mkdir -p "$root"
ditto "$build/Mic Lift.app" "$root/Mic Lift.app"
pkgbuild --quiet --analyze --root "$root" "$components"
plutil -replace 0.BundleIsRelocatable -bool NO "$components"
pkgbuild --quiet --root "$root" --component-plist "$components" --scripts installer \
    --identifier local.miclift.wirelessgo.pkg --version "$version" \
    --install-location /Applications "$component"
productbuild --quiet --package "$component" "$package"
rm -rf "$root" "$components" "$component"
echo "Built $package"
