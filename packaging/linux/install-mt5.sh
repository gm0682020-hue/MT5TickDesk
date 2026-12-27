#!/usr/bin/env sh
# MT5TickDesk — Linux MT5 Bridge Installer (Wine / Bottles / CrossOver)
# Safely installs MT5TickDesk.ex5 & CleanReplayHelper.ex5 into MetaTrader 5
# terminal directories without touching broker configs, accounts, or existing EAs.
set -eu

DRY_RUN=0
UNINSTALL=0
CUSTOM_TERM_DIR=""
RESOURCES_DIR=""
APP_PATH=""

usage() {
  cat <<'EOF'
Usage: install-mt5.sh [OPTIONS]

Options:
  --dry-run               Print planned actions without modifying any files
  --terminal-dir <path>   Target a specific MT5 terminal data directory
  --resources-dir <path>  Directory containing MT5TickDesk.ex5 & CleanReplayHelper.ex5
  --app-path <path>       Deprecated (no-op): install_path.txt auto-launch is disabled for security
  --uninstall             Remove CleanReplay .ex5 bridge files (preserves sessions & accounts)
  -h, --help              Show this help message
EOF
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --dry-run)
      DRY_RUN=1
      shift
      ;;
    --uninstall)
      UNINSTALL=1
      shift
      ;;
    --terminal-dir)
      if [ "$#" -lt 2 ]; then
        printf '%s\n' "Error: --terminal-dir requires a path argument" >&2
        exit 2
      fi
      CUSTOM_TERM_DIR="$2"
      shift 2
      ;;
    --terminal-dir=*)
      CUSTOM_TERM_DIR="${1#--terminal-dir=}"
      shift
      ;;
    --resources-dir)
      if [ "$#" -lt 2 ]; then
        printf '%s\n' "Error: --resources-dir requires a path argument" >&2
        exit 2
      fi
      RESOURCES_DIR="$2"
      shift 2
      ;;
    --resources-dir=*)
      RESOURCES_DIR="${1#--resources-dir=}"
      shift
      ;;
    --app-path)
      if [ "$#" -lt 2 ]; then
        printf '%s\n' "Error: --app-path requires a path argument" >&2
        exit 2
      fi
      APP_PATH="$2"
      shift 2
      ;;
    --app-path=*)
      APP_PATH="${1#--app-path=}"
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      printf 'Error: unknown option: %s\n' "$1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

SELF_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"

resolve_ex5_dir() {
  if [ -n "$RESOURCES_DIR" ] && [ -f "$RESOURCES_DIR/MT5TickDesk.ex5" ] && [ -f "$RESOURCES_DIR/CleanReplayHelper.ex5" ]; then
    printf '%s' "$RESOURCES_DIR"
    return 0
  fi

  for cand in \
    "$SELF_DIR" \
    "$SELF_DIR/mt5" \
    "$SELF_DIR/../../src-tauri/resources/mt5" \
    "$SELF_DIR/../../mt5/build" \
    "/usr/share/cleanreplay/mt5" \
    "/usr/lib/MT5TickDesk/resources/mt5" \
    "/usr/lib/CleanReplay/resources/mt5" \
    "/usr/lib/cleanreplay/resources/mt5" \
    "${APPDIR:-/nonexistent}/usr/lib/MT5TickDesk/resources/mt5" \
    "${APPDIR:-/nonexistent}/usr/lib/CleanReplay/resources/mt5" \
    "${APPDIR:-/nonexistent}/usr/lib/cleanreplay/resources/mt5"
  do
    if [ -f "$cand/MT5TickDesk.ex5" ] && [ -f "$cand/CleanReplayHelper.ex5" ]; then
      printf '%s' "$cand"
      return 0
    fi
  done
  return 1
}

is_hex32() {
  case "$1" in
    [0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F])
      return 0
      ;;
    *)
      return 1
      ;;
  esac
}

EX5_DIR=""
if [ "$UNINSTALL" -eq 0 ]; then
  if ! EX5_DIR="$(resolve_ex5_dir)"; then
    printf '%s\n' "Error: could not locate MT5TickDesk.ex5 and CleanReplayHelper.ex5. Pass --resources-dir <path>." >&2
    exit 1
  fi
fi

FOUND_LIST=""
append_terminal() {
  term_dir="$1"
  if [ ! -d "$term_dir/MQL5/Experts" ]; then
    return 0
  fi
  if [ -n "$FOUND_LIST" ] && printf '%s\n' "$FOUND_LIST" | grep -Fxq -- "$term_dir"; then
    return 0
  fi
  if [ -z "$FOUND_LIST" ]; then
    FOUND_LIST="$term_dir"
  else
    FOUND_LIST="$FOUND_LIST
$term_dir"
  fi
}

if [ -n "$CUSTOM_TERM_DIR" ]; then
  if [ ! -d "$CUSTOM_TERM_DIR" ]; then
    printf 'Error: --terminal-dir does not exist: %s\n' "$CUSTOM_TERM_DIR" >&2
    exit 1
  fi
  append_terminal "$CUSTOM_TERM_DIR"
else
  for root in \
    "$HOME/.wine/drive_c/users" \
    "$HOME/.mt5/drive_c/users" \
    "$HOME/.var/app/com.usebottles.bottles/data/bottles/bottles" \
    "$HOME/.local/share/bottles/bottles" \
    "$HOME/CrossOver/Bottles" \
    "$HOME/.cxoffice"
  do
    [ -d "$root" ] || continue
    case "$root" in
      */users)
        for user_dir in "$root"/*; do
          [ -d "$user_dir/AppData/Roaming/MetaQuotes/Terminal" ] || continue
          for term in "$user_dir/AppData/Roaming/MetaQuotes/Terminal"/*; do
            [ -d "$term" ] || continue
            base="$(basename -- "$term")"
            [ "$base" = "Common" ] && continue
            [ "$base" = "Community" ] && continue
            if is_hex32 "$base"; then
              append_terminal "$term"
            fi
          done
        done
        ;;
      *)
        for bottle_dir in "$root"/*; do
          [ -d "$bottle_dir/drive_c/users" ] || continue
          for user_dir in "$bottle_dir/drive_c/users"/*; do
            [ -d "$user_dir/AppData/Roaming/MetaQuotes/Terminal" ] || continue
            for term in "$user_dir/AppData/Roaming/MetaQuotes/Terminal"/*; do
              [ -d "$term" ] || continue
              base="$(basename -- "$term")"
              [ "$base" = "Common" ] && continue
              [ "$base" = "Community" ] && continue
              if is_hex32 "$base"; then
                append_terminal "$term"
              fi
            done
          done
        done
        ;;
    esac
  done
fi

if [ -z "$FOUND_LIST" ]; then
  if [ "$DRY_RUN" -eq 1 ]; then
    printf '%s\n' "info: dry-run — no Wine/MT5 terminal directories detected; skipping install actions."
  else
    printf '%s\n' "No MetaTrader 5 terminal directories detected."
  fi
  printf '%s\n' "Tip: pass --terminal-dir <path-to-MetaQuotes/Terminal/<32-hex-id>>"
  exit 0
fi

COUNT=0
OLD_IFS="$IFS"
IFS='
'
for term in $FOUND_LIST; do
  COUNT=$((COUNT + 1))
  experts_dst="$term/MQL5/Experts"
  legacy_experts_dst="$term/MQL5/Experts/CleanReplay"
  indicators_dst="$term/MQL5/Indicators/CleanReplay"
  metaquotes_term_root="$(dirname -- "$term")"
  common_cleanreplay="$metaquotes_term_root/Common/Files/CleanReplay"

  if [ "$UNINSTALL" -eq 1 ]; then
    printf '[uninstall] Terminal: %s\n' "$term"
    if [ "$DRY_RUN" -eq 1 ]; then
      printf '  dry-run: rm -f "%s/MT5TickDesk.ex5"\n' "$experts_dst"
      printf '  dry-run: rm -f "%s/MT5TickDeck.ex5"\n' "$experts_dst"
      printf '  dry-run: rm -f "%s/CleanReplayBridge.ex5"\n' "$legacy_experts_dst"
      printf '  dry-run: rm -f "%s/CleanReplayHelper.ex5"\n' "$indicators_dst"
    else
      rm -f "$experts_dst/MT5TickDesk.ex5"
      rm -f "$experts_dst/MT5TickDeck.ex5"
      rm -f "$legacy_experts_dst/CleanReplayBridge.ex5"
      rm -f "$legacy_experts_dst/MT5TickDesk.ex5"
      rm -f "$indicators_dst/CleanReplayHelper.ex5"
      rmdir "$legacy_experts_dst" 2>/dev/null || true
      rmdir "$indicators_dst" 2>/dev/null || true
    fi
  else
    printf '[install] Terminal: %s\n' "$term"
    if [ -f "$term/origin.txt" ]; then
      origin_preview="$(tr -d '\0\r\n' < "$term/origin.txt" 2>/dev/null || true)"
      if [ -n "$origin_preview" ]; then
        printf '  origin: %s\n' "$origin_preview"
      fi
    fi
    if [ "$DRY_RUN" -eq 1 ]; then
      printf '  dry-run: copy "%s/MT5TickDesk.ex5" -> "%s/MT5TickDesk.ex5"\n' "$EX5_DIR" "$experts_dst"
      printf '  dry-run: copy "%s/CleanReplayHelper.ex5" -> "%s/CleanReplayHelper.ex5"\n' "$EX5_DIR" "$indicators_dst"
      printf '  dry-run: remove legacy CleanReplayBridge.ex5 / MT5TickDeck.ex5 if present\n'
      printf '  dry-run: detected Common/Files/CleanReplay path: %s\n' "$common_cleanreplay"
    else
      mkdir -p "$experts_dst" "$indicators_dst" "$common_cleanreplay"
      cp -f "$EX5_DIR/MT5TickDesk.ex5" "$experts_dst/MT5TickDesk.ex5"
      cp -f "$EX5_DIR/CleanReplayHelper.ex5" "$indicators_dst/CleanReplayHelper.ex5"
      rm -f "$experts_dst/MT5TickDeck.ex5" "$legacy_experts_dst/CleanReplayBridge.ex5"
      rmdir "$legacy_experts_dst" 2>/dev/null || true
      rm -f "$common_cleanreplay/install_path.txt"
      if [ -n "$APP_PATH" ]; then
        printf '  note: --app-path is deprecated and ignored (install_path.txt disabled for security)\n'
      fi
      printf '  installed MT5TickDesk.ex5 -> %s\n' "$experts_dst"
      printf '  installed CleanReplayHelper.ex5 -> %s\n' "$indicators_dst"
      printf '  detected Common/Files/CleanReplay/: %s\n' "$common_cleanreplay"
    fi
  fi
done
IFS="$OLD_IFS"

printf 'Processed %d MT5 terminal(s).\n' "$COUNT"
