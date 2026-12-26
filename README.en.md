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

1. Download `MT5TickDesk_<version>_x64-setup.exe` and `SHA256SUMS.txt` from [Releases](https://github.com/gm0682020-hue/MT5TickDesk/releases).
2. *(Optional)* Verify file integrity in PowerShell against `SHA256SUMS.txt`:
   ```powershell
   Get-FileHash .\MT5TickDesk_*_x64-setup.exe -Algorithm SHA256
   ```
3. Run the installer:
   - Keep **MetaTrader 5 Bridge Setup** checked (click **Browse...** for portable MT5 installs).
   - Pick the plugins you want on **Official Plugins Pack** (you can toggle them later inside the app).
   - Click **Next** and **Finish**. Existing accounts, indicators, and EAs are untouched.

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
- Verified live on Windows 11, with Ubuntu 22.04 CI and `v2.1.1` Windows + Linux release builds passing; live interactive Wine testing is pending.

## License & Docs

- **Core, MT5 bridge, UI & packaging:** [PolyForm Noncommercial 1.0.0](./LICENSE) + Brand / Anti-Promotion / Official-Link-Only Addendum ([NOTICE](./NOTICE) · verbatim: [PolyForm-Noncommercial-1.0.0.txt](./docs/licenses/PolyForm-Noncommercial-1.0.0.txt)). Only link directly to `https://github.com/gm0682020-hue/MT5TickDesk`.
- **Plugin kernel, SDK, schemas & all 15 official plugins:** [MIT License](./crates/plugins/LICENSE).
- **Technical docs:** [Architecture](./docs/ARCHITECTURE.md) · [Bidirectional Sockets](./docs/SOCKETS.md) · [Plugins Technical Guide](./docs/PLUGINS_TECHNICAL_GUIDE.md) · [Packaging & Updates](./docs/PLUGIN_PACKAGING_AND_UPDATES.md) · [Journal FSM & Dock](./docs/JOURNAL_FSM_AND_DOCK.md) · [Event Trace](./docs/EVENT_TRACE_AND_DIAGNOSTICS.md) · [Changelog](./CHANGELOG.md) · [Contributing](./CONTRIBUTING.md) · [Security](./SECURITY.md)

---

## Codebase Breakdown (Files & Lines of Code)

<sub>Measured directly via `git ls-files` at commit `43a390c`, excluding lockfiles (`Cargo.lock`, `package-lock.json`), binaries (`.ex5`, `.mtdplug`, `.png`, `.woff2`, `.bin`), and `dist/`.</sub>

### Table 1: By Architecture Segment & Primary Language

| Segment (Primary Language) | Description | Files | Code & Config | Docs | Total Lines | Share |
|---|---|---:|---:|---:|---:|---:|
| **Desktop Shell & Host Services** (`mainly in Rust`) | `src-tauri/` — Tauri v2 host, Event Trace, sibling windows, `CapsLock` hook, Workspace, ARGB renderer & NSIS hooks | `23` | `17,995` | `0` | **`17,995`** | `28.6%` |
| **Plugin Kernel & Sandbox** (`mainly in Rust`) | `crates/plugins/` — `rquickjs` runtime, manifest validator, DAG, LIFO effects, permissions & Inspector | `11` | `9,733` | `0` | **`9,733`** | `15.5%` |
| **15 Official Plugins** (`mainly in JavaScript / JSON / HTML`) | `official-plugins/` — journal, paper trader, catalog, news calendar, jump slots, snapshots, theme, etc. | `92` | `8,384` | `794` | **`9,178`** | `14.6%` |
| **Desktop UI** (`mainly in TypeScript / React`) | `ui/` — home screen, wizard, Focus Bar, corner journal, plugin manager & FA/EN i18n | `26` | `8,617` | `0` | **`8,617`** | `13.7%` |
| **Core Replay Engine** (`mainly in Rust`) | `crates/core/` — `.ctf` reader, lossless tick replay, fast seek & `5310` clock guard | `7` | `4,373` | `0` | **`4,373`** | `6.9%` |
| **MetaTrader 5 Bridge** (`MQL5`) | `mt5/` — `MT5TickDesk.mq5` (`OrderSend = 0`), helper indicator & IPC library | `3` | `3,716` | `0` | **`3,716`** | `5.9%` |
| **Wire Protocol & Mailbox** (`mainly in Rust`) | `crates/bridge/` — 60-byte `MqlTick` codec, `CRTB` CRC-32 framing & atomic mailbox | `5` | `2,565` | `0` | **`2,565`** | `4.1%` |
| **Core Documentation** (`Markdown`) | `docs/` & root docs — architecture, `SOCKETS`, EN/FA guides, `SECURITY`, `CHANGELOG` | `34` | `0` | `2,523` | **`2,523`** | `4.0%` |
| **Plugin Documentation** (`Markdown`) | `docs/plugins/` & technical/packaging guides (bilingual across all 15 plugins) | `35` | `0` | `2,030` | **`2,030`** | `3.2%` |
| **SDK, Schemas & Template** (`TypeScript / JSON / Shell`) | `mt5tickdesk-sdk.d.ts`, `schema/`, `template-plugin/` & `pack-plugins.*` | `13` | `1,184` | `12` | **`1,196`** | `1.9%` |
| **Packaging & CI/CD** (`Shell / Python / YAML / PS1`) | `packaging/`, `.github/`, `Cargo.toml`, Linux helpers, checksums & asset scripts | `12` | `987` | `48` | **`1,035`** | `1.6%` |
| **Total** | **All tracked text files in repository** | **`261`** | **`57,554`** | **`5,407`** | **`62,961`** | **`100.0%`** |

<sub>Transparency note: `src-tauri/` includes `4,934` lines of auto-generated Tauri JSON schemas under `src-tauri/gen/schemas/` (handwritten code inside `src-tauri/` is `13,061` lines, including `12,213` Rust and `703` NSIS). The entire MetaTrader 5 side (`mt5/`) is only **`3,716` lines** (`5.9%` of total).</sub>

### Table 2: By License Boundary

| License | Included Components | Files (Code / Docs) | Code & Config | Docs | Total Lines | Share |
|---|---|---:|---:|---:|---:|---:|
| **`PolyForm NC 1.0.0` + Brand Addendum** | `crates/core`, `crates/bridge`, `src-tauri`, `ui`, `mt5`, packaging/CI & core docs | `110` (`74` / `36`) | `38,253` | `2,571` | **`40,824`** | `64.8%` |
| **`MIT License`** *(permissive)* | `crates/plugins`, all 15 `official-plugins/`, `template-plugin/`, `schema/`, `mt5tickdesk-sdk.d.ts`, `scripts/pack-plugins.*` & plugin docs | `151` (`85` / `66`) | `19,301` | `2,836` | **`22,137`** | `35.2%` |
| **Total** | **Matches [NOTICE](./NOTICE) directory map** | **`261`** (`159` / `102`) | **`57,554`** | **`5,407`** | **`62,961`** | **`100.0%`** |
