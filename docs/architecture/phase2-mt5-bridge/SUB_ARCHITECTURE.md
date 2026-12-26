# Phase 2 Sub-Architecture — Thin MetaTrader 5 Bridge (`EA + Helper Indicator`)

> **Design Goal:** Keep **100% of chart rendering native inside MT5**, put **zero** business logic inside MQL5, eliminate `OnChartEvent` blind spots, and never call trading functions (`OrderSend`).  
> **Deliverables (when coding begins):** `mt5/CleanReplayBridge.mq5`, `mt5/CleanReplayHelper.mq5`, shared `mt5/include/CleanReplayIpc.mqh`, compiled `.ex5` binaries (`0 errors, 0 warnings` on `MetaEditor64`).  
> **Status:** Architecture Specification Only (no code started).

---

- **Design Role (`v2.0-microkernel`):** Exposes **only dumb, zero-opinion chart & hotkey primitives** to the Core Bridge. Features like Target Markers (`target-markers` plugin), Drawings Backup (`drawings-templates` plugin), News Hairlines (`news-calendar` plugin), Hotkey Presets (`hotkey-profiles` plugin), and Screenshots (`chart-snap` plugin) live entirely in **Official Plugins** outside MQL5!
- **Object Namespacing:** Every plugin-created object uses `CR_PLG_<plugin_id>_<name>` so disabling/reloading any plugin cleanly sweeps its own chart objects without touching user lines or other plugins.

## 1. Why Dual-Component (`EA + Helper Indicator`), NOT a Service?

MQL5 Services (`OnStart`) can open charts and call `CustomTicksAdd`, **but MT5 Services do NOT receive `OnChartEvent` (`CHARTEVENT_KEYDOWN`, `CHARTEVENT_OBJECT_*`)**.

Therefore CleanReplay uses the minimal, clean split:
1. **`CleanReplayBridge.ex5` (Controller EA, 1 dedicated tab):**
   - Owns the `Common/Files/CleanReplay/` mailbox loop (`EventSetMillisecondTimer(16)` while playing, `200` while paused/idle).
   - Creates/resets `RPL_<SYMBOL>` Custom Symbols, injects `60B` `MqlTick` batches via `CustomTicksAdd`, opens/manages replay charts across timeframes, saves/applies `.tpl`, captures screenshots, and **automatically attaches `CleanReplayHelper.ex5`** to every replay chart!
   - Optional Windows convenience: launches `CleanReplay.exe` via `ShellExecuteW` if not already running (purely optional — manual launch works identically with **zero DLL imports**!).
2. **`CleanReplayHelper.ex5` (Ultra-light Indicator, auto-attached to each replay chart):**
   - Contains **no buffers/plots** (`indicator_plots 0`, zero visual clutter, ~0% CPU).
   - Forwards `CHARTEVENT_KEYDOWN` hotkeys to the Controller EA via `EventChartCustom` (so `Space`, jump hotkeys, `Save`, etc. work even when MT5 chart has keyboard focus!).
   - Renders & removes pre-marked future `OBJ_VLINE` targets (verified `16.0 px/bar` linear projection in MT5 `6410`).
   - Snapshots & restores user chart drawings (`OBJ_HLINE`, `OBJ_VLINE`, `OBJ_TREND`, `OBJ_RECTANGLE`, `OBJ_FIB`, `OBJ_TEXT`, etc.) for atomic session saves!

---

## 2. Internal MT5 Component Diagram

```mermaid
flowchart TB
  MBOX["Common/Files/CleanReplay/\ncmd.json · evt.json · state.json · batches/"]

  subgraph MT5["MetaTrader 5 Terminal (Win 10/11 or Linux Wine)"]
    EA["CleanReplayBridge.ex5 (1 Control Chart)\n- OnTimer adaptive poll (16ms / 200ms)\n- CustomSymbolCreate / Reset / Select\n- Batch Reader (16B hdr + N×60B MqlTick)\n- ChartOpen / ChartApplyTemplate / ChartSaveTemplate\n- ChartIndicatorAdd(CleanReplayHelper)"]
    IPC["include/CleanReplayIpc.mqh\n- Atomic CP_UTF8 read/write\n- Minimal JSON extractor/formatter\n- CRC32 batch verification"]
    EA --- IPC

    subgraph CH1["Replay Chart: RPL_DJI30 M5"]
      H1["CleanReplayHelper.ex5\nOnChartEvent -> hotkeys / marker / drawings"]
    end
    subgraph CH2["Replay Chart: RPL_DJI30 H1"]
      H2["CleanReplayHelper.ex5\nOnChartEvent -> hotkeys / marker / drawings"]
    end

    EA -->|"CustomTicksAdd (Native DB)"| CH1
    EA -->|"CustomTicksAdd (Native DB)"| CH2
    EA -->|"ChartIndicatorAdd"| H1
    EA -->|"ChartIndicatorAdd"| H2
    H1 -->|"EventChartCustom(bridge_chart_id)"| EA
    H2 -->|"EventChartCustom(bridge_chart_id)"| EA
  end

  MBOX <--> EA
```

---

## 3. Shared Include (`mt5/include/CleanReplayIpc.mqh`)
- **Zero external JSON library bloat** — clean, bounded flat/nested JSON parser tailored to CleanReplay IPC v1 messages (handles escaped strings, UTF-8 via `CP_UTF8`, integers, doubles, booleans, rejects malformed/truncated files safely).
- **Atomic write helper:** writes `*.tmp` → `FileClose` → `FileMove(..., FILE_COMMON | FILE_REWRITE)` (verified **`100/100`** in Phase 0 at `0.75 ms`/cycle!).
- **Batch reader:** verifies `16B` header (`CRTB`, `version=1`, `count`, `crc32`), calls `FileReadArray` / `FileReadStruct` into `MqlTick[]` (`60B` verified), verifies `FileSize == 16 + count * 60`, deletes `batch_<seq>.bin` immediately after `CustomTicksAdd` succeeds.
- **No Broker Side Effects:** Zero `#include <Trade\Trade.mqh>`, zero `OrderSend`, zero account modification, zero credential access.

---

## 4. Open Phase 0 Follow-Up Verification Baked Into Phase 2
1. **`m1_bars_created = 19` vs `20` check:** After opening chart and injecting warmup ticks, log `rates[0].time`, `rates[n-1].time`, and `Bars(sym, PERIOD_M1)` so we verify whether MT5 deferred 1 minute before `ChartOpen` or omitted an incomplete minute.
2. **Empty `bases\Custom\ticks\RPL_*` folder:** On `reset_symbol`, reuse the existing `RPL_<SYM>` custom symbol via `CustomTicksDelete` + `CustomRatesDelete` (rather than delete+recreate) to avoid empty folder churn and preserve chart IDs/templates!

---

## 5. Module Specs Index
1. [01-bridge-ea.md](./modules/01-bridge-ea.md) — `CleanReplayBridge.mq5` command table, tick pump, templates, screenshot, auto-launch.
2. [02-chart-helper-indicator.md](./modules/02-chart-helper-indicator.md) — `CleanReplayHelper.mq5` hotkey forwarding, future `OBJ_VLINE` marker, portable drawing snapshot/restore.

---

## 6. Mandatory Phase 2 Acceptance Gate (Live on `a demo MT5 account` Only)
- `MetaEditor64.exe` compiles both `.mq5` files with **`0 errors, 0 warnings`**.
- Headless/live smoke test on `RPL_DJI30`:
  - Injects real `.ctf` warmup + live ticks losslessly (duplicate `time_msc` & flat quotes intact).
  - Pressing `Space` / Jump hotkey **while MT5 chart window is focused** triggers desktop replay action `< 100 ms`.
  - Pre-marked `14:30` `OBJ_VLINE` renders on future space and disappears at `14:25` **without pausing ticks**.
  - User horizontal line + rectangle + trendline survive full MT5 + CleanReplay restart and session reload.
  - Closing MT5 triggers graceful `Disconnected` pause; reopening resumes cleanly with zero crash.
