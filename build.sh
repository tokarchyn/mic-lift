#!/bin/sh
set -eu
cd "$(dirname "$0")"

mode=${1:-}
plutil -lint Info.plist
version=$(sed -n 's/^version *= *"\(.*\)" *$/\1/p' CHANGELOG.toml | head -n 1)
if ! echo "$version" | grep -Eq '^[0-9]+\.[0-9]+(\.[0-9]+)?$'; then
    echo "build: the newest entry in CHANGELOG.toml needs a version like 1.5 or 1.5.1." >&2
    exit 1
fi
if [ "$mode" = dev ]; then
    name="Mic Lift Dev"
    out="build/dev"
else
    name="Mic Lift"
    out="build"
fi
bundle="$out/$name.app"
identities=$(security find-identity -v -p codesigning)
pick() {
    echo "$identities" | awk -v kind="\"$1" 'index($0, kind) { print $2; exit }'
}
identity=${MIC_LIFT_SIGNING_IDENTITY:-}
if [ -z "$identity" ] && [ "$mode" != dev ]; then
    identity=$(pick "Developer ID Application")
fi
identity=${identity:-$(pick "Apple Development")}
identity=${identity:--}
timestamp=--timestamp=none
if [ "$identity" != - ] && echo "$identities" | grep -F -- "$identity" | grep -q '"Developer ID Application'; then
    timestamp=--timestamp
fi
installer_identity=""
if [ "$mode" != dev ]; then
    installer_identity=$(security find-identity -v | awk '/"Developer ID Installer/ { print $2; exit }')
fi
if [ "$mode" = release ] && [ -z "$installer_identity" ]; then
    echo "build: a release needs a Developer ID Installer certificate in the keychain." >&2
    exit 1
fi
sign() {
    target=$1
    shift
    codesign --force --options runtime "$timestamp" --sign "$identity" "$@" "$target"
    codesign --verify --strict --verbose=2 "$target"
}

export MACOSX_DEPLOYMENT_TARGET=14.0
export CARGO_TARGET_DIR="$PWD/target"
cargo build --release --locked
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
cp assets/MicLift.icns "$bundle/Contents/Resources/"
plist="$bundle/Contents/Info.plist"
cp Info.plist "$plist"
plutil -replace CFBundleShortVersionString -string "$version" "$plist"
plutil -replace CFBundleVersion -string "$version" "$plist"
driver_version=$(plutil -extract CFBundleVersion raw driver/Info.plist)
plutil -replace MicLiftEnhancedVersion -string "$driver_version" "$plist"
if [ "$mode" = dev ]; then
    plutil -replace CFBundleIdentifier -string "$(plutil -extract CFBundleIdentifier raw Info.plist).dev" "$plist"
    plutil -replace CFBundleName -string "$name" "$plist"
    plutil -replace CFBundleDisplayName -string "$name" "$plist"
fi
rm -f "$bundle/Contents/MacOS/MicLift"
cp target/release/mic-lift "$bundle/Contents/MacOS/MicLift"
driver_root="$out/driver"
driver="$driver_root/Mic Lift Enhanced.driver"
rm -rf "$driver_root" "$bundle/Contents/PlugIns"
mkdir -p "$driver/Contents/MacOS" "$driver/Contents/Resources"
cp driver/Info.plist "$driver/Contents/"
cp assets/MicLift.icns "$driver/Contents/Resources/"
clang -bundle -Os -std=gnu11 -Wno-format-extra-args \
    -framework CoreAudio -framework CoreFoundation -framework Accelerate \
    -DkDriver_Name='"MicLiftEnhanced"' \
    -DkPlugIn_BundleID="\"$(plutil -extract CFBundleIdentifier raw driver/Info.plist)\"" \
    -DkPlugIn_Icon='"MicLift.icns"' \
    -DkHas_Driver_Name_Format=0 \
    -DkBox_Name='"Mic Lift Enhanced"' \
    -DkManufacturer_Name='"Mic Lift"' \
    -DkDevice_Name='"Mic Lift Enhanced"' \
    -DkDevice_IsHidden=0 -DkDevice_HasInput=1 -DkDevice_HasOutput=0 \
    -DkDevice2_Name='"Mic Lift Enhanced Output"' \
    -DkDevice2_IsHidden=1 -DkDevice2_HasInput=0 -DkDevice2_HasOutput=1 \
    -DkSampleRates=44100,48000 \
    -o "$driver/Contents/MacOS/$(plutil -extract CFBundleExecutable raw driver/Info.plist)" \
    driver/BlackHole.c
sign "$driver"

package="$out/driver-package"
resources="$package/resources"
installer_package="$package/Mic Lift Enhanced.pkg"
rm -rf "$package"
mkdir -p "$resources"
pkgbuild --quiet --analyze --root "$driver_root" "$package/components.plist"
plutil -replace 0.BundleIsRelocatable -bool NO "$package/components.plist"
pkgbuild --quiet --root "$driver_root" --component-plist "$package/components.plist" \
    --scripts installer/scripts --identifier io.github.tokarchyn.miclift.enhanced.pkg \
    --version "$driver_version" --install-location /Library/Audio/Plug-Ins/HAL "$package/component.pkg"
cp installer/resources/*.html "$resources/"
iconutil -c iconset assets/MicLift.icns -o "$package/MicLift.iconset"
sips -s format png -z 192 192 "$package/MicLift.iconset/icon_256x256@2x.png" \
    --padToHeightWidth 256 256 --out "$resources/background.png" >/dev/null
sips -s dpiWidth 144 -s dpiHeight 144 "$resources/background.png" >/dev/null
if [ -n "$installer_identity" ]; then
    set -- --sign "$installer_identity" --timestamp
else
    set --
fi
productbuild --quiet --distribution installer/Distribution.xml --resources "$resources" \
    --package-path "$package" "$@" "$installer_package"
if [ "$mode" = release ]; then
    ./notarize.sh "$installer_package"
fi
cp "$installer_package" "$bundle/Contents/Resources/"
sign "$bundle" --entitlements entitlements.plist
echo "Built $bundle"
