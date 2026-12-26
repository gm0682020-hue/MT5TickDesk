# Chart Snapshots (`chart-snap`)

**English** · [فارسی](./README.fa.md) · **License:** [MIT](./LICENSE) · **API:** `v2.1`

![Icon](./assets/icon.svg)

Captures real PNG chart snapshots preserving exact MT5 zoom & timeframe into <save>/snapshots/, with focus-scoped CapsLock hotkey and optional auto-snap before Next jump.

## How to Use
Press CapsLock (while MT5TickDesk or MT5 is focused and not typing) or click Snap. Rebind/disable anytime to restore normal CapsLock immediately.

## Contract Summary
- **Permissions:** "data:read", "chart:snap", "hotkey:register", "storage:own", "ui:slots"
- **Provides:** none
- **Injects:** none
- **Activation:** "onStartup", "onSessionOpen", "onCommand:chart-snap.capture", "onSlot:bar.right", "onSlot:settings.tabs", "onSlot:export.sections"
- **Default Memory Budget:** `32 MB`

### Contributed UI Slots
- `snap-btn` -> slot `bar.right` (`declarative`) — Snap
- `snap-settings` -> slot `settings.tabs` (`declarative`) — Chart Snapshots
- `snap-export` -> slot `export.sections` (`declarative`) — Chart Snapshots

### Contributed Commands & Hotkeys
- `chart-snap.capture` — Capture Chart Snapshot (PNG) (default: `CapsLock`)

## Deep Technical Guide
See [docs/plugins/chart-snap.md](../../docs/plugins/chart-snap.md) ([فارسی](../../docs/plugins/chart-snap.fa.md)) for the Mermaid architecture diagram, internals, and build-from-scratch instructions.

## Install Descriptor
Use [`mt5tickdesk-plugin.json`](./mt5tickdesk-plugin.json) or package as `.mtdplug` via `scripts/pack-plugins.ps1`.
