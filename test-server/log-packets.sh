#!/usr/bin/env bash
# Run the two-way packet logger in front of the local Paper server.
#
#   Minecraft client -> 127.0.0.1:25566 -> Paper 127.0.0.1:25565
#
# Everything is printed to the terminal and saved under logs/.
set -euo pipefail

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
cd "$DIR/packet-logger"

LISTEN="${MC_LOG_LISTEN:-127.0.0.1:25566}"
TARGET="${MC_LOG_TARGET:-127.0.0.1:25565}"

mkdir -p "$DIR/logs"
LOG_FILE="$DIR/logs/packets-$(date +%Y%m%d-%H%M%S).log"

echo "Building packet-logger (first run can take a minute)..."
cargo build --quiet

echo "Packet log: $LOG_FILE"
echo

# Keep the log file even if tee/cargo exits.
exec target/debug/packet-logger --listen "$LISTEN" --target "$TARGET" 2>&1 | tee "$LOG_FILE"
