#!/bin/sh
set -eu
cd "$(dirname "$0")"

./build.sh
build="build/Mic Lift.app"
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

driver_version() {
    info="$1/Mic Lift Enhanced.driver/Contents/Info.plist"
    if [ -f "$info" ]; then plutil -extract CFBundleVersion raw "$info"; else echo 0; fi
}
if [ "$(driver_version /Library/Audio/Plug-Ins/HAL)" -lt "$(driver_version build/driver)" ]; then
    echo "Installing the Mic Lift Enhanced microphone. Enter your password in the macOS dialog."
    package="$target/Contents/Resources/Mic Lift Enhanced.pkg"
    osascript -e "do shell script \"/usr/sbin/installer -pkg \" & quoted form of \"$package\" & \" -target /\" with prompt \"Mic Lift is installing the Mic Lift Enhanced microphone.\" with administrator privileges" >/dev/null ||
        echo "Mic Lift Enhanced wasn't installed. Run ./install.sh again to retry."
fi
open "$target"
echo "Installed and opened $target"
