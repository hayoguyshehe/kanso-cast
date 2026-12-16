#!/usr/bin/env bash
set -euo pipefail

if [ "$(uname -s)" != "Darwin" ]; then
    echo "ERROR: scripts/package-macos.sh must run on macOS (Darwin)." >&2
    exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
DIST_ROOT="$ROOT_DIR/dist"

VERSION="$(awk -F'=' '
    /^\[workspace\.package\]/ { in_ws=1; next }
    /^\[/ { in_ws=0 }
    in_ws && $1 ~ /^[[:space:]]*version[[:space:]]*$/ {
        gsub(/["[:space:]]/, "", $2); print $2; exit
    }
' "$ROOT_DIR/Cargo.toml")"

if [ -z "$VERSION" ]; then
    echo "ERROR: Failed to parse workspace version from Cargo.toml" >&2
    exit 1
fi

APP_BUNDLE="$DIST_ROOT/KansoCast.app"
DMG_PATH="$DIST_ROOT/KansoCast-v${VERSION}-macos-arm64.dmg"
SUMS_PATH="$DIST_ROOT/SHA256SUMS-macos-arm64.txt"

TMP_WORK="$(mktemp -d)"
VERIFY_MOUNT="$TMP_WORK/dmg_mount"
cleanup() {
    hdiutil detach "$VERIFY_MOUNT" -force >/dev/null 2>&1 || true
    rm -rf "$TMP_WORK"
}
trap cleanup EXIT

echo "1/7 Building KansoCast v${VERSION} release binary for macOS Apple Silicon..."
if [ "${KANSO_SKIP_BUILD:-0}" != "1" ]; then
    cargo build --release --manifest-path "$ROOT_DIR/Cargo.toml" -p kansocast
fi

BIN_SRC="$ROOT_DIR/target/release/kansocast"
if [ ! -x "$BIN_SRC" ]; then
    echo "ERROR: Release binary not found at $BIN_SRC" >&2
    exit 1
fi
BIN_FILE_INFO="$(file "$BIN_SRC")"
echo "Built binary: $BIN_FILE_INFO"
case "$BIN_FILE_INFO" in
    *arm64*) ;;
    *)
        echo "ERROR: Expected arm64 Mach-O binary, got: $BIN_FILE_INFO" >&2
        exit 1
        ;;
esac

echo "2/7 Preparing verified zero-dependency arm64 FFmpeg/FFprobe runtime..."
FFMPEG_CACHE_DIR="${KANSO_MACOS_FFMPEG_DIR:-$HOME/.cache/kansocast/ffmpeg-9.1-arm64}"
bash "$SCRIPT_DIR/fetch-macos-ffmpeg.sh" "$FFMPEG_CACHE_DIR"

echo "3/7 Generating KansoCast.icns bundle icon..."
ICON_SRC="$ROOT_DIR/crates/studio-app/icons/icon.png"
if [ ! -f "$ICON_SRC" ]; then
    echo "ERROR: Source icon not found at $ICON_SRC" >&2
    exit 1
fi
ICONSET_DIR="$TMP_WORK/KansoCast.iconset"
mkdir -p "$ICONSET_DIR"
sips -s format png -z 16 16     "$ICON_SRC" --out "$ICONSET_DIR/icon_16x16.png"      >/dev/null
sips -s format png -z 32 32     "$ICON_SRC" --out "$ICONSET_DIR/icon_16x16@2x.png"   >/dev/null
sips -s format png -z 32 32     "$ICON_SRC" --out "$ICONSET_DIR/icon_32x32.png"      >/dev/null
sips -s format png -z 64 64     "$ICON_SRC" --out "$ICONSET_DIR/icon_32x32@2x.png"   >/dev/null
sips -s format png -z 128 128   "$ICON_SRC" --out "$ICONSET_DIR/icon_128x128.png"    >/dev/null
sips -s format png -z 256 256   "$ICON_SRC" --out "$ICONSET_DIR/icon_128x128@2x.png" >/dev/null
sips -s format png -z 256 256   "$ICON_SRC" --out "$ICONSET_DIR/icon_256x256.png"    >/dev/null
sips -s format png -z 512 512   "$ICON_SRC" --out "$ICONSET_DIR/icon_256x256@2x.png" >/dev/null
sips -s format png -z 512 512   "$ICON_SRC" --out "$ICONSET_DIR/icon_512x512.png"    >/dev/null
sips -s format png -z 1024 1024 "$ICON_SRC" --out "$ICONSET_DIR/icon_512x512@2x.png" >/dev/null
iconutil -c icns "$ICONSET_DIR" -o "$TMP_WORK/KansoCast.icns"

echo "4/7 Assembling $APP_BUNDLE..."
mkdir -p "$DIST_ROOT"
rm -rf "$APP_BUNDLE"
mkdir -p \
    "$APP_BUNDLE/Contents/MacOS" \
    "$APP_BUNDLE/Contents/Resources/runtime" \
    "$APP_BUNDLE/Contents/Resources/plugins" \
    "$APP_BUNDLE/Contents/Resources/templates" \
    "$APP_BUNDLE/Contents/Resources/docs"

cp "$BIN_SRC" "$APP_BUNDLE/Contents/MacOS/kansocast"
chmod +x "$APP_BUNDLE/Contents/MacOS/kansocast"
printf 'APPL????' > "$APP_BUNDLE/Contents/PkgInfo"

sed "s/__VERSION__/${VERSION}/g" "$ROOT_DIR/installer/macos/Info.plist.template" > "$APP_BUNDLE/Contents/Info.plist"
plutil -lint "$APP_BUNDLE/Contents/Info.plist"
cp "$TMP_WORK/KansoCast.icns" "$APP_BUNDLE/Contents/Resources/KansoCast.icns"

cp "$FFMPEG_CACHE_DIR/ffmpeg" "$APP_BUNDLE/Contents/Resources/runtime/ffmpeg"
cp "$FFMPEG_CACHE_DIR/ffprobe" "$APP_BUNDLE/Contents/Resources/runtime/ffprobe"
cp "$FFMPEG_CACHE_DIR/FFMPEG_LICENSE.txt" "$APP_BUNDLE/Contents/Resources/runtime/FFMPEG_LICENSE.txt"
cp "$FFMPEG_CACHE_DIR/FFMPEG_README.txt" "$APP_BUNDLE/Contents/Resources/runtime/FFMPEG_README.txt"
if [ -f "$FFMPEG_CACHE_DIR/FFMPEG_VERSIONS.txt" ]; then
    cp "$FFMPEG_CACHE_DIR/FFMPEG_VERSIONS.txt" "$APP_BUNDLE/Contents/Resources/runtime/FFMPEG_VERSIONS.txt"
fi
chmod +x "$APP_BUNDLE/Contents/Resources/runtime/ffmpeg" "$APP_BUNDLE/Contents/Resources/runtime/ffprobe"

cp -R "$ROOT_DIR/plugins/." "$APP_BUNDLE/Contents/Resources/plugins/"
find "$APP_BUNDLE/Contents/Resources/plugins" -name '.DS_Store' -delete

if [ -d "$ROOT_DIR/templates" ]; then
    cp -R "$ROOT_DIR/templates/." "$APP_BUNDLE/Contents/Resources/templates/"
    find "$APP_BUNDLE/Contents/Resources/templates" -name '.DS_Store' -delete
fi

for doc in README.md CHANGELOG.md LICENSE SECURITY.md CODE_SIGNING_POLICY.md THIRD_PARTY_NOTICES.md ARCHITECTURE.md PLUGIN_SDK.md; do
    if [ -f "$ROOT_DIR/$doc" ]; then
        cp "$ROOT_DIR/$doc" "$APP_BUNDLE/Contents/Resources/docs/$doc"
    fi
done

echo "5/7 Auditing portability (otool -L), VideoToolbox encoders, and signing bundle..."
for binary in \
    "$APP_BUNDLE/Contents/MacOS/kansocast" \
    "$APP_BUNDLE/Contents/Resources/runtime/ffmpeg" \
    "$APP_BUNDLE/Contents/Resources/runtime/ffprobe"; do
    if otool -L "$binary" | grep -qE '(/opt/homebrew/|/usr/local/)'; then
        echo "ERROR: Non-portable dynamic library reference in $binary:" >&2
        otool -L "$binary" >&2
        exit 1
    fi
done

ENCODERS_OUT="$("$APP_BUNDLE/Contents/Resources/runtime/ffmpeg" -hide_banner -encoders)"
for required_enc in h264_videotoolbox hevc_videotoolbox libx264; do
    if ! printf '%s\n' "$ENCODERS_OUT" | grep -q "$required_enc"; then
        echo "ERROR: Bundled FFmpeg missing required encoder '$required_enc'" >&2
        exit 1
    fi
done
"$APP_BUNDLE/Contents/Resources/runtime/ffprobe" -version >/dev/null

if [ -n "${APPLE_SIGNING_IDENTITY:-}" ]; then
    echo "Signing with Developer ID identity..."
    codesign --force --options runtime --timestamp --sign "$APPLE_SIGNING_IDENTITY" \
        "$APP_BUNDLE/Contents/Resources/runtime/ffmpeg"
    codesign --force --options runtime --timestamp --sign "$APPLE_SIGNING_IDENTITY" \
        "$APP_BUNDLE/Contents/Resources/runtime/ffprobe"
    codesign --force --options runtime --timestamp \
        --entitlements "$ROOT_DIR/installer/macos/entitlements.plist" \
        --sign "$APPLE_SIGNING_IDENTITY" \
        "$APP_BUNDLE"
else
    echo "Applying ad-hoc signature (no APPLE_SIGNING_IDENTITY provided)..."
    codesign --force --sign - "$APP_BUNDLE/Contents/Resources/runtime/ffmpeg"
    codesign --force --sign - "$APP_BUNDLE/Contents/Resources/runtime/ffprobe"
    codesign --force --sign - "$APP_BUNDLE"
fi

codesign --verify --deep --strict --verbose=2 "$APP_BUNDLE"

echo "6/7 Creating compressed disk image $DMG_PATH..."
DMG_STAGE="$TMP_WORK/dmg_stage"
mkdir -p "$DMG_STAGE"
ditto "$APP_BUNDLE" "$DMG_STAGE/KansoCast.app"
ln -s /Applications "$DMG_STAGE/Applications"
cp "$ROOT_DIR/LICENSE" "$DMG_STAGE/LICENSE"
cp "$ROOT_DIR/THIRD_PARTY_NOTICES.md" "$DMG_STAGE/THIRD_PARTY_NOTICES.md"

cat > "$DMG_STAGE/README-macOS.txt" <<EOF
KansoCast v${VERSION} for macOS Apple Silicon (arm64)
=====================================================

1. Drag KansoCast.app into the Applications shortcut.
2. On first launch, grant macOS permissions when prompted:
   - Screen & System Audio Recording (ScreenCaptureKit displays, windows, and audio)
   - Camera (webcam sources)
   - Microphone (voice mixer + RNNoise)
3. Public Beta Gatekeeper note (unsigned / ad-hoc beta builds):
   If macOS warns that the app cannot be verified yet, open System Settings ->
   Privacy & Security -> Open Anyway, or run:
     xattr -cr /Applications/KansoCast.app
4. Verify archive integrity against SHA256SUMS-macos-arm64.txt:
     shasum -a 256 KansoCast-v${VERSION}-macos-arm64.dmg
EOF

rm -f "$DMG_PATH"
hdiutil create \
    -volname "KansoCast v${VERSION}" \
    -srcfolder "$DMG_STAGE" \
    -ov \
    -format UDZO \
    -imagekey zlib-level=9 \
    "$DMG_PATH"

if [ -n "${APPLE_SIGNING_IDENTITY:-}" ]; then
    codesign --force --timestamp --sign "$APPLE_SIGNING_IDENTITY" "$DMG_PATH"
    if [ -n "${APPLE_ID:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ] && [ -n "${APPLE_APP_PASSWORD:-}" ]; then
        echo "Submitting DMG for Apple notarization..."
        xcrun notarytool submit "$DMG_PATH" \
            --apple-id "$APPLE_ID" \
            --team-id "$APPLE_TEAM_ID" \
            --password "$APPLE_APP_PASSWORD" \
            --wait
        xcrun stapler staple "$DMG_PATH"
    fi
fi

echo "7/7 Verifying DMG integrity, mount layout, signature, and SHA-256..."
hdiutil verify "$DMG_PATH"
mkdir -p "$VERIFY_MOUNT"
hdiutil attach "$DMG_PATH" -nobrowse -readonly -mountpoint "$VERIFY_MOUNT"

test -x "$VERIFY_MOUNT/KansoCast.app/Contents/MacOS/kansocast"
test -f "$VERIFY_MOUNT/KansoCast.app/Contents/Info.plist"
test -f "$VERIFY_MOUNT/KansoCast.app/Contents/Resources/KansoCast.icns"
test -x "$VERIFY_MOUNT/KansoCast.app/Contents/Resources/runtime/ffmpeg"
test -x "$VERIFY_MOUNT/KansoCast.app/Contents/Resources/runtime/ffprobe"
test -f "$VERIFY_MOUNT/KansoCast.app/Contents/Resources/plugins/live-hud/plugin.toml"
test -f "$VERIFY_MOUNT/KansoCast.app/Contents/Resources/templates/broadcast-overlays/index.html"
test -f "$VERIFY_MOUNT/KansoCast.app/Contents/Resources/templates/broadcast-overlays/solari_airport_broadcast_studio.html"
test -L "$VERIFY_MOUNT/Applications"

codesign --verify --deep --strict "$VERIFY_MOUNT/KansoCast.app"
"$VERIFY_MOUNT/KansoCast.app/Contents/Resources/runtime/ffmpeg" -version | head -n 1

hdiutil detach "$VERIFY_MOUNT"

(cd "$DIST_ROOT" && shasum -a 256 "KansoCast-v${VERSION}-macos-arm64.dmg" "KansoCast.app/Contents/MacOS/kansocast") > "$SUMS_PATH"

echo "Packaged cleanly -> $DMG_PATH ($(du -h "$DMG_PATH" | awk '{print $1}'))"
cat "$SUMS_PATH"
