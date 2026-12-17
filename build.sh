#!/bin/sh
set -eu
cd "$(dirname "$0")"

version=$(plutil -extract CFBundleShortVersionString raw Info.plist)
bundle="build/$version/Mic Lift.app"
mkdir -p "$bundle/Contents/MacOS"
plutil -lint Info.plist
cp Info.plist "$bundle/Contents/Info.plist"

xcrun clang -O2 -Wall -Wno-deprecated-declarations -fobjc-arc \
    -mmacosx-version-min=14.0 -fmodules-cache-path="$PWD/build/modules" \
    -framework Cocoa -framework AVFoundation -framework CoreAudio \
    src/Lift.m -o "$bundle/Contents/MacOS/MicLift"

codesign --force --sign - "$bundle"
codesign --verify --strict --verbose=2 "$bundle"
