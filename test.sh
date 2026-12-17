#!/bin/sh
set -eu
cd "$(dirname "$0")"

mkdir -p build/tests
xcrun clang -O2 -Wall -std=c11 -Isrc -mmacosx-version-min=14.0 \
    tests/test.c -o build/tests/dsp
xcrun clang -O2 -Wall -std=c11 -Isrc -mmacosx-version-min=14.0 \
    tests/voice.c -o build/tests/voice
xcrun clang -O2 -Wall -Wno-deprecated-declarations -fobjc-arc -Isrc \
    -mmacosx-version-min=14.0 -fmodules-cache-path="$PWD/build/modules" \
    -framework Cocoa -framework AVFoundation -framework CoreAudio \
    tests/IOTest.m -o build/tests/io

build/tests/dsp
build/tests/voice
build/tests/io
