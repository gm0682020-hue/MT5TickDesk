# Module 1.2 — Timezone Engine & Replay State Machine (`tz.rs` + `replay.rs`)

> **Responsibility:** Guarantee exact UTC↔Broker/Local time conversion (including pre-2007 DST), prevent MT5 error `5310` on backward clocks, pace lossless raw ticks, and drive both **Smart Jump Slots** and **Non-Pausing Target Markers**.

---

## 1. Timezone Architecture (`tz.rs`)

### Supported Modes
| Mode | Calculation Rule | Use Case |
|---|---|---|
| `NY_CLOSE_EET` *(default)* | `America/New_York` + `7 hours` (`UTC+2` winter / `UTC+3` summer) | **Exact match to MT5 / IC Markets live `4H` & `D1` candles!** |
| `AMERICA_NEW_YORK` | IANA `chrono_tz::America::New_York` (pre-2007 & 2007+ rules) | NY session traders (`EST`/`EDT`) |
| `EUROPE_LONDON` | IANA `chrono_tz::Europe::London` (`GMT`/`BST`) | London killzone traders |
| `ASIA_TOKYO` | IANA `chrono_tz::Asia::Tokyo` (`JST`, fixed `UTC+9`) | Asian session traders |
| `UTC` | Fixed `UTC+0` (strictly monotonic) | Pure UTC / crypto analysis |
| `CUSTOM_OFFSET` | Fixed `±720..+840` minutes | Brokers with non-standard server offsets |

### MT5 Error `5310` Monotonic Guard (`dstFallbackGuard`)
During autumn DST fall-back (e.g., `2024-11-03 01:59:59 EDT → 01:00:00 EST`), 24/7 symbols like `BTCUSD` generate later UTC ticks whose **projected broker/local timestamp moves backward by 1 hour**. Live Phase 0 probing confirmed MT5 returns **`ret = -1, err = 5310`** (`ERR_CUSTOM_TICKS_WRONG_ORDER`) on out-of-order `time_msc`.

**Deterministic Guard Rule:**
```text
projected_ms = to_chart_epoch_ms(raw_tick.unix_sec, raw_tick.seq_in_sec, tz_mode)
if dst_fallback_guard && projected_ms < last_emitted_ms:
    emitted_ms = last_emitted_ms   // duplicate time_msc IS allowed & ordered (Phase 0 verified 5/5!)
    emitted_sec = emitted_ms / 1000
    clamped_count += 1
else:
    emitted_ms = projected_ms
    emitted_sec = projected_ms / 1000
last_emitted_ms = emitted_ms
```
- Notice we **never drop** the tick — Phase 0 verified MT5 preserves duplicate `time_msc` in exact submission order!
- `clamped_count` is logged in session telemetry so users can inspect fallback windows transparently.
- Note: for FX/index symbols closed on Sunday 01:00–02:00 NY, `clamped_count` stays `0` naturally.

### Intra-Second Timestamp Encoding
Since `.ctf` stores `unix_sec` (`u32`) + sequence order, when `K` ticks occur inside one second:
- Observed Phase 0 max rate = `19 ticks/sec`.
- Space evenly inside `[0..999] ms`: `offset_ms = (idx * 1000 / K).min(999)` — OR simple sequential `idx.min(999)` (`0, 1, 2, ...` preserving order with duplicate `999` if `K > 1000`). **Sequential `idx.min(999)` is preferred** because it works streamingly without buffering the whole second ahead!

---

## 2. Replay Engine State Machine (`replay.rs`)

```mermaid
stateDiagram-v2
  [*] --> Idle
  Idle --> WarmingUp: StartSession / ResumeSession
  WarmingUp --> Paused: Warmup batches acked
  Paused --> Playing: Play (Space)
  Playing --> Paused: Pause (Space)
  Paused --> Stepping: Step (+1t / +1m / +1b)
  Stepping --> Paused: Step acked
  Playing --> Jumping: JumpToSlot / NextSlot
  Paused --> Jumping: JumpToSlot / NextSlot
  Jumping --> Paused: autoPauseOnJump == true
  Jumping --> Playing: autoPauseOnJump == false
  Playing --> Disconnected: MT5 heartbeat > 2s stale
  Paused --> Disconnected: MT5 heartbeat > 2s stale
  Disconnected --> Paused: MT5 heartbeat restored
  Playing --> EndOfData: No more ticks in StitchPlan
  Paused --> Idle: CloseSession
```

---

## 3. Adaptive Pacing Model (Lossless, Low CPU)

- **Tick-time Replay (`1x`..`500x`):** Target virtual clock advances by `dt_real * speed`. Every tick with `tick.unix_sec <= virtual_sec` is flushed **verbatim** into a micro-batch (`1..64` ticks) — zero skips!
- **Max Queue Cap:** If MT5 lags temporarily (e.g., user dragging chart or indicator recalculating), engine pauses virtual clock accumulation rather than flooding `batches/` with unbounded files (max `4` unacked batches in flight).
- **Bulk Jump (`Jumping`):** Drains raw ticks directly in `10,000`-tick chunks (~`600 KB` per `.bin` file, `~7.79 ms` MT5 inject measured in Phase 0!) without wall-clock pacing.

---

## 4. Smart Jump Slot Algorithm

Given active profile `jumpSlots` (e.g., `12:00`, `13:00`, `14:00` in active **chart TZ**) and current cursor `(cur_date, cur_tod)`:

```text
function resolve_jump_target(slot_tod, rule, cur_date, cur_tod):
  if rule == AlwaysNextDay:
      min_date = cur_date + 1 day
  else:  // SameDayIfLaterElseNext (user default!)
      min_date = if slot_tod > cur_tod { cur_date } else { cur_date + 1 day }

  // Seek forward across StitchPlan days (skipping empty days, weekends, holidays, gaps):
  for each day >= to_utc_day_range(min_date):
      scan ticks in day:
          if (tick_date > min_date) || (tick_date == min_date && tick_tod >= slot_tod):
              return TargetTick(day, tick_idx)
  return EndOfData
```

**Verified Cases:**
- `12:00` → click `13:00`: `13:00 > 12:00` → **same day `13:00`**.
- `14:00` → click `12:00`: `12:00 <= 14:00` → **next trading day `12:00`**.
- `12:00` → click `12:00`: `12:00 <= 12:00` → **next trading day `12:00`**.
- `Friday 14:30` → click `12:00`: Saturday/Sunday empty → **Monday `12:00`**.
- `Next ⏭` button picks the next slot chronologically from `cur_tod` (e.g., `12:05 → 13:00`, `13:05 → 14:00`, `14:05 → next day 12:00`).

---

## 5. Non-Pausing Target Marker State Machine

Supports `0..N` markers (default: `14:30`, `hideMinutesBefore = 5`, `pauseOnHide = false` immutable constant).

```mermaid
stateDiagram-v2
  [*] --> ArmedVisible: current_tod < target_tod - hide_before
  ArmedVisible --> HiddenPreTarget: current_tod >= target_tod - hide_before\n(Hide badge + delete OBJ_VLINE; NO PAUSE!)
  HiddenPreTarget --> PassedDay: current_tod >= target_tod
  PassedDay --> ArmedVisible: Next trading day starts\n(or Jump lands before next target - hide_before)
  ArmedVisible --> PassedDay: Jump skips past target_tod
```

- **Strict Coupling Rule:** Marker transitions emit `MarkerEffect::Show { chart_time, label, color, countdown_sec }` or `MarkerEffect::Hide { id }`. They **never** emit `PlaybackState` changes!
- **Display Math:**countdown shown in Focus Bar = `target_tod - current_tod` rounded cleanly to `mm:ss` or `Xm` (`tabular-nums`). At `14:25:00` (5 min prior), badge and MT5 `OBJ_VLINE` vanish immediately while ticks keep flowing.
