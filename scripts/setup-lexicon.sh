#!/usr/bin/env bash
set -euo pipefail

# Installs Jinrai's local offline English Dictionary + Thesaurus into ~/.local/share/jinrai/lexicon.db
# Usage:
#   ./scripts/setup-lexicon.sh          # Core pack: Open English WordNet + Moby Thesaurus II (~22 MB)
#   ./scripts/setup-lexicon.sh --full   # Full pack: + English Wiktionary (IPA, etymology, register tags, ~75 MB)

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PACK_FLAG="${1:-}"

if command -v jinrai >/dev/null 2>&1; then
  exec jinrai lexicon install ${PACK_FLAG:+"$PACK_FLAG"}
fi

BIN="$ROOT_DIR/target/release/jinrai"
if [ ! -x "$BIN" ]; then
  echo "Building Jinrai release binary first…"
  cargo build --release -p jinrai-app --bin jinrai --manifest-path "$ROOT_DIR/Cargo.toml"
fi

exec "$BIN" lexicon install ${PACK_FLAG:+"$PACK_FLAG"}
