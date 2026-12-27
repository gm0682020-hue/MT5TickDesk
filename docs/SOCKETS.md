# MT5TickDesk Bidirectional Socket Architecture (v3.0.0 / Kernel v4)

MT5TickDesk separates **core replay fidelity**, **sandboxed plugins**, and **MT5 chart rendering** using neutral, capability-gated **sockets**. Plugins never patch the Rust core or `.ex5` binaries; they attach to declared sockets and are cleaned up automatically via `generation_id` when disabled, reloaded, uninstalled, or disconnected.

> **Hard Safety Boundary:** `MT5TickDesk.mq5` contains **zero `OrderSend` calls** (`OrderSend = 0`). Simulated trading (`paper-trader` / `trader@1`) runs exclusively inside the sandboxed plugin/Core layer and warns users to attach MT5TickDesk to a **MetaQuotes Demo** account.

---

## 1. Plugin ⇄ Plugin Sockets

| Mechanism | Declaration | Contract |
|---|---|---|
| **Service Provide / Inject** | `"provides": ["snap@1"]`, `"inject": ["journal@1?", "trader@1?"]` | Cordis-style DI with optional (`?`) and semver-major resolution; Kahn topological load order |
| **Add-On Extension** | `"extends": ["quick-journal"]` | Validates target IDs, forbids self-extension, orders parent before child when both are installed, never patches parent code |
| **Action Hooks** | `ctx.on(event, fn)` | Non-blocking fan-out: `tick.batch`, `replay.state`, `before.jump`, `after.jump`, `hotkeys.changed`, `workspace.saveChanged`, `chart.viewportChanged`, `chart.pointerClick`, `chart.pointerHover`, `chart.objectDragged`, `chart.objectDeleted`, `chart.closed`, `chart.templateApplied`, `symbol.specUpdated`, `account.infoUpdated`, `scene.action`, `trade.opened`, `trade.modified`, `trade.closed`, `snap.captureMeta` |
| **Intercept Hooks (Veto)** | `ctx.intercept(guard, fn)` | Returns `Continue` or `Cancel(reason)`: `beforeSeek`, `trade.beforeOpen`, `trade.beforeModify`, `trade.beforeClose` |
| **Filter Hooks (Transform)** | `ctx.filter(hook, priority, fn)` | Deterministic pipeline by ascending priority: `session.collect`, `export.collect`, `trade.riskCalc`, `scene.transform` |

### Official Service Buses
- **`snap@1` (`chart-snap`):** `capture`, `registerContributor`, `attachMeta`, `getSnap({ blindMode })`, `queryMatrix`. Separates fast capture (`T0`: raw PNG + immutable JSON sidecar containing `viewport_calibration` & `blind_ctx`) from lazy render (`T1`: vector-crisp matrix, entry/exit comparison, Contact Sheet). Also emits `snap.captureMeta` when a snapshot is saved so plugins can attach metadata or react to captures.
- **`trader@1` (`paper-trader`):** Simulated positions/orders with raw Bid/Ask or custom fixed spread override, zero-spread support, configurable commission, MetaQuotes Demo lock when `accountInfo().trade_mode === "real"`, and **selectable Trade Bar mode** (`canvas` inside MT5 `OBJ_BITMAP_LABEL` vs `webview` floating bar).
- **`journal@1` (`quick-journal` + `journal-addon-trader`):** Manual keyboard FSM (`1/2`, `Q/W/E/R`, `A/S/D`, `Enter`) + add-on origin tagging (`manual` / `simulated` / `hybrid`), optional chart setup toggle, and 3-way export (`Manual` / `Trade` / `Master`).

---

## 2. Plugin ⇄ Core Sockets (`HostApi`)

| JS API | Permission Gate | Purpose |
|---|---|---|
| `ctx.chart.setObject` / `deleteObject` / `clearNamespace` | `chart:draw` | Legacy/native MT5 primitives (`CR_PLG_<CRC32:08X>_<id>`, strictly `<= 63` chars) |
| `ctx.chart.setScene(scene)` | `scene:render` or `chart:draw` | Atomic declarative scene graph per plugin namespace (max `256` primitives, accepts `SceneRender` or legacy `ChartDraw`, `generation_id`-tracked, `layer_mask`: bit `0` = world overlay, bit `1` = screen-space HUD) |
| `ctx.chart.viewport()` | `chart:telemetry` | Latest `ChartViewportPayload` (`time_left/right`, `price_min/max`, `width_px/height_px`, `dpi_scale`) |
| `ctx.chart.symbolSpec()` | `symbol:spec` | Latest `SymbolSpecPayload` (`contract_size`, `tick_value`, `volume_min/max/step`, `stops_level`) |
| `ctx.chart.accountInfo()` | `account:read` | Latest `AccountInfoPayload` (`trade_mode`: `demo` / `contest` / `real`, balance, leverage, currency) |
| `ctx.chart.applyTemplate(tf, bytes)` | `chart:template` | **Sanitized in Rust** (`sanitize_mt5_template`): strips `<expert>...</expert>`, sets `allow_dll=0`, removes custom `.ex5`/`.dll` `<indicator>` blocks except `CleanReplayHelper` |
| `ctx.workspace.saveSnapshotPng(name, bytes)` | `chart:snap` | Saves lossless PNG directly into `<active_session>/snapshots/` |
| `ctx.workspace.saveSnapshotMeta(id, meta)` / `readSnapshotMeta(id)` / `listSnapshots()` | `chart:snap` | Persists & reads `ReplayMoment` sidecar JSON (`viewport_calibration`, blind aliases, plugin metadata) |

---

## 3. Plugin ⇄ MT5 Sockets (`crates/bridge/src/protocol.rs`)

### Commands (Rust → MT5, `cmds/cmd_<seq>.json`)
- Existing: `ping`, `init_symbol`, `reset_symbol`, `load_batch`, `open_chart`, `set_object`, `delete_object`, `clear_namespace`, `set_hotkeys`, `export_drawings`, `import_drawings`, `save_template`, `apply_template`, `capture_screenshot`, `shutdown`.
- Kernel v4: **`set_scene`**, **`clear_all_plugin_scenes`**, **`query_chart_state`**, **`query_symbol_spec`**, **`upload_sprite`**.

### Events (MT5 → Rust, `evts/evt_<seq>.json`)
- Existing: `ack`, `hotkey`, `heartbeat`, `drawings_ready`, `template_ready`, `screenshot_ready`, `error`.
- Kernel v4: **`chart_viewport`**, **`pointer_event`**, **`object_changed`**, **`chart_lifecycle`**, **`symbol_spec`**, **`account_info`**, **`scene_action`**.

### Reliability & Cleanup Guarantees
- `CR_PLG_<CRC32:08X>_<id>` naming matches byte-for-byte between Rust (`mt5_plugin_object_name`) and MQL5 (`CrMakePluginObjName`).
- Disabling/uninstalling a plugin emits `clear_namespace`; EA restart emits `clear_all_plugin_scenes`, resets `last_account_info`/`last_viewport`/`last_symbol_spec`, re-sends `init_symbol`/`set_hotkeys`/`query_symbol_spec`, re-pushes cached plugin scenes, and fires `scene.reset`.
- Session folders are created immediately on `replay_start_simulation` (`create_new_session = true`); deleting a session always prompts whether to delete screenshots or move them to `<workspace>/archived_snapshots/`.
- Compatibility notes: `ctx.provide` gates on `manifest.provides` (so lightweight providers declaring `provides: ["..."]` without `service:provide` continue working), and `ctx.trace.span` is available as low-risk telemetry without requiring `trace:write`.
