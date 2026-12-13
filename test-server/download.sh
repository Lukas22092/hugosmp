#!/usr/bin/env bash
# Download the exact Paper build used by this test server.
#
# Source: PaperMC Fill API (official)
#   https://fill.papermc.io/v3/projects/paper/versions/26.3/builds/273
set -euo pipefail

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
cd "$DIR"

JAR="paper-26.3-273.jar"
URL="https://fill-data.papermc.io/v1/objects/2279e4e07120679c8847eee24565b37494b8189b7fd9f33767a3757f2f041364/paper-26.3-273.jar"
SHA256="2279e4e07120679c8847eee24565b37494b8189b7fd9f33767a3757f2f041364"

sha256_of() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | awk '{print $1}'
    else
        shasum -a 256 "$1" | awk '{print $1}'
    fi
}

if [[ -f "$JAR" ]]; then
    actual="$(sha256_of "$JAR")"
    if [[ "$actual" == "$SHA256" ]]; then
        echo "$JAR already exists and matches the expected SHA-256."
        exit 0
    fi
    echo "Existing $JAR has the wrong SHA-256; downloading it again."
    rm -f "$JAR"
fi

echo "Downloading Paper 26.3 build 273..."
rm -f "$JAR.part"
curl -fL --retry 3 --retry-delay 2 -o "$JAR.part" "$URL"

actual="$(sha256_of "$JAR.part")"
if [[ "$actual" != "$SHA256" ]]; then
    echo "SHA-256 mismatch!" >&2
    echo "  expected: $SHA256" >&2
    echo "  actual:   $actual" >&2
    rm -f "$JAR.part"
    exit 1
fi

mv "$JAR.part" "$JAR"
echo "Verified $JAR (SHA-256 $SHA256)."
