#!/bin/sh
set -eu
cd "$(dirname "$0")"

./build.sh dev
dev="$PWD/build/dev/Mic Lift Dev.app"
log="$PWD/build/dev/MicLift.log"

running() {
    for pid in $(pgrep -x MicLift); do
        case $(ps -o comm= -p "$pid" 2>/dev/null) in
            *"/$1.app/Contents/MacOS/MicLift") echo "$pid" ;;
        esac
    done
}

stop() {
    pids=$(running "$1")
    [ -n "$pids" ] || return 0
    kill $pids
    while [ -n "$(running "$1")" ]; do sleep 0.2; done
}

installed=""
installed_pid=$(running "Mic Lift" | head -n 1)
if [ -n "$installed_pid" ]; then
    executable=$(ps -o comm= -p "$installed_pid")
    installed=${executable%/Contents/MacOS/MicLift}
    echo "Quitting $installed"
fi
stop "Mic Lift"
stop "Mic Lift Dev"

restore() {
    stop "Mic Lift Dev"
    [ -z "${tail_pid:-}" ] || kill "$tail_pid" 2>/dev/null || true
    if [ -n "$installed" ]; then
        open "$installed"
        echo "Reopened $installed"
    fi
}
trap restore EXIT
trap 'exit 130' INT TERM

rm -f "$log"
tail -F "$log" &
tail_pid=$!
echo "Running $dev. Quit it from its menu or press Ctrl-C to go back."
open -W "$dev" --stdout "$log" --stderr "$log"
