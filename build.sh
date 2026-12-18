#!/bin/sh
set -eu
cd "$(dirname "$0")"

plutil -lint Info.plist
version=$(sed -n 's/^version *= *"\(.*\)" *$/\1/p' CHANGELOG.toml | head -n 1)
if ! echo "$version" | grep -Eq '^[0-9]+\.[0-9]+(\.[0-9]+)?$'; then
    echo "build: the newest entry in CHANGELOG.toml needs a version like 1.5 or 1.5.1." >&2
    exit 1
fi
if [ "${1:-}" = dev ]; then
    name="Mic Lift Dev"
    bundle="build/dev/$name.app"
else
    name="Mic Lift"
    bundle="build/$name.app"
fi
identities=$(security find-identity -v -p codesigning)
pick() {
    echo "$identities" | awk -v kind="\"$1" 'index($0, kind) { print $2; exit }'
}
identity=${MIC_LIFT_SIGNING_IDENTITY:-}
if [ -z "$identity" ] && [ "${1:-}" != dev ]; then
    identity=$(pick "Developer ID Application")
fi
identity=${identity:-$(pick "Apple Development")}
identity=${identity:--}
timestamp=--timestamp=none
if [ "$identity" != - ] && echo "$identities" | grep -F -- "$identity" | grep -q '"Developer ID Application'; then
    timestamp=--timestamp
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
if [ "${1:-}" = dev ]; then
    plutil -replace CFBundleIdentifier -string "$(plutil -extract CFBundleIdentifier raw Info.plist).dev" "$plist"
    plutil -replace CFBundleName -string "$name" "$plist"
    plutil -replace CFBundleDisplayName -string "$name" "$plist"
fi
rm -f "$bundle/Contents/MacOS/MicLift"
cp target/release/mic-lift "$bundle/Contents/MacOS/MicLift"
driver="$bundle/Contents/PlugIns/Mic Lift Enhanced.driver"
rm -rf "$driver"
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
sign "$bundle" --entitlements entitlements.plist
echo "Built $bundle"
