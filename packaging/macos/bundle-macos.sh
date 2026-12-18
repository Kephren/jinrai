#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
APP_DIR="$ROOT_DIR/target/release/bundle/Jinr.ai.app"

cargo build --release --locked -p jinrai-app --bin jinrai --manifest-path "$ROOT_DIR/Cargo.toml"

rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources/skills"
cp "$ROOT_DIR/target/release/jinrai" "$APP_DIR/Contents/MacOS/jinrai"
cp "$ROOT_DIR/packaging/macos/Info.plist" "$APP_DIR/Contents/Info.plist"
cp "$ROOT_DIR/assets/jinrai.png" "$APP_DIR/Contents/Resources/jinrai.png"
cp -R "$ROOT_DIR/skills/." "$APP_DIR/Contents/Resources/skills/"

# Build a native Retina .icns app icon on macOS using built-in sips + iconutil
if command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
  ICONSET_DIR="$(mktemp -d)/jinrai.iconset"
  mkdir -p "$ICONSET_DIR"
  for sz in 16 32 128 256 512; do
    sips -z "$sz" "$sz" "$ROOT_DIR/assets/jinrai.png" --out "$ICONSET_DIR/icon_${sz}x${sz}.png" >/dev/null
    sz2=$((sz * 2))
    sips -z "$sz2" "$sz2" "$ROOT_DIR/assets/jinrai.png" --out "$ICONSET_DIR/icon_${sz}x${sz}@2x.png" >/dev/null
  done
  iconutil -c icns "$ICONSET_DIR" -o "$APP_DIR/Contents/Resources/jinrai.icns"
  rm -rf "$(dirname "$ICONSET_DIR")"
fi

if command -v hdiutil >/dev/null 2>&1; then
  DMG_OUT="$ROOT_DIR/target/release/bundle/Jinrai-macos.dmg"
  rm -f "$DMG_OUT"
  hdiutil create -volname "Jinr.ai" -srcfolder "$APP_DIR" -ov -format UDZO "$DMG_OUT"
  echo "Created $DMG_OUT"
else
  echo "Created $APP_DIR"
fi
