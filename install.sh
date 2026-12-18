#!/bin/sh
set -eu
cd "$(dirname "$0")"

./build.sh
build="build/$(plutil -extract CFBundleShortVersionString raw Info.plist)/Mic Lift.app"
target="/Applications/Mic Lift.app"

running() {
    for pid in $(pgrep -x MicLift); do
        case $(ps -o comm= -p "$pid" 2>/dev/null) in
            *"/Mic Lift.app/Contents/MacOS/MicLift") echo "$pid" ;;
        esac
    done
}

pids=$(running)
if [ -n "$pids" ]; then
    kill $pids
    while [ -n "$(running)" ]; do sleep 0.2; done
fi
rm -rf "$target"
ditto "$build" "$target"

cdhash() {
    codesign -dvvv "$1" 2>&1 | sed -n 's/^CDHash=//p'
}
driver="Contents/PlugIns/Mic Lift Enhanced.driver"
if [ "$(cdhash "$target/$driver")" != "$(cdhash "/Library/Audio/Plug-Ins/HAL/Mic Lift Enhanced.driver")" ]; then
    echo "Installing the Mic Lift Enhanced microphone. Enter your password in the macOS dialog."
    script=$(mktemp)
    cp installer/install-driver "$script"
    osascript -e "do shell script \"/bin/sh \" & quoted form of \"$script\" with prompt \"Mic Lift is installing the Mic Lift Enhanced microphone.\" with administrator privileges" >/dev/null ||
        echo "Mic Lift Enhanced wasn't installed. Run ./install.sh again to retry."
    rm -f "$script"
fi
open "$target"
echo "Installed and opened $target"
