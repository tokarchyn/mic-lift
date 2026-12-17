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
open "$target"
echo "Installed and opened $target"
