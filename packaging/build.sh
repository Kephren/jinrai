#!/usr/bin/env bash
set -euo pipefail

# Standard Jinr.ai release build wrapper.
#
# Automatically increments `<build>` in Cargo.toml (the single source of truth),
# syncs Cargo.lock, packaging/arch/PKGBUILD, packaging/macos/Info.plist, and
# packaging/windows/jinrai.wxs BEFORE invoking `cargo build --release`.
#
# Usage:
#   ./packaging/build.sh                  # Auto-bump <build> + sync manifests + cargo build --release
#   ./packaging/build.sh --install        # Same + install locally on Linux (~/.local/bin/jinrai)
#   ./packaging/build.sh --minor          # Increment <minor> (new phase) + <build> + sync manifests
#   ./packaging/build.sh --no-bump        # Sync manifests & build current Cargo.toml version as-is
#   ./packaging/build.sh --bump-only      # Bump & sync all 4 manifests + Cargo.lock only
#   ./packaging/build.sh -- <cargo args>  # Forward extra arguments to `cargo build --release`

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BUMP=1
BUMP_MINOR=0
INSTALL=0
BUILD=1
EXTRA_ARGS=()

while [[ $# -gt 0 ]]; do
  case "$1" in
    --no-bump)
      BUMP=0
      shift
      ;;
    --minor)
      BUMP_MINOR=1
      shift
      ;;
    --install)
      INSTALL=1
      shift
      ;;
    --bump-only)
      BUILD=0
      shift
      ;;
    -h|--help)
      sed -n '3,17p' "${BASH_SOURCE[0]}"
      exit 0
      ;;
    --)
      shift
      EXTRA_ARGS+=("$@")
      break
      ;;
    *)
      EXTRA_ARGS+=("$1")
      shift
      ;;
  esac
done

CURRENT_VER="$(awk -F'"' '/^version *=/{print $2; exit}' "$ROOT_DIR/Cargo.toml")"
IFS='.' read -r CUR_MAJ CUR_MIN CUR_PAT <<< "$CURRENT_VER"
if [[ "$BUMP_MINOR" -eq 1 ]]; then
  NEXT_MIN=$((CUR_MIN + 1))
else
  NEXT_MIN="$CUR_MIN"
fi
if [[ "$BUMP" -eq 1 ]]; then
  NEXT_BUILD=$((CUR_PAT + 1))
else
  NEXT_BUILD="$CUR_PAT"
fi
VERSION="${CUR_MAJ}.${NEXT_MIN}.${NEXT_BUILD}"

python3 - "$ROOT_DIR" "$VERSION" <<'PY'
import pathlib, re, sys

root = pathlib.Path(sys.argv[1])
ver = sys.argv[2]

def sub_once(path: pathlib.Path, pattern: str, repl: str):
    txt = path.read_text()
    new_txt, n = re.subn(pattern, repl, txt, count=1, flags=re.MULTILINE)
    if n == 0:
        raise SystemExit(f"Pattern not found in {path}")
    if new_txt != txt:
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

# Keep Cargo.lock synced so `--locked` CI builds always stay valid
cargo metadata --format-version 1 --manifest-path "$ROOT_DIR/Cargo.toml" >/dev/null

if [[ "$BUMP" -eq 1 ]]; then
  echo "==> Bumped version: ${CURRENT_VER} -> ${VERSION} (Cargo.toml, Cargo.lock, PKGBUILD, Info.plist, jinrai.wxs)"
else
  echo "==> Synced version: ${VERSION} (no bump)"
fi

if [[ "$BUILD" -eq 1 ]]; then
  cargo build --release -p jinrai-app --bin jinrai --manifest-path "$ROOT_DIR/Cargo.toml" "${EXTRA_ARGS[@]}"
  if [[ "$INSTALL" -eq 1 && "$(uname -s)" == "Linux" ]]; then
    "$ROOT_DIR/packaging/linux/install-local.sh" "$ROOT_DIR/target/release/jinrai"
  fi
fi

# Auto-prune stale version-hashed `jinrai-*` caches (Cargo never GCs old crate version hashes,
# which otherwise accumulate 1-2 GB per build bump). Keeps the 2 newest hashes per bucket and
# never touches third-party dependency caches so incremental rebuilds remain warm.
python3 - "$ROOT_DIR/target" <<'PY'
import os, pathlib, shutil, sys

target = pathlib.Path(sys.argv[1])
if not target.is_dir():
    raise SystemExit(0)

KEEP = 2
removed = 0
freed_bytes = 0

def dir_size(p: pathlib.Path) -> int:
    total = 0
    try:
        if p.is_file() or p.is_symlink():
            return p.lstat().st_size
        for root, _, files in os.walk(p):
            for f in files:
                try:
                    total += os.lstat(os.path.join(root, f)).st_size
                except OSError:
                    pass
    except OSError:
        pass
    return total

def prune_entries(entries):
    global removed, freed_bytes
    if len(entries) <= KEEP:
        return
    entries.sort(key=lambda p: p.stat().st_mtime if p.exists() else 0, reverse=True)
    for stale in entries[KEEP:]:
        freed_bytes += dir_size(stale)
        try:
            if stale.is_dir() and not stale.is_symlink():
                shutil.rmtree(stale)
            else:
                stale.unlink(missing_ok=True)
            removed += 1
        except OSError:
            pass

for prof in ("debug", "release"):
    prof_dir = target / prof
    if not prof_dir.is_dir():
        continue
    # 1. Cargo 1.9x+ per-crate hashed output dirs: target/<prof>/build/jinrai-{app,core}/<hash>
    for crate_name in ("jinrai-app", "jinrai-core"):
        crate_dir = prof_dir / "build" / crate_name
        if crate_dir.is_dir():
            prune_entries([p for p in crate_dir.iterdir() if p.is_dir()])
    # 2. Classic Cargo build-script dirs: target/<prof>/build/jinrai-{app,core}-<hash>
    build_dir = prof_dir / "build"
    if build_dir.is_dir():
        for prefix in ("jinrai-app-", "jinrai-core-"):
            prune_entries([p for p in build_dir.iterdir() if p.is_dir() and p.name.startswith(prefix)])
    # 3. Incremental compilation caches: target/<prof>/incremental/jinrai{,_core,_app}-<hash>
    inc_dir = prof_dir / "incremental"
    if inc_dir.is_dir():
        for prefix in ("jinrai-", "jinrai_core-", "jinrai_app-"):
            prune_entries([p for p in inc_dir.iterdir() if p.is_dir() and p.name.startswith(prefix)])

if removed > 0:
    gib = freed_bytes / (1024 ** 3)
    if gib >= 0.1:
        print(f"==> Pruned {removed} stale jinrai build caches (freed {gib:.2f} GiB)")
    else:
        print(f"==> Pruned {removed} stale jinrai build caches (freed {freed_bytes / (1024 ** 2):.1f} MiB)")
PY
