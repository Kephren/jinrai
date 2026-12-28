#!/usr/bin/env bash
set -euo pipefail

# Native Linux packager for Jinr.ai Windows release artifacts (.msi via wixl + portable .zip).
# Used on self-hosted Linux runner (`jupiter`) after `cargo xwin build --release --target x86_64-pc-windows-msvc`.
#
# Usage:
#   ./packaging/windows/package-windows-linux.sh <release_tag> <semver> <path_to_jinrai.exe>

TAG="${1:?Usage: package-windows-linux.sh <release_tag> <semver> <bin_path>}"
VER="${2:?Usage: package-windows-linux.sh <release_tag> <semver> <bin_path>}"
BIN_PATH="${3:?Usage: package-windows-linux.sh <release_tag> <semver> <bin_path>}"

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BIN_ABS="$(realpath "$BIN_PATH")"
OUT_DIR="$ROOT_DIR/target/release/bundle"
mkdir -p "$OUT_DIR"

if [[ ! -f "$BIN_ABS" ]]; then
  echo "ERROR: Windows binary not found at $BIN_ABS" >&2
  exit 1
fi

command -v wixl >/dev/null 2>&1 || { echo "ERROR: wixl not installed (sudo apt install msitools)" >&2; exit 1; }
command -v zip >/dev/null 2>&1 || { echo "ERROR: zip not installed (sudo apt install zip)" >&2; exit 1; }

# 1. Generate WiX v3 XML dynamically (including all bundled skills/) and build .msi via wixl
WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT
WXS_FILE="$WORK_DIR/jinrai-wixl.wxs"

# Deterministic UUIDv5 helper (via python3 stdlib) so every skill component gets a stable MSI GUID.
gen_guid() {
  python3 -c 'import uuid, sys; print(str(uuid.uuid5(uuid.UUID("6F4C9D2A-3B9C-4E31-B7A6-5E4A9D1E8C01"), sys.argv[1])).upper())' "$1"
}

SKILL_DIRS_XML=""
SKILL_REFS_XML=""
dir_idx=0
file_idx=0
while IFS= read -r -d '' sdir; do
  sname="$(basename "$sdir")"
  dir_idx=$((dir_idx + 1))
  did="SkillDir_${dir_idx}"
  SKILL_DIRS_XML="${SKILL_DIRS_XML}          <Directory Id=\"${did}\" Name=\"${sname}\">\n"
  while IFS= read -r -d '' sfile; do
    fname="$(basename "$sfile")"
    file_idx=$((file_idx + 1))
    cid="SkillComp_${file_idx}"
    fid="SkillFile_${file_idx}"
    guid="$(gen_guid "skills/${sname}/${fname}")"
    SKILL_DIRS_XML="${SKILL_DIRS_XML}            <Component Id=\"${cid}\" Guid=\"${guid}\" Win64=\"yes\">\n"
    SKILL_DIRS_XML="${SKILL_DIRS_XML}              <File Id=\"${fid}\" Name=\"${fname}\" Source=\"${sfile}\" KeyPath=\"yes\" />\n"
    SKILL_DIRS_XML="${SKILL_DIRS_XML}            </Component>\n"
    SKILL_REFS_XML="${SKILL_REFS_XML}      <ComponentRef Id=\"${cid}\" />\n"
  done < <(find "$sdir" -maxdepth 1 -type f -print0 | sort -z)
  SKILL_DIRS_XML="${SKILL_DIRS_XML}          </Directory>\n"
done < <(find "$ROOT_DIR/skills" -mindepth 1 -maxdepth 1 -type d -print0 | sort -z)

WF_FILES_XML=""
WF_REFS_XML=""
wf_idx=0
while IFS= read -r -d '' wfile; do
  fname="$(basename "$wfile")"
  wf_idx=$((wf_idx + 1))
  cid="WorkflowComp_${wf_idx}"
  fid="WorkflowFile_${wf_idx}"
  guid="$(gen_guid "comfy-workflows/${fname}")"
  WF_FILES_XML="${WF_FILES_XML}            <Component Id=\"${cid}\" Guid=\"${guid}\" Win64=\"yes\">\n"
  WF_FILES_XML="${WF_FILES_XML}              <File Id=\"${fid}\" Name=\"${fname}\" Source=\"${wfile}\" KeyPath=\"yes\" />\n"
  WF_FILES_XML="${WF_FILES_XML}            </Component>\n"
  WF_REFS_XML="${WF_REFS_XML}      <ComponentRef Id=\"${cid}\" />\n"
done < <(find "$ROOT_DIR/comfy-workflows" -maxdepth 1 -type f -print0 | sort -z)

cat > "$WXS_FILE" <<EOF
<?xml version="1.0" encoding="utf-8"?>
<Wix xmlns="http://schemas.microsoft.com/wix/2006/wi">
  <Product Id="*"
           Name="Jinr.ai"
           Manufacturer="Jinrai"
           Version="${VER}"
           Language="1033"
           UpgradeCode="6F4C9D2A-3B9C-4E31-B7A6-5E4A9D1E8C01">
    <Package InstallerVersion="200"
             Compressed="yes"
             InstallScope="perMachine"
             Platform="x64"
             Description="Jinr.ai — Local-first native Rust + GPUI AI workstation" />
    <MajorUpgrade DowngradeErrorMessage="A newer version of Jinr.ai is already installed." />
    <Media Id="1" Cabinet="jinrai.cab" EmbedCab="yes" />

    <Directory Id="TARGETDIR" Name="SourceDir">
      <Directory Id="ProgramFiles64Folder">
        <Directory Id="INSTALLFOLDER" Name="Jinrai">
          <Component Id="MainExecutable" Guid="91A2B7E4-7E8A-4D25-8E11-4F3B0A6C1101" Win64="yes">
            <File Id="JinraiExe" Name="jinrai.exe" Source="${BIN_ABS}" KeyPath="yes" />
          </Component>
          <Component Id="LicenseFile" Guid="91A2B7E4-7E8A-4D25-8E11-4F3B0A6C1102" Win64="yes">
            <File Id="LicenseTxt" Name="LICENSE" Source="${ROOT_DIR}/LICENSE" KeyPath="yes" />
          </Component>
          <Directory Id="SKILLSDIR" Name="skills">
$(printf '%b' "$SKILL_DIRS_XML")          </Directory>
          <Directory Id="WORKFLOWSDIR" Name="comfy-workflows">
$(printf '%b' "$WF_FILES_XML")          </Directory>
        </Directory>
      </Directory>

      <Directory Id="ProgramMenuFolder">
        <Component Id="StartMenuShortcut" Guid="91A2B7E4-7E8A-4D25-8E11-4F3B0A6C1103" Win64="yes">
          <Shortcut Id="JinraiStartShortcut"
                    Name="Jinr.ai"
                    Description="Local-first native Rust + GPUI AI workstation"
                    Target="[INSTALLFOLDER]jinrai.exe"
                    WorkingDirectory="INSTALLFOLDER" />
          <RegistryValue Root="HKCU" Key="Software\\Jinrai" Name="installed" Type="integer" Value="1" KeyPath="yes" />
        </Component>
      </Directory>

      <Directory Id="DesktopFolder">
        <Component Id="DesktopShortcut" Guid="91A2B7E4-7E8A-4D25-8E11-4F3B0A6C1104" Win64="yes">
          <Shortcut Id="JinraiDesktopShortcut"
                    Name="Jinr.ai"
                    Description="Local-first native Rust + GPUI AI workstation"
                    Target="[INSTALLFOLDER]jinrai.exe"
                    WorkingDirectory="INSTALLFOLDER" />
          <RegistryValue Root="HKCU" Key="Software\\Jinrai" Name="desktop_shortcut" Type="integer" Value="1" KeyPath="yes" />
        </Component>
      </Directory>
    </Directory>

    <Feature Id="Main" Title="Jinr.ai" Level="1">
      <ComponentRef Id="MainExecutable" />
      <ComponentRef Id="LicenseFile" />
      <ComponentRef Id="StartMenuShortcut" />
      <ComponentRef Id="DesktopShortcut" />
$(printf '%b' "$SKILL_REFS_XML")$(printf '%b' "$WF_REFS_XML")    </Feature>
  </Product>
</Wix>
EOF

MSI_OUT="$OUT_DIR/${TAG}-windows-x86_64.msi"
echo "Building Windows MSI via wixl -> $MSI_OUT"
wixl --arch x64 -o "$MSI_OUT" "$WXS_FILE"

# 2. Portable precompiled .zip archive
ZIP_OUT="$OUT_DIR/${TAG}-windows-x86_64.zip"
STAGE="$WORK_DIR/stage/jinrai"
mkdir -p "$STAGE"
cp "$BIN_ABS" "$STAGE/jinrai.exe"
cp -R "$ROOT_DIR/skills" "$STAGE/"
cp -R "$ROOT_DIR/comfy-workflows" "$STAGE/"
cp "$ROOT_DIR/LICENSE" "$ROOT_DIR/README.md" "$ROOT_DIR/CHANGELOG.md" "$STAGE/"
printf '%s\n' "$TAG" > "$STAGE/VERSION"
rm -f "$ZIP_OUT"
(cd "$WORK_DIR/stage" && zip -qr "$ZIP_OUT" jinrai)

ls -lh "$MSI_OUT" "$ZIP_OUT"
