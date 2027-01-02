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

# Auto-prune stale Cargo caches so `target/` never grows unbounded across version bumps,
# toolchain updates, or Cargo.lock changes while keeping active debug/test/release caches warm.
python3 - "$ROOT_DIR/target" <<'PY'
import os, pathlib, shutil, sys, time

target = pathlib.Path(sys.argv[1])
if not target.is_dir():
    raise SystemExit(0)

KEEP_JINRAI = 2
STALE_DEP_AGE_SECS = 7 * 86400
STALE_INC_AGE_SECS = 2 * 86400
MAX_TARGET_BYTES = 12 * (1024 ** 3)
now = time.time()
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

def remove_path(stale: pathlib.Path):
    global removed, freed_bytes
    freed_bytes += dir_size(stale)
    try:
        if stale.is_dir() and not stale.is_symlink():
            shutil.rmtree(stale)
        else:
            stale.unlink(missing_ok=True)
        removed += 1
    except OSError:
        pass

def prune_entries(entries, keep=KEEP_JINRAI):
    if len(entries) <= keep:
        return
    entries.sort(key=lambda p: p.stat().st_mtime if p.exists() else 0, reverse=True)
    for stale in entries[keep:]:
        remove_path(stale)

for prof in ("debug", "release"):
    prof_dir = target / prof
    if not prof_dir.is_dir():
        continue
    build_dir = prof_dir / "build"
    if build_dir.is_dir():
        # 1. Cargo 1.9x/1.100+ per-crate hashed dirs: target/<prof>/build/<crate>/<hash>
        for crate_dir in build_dir.iterdir():
            if not crate_dir.is_dir():
                continue
            hashes = [p for p in crate_dir.iterdir() if p.is_dir()]
            if crate_dir.name in ("jinrai-app", "jinrai-core"):
                prune_entries(hashes, KEEP_JINRAI)
            elif len(hashes) > 2:
                # Keep all active feature/unit hashes from recent builds, but sweep obsolete
                # third-party hashes >7 days older than the crate's newest hash.
                mtimes = [(p, p.stat().st_mtime if p.exists() else 0) for p in hashes]
                newest = max(mt for _, mt in mtimes)
                for p, mt in mtimes:
                    if newest - mt > STALE_DEP_AGE_SECS:
                        remove_path(p)
        # 2. Classic Cargo build-script dirs: target/<prof>/build/jinrai-{app,core}-<hash>
        for prefix in ("jinrai-app-", "jinrai-core-"):
            prune_entries(
                [p for p in build_dir.iterdir() if p.is_dir() and p.name.startswith(prefix)],
                KEEP_JINRAI,
            )
    # 3. Incremental compilation caches (all prefixes, incl. build_script_build-*)
    inc_dir = prof_dir / "incremental"
    if inc_dir.is_dir():
        groups = {}
        for p in inc_dir.iterdir():
            if not p.is_dir():
                continue
            if now - p.stat().st_mtime > STALE_INC_AGE_SECS:
                remove_path(p)
                continue
            prefix = p.name.rsplit("-", 1)[0]
            groups.setdefault(prefix, []).append(p)
        for prefix, items in groups.items():
            keep = 1 if prefix == "build_script_build" else KEEP_JINRAI
            prune_entries(items, keep)

# 4. Hard ceiling guard: if target/ still exceeds 12 GiB, drop debug/incremental caches first.
total_after = dir_size(target)
if total_after > MAX_TARGET_BYTES:
    dbg_inc = target / "debug" / "incremental"
    if dbg_inc.is_dir():
        remove_path(dbg_inc)
        total_after = dir_size(target)

if removed > 0:
    gib = freed_bytes / (1024 ** 3)
    if gib >= 0.1:
        print(f"==> Pruned {removed} stale build caches (freed {gib:.2f} GiB; target/ now {total_after / (1024 ** 3):.2f} GiB)")
    else:
        print(f"==> Pruned {removed} stale build caches (freed {freed_bytes / (1024 ** 2):.1f} MiB; target/ now {total_after / (1024 ** 3):.2f} GiB)")
PY
