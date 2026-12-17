#!/bin/sh
set -eu
cd "$(dirname "$0")"

plutil -lint Info.plist
version=$(plutil -extract CFBundleShortVersionString raw Info.plist)
bundle="build/$version/Mic Lift.app"
export MACOSX_DEPLOYMENT_TARGET=14.0
export CARGO_TARGET_DIR="$PWD/target"
cargo build --release --locked
mkdir -p "$bundle/Contents/MacOS"
cp Info.plist "$bundle/Contents/Info.plist"
cp target/release/mic-lift "$bundle/Contents/MacOS/MicLift"
codesign --force --sign - "$bundle"
codesign --verify --strict --verbose=2 "$bundle"
