#!/usr/bin/env bash
# Start Paper 26.3 (build 273) with 2 GiB of RAM.
#
# By default the server runs inside a detached `screen` session so that
# reset.sh can send a clean `/stop`. Attach with:
#   screen -r azalea-test
# Detach again with Ctrl-A, then D.
set -euo pipefail

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
cd "$DIR"

JAR="$DIR/paper-26.3-273.jar"
PID_FILE="$DIR/server.pid"
SESSION="${MC_SESSION:-azalea-test}"

mkdir -p "$DIR/logs" "$DIR/plugins"

resolve_java() {
    # Prefer a real Java 25 installation on macOS, even if JAVA_HOME or the
    # shell's default java currently points at an older JDK.
    if [[ "$(uname -s)" == "Darwin" ]]; then
        local home
        if home="$(/usr/libexec/java_home -v 25 2>/dev/null)"; then
            printf '%s\n' "$home/bin/java"
            return 0
        fi
    fi
    if [[ -n "${JAVA_HOME:-}" && -x "$JAVA_HOME/bin/java" ]]; then
        printf '%s\n' "$JAVA_HOME/bin/java"
        return 0
    fi
    command -v java
}

JAVA_BIN="$(resolve_java || true)"
if [[ -z "$JAVA_BIN" || ! -x "$JAVA_BIN" ]]; then
    echo "Java 25 was not found. Install it, or set JAVA_HOME to a Java 25 JDK." >&2
    echo "On macOS: brew install --cask temurin@25" >&2
    exit 1
fi

JAVA_MAJOR="$("$JAVA_BIN" -version 2>&1 | sed -n '1s/.*version "\([0-9][0-9]*\).*/\1/p')"
if [[ ! "$JAVA_MAJOR" =~ ^[0-9]+$ ]] || (( JAVA_MAJOR < 25 )); then
    echo "Minecraft 26.3 requires Java 25+; found Java ${JAVA_MAJOR:-unknown} at $JAVA_BIN." >&2
    echo "On macOS: brew install --cask temurin@25" >&2
    exit 1
fi

if [[ ! -f "$JAR" ]]; then
    echo "Missing $JAR. Run ./download.sh first." >&2
    exit 1
fi

# Running start.sh is treated as accepting the Minecraft EULA.
if ! grep -qs '^eula=true$' "$DIR/eula.txt"; then
    cat > "$DIR/eula.txt" <<'EOF'
# By setting eula=true you agree to the Minecraft EULA:
# https://aka.ms/MinecraftEULA
eula=true
EOF
    echo "Accepted the Minecraft EULA (wrote eula.txt)."
fi

# Internal mode: this process becomes the Java server inside screen.
if [[ "${1:-}" == "--in-screen" ]]; then
    echo "$$" > "$PID_FILE"
    exec "$JAVA_BIN" -Xms2G -Xmx2G -jar "$JAR" --nogui
fi

session_exists() {
    command -v screen >/dev/null 2>&1 || return 1
    local sessions
    # macOS screen exits with status 1 even when sessions exist, so do not use
    # it in a pipeline together with `set -o pipefail`.
    sessions="$(screen -ls 2>/dev/null || true)"
    [[ "$sessions" == *".${SESSION}"* ]]
}

if session_exists; then
    echo "A screen session named '$SESSION' is already running."
    echo "Attach with: screen -r $SESSION"
    exit 1
fi

if [[ -f "$PID_FILE" ]]; then
    old_pid="$(cat "$PID_FILE" 2>/dev/null || true)"
    if [[ -n "$old_pid" ]] && kill -0 "$old_pid" 2>/dev/null; then
        echo "The server is already running with PID $old_pid."
        exit 1
    fi
    rm -f "$PID_FILE"
fi

# Refuse to start if something else already owns 25565.
if command -v nc >/dev/null 2>&1 && nc -z 127.0.0.1 25565 2>/dev/null; then
    echo "Port 25565 is already in use. Stop the other server first." >&2
    exit 1
fi

if [[ "${MC_FOREGROUND:-0}" == "1" ]] || ! command -v screen >/dev/null 2>&1; then
    echo "Running in the foreground (stop with Ctrl-C)."
    exec "$DIR/start.sh" --in-screen
fi

echo "Starting Paper 26.3 build 273 with Java $JAVA_MAJOR ($JAVA_BIN)..."
screen -dmS "$SESSION" "$DIR/start.sh" --in-screen

# Wait for the screen child to publish its PID. The old macOS screen can take
# a few seconds to register the session, so do not rely on a single short sleep.
server_pid=""
for _ in {1..20}; do
    if [[ -f "$PID_FILE" ]]; then
        server_pid="$(cat "$PID_FILE" 2>/dev/null || true)"
        if [[ -n "$server_pid" ]] && kill -0 "$server_pid" 2>/dev/null; then
            break
        fi
    fi
    sleep 1
done

if [[ -z "$server_pid" ]] || ! kill -0 "$server_pid" 2>/dev/null; then
    echo "The server did not start. Check $DIR/logs/latest.log." >&2
    exit 1
fi

# Wait for the listener so that an immediate /stop or bot connection works.
echo "Waiting for 127.0.0.1:25565..."
server_ready=0
for _ in {1..120}; do
    server_pid="$(cat "$PID_FILE" 2>/dev/null || true)"
    if [[ -z "$server_pid" ]] || ! kill -0 "$server_pid" 2>/dev/null; then
        echo "The server exited while starting. Check $DIR/logs/latest.log." >&2
        exit 1
    fi
    if ! command -v nc >/dev/null 2>&1 || nc -z 127.0.0.1 25565 2>/dev/null; then
        server_ready=1
        break
    fi
    sleep 1
done

if (( server_ready == 0 )); then
    echo "The server did not open port 25565 in time. Check $DIR/logs/latest.log." >&2
    exit 1
fi

cat <<EOF
Paper is listening on 127.0.0.1:25565 in screen session '$SESSION'.

  Attach to the console:  screen -r $SESSION
  Detach:                 Ctrl-A, then D
  Follow the log:         tail -f $DIR/logs/latest.log
  Reset world + restart:  $DIR/reset.sh
EOF
