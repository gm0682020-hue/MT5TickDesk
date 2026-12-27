# MT5TickDesk

[فارسی](./README.md) · **English**

Free, offline, open-source **tick-by-tick chart replay and manual backtesting companion for MetaTrader 5** (a clean, modern alternative to Soft4FX and MT5 Simulator).

- **Data format:** Supports the **exact same standard `.ctf` tick files** used by **Soft4FX** (and MT5 Simulator) — if you already have them, use them directly.
- **No live trading:** The core Expert Advisor contains zero `OrderSend` calls.
- **Demo only for simulated trading:** If you enable the `paper-trader` plugin, only use a **MetaQuotes Demo** account.

![MT5TickDesk Workspace Home](./docs/screenshots/workspace-home.png)

---

## 1. Installation (Just a Few Clicks)

### Windows 10 & 11

1. Download `MT5TickDesk_<version>_x64-setup.exe` from [Releases](https://github.com/gm0682020-hue/MT5TickDesk/releases).
2. Run the installer:
   - During setup, the installer **automatically detects** where MetaTrader 5 is installed. If it doesn't detect yours (for example, a portable install), click **Browse...** and pick your MT5 folder manually.
   - After that, just click **Next** through each step and finish with **Finish**.
   - Existing accounts, indicators, and EAs are untouched.

### Linux (Wine / Bottles)

1. Install the `.deb` or run the `AppImage` from [Releases](https://github.com/gm0682020-hue/MT5TickDesk/releases).
2. Run the bridge installer script:
   ```sh
   /usr/share/cleanreplay/install-mt5.sh
   ```

---

## 2. Opening in MetaTrader 5 & Starting a Backtest

1. **Close MetaTrader 5 and reopen it.**
2. In **Navigator**, open **Expert Advisors**.
3. Drag and drop **`MT5TickDesk`** onto a chart to activate it.
   - *(Optional)* Enable **Allow DLL imports** in the **Common** tab if you want the desktop app to launch automatically with the EA.
4. Wait a moment until the indicator at the top turns green (**MT5 Connected**).
5. Click **Start New Session**, pick your **`.ctf`** data file (Soft4FX format), start date, and timeframe, and click **Start**.
6. To resume earlier work, click **Load Previous Session** from the home screen.

![MT5TickDesk Focus Bar on MetaTrader 5](./docs/screenshots/focus-bar.png)

### Simple Controls During Backtesting
- **Play / Pause:** Play button or `Space`
- **Step forward:** `.` for 1 tick, `Shift+.` for 1 candle
- **Speed slider:** Switch between **real time** and **ticks per second**
- **Save & backup:** Click **Save** to save chart time, drawings, journal entries, and settings (keeps up to 10 rolling backups)
- **Language:** Switch between **`فارسی` / `EN`** from the top bar

---

## 3. In-App Automatic Updates (App + Official Plugins)

- In **Settings → Plugins**, click **Check Updates** to check and install updates for both the app and the 15 official plugins.
- **Signed & verified:** Both the main app and official plugin updates are verified with **`Ed25519`** digital signatures.
- **Backup & rollback:** Before any update, a backup of your current settings, plugins, and MT5 bridge files is saved automatically. If an update fails, you can **Retry** or **Rollback** cleanly.
- **Auto-sync:** **Auto-update official** is ON by default (use the **Pin** button on any plugin to keep its current version). If the MT5 Expert Advisor is older than the app, the app copies the new `.ex5` and tells you to close and reopen MetaTrader 5.

---

## 4. Official Plugins (Free, MIT License)

All plugins can be turned on or off anytime under **Settings → Plugins**:

1. **Multi-File Catalog** — Connects multiple `.ctf` files for the same symbol seamlessly.
2. **Timezone Presets** — Sets chart time to your preferred zone (`NY Close`, `UTC`, London, New York, Tokyo, etc.).
3. **Hotkey Profiles** — Custom keyboard shortcuts for playback, stepping, and speed control.
4. **Jump Slots** — One-click buttons to jump to chosen hours of the day.
5. **Target Markers** — Draws a vertical line at a target time and hides it a few minutes beforehand without pausing.
6. **Quick Journal** — Blind keyboard-first trade journal (`1`/`2` Sell/Buy, `Q/W/E/R` setup, `A/S/D` outcome, `Enter` save).
7. **Paper Trader** — Simulated trading with draggable SL/TP lines on chart (**MetaQuotes Demo** accounts only).
8. **Journal Trader Link** — Connects simulated trades to Quick Journal and separates manual vs trade exports.
9. **Export Center** — Calculates stats and equity curve **only when exporting** (HTML, CSV, Markdown, or JSON).
10. **Session Persistence** — Periodic auto-save with up to 10 rolling backups.
11. **Drawings & Templates** — Saves and restores chart drawings and `.tpl` chart templates.
12. **News Calendar** — Offline economic calendar that hides actual results until release time.
13. **Sessions Overlay** — Shows active market session (Asia / London / New York) and countdown.
14. **Chart Snapshots** — Captures PNG chart snapshots inside each session folder (default hotkey `CapsLock`).
15. **Calm Dark Theme** — Minimal lightweight dark theme.

---

## Technical & Developer Section

### Building the `.exe` Installer from Source

#### Prerequisites
- **Rust** (`rustup` + `cargo`) and **MSVC Build Tools** (C++ workload)
- **Node.js 22+** and `npm`
- **Tauri CLI**: `npx @tauri-apps/cli` (or `cargo install tauri-cli`)
- *(Optional, only if modifying `mt5/MQL5/`)* **MetaEditor64.exe** (included with MetaTrader 5)

#### Build & Test Commands
```powershell
git clone https://github.com/gm0682020-hue/MT5TickDesk.git
cd MT5TickDesk

npm --prefix ui ci
npm --prefix ui run lint
npm --prefix ui run build
cargo test --workspace
```

*(Optional)* Recompile MQL5 bridge binaries into `src-tauri/resources/mt5/`:
```powershell
& "C:\Program Files\MetaTrader 5\MetaEditor64.exe" /compile:"mt5\MQL5\Experts\MT5TickDesk.mq5" /inc:"mt5\MQL5" /log:"mt5_ea.log"
& "C:\Program Files\MetaTrader 5\MetaEditor64.exe" /compile:"mt5\MQL5\Indicators\CleanReplay\CleanReplayHelper.mq5" /inc:"mt5\MQL5" /log:"mt5_helper.log"
Copy-Item "mt5\MQL5\Experts\MT5TickDesk.ex5" "src-tauri\resources\mt5\MT5TickDesk.ex5" -Force
Copy-Item "mt5\MQL5\Indicators\CleanReplay\CleanReplayHelper.ex5" "src-tauri\resources\mt5\CleanReplayHelper.ex5" -Force
```

Build the Windows installer:
```powershell
npx @tauri-apps/cli build
```
Output installers:
- `target\release\bundle\nsis\MT5TickDesk_<version>_x64-setup.exe`
- `target\release\bundle\msi\MT5TickDesk_<version>_x64_en-US.msi`

### Automated CI/CD & Releases
- **CI (`.github/workflows/ci.yml`):** Runs `npm lint/build`, `cargo test --workspace`, and the `OrderSend = 0` check on both **Windows and Linux**.
- **Release (`.github/workflows/release.yml`):** Triggered by `v*` tags; signs app bundles and all 15 official `.mtdplug` bundles with `Ed25519` (`TAURI_SIGNING_PRIVATE_KEY`), generates `latest.json` and `registry.json`, and **auto-publishes** only after every job passes.
- **One-Click Hotfix (`.github/workflows/hotfix.yml`):** `workflow_dispatch` version bump (`patch`/`minor`/`major`) + tag trigger.
- **Dependabot (`.github/dependabot.yml`):** Weekly PRs for Cargo, npm, and GitHub Actions.

### License & Technical Docs
- **Core, MT5 bridge, UI & packaging:** [PolyForm Noncommercial 1.0.0](./LICENSE) ([NOTICE](./NOTICE) · verbatim: [PolyForm-Noncommercial-1.0.0.txt](./docs/licenses/PolyForm-Noncommercial-1.0.0.txt)). Official link: `https://github.com/gm0682020-hue/MT5TickDesk`.
- **Plugin kernel, SDK & 15 official plugins:** [MIT License](./crates/plugins/LICENSE).
- **Docs:** [Architecture](./docs/ARCHITECTURE.md) · [Bidirectional Sockets](./docs/SOCKETS.md) · [Plugins Technical Guide](./docs/PLUGINS_TECHNICAL_GUIDE.md) · [Packaging & Updates](./docs/PLUGIN_PACKAGING_AND_UPDATES.md) · [Event Trace](./docs/EVENT_TRACE_AND_DIAGNOSTICS.md) · [Changelog](./CHANGELOG.md) · [Security](./SECURITY.md)
