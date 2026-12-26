#!/usr/bin/env bash
# MIT License — MT5TickDesk Plugin Packaging Script (Linux / macOS)
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PLUGINS_ROOT="${1:-$REPO_ROOT/official-plugins}"
OUT_DIR="${2:-$REPO_ROOT/dist/mtdplug}"

OUT_DIR="$(mkdir -p "$OUT_DIR" && cd "$OUT_DIR" && pwd)"
: > "$OUT_DIR/SHA256SUMS.txt"

COUNT=0
for pdir in "$PLUGINS_ROOT"/*/; do
  [[ -f "$pdir/manifest.json" ]] || continue
  id="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["id"])' "$pdir/manifest.json")"
  ver="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$pdir/manifest.json")"
  out="$OUT_DIR/${id}-${ver}.mtdplug"
  rm -f "$out"
  (cd "$pdir" && zip -r -q "$out" . -x "mt5tickdesk-plugin.json")
  hash="$(sha256sum "$out" | awk '{print $1}')"
  echo "${hash}  ${id}-${ver}.mtdplug" >> "$OUT_DIR/SHA256SUMS.txt"
  echo "Packed ${id}-${ver}.mtdplug (${hash})"
  COUNT=$((COUNT + 1))
done

if [[ "$COUNT" -eq 0 ]]; then
  echo "Error: no plugins containing manifest.json found under $PLUGINS_ROOT" >&2
  exit 1
fi

echo "Done (${COUNT} plugins) -> $OUT_DIR"
