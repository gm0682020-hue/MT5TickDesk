# MT5TickDesk

[فارسی](./README.md) · **English**

[![CI](https://github.com/gm0682020-hue/MT5TickDesk/actions/workflows/ci.yml/badge.svg)](https://github.com/gm0682020-hue/MT5TickDesk/actions/workflows/ci.yml)
[![Latest Release](https://img.shields.io/github/v/release/gm0682020-hue/MT5TickDesk)](https://github.com/gm0682020-hue/MT5TickDesk/releases)
[![Core License](https://img.shields.io/badge/Core-PolyForm%20NC%201.0-111827.svg)](./LICENSE)
[![Plugins License](https://img.shields.io/badge/Plugins%20%26%20SDK-MIT-059669.svg)](./crates/plugins/LICENSE)

Offline tick-by-tick chart replay and manual backtesting tool for **MetaTrader 5** (lightweight Soft4FX / MT5 Simulator alternative). Streams historical `.ctf` tick archives onto native MT5 **Custom Symbol** charts (`RPL_<SYMBOL>`) with 15 standalone MIT plugins.

- Zero real order execution (**`OrderSend = 0`** in `MT5TickDesk.ex5`).
- If you enable the optional `paper-trader` plugin, always use a **MetaQuotes Demo** account (auto-locks on real accounts).

![MT5TickDesk Workspace Home](./docs/screenshots/workspace-home.png)

---

## 1. Installation

### Windows 10 / 11 (Recommended)

1. Download `MT5TickDesk_<version>_x64-setup.exe` from [Releases](https://github.com/gm0682020-hue/MT5TickDesk/releases).
2. Run the installer:
   - During setup, the installer **automatically detects** where MetaTrader 5 is installed. If it doesn't detect yours (for example, a portable install), click **Browse...** and select your MT5 folder manually.
   - After that, just click **Next** through each step and finish with **Finish**. Existing accounts, indicators, and EAs are untouched.

### Linux (Wine / Bottles)

1. Install the `.deb` or run the `AppImage` from [Releases](https://github.com/gm0682020-hue/MT5TickDesk/releases).
2. Copy the MT5 bridge files into your Wine/Bottles terminal:
   ```sh
   /usr/share/cleanreplay/install-mt5.sh --dry-run
   /usr/share/cleanreplay/install-mt5.sh
   ```
   Pass `--terminal-dir <path>` for custom prefixes.

---

## 2. Complete Usage Guide (First Launch to Backtest)

### 2.1 First Launch & Connecting MetaTrader 5

1. Open **MetaTrader 5**, open **Navigator** (`Ctrl+N`), right-click **Expert Advisors**, and click **Refresh**.
2. Drag **`MT5TickDesk`** onto any idle chart (e.g., `EURUSD` H1).
3. In the **Common** tab, check **Allow DLL imports** if you want the desktop app to auto-launch (`%LOCALAPPDATA%\MT5TickDesk\cleanreplay.exe` only), then click **OK**. *(If you leave it unchecked, launch MT5TickDesk manually from the Start Menu.)*
4. Wait until the top-right status turns green (**MT5 Connected**).
5. Switch between **English (LTR)** and **Persian (RTL)** anytime via the **`فارسی` / `EN`** toggle or **Settings** (`Vazirmatn` font is bundled offline).

### 2.2 Loading `.ctf` Tick Data (Single or Multi-File)

- **Single file:** Inside **Start a new session** (Step 1), click **Choose Folder** or **Browse .ctf File**, then **Rescan**.
- **Split archives (`DJI30.ctf` + `DJI30_2.ctf`):** Enable **`multi-file-catalog`**, add your data folder under **Catalog**, and split files stitch cleanly without copying or overlap while surfacing data gaps.
- MT5TickDesk displays available dates, active days, digits, and clock format (`UTC` vs broker-shifted) and defaults 24/7 symbols (crypto) to fixed `UTC`.

### 2.3 Creating, Loading & Deleting Sessions

1. Click **Start a new session**:
   - **Step 1:** Pick your `.ctf` symbol.
   - **Step 2:** Set **Start Date**, **History before start (days)** (warm-up), **Chart Timezone** (`NY Close (EET)` for FX/indices/gold, `UTC` for 24/7), and **Initial Timeframe** (switchable M1–MN1 anytime inside MT5).
   - **Step 3:** Review and click **Start Backtest**.
2. A dedicated workspace folder is created immediately under `MT5TickDesk_Workspace/saves/<save-name>/` containing state, journal, drawings, real `.tpl` files, `.png` snapshots, and up to **10 verified rolling backups**.
3. Use **Load previous session** → **Open Session** to resume anytime. Deleting a session prompts whether to delete snapshots or archive them to `archived_snapshots/`.

### 2.4 Daily Controls on the Focus Bar

![MT5TickDesk Focus Bar over MetaTrader 5](./docs/screenshots/focus-bar.png)

- **Play / Pause:** Button or `Space`.
- **Manual Step:** `.` (`+1` tick) and `Shift+.` (`+1` bar; toggle **Bar Start / End** display in Settings).
- **Dual-Mode Speed Slider:** Switch between **Time** (chart seconds per real second) and **Ticks** (fixed ticks per real second).
- **Mini vs Full Dock & MT5 Anchor:** Expand/collapse cleanly, drag by the grip, and toggle **Anchor Focus Bar to MT5 Window** in **Session & Bridge** so it stays attached over MT5 only.
- **4 Studio Tabs:** **Session & Bridge** · **Plugins** (enable/disable, hot reload, Inspector, folder/`.mtdplug`/GitHub URL install) · **Export** (analytics computed only on export) · **Logs & Trace** (30-day `.jsonl.gz` Event Trace + **Diagnostic Zip**).

### 2.5 How to Self-Test the App & Plugins

**End-user checklist (no code required):**
1. **Replay & Bridge:** Start a session, press `Space`, verify `RPL_<SYMBOL>` ticks advance in lockstep with the Focus Bar clock, then test `.` and `Shift+.`.
2. **Plugin Isolation & Hot Reload:** Open **Settings → Plugins**, toggle `sessions-overlay` or `target-markers` ON/OFF and verify chart lines appear and disappear cleanly; click **Reload** and check heap usage & console output in the Inspector.
3. **Blind Quick-Journal FSM:** Press `2` (Buy) → `Q` (setup) → `A` (TP) → `Enter`; confirm the 3-segment dock rail lights up step by step and resets on save with zero live win-rate shown.
4. **Persistence:** Click **Save**, restart the app, click **Load previous session**, and verify cursor position, drawings, and journal entries restore identically.
5. **Paper Trader (MetaQuotes Demo only):** Confirm real accounts fail closed and Demo mode lets you switch `canvas` vs `webview` bars and drag SL/TP lines.
6. **Event Trace:** Open **Logs & Trace** and confirm correlated Rust, MT5 bridge, hotkey, and plugin events stream live.

**Developer tests:**
```powershell
npm --prefix ui ci
npm --prefix ui run lint
npm --prefix ui run build
cargo test --workspace
```

---

## 3. All 15 Official Plugins (`MIT`) & How to Use Them

1. **`multi-file-catalog`** ([Guide](./docs/plugins/multi-file-catalog.md)) · `data.provider@1` — Stitches split `.ctf` archives without overlap and surfaces gaps. Add folders in **Catalog**.
2. **`timezone-presets`** ([Guide](./docs/plugins/timezone-presets.md)) · `time.projector@1` — Projects chart candles into `NY Close`, `UTC`, `New York`, `London`, `Tokyo`, or custom offsets from **Timezones** or the dock pill.
3. **`hotkey-profiles`** ([Guide](./docs/plugins/hotkey-profiles.md)) — Rebindable shortcut profiles synced with MT5 (`Space`, `.`, `Shift+.`, focus-scoped `CapsLock` on Windows) under **Settings → Hotkeys**.
4. **`jump-slots`** ([Guide](./docs/plugins/jump-slots.md)) — Configurable one-click time-of-day jumps (`Next` / `N`) skipping weekends and data gaps. Configure slots in **Jump Slots**.
5. **`target-markers`** ([Guide](./docs/plugins/target-markers.md)) — Draws a vertical target candle line and hides it `N` minutes prior (default `5`) without pausing replay. Configure in **Target Markers**.
6. **`quick-journal`** ([Guide](./docs/plugins/quick-journal.md)) · `journal@1` — Blind keyboard-first journal stamped with replay date only (`1=Sell`, `2=Buy`, `Q/W/E/R+` setup, `A=TP`, `S=SL`, `D=BE`, `Enter=Save`, `Esc=Reset`, `Ctrl+Z=Undo`). Set up custom labels/colors in **Journal Schema**.
7. **`paper-trader`** ([Guide](./docs/plugins/paper-trader.md)) · `trader@1` — Local simulated trading (**MetaQuotes Demo only**, `OrderSend = 0`). Select **`canvas`** (ARGB MT5 HUD) or **`webview`** bar in **Paper Trader**, configure spread/commission, and drag SL/TP lines directly on the chart.
8. **`journal-addon-trader`** ([Guide](./docs/plugins/journal-addon-trader.md)) · `extends: quick-journal` — Tags entries with `origin` (`manual` / `simulated` / `hybrid`), toggles chart setup tagging in **Journal Trader Link**, and separates `Manual` / `Trade` / `Master` exports.
9. **`export-center`** ([Guide](./docs/plugins/export-center.md)) — Computes KPIs and equity curves strictly on export (`HTML`, `CSV`, `Markdown`, `JSON`) under **Settings → Export**.
10. **`session-persistence`** ([Guide](./docs/plugins/session-persistence.md)) · `session.manager@1` — Atomic saves, auto-save intervals, `SHA-256` verification, and **10 rolling backups** via **Save** or **Settings → Sessions**.
11. **`drawings-templates`** ([Guide](./docs/plugins/drawings-templates.md)) — Restores sanitized `.tpl` templates first and user drawings second so neither wipes the other. Manage in **Drawings & Templates**.
12. **`news-calendar`** ([Guide](./docs/plugins/news-calendar.md)) — 12-format offline economic calendar (incl. `simulator_ff_events.bin` & Forex Factory) masking `actual` until release time. Import & star watched events in **News Calendar** to show them on the dock stripe.
13. **`sessions-overlay`** ([Guide](./docs/plugins/sessions-overlay.md)) — Asia / London / New York session status pill and optional boundary lines under **Sessions Overlay**.
14. **`chart-snap`** ([Guide](./docs/plugins/chart-snap.md)) · `snap@1` — Saves lossless PNG screenshots into `<save>/snapshots/` with `ReplayMoment` sidecar, viewport calibration, and Blind Vault redaction. Trigger via **Snap** or `CapsLock`.
15. **`theme-calm-dark`** ([Guide](./docs/plugins/theme-calm-dark.md)) — Pure `--cr-*` CSS dark theme (`0 B` JS heap). Toggle in **Settings → Plugins**.

---

## Known Limitations

- Reads `.ctf` tick files only (CSV→`.ctf` converter is planned).
- 24/7 symbols default to fixed `UTC` to prevent DST fall-back candle compression.
- Remote `.mtdplug` installs enforce 64-hex `SHA-256` and explicit permission approval, not Ed25519 publisher signatures yet.
- Verified live on Windows 11, with Ubuntu 22.04 CI and `v2.1.2` Windows + Linux release assets synchronized; interactive Wine testing and live in-chart Canvas HUD drag tests remain on the manual checklist.

## License & Docs

- **Core, MT5 bridge, UI & packaging:** [PolyForm Noncommercial 1.0.0](./LICENSE) + Brand / Anti-Promotion / Official-Link-Only Addendum ([NOTICE](./NOTICE) · verbatim: [PolyForm-Noncommercial-1.0.0.txt](./docs/licenses/PolyForm-Noncommercial-1.0.0.txt)). Only link directly to `https://github.com/gm0682020-hue/MT5TickDesk`.
- **Plugin kernel, SDK, schemas & all 15 official plugins:** [MIT License](./crates/plugins/LICENSE).
- **Technical docs:** [Architecture](./docs/ARCHITECTURE.md) · [Bidirectional Sockets](./docs/SOCKETS.md) · [Plugins Technical Guide](./docs/PLUGINS_TECHNICAL_GUIDE.md) · [Packaging & Updates](./docs/PLUGIN_PACKAGING_AND_UPDATES.md) · [Journal FSM & Dock](./docs/JOURNAL_FSM_AND_DOCK.md) · [Event Trace](./docs/EVENT_TRACE_AND_DIAGNOSTICS.md) · [Changelog](./CHANGELOG.md) · [Contributing](./CONTRIBUTING.md) · [Security](./SECURITY.md)

---

## Building the `.exe` Installer from Source

If you want to compile the app yourself and generate the Windows installer (`setup.exe` / `.msi`):

### Prerequisites
- **Rust** (`rustup` + `cargo`) and **MSVC Build Tools** (C++ workload)
- **Node.js 20+** and `npm`
- **Tauri CLI**: `cargo install tauri-cli` (or run via `npx @tauri-apps/cli`)
- *(Optional, only if you modify `mt5/MQL5/`)* **MetaEditor64.exe** (included with MetaTrader 5)

### Build Steps
1. Clone the repository:
   ```powershell
   git clone https://github.com/gm0682020-hue/MT5TickDesk.git
   cd MT5TickDesk
   ```
2. Install UI dependencies and build the frontend:
   ```powershell
   npm --prefix ui install
   npm --prefix ui run build
   ```
3. *(Optional)* Recompile MQL5 bridge binaries into `src-tauri/resources/mt5/`:
   ```powershell
   & "C:\Program Files\MetaTrader 5\MetaEditor64.exe" /compile:"mt5\MQL5\Experts\MT5TickDesk.mq5" /inc:"mt5\MQL5" /log:"mt5_ea.log"
   & "C:\Program Files\MetaTrader 5\MetaEditor64.exe" /compile:"mt5\MQL5\Indicators\CleanReplay\CleanReplayHelper.mq5" /inc:"mt5\MQL5" /log:"mt5_helper.log"
   Copy-Item "mt5\MQL5\Experts\MT5TickDesk.ex5" "src-tauri\resources\mt5\MT5TickDesk.ex5" -Force
   Copy-Item "mt5\MQL5\Indicators\CleanReplay\CleanReplayHelper.ex5" "src-tauri\resources\mt5\CleanReplayHelper.ex5" -Force
   ```
4. Build the Windows installer with Tauri:
   ```powershell
   cargo tauri build
   ```
   The generated installers will be located at:
   - `target\release\bundle\nsis\MT5TickDesk_<version>_x64-setup.exe`
   - `target\release\bundle\msi\MT5TickDesk_<version>_x64_en-US.msi`

---

## Project Stats

<sub>From `git ls-files` (`43a390c`), excluding lockfiles, binaries, and `dist/`.</sub>

| Segment (Primary Language) | Description | Files | Lines | Share |
|---|---|---:|---:|---:|
| Desktop Shell (`mainly Rust`) | `src-tauri/` — Tauri host, Event Trace & renderer | `23` | `17,995` | `28.6%` |
| Plugin Kernel (`mainly Rust`) | `crates/plugins/` — `rquickjs` sandbox & DAG | `11` | `9,733` | `15.5%` |
| 15 Official Plugins (`mainly JS`) | `official-plugins/` — journal, trader, news, etc. | `92` | `9,178` | `14.6%` |
| Desktop UI (`mainly TS/React`) | `ui/` — wizard, Focus Bar & i18n | `26` | `8,617` | `13.7%` |
| Core Replay (`mainly Rust`) | `crates/core/` — `.ctf` reader & `5310` guard | `7` | `4,373` | `6.9%` |
| MT5 Bridge (`MQL5`) | `mt5/` — `OrderSend = 0` EA & helper indicator | `3` | `3,716` | `5.9%` |
| IPC Protocol (`mainly Rust`) | `crates/bridge/` — `60B` codec & atomic mailbox | `5` | `2,565` | `4.1%` |
| Docs (`Markdown`) | `docs/` & root (core + plugins) | `69` | `4,553` | `7.2%` |
| SDK & Packaging (`TS / Shell / YAML`) | `schema/`, `template-plugin/`, CI & scripts | `25` | `2,231` | `3.5%` |
| **Total** | **`57,554` code/config + `5,407` docs** | **`261`** | **`62,961`** | **`100%`** |

<sub>`src-tauri/` includes `4,934` lines of auto-generated Tauri JSON schemas. `mt5/` is only `3,716` lines (`5.9%`).</sub>

| License ([NOTICE](./NOTICE)) | Scope | Files | Lines | Share |
|---|---|---:|---:|---:|
| **`PolyForm NC 1.0`** | Core, bridge, shell, UI, `mt5/` & packaging | `110` | `40,824` | `64.8%` |
| **`MIT`** | Plugin kernel, 15 plugins, SDK & their docs | `151` | `22,137` | `35.2%` |
| **Total** | — | **`261`** | **`62,961`** | **`100%`** |
