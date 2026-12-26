# MT5TickDesk

**English** · [فارسی](./README.fa.md)

Offline tick-by-tick chart replay and manual backtesting companion for MetaTrader 5. It reads historical `.ctf` tick files and streams them onto native MT5 **Custom Symbol** charts (`RPL_<SYMBOL>`), so your own indicators, templates, and chart drawings stay inside MetaTrader 5.

- **Who it is for:** Discretionary traders who want to practice on historical tick data inside MT5 without broker trading calls or external cloud accounts.
- **No trading execution:** `MT5TickDesk.ex5` contains zero `OrderSend`, `PositionOpen`, or account credential code.
- **MetaQuotes Demo Only for Simulated Trading:** If you enable the `paper-trader` simulated trading plugin, always connect MetaTrader 5 to a **MetaQuotes Demo** account — never a real broker account. Simulated order placement automatically locks if MT5 reports a real account (`ACCOUNT_TRADE_MODE_REAL`).

![MT5TickDesk Workspace Home](./docs/screenshots/workspace-home.png)
![MT5TickDesk Focus Bar over MetaTrader 5](./docs/screenshots/focus-bar.png)

## Step-by-Step Installation (Beginners)

### Windows 10 / 11

1. **Download the installer** from the [official Releases page](https://github.com/gm0682020-hue/MT5TickDesk/releases). Download both `MT5TickDesk_<version>_x64-setup.exe` and `SHA256SUMS.txt`.
2. *(Recommended)* **Verify the file hash** in PowerShell:
   ```powershell
   Get-FileHash .\MT5TickDesk_*_x64-setup.exe -Algorithm SHA256
   ```
   Compare the output with `SHA256SUMS.txt`.
3. **Run the installer** (`MT5TickDesk_*_x64-setup.exe`):
   - On **MetaTrader 5 Bridge Setup**, leave auto-install checked (or click **Browse...** and pick your portable MT5 folder if not listed).
   - On **Official Plugins Pack**, keep the plugins you want (you can change or disable any plugin later inside the app).
   - Click **Next** and **Finish**. Existing broker accounts, indicators, and EAs are never modified.
4. **Attach the bridge inside MetaTrader 5:**
   - Open MetaTrader 5.
   - Open the **Navigator** panel (`Ctrl+N`), right-click **Expert Advisors**, and click **Refresh**.
   - Open any idle chart (for example, `EURUSD` H1) and drag **MT5TickDesk** onto it.
   - To make **MT5TickDesk** launch automatically when you attach the EA, check **Allow DLL imports** in the **Common** tab and click **OK**. *(Auto-launch uses only the fixed `%LOCALAPPDATA%\MT5TickDesk\cleanreplay.exe` path — never `install_path.txt` — or you can leave DLL imports off and open MT5TickDesk from the Start Menu.)*
5. **Start your backtest:**
   - Wait for the **MT5TickDesk** window to open (or open it from the Start Menu) and check that the top-right status turns green (**MT5 Connected**).
   - Click **Start a new session**, select a `.ctf` tick file, pick your start date, timeframe, and timezone, then click **Start Backtest**.

> **Tip:** To use Persian (RTL) or English (LTR), click the **`فارسی` / `EN`** button in the top-right corner of the home screen or inside **Settings**. The `Vazirmatn` font is bundled inside the app.

### Linux (Wine / Bottles)

1. Install the `.deb` package from Releases (or run the AppImage).
2. Run the helper script to copy `MT5TickDesk.ex5` and `CleanReplayHelper.ex5` into your Wine/Bottles MT5 terminal:
   ```sh
   /usr/share/cleanreplay/install-mt5.sh --dry-run
   /usr/share/cleanreplay/install-mt5.sh
   ```
   If MT5 is in a custom prefix, pass `--terminal-dir <path-to-MetaQuotes/Terminal/<32-hex-id>>`.
3. Follow steps 4–5 above.

## Known Limitations

- **Supported input format:** Historical replay reads `.ctf` tick archives only (CSV→`.ctf` conversion is not yet included).
- **24/7 symbols & DST fall-back:** Crypto/24-7 `.ctf` files contain ticks during DST overlap hours; the wizard detects 24/7 data and defaults to fixed `UTC` so candles are never compressed.
- **No automated trade fills:** This tool is built for manual visual replay and journaling; draw your own lines and log outcomes in Quick Journal.
- **No Ed25519 plugin signatures yet:** Remote `.mtdplug` installs require a 64-hex `SHA-256` digest, which checks file integrity against the source URL, not publisher identity.
- **Untested on Linux/Wine in this build:** The `install-mt5.sh` script is syntax-checked and dry-run verified; live end-to-end tests were run on Windows 11.

## License

- **Core app, MT5 bridge, UI & packaging:** [PolyForm Noncommercial 1.0.0](./LICENSE) with the Brand / Anti-Promotion / Official-Link-Only Addendum ([NOTICE](./NOTICE)). Personal and noncommercial use with attribution is allowed; brokers, firms, and influencers may not promote, bundle, or mirror it — link only to `https://github.com/gm0682020-hue/MT5TickDesk`.
- **Plugin kernel, SDK, schemas & all 13 official plugins:** [MIT License](./crates/plugins/LICENSE).

## More Docs

- [Architecture](./docs/ARCHITECTURE.md) · [Plugins Technical Guide](./docs/PLUGINS_TECHNICAL_GUIDE.md) · [Packaging & Updates](./docs/PLUGIN_PACKAGING_AND_UPDATES.md) · [Journal FSM & Dock](./docs/JOURNAL_FSM_AND_DOCK.md) · [Event Trace](./docs/EVENT_TRACE_AND_DIAGNOSTICS.md) · [Security Policy](./SECURITY.md)
