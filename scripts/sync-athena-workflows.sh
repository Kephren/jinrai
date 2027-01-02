#!/usr/bin/env bash
set -euo pipefail

# Sync sanitized Kōbō ComfyUI API workflow JSONs directly from Athena over SSH into
# both ~/.config/jinrai/comfy-workflows/ and this repository's comfy-workflows/.
#
# Usage:
#   ./scripts/sync-athena-workflows.sh          # Sync all matching workflows from athena
#   ./scripts/sync-athena-workflows.sh --dry-run

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ATHENA_HOST="${ATHENA_HOST:-athena}"
REMOTE_DIR="${ATHENA_WORKFLOWS_DIR:-/opt/comfyui/user/default/workflows/ollama-gui/api}"
LOCAL_CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/jinrai/comfy-workflows"
REPO_DIR="$ROOT_DIR/comfy-workflows"
DRY_RUN=""
if [[ "${1:-}" == "--dry-run" ]]; then
  DRY_RUN="--dry-run"
fi

mkdir -p "$LOCAL_CONFIG_DIR" "$REPO_DIR"

echo "==> Syncing sanitized ComfyUI API workflows from ${ATHENA_HOST}:${REMOTE_DIR}/"
for stem in \
  birefnet-cutout \
  lama-remove \
  moss-quality \
  moss-turbo \
  qwen-create-quality \
  qwen-create-turbo \
  qwen-edit-quality \
  qwen-edit-turbo \
  qwen-pose-quality \
  qwen-pose-turbo \
  sdxl-fooocus-inpaint \
  sdxl-fooocus-remove
do
  remote_file="${REMOTE_DIR}/${stem}.json"
  if ssh -o BatchMode=yes "$ATHENA_HOST" "test -f '$remote_file'"; then
    rsync -avz $DRY_RUN "${ATHENA_HOST}:${remote_file}" "${LOCAL_CONFIG_DIR}/${stem}.json"
    rsync -avz $DRY_RUN "${ATHENA_HOST}:${remote_file}" "${REPO_DIR}/${stem}.json"
  fi
done
echo "==> Sync complete."
