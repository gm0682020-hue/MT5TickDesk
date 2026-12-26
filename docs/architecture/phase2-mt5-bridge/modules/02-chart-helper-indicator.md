# Module 2.2 — Chart Helper Indicator (`CleanReplayHelper.mq5`)

> **Role:** Invisible, zero-buffer indicator auto-attached by `CleanReplayBridge.ex5` to **each** open replay chart (`M1`, `M5`, `M15`, `H1`, `H4`, `D1`). Solves two MT5 limitations: **hotkey focus** and **portable drawings/markers**.

---

## 1. Properties & Footprint
- `#property indicator_chart_window`
- `#property indicator_plots 0` (zero lines, zero buffers, zero chart clutter)
- `OnCalculate()` returns `rates_total` immediately (`O(1)`, `< 1 µs`).
- Never blocks chart zoom, scroll, crosshair, or user indicators.

---

## 2. Hotkey Forwarding (`CHARTEVENT_KEYDOWN`)
When the user clicks inside an MT5 chart to draw lines, the CleanReplay desktop window loses OS keyboard focus.

```mermaid
sequenceDiagram
  actor U as User (focus inside MT5 chart)
  participant H as CleanReplayHelper.ex5
  participant EA as CleanReplayBridge.ex5
  participant R as CleanReplay Desktop

  U->>H: Presses Space (or Jump / Save / Buy key)
  H->>H: Check lparam (VK code) + Ctrl/Shift/Alt state
  H->>H: Filter against synced hotkey list (don't swallow MT5 zoom/arrows!)
  H->>EA: EventChartCustom(bridge_cid, CR_EVT_KEY, packed_key, chart_id, "")
  EA->>R: atomic evt.json { event: "hotkey", key: "Space", modifiers: ... }
  R->>R: Dispatch mapped action (Play/Pause, Jump, Save, Journal...)
```

- **Smart Filter:** Only forwards keys registered in CleanReplay's active hotkey map (synced via `set_hotkeys` / `GlobalVariable` or `config_hotkeys.json`) so native MT5 shortcuts (`+`, `-`, `F8`, `F9`, `Alt+B`, arrows) stay untouched!
- **Editable-Object Guard:** Ignores single-letter hotkeys if a user is currently editing an `OBJ_EDIT` or `OBJ_TEXT` label on the chart.

---

## 3. Pre-Marked Future Target Line (`OBJ_VLINE`)
- Uses reserved object prefix **`CR_MRK_`** so marker objects are **excluded** from user drawing exports (`drawings.json`).
- Verified in Phase 0 (`MT5 build 6410`):
  - `ObjectCreate(0, "CR_MRK_" + id, OBJ_VLINE, 0, target_chart_time, 0)` works cleanly on future bars with **exact `16.0 px/bar` linear spacing** (`xy_ok=true`, `shifted_xy_ok=true`, `far_future_xy_ok=true`).
  - Sets `OBJPROP_SELECTABLE = false`, `OBJPROP_HIDDEN = true` (keeps MT5 Object List clean!), `OBJPROP_BACK = true`, `OBJPROP_STYLE = STYLE_DASH`.
  - On `clear_marker` (triggered at `T - 5m` e.g. `14:25`), `ObjectDelete` removes the line immediately with `ChartRedraw(0)` — **never touches playback!**

---

## 4. Portable Drawing Snapshot & Restore (`drawings.json`)
Captures every user-drawn object (skipping `CR_MRK_*` and optional indicator objects listed in ignore prefixes):
- **Supported Types:** `OBJ_HLINE`, `OBJ_VLINE`, `OBJ_TREND`, `OBJ_RAY_RIGHT`, `OBJ_RECTANGLE`, `OBJ_TRIANGLE`, `OBJ_FIBO`, `OBJ_TEXT`, `OBJ_LABEL`, `OBJ_ARROW`, `OBJ_ARROW_BUY`, `OBJ_ARROW_SELL`.
- **Serialized Fields per Object:**
  - `chart_tf`, `name`, `type`, `anchors: [{ time_utc_sec, price }]`, `color`, `style`, `width`, `fill`, `back`, `ray_left`, `ray_right`, `text`, `font`, `font_size`, `fibo_levels[]`.
- **Cross-Timezone Safety:** Anchors are stored in **chart time + UTC epoch**, converted deterministically on restore so reopening the session under another broker TZ keeps lines anchored on the exact same candle!
- **Note on Existing User Drawings:** Manual `restore` never wipes objects whose names collide unless `replace_all: true` is passed explicitly.
