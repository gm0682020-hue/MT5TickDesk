# CleanReplay — Main System Architecture (Microkernel + Plugin Ecosystem)

> **Version:** `3.0.0` (Implemented — MT5TickDesk Microkernel + 15 Official Plugins)  
> **Confirmed Paradigm:** **Ultra-Minimal Replay Microkernel** + **Cordis-Inspired Plugin SDK v2 (`Kernel v4` sockets)** + **15 Official Standalone Plugins** (`official-plugins/`)  
> **Confirmed Stack:** `Rust + Tauri v2` (`WebView2` on Win 10/11, `WebKitGTK` on Linux) · `QuickJS (rquickjs)` + Declarative & Sandboxed `iframe` UI Slots · Atomic File Mailbox (`OrderSend = 0`; optional `shell32.dll::ShellExecuteW` ONLY for auto-launch) · Thin `MQL5` Bridge (`Custom Symbol`)  
> **Hard Constraints:** Native MT5 charts · Lossless raw tick replay · **≤ 300 MB total RAM** · Win 10/11 + Linux (Wine/Bottles) · Crisp Light base (`Calm Dark` = official plugin!) · 1-click installer

---

## 1. Documentation Map (Architecture Hierarchy)

| Tier | Document | Scope |
|---|---|---|
| **Main** | `docs/architecture/MAIN_ARCHITECTURE.md` *(you are here)* | Microkernel + 15 official plugins, seams, invariants, RAM budget, failure modes |
| **Plugin SDK v2** | [PLUGIN_SDK_V2.md](./PLUGIN_SDK_V2.md) | `ctx.provide/inject/effect`, 3 hook types, manifest v2, `session.collect`, security |
| **Plugin Research** | [PLUGIN_ARCHITECTURE_BENCHMARK.md](../research/PLUGIN_ARCHITECTURE_BENCHMARK.md) | Benchmark of 11 systems including **DeepSeek Harness (`Cordis`)**, VS Code, Obsidian, Figma, Zed, Raycast, Grafana, Backstage, Blender, Neovim, Tapable/Pluggy |
| **Baseline (Verified)** | Live MT5 `6410` | `60B MqlTick`, `future_vline`, `7.79 ms/10k`, toolchain |
| **UI & News Research** | [DESIGN_SYSTEM.md](../ui/DESIGN_SYSTEM.md) · [NEWS_CALENDAR_FORMATS.md](../research/NEWS_CALENDAR_FORMATS.md) | TradeMetrix-authentic tokens, anti-AI-slop rules, 12 economic calendar formats |
| **Phase 1 Sub** | [phase1-core-and-bridge/SUB_ARCHITECTURE.md](./phase1-core-and-bridge/SUB_ARCHITECTURE.md) | Irreducible Rust microkernel (`crates/core`), `crates/bridge`, `crates/plugins` specs |
| └─ Modules 1.1–1.5 | [ctf & catalog](./phase1-core-and-bridge/modules/01-ctf-and-catalog.md) · [tz & replay](./phase1-core-and-bridge/modules/02-timezone-and-replay.md) · [session/journal/export](./phase1-core-and-bridge/modules/03-session-journal-export.md) · [calendar](./phase1-core-and-bridge/modules/04-calendar-engine.md) · [bridge & schemas](./phase1-core-and-bridge/modules/05-bridge-and-schemas.md) | Module designs (notes which pieces are Core primitives vs Official Plugin specs) |
| **Phase 2 Sub** | [phase2-mt5-bridge/SUB_ARCHITECTURE.md](./phase2-mt5-bridge/SUB_ARCHITECTURE.md) | Thin `MQL5` bridge (`EA + Helper Indicator`) exposing dumb chart/hotkey primitives |
| └─ Modules 2.1–2.2 | [CleanReplayBridge](./phase2-mt5-bridge/modules/01-bridge-ea.md) · [CleanReplayHelper](./phase2-mt5-bridge/modules/02-chart-helper-indicator.md) | Command dispatch, `CustomTicksAdd`, namespaced objects, hotkeys, drawing/template IO |
| **Phase 3 Sub** | [phase3-desktop-ui-plugins/SUB_ARCHITECTURE.md](./phase3-desktop-ui-plugins/SUB_ARCHITECTURE.md) | Tauri v2 minimal shell (`Crisp Light` + Win32 Anchor) + Plugin Host + Official Plugin Pack |
| └─ Modules 3.1–3.3 | [shell & ui](./phase3-desktop-ui-plugins/modules/01-tauri-shell-and-ui.md) · [plugin runtime & slots](./phase3-desktop-ui-plugins/modules/02-plugin-runtime-and-slots.md) · [official plugin pack](./phase3-desktop-ui-plugins/modules/03-builtin-plugins-and-news.md) | Core shell + complete catalog of all **15 official plugins** + `template-plugin` |
| **Phase 4 Sub** | [phase4-packaging-distribution/SUB_ARCHITECTURE.md](./phase4-packaging-distribution/SUB_ARCHITECTURE.md) | Installer bundling Core + selectable Official Plugins pack (Win NSIS + Linux AppImage/deb) |
| └─ Modules 4.1–4.2 | [windows installer](./phase4-packaging-distribution/modules/01-windows-installer.md) · [linux & ci](./phase4-packaging-distribution/modules/02-linux-and-ci.md) | `hooks.nsh`, Wayland/NVIDIA wrapper, Wine `install-mt5.sh`, GitHub Actions CI |

---

## 2. Full Microkernel System Architecture

**Key Rule:** *"Dumb Primitives in Core, Smart Features in Official Plugins."*  
Item 16 (`Win32 Owner Anchor / Always-on-Top / Focus collapse`) stays in Core by explicit user choice; **every single other feature** ships as a standalone plugin using the public **Plugin SDK v2**.

```mermaid
flowchart TB
  subgraph MT5SIDE["MetaTrader 5 Terminal (Native Charts — Win 10/11 or Linux Wine)"]
    CH["Native Charts (RPL_SYMBOL)\nM1 / M5 / M15 / H1 / H4 / D1"]
    EA["CleanReplayBridge.ex5\nMailbox · CustomSymbol · CustomTicksAdd\nTemplates · Screenshots"]
    HLP["CleanReplayHelper.ex5\nRaw Hotkey Forward · Namespaced Objects\nDrawing Snapshot/Restore"]
    EA --> CH
    HLP --> CH
    HLP -->|"EventChartCustom"| EA
  end

  MBOX["Common/Files/CleanReplay/\ncmd.json · evt.json · state.json · batches/ · drawings/ · templates/"]

  subgraph KERNEL["CleanReplay Microkernel (Minimal Core — Zero Feature Bloat)"]
    UI["Barebones Single WebView (Crisp Light)\nPlay/Pause · Speed · Step · UTC Clock\nOpen .ctf · Plugins · Focus · Win32 Anchor"]
    SHELL["src-tauri Shell\nSingle Instance · MemoryUsageLevel::Low\nWin32 SetWindowLongPtr (Item 16)"]
    ENG["Pure Replay Core (crates/core)\nSingle .ctf Reader · Lossless Pacer\nUTC Kernel · Error 5310 Monotonic Guard\nDumb Primitives (seek / chart / fs:ask)"]
    BR["crates/bridge\n60B MqlTick Writer · Atomic Mailbox"]
    PK["Plugin Kernel (crates/plugins)\nCordis DI (provide/inject/effect)\nStatic Manifests · Lazy Activation\nQuickJS Pool · 9 UI Slots · Theme Sanitizer"]
    UI <--> SHELL <--> ENG
    SHELL <--> PK
    PK <-->|"Capability-gated primitives"| ENG
    ENG <--> BR
  end

  subgraph OFFICIAL["Official Standalone Plugins Pack (official-plugins/ — 15 Plugins!)"]
    direction LR
    P1["multi-file-catalog\n(data.provider@1)"]
    P2["timezone-presets\n(time.projector@1)"]
    P3["hotkey-profiles\n(hotkey mapping)"]
    P4["jump-slots\n(12/13/14 + Next)"]
    P5["target-markers\n(14:30, -5m non-pause)"]
    P6["quick-journal\n(journal@1 · Blind)"]
    P7["export-center\n(HTML/CSV/MD/JSON)"]
    P8["session-persistence\n(FULL Save/Load/.bak/SHA)"]
    P9["drawings-templates\n(MT5 lines & .tpl)"]
    P10["news-calendar\n(12 formats · Blind actual)"]
    P11["sessions-overlay\n(Asia/London/NY)"]
    P12["chart-snap\n(Trade screenshots)"]
    P13["theme-calm-dark\n(--cr-* CSS pack)"]
    P14["paper-trader\n(trader@1 · Demo-only)"]
    P15["journal-addon-trader\n(3-way export bridge)"]
  end

  BR <--> MBOX <--> EA
  OFFICIAL <-->|"Public Plugin SDK v2 ONLY!"| PK
```

---

## 3. Core Microkernel vs Official Plugins Boundary

| Component | Lives In | Why? |
|---|---|---|
| Single `.ctf` lossless tick streaming (`O(1)` seek) | **Core** | Irreducible input needed to replay ticks |
| Playback loop (`Play/Pause/Speed/+1t/+1b`) + `seekTo(utc)` | **Core** | The app itself *is* replay |
| `UTC` clock kernel + mandatory **`DST error 5310` guard** | **Core** | Hard MT5 safety invariant |
| `60B MqlTick` encoder + Atomic file mailbox + `CustomSymbol` (`OrderSend = 0`; optional `ShellExecuteW` auto-launch only) | **Core / MT5 Bridge** | Verified MT5 wire contract |
| Dumb chart/hotkey primitives (`setObject`, `exportDrawings`, `saveTemplate`, `screenshot`, `onHotkey`) | **Core / MT5 Bridge** | Required seams so plugins can stay decoupled |
| `Plugin Kernel` (`provide/inject/effect`, `QuickJS`, UI slots, permissions, inspector) | **Core** | Enables the entire plugin architecture |
| Base `Crisp Light` Focus Bar + **`Focus` collapse + `Win32 Anchor / Always-on-Top` (Item 16)** | **Core** | Minimal OS window behavior (explicitly kept in Core) |
| **Session Save / Load / Auto-Save / `.bak` / SHA-256** | **Plugin (`session-persistence`)** | Orchestrates Core cursor + all `session.collect` plugins! |
| **MT5 Drawings & `.tpl` Backup** | **Plugin (`drawings-templates`)** | Registers as `session.collect` participant |
| **Multi-Folder `.ctf` Catalog + `StitchPlan` + Gaps** | **Plugin (`multi-file-catalog`)** | Registers `data.provider@1` seam |
| **Timezone Presets UI (`NY-Close`, `New York`, `London`, `Custom`)** | **Plugin (`timezone-presets`)** | Registers `time.projector@1` seam (Core still clamps `5310`) |
| **Custom Hotkey Mapping & Presets** | **Plugin (`hotkey-profiles`)** | Consumes Core's raw `onHotkey` primitive |
| **Smart Teleport / Jump Slots (`12/13/14` + `Next`)** | **Plugin (`jump-slots`)** | Calls `ctx.replay.seekUtc()` |
| **Pre-Marked Target Candle (`14:30`, hides at `14:25`)** | **Plugin (`target-markers`)** | Calls `ctx.chart.setObject` / `deleteObject` (non-pausing!) |
| **Blind Quick Journal (`Buy/Sell`, setups, `TP/SL/BE`, last `N`)** | **Plugin (`quick-journal`)** | Provides `journal@1`, registers `session.collect` |
| **Standalone HTML / CSV / MD / JSON Export** | **Plugin (`export-center`)** | Aggregates `export.collect` (stats revealed ONLY here!) |
| **Multi-Format News Calendar (Offline, Blind `actual`)** | **Plugin (`news-calendar`)** | Default `OFF` |
| **Sessions Overlay (`Asia/London/NY`)** | **Plugin (`sessions-overlay`)** | Default `OFF` |
| **Chart Snap (Screenshots)** | **Plugin (`chart-snap`)** | Default `OFF`; plugs into `journal` & `export` |
| **Calm Dark Theme** | **Plugin (`theme-calm-dark`)** | Pure `--cr-*` CSS override example |
| **Future Community Examples** (`data-importers`, `paper-trading`) | **Optional Plugins** | Demonstrates extensibility beyond defaults |

---

## 4. Non-Negotiable Core Invariants

1. **Zero Hardcoded Plugins in Core:** Deleting every folder inside `plugins/` leaves a clean, working raw `.ctf` MT5 replay strip (no errors, no broken menus).
2. **True Dogfooding Guarantee:** Official plugins receive **zero private APIs** — they use the exact same `manifest.json` + `Plugin SDK v2` documented for community authors.
3. **Symmetric LIFO Teardown (`ctx.effect`):** Disabling/reloading any plugin removes all its listeners, timers, `CR_PLG_<id>_*` chart objects, services, and UI widgets with zero memory or state leaks.
4. **Exact `60`-Byte `MqlTick` + `5310` Guard:** Enforced below all plugins in `crates/bridge` & `crates/core`.
5. **Lossless Raw Replay:** Never drops duplicate `time_msc` or flat quotes.
6. **RAM Ceiling `≤ 300 MB`:** Barebones Core targets **`~55–80 MB`**; Core + all 12 active official plugins (News ON) targets **`~120–195 MB`**, strictly under **`300 MB`**.
7. **Zero Broker Side Effects & 100% Offline:** No `OrderSend`, no network APIs granted to QuickJS/iframes, no external font CDNs.

---

## 5. RAM Budget Allocation (Microkernel Reality)

| Layer | Barebones Core (0 Plugins) | Full Official Pack Active | Hard Cap |
|---|---|---|---|
| **Single WebView (`Crisp Light`)** | `40–60 MB` | `75–115 MB` | `155 MB` |
| **Rust Core + Bridge + Tauri Shell** | `10–14 MB` | `15–22 MB` | `35 MB` |
| **`.ctf` Stream Buffer** | `2–6 MB` | `4–8 MB` | `16 MB` |
| **QuickJS Runtime Pool (Lazy!)** | `0 MB` | `8–28 MB` (`~1–2 MB`/active plugin; `0 MB` lazy) | `56 MB` |
| **Plugin UI (`declarative` + rare `iframe`)** | `0 MB` | `4–12 MB` | `20 MB` |
| **Safety Headroom** | — | — | `18 MB` |
| **TOTAL** | **`~52–80 MB`** | **`~106–185 MB`** | **`300 MB`** |

---

## 6. Phased Delivery Gate Summary
- **Phase 0 (✅ COMPLETE):** Toolchain, 25 `.ctf` audit, `simulator_ff_events.bin`, live MT5 `6410` probes (`60B MqlTick`, `future_vline`, `7.79 ms/10k`, `0.75 ms` atomic UTF-8 mailbox).
- **Phase 1 (Docs Ready → Await Go):** Pure Rust **Microkernel** (`crates/core` minimal replay + dumb seams), `crates/bridge` (`60B` tick + mailbox), and `crates/plugins` (**Plugin SDK v2 kernel**: manifest v2, DAG validator, Cordis `provide/inject/effect`, `rquickjs` sandbox, permissions, tests!).
- **Phase 2 (Docs Ready):** Thin MQL5 layer (`CleanReplayBridge.mq5` + `CleanReplayHelper.mq5`) with namespaced `CR_PLG_*` object API & raw hotkey forwarding.
- **Phase 3 (Implemented):** Minimal Tauri v2 shell (`Crisp Light` + `Focus` + `Win32 Anchor` Item 16) + Plugin Manager/Inspector + **15 Official Standalone Plugins** (`official-plugins/`). RAM soak test `≤ 300 MB` + TradeMetrix visual audit.
- **Phase 4 (Docs Ready):** Windows NSIS `.exe` (`hooks.nsh` + selectable Official Plugins pack), Linux `.AppImage`/`.deb` + `install-mt5.sh`, GitHub Actions CI, `template-plugin/`, Persian Quick-Start.
