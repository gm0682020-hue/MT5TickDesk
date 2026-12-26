# Hotkey Profiles (`hotkey-profiles`)

**English** · [فارسی](./README.fa.md) · **License:** [MIT](./LICENSE) · **API:** `v2.1`

![Icon](./assets/icon.svg)

Dynamic keyboard shortcut hub aggregating actions from all active plugins (1=Sell, 2=Buy, A=TP, S=SL, D=BE, Enter=Save, CapsLock=Snap when focused).

## How to Use
Switch profiles or click any row to rebind. Every plugin that registers actions appears automatically below.

## Contract Summary
- **Permissions:** "hotkey:register", "replay:control", "data:read", "storage:own", "ui:slots"
- **Provides:** none
- **Injects:** "time.projector?"
- **Activation:** "onStartup", "onSlot:settings.tabs"
- **Default Memory Budget:** `32 MB`

### Contributed UI Slots
- `hotkey-settings` -> slot `settings.tabs` (`declarative`) — Hotkeys

### Contributed Commands & Hotkeys
- `hotkeys.play-pause` — Play / Pause Replay (default: `Space`)
- `hotkeys.step-tick` — Step +1 Tick (default: `.`)
- `hotkeys.step-bar` — Step +1 Bar (M5) (default: `Shift+.`)

## Deep Technical Guide
See [docs/plugins/hotkey-profiles.md](../../docs/plugins/hotkey-profiles.md) ([فارسی](../../docs/plugins/hotkey-profiles.fa.md)) for the Mermaid architecture diagram, internals, and build-from-scratch instructions.

## Install Descriptor
Use [`mt5tickdesk-plugin.json`](./mt5tickdesk-plugin.json) or package as `.mtdplug` via `scripts/pack-plugins.ps1`.
