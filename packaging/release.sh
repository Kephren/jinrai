#!/usr/bin/env bash
set -euo pipefail

# Increments and syncs Jinr.ai version across Cargo.toml, Cargo.lock, Info.plist,
# jinrai.wxs, and PKGBUILD, stamping today's date (`jinrai-v<X.Y.Z>-<YYYY-MM-DD>`).
#
# Usage:
#   ./packaging/release.sh [build|patch|phase|minor|major|X.Y.Z] [--date YYYY-MM-DD] [--commit] [--tag]
#
# Examples (jinrai-v0.<phase>.<build>-<YYYY-MM-DD>):
#   ./packaging/release.sh                          # Auto-increment build: 0.15.0 -> 0.15.1
#   ./packaging/release.sh build --commit --tag     # Increment build, commit bump & create dated tag
#   ./packaging/release.sh phase --commit --tag     # Bump phase (minor): 0.15.4 -> 0.16.0
#   ./packaging/release.sh 0.16.0 --commit --tag    # Set explicit SemVer

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CURRENT_VER="$(awk -F'"' '/^version *=/{print $2; exit}' "$ROOT_DIR/Cargo.toml")"

MODE="build"
if [[ $# -gt 0 && "$1" != --* ]]; then
  MODE="$1"
  shift
fi

DATE_STR="$(date +%Y-%m-%d)"
DO_COMMIT=0
CREATE_TAG=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --date)
      DATE_STR="$2"
      shift 2
      ;;
    --commit)
      DO_COMMIT=1
      shift
      ;;
    --tag)
      CREATE_TAG=1
      shift
      ;;
    -h|--help)
      sed -n '3,14p' "$0"
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

IFS='.' read -r CUR_MAJ CUR_MIN CUR_PAT <<< "$CURRENT_VER"
case "$MODE" in
  build|patch)
    VERSION="${CUR_MAJ}.${CUR_MIN}.$((CUR_PAT + 1))"
    ;;
  phase|minor)
    VERSION="${CUR_MAJ}.$((CUR_MIN + 1)).0"
    ;;
  major)
    VERSION="$((CUR_MAJ + 1)).0.0"
    ;;
  same|none)
    VERSION="$CURRENT_VER"
    ;;
  *)
    VERSION="${MODE#v}"
    ;;
esac

if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "Error: version must be build|patch|minor|major|same or X.Y.Z (got: $MODE -> $VERSION)" >&2
  exit 1
fi
if [[ ! "$DATE_STR" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]]; then
  echo "Error: date must be YYYY-MM-DD (got: $DATE_STR)" >&2
  exit 1
fi

RELEASE_TAG="jinrai-v${VERSION}-${DATE_STR}"

python3 - "$ROOT_DIR" "$VERSION" <<'PY'
import pathlib, re, sys

root = pathlib.Path(sys.argv[1])
ver = sys.argv[2]

def sub_once(path: pathlib.Path, pattern: str, repl: str):
    txt = path.read_text()
    new_txt, n = re.subn(pattern, repl, txt, count=1, flags=re.MULTILINE)
    if n == 0:
        raise SystemExit(f"Pattern not found in {path}")
    path.write_text(new_txt)

sub_once(root / "Cargo.toml", r'^version = "[^"]+"', f'version = "{ver}"')
sub_once(
    root / "packaging/macos/Info.plist",
    r'(<key>CFBundleShortVersionString</key>\s*<string>)[^<]+(</string>)',
    rf'\g<1>{ver}\g<2>',
)
sub_once(
    root / "packaging/macos/Info.plist",
    r'(<key>CFBundleVersion</key>\s*<string>)[^<]+(</string>)',
    rf'\g<1>{ver}\g<2>',
)
sub_once(
    root / "packaging/windows/jinrai.wxs",
    r'<\?define Version = "[^"]+"\?>',
    f'<?define Version = "{ver}"?>',
)
sub_once(root / "packaging/arch/PKGBUILD", r'^pkgver=.*$', f'pkgver={ver}')
PY

# Refresh Cargo.lock cleanly so `--locked` CI builds succeed
cargo metadata --format-version 1 --manifest-path "$ROOT_DIR/Cargo.toml" >/dev/null

echo "Version: ${CURRENT_VER} -> ${VERSION} (release tag: ${RELEASE_TAG})"

if [[ "$DO_COMMIT" -eq 1 ]]; then
  git -C "$ROOT_DIR" add Cargo.toml Cargo.lock packaging/macos/Info.plist packaging/windows/jinrai.wxs packaging/arch/PKGBUILD
  if ! git -C "$ROOT_DIR" diff --cached --quiet; then
    git -C "$ROOT_DIR" commit -m "Release ${RELEASE_TAG}"
  fi
fi

if [[ "$CREATE_TAG" -eq 1 ]]; then
  git -C "$ROOT_DIR" tag -a "$RELEASE_TAG" -m "Release ${RELEASE_TAG}"
  echo "Created annotated git tag: ${RELEASE_TAG}"
  echo "Push to publish GitHub Release: git push kephren main ${RELEASE_TAG}"
fi
