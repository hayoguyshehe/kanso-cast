#!/usr/bin/env bash
set -euo pipefail

DEST_DIR="${1:-$HOME/.cache/kansocast/ffmpeg-b6.1.1-arm64}"

FFMPEG_GZ_URL="https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/ffmpeg-darwin-arm64.gz"
FFMPEG_GZ_SHA256="8923876afa8db5585022d7860ec7e589af192f441c56793971276d450ed3bbfa"
FFMPEG_BIN_SHA256="a90e3db6a3fd35f6074b013f948b1aa45b31c6375489d39e572bea3f18336584"

FFPROBE_GZ_URL="https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/ffprobe-darwin-arm64.gz"
FFPROBE_GZ_SHA256="d986a8ec7b030899fe66a8a288ed809a3543338705a3ce178cfb85869c5d80be"
FFPROBE_BIN_SHA256="bb2db6f5d8cef919da12fbf592119a987202a8c060a886f3cab091f9cab90b64"

LICENSE_URL="https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/darwin-arm64.LICENSE"
LICENSE_SHA256="cb48bf09a11f5fb576cddb0431c8f5ed0a60157a9ec942adffc13907cbe083f2"

README_URL="https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/darwin-arm64.README"
README_SHA256="05ba4b92c96605434b1aaae3eedf5a2c280c9607bf78ffca9a5b536d9af2dc6a"

verify_sha256() {
    local file_path="$1"
    local expected="$2"
    local actual
    actual="$(shasum -a 256 "$file_path" | awk '{print $1}')"
    if [ "$actual" != "$expected" ]; then
        echo "ERROR: SHA-256 mismatch for $file_path" >&2
        echo "  expected: $expected" >&2
        echo "  actual:   $actual" >&2
        return 1
    fi
}

check_darwin_dylibs() {
    local bin_path="$1"
    if [ "$(uname -s)" = "Darwin" ]; then
        if otool -L "$bin_path" | grep -qE '(/opt/homebrew/|/usr/local/)'; then
            echo "ERROR: Non-system dynamic library dependency detected in $bin_path:" >&2
            otool -L "$bin_path" >&2
            return 1
        fi
    fi
}

mkdir -p "$DEST_DIR"

if [ -x "$DEST_DIR/ffmpeg" ] \
    && [ -x "$DEST_DIR/ffprobe" ] \
    && [ -f "$DEST_DIR/FFMPEG_LICENSE.txt" ] \
    && [ -f "$DEST_DIR/FFMPEG_README.txt" ] \
    && verify_sha256 "$DEST_DIR/ffmpeg" "$FFMPEG_BIN_SHA256" 2>/dev/null \
    && verify_sha256 "$DEST_DIR/ffprobe" "$FFPROBE_BIN_SHA256" 2>/dev/null \
    && verify_sha256 "$DEST_DIR/FFMPEG_LICENSE.txt" "$LICENSE_SHA256" 2>/dev/null \
    && verify_sha256 "$DEST_DIR/FFMPEG_README.txt" "$README_SHA256" 2>/dev/null; then
    echo "Using verified cached static arm64 FFmpeg/FFprobe in $DEST_DIR"
else
    TMP_DIR="$(mktemp -d)"
    trap 'rm -rf "$TMP_DIR"' EXIT

    echo "Downloading static darwin-arm64 FFmpeg b6.1.1 (verified via SHA-256)..."
    curl -fsSL --retry 3 --retry-delay 2 "$FFMPEG_GZ_URL" -o "$TMP_DIR/ffmpeg.gz"
    verify_sha256 "$TMP_DIR/ffmpeg.gz" "$FFMPEG_GZ_SHA256"
    gzip -dc "$TMP_DIR/ffmpeg.gz" > "$TMP_DIR/ffmpeg"
    verify_sha256 "$TMP_DIR/ffmpeg" "$FFMPEG_BIN_SHA256"
    chmod +x "$TMP_DIR/ffmpeg"

    curl -fsSL --retry 3 --retry-delay 2 "$FFPROBE_GZ_URL" -o "$TMP_DIR/ffprobe.gz"
    verify_sha256 "$TMP_DIR/ffprobe.gz" "$FFPROBE_GZ_SHA256"
    gzip -dc "$TMP_DIR/ffprobe.gz" > "$TMP_DIR/ffprobe"
    verify_sha256 "$TMP_DIR/ffprobe" "$FFPROBE_BIN_SHA256"
    chmod +x "$TMP_DIR/ffprobe"

    curl -fsSL --retry 3 --retry-delay 2 "$LICENSE_URL" -o "$TMP_DIR/FFMPEG_LICENSE.txt"
    verify_sha256 "$TMP_DIR/FFMPEG_LICENSE.txt" "$LICENSE_SHA256"

    curl -fsSL --retry 3 --retry-delay 2 "$README_URL" -o "$TMP_DIR/FFMPEG_README.txt"
    verify_sha256 "$TMP_DIR/FFMPEG_README.txt" "$README_SHA256"

    mv "$TMP_DIR/ffmpeg" "$DEST_DIR/ffmpeg"
    mv "$TMP_DIR/ffprobe" "$DEST_DIR/ffprobe"
    mv "$TMP_DIR/FFMPEG_LICENSE.txt" "$DEST_DIR/FFMPEG_LICENSE.txt"
    mv "$TMP_DIR/FFMPEG_README.txt" "$DEST_DIR/FFMPEG_README.txt"
    rm -rf "$TMP_DIR"
    trap - EXIT
fi

check_darwin_dylibs "$DEST_DIR/ffmpeg"
check_darwin_dylibs "$DEST_DIR/ffprobe"

"$DEST_DIR/ffmpeg" -version | head -n 1
