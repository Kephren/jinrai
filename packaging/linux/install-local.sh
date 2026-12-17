#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BIN_SRC="${1:-$ROOT_DIR/target/release/jinrai}"

if [[ ! -x "$BIN_SRC" ]]; then
  echo "Building release binary..."
  cargo build --release -p jinrai-app --manifest-path "$ROOT_DIR/Cargo.toml"
  BIN_SRC="$ROOT_DIR/target/release/jinrai"
fi

mkdir -p "$HOME/.local/bin" \
         "$HOME/.local/share/applications" \
         "$HOME/.local/share/icons/hicolor/scalable/apps" \
         "$HOME/.local/share/jinrai"

ln -sfn "$BIN_SRC" "$HOME/.local/bin/jinrai"
install -m 644 "$ROOT_DIR/packaging/linux/jinrai.desktop" "$HOME/.local/share/applications/jinrai.desktop"
install -m 644 "$ROOT_DIR/assets/jinrai.svg" "$HOME/.local/share/icons/hicolor/scalable/apps/jinrai.svg"
cp -r "$ROOT_DIR/skills" "$HOME/.local/share/jinrai/"

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true
fi

echo "Installed Jinr.ai -> $HOME/.local/bin/jinrai"
