# Module 4.2 — Linux Packaging, Wine MT5 Helper & CI Pipeline

> **Goal:** Make CleanReplay equally dependable on Linux desktops running MT5 via `Wine`, `Bottles`, or `CrossOver`, with reproducible automated builds via GitHub Actions.

---

## 1. Linux Runtime Wrapper (`AppImage` / `.deb`)
`WebKitGTK` on Linux has well-known rendering quirks with NVIDIA proprietary drivers and Wayland compositors. The lightweight launcher wrapper checks runtime environment **without forcing slow software rendering globally**:
```sh
# Only apply workarounds when needed (user can override explicitly)
if [ -n "${WAYLAND_DISPLAY:-}" ] && [ -e /dev/nvidia0 ]; then
  export WEBKIT_DISABLE_DMABUF_RENDERER="${WEBKIT_DISABLE_DMABUF_RENDERER:-1}"
  export __NV_DISABLE_EXPLICIT_SYNC="${__NV_DISABLE_EXPLICIT_SYNC:-1}"
fi
exec "$APPDIR/usr/bin/cleanreplay-bin" "$@"
```
- **Packages required on Debian/Ubuntu:** `libwebkit2gtk-4.1-0`, `libayatana-appindicator3-1`, `librsvg2-2` (declared automatically in `.deb` `depends`).

---

## 2. `install-mt5.sh` (Wine / Bottles / CrossOver Auto-Discovery)
Searches these standard Linux MT5 locations safely (read-only scan first, prints plan, supports `--dry-run`):
1. `~/.wine/drive_c/users/*/AppData/Roaming/MetaQuotes/Terminal/*`
2. `~/.mt5/drive_c/users/*/AppData/Roaming/MetaQuotes/Terminal/*` (official MetaQuotes Linux installer prefix!)
3. `~/.var/app/com.usebottles.bottles/data/bottles/bottles/*/drive_c/users/*/AppData/Roaming/MetaQuotes/Terminal/*`
4. `~/CrossOver/Bottles/*/drive_c/users/*/AppData/Roaming/MetaQuotes/Terminal/*`
5. Custom path via `--terminal-dir <path>`

Actions:
- Copies `CleanReplayBridge.ex5` → `<term>/MQL5/Experts/CleanReplay/`
- Copies `CleanReplayHelper.ex5` → `<term>/MQL5/Indicators/CleanReplay/`
- Prints the exact detected `Common/Files/CleanReplay/` path so CleanReplay connects on first launch with zero manual guessing.
- Supports `--uninstall` (removes only CleanReplay `.ex5` files; preserves sessions & accounts).

---

## 3. GitHub Actions CI (`.github/workflows/release.yml`)
- **Triggers:** `workflow_dispatch` (manual verification build) and version tags `v*`.
- **Two parallel matrix runners:**
  - `windows-latest` (`x86_64-pc-windows-msvc`) → builds `cargo test` gate + UI + NSIS `.exe`
  - `ubuntu-22.04` (`x86_64-unknown-linux-gnu`) → installs `libwebkit2gtk-4.1-dev`, runs `cargo test` gate + UI + `.AppImage`/`.deb`
- **Hard CI Gate Before Packaging:** `cargo test --workspace` must pass 100% (excluding local user `.ctf` tests which are tagged `#[ignore]` when files aren't present on CI!).
- **Output:** Draft GitHub Release containing binaries, `.ex5` artifacts, `install-mt5.sh`, `template-plugin.zip`, and `SHA256SUMS.txt`.
- *(Note: `MetaEditor64` compilation of `.mq5` → `.ex5` is run locally on Windows and committed/attached with verified SHA-256 unless automated under Wine in CI later.)*
