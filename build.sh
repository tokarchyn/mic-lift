#!/bin/sh
set -eu
cd "$(dirname "$0")"

plutil -lint Info.plist
if [ "${1:-}" = dev ]; then
    name="Mic Lift Dev"
    bundle="build/dev/$name.app"
else
    name="Mic Lift"
    bundle="build/$(plutil -extract CFBundleShortVersionString raw Info.plist)/$name.app"
fi
identity=${MIC_LIFT_SIGNING_IDENTITY:-$(security find-identity -v -p codesigning | awk '/"Apple Development/ { print $2; exit }')}

export MACOSX_DEPLOYMENT_TARGET=14.0
export CARGO_TARGET_DIR="$PWD/target"
cargo build --release --locked
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
cp assets/MicLift.icns "$bundle/Contents/Resources/"
plist="$bundle/Contents/Info.plist"
cp Info.plist "$plist"
if [ "${1:-}" = dev ]; then
    plutil -replace CFBundleIdentifier -string local.miclift.wirelessgo.dev "$plist"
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
codesign --force --sign "${identity:--}" "$driver"
codesign --verify --strict --verbose=2 "$driver"
codesign --force --sign "${identity:--}" "$bundle"
codesign --verify --strict --verbose=2 "$bundle"
echo "Built $bundle"
