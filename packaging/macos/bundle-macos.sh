#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
APP_DIR="$ROOT_DIR/target/release/bundle/Jinr.ai.app"

cargo build --release --locked -p jinrai-app --bin jinrai --manifest-path "$ROOT_DIR/Cargo.toml"

rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources/skills"
cp "$ROOT_DIR/target/release/jinrai" "$APP_DIR/Contents/MacOS/jinrai"
cp "$ROOT_DIR/packaging/macos/Info.plist" "$APP_DIR/Contents/Info.plist"
cp "$ROOT_DIR/assets/jinrai.svg" "$APP_DIR/Contents/Resources/jinrai.svg"
cp -R "$ROOT_DIR/skills/." "$APP_DIR/Contents/Resources/skills/"

if command -v hdiutil >/dev/null 2>&1; then
  DMG_OUT="$ROOT_DIR/target/release/bundle/Jinrai-macos.dmg"
  rm -f "$DMG_OUT"
  hdiutil create -volname "Jinr.ai" -srcfolder "$APP_DIR" -ov -format UDZO "$DMG_OUT"
  echo "Created $DMG_OUT"
else
  echo "Created $APP_DIR"
fi
