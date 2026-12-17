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
codesign --force --sign "${identity:--}" "$bundle"
codesign --verify --strict --verbose=2 "$bundle"
echo "Built $bundle"
