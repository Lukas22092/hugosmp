#!/usr/bin/env bash
# Cleanly stop the server, delete the world, and start it again.
set -euo pipefail

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
cd "$DIR"

PID_FILE="$DIR/server.pid"
SESSION="${MC_SESSION:-azalea-test}"

session_exists() {
    command -v screen >/dev/null 2>&1 || return 1
    local sessions
    # macOS screen exits with status 1 even when sessions exist, so do not use
    # it in a pipeline together with `set -o pipefail`.
    sessions="$(screen -ls 2>/dev/null || true)"
    [[ "$sessions" == *".${SESSION}"* ]]
}

find_server_pid() {
    local pid=""
    if [[ -f "$PID_FILE" ]]; then
        pid="$(cat "$PID_FILE" 2>/dev/null || true)"
    fi
    if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
        printf '%s\n' "$pid"
        return 0
    fi

    # Fallback if screen/PID bookkeeping was lost but the JVM is still alive.
    pid="$(pgrep -f "$DIR/paper-26.3-273.jar" 2>/dev/null | head -n 1 || true)"
    if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
        printf '%s\n' "$pid"
        return 0
    fi
    return 1
}

stop_server() {
    local pid=""
    pid="$(find_server_pid || true)"

    if session_exists; then
        echo "Sending /stop to screen session '$SESSION'..."
        screen -S "$SESSION" -p 0 -X stuff $'stop\n' || true
    elif [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
        echo "Sending SIGTERM to PID $pid..."
        kill -TERM "$pid" 2>/dev/null || true
    else
        echo "The server does not appear to be running."
        rm -f "$PID_FILE"
        return 0
    fi

    if [[ -n "$pid" ]]; then
        local i
        for i in {1..60}; do
            if ! kill -0 "$pid" 2>/dev/null; then
                break
            fi
            sleep 1
        done
        if kill -0 "$pid" 2>/dev/null; then
            echo "Server did not stop within 60s; killing PID $pid."
            kill -KILL "$pid" 2>/dev/null || true
        fi
    else
        local i
        for i in {1..60}; do
            if ! session_exists; then
                break
            fi
            sleep 1
        done
        if session_exists; then
            echo "Screen session did not exit; terminating it."
            screen -S "$SESSION" -X quit || true
        fi
    fi

    rm -f "$PID_FILE"
}

stop_server

echo "Deleting world (world, world_nether, world_the_end)..."
rm -rf "$DIR/world" "$DIR/world_nether" "$DIR/world_the_end"

echo "Restarting..."
"$DIR/start.sh"

# Wait until the server process is alive and 25565 is accepting connections.
for i in {1..120}; do
    pid="$(cat "$PID_FILE" 2>/dev/null || true)"
    if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
        if ! command -v nc >/dev/null 2>&1 || nc -z 127.0.0.1 25565 2>/dev/null; then
            echo "Server is up on 127.0.0.1:25565."
            exit 0
        fi
    fi
    sleep 1
done

echo "The server did not become ready in time." >&2
echo "Check $DIR/logs/latest.log." >&2
exit 1
