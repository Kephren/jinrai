#!/usr/bin/env bash
set -euo pipefail

# One-command local + GitHub Release trigger for Jinr.ai (`jinrai-v0.<phase>.<build>-<YYYY-MM-DD>`).
#
# By default (zero arguments):
#   1. Auto-detects <phase> from the highest completed `### Phase N ... ✅` in PLAN.md
#      (falls back to Cargo.toml's current minor when PLAN.md is absent).
#   2. Auto-computes monotonic <build> from `git rev-list --count HEAD` (never resets to 0
#      across phases; guaranteed strictly > previous build).
#   3. Auto-stamps today's date (YYYY-MM-DD).
#   4. Syncs Cargo.toml, Cargo.lock, Info.plist, jinrai.wxs, and PKGBUILD.
#   5. Builds & installs locally (~/.local/bin/jinrai) + packages local platform installers.
#   6. Commits the version bump, creates tag `jinrai-v0.<phase>.<build>-<YYYY-MM-DD>`,
#      and pushes to GitHub (`kephren`) so GitHub Actions builds & publishes the exact same
#      release for Linux, macOS (arm64 + x86_64), and Windows (.msi + .zip) + SHA256SUMS.txt.
#
# Usage:
#   ./packaging/release.sh                                      # Auto phase/build/date -> local build + GitHub Release
#   ./packaging/release.sh --watch                              # Same + stream GitHub Actions progress live
#   ./packaging/release.sh --no-push                            # Local build, commit & tag without pushing
#   ./packaging/release.sh [auto|build|phase|minor|major|X.Y.Z] [--date YYYY-MM-DD] [--remote kephren] [--no-build] [--no-commit] [--no-tag] [--no-push]

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CURRENT_VER="$(awk -F'"' '/^version *=/{print $2; exit}' "$ROOT_DIR/Cargo.toml")"

MODE="auto"
if [[ $# -gt 0 && "$1" != --* ]]; then
  MODE="$1"
  shift
fi

DATE_STR="$(date +%Y-%m-%d)"
EXPLICIT_PHASE=""
REMOTE="kephren"
DO_BUILD=1
DO_COMMIT=1
CREATE_TAG=1
DO_PUSH=1
DO_WATCH=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --phase)
      EXPLICIT_PHASE="$2"
      shift 2
      ;;
    --date)
      DATE_STR="$2"
      shift 2
      ;;
    --remote)
      REMOTE="$2"
      shift 2
      ;;
    --no-build)
      DO_BUILD=0
      shift
      ;;
    --no-commit)
      DO_COMMIT=0
      shift
      ;;
    --no-tag)
      CREATE_TAG=0
      shift
      ;;
    --no-push)
      DO_PUSH=0
      shift
      ;;
    --commit)
      DO_COMMIT=1
      shift
      ;;
    --tag)
      CREATE_TAG=1
      shift
      ;;
    --push)
      DO_PUSH=1
      shift
      ;;
    --watch)
      DO_WATCH=1
      shift
      ;;
    -h|--help)
      sed -n '3,22p' "$0"
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

# Auto-detect highest completed Phase number from local PLAN.md (if present)
PLAN_PHASE=""
if [[ -f "$ROOT_DIR/PLAN.md" ]]; then
  PLAN_PHASE="$(python3 - "$ROOT_DIR/PLAN.md" <<'PY'
import pathlib, re, sys
txt = pathlib.Path(sys.argv[1]).read_text(errors="ignore")
nums = [int(m) for m in re.findall(r'^###\s+Phase\s+(\d+)\b[^\n]*✅', txt, re.MULTILINE)]
print(max(nums) if nums else "")
PY
)"
fi

IFS='.' read -r CUR_MAJ CUR_MIN CUR_PAT <<< "$CURRENT_VER"
GIT_COUNT="$(git -C "$ROOT_DIR" rev-list --count HEAD 2>/dev/null || echo 0)"
# If release.sh will create a version-bump commit, add +1 so the tagged commit's count matches exactly.
TARGET_GIT_BUILD="$GIT_COUNT"
if [[ "$DO_COMMIT" -eq 1 ]]; then
  TARGET_GIT_BUILD=$((GIT_COUNT + 1))
fi
NEXT_MONOTONIC_BUILD=$((CUR_PAT + 1))
if [[ "$TARGET_GIT_BUILD" -gt "$NEXT_MONOTONIC_BUILD" ]]; then
  NEXT_MONOTONIC_BUILD="$TARGET_GIT_BUILD"
fi
if [[ "$NEXT_MONOTONIC_BUILD" -lt 1 ]]; then
  NEXT_MONOTONIC_BUILD=1
fi

TARGET_PHASE="$CUR_MIN"
if [[ -n "$EXPLICIT_PHASE" ]]; then
  TARGET_PHASE="$EXPLICIT_PHASE"
elif [[ "$CUR_MAJ" -eq 0 && -n "$PLAN_PHASE" && "$PLAN_PHASE" -gt "$CUR_MIN" ]]; then
  TARGET_PHASE="$PLAN_PHASE"
fi

case "$MODE" in
  auto)
    VERSION="${CUR_MAJ}.${TARGET_PHASE}.${NEXT_MONOTONIC_BUILD}"
    ;;
  build|patch)
    VERSION="${CUR_MAJ}.${CUR_MIN}.${NEXT_MONOTONIC_BUILD}"
    ;;
  phase|minor)
    NEXT_MIN=$((CUR_MIN + 1))
    if [[ -n "$EXPLICIT_PHASE" ]]; then
      NEXT_MIN="$EXPLICIT_PHASE"
    fi
    VERSION="${CUR_MAJ}.${NEXT_MIN}.${NEXT_MONOTONIC_BUILD}"
    ;;
  major)
    VERSION="$((CUR_MAJ + 1)).0.${NEXT_MONOTONIC_BUILD}"
    ;;
  same|none)
    VERSION="$CURRENT_VER"
    ;;
  *)
    VERSION="${MODE#v}"
    ;;
esac

if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "Error: version must be auto|build|phase|minor|major|same or X.Y.Z (got: $MODE -> $VERSION)" >&2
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

echo "==> Release: ${CURRENT_VER} -> ${VERSION} (tag: ${RELEASE_TAG})"

if [[ "$DO_BUILD" -eq 1 ]]; then
  echo "==> Building local release binary (${RELEASE_TAG})..."
  JINRAI_RELEASE_TAG="$RELEASE_TAG" cargo build --release --locked -p jinrai-app --bin jinrai --manifest-path "$ROOT_DIR/Cargo.toml"
  case "$(uname -s)" in
    Linux)
      "$ROOT_DIR/packaging/linux/install-local.sh" "$ROOT_DIR/target/release/jinrai"
      "$ROOT_DIR/packaging/linux/package-linux.sh" "$RELEASE_TAG" "$ROOT_DIR/target/release/jinrai"
      ;;
    Darwin)
      "$ROOT_DIR/packaging/macos/bundle-macos.sh" --tag "$RELEASE_TAG" --bin "$ROOT_DIR/target/release/jinrai"
      ;;
  esac
fi

if [[ "$DO_COMMIT" -eq 1 ]]; then
  git -C "$ROOT_DIR" add Cargo.toml Cargo.lock packaging/macos/Info.plist packaging/windows/jinrai.wxs packaging/arch/PKGBUILD
  if ! git -C "$ROOT_DIR" diff --cached --quiet; then
    git -C "$ROOT_DIR" commit -m "Release ${RELEASE_TAG}"
  fi
fi

if [[ "$CREATE_TAG" -eq 1 ]]; then
  git -C "$ROOT_DIR" tag -f -a "$RELEASE_TAG" -m "Release ${RELEASE_TAG}"
  echo "==> Tagged: ${RELEASE_TAG}"
fi

if [[ "$DO_PUSH" -eq 1 ]]; then
  BRANCH="$(git -C "$ROOT_DIR" rev-parse --abbrev-ref HEAD)"
  echo "==> Pushing ${BRANCH} and ${RELEASE_TAG} to ${REMOTE} (triggers GitHub Releases for Linux, macOS arm64/x86_64 & Windows)..."
  git -C "$ROOT_DIR" push "$REMOTE" "$BRANCH"
  git -C "$ROOT_DIR" push -f "$REMOTE" "refs/tags/${RELEASE_TAG}"
  echo "==> Triggered GitHub Release: https://github.com/Kephren/jinrai/releases/tag/${RELEASE_TAG}"
  echo "==> Watch CI builds:         https://github.com/Kephren/jinrai/actions"
  if [[ "$DO_WATCH" -eq 1 ]] && command -v gh >/dev/null 2>&1; then
    sleep 3
    RUN_ID="$(gh run list -R Kephren/jinrai --branch "$RELEASE_TAG" --limit 1 --json databaseId -q '.[0].databaseId' || true)"
    if [[ -n "$RUN_ID" ]]; then
      gh run watch -R Kephren/jinrai "$RUN_ID" --exit-status
    fi
  fi
fi
