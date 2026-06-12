#!/usr/bin/env sh
set -eu

cd "$(dirname "$0")"

PID_FILE="buyvm_notify.pid"

if [ ! -f "$PID_FILE" ]; then
    echo "No PID file found."
    exit 0
fi

PID="$(cat "$PID_FILE")"
if [ -z "$PID" ]; then
    echo "PID file is empty."
    rm -f "$PID_FILE"
    exit 0
fi

if kill -0 "$PID" 2>/dev/null; then
    kill "$PID"
    echo "Stopped buyvm-notify with PID $PID"
else
    echo "Process $PID is not running."
fi

rm -f "$PID_FILE"
