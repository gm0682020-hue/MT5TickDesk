<div align="center">

# MT5TickDesk

[فارسی](./README.md) · **English**

Free, offline **tick-by-tick chart replay & manual backtesting companion for MetaTrader 5** *(source-available core + MIT open-source plugin ecosystem)*  
A clean, modern alternative to Soft4FX and MT5 Simulator — directly supports **standard `.ctf` tick files (same Soft4FX format)**

[![Version](https://img.shields.io/badge/release-v3.0.2-111827?style=flat-square)](https://github.com/gm0682020-hue/MT5TickDesk/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/gm0682020-hue/MT5TickDesk/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/gm0682020-hue/MT5TickDesk/actions)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20%7C%20Linux-2563eb?style=flat-square)](https://github.com/gm0682020-hue/MT5TickDesk/releases)
[![Plugins](https://img.shields.io/badge/official%20plugins-15%20MIT-16a34a?style=flat-square)](#3-official-plugins-15-free-mit-plugins)
[![No Live Trading](https://img.shields.io/badge/OrderSend-0%20calls-0f766e?style=flat-square)](#security--licensing)
[![Signed Updates](https://img.shields.io/badge/updates-Ed25519%20signed-7c3aed?style=flat-square)](#in-app-automatic-updates)

<br />

<img src="./docs/assets/arch-overview-en.svg" alt="MT5TickDesk Architecture Overview" width="100%" />

<br />

![MT5TickDesk Workspace Home](./docs/screenshots/workspace-home.png)

</div>

---

## 1. Installation (Simple & Fast)

### Windows 10 & 11

1. Download `MT5TickDesk_<version>_x64-setup.exe` from [Releases](https://github.com/gm0682020-hue/MT5TickDesk/releases).
2. Run the installer: it **automatically detects** where MetaTrader 5 is installed. If it doesn't detect yours (e.g., portable install), click **Browse...** and pick your MT5 folder.
3. Click **Next** through each step and finish with **Finish**. Existing accounts, indicators, and EAs stay untouched.

### Linux (Wine / Bottles)

1. Install the `.deb` or run the `AppImage` from [Releases](https://github.com/gm0682020-hue/MT5TickDesk/releases).
2. Run the MT5 bridge setup script:

```sh
/usr/share/cleanreplay/install-mt5.sh
```

---

## 2. Opening in MetaTrader 5 & Backtesting

1. **Close MetaTrader 5 and reopen it.**
2. In **Navigator**, open **Expert Advisors**.
3. Drag and drop **`MT5TickDesk`** onto a chart to activate it.
   - *(Optional)* Enable **Allow DLL imports** in the **Common** tab if you want the desktop app to launch automatically with the EA.
4. Wait until the top indicator turns green (**MT5 Connected**).
5. Click **Start New Session**, select your **`.ctf`** data file (standard **Soft4FX** / MT5 Simulator format), start date, and timeframe, and click **Start**.

<div align="center">

![MT5TickDesk Focus Bar on MetaTrader 5](./docs/screenshots/focus-bar.png)

| Control | Shortcut / Action |
|:---:|:---|
| Play / Pause | Play button or `Space` |
| Step 1 tick | `.` |
| Step 1 candle | `Shift + .` |
| Speed slider | **Real time** or **ticks per second** |
| Save & backups | **Save** (keeps up to 10 rolling backups) |
| Language | Live switch between **English** and **فارسی** |

</div>

### In-App Automatic Updates

<div align="center">

<img src="./docs/assets/update-flow-en.svg" alt="MT5TickDesk Signed Ed25519 Update Pipeline" width="100%" />

</div>

- Open **Settings → Plugins** and click **Check Updates** to check and install updates for both the app and the 15 official plugins.
- Both app and official plugin updates are verified with **`Ed25519`** digital signatures.
- A pre-update backup is saved automatically; if an update fails, use **Retry** or **Rollback**.
- **Auto-update official** is ON by default (use **Pin** on any plugin to lock its version). If the MT5 Expert Advisor is outdated, the app syncs the new `.ex5` and prompts you to close and reopen MetaTrader 5.

---

## 3. Official Plugins (15 Free MIT Plugins)

Toggle any plugin anytime under **Settings → Plugins**:

| Icon | Plugin | Purpose | Guide |
|:---:|:---|:---|:---:|
| <img src="./official-plugins/multi-file-catalog/assets/icon.svg" width="44" height="44" alt="" /> | **Multi-File Catalog** | Stitches multiple `.ctf` files for one symbol into a continuous stream | [Docs](./docs/plugins/multi-file-catalog.md) |
| <img src="./official-plugins/timezone-presets/assets/icon.svg" width="44" height="44" alt="" /> | **Timezone Presets** | Projects chart clocks to your preferred timezone (`NY Close`, `UTC`, London, etc.) | [Docs](./docs/plugins/timezone-presets.md) |
| <img src="./official-plugins/hotkey-profiles/assets/icon.svg" width="44" height="44" alt="" /> | **Hotkey Profiles** | Custom keyboard shortcuts for playback, stepping, and speed | [Docs](./docs/plugins/hotkey-profiles.md) |
| <img src="./official-plugins/jump-slots/assets/icon.svg" width="44" height="44" alt="" /> | **Jump Slots** | One-click jump buttons for your chosen hours of the day | [Docs](./docs/plugins/jump-slots.md) |
| <img src="./official-plugins/target-markers/assets/icon.svg" width="44" height="44" alt="" /> | **Target Markers** | Vertical target line that hides automatically N minutes before arrival | [Docs](./docs/plugins/target-markers.md) |
| <img src="./official-plugins/quick-journal/assets/icon.svg" width="44" height="44" alt="" /> | **Quick Journal** | Blind keyboard-first journal (`1`/`2`, `Q/W/E/R`, `A/S/D`, `Enter`) | [Docs](./docs/plugins/quick-journal.md) |
| <img src="./official-plugins/paper-trader/assets/icon.svg" width="44" height="44" alt="" /> | **Paper Trader** | Simulated trades with draggable SL/TP lines (**MetaQuotes Demo only**) | [Docs](./docs/plugins/paper-trader.md) |
| <img src="./official-plugins/journal-addon-trader/assets/icon.svg" width="44" height="44" alt="" /> | **Journal Trader Link** | Links simulated trades to Quick Journal and separates exports | [Docs](./docs/plugins/journal-addon-trader.md) |
| <img src="./official-plugins/export-center/assets/icon.svg" width="44" height="44" alt="" /> | **Export Center** | Computes stats & equity curve only on export (HTML / CSV / Markdown / JSON) | [Docs](./docs/plugins/export-center.md) |
| <img src="./official-plugins/session-persistence/assets/icon.svg" width="44" height="44" alt="" /> | **Session Persistence** | Periodic auto-save with up to 10 rolling backups | [Docs](./docs/plugins/session-persistence.md) |
| <img src="./official-plugins/drawings-templates/assets/icon.svg" width="44" height="44" alt="" /> | **Drawings & Templates** | Saves and restores chart drawings and `.tpl` templates | [Docs](./docs/plugins/drawings-templates.md) |
| <img src="./official-plugins/news-calendar/assets/icon.svg" width="44" height="44" alt="" /> | **News Calendar** | Offline economic calendar hiding actual values until release time | [Docs](./docs/plugins/news-calendar.md) |
| <img src="./official-plugins/sessions-overlay/assets/icon.svg" width="44" height="44" alt="" /> | **Sessions Overlay** | Shows active market session (Asia / London / New York) & countdown | [Docs](./docs/plugins/sessions-overlay.md) |
| <img src="./official-plugins/chart-snap/assets/icon.svg" width="44" height="44" alt="" /> | **Chart Snapshots** | Saves real PNG chart screenshots into each session folder (`CapsLock`) | [Docs](./docs/plugins/chart-snap.md) |
| <img src="./official-plugins/theme-calm-dark/assets/icon.svg" width="44" height="44" alt="" /> | **Calm Dark Theme** | Clean lightweight dark theme with zero JS memory overhead | [Docs](./docs/plugins/theme-calm-dark.md) |

---

## 4. Plugin Kernel & SDK (MIT License)

Everything needed to author, verify, and ship plugins is open-source under **MIT**:

<div align="center">

<img src="./docs/assets/plugin-sdk-en.svg" alt="MT5TickDesk Plugin Kernel and SDK Architecture" width="100%" />

</div>

| Layer | Path | Key Capabilities |
|:---|:---|:---|
| **Plugin Kernel** | [`crates/plugins/`](./crates/plugins/) | Sandboxed `rquickjs` runtime with memory quotas, timeouts, DI, LIFO teardown & live reload |
| **Bidirectional Sockets** | [`docs/SOCKETS.md`](./docs/SOCKETS.md) | Plugin ⇄ Plugin, Plugin ⇄ Core, Plugin ⇄ MT5 chart (`set_scene`, hotkeys, drawings, snaps) |
| **TypeScript SDK** | [`mt5tickdesk-sdk.d.ts`](./mt5tickdesk-sdk.d.ts) | Full autocomplete for APIs, hooks, locales (`en`/`fa`/custom), and sibling windows |
| **JSON Schemas** | [`schema/`](./schema/) | Manifest & `.mtdplug` package validation schemas |
| **Starter Template** | [`template-plugin/`](./template-plugin/) | Ready-to-copy starter + deep guide in [PLUGINS_TECHNICAL_GUIDE.md](./docs/PLUGINS_TECHNICAL_GUIDE.md) |

<div align="center">

<details>
<summary><b>Preview Plugin Manager & Event Trace screenshots</b></summary>
<br />
<img src="./docs/screenshots/plugins-manager.png" alt="Plugin Manager" width="48%" />
<img src="./docs/screenshots/event-trace.png" alt="Event Trace" width="48%" />
</details>

</div>

---

## 5. Technical: Building the `.exe` Installer from Source & CI/CD

### Prerequisites
- **Rust** (`rustup` + `cargo`) & **MSVC Build Tools** (C++ workload)
- **Node.js 22+** & `npm`
- *(Optional, only if modifying `mt5/MQL5/`)* **MetaEditor64.exe**

### Build & Verify

```powershell
git clone https://github.com/gm0682020-hue/MT5TickDesk.git
cd MT5TickDesk

npm --prefix ui ci
npm --prefix ui run lint
npm --prefix ui run build
node scripts/check-release-integrity.mjs
cargo test --workspace --locked

# Build Windows installer (.exe) with pinned local Tauri CLI
.\ui\node_modules\.bin\tauri build --bundles nsis
```

Generated installer: `target\release\bundle\nsis\MT5TickDesk_<version>_x64-setup.exe`.

### Automated CI/CD (`v3.0.0`)
- **`ci.yml`:** Dual-OS (`windows-latest` + `ubuntu-22.04`) verification: `npm lint/build`, `cargo test --workspace --locked`, UTF-8/UTF-16LE comment-aware `OrderSend = 0` scan, and 15-plugin integrity check.
- **`release.yml`:** Race-free 3-stage pipeline (`validate` → secret-free `build` → isolated `publish` signing `.exe`, `.AppImage`, all 15 `.mtdplug` bundles, and `registry.json` with `Ed25519`, building unified `latest.json` + `SHA256SUMS.txt`, and auto-publishing only when all jobs pass).
- **`scripts/check-release-integrity.mjs` & `scripts/release-artifacts.mjs`:** Single-source workspace version enforcement (`3.0.0`), `build-manifest.json` `.mq5`/`.ex5` parity, and deterministic ZIP packing.
- **`dependabot.yml`:** Monthly grouped updates avoiding uncoordinated major PR floods.

---

## Security & Licensing

- **Core, MT5 bridge, UI & packaging:** [PolyForm Noncommercial 1.0.0](./LICENSE) ([NOTICE](./NOTICE) · verbatim: [PolyForm-Noncommercial-1.0.0.txt](./docs/licenses/PolyForm-Noncommercial-1.0.0.txt)). Official link: `https://github.com/gm0682020-hue/MT5TickDesk`.
- **Plugin kernel, SDK & 15 official plugins:** [MIT License](./crates/plugins/LICENSE).
- **Docs:** [Architecture](./docs/ARCHITECTURE.md) · [Packaging & Updates](./docs/PLUGIN_PACKAGING_AND_UPDATES.md) · [Event Trace](./docs/EVENT_TRACE_AND_DIAGNOSTICS.md) · [Changelog](./CHANGELOG.md) · [Security](./SECURITY.md)

---

## Project Stats

<sub>Measured live from `git ls-files`, excluding lockfiles and binaries (`316` files, `77,796` lines).</sub>

| Segment (Primary Language) | Description | Files | Lines | Share |
|:---|:---|---:|---:|---:|
| Desktop Shell (`Rust`) | `src-tauri/` — Tauri host, `Ed25519` updater & Event Trace | `25` | `21,155` | `27.2%` |
| 15 Official Plugins (`JS / SVG`) | `official-plugins/` — journal, trader, news, etc. | `125` | `12,489` | `16.1%` |
| Plugin Kernel (`Rust`) | `crates/plugins/` — `rquickjs` sandbox & DI | `13` | `11,512` | `14.8%` |
| Desktop UI (`TS / React`) | `ui/` — wizard, Focus Bar & Plugin Manager | `27` | `9,490` | `12.2%` |
| Core Replay (`Rust`) | `crates/core/` — `.ctf` reader & `5310` guard | `7` | `6,503` | `8.4%` |
| Docs (`Markdown`) | `docs/` & root (EN + FA) | `79` | `5,695` | `7.3%` |
| MT5 Bridge (`MQL5`) | `mt5/` — `OrderSend = 0` EA, helper & oracle | `5` | `5,041` | `6.5%` |
| SDK & CI/CD (`MJS / YAML / SH`) | `schema/`, `template-plugin/` & workflows | `30` | `3,098` | `4.0%` |
| IPC Protocol (`Rust`) | `crates/bridge/` — `60B` codec & atomic mailbox | `5` | `2,813` | `3.6%` |
| **Total** | **Source + Docs + CI/CD** | **`316`** | **`77,796`** | **`100%`** |

| License ([NOTICE](./NOTICE)) | Scope | Files | Lines | Share |
|:---|:---|---:|---:|---:|
| **`PolyForm NC 1.0`** | Core, bridge, shell, UI & `mt5/` | `74` | `45,847` | `58.9%` |
| **`MIT` & Docs / SDK** | Plugin kernel, 15 plugins, SDK & docs | `242` | `31,949` | `41.1%` |
| **Total** | — | **`316`** | **`77,796`** | **`100%`** |

---

## Author & Contact

- **Telegram:** [@A_leff](https://t.me/A_leff) · `https://t.me/A_leff`
