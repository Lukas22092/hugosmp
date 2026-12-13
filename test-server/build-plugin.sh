#!/usr/bin/env bash
# Build plugins/FakeMenu.jar with the official Paper 26.3 API.
set -euo pipefail

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"

if ! command -v mvn >/dev/null 2>&1; then
    echo "Maven is required to build the plugin." >&2
    echo "On macOS: brew install maven" >&2
    exit 1
fi

if [[ -z "${JAVA_HOME:-}" && "$(uname -s)" == "Darwin" ]]; then
    JAVA_HOME="$(/usr/libexec/java_home -v 25 2>/dev/null || true)"
    export JAVA_HOME
fi

mvn -q -B -f "$DIR/plugin/pom.xml" package
mkdir -p "$DIR/plugins"
cp "$DIR/plugin/target/FakeMenu.jar" "$DIR/plugins/FakeMenu.jar"
echo "Installed $DIR/plugins/FakeMenu.jar"
