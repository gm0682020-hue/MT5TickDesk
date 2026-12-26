#!/usr/bin/env sh
# CleanReplay v2.0-microkernel — Linux WebKitGTK Wayland/NVIDIA launch wrapper.
# Applies DMABUF / explicit-sync workarounds only when Wayland + NVIDIA are detected.
set -eu

if [ -n "${WAYLAND_DISPLAY:-}" ] && [ -e /dev/nvidia0 ]; then
  export WEBKIT_DISABLE_DMABUF_RENDERER="${WEBKIT_DISABLE_DMABUF_RENDERER:-1}"
  export __NV_DISABLE_EXPLICIT_SYNC="${__NV_DISABLE_EXPLICIT_SYNC:-1}"
fi

SELF_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"

if [ -n "${APPDIR:-}" ] && [ -x "$APPDIR/usr/bin/cleanreplay" ]; then
  TARGET_BIN="$APPDIR/usr/bin/cleanreplay"
elif [ -x "$SELF_DIR/cleanreplay-bin" ]; then
  TARGET_BIN="$SELF_DIR/cleanreplay-bin"
elif [ -x "/usr/bin/cleanreplay" ]; then
  TARGET_BIN="/usr/bin/cleanreplay"
else
  printf '%s\n' "Error: cleanreplay binary not found." >&2
  exit 1
fi

exec "$TARGET_BIN" "$@"
