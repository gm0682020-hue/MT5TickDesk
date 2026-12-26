# Module 3.1 — Tauri v2 Shell & Single-Window UI (`src-tauri/` + `ui/`)

> **Visual Contract:** Strictly follows [DESIGN_SYSTEM.md](../../../ui/DESIGN_SYSTEM.md).  
> **Microkernel Role (`v2.0`):** Core shell hosts **only** barebones `.ctf` replay UI (`Play/Pause`, `Speed`, `Step`, `UTC Clock`, `Open .ctf`, `Plugins`, `Focus` collapse, and **Item 16 `Win32 Owner Anchor / Always-on-Top`**), `Crisp Light` base theme, and the 9 UI slots where Official Plugins render!

---

## 1. Single-Window Morph State Machine

Only **one** `WebviewWindow` (`label: "main"`) exists for the entire lifetime of CleanReplay. Switching modes resizes/configures that window cleanly — avoiding multiple WebView2 GPU/renderer processes (`+60–100 MB` saved per avoided window!).

| Mode | Size | Decorations | Always-on-Top | Anchor to MT5 |
|---|---|---|---|---|
| `WorkspaceHome` | `920×620` (centered) | Standard / clean titlebar | `false` | Optional |
| `FocusBar` | `~540×44` (or `~220×44` collapsed) | Frameless (`data-tauri-drag-region`) | `true` (configurable) | Yes (`SetWindowLongPtr` optional on Win) |
| `FocusBarWithDrawer` | `~540×44` top + `296×480` drawer *OR* combined vertical dock (`296×560` side-bar mode) | Frameless | `true` (configurable) | Yes |
| `StudioModal` (Settings / Catalog / Plugins / Export) | `960×680` (centered) | Clean titlebar | `false` | No |

- **Win32 Owner Anchor (`Windows` only, optional `anchorToMt5: true`):** Uses `SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, mt5_hwnd)` (same safe OS trick studied in reference analysis) so the Focus Bar stays cleanly over MT5 without covering unrelated apps (browser, Discord, etc.) when the user `Alt+Tabs`! Disabled gracefully on Linux or if `mt5_hwnd` disappears.
- **Background RAM Saver:** On window hide/minimize on Windows 10/11, invokes WebView2 `ICoreWebView2_19::put_MemoryUsageTargetLevel(Low)` via `tauri` platform handle; restores `Normal` immediately on restore.

---

## 2. Typed Tauri IPC Surface (Minimal, Least-Privilege)

### Core Minimal Commands (`invoke`)
- **Pure Replay:** `replay_open_ctf`, `replay_play_pause`, `replay_step`, `replay_set_speed`, `replay_seek_utc`, `replay_get_cursor`, `replay_restore_cursor`.
- **Window & Bridge (incl. Item 16):** `window_set_mode`, `window_set_anchor`, `window_set_topmost`, `bridge_set_common_path`, `bridge_status`.
- **Plugin Host:** `plugins_list`, `plugin_toggle`, `plugin_reload`, `plugin_install`, `plugin_uninstall`, `plugin_inspector`, `plugin_rpc` (single capability-checked gateway for all 13 Official Plugins + community plugins!).
- **Consented File Tokens:** `fs_pick_open`, `fs_pick_save` (returns opaque token — zero raw FS bypass).

### Push Events (`emit`, throttled!)
- `replay:tick_snapshot` — throttled to **max `15 Hz`** (`66 ms`) so streaming ticks at `500x` never thrash DOM layout!
- `replay:marker_state` — emitted **only** on state transitions (`ArmedVisible → HiddenPreTarget → PassedDay`) or once per second for countdown text.
- `bridge:status` — `Connected` / `Reconnecting` / `Error`.
- `session:saved` — `{ ts_utc_ms, ok }` (drives the subtle 2s green dot on Save icon).
- `plugins:changed` — triggers live CSS theme/slot reload.
- `toast:notice` — quiet transient message (`Undo`, `Backup restored`, `Gap skipped`).

---

## 3. Window Geometry & Crash Safety
- Persists last Focus Bar `(x, y)` coordinates per monitor layout; clamps back inside primary visible screen rect on startup so disconnecting an external monitor never hides the Focus Bar off-screen!
- **Global / Local Hotkey Alignment:** Same `hotkeys` map from `profile.json` powers both desktop `keydown` handler and MT5 `CleanReplayHelper.ex5` (`CHARTEVENT_KEYDOWN`) — pressing `Space` behaves identically whether MT5 or CleanReplay has focus.
