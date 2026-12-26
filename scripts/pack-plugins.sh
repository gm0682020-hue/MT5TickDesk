#!/usr/bin/env bash
# MIT License — MT5TickDesk Plugin Packaging Script (Linux / macOS)
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PLUGINS_ROOT="${1:-$REPO_ROOT/official-plugins}"
OUT_DIR="${2:-$REPO_ROOT/dist/mtdplug}"

mkdir -p "$OUT_DIR"
: > "$OUT_DIR/SHA256SUMS.txt"

for pdir in "$PLUGINS_ROOT"/*/; do
  [[ -f "$pdir/manifest.json" ]] || continue
  id="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["id"])' "$pdir/manifest.json")"
  ver="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$pdir/manifest.json")"
  out="$OUT_DIR/${id}-${ver}.mtdplug"
  rm -f "$out"
  (cd "$pdir" && zip -r -q "$out" .)
  hash="$(sha256sum "$out" | awk '{print $1}')"
  echo "${hash}  ${id}-${ver}.mtdplug" >> "$OUT_DIR/SHA256SUMS.txt"
  echo "Packed ${id}-${ver}.mtdplug (${hash})"
done

echo "Done -> $OUT_DIR"
