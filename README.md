<div align="center">

# MT5TickDesk

**English** · [فارسی (Persian)](./README.fa.md)

**Lossless, offline, tick-by-tick chart replay & blind backtesting microkernel for MetaTrader 5.**  
Native MT5 `Custom Symbol` charts (`RPL_<SYMBOL>`) · Plugin Kernel v3 (`rquickjs`) · **13 MIT-licensed `.mtdplug` plugins** · `~212 MB` live RAM (`<= 1 GB` adaptive governor) · Windows 10/11 & Linux (Wine)

[![Release v2.1.0](https://img.shields.io/badge/release-v2.1.0-171717?style=flat-square)](https://github.com/gm0682020-hue/MT5TickDesk/releases/tag/v2.1.0)
[![Core License: PolyForm NC 1.0.0](https://img.shields.io/badge/core-PolyForm%20NC%201.0.0-4B5563?style=flat-square)](./LICENSE)
[![Plugins License: MIT](https://img.shields.io/badge/plugins%20%26%20SDK-MIT-047857?style=flat-square)](./crates/plugins/LICENSE)
[![Platform: Windows 10/11 | Linux](https://img.shields.io/badge/platform-Windows%2010%2F11%20%7C%20Linux-111827?style=flat-square)](#quick-start)
[![Zero OrderSend](https://img.shields.io/badge/trading%20calls-Zero%20OrderSend-047857?style=flat-square)](./SECURITY.md)

![MT5TickDesk — Offline tick-by-tick replay and blind backtesting companion for MetaTrader 5](./docs/brand/social-preview.png)

[Quick Start](#quick-start) · [Screenshots](#screenshots) · [Why MT5TickDesk](#why-mt5tickdesk) · [Architecture](#architecture) · [13 Official Plugins](#13-official-plugins-mit) · [FAQ](#faq) · [Dual License](#licensing-dual-license-boundary)

</div>

---

## Overview

**MT5TickDesk** *(internal engine codename: `cleanreplay`)* is a free, offline-first alternative to legacy closed-source MetaTrader 5 simulators (such as Soft4FX-style replay workflows). It replays raw historical `.ctf` tick archives directly onto native MetaTrader 5 **Custom Symbol** charts (`RPL_<SYMBOL>`) — keeping your own indicators, `.tpl` templates, chart colors, and drawings natively inside MT5.

- **Pure Microkernel:** Core handles lossless `.ctf` tick streaming, DST-aware timezone projection with MT5 error `5310` monotonic guarding, exact `60`-byte `MqlTick` wire encoding, and atomic `CP_UTF8` file-mailbox IPC.
- **Everything Else Is a Plugin:** Smart jump slots (`0..N`), strict keyboard blind quick-journal FSM, 12-format offline economic news calendar (92k+ events with look-ahead `Actual` masking and colored dock edge stripe), drawings/templates, real PNG snapshots, themes, HTML/CSV/MD/JSON exports, dynamic hotkeys, and save-centric backups all ship as isolated **MIT** `.mtdplug` plugins.
- **Featherweight Adaptive Memory (`<= 1 GB`):** Built on Rust + Tauri v2 + WebView2/WebKitGTK (zero Electron). Verified live at **`~212 MB` Private RAM** across the desktop shell + all 6 WebView2 processes with 12 plugins active; heavy plugins may declare burst headroom up to `512 MB` under the global Memory Governor (`< 750 MB` Normal, `750–950 MB` TrimCaches, `>= 950 MB` Throttle).
- **Focus-Scoped `CapsLock` Snapshot Intercept:** On Windows 10/11, `WH_KEYBOARD_LL` intercepts `CapsLock` (without toggling LED) **only** when bound, MT5TickDesk or attached MT5 is focused (not minimized), and no text input is focused — preserving 100% normal typing everywhere else.
- **Zero Trading Risk:** `MT5TickDesk.ex5` contains **zero** `OrderSend`, `PositionOpen`, or credential-reading calls.

---

## Screenshots

| Workspace Home (`v2.1.0`) | Plugin Manager & Memory Governor |
|---|---|
| ![MT5TickDesk Workspace Home — select historical .ctf symbol, start date, timeframe, and chart timezone](./docs/screenshots/workspace-home.png) | ![MT5TickDesk Plugin Manager — 13 MIT plugins, .mtdplug installer, GitHub URL install, and Per-Save Visibility Matrix](./docs/screenshots/plugins-manager.png) |

| Focus Bar (Expanded Dock + News Edge Stripe + 3-Segment Rail) | Event Trace Explorer (Correlated Waterfall & Redaction) |
|---|---|
| ![MT5TickDesk Focus Bar floating over MetaTrader 5 with right-edge colored news stripe and 3-segment journal rail](./docs/screenshots/focus-bar.png) | ![MT5TickDesk Event Trace Explorer — correlated traceId waterfall, Record Full Trace toggle, and redacted Diagnostic Zip export](./docs/screenshots/event-trace.png) |

---

## Why MT5TickDesk?

| Capability | MT5TickDesk (`v2.1.0`) | Legacy Closed-Source Simulators | Manual MT5 Scroll |
|---|---|---|---|
| **Native MT5 `Custom Symbol` charts** | Yes (`RPL_<SYMBOL>`) | Partial / proprietary wrapper | Yes |
| **Lossless tick-by-tick replay (offline)** | Yes (exact `60B MqlTick`, CRC-32) | Varies (often cloud-locked) | Candles only |
| **Strict Blind Mode (stats hidden during replay)** | Yes (stats strictly in Export) | Rarely | Manual |
| **Keyboard FSM journal (`1/2 -> Q/W/E/R -> A/S/D -> Enter`)** | Yes + mixed `multi`/`exclusive` | No | No |
| **Flexible Jump Slots (`0..N`) + `before.jump` hooks** | Yes | Fixed / limited | No |
| **12-format offline News Calendar + right-edge stripe** | Yes (92k+ events, blind `Actual`) | Usually paid / server-dead | No |
| **Real PNG snapshots (`CapsLock`, exact zoom/TF)** | Yes (`<save>/snapshots/*.png`) | Manual | Manual |
| **Extensible MIT `.mtdplug` + GitHub URL updater** | Yes (atomic swap & rollback) | Closed | No |
| **Correlated Event Trace + redacted Diagnostic Zip** | Yes (`6,000`-span ring + JSONL) | Flat text log | Limited |
| **Windows 10/11 & Linux (Wine) support** | Yes | Windows only | Yes |
| **Live RAM footprint** | **`~212 MB` Private** | Varies | Low |

---

## Architecture

```mermaid
flowchart LR
  subgraph MT5["MetaTrader 5 (Native Charts)"]
    EA["MT5TickDesk.ex5\n(Zero OrderSend)"]
    Helper["CleanReplayHelper.ex5"]
    Chart["RPL_<SYMBOL> Charts"]
  end

  subgraph Core["MT5TickDesk Core (PolyForm NC 1.0.0)"]
    Engine["ReplayEngine\n(.ctf + TZ + 5310 guard)"]
    Mailbox["Atomic File Mailbox\n(60B MqlTick + CRTB CRC-32)"]
    Trace["Event Trace Engine\n(6k Ring + JSONL + Zip)"]
    WS["Workspace Manager\n(templates/ + saves/ + 10 backups)"]
    WinMgr["Sibling Windows & CapsLock Hook"]
  end

  subgraph Plugins["Plugin System & Official Pack (MIT)"]
    Kernel["Plugin Kernel v3\n(rquickjs + DAG + LIFO Effects)"]
    Pack["13 Official Plugins\n(.mtdplug / GitHub URL)"]
  end

  EA <--> Mailbox
  Mailbox <--> Engine
  EA --> Chart
  Helper --> Chart
  Engine --> Kernel
  Kernel <--> Pack
  Kernel --> WinMgr
  Kernel --> WS
  Engine --> Trace
  Kernel --> Trace
```

See detailed bilingual diagrams in [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) ([فارسی](./docs/ARCHITECTURE.fa.md)).

---

## Quick Start

1. Download **`MT5TickDesk_2.1.0_x64-setup.exe`** and **`SHA256SUMS.txt`** from [Releases](https://github.com/gm0682020-hue/MT5TickDesk/releases/tag/v2.1.0).
2. Run the smart installer — it auto-discovers your MetaTrader 5 data folder(s) (or lets you browse) and installs `MT5TickDesk.ex5` + optional official plugins without touching existing accounts or EAs.
3. Open MetaTrader 5, refresh **Navigator**, attach **`Expert Advisors -> MT5TickDesk`** to one idle chart, and enable **`Allow DLL imports`** *(used solely to auto-launch the desktop companion via `ShellExecuteW`; **zero** `OrderSend` / trading calls exist)*.
4. Pick a historical `.ctf` archive, start date, timeframe, and timezone, then click **Start Replay**.

> **Verify download integrity (PowerShell):**
> ```powershell
> Get-FileHash .\MT5TickDesk_2.1.0_x64-setup.exe -Algorithm SHA256
> ```

---

## Licensing (Dual-License Boundary)

> This summary documents the technical license configuration and is **not** formal legal advice.

| Component | License | Commercial Use |
|---|---|---|
| Core Engine & Shell (`crates/core/`, `crates/bridge/`, `src-tauri/`, `ui/`, `mt5/`, `packaging/`, core `scripts/`) | **[PolyForm Noncommercial 1.0.0](./LICENSE)** | No (written permission required) |
| Plugin Kernel, SDK, Schemas, Templates & All 13 Plugins (`crates/plugins/`, `mt5tickdesk-sdk.d.ts`, `schema/`, `official-plugins/*`, `template-plugin/`, `scripts/pack-plugins.*`, `docs/plugins/`) | **[MIT License](./crates/plugins/LICENSE)** | Yes |

`PolyForm Noncommercial 1.0.0` + **Additional Terms (Brand, Anti-Promotion & Official-Link-Only Addendum)** governs the core engine: it is **source-available** *(not strict OSI open source)* for personal/noncommercial use with attribution. **No broker, prop firm, company, educator, affiliate marketer, influencer, or third party** may use MT5TickDesk (code, binaries, UI, screenshots, name, or logo) for advertising, promotion, sponsorship, bundling, white-labeling, or re-hosting/mirroring. The **sole permitted way** to introduce or share MT5TickDesk is a **direct, unmodified link** to `https://github.com/gm0682020-hue/MT5TickDesk`. Every plugin component and official plugin remains permissive **MIT**. See [LICENSE](./LICENSE), [LICENSE-POLYFORM-NC.txt](./LICENSE-POLYFORM-NC.txt), and [NOTICE](./NOTICE).

---

## 13 Official Plugins (`MIT`)

| Plugin | Purpose | EN Docs | FA Docs |
|---|---|---|---|
| `quick-journal` | Strict keyboard FSM (`1=Sell, 2=Buy -> Q/W/E/R -> A/S/D -> Enter`), mixed `multi`/`exclusive`, 3-segment dock rail & slide-out toast | [Guide](./docs/plugins/quick-journal.md) | [راهنما](./docs/plugins/quick-journal.fa.md) |
| `jump-slots` | Flexible `0..N` daily jump times + `before.jump`/`after.jump` hooks | [Guide](./docs/plugins/jump-slots.md) | [راهنما](./docs/plugins/jump-slots.fa.md) |
| `news-calendar` | 12-format offline news calendar + blind masking + colored right-edge dock stripe | [Guide](./docs/plugins/news-calendar.md) | [راهنما](./docs/plugins/news-calendar.fa.md) |
| `hotkey-profiles` | Dynamic hotkey hub aggregating core & plugin actions | [Guide](./docs/plugins/hotkey-profiles.md) | [راهنما](./docs/plugins/hotkey-profiles.fa.md) |
| `chart-snap` | Real PNG snapshots in `<save>/snapshots/`, `CapsLock`, `before.jump` auto-snap | [Guide](./docs/plugins/chart-snap.md) | [راهنما](./docs/plugins/chart-snap.fa.md) |
| `drawings-templates` | Plain guide, live counts, strict `.tpl` -> `drawings.json` restore order | [Guide](./docs/plugins/drawings-templates.md) | [راهنما](./docs/plugins/drawings-templates.fa.md) |
| `session-persistence` | Save-centric workspace, auto-save, `10` verified rolling backups | [Guide](./docs/plugins/session-persistence.md) | [راهنما](./docs/plugins/session-persistence.fa.md) |
| `export-center` | Self-contained HTML/CSV/JSON/MD reports (stats strictly in export only) | [Guide](./docs/plugins/export-center.md) | [راهنما](./docs/plugins/export-center.fa.md) |
| `multi-file-catalog` | Stitches split `.ctf` archives into seamless timelines | [Guide](./docs/plugins/multi-file-catalog.md) | [راهنما](./docs/plugins/multi-file-catalog.fa.md) |
| `sessions-overlay` | Market session boxes synced with chart timezone | [Guide](./docs/plugins/sessions-overlay.md) | [راهنما](./docs/plugins/sessions-overlay.fa.md) |
| `target-markers` | Auto-hiding vertical target line (`5 min` before arrival, no pause) | [Guide](./docs/plugins/target-markers.md) | [راهنما](./docs/plugins/target-markers.fa.md) |
| `theme-calm-dark` | Zero-RAM CSS-only calm dark monochrome theme | [Guide](./docs/plugins/theme-calm-dark.md) | [راهنما](./docs/plugins/theme-calm-dark.fa.md) |
| `timezone-presets` | DST-aware NY-Close, NY, London, Tokyo, UTC & custom offset presets | [Guide](./docs/plugins/timezone-presets.md) | [راهنما](./docs/plugins/timezone-presets.fa.md) |

---

## FAQ

**Is MT5TickDesk a free alternative to Soft4FX or dead MT5 replay simulators?**  
Yes. MT5TickDesk is completely offline, free for personal/noncommercial use under PolyForm NC 1.0.0, and requires no license server or internet connection.

**Does MT5TickDesk work with live broker accounts or place trades?**  
No. It operates strictly on synthetic MT5 Custom Symbols (`RPL_<SYMBOL>`) and contains **zero** `OrderSend`, `PositionOpen`, or credential-access calls.

**How do I install or build `.mtdplug` plugins?**  
In **Studio -> Plugins**, click **Install .mtdplug** (local archive) or **From GitHub** (HTTPS URL containing `mt5tickdesk-plugin.json`). Updates are atomic with automatic SHA-256 checks and rollback on crash/failure. See [PLUGIN_PACKAGING_AND_UPDATES.md](./docs/PLUGIN_PACKAGING_AND_UPDATES.md).

**Does MT5TickDesk run on Linux as well as Windows?**  
Yes, the desktop shell builds for Linux (`WebKitGTK`) alongside Windows 10/11 (`WebView2`), with Wine/Bottles MT5 `Common/Files` discovery and install scripts under `packaging/linux/`. *(Note: Linux builds/Wine scripts, clean Windows 10 without WebView2, and alternate DPI/multi-monitor setups are automated/scripted and verified via CI; live host QA on v2.1.0 was performed on Windows 11.)*

---

## Documentation Index

- **Architecture:** [EN](./docs/ARCHITECTURE.md) · [FA](./docs/ARCHITECTURE.fa.md)
- **Plugin SDK v3 Guide:** [EN](./docs/PLUGINS_TECHNICAL_GUIDE.md) · [FA](./docs/PLUGINS_TECHNICAL_GUIDE.fa.md)
- **`.mtdplug` Packaging & Atomic Updates:** [EN](./docs/PLUGIN_PACKAGING_AND_UPDATES.md) · [FA](./docs/PLUGIN_PACKAGING_AND_UPDATES.fa.md)
- **Journal FSM, Dock & Sibling Toast:** [EN](./docs/JOURNAL_FSM_AND_DOCK.md) · [FA](./docs/JOURNAL_FSM_AND_DOCK.fa.md)
- **Event Trace & Diagnostic Zip:** [EN](./docs/EVENT_TRACE_AND_DIAGNOSTICS.md) · [FA](./docs/EVENT_TRACE_AND_DIAGNOSTICS.fa.md)
- **Persian Quick Start:** [docs/QUICKSTART_FA.md](./docs/QUICKSTART_FA.md)
- **SEO & Discoverability Guide:** [docs/SOCIAL_PREVIEW_AND_SEO.md](./docs/SOCIAL_PREVIEW_AND_SEO.md)
- **Security Policy:** [SECURITY.md](./SECURITY.md) · **Changelog:** [CHANGELOG.md](./CHANGELOG.md) · **License Notice:** [NOTICE](./NOTICE)
