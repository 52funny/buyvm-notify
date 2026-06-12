#!/usr/bin/env sh
set -eu

cd "$(dirname "$0")"

PID_FILE="buyvm_notify.pid"
LOG_FILE="buyvm_notify.log"

if [ -f "$PID_FILE" ]; then
    PID="$(cat "$PID_FILE")"
    if [ -n "$PID" ] && kill -0 "$PID" 2>/dev/null; then
        echo "buyvm_notify.py is already running with PID $PID"
        exit 0
    fi
fi

nohup cargo run --release >> "$LOG_FILE" 2>&1 &
echo "$!" > "$PID_FILE"
echo "Started buyvm-notify with PID $(cat "$PID_FILE")"
echo "Logs: $LOG_FILE"
