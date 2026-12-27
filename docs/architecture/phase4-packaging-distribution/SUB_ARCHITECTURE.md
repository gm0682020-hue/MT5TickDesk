# Phase 4 Sub-Architecture — Packaging, Installers & Distribution

> **Goal:** 1-click install on **Windows 10/11** (`NSIS .exe`) and **Linux** (`.AppImage` / `.deb` + `install-mt5.sh` for Wine/Bottles), with automatic MT5 bridge installation, clean uninstall, zero telemetry, and verified SHA-256 release manifests.  
> **Status:** Implemented (`MT5TickDesk v3.0.0`).

---

## 1. Distribution Matrix (`Core` + Selectable `official-plugins/` Pack)

> **Microkernel Packaging:** Core installs barebones replay (`Crisp Light`, MT5 bridge, Plugin Kernel, Item 16 `Win32 Anchor/Focus`). Alongside it, the installer/release ships the **15 Official Standalone Plugins** inside `official-plugins/` so users pick exactly which plugins to install/enable (0-plugin minimalists or full-suite backtesters!).

| Target OS | Artifact | Embedded Runtime | MT5 Bridge Setup | Notes |
|---|---|---|---|---|
| **Windows 10/11 (`x86_64`)** | `MT5TickDesk_<ver>_x64-setup.exe` (NSIS) | WebView2 (`downloadBootstrapper` / `embedBootstrapper` fallback for older Win 10) | Automatic via `src-tauri/windows/hooks.nsh` (scans `%APPDATA%\MetaQuotes\Terminal\*`) | Optional Start Menu & Desktop shortcuts; NO Windows 7/8 support needed |
| **Linux (`x86_64`)** | `MT5TickDesk_<ver>_amd64.AppImage` | System `WebKitGTK 4.1` (bundled launcher wrapper for NVIDIA/Wayland) | `install-mt5.sh` (detects Wine / Bottles / CrossOver MT5 folders) | Portable; runs anywhere on Ubuntu 22.04+, Arch, Fedora |
| **Linux Debian/Ubuntu** | `MT5TickDesk_<ver>_amd64.deb` | Declares `libwebkit2gtk-4.1-0` dependency | Same `install-mt5.sh` helper included in `/usr/share/cleanreplay/` | Clean `apt` install/remove |
| **Release Integrity** | `SHA256SUMS.txt` | — | SHA-256 for `.exe`, `.AppImage`, `.deb`, `MT5TickDesk.ex5`, `CleanReplayHelper.ex5`, `.mtdplug`, `latest.json`, `registry.json` | Published alongside GitHub Release |

---

## 2. End-to-End Release & Install Flow

```mermaid
flowchart LR
  TAG["Git tag vX.Y.Z"] --> CI["GitHub Actions (.github/workflows/release.yml)"]
  CI --> WIN["windows-latest\nBuild Rust + UI + NSIS .exe\nBundle .ex5 resources"]
  CI --> LIN["ubuntu-22.04\nBuild Rust + UI + .AppImage & .deb\nBundle .ex5 + install-mt5.sh"]
  WIN --> SUM["Generate SHA256SUMS.txt"]
  LIN --> SUM
  SUM --> REL["Draft GitHub Release\n(Manual smoke-test -> Publish)"]
  REL --> INST["User 1-Click Install\nInstalls CleanReplay + .ex5 into MT5\nNever deletes sessions/ or .ctf!"]
```

---

## 3. Data Preservation Contract Across Upgrades & Uninstall
- **Upgrades** overwrite binaries (`CleanReplay.exe`, `CleanReplayBridge.ex5`, `CleanReplayHelper.ex5`) while preserving **100%** of:
  - `<AppData>/CleanReplay/sessions/`
  - `<AppData>/CleanReplay/profiles/`
  - `<AppData>/CleanReplay/plugins/`
  - `<AppData>/CleanReplay/news_cache/`
  - All user `.ctf` files and MT5 broker accounts/configs!
- **Uninstall** removes binaries and `.ex5` files cleanly, and **asks explicitly** before removing user sessions/profiles (default: KEEP user data!).

---

## 4. Module Specs Index
1. [01-windows-installer.md](./modules/01-windows-installer.md) — NSIS `.exe`, WebView2 handling, `hooks.nsh` multi-terminal MT5 detection, safe uninstall.
2. [02-linux-and-ci.md](./modules/02-linux-and-ci.md) — `.AppImage`/`.deb`, Wayland/NVIDIA launch wrapper, Wine `install-mt5.sh`, GitHub Actions CI & `template-plugin/`.

---

## 5. Mandatory Phase 4 Acceptance Gate
- Clean NSIS dry-run install/upgrade/uninstall verified on Windows (`hooks.nsh` installs `.ex5` into selected MT5 terminal without touching `config/`, `bases/<broker-demo>`, or other accounts).
- Linux CI matrix (`ubuntu-22.04`) produces valid `.AppImage` and `.deb` with `0` missing symbols.
- `SHA256SUMS.txt` matches every generated artifact byte-for-byte.
- End-to-end Persian quick-start guide delivered (`docs/QUICKSTART_FA.md`).
