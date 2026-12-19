#!/usr/bin/env bash
set -euo pipefail

# Bumps Jinr.ai version across Cargo.toml, Cargo.lock, Info.plist, jinrai.wxs, and PKGBUILD,
# then prints (or creates with --tag) the dated release tag `jinrai-v<X.Y.Z>-<YYYY-MM-DD>`.
#
# Usage:
#   ./packaging/release.sh 1.0.0 [--date 2026-12-19] [--tag]

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="${1:-}"
if [[ -z "$VERSION" ]]; then
  echo "Usage: $0 <X.Y.Z> [--date YYYY-MM-DD] [--tag]" >&2
  exit 1
fi
shift

DATE_STR="$(date +%Y-%m-%d)"
CREATE_TAG=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --date)
      DATE_STR="$2"
      shift 2
      ;;
    --tag)
      CREATE_TAG=1
      shift
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

VERSION="${VERSION#v}"
if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "Error: version must be numeric SemVer X.Y.Z (got: $VERSION)" >&2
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

echo "Updated workspace manifests to ${VERSION} (release tag: ${RELEASE_TAG})"
if [[ "$CREATE_TAG" -eq 1 ]]; then
  git -C "$ROOT_DIR" tag -a "$RELEASE_TAG" -m "Release ${RELEASE_TAG}"
  echo "Created annotated git tag: ${RELEASE_TAG}"
  echo "Push to trigger GitHub Releases: git push kephren main ${RELEASE_TAG}"
else
  echo "Next: commit version changes, then tag & push:"
  echo "  git tag -a ${RELEASE_TAG} -m 'Release ${RELEASE_TAG}' && git push kephren main ${RELEASE_TAG}"
fi
