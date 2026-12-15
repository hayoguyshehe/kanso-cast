#!/usr/bin/env bash
set -euo pipefail

DEST_DIR="${1:-$HOME/.cache/kansocast/ffmpeg-9.1-arm64}"

BASE_URL="https://ffmpeg.martin-riedl.de/download/macos/arm64/1795207104_9.1"
FFMPEG_ZIP_URL="${BASE_URL}/ffmpeg.zip"
FFMPEG_ZIP_SHA256="1f66e9a690a7f1c9e60b012379f8869c11818d1797f45b21dbb2f2564ba61ae1"

FFPROBE_ZIP_URL="${BASE_URL}/ffprobe.zip"
FFPROBE_ZIP_SHA256="6ef2df5f575042923a28537ab37adf936f28bf3e7b85de23a1447ed447ec1dbd"

VERSIONS_URL="${BASE_URL}/versions.txt"
VERSIONS_SHA256="664350204259c7df6a832d64aa731afd58da527f3d7f985c9678509e756e940b"

verify_sha256() {
    local file_path="$1"
    local expected="$2"
    local actual
    if [ -z "$expected" ]; then
        echo "ERROR: Empty expected SHA-256 for $file_path" >&2
        return 1
    fi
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

cache_valid() {
    [ -x "$DEST_DIR/ffmpeg" ] \
        && [ -x "$DEST_DIR/ffprobe" ] \
        && [ -f "$DEST_DIR/FFMPEG_VERSIONS.txt" ] \
        && [ -f "$DEST_DIR/FFMPEG_LICENSE.txt" ] \
        && [ -f "$DEST_DIR/FFMPEG_README.txt" ] \
        && [ -f "$DEST_DIR/ffmpeg.sha256" ] \
        && [ -f "$DEST_DIR/ffprobe.sha256" ] \
        && verify_sha256 "$DEST_DIR/FFMPEG_VERSIONS.txt" "$VERSIONS_SHA256" 2>/dev/null \
        && verify_sha256 "$DEST_DIR/ffmpeg" "$(cat "$DEST_DIR/ffmpeg.sha256")" 2>/dev/null \
        && verify_sha256 "$DEST_DIR/ffprobe" "$(cat "$DEST_DIR/ffprobe.sha256")" 2>/dev/null
}

mkdir -p "$DEST_DIR"

if cache_valid; then
    echo "Using verified cached static arm64 FFmpeg 9.1 / FFprobe 9.1 in $DEST_DIR"
else
    TMP_DIR="$(mktemp -d)"
    trap 'rm -rf "$TMP_DIR"' EXIT

    echo "Downloading static darwin-arm64 FFmpeg 9.1 (1795207104_9.1, verified via SHA-256)..."
    curl -fsSL --retry 3 --retry-delay 2 "$FFMPEG_ZIP_URL" -o "$TMP_DIR/ffmpeg.zip"
    verify_sha256 "$TMP_DIR/ffmpeg.zip" "$FFMPEG_ZIP_SHA256"
    unzip -p "$TMP_DIR/ffmpeg.zip" ffmpeg > "$TMP_DIR/ffmpeg"
    chmod +x "$TMP_DIR/ffmpeg"
    shasum -a 256 "$TMP_DIR/ffmpeg" | awk '{print $1}' > "$TMP_DIR/ffmpeg.sha256"

    curl -fsSL --retry 3 --retry-delay 2 "$FFPROBE_ZIP_URL" -o "$TMP_DIR/ffprobe.zip"
    verify_sha256 "$TMP_DIR/ffprobe.zip" "$FFPROBE_ZIP_SHA256"
    unzip -p "$TMP_DIR/ffprobe.zip" ffprobe > "$TMP_DIR/ffprobe"
    chmod +x "$TMP_DIR/ffprobe"
    shasum -a 256 "$TMP_DIR/ffprobe" | awk '{print $1}' > "$TMP_DIR/ffprobe.sha256"

    curl -fsSL --retry 3 --retry-delay 2 "$VERSIONS_URL" -o "$TMP_DIR/FFMPEG_VERSIONS.txt"
    verify_sha256 "$TMP_DIR/FFMPEG_VERSIONS.txt" "$VERSIONS_SHA256"

    cat > "$TMP_DIR/FFMPEG_README.txt" <<'EOF'
FFmpeg 9.1 & FFprobe 9.1 Static Runtime (macOS Apple Silicon / arm64)
======================================================================

KansoCast bundles unmodified external static binaries of ffmpeg and ffprobe
(spawning them strictly over OS pipes; KansoCast's own Rust code remains MIT).

Upstream Build & Version Manifest:
- FFmpeg upstream: https://ffmpeg.org (https://ffmpeg.org/download.html)
- Static arm64 build (1795207104_9.1):
  https://ffmpeg.martin-riedl.de/download/macos/arm64/1795207104_9.1/versions.txt
- Build script source repository:
  https://git.martin-riedl.de/ffmpeg/build-script

Included library versions and exact configure flags are recorded verbatim in
FFMPEG_VERSIONS.txt alongside this file.
EOF

    cat > "$TMP_DIR/FFMPEG_LICENSE.txt" <<'EOF'
FFmpeg External Runtime License Notice
======================================

FFmpeg is licensed primarily under LGPLv2.1+ with optional components enabled
under GPLv3+ (`--enable-gpl --enable-version3`, including libx264/libx265).

Because this bundled static build includes GPLv3+ codecs, redistribution is
governed by GNU GPL v3 (https://www.gnu.org/licenses/gpl-3.0.txt) for these
unmodified FFmpeg executables. Corresponding source code and exact configure
flags for the FFmpeg 9.1 build are available at:
- https://ffmpeg.org/download.html
- https://ffmpeg.martin-riedl.de/download/macos/arm64/1795207104_9.1/versions.txt
- https://git.martin-riedl.de/ffmpeg/build-script

Users may freely replace runtime/ffmpeg and runtime/ffprobe with any custom
system FFmpeg build via PATH or KANSO_FFMPEG_PATH.
EOF

    mv "$TMP_DIR/ffmpeg" "$DEST_DIR/ffmpeg"
    mv "$TMP_DIR/ffprobe" "$DEST_DIR/ffprobe"
    mv "$TMP_DIR/ffmpeg.sha256" "$DEST_DIR/ffmpeg.sha256"
    mv "$TMP_DIR/ffprobe.sha256" "$DEST_DIR/ffprobe.sha256"
    mv "$TMP_DIR/FFMPEG_VERSIONS.txt" "$DEST_DIR/FFMPEG_VERSIONS.txt"
    mv "$TMP_DIR/FFMPEG_README.txt" "$DEST_DIR/FFMPEG_README.txt"
    mv "$TMP_DIR/FFMPEG_LICENSE.txt" "$DEST_DIR/FFMPEG_LICENSE.txt"
    rm -rf "$TMP_DIR"
    trap - EXIT
fi

check_darwin_dylibs "$DEST_DIR/ffmpeg"
check_darwin_dylibs "$DEST_DIR/ffprobe"

"$DEST_DIR/ffmpeg" -version | head -n 1
