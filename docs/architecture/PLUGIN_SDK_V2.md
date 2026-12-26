# CleanReplay Plugin SDK v2 — Complete Specification

> **Inspiration:** Synthesizes **DeepSeek Harness (`Cordis`)** spatiotemporal composability (`provide` / `inject` / `effect`), **VS Code** static manifests & lazy activation, **Obsidian** 2-file DX, **Figma** sandbox+iframe RPC, **Raycast** declarative UI, and **Tapable/WordPress** `on`/`filter`/`intercept` hooks.  
> **Runtime:** `rquickjs 0.9.0` (verified on VS 2026 in Phase 0, `QUICKJS_OK val=42`) + declarative renderer + CSP-sandboxed `iframe`.  
> **API Version:** `2.0-design` (specification only — no code started).

---

## 1. Zero-Ceremony Developer Experience (15-Line Working Plugin)

A complete working plugin needs **zero build step** — just a folder inside `<AppData>/CleanReplay/plugins/my-hello/`:

`manifest.json`:
```json
{
  "id": "session-counter-pill",
  "name": "Tick Rate Pill",
  "version": "1.0.0",
  "apiVersion": "2.0",
  "permissions": ["data:read", "ui:slots"],
  "activation": ["onSessionOpen"],
  "main": "index.js",
  "contributes": {
    "ui": [{ "id": "pill", "slot": "bar.right", "mode": "declarative", "title": "Ticks/s" }]
  }
}
```

`index.js`:
```js
export default function apply(ctx) {
  let count = 0;
  ctx.ui.render("pill", { kind: "badge", text: "0 t/s" });

  // Tracked automatically — removed cleanly on disable or hot-reload!
  ctx.on("tick.batch", (batch) => { count += batch.count; });

  ctx.effect(() => {
    const id = ctx.setInterval(() => {
      ctx.ui.render("pill", { kind: "badge", text: `${count} t/s` });
      count = 0;
    }, 1000);
    return () => ctx.clearInterval(id); // LIFO automatic disposer!
  });
}
```
> **Note:** No bundler, no `onunload()` leak risk, no DOM hacking, full autocomplete via distributed `mt5tickdesk-sdk.d.ts`!

---

## 2. Manifest Specification v2 (`manifest.json`)

```json
{
  "id": "quick-journal",
  "name": "Quick Journal",
  "version": "1.0.0",
  "apiVersion": "2.0",
  "description": "Blind quick-log trade journal stamped with replay date only.",
  "author": "CleanReplay Official",
  "permissions": ["data:read", "time:read", "storage:own", "ui:slots", "hotkey:register"],
  "activation": ["onStartup", "onCommand:journal.open", "onSlot:drawer.tabs"],
  "provides": ["journal@1"],
  "inject": ["time.projector?"],
  "main": "index.js",
  "theme": "style.css",
  "limits": { "maxMemoryMb": 8, "maxExecMs": 250 },
  "contributes": {
    "commands": [{ "id": "journal.save", "title": "Save Trade", "defaultHotkey": "Enter" }],
    "ui": [
      { "id": "drawer", "slot": "drawer.tabs", "mode": "iframe", "entry": "widget.html", "title": "Journal" },
      { "id": "toggle", "slot": "bar.right", "mode": "declarative", "title": "Journal" }
    ],
    "settingsSchema": { "type": "object", "properties": {} }
  }
}
```

### Key Manifest Features
- **`provides`:** Versioned service contracts (`"journal@1"`, `"data.provider@1"`, `"time.projector@1"`, `"session.manager@1"`).
- **`inject`:** Required (`"journal@1"`) or optional (`"time.projector?"`) dependencies. Kernel builds a **topological DAG** and rejects circular dependencies with a clear error message — plugins **never** break from random load order!
- **`activation`:** Lazy triggers (`onStartup`, `onSessionOpen`, `onCommand:<id>`, `onSlot:<slot>`, `onEvent:<name>`). Unneeded plugins consume **`0 MB`** QuickJS RAM.
- **`contributes`:** Parsed **statically without executing JS** (VS Code pattern) so CleanReplay populates buttons, commands, hotkey lists, theme CSS, and settings tabs instantly.

---

## 3. Core Context API (`ctx` — Cordis-Style Proxy)

| Category | API | Pattern | Permission |
|---|---|---|---|
| **Spatial DI** | `ctx.provide(name, api)` / `ctx.inject(name)` / `ctx.has(name)` | Cordis reactive registry | none (manifest declared) |
| **Temporal Cleanup** | `ctx.effect(fn)` (returns disposer, runs LIFO on unload/reload) | Cordis / Obsidian | none |
| **3 Hook Primitives** | `ctx.on(evt, fn)` (action) · `ctx.filter(hook, fn, {priority})` (waterfall) · `ctx.intercept(guard, fn)` (bail/veto) | WordPress / Tapable | per-event gate |
| **Replay Primitives** | `ctx.replay.state()` · `ctx.replay.play()` · `ctx.replay.pause()` · `ctx.replay.setSpeed(x)` · `ctx.replay.step(n)` · `ctx.replay.seekUtc(sec, opts)` · `ctx.replay.getCursor()` · `ctx.replay.restoreCursor(cur)` | Microkernel dumb verbs | `data:read` / `replay:control` |
| **MT5 Chart Primitives** | `ctx.chart.setObject(ns, obj)` · `ctx.chart.deleteObject(ns, id)` · `ctx.chart.clearNamespace(ns)` · `ctx.chart.exportDrawings()` · `ctx.chart.importDrawings(data)` · `ctx.chart.saveTemplate(tf)` · `ctx.chart.applyTemplate(tf, bytes)` · `ctx.chart.screenshot(tf, opts)` | Namespaced `CR_PLG_<id>_*` auto-cleared on unload! | `chart:draw` / `chart:drawings` / `chart:template` / `chart:snap` |
| **Data & Time Seams** | `ctx.kernel.registerDataProvider(provider)` · `ctx.kernel.registerTimeProjector(proj)` | Swappable microkernel seams | `kernel:data-provider` / `kernel:time-projector` |
| **UI & Commands** | `ctx.ui.render(widgetId, spec)` · `ctx.ui.post(widgetId, msg)` · `ctx.ui.onMessage(widgetId, fn)` · `ctx.command(id, fn)` · `ctx.notice(text)` | Raycast declarative + Figma iframe RPC | `ui:slots` / `hotkey:register` |
| **Managed Persistence** | `ctx.storage.get(k)` / `ctx.storage.set(k, v)` · `ctx.fs.pickOpen(filters)` · `ctx.fs.pickSave(name)` · `ctx.fs.readPicked(token)` · `ctx.fs.writeAtomic(token, bytes)` | VS Code Memento + user-consented file tokens | `storage:own` / `fs:ask` |
| **Timers (Tracked)** | `ctx.setTimeout(fn, ms)` · `ctx.setInterval(fn, ms)` | Auto-cleared on unload | none |

---

## 4. Inter-Plugin Composition Flow (Zero Hardcoded Names!)

Look how **`session-persistence`** saves & restores **ALL** plugins without knowing any of them exist:

```mermaid
sequenceDiagram
  participant SM as session-persistence plugin
  participant K as Core Plugin Kernel
  participant J as quick-journal plugin
  participant D as drawings-templates plugin
  participant M as target-markers plugin

  Note over J,M: On activation, plugins call ctx.provide / ctx.on("session.collect")
  SM->>K: ctx.filter("session.collect", { cursor, plugins: {} })
  K->>J: collect -> writes state.plugins["quick-journal"] = { trades: [...] }
  K->>D: collect -> writes state.plugins["drawings-templates"] = { drawings, tpls }
  K->>M: collect -> writes state.plugins["target-markers"] = { markers: [...] }
  K-->>SM: Complete snapshot object
  SM->>K: ctx.fs.writeAtomic(sessionToken, bytes + backups + SHA-256)

  Note over SM,M: On Resume / Load
  SM->>SM: Verify SHA-256 (fallback to newest valid .bak on mismatch!)
  SM->>K: ctx.replay.restoreCursor(snap.cursor)
  SM->>K: ctx.emit("session.restore", snap.plugins)
  K->>J: restore trades (preserves original replay_date!)
  K->>D: restore MT5 drawings & .tpl
  K->>M: restore markers
```

- **Same pattern powers `export-center`:** `export-center` calls `ctx.filter("export.collect", { sections: [] })` → `quick-journal`, `chart-snap`, and any third-party plugin can contribute custom tables/columns/HTML sections cleanly!
- **Same pattern powers `multi-file-catalog`:** plugs into `ctx.kernel.registerDataProvider(...)` to replace single-file `.ctf` reading with seamless multi-folder stitched playback!
- **Same pattern powers `timezone-presets`:** plugs into `ctx.kernel.registerTimeProjector(...)` to project internal UTC into `NY_CLOSE_EET` (`UTC+2/+3`), `America/New_York`, etc. (while Core still enforces the mandatory `error 5310` monotonic clamp underneath!).

---

## 5. Lifecycle, Hot Reload & Fault Isolation

```mermaid
stateDiagram-v2
  [*] --> Discovered: Scan plugins/ folder
  Discovered --> Validated: JSON Schema + DAG cycle check
  Validated --> Invalid: Bad manifest / cycle / apiVersion mismatch
  Validated --> Registered: Register static contributes & CSS (0 JS RAM!)
  Registered --> Activating: Activation trigger fired + inject deps ready
  Activating --> Active: apply(ctx) succeeds
  Active --> Suspending: Disable / Reload / Required dependency unloaded
  Suspending --> Registered: Run all ctx.effect disposers LIFO\nClear CR_PLG_id_* objects & UI slots
  Active --> Faulted: Exception / timeout (>250ms) / OOM (>8MB)
  Faulted --> Suspending: Safe teardown (Core replay stays 100% alive!)
```

### Developer Tools Built Into Plugin Manager UI (`Settings → Plugins`)
- Toggle plugins ON/OFF live; **1-click Hot Reload** (`< 50 ms`).
- **Live Inspector:** Shows `provides`, `inject` status, granted permissions badge, active hooks count, QuickJS heap used (`e.g. 1.2 MB / 8 MB`), last error stack trace, and `Clear Console`.
- **No Trust Shortcuts:** `replay:control`, `fs:ask`, `chart:drawings`, and `kernel:*` display a clear capability warning before enabling any third-party community plugin.

---

## 6. Security Model (Strict Deny-by-Default)
- **QuickJS VM:** NO `fetch`, NO `XMLHttpRequest`, NO `require("fs")`, NO `child_process`, NO ambient globals outside `ctx`.
- **UI `iframe`:** `sandbox="allow-scripts"` (NO `allow-same-origin`, NO `allow-top-navigation`, NO `allow-popups`), CSP: `default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'none';`.
- **Theme CSS Sanitizer (`style.css`):** Whitelist `--cr-*` custom properties only; strips `@import`, `url(http...)`, raw selectors outside `:root` / `.cr-theme`.
- **Chart Object Namespacing:** A plugin may ONLY create/delete objects prefixed `CR_PLG_<plugin_id>_*` (cannot touch user drawings unless it explicitly declares `chart:drawings` permission!).
- **Core Invariant Override Lock:** Plugins **cannot** bypass MT5 `error 5310` guard, `60B MqlTick` encoding, `OrderSend` ban, or RAM hard limits.
