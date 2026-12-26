# MT5TickDesk

[فارسی](./README.md) · **English**

[![CI](https://github.com/gm0682020-hue/MT5TickDesk/actions/workflows/ci.yml/badge.svg)](https://github.com/gm0682020-hue/MT5TickDesk/actions/workflows/ci.yml)
[![Latest Release](https://img.shields.io/github/v/release/gm0682020-hue/MT5TickDesk)](https://github.com/gm0682020-hue/MT5TickDesk/releases)
[![Core License](https://img.shields.io/badge/Core-PolyForm%20NC%201.0-111827.svg)](./LICENSE)
[![Plugins License](https://img.shields.io/badge/Plugins%20%26%20SDK-MIT-059669.svg)](./crates/plugins/LICENSE)

Offline tick-by-tick chart replay and manual backtesting companion for **MetaTrader 5**. It reads historical `.ctf` tick files and streams them onto native MT5 **Custom Symbol** charts (`RPL_<SYMBOL>`), so your own indicators, templates, and chart drawings stay inside MetaTrader 5.

- **Who it is for:** Discretionary traders who want to practice on historical tick data inside MT5 without broker trading calls, cloud services, or online accounts.
- **Zero trading execution (`OrderSend = 0`):** `MT5TickDesk.ex5` and `CleanReplayHelper.ex5` contain zero `OrderSend`, `PositionOpen`, `CTrade`, or account-credential code.
- **MetaQuotes Demo Only for Simulated Trading:** If you enable the optional `paper-trader` plugin, always connect MetaTrader 5 to a **MetaQuotes Demo** account — never a real broker account. Simulated order placement automatically locks if MT5 reports a real account (`ACCOUNT_TRADE_MODE_REAL`).

![MT5TickDesk Workspace Home](./docs/screenshots/workspace-home.png)
![MT5TickDesk Focus Bar over MetaTrader 5](./docs/screenshots/focus-bar.png)

<sub>Screenshots above are from the `v2.1` desktop UI.</sub>

## Key Features

- **Lossless tick replay microkernel:** Binary `.ctf` streaming over exact 60-byte `MqlTick` + `CRTB` (CRC-32) frames, fast forward seek across multi-year files without blocking, M1 bar healing guard, and mandatory `error 5310` monotonic clock clamping.
- **Bidirectional Socket Architecture (`Kernel v4`):** Neutral capability-gated sockets connecting **Plugin ⇄ Plugin**, **Plugin ⇄ Core**, and **Plugin ⇄ MT5** (single-surface ARGB `OBJ_BITMAP_LABEL` HUD, viewport/pointer/drag events, symbol specs, and account mode) — see [docs/SOCKETS.md](./docs/SOCKETS.md).
- **15 standalone official MIT plugins:** Everything outside pure replay runs inside sandboxed `rquickjs` plugins with automatic `generation_id` cleanup on disable, reload, uninstall, or disconnect.
- **Keyboard-first Blind Quick-Journal:** Zero live win-rate stats during replay (`1=Sell`, `2=Buy`, `Q/W/E/R+` setups, `A=TP`, `S=SL`, `D=BE`, `Enter=Save`) stamped strictly with replay date, plus `journal-addon-trader` for `Manual` / `Trade` / `Master` export separation.
- **Per-session workspace (`MT5TickDesk_Workspace`):** Creates a dedicated folder immediately for every new session, stores PNG snapshots inside it, keeps **10 verified rolling backups** (`SHA-256`), and prompts on session delete to remove or archive snapshots.
- **30-day compressed Event Trace:** Correlated span logging with `.jsonl.gz` retention (30 days), panic crash hook, secret/path redaction, and Diagnostic Zip export.
- **Offline bilingual UI:** Full **Persian (RTL)** and **English (LTR)** support with bundled **Vazirmatn** font and plugin-extensible language packs (`contributes.locales`).

## 15 Official Plugins (`MIT`)

Every plugin below runs strictly on the public SDK and can be toggled or configured from **Plugins**:

| Plugin | Version | Service / Extension | Summary |
|---|---|---|---|
| [`multi-file-catalog`](./docs/plugins/multi-file-catalog.md) | `2.1.0` | `data.provider@1` | Stitches split `.ctf` archives without overlap and surfaces data gaps |
| [`timezone-presets`](./docs/plugins/timezone-presets.md) | `2.1.0` | `time.projector@1` | Chart timezone presets (`NY Close`, `UTC`, `New York`, `London`, `Tokyo`, custom) |
| [`hotkey-profiles`](./docs/plugins/hotkey-profiles.md) | `2.1.0` | — | Rebindable shortcuts synced with MT5 charts (incl. focus-scoped `CapsLock`) |
| [`jump-slots`](./docs/plugins/jump-slots.md) | `2.1.0` | — | One-click time-of-day jumps respecting active timezone and gaps |
| [`target-markers`](./docs/plugins/target-markers.md) | `2.1.0` | — | Vertical target line that hides `N` min before target without pausing replay |
| [`quick-journal`](./docs/plugins/quick-journal.md) | `2.1.0` | `journal@1` | Blind keyboard-first trade journal stamped with replay date only |
| [`paper-trader`](./docs/plugins/paper-trader.md) | `1.0.0` | `trader@1` | Simulated trading (**MetaQuotes Demo only**, `OrderSend = 0`) with `canvas`/`webview` bar, spread/commission & SL/TP drag |
| [`journal-addon-trader`](./docs/plugins/journal-addon-trader.md) | `1.0.0` | `extends: quick-journal` | Origin tagging (`manual`/`simulated`/`hybrid`) & 3-way export buckets |
| [`export-center`](./docs/plugins/export-center.md) | `2.1.0` | — | On-export analytics & offline `HTML`, `CSV`, `Markdown`, `JSON` reports |
| [`session-persistence`](./docs/plugins/session-persistence.md) | `2.1.0` | `session.manager@1` | Atomic save/load, auto-save, and 10 SHA-256-verified rolling backups |
| [`drawings-templates`](./docs/plugins/drawings-templates.md) | `2.1.0` | — | Saves/restores user drawings and sanitized `.tpl` chart templates |
| [`news-calendar`](./docs/plugins/news-calendar.md) | `2.1.0` | — | 12-format offline economic calendar with blind `actual` masking |
| [`sessions-overlay`](./docs/plugins/sessions-overlay.md) | `2.1.0` | — | Asia / London / New York status pill and optional boundary lines |
| [`chart-snap`](./docs/plugins/chart-snap.md) | `2.1.0` | `snap@1` | Real PNG snapshots with `ReplayMoment` sidecar, viewport calibration & Blind Vault |
| [`theme-calm-dark`](./docs/plugins/theme-calm-dark.md) | `2.1.0` | — | Pure `--cr-*` CSS dark theme (`0 B` JS heap) |

## Step-by-Step Installation (Beginners)

### Windows 10 / 11

1. **Download the installer** from the [official Releases page](https://github.com/gm0682020-hue/MT5TickDesk/releases). Download both `MT5TickDesk_<version>_x64-setup.exe` and `SHA256SUMS.txt`.
2. *(Recommended)* **Verify the file hash** in PowerShell:
   ```powershell
   Get-FileHash .\MT5TickDesk_*_x64-setup.exe -Algorithm SHA256
   ```
   Compare the output with `SHA256SUMS.txt`.
3. **Run the installer:**
   - On **MetaTrader 5 Bridge Setup**, leave auto-install checked (or click **Browse...** to pick a portable MT5 folder).
   - On **Official Plugins Pack**, keep the plugins you want (you can toggle any of the 15 plugins later inside the app).
   - Click **Next** and **Finish**. Existing broker accounts, indicators, and EAs are never modified.
4. **Attach the bridge inside MetaTrader 5:**
   - Open MetaTrader 5, open **Navigator** (`Ctrl+N`), right-click **Expert Advisors**, and click **Refresh**.
   - Drag **MT5TickDesk** onto any idle chart (e.g., `EURUSD` H1).
   - To launch **MT5TickDesk** automatically when attaching the EA, check **Allow DLL imports** in **Common** and click **OK**. *(Auto-launch uses only the fixed `%LOCALAPPDATA%\MT5TickDesk\cleanreplay.exe` path — never `install_path.txt` — or leave DLL imports off and start it from the Start Menu.)*
5. **Start your backtest:**
   - Confirm the top-right status turns green (**MT5 Connected**).
   - Click **Start a new session**, select a `.ctf` tick file, pick start date, timeframe, and timezone, then click **Start Backtest**.

### Linux (Wine / Bottles)

1. Install the `.deb` package from Releases (or run the AppImage).
2. Run the helper script to copy `MT5TickDesk.ex5` and `CleanReplayHelper.ex5` into your Wine/Bottles MT5 terminal:
   ```sh
   /usr/share/cleanreplay/install-mt5.sh --dry-run
   /usr/share/cleanreplay/install-mt5.sh
   ```
   Pass `--terminal-dir <path-to-MetaQuotes/Terminal/<32-hex-id>>` for custom prefixes, then follow steps 4–5 above.

## Build & Test from Source

```powershell
npm --prefix ui ci
npm --prefix ui run lint
npm --prefix ui run build
cargo test --workspace
```

## Current Status & Known Limitations

- **Supported input format:** Historical replay reads `.ctf` tick archives only (CSV→`.ctf` conversion is not yet included).
- **24/7 symbols & DST fall-back:** The wizard detects 24/7 `.ctf` files and defaults to fixed `UTC` so candles are never compressed.
- **Simulated trading (`paper-trader`):** The core EA contains zero `OrderSend` calls. Paper trading runs purely inside the local `paper-trader` plugin and is intended strictly for **MetaQuotes Demo** accounts (auto-locks on real accounts).
- **No Ed25519 plugin signatures yet:** Remote `.mtdplug` installs require a 64-hex `SHA-256` digest and explicit approval for new permissions, verifying file integrity against the source URL rather than publisher identity.
- **Test coverage:** Verified live on Windows 11 and in Ubuntu 22.04 CI; `install-mt5.sh` is syntax-checked (`sh -n`) and dry-run verified (end-to-end interactive Wine testing is pending).
- **Release tag note:** The existing `v2.1.0` Release reflects the earlier 13-plugin snapshot; `main` currently carries `v2.1.1` (15 plugins, Kernel v4 sockets, and EGM audit fixes) with green CI.

## License

- **Core app, MT5 bridge, UI & packaging:** [PolyForm Noncommercial 1.0.0](./LICENSE) with the Brand / Anti-Promotion / Official-Link-Only Addendum ([NOTICE](./NOTICE) · verbatim license: [PolyForm-Noncommercial-1.0.0.txt](./docs/licenses/PolyForm-Noncommercial-1.0.0.txt)). Personal and noncommercial use with attribution is allowed; brokers, firms, and influencers may not promote, bundle, or mirror it — link only to `https://github.com/gm0682020-hue/MT5TickDesk`.
- **Plugin kernel, SDK, schemas & all 15 official plugins:** [MIT License](./crates/plugins/LICENSE).

## More Docs

- [Architecture](./docs/ARCHITECTURE.md) · [Bidirectional Sockets (`SOCKETS`)](./docs/SOCKETS.md) · [Plugins Technical Guide](./docs/PLUGINS_TECHNICAL_GUIDE.md)
- [Packaging & Updates](./docs/PLUGIN_PACKAGING_AND_UPDATES.md) · [Journal FSM & Dock](./docs/JOURNAL_FSM_AND_DOCK.md) · [Event Trace](./docs/EVENT_TRACE_AND_DIAGNOSTICS.md)
- [Changelog](./CHANGELOG.md) · [Contributing](./CONTRIBUTING.md) · [Security Policy](./SECURITY.md) · [License Notice](./NOTICE)
