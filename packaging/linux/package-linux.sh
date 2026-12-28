#!/usr/bin/env bash
set -euo pipefail

# Builds self-contained Linux release artifacts in target/release/bundle/:
#   - <tag>-linux-<arch>.tar.gz       (portable precompiled binary + skills + icons + install.sh/uninstall.sh)
#   - <tag>-linux-<arch>.run          (1-file self-extracting installer with --prefix and --uninstall)
#   - <tag>-linux-<arch>.deb          (Debian/Ubuntu native package, when dpkg-deb is available)
#   - <tag>-linux-<arch>.pkg.tar.zst  (Arch Linux / Omarchy native pacman package, when zstd is available)

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
PKG_VER="$(awk -F'"' '/^version *=/{print $2; exit}' "$ROOT_DIR/Cargo.toml")"
DATE_STR="${JINRAI_BUILD_DATE:-$(date -u +%Y-%m-%d)}"
RELEASE_TAG="${1:-${JINRAI_RELEASE_TAG:-jinrai-v${PKG_VER}-${DATE_STR}}}"
BIN_SRC="${2:-$ROOT_DIR/target/release/jinrai}"
ARCH="${3:-$(uname -m)}"

case "$ARCH" in
  x86_64|amd64) ARCH_LABEL="x86_64"; DEB_ARCH="amd64" ;;
  aarch64|arm64) ARCH_LABEL="arm64"; DEB_ARCH="arm64" ;;
  *) ARCH_LABEL="$ARCH"; DEB_ARCH="$ARCH" ;;
esac

if [[ ! -x "$BIN_SRC" ]]; then
  echo "Building release binary for ${RELEASE_TAG}..."
  JINRAI_RELEASE_TAG="$RELEASE_TAG" cargo build --release --locked -p jinrai-app --bin jinrai --manifest-path "$ROOT_DIR/Cargo.toml"
  BIN_SRC="$ROOT_DIR/target/release/jinrai"
fi

OUT_DIR="$ROOT_DIR/target/release/bundle"
STAGE_ROOT="$(mktemp -d)"
trap 'rm -rf "$STAGE_ROOT"' EXIT
mkdir -p "$OUT_DIR"

# 1. Stage portable tarball payload (with self-contained install.sh & uninstall.sh)
PAYLOAD_DIR="$STAGE_ROOT/jinrai"
mkdir -p "$PAYLOAD_DIR/assets" "$PAYLOAD_DIR/packaging/linux"
cp "$BIN_SRC" "$PAYLOAD_DIR/jinrai"
chmod 755 "$PAYLOAD_DIR/jinrai"
cp -R "$ROOT_DIR/skills" "$PAYLOAD_DIR/skills"
cp -R "$ROOT_DIR/comfy-workflows" "$PAYLOAD_DIR/comfy-workflows"
cp "$ROOT_DIR/assets/jinrai-64.png" "$PAYLOAD_DIR/assets/jinrai-64.png"
cp "$ROOT_DIR/assets/jinrai-256.png" "$PAYLOAD_DIR/assets/jinrai-256.png"
cp "$ROOT_DIR/assets/jinrai.png" "$PAYLOAD_DIR/assets/jinrai.png"
cp "$ROOT_DIR/packaging/linux/jinrai.desktop" "$PAYLOAD_DIR/packaging/linux/jinrai.desktop"
cp "$ROOT_DIR/LICENSE" "$PAYLOAD_DIR/LICENSE"
cp "$ROOT_DIR/README.md" "$PAYLOAD_DIR/README.md"
cp "$ROOT_DIR/CHANGELOG.md" "$PAYLOAD_DIR/CHANGELOG.md"
printf '%s\n' "$RELEASE_TAG" > "$PAYLOAD_DIR/VERSION"

cat > "$PAYLOAD_DIR/install.sh" <<'INSTALL_EOF'
#!/usr/bin/env bash
set -euo pipefail

SRC_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${HOME}/.local"
UNINSTALL=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --prefix)
      PREFIX="$2"
      shift 2
      ;;
    --system)
      PREFIX="/usr/local"
      shift
      ;;
    --uninstall)
      UNINSTALL=1
      shift
      ;;
    -h|--help)
      echo "Usage: $0 [--prefix DIR] [--system] [--uninstall]"
      echo "  Default installs to ~/.local (bin, desktop entry, icons, bundled skills & sample workflows)."
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

BIN_DIR="$PREFIX/bin"
SHARE_DIR="$PREFIX/share"

if [[ "$UNINSTALL" -eq 1 ]]; then
  rm -f "$BIN_DIR/jinrai" \
        "$SHARE_DIR/applications/jinrai.desktop" \
        "$SHARE_DIR/icons/hicolor/256x256/apps/jinrai.png" \
        "$SHARE_DIR/icons/hicolor/64x64/apps/jinrai.png"
  rm -rf "$SHARE_DIR/jinrai/skills" "$SHARE_DIR/jinrai/comfy-workflows"
  echo "Uninstalled Jinr.ai from $PREFIX"
  exit 0
fi

mkdir -p "$BIN_DIR" \
         "$SHARE_DIR/applications" \
         "$SHARE_DIR/icons/hicolor/256x256/apps" \
         "$SHARE_DIR/icons/hicolor/64x64/apps" \
         "$SHARE_DIR/jinrai"

install -m 755 "$SRC_DIR/jinrai" "$BIN_DIR/jinrai"
install -m 644 "$SRC_DIR/packaging/linux/jinrai.desktop" "$SHARE_DIR/applications/jinrai.desktop"
install -m 644 "$SRC_DIR/assets/jinrai-256.png" "$SHARE_DIR/icons/hicolor/256x256/apps/jinrai.png"
install -m 644 "$SRC_DIR/assets/jinrai-64.png" "$SHARE_DIR/icons/hicolor/64x64/apps/jinrai.png"
rm -rf "$SHARE_DIR/jinrai/skills" "$SHARE_DIR/jinrai/comfy-workflows"
cp -R "$SRC_DIR/skills" "$SHARE_DIR/jinrai/skills"
cp -R "$SRC_DIR/comfy-workflows" "$SHARE_DIR/jinrai/comfy-workflows"

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$SHARE_DIR/icons/hicolor" >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$SHARE_DIR/applications" >/dev/null 2>&1 || true
fi

VER="$(cat "$SRC_DIR/VERSION" 2>/dev/null || echo 'jinrai')"
echo "Installed $VER -> $BIN_DIR/jinrai"
if ! command -v jinrai >/dev/null 2>&1; then
  echo "Tip: ensure $BIN_DIR is on your PATH (e.g. export PATH=\"$BIN_DIR:\$PATH\")."
fi
INSTALL_EOF
chmod 755 "$PAYLOAD_DIR/install.sh"

cat > "$PAYLOAD_DIR/uninstall.sh" <<'UNINSTALL_EOF'
#!/usr/bin/env bash
set -euo pipefail
exec "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/install.sh" --uninstall "$@"
UNINSTALL_EOF
chmod 755 "$PAYLOAD_DIR/uninstall.sh"

TAR_OUT="$OUT_DIR/${RELEASE_TAG}-linux-${ARCH_LABEL}.tar.gz"
tar -czf "$TAR_OUT" -C "$STAGE_ROOT" jinrai
echo "Created $TAR_OUT"

# 2. Build 1-file self-extracting `.run` installer
RUN_OUT="$OUT_DIR/${RELEASE_TAG}-linux-${ARCH_LABEL}.run"
cat > "$RUN_OUT" <<RUN_HEADER_EOF
#!/usr/bin/env bash
set -euo pipefail
# Self-contained Jinr.ai Linux installer (${RELEASE_TAG})
# Usage: ./$(basename "$RUN_OUT") [--prefix DIR] [--system] [--uninstall]
TMP_DIR="\$(mktemp -d)"
trap 'rm -rf "\$TMP_DIR"' EXIT
ARCHIVE_LINE="\$(awk '/^__JINRAI_ARCHIVE_BELOW__\$/ {print NR + 1; exit 0;}' "\$0")"
tail -n +"\$ARCHIVE_LINE" "\$0" | tar -xzf - -C "\$TMP_DIR"
exec "\$TMP_DIR/jinrai/install.sh" "\$@"
exit 0
__JINRAI_ARCHIVE_BELOW__
RUN_HEADER_EOF
cat "$TAR_OUT" >> "$RUN_OUT"
chmod 755 "$RUN_OUT"
echo "Created $RUN_OUT"

# 3. Build native `.deb` package (Debian/Ubuntu) if `dpkg-deb` is available
if command -v dpkg-deb >/dev/null 2>&1; then
  DEB_ROOT="$STAGE_ROOT/deb"
  mkdir -p "$DEB_ROOT/DEBIAN" \
           "$DEB_ROOT/usr/bin" \
           "$DEB_ROOT/usr/share/applications" \
           "$DEB_ROOT/usr/share/icons/hicolor/256x256/apps" \
           "$DEB_ROOT/usr/share/icons/hicolor/64x64/apps" \
           "$DEB_ROOT/usr/share/jinrai" \
           "$DEB_ROOT/usr/share/doc/jinrai"
  install -m 755 "$BIN_SRC" "$DEB_ROOT/usr/bin/jinrai"
  install -m 644 "$ROOT_DIR/packaging/linux/jinrai.desktop" "$DEB_ROOT/usr/share/applications/jinrai.desktop"
  install -m 644 "$ROOT_DIR/assets/jinrai-256.png" "$DEB_ROOT/usr/share/icons/hicolor/256x256/apps/jinrai.png"
  install -m 644 "$ROOT_DIR/assets/jinrai-64.png" "$DEB_ROOT/usr/share/icons/hicolor/64x64/apps/jinrai.png"
  cp -R "$ROOT_DIR/skills" "$DEB_ROOT/usr/share/jinrai/skills"
  cp -R "$ROOT_DIR/comfy-workflows" "$DEB_ROOT/usr/share/jinrai/comfy-workflows"
  install -m 644 "$ROOT_DIR/LICENSE" "$DEB_ROOT/usr/share/doc/jinrai/copyright"

  INSTALLED_KB="$(du -sk "$DEB_ROOT/usr" | awk '{print $1}')"
  cat > "$DEB_ROOT/DEBIAN/control" <<CTRL_EOF
Package: jinrai
Version: ${PKG_VER}
Section: utils
Priority: optional
Architecture: ${DEB_ARCH}
Installed-Size: ${INSTALLED_KB}
Maintainer: Kephren Newton <kephren@jinr.ai>
Homepage: https://jinr.ai
Depends: libc6, libfontconfig1, libxkbcommon0, libwayland-client0, libvulkan1, libssl3 | libssl1.1
Recommends: xdg-desktop-portal, poppler-utils
Description: Jinr.ai — Local-first native Rust + GPUI AI workstation
 High-speed native desktop workstation for local Ollama LLMs, structured
 document workspaces (Markdown, CSV, Excel, JSON, YAML, TOML, XML, PDF,
 HTML, PPTX/ODP), and LAN ComfyUI rendering.
 Release: ${RELEASE_TAG}
CTRL_EOF

  DEB_OUT="$OUT_DIR/${RELEASE_TAG}-linux-${ARCH_LABEL}.deb"
  dpkg-deb --root-owner-group --build "$DEB_ROOT" "$DEB_OUT" >/dev/null
  echo "Created $DEB_OUT"
fi

# 4. Build native Arch Linux / Omarchy `.pkg.tar.zst` package (`sudo pacman -U ...`)
if command -v zstd >/dev/null 2>&1; then
  ARCH_PKG_ROOT="$STAGE_ROOT/archpkg"
  mkdir -p "$ARCH_PKG_ROOT/usr/bin" \
           "$ARCH_PKG_ROOT/usr/share/applications" \
           "$ARCH_PKG_ROOT/usr/share/icons/hicolor/256x256/apps" \
           "$ARCH_PKG_ROOT/usr/share/icons/hicolor/64x64/apps" \
           "$ARCH_PKG_ROOT/usr/share/jinrai" \
           "$ARCH_PKG_ROOT/usr/share/licenses/jinrai"
  install -m 755 "$BIN_SRC" "$ARCH_PKG_ROOT/usr/bin/jinrai"
  install -m 644 "$ROOT_DIR/packaging/linux/jinrai.desktop" "$ARCH_PKG_ROOT/usr/share/applications/jinrai.desktop"
  install -m 644 "$ROOT_DIR/assets/jinrai-256.png" "$ARCH_PKG_ROOT/usr/share/icons/hicolor/256x256/apps/jinrai.png"
  install -m 644 "$ROOT_DIR/assets/jinrai-64.png" "$ARCH_PKG_ROOT/usr/share/icons/hicolor/64x64/apps/jinrai.png"
  cp -R "$ROOT_DIR/skills" "$ARCH_PKG_ROOT/usr/share/jinrai/skills"
  cp -R "$ROOT_DIR/comfy-workflows" "$ARCH_PKG_ROOT/usr/share/jinrai/comfy-workflows"
  install -m 644 "$ROOT_DIR/LICENSE" "$ARCH_PKG_ROOT/usr/share/licenses/jinrai/LICENSE"

  PKG_BYTES="$(du -sb "$ARCH_PKG_ROOT/usr" | awk '{print $1}')"
  BUILD_EPOCH="$(date -u +%s)"
  case "$ARCH_LABEL" in
    arm64) PACMAN_ARCH="aarch64" ;;
    *) PACMAN_ARCH="$ARCH_LABEL" ;;
  esac

  cat > "$ARCH_PKG_ROOT/.PKGINFO" <<PKGINFO_EOF
pkgname = jinrai
pkgbase = jinrai
pkgver = ${PKG_VER}-1
pkgdesc = Jinr.ai — Local-first native Rust + GPUI AI workstation (${RELEASE_TAG})
url = https://jinr.ai
builddate = ${BUILD_EPOCH}
packager = Kephren Newton <kephren@jinr.ai>
size = ${PKG_BYTES}
arch = ${PACMAN_ARCH}
license = MIT
depend = wayland
depend = libxkbcommon
depend = libxkbcommon-x11
depend = libxcb
depend = vulkan-icd-loader
depend = fontconfig
optdepend = ollama: local LLM inference backend
optdepend = poppler: rasterized PDF page-image previews
optdepend = hunspell-en_us: live spellchecking dictionary
optdepend = xdg-desktop-portal: native folder picker for Workspaces
PKGINFO_EOF

  PKG_OUT="$OUT_DIR/${RELEASE_TAG}-linux-${ARCH_LABEL}.pkg.tar.zst"
  if command -v bsdtar >/dev/null 2>&1; then
    (
      cd "$ARCH_PKG_ROOT"
      LC_ALL=C bsdtar -czf .MTREE --format=mtree \
        --options='!all,use-set,type,uid,gid,mode,time,size,md5,sha256,link' \
        .PKGINFO usr
      LC_ALL=C bsdtar --uid 0 --gid 0 --uname root --gname root -cf - .PKGINFO .MTREE usr \
        | zstd -T0 -19 -q -o "$PKG_OUT"
    )
  else
    tar --owner=0 --group=0 -C "$ARCH_PKG_ROOT" -cf - .PKGINFO usr | zstd -T0 -19 -q -o "$PKG_OUT"
  fi
  echo "Created $PKG_OUT"
fi
