#!/usr/bin/env bash
set -euo pipefail

# Builds self-contained macOS release artifacts in target/release/bundle/:
#   - <tag>-macos-<arch>.dmg     (drag-to-Applications disk image with Jinr.ai.app + /Applications link)
#   - <tag>-macos-<arch>.tar.gz  (portable precompiled binary + skills + LICENSE + README)
#
# Usage:
#   ./packaging/macos/bundle-macos.sh [--target aarch64-apple-darwin|x86_64-apple-darwin] [--tag jinrai-v1.0.0-2026-12-19] [--bin PATH]

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
PKG_VER="$(awk -F'"' '/^version *=/{print $2; exit}' "$ROOT_DIR/Cargo.toml")"
DATE_STR="${JINRAI_BUILD_DATE:-$(date -u +%Y-%m-%d)}"
RELEASE_TAG="${JINRAI_RELEASE_TAG:-jinrai-v${PKG_VER}-${DATE_STR}}"
RUST_TARGET=""
BIN_SRC=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --target)
      RUST_TARGET="$2"
      shift 2
      ;;
    --tag)
      RELEASE_TAG="$2"
      shift 2
      ;;
    --bin)
      BIN_SRC="$2"
      shift 2
      ;;
    *)
      echo "Unknown argument: $1" >&2
      exit 1
      ;;
  esac
done

if [[ -z "$RUST_TARGET" ]]; then
  case "$(uname -m)" in
    arm64|aarch64) RUST_TARGET="aarch64-apple-darwin" ;;
    x86_64) RUST_TARGET="x86_64-apple-darwin" ;;
    *) RUST_TARGET="$(uname -m)-apple-darwin" ;;
  esac
fi

case "$RUST_TARGET" in
  aarch64-apple-darwin) ARCH_LABEL="arm64" ;;
  x86_64-apple-darwin) ARCH_LABEL="x86_64" ;;
  *) ARCH_LABEL="$RUST_TARGET" ;;
esac

if [[ -z "$BIN_SRC" ]]; then
  echo "Building macOS release binary for ${RUST_TARGET} (${RELEASE_TAG})..."
  JINRAI_RELEASE_TAG="$RELEASE_TAG" cargo build --release --locked \
    --target "$RUST_TARGET" \
    -p jinrai-app --bin jinrai \
    --manifest-path "$ROOT_DIR/Cargo.toml"
  BIN_SRC="${CARGO_TARGET_DIR:-$ROOT_DIR/target}/${RUST_TARGET}/release/jinrai"
fi

OUT_DIR="$ROOT_DIR/target/release/bundle"
mkdir -p "$OUT_DIR"
APP_DIR="$OUT_DIR/Jinr.ai.app"

rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources/skills" "$APP_DIR/Contents/Resources/comfy-workflows"
cp "$BIN_SRC" "$APP_DIR/Contents/MacOS/jinrai"
chmod 755 "$APP_DIR/Contents/MacOS/jinrai"
cp "$ROOT_DIR/packaging/macos/Info.plist" "$APP_DIR/Contents/Info.plist"
cp "$ROOT_DIR/assets/jinrai.png" "$APP_DIR/Contents/Resources/jinrai.png"
cp -R "$ROOT_DIR/skills/." "$APP_DIR/Contents/Resources/skills/"
cp -R "$ROOT_DIR/comfy-workflows/." "$APP_DIR/Contents/Resources/comfy-workflows/"

# Stamp bundle version dynamically from Cargo.toml (CFBundleVersion must remain numeric dot-separated per Apple spec)
if command -v /usr/libexec/PlistBuddy >/dev/null 2>&1; then
  /usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString ${PKG_VER}" "$APP_DIR/Contents/Info.plist" || true
  /usr/libexec/PlistBuddy -c "Set :CFBundleVersion ${PKG_VER}" "$APP_DIR/Contents/Info.plist" || true
fi

# Build a native Retina .icns app icon on macOS using built-in sips + iconutil
if command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
  ICONSET_TMP="$(mktemp -d)"
  ICONSET_DIR="$ICONSET_TMP/jinrai.iconset"
  mkdir -p "$ICONSET_DIR"
  for sz in 16 32 128 256 512; do
    sips -z "$sz" "$sz" "$ROOT_DIR/assets/jinrai.png" --out "$ICONSET_DIR/icon_${sz}x${sz}.png" >/dev/null
    sz2=$((sz * 2))
    sips -z "$sz2" "$sz2" "$ROOT_DIR/assets/jinrai.png" --out "$ICONSET_DIR/icon_${sz}x${sz}@2x.png" >/dev/null
  done
  iconutil -c icns "$ICONSET_DIR" -o "$APP_DIR/Contents/Resources/jinrai.icns"
  rm -rf "$ICONSET_TMP"
fi

# Ad-hoc sign so Apple Silicon Gatekeeper runs smoothly once unquarantined
if command -v codesign >/dev/null 2>&1; then
  codesign --force --deep --sign - "$APP_DIR" >/dev/null 2>&1 || true
fi

# 1. Create drag-to-Applications .dmg
if command -v hdiutil >/dev/null 2>&1; then
  DMG_STAGE="$(mktemp -d)"
  cp -R "$APP_DIR" "$DMG_STAGE/Jinr.ai.app"
  ln -s /Applications "$DMG_STAGE/Applications"
  DMG_OUT="$OUT_DIR/${RELEASE_TAG}-macos-${ARCH_LABEL}.dmg"
  rm -f "$DMG_OUT"
  hdiutil create -volname "Jinr.ai ${PKG_VER}" -srcfolder "$DMG_STAGE" -ov -format UDZO "$DMG_OUT"
  rm -rf "$DMG_STAGE"
  echo "Created $DMG_OUT"
else
  echo "Created $APP_DIR"
fi

# 2. Create portable .tar.gz archive
TAR_STAGE="$(mktemp -d)"
mkdir -p "$TAR_STAGE/jinrai"
cp "$BIN_SRC" "$TAR_STAGE/jinrai/jinrai"
chmod 755 "$TAR_STAGE/jinrai/jinrai"
cp -R "$ROOT_DIR/skills" "$TAR_STAGE/jinrai/skills"
cp -R "$ROOT_DIR/comfy-workflows" "$TAR_STAGE/jinrai/comfy-workflows"
cp "$ROOT_DIR/LICENSE" "$TAR_STAGE/jinrai/LICENSE"
cp "$ROOT_DIR/README.md" "$TAR_STAGE/jinrai/README.md"
cp "$ROOT_DIR/CHANGELOG.md" "$TAR_STAGE/jinrai/CHANGELOG.md"
printf '%s\n' "$RELEASE_TAG" > "$TAR_STAGE/jinrai/VERSION"
TAR_OUT="$OUT_DIR/${RELEASE_TAG}-macos-${ARCH_LABEL}.tar.gz"
tar -czf "$TAR_OUT" -C "$TAR_STAGE" jinrai
rm -rf "$TAR_STAGE"
echo "Created $TAR_OUT"
