# Module 2.1 — Controller EA (`CleanReplayBridge.mq5`)

> **Role:** Single control-plane Expert Advisor attached once to any idle chart tab (e.g., `EURUSD,H1`). **Never places trades.**

---

## 1. Command Dispatch Table

| `action` | Key Payload Fields | MT5 API Action | Ack Event Payload |
|---|---|---|---|
| `ping` | `{}` | Return terminal build, chart count, `bridge_chart_id`, UTC/server offset | `ack` + `build: 6410` |
| `init_symbol` | `symbol` (`RPL_DJI30`), `digits`, `point`, `tick_size`, `spread_mode`, `group` | `CustomSymbolCreate` (if absent) + `CustomSymbolSet*` + `SymbolSelect(true)` | `ack` + `created` |
| `reset_symbol` | `symbol` | `CustomTicksDelete(0, LONG_MAX)` + `CustomRatesDelete(0, LONG_MAX)` | `ack` |
| `load_batch` | `symbol`, `batch_file`, `seq`, `bulk` | Verify `16B` header + `CRC32` → `FileReadArray(MqlTick)` → `CustomTicksAdd` → delete `.bin` | `ack` (`added`, `err`, `last_time_msc`, `m1_bars`) |
| `open_chart` | `symbol`, `timeframe`, `template_opt` | `ChartOpen(sym, tf)` → optional `ChartApplyTemplate` → attach `CleanReplayHelper.ex5` → enable `CHART_SHIFT` | `ack` (`chart_id`) |
| `set_marker` | `marker_id`, `chart_time`, `color`, `style`, `label` | Broadcast via `EventChartCustom` to all active replay charts' `Helper` | `ack` |
| `clear_marker` | `marker_id` | Broadcast delete of `CR_MRK_<id>` to all replay charts | `ack` |
| `export_drawings` | `dump_file`, `seq` | Query all replay charts, merge portable JSON array, write `drawings/dump_<seq>.json` atomically | `drawings_ready` |
| `import_drawings` | `dump_file` | Read `drawings/dump_<seq>.json`, recreate objects per chart/timeframe (preserving `CR_USR_*` / user names!) | `ack` (`restored_count`) |
| `save_template` | `chart_id`, `tpl_file` | `ChartSaveTemplate` to `Common/Files/CleanReplay/templates/` (copied cleanly) | `template_ready` |
| `apply_template` | `chart_id`, `tpl_file` | `ChartApplyTemplate` + re-verify `CleanReplayHelper.ex5` stays attached | `ack` |
| `capture_screenshot` | `chart_id`, `out_file`, `width`, `height` | `ChartScreenShot` (optional `Chart Snap` plugin) | `screenshot_ready` |
| `shutdown` | `{}` | Clean temp files; keep user's open replay charts unless `close_charts: true` | `ack` |

---

## 2. Lifecycle & Timer Discipline
- `OnInit()`:
  1. Creates `Common/Files/CleanReplay/{batches,drawings,templates}` (`FILE_COMMON`).
  2. Writes initial `state.json` heartbeat immediately (`active_mode: "idle"`).
  3. Starts `EventSetMillisecondTimer(200)` (idle cadence).
  4. **Never** calls `OrderSend`, `ExpertRemove` abruptly, or loops with `Sleep()` inside `OnTimer()`.
- **Adaptive Cadence:** When `load_batch` arrives with `bulk == false` (live playing), switches timer to `16 ms`; after `3 s` with no `load_batch`, drops back to `200 ms` (~0% idle CPU).
- **`OnChartEvent()`:** Receives custom events forwarded by `CleanReplayHelper.ex5` instances (`CHARTEVENT_CUSTOM + id`) and immediately writes `evt.json` (`hotkey`) atomically!
- **Heartbeat (`state.json` every `250 ms`):** Contains `ts_utc_ms`, `symbol`, `chart_ids[]`, `last_time_msc`, `m1_bars`, `active_timer_ms`.

---

## 3. Error Recovery Inside MT5
- If `CustomTicksAdd` returns `-1`: capture `GetLastError()` (e.g., `5310`), **never silently drop** — send `evt.json` with `event: "error"`, `err_code`, `batch_seq`, so Rust logs diagnostics and pauses cleanly.
- If `ChartApplyTemplate` strips the helper indicator (standard MT5 quirk!): immediately re-call `ChartIndicatorAdd(chart_id, 0, helper_handle)` so hotkeys and markers never die after loading a user template!
- If the user closes one replay chart tab manually (e.g., closes `H1`, keeps `M5`), EA detects invalid `ChartSymbol(cid)` and updates `state.json` cleanly without crashing.

---

## 4. Optional Auto-Launch (Zero-DLL Mode by Default)
- **Default (`EnableAutoLaunch = false`):** Zero `#import` directives — works on Windows 10/11 AND Linux Wine/Bottles with **no "Allow DLL imports" warning**!
- **Optional input (`EnableAutoLaunch = true`, Windows only):** Separate build variant or guarded call launches installed `CleanReplay.exe` via `shell32.dll::ShellExecuteW` only when user explicitly enables it and `state.json` shows desktop offline.
