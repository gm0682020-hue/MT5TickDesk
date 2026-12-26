# Module 4.1 — Windows 10/11 NSIS Installer (`src-tauri/windows/hooks.nsh`)

> **Goal:** True 1-click install on Windows 10/11: installs CleanReplay AND places `CleanReplayBridge.ex5` + `CleanReplayHelper.ex5` into the user's MetaTrader 5 terminal(s) safely.

---

## 1. NSIS Configuration Strategy
- **Tauri v2 bundler target:** `nsis` (`currentUser` or `perMachine` selectable; prefer **`perMachine` optional, default `currentUser`** so zero UAC friction for personal installs and easy `%LOCALAPPDATA%` access!).
- **WebView2 Handling:** Configure `webviewInstallMode: "downloadBootstrapper"` (tiny installer `~5–8 MB`; auto-installs WebView2 on older Win 10 builds missing it) — optional offline `embedBootstrapper` release variant if requested.
- **Bundled Tauri Resources:**
  - `resources/mt5/CleanReplayBridge.ex5`
  - `resources/mt5/CleanReplayHelper.ex5`
  - `resources/plugins/template-plugin/`

---

## 2. `hooks.nsh` Post-Install Flow (`NSIS_HOOK_POSTINSTALL`)

```mermaid
flowchart TD
  START["NSIS_HOOK_POSTINSTALL"] --> SCAN["Enumerate %APPDATA%\\MetaQuotes\\Terminal\\*\n(Skip 'Common', 'Community', non-hex folders)"]
  SCAN --> CHECK{"Contains MQL5\\Experts\n& origin.txt?"}
  CHECK -->|0 found| NOTE["Show quiet hint:\n'Run MT5 Installer Helper from Settings later'"]
  CHECK -->|1 found| COPY["Copy CleanReplayBridge.ex5 -> MQL5\\Experts\\CleanReplay\\\nCopy CleanReplayHelper.ex5 -> MQL5\\Indicators\\CleanReplay\\"]
  CHECK -->|2+ found| MULTI["List detected terminals (via origin.txt)\nInstall into all selected terminals"]
  COPY --> DONE["Write installed_mt5_paths.txt for clean uninstall"]
  MULTI --> DONE
  NOTE --> DONE
```

### Strict Safety Rules
- **NEVER** modify `config\`, `accounts.dat`, `common.ini`, `bases\`, `MQL5\Files\`, `MQL5\Profiles\`, or any existing user EA/indicator!
- **NEVER** copy over user's `legacy simulators` or `legacy EAs` — CleanReplay lives isolated inside `MQL5\Experts\CleanReplay\` and `MQL5\Indicators\CleanReplay\`.
- **Clean Uninstall (`NSIS_HOOK_POSTUNINSTALL`):** Removes only the exact files listed in `installed_mt5_paths.txt` (and empty `CleanReplay\` folders if empty), plus optionally sweeps empty `bases\Custom\ticks\RPL_*` folders only when zero files exist inside them. Never deletes `sessions/`, `profiles/`, or `.ctf` archives.
- **Process-in-Use Guard:** Check if `CleanReplay.exe` is running before upgrading; prompt user to close cleanly rather than force-killing an active session.
