# MT5TickDesk Official Plugins — Technical Guide & Build-From-Scratch Handbook

> **SDK Contract:** Plugin SDK v2.1 (`apiVersion: "2.1"` / Kernel v4) — see [PLUGIN_SDK_V2.md](./architecture/PLUGIN_SDK_V2.md) and [mt5tickdesk-sdk.d.ts](../mt5tickdesk-sdk.d.ts).  
> **Zero Private APIs:** Every single one of the **15 official plugins** in `official-plugins/` runs exclusively through the public `ctx` API inside the `rquickjs` sandbox (or pure `--cr-*` CSS for `theme-calm-dark`). See also [`docs/SOCKETS.md`](./SOCKETS.md) for the v3.0.0 / Kernel v4 bidirectional sockets used by `paper-trader`, `journal-addon-trader`, and `chart-snap` (`snap@1` v2).  
> **Purpose:** Deep technical reference showing **how each official plugin works internally** and **how any developer can build the exact same plugin (or a better one) from scratch**.

---

## 1. Architecture Recap (The 6 Core SDK Mechanics)

Every MT5TickDesk plugin is just a folder (`<AppData>/CleanReplay/plugins/<id>/`) containing `manifest.json` + optional `index.js` + optional `widget.html` / `style.css` — **no compiler, no npm, no bundler required**.

1. **Static `manifest.json` (VS Code model):** Parsed before executing any JS. Declares `id`, `apiVersion: "2.1"`, `permissions[]`, `provides[]`, `inject[]`, `activation[]`, `limits`, and `contributes` (`commands`, `ui`, `locales`, `settingsSchema`).
2. **Spatial DI (`Cordis` model):** Plugins expose services via `ctx.provide("name@1", api)` and consume them via `ctx.inject("name")` (optional trailing `?`). The kernel builds a topological DAG and rejects cycles.
3. **Temporal Cleanup (`ctx.effect`):** Registrations, timers, listeners, and MT5 chart objects (`CR_PLG_<CRC32:08X>_<id>`, `<= 63` chars) tear down **LIFO** when disabled or hot-reloaded.
4. **3 Hook Primitives:**
   - `ctx.on(event, fn)` — **Action** (react to `tick.batch`, `replay.state`, `hotkey.pressed`, `timezone.changed`, `journal.changed`, `session.restore`, `onBeforeClose`).
   - `ctx.filter(hook, fn, { priority })` — **Waterfall** (`session.collect`, `export.collect`, `trade.riskCalc`, `scene.transform`).
   - `ctx.intercept(guard, fn)` — **Bail/Veto** (`beforeSeek`, `trade.beforeOpen`, `trade.beforeModify`, `trade.beforeClose`).
5. **Two UI Modes across 13 Slots** (`bar.left`, `bar.center`, `bar.right`, `drawer.tabs`, `journal.fields`, `journal.actions`, `settings.tabs`, `status.pills`, `export.sections`, `dock.edge.right`, `dock.rail`, `dock.tooltip`, `dock.mini`):
   - `declarative` — JSON UI tree rendered natively with TradeMetrix tokens (`< 50 KB` RAM).
   - `iframe` — CSP-isolated `<iframe sandbox="allow-scripts">` communicating via typed `postMessage` RPC.
6. **Deny-by-Default Security:** QuickJS enforces `maxMemoryMb` (`32 MB` default, `1..=512 MB` max under the `1,024 MB` adaptive Memory Governor) and `maxExecMs` (`10..=10000 ms`). Zero `fetch`, `require`, raw `fs`, or `OrderSend`. File I/O uses user-consented `fs:ask` opaque tokens.

---

## 2. Dependency & Collaboration Graph Across All 15 Plugins

```mermaid
flowchart TB
  TP["timezone-presets\nprovides: time.projector@1"]
  MC["multi-file-catalog\nprovides: data.provider@1"]
  SM["session-persistence\nprovides: session.manager@1"]
  QJ["quick-journal\nprovides: journal@1"]

  JS["jump-slots"] --> TP
  TM["target-markers"] --> TP
  SO["sessions-overlay"] --> TP
  NC["news-calendar"] --> TP
  DT["drawings-templates"] --> TP
  DT -.->|"session.collect / restore"| SM
  QJ --> TP
  QJ -.->|"session.collect / restore"| SM
  EC["export-center"] --> QJ
  CS["chart-snap"] --> QJ
  CS -.->|"export.collect"| EC
  QJ -.->|"export.collect"| EC
  HP["hotkey-profiles"] -.->|"session.collect / restore"| SM
  JS -.->|"session.collect / restore"| SM
  TM -.->|"session.collect / restore"| SM
  MC -.->|"session.collect / restore"| SM
  TP -.->|"session.collect / restore"| SM
  CD["theme-calm-dark\n(Pure --cr-* CSS, 0 JS)"]
  PT["paper-trader\nprovides: trader@1"]
  JAT["journal-addon-trader\nextends: quick-journal"]
  PT --> TP
  JAT --> QJ
  JAT -.->|"trader@1?"| PT
  JAT -.->|"export.collect"| EC
```

---

## 3. Deep Technical Breakdown of All 15 Official Plugins

### 3.1 `multi-file-catalog` (`data.provider@1` · 426 lines JS + `widget.html`)
- **Role:** Replaces the single-file `.ctf` loader with a multi-folder `.ctf` scanner and seamless **non-overlapping `StitchPlan`** across split archives (e.g., `DJI30.ctf` + `DJI30_2.ctf`), transparently surfacing data gaps (`JP225`, `NQ100`, `WTI`).
- **Permissions:** `kernel:data-provider`, `fs:ask`, `storage:own`, `ui:slots`, `hotkey:register`.
- **Hooks & Services:** Provides `data.provider@1` · commands `catalog.add-files`, `catalog.scan-folder` · `ctx.filter("session.collect")` / `ctx.on("session.restore")`.
- **Storage Keys:** `activeSymbol`, `files`, `folderEntries`.
- **How It Works & Key Edge Cases:**
  1. Uses `ctx.fs.pickOpen` / `ctx.fs.listDir` + `ctx.fs.stat` (never raw paths) so `> 4 MB` `.ctf` files aren't read into JS heap!
  2. Strips suffix patterns (`_2`, `_partN`) from the real filename returned by `stat`/`listDir` (avoiding `"archive"` collisions).
  3. Calls `ctx.kernel.registerDataProvider(...)` so Core streams each day chunk straight from disk via Rust `ctf.rs` (`< 8 MB` RAM).
  4. Handles overlap boundaries (`prev.end_day` owned by primary, continuation starts `prev.end_day + 1`) and records `CatalogGap` ranges honestly.
- **Build From Scratch:**
  1. Declare `permissions: ["kernel:data-provider", "fs:ask", "storage:own", "ui:slots"]` and `provides: ["data.provider@1"]`.
  2. Collect user-approved folder/file tokens via `ctx.fs.pickOpen` or folder scan.
  3. Group entries by normalized symbol name, sort by `(startDay ASC, endDay DESC)`, emit a `StitchPlan` array of `{ token, fromDay, toDay, digits }`.
  4. Register via `ctx.kernel.registerDataProvider(plan)` inside `ctx.effect` so disabling reverts cleanly to single-file Core replay.

---

### 3.2 `timezone-presets` (`time.projector@1` · 180 lines JS)
- **Role:** Projects Core's internal UTC clock into `NY_CLOSE_EET` (**default `UTC+2` winter / `UTC+3` summer**, matching MT5 live `4H` candles!), `AMERICA_NEW_YORK`, `EUROPE_LONDON`, `ASIA_TOKYO`, `UTC`, or `CUSTOM_OFFSET`.
- **Permissions:** `kernel:time-projector`, `time:read`, `storage:own`, `ui:slots`.
- **Hooks & Services:** Provides `time.projector@1` · `session.collect` / `session.restore` · emits `timezone.changed` so downstream plugins (`jump-slots`, `target-markers`, `quick-journal`, `news-calendar`) recompute cleanly!
- **Storage Keys:** `mode`, `customOffsetMinutes`.
- **Build From Scratch:**
  1. Declare `provides: ["time.projector@1"]` and `kernel:time-projector`.
  2. Wrap Core's built-in IANA primitive (`ctx.tz.convert(...)`) inside a projector object registered via `ctx.kernel.registerTimeProjector(...)` (remember: Core ALWAYS enforces the mandatory `error 5310` monotonic clamp underneath!).
  3. Persist `mode` in `ctx.storage` and render a declarative `bar.right` pill + `settings.tabs` selector.

---

### 3.3 `hotkey-profiles` (`349 lines JS`)
- **Role:** Rebindable keyboard shortcut presets for `Play/Pause`, `+1t`, `+1b (M5)`, speed up/down — synced directly to MT5 `CleanReplayHelper.ex5` (`hotkeys.json`) so keys work even when the MT5 chart window has focus!
- **Permissions:** `hotkey:register`, `replay:control`, `data:read`, `storage:own`, `ui:slots`.
- **Commands:** `hotkeys.play-pause`, `hotkeys.step-tick`, `hotkeys.step-bar`, `hotkeys.speed-up`, `hotkeys.speed-down`.
- **Hooks & Storage:** `ctx.on("hotkey.pressed")`, `session.collect`/`session.restore` · storage `activeProfile`, `bindings`, `bridgeBindings`.
- **Build From Scratch:**
  1. Declare `contributes.commands[]` with `defaultHotkey`.
  2. Bind each command via `ctx.command(id, fn)` calling `ctx.replay.play()`/`pause()`/`step()`/`setSpeed()`.
  3. Expose declarative `settings.tabs` UI to rebind keys, save profiles to `ctx.storage`, and update registered bindings via the host hotkey sync API.

---

### 3.4 `jump-slots` (`267 lines JS`)
- **Role:** Smart 1-click time-of-day teleport slots (`12:00`, `13:00`, `14:00` + `Next`) respecting chart timezone, skipping empty days, weekends, holidays, and data gaps.
- **Permissions:** `data:read`, `replay:control`, `time:read`, `hotkey:register`, `storage:own`, `ui:slots`.
- **Injects:** `time.projector?` (falls back gracefully to UTC if disabled!).
- **Commands:** `jump.slot-1` (`F1`), `jump.slot-2` (`F2`), `jump.slot-3` (`F3`), `jump.next` (`N`).
- **Storage Keys:** `slots`, `autoPauseOnJump`.
- **Core Rule:**
  ```js
  const minDate = targetTod > curTod ? curDate : addDays(curDate, 1);
  // Find first trading tick >= (minDate, targetTod) in active chart TZ -> ctx.replay.seekUtc(utcSec, { pauseAfter: autoPauseOnJump, bulk: true })
  ```
- **Build From Scratch:**
  1. Inject `time.projector?` to convert `(curDate, targetTod)` into UTC search start.
  2. Render `declarative` segmented buttons inside `bar.center` (`ctx.ui.render("jump-bar", ...)`).
  3. Call `ctx.replay.seekUtc(...)` with `bulk: true` (uses MT5 `10,000`-tick `CRTB` chunks at `~1.28M ticks/sec`).

---

### 3.5 `target-markers` (`255 lines JS`)
- **Role:** Pre-marks target candle times (default `14:30`) with a native MT5 `OBJ_VLINE` (`CR_PLG_target-markers_*`) + quiet Focus Bar countdown pill, **hiding `N` minutes before (`14:25`) without ever pausing replay** (`pauseOnHide: false`).
- **Permissions:** `data:read`, `chart:draw`, `time:read`, `storage:own`, `ui:slots`.
- **Hooks:** `tick.batch`, `replay.state`, `timezone.changed`, `session.collect`/`session.restore`.
- **Storage Keys:** `markers`.
- **State Machine:** `ArmedVisible` (`tod < target - hideBefore`) → `HiddenPreTarget` (`tod >= target - hideBefore`, deletes `OBJ_VLINE` + hides pill; **zero `pause()` calls!**) → `PassedDay` (`tod >= target`, re-arms next trading day).
- **Build From Scratch:**
  1. On `tick.batch`, compute current chart `tod` via `time.projector?`.
  2. Call `ctx.chart.setObject("target-markers", { id, type: "vline", timeChartSec, style: "dash" })` while `ArmedVisible`.
  3. Call `ctx.chart.deleteObject("target-markers", id)` and `ctx.ui.render("marker-pill", null)` on transition to `HiddenPreTarget`.
  4. Register cleanup in `ctx.effect(() => () => ctx.chart.clearNamespace("target-markers"))`.

---

### 3.6 `quick-journal` (`journal@1` · 362 lines JS + `widget.html`)
- **Role:** Strict **Blind Mode** quick-log trade journal (`Buy`/`Sell`, customizable setups e.g. `Setup A`/`Setup B`, `TP`/`SL`/`BE` + optional `Missed`/`Note`/`R-Multiple`). Stamps **replay date only (`YYYY-MM-DD`)** from replay clock (never PC wall clock!). Edit/delete last `N` trades preserving original date; `5s` `Ctrl+Z` undo.
- **Permissions:** `data:read`, `time:read`, `storage:own`, `hotkey:register`, `ui:slots`.
- **Provides:** `journal@1` (read interface consumed by `export-center` & `chart-snap`).
- **Hooks & Commands:** `tick.batch`, `replay.state`, `timezone.changed`, `session.collect`/`session.restore`, `export.collect` · `journal.save` (`Enter`), `journal.undo` (`Ctrl+Z`).
- **Storage Keys:** `trades`, `nextSeq`, `schema`.
- **Build From Scratch:**
  1. Store trades in `ctx.storage` as plain objects `{ id, seq, replayDate, direction, setups, result, extra }`.
  2. Never compute or send `winRate`/`tpCount`/`equity` to `widget.html` while `blindMode === true`.
  3. Expose read-only `getSnapshot()` via `ctx.provide("journal@1", ...)` and emit `ctx.emit("journal.changed")` on mutations.
  4. Render the `drawer.tabs` form inside sandboxed `widget.html` using `--cr-*` theme tokens passed by `postMessage`.

---

### 3.7 `export-center` (`408 lines JS` + `widget.html`)
- **Role:** Computes TradeMetrix-authentic KPIs and `#1A1A1A` inline SVG equity curve **strictly on explicit export**, outputting 100% offline **HTML**, **CSV**, **Markdown**, or **JSON**.
- **Permissions:** `journal:read`, `export:register`, `fs:ask`, `storage:own`, `ui:slots`.
- **Injects:** `journal@1`.
- **Hooks & Storage:** `ctx.on("journal.changed")` · storage `format`, `includeSummaryStats`, `lastExport`.
- **How It Works:**
  1. Pulls trades from `journal@1` and collects optional plugin columns/sections via `ctx.filter("export.collect", { sections: [] })` (e.g., screenshots from `chart-snap`!).
  2. HTML-escapes every user-supplied string (`escapeHtml`) to prevent XSS.
  3. Requests a save token via `ctx.fs.pickSave` and writes atomically via `ctx.fs.writeAtomic`.
- **Build From Scratch:** Inject `journal@1`, implement pure formatters for HTML/CSV/MD/JSON, keep analytics strictly inside the export pipeline (never on live HUD!).

---

### 3.8 `session-persistence` (`session.manager@1` · 359 lines JS)
- **Role:** **100% plugin-powered atomic Save / Load / Auto-Save** (`default 60s`, on trade change, on dirty flag, on `onBeforeClose`), rotating `.bak` snapshots (`keepBackups = 10`, range `1..50`), and SHA-256 checksum verification/recovery!
- **Permissions:** `data:read`, `replay:control`, `fs:ask`, `storage:own`, `ui:slots`.
- **Provides:** `session.manager@1` (zero hardcoded knowledge of other plugins!).
- **Hooks & Storage:** `journal.changed`, `session.dirty`, `onBeforeClose`, `replay.state`, `tick.batch` · storage `dirToken`, `intervalSec`, `keepBackups`, `lastSavedIso`.
- **Orchestration Protocol:**
  1. Calls `ctx.filter("session.collect", { version: 1, cursor: ctx.replay.getCursor(), plugins: {} })`.
  2. Serializes snapshot + SHA-256 digest using `ctx.fs.writeAtomic` (persisting `dirToken` via Rust `fs-grants.json` so auto-save survives restarts!).
  3. Rotates old valid snapshots (`backups/snap_*.json`) up to `keepBackups`.
  4. On load, verifies SHA-256 — if corrupted, offers one-click fallback to the newest verified `.bak`, restores Core cursor (`ctx.replay.restoreCursor`), and broadcasts `ctx.emit("session.restore", snap.plugins)`.

---

### 3.9 `drawings-templates` (`246 lines JS`)
- **Role:** Snapshots and restores all user MT5 chart objects (`OBJ_HLINE`, `OBJ_TREND`, `OBJ_RECTANGLE`, `OBJ_FIB`, etc.) converting chart-time anchors ↔ UTC epoch, plus `.tpl` chart template snapshots across restarts.
- **Permissions:** `chart:drawings`, `chart:template`, `time:read`, `storage:own`, `ui:slots`.
- **Injects:** `session.manager?`, `time.projector?`.
- **Hooks & Storage:** `session.collect` / `session.restore` · storage `lastSnapshotInfo`, `manualBackup`, `replaceAll`, `trackedTfs`.
- **Build From Scratch:** Call `ctx.chart.exportDrawings()` inside `session.collect`, normalize anchors to flat `{ type, color, style, width, time_chart_sec, price, ... }`, persist alongside `session-persistence`, and call `ctx.chart.importDrawings()` on `session.restore` (excluding `CR_PLG_*` plugin objects!).

---

### 3.10 `news-calendar` (`1,215 lines JS` + `widget.html` · Default `OFF`)
- **Role:** 12-format **offline** economic calendar importer (including **`simulator_ff_events.bin`: `92,502` events**, Forex Factory JSON/XML/CSV, MT5 `CalendarValueHistory` CSV with `1e6` scaling & `LONG_MIN` handling, Trading Economics JSON, iCalendar `.ics`, generic CSV/JSONL), compact binary `.crnews` index, and **blind `actual` masking** (`actual === null` whenever `replay_utc < event.ts_utc`!).
- **Permissions:** `data:read`, `time:read`, `chart:draw`, `storage:own`, `fs:ask`, `ui:slots`.
- **Limits:** `maxMemoryMb: 32`, `maxExecMs: 5000` (streams binary chunks instead of holding 92k JS objects in memory!).
- **Hooks & Storage:** `tick.batch`, `replay.state`, `timezone.changed` · storage `filters`.
- **Full Format Specs:** See [NEWS_CALENDAR_FORMATS.md](./research/NEWS_CALENDAR_FORMATS.md).
- **Build From Scratch:** Stream input bytes via `fs:ask`, detect format by magic/headers, normalize `(ts_utc, currency, impact_u8, title, actual, forecast, previous)`, reject truncated EOFs and HTML rate-limit pages, binary-search by `ts_utc` for live day window, and strictly blank `actual` until release time passes!

---

### 3.11 `sessions-overlay` (`116 lines JS` · Default `OFF`)
- **Role:** Quiet `Asia / London / New York` session label & countdown pill inside `status.pills`, with optional muted vertical MT5 session boundary hairlines (`CR_PLG_sessions-overlay_*`).
- **Permissions:** `data:read`, `time:read`, `chart:draw`, `storage:own`, `ui:slots`.
- **Hooks & Storage:** `tick.batch`, `replay.state` · storage `drawLines`.
- **Build From Scratch:** Map projected hour-of-day into active session windows, update declarative `status.pills`, and optionally draw/clear vertical session lines inside `ctx.effect`.

---

### 3.12 `chart-snap` (`94 lines JS` · Default `OFF`)
- **Role:** Captures MT5 PNG screenshots (`data:image/png;base64,...`) via `ctx.chart.screenshot` right from `journal.actions` and embeds them into `export-center` HTML reports via `export.collect`.
- **Permissions:** `chart:snap`, `data:read`, `storage:own`, `ui:slots`, `export:register`.
- **Injects:** `journal@1`.
- **Hooks & Storage:** `session.collect`/`session.restore`, `export.collect` · storage `chartTf`, `snaps`.
- **Build From Scratch:** Add a `declarative` button to `journal.actions`, invoke `ctx.chart.screenshot(chartTf, { width, height })`, store the returned base64 URI keyed by replay date/trade seq, and push an HTML gallery section in `ctx.filter("export.collect")`.

---

### 3.13 `theme-calm-dark` (Pure CSS · `0` lines JS · `0 B` QuickJS Heap!)
- **Role:** Complete Calm Dark visual theme implemented purely via `--cr-*` custom properties in `style.css` — proving theming works with zero JavaScript runtime!
- **Permissions:** `theme:override` only.
- **Files:** `manifest.json` + `style.css`.
- **Build From Scratch:** Set `"permissions": ["theme:override"]`, omit `"main"`, add a `style.css` overriding only `:root { --cr-bg: ...; --cr-surface: ...; --cr-ink: ...; }` (Core's CSS sanitizer strips `@import`, external `url()`, and non-`--cr-*` rules automatically!).

### 3.14 `paper-trader` (`trader@1` · Demo-Only Simulated Execution)
- **Role:** Simulated order & position engine (`OrderSend = 0` — strictly inside QuickJS/Core) providing `trader@1`, optional MT5 Canvas HUD via `setScene`, Bid/Ask or fixed spread override, round-turn commission, risk% sizing, and SL/TP rewind reconciliation.
- **Guide:** See [paper-trader.md](./plugins/paper-trader.md) and [SOCKETS.md](./SOCKETS.md).

### 3.15 `journal-addon-trader` (`extends: ["quick-journal"]`)
- **Role:** Extends `quick-journal` without modifying parent code, adding `origin` tagging (`manual`/`simulated`/`hybrid`), chart setup tagging toggle, and 3-way `Manual` / `Trade` / `Master` export buckets via `export.collect`.
- **Guide:** See [journal-addon-trader.md](./plugins/journal-addon-trader.md).

> **Note on `ctx.workers.runChunked`:** Currently implemented in `crates/plugins/src/sandbox.rs` as **synchronous cooperative slicing** on the QuickJS thread (not a background worker thread pool). Keep chunk work small so execution stays well within `maxExecMs`.

---

## 4. Quick Checklist for Building Any New CleanReplay Plugin
1. Copy `template-plugin/` → `<AppData>/CleanReplay/plugins/<your-id>/`.
2. Edit `manifest.json`: unique `id`, `"apiVersion": "2.0"`, minimal `permissions[]`, lazy `activation[]`, static `contributes`.
3. Wrap every timer, event, and MT5 chart object inside `ctx.effect(() => cleanup)`.
4. Respect Blind Mode (never show win-rate/stats on live HUD; contribute stats only inside `export.collect`).
5. Click **Reload** in **Studio → Plugins** (`< 50 ms` hot reload) and inspect heap/logs in the built-in **Plugin Inspector**.
6. Validate against `schema/plugin-manifest.schema.json` before publishing to GitHub (topic `cleanreplay-plugin`).


---

## Multi-Language Plugins & Language Packs (`contributes.locales`)

Any plugin can ship translations for its own UI inside `locales/<code>.json`, and **any standalone zero-JS plugin** can add a **brand-new language to MT5TickDesk** (for example Portuguese `pt`, Spanish `es`, or German `de`) using `contributes.locales`:

```json
{
  "id": "lang-pt",
  "name": "Portuguese Language Pack",
  "version": "1.0.0",
  "apiVersion": "2.1",
  "permissions": [],
  "contributes": {
    "locales": [
      {
        "code": "pt",
        "name": "Portuguese",
        "nativeName": "Português",
        "dir": "ltr",
        "file": "locales/pt.json"
      }
    ]
  }
}
```

`locales/pt.json` format (capped at `256 KiB`, symlink-checked):

```json
{
  "app": {
    "startNewSession": "Iniciar nova sessão",
    "loadPrevSession": "Carregar sessão anterior",
    "settings": "Configurações"
  },
  "meta": {
    "name": "Nome traduzido do plugin",
    "description": "Descrição traduzida",
    "widgets": { "widget-id": "Título" }
  },
  "strings": {
    "Save": "Salvar",
    "Cancel": "Cancelar"
  },
  "plugins": {
    "quick-journal": {
      "meta": { "name": "Diário Rápido" },
      "strings": { "Save": "Salvar", "Buy": "Compra", "Sell": "Venda" }
    }
  }
}
```

- **Priority:** A plugin's own `locales/<code>.json` overrides third-party `plugins[id]` pack entries; English/original text is the fallback.
- **Zero QuickJS overhead:** Language-pack plugins omit `main` and consume `0` JS heap.
- **Runtime API:** JS plugins can call `ctx.i18n.lang()`, `ctx.i18n.dir()`, `ctx.i18n.t(key, fallback?)`, and listen to `ctx.on("language.changed", ({ lang, dir }) => ...)`.
- **Iframe widgets:** Receive `{ type: "cr:i18n", lang, dir, strings }` automatically on load and language switch.
