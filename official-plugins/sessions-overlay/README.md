# Market Sessions Overlay (`sessions-overlay`)

**English** · [فارسی](./README.fa.md) · **License:** [MIT](./LICENSE) · **API:** `v2.1`

![Icon](./assets/icon.svg)

Quiet Asia / London / New York session status pill with optional MT5 chart hairlines.

## How to Use
Draws subtle London/NY/Asia session windows on the MT5 chart using your selected timezone.

## Contract Summary
- **Permissions:** "data:read", "time:read", "chart:draw", "storage:own", "ui:slots"
- **Provides:** none
- **Injects:** "time.projector?"
- **Activation:** "onSessionOpen", "onSlot:status.pills", "onSlot:settings.tabs"
- **Default Memory Budget:** `32 MB`

### Contributed UI Slots
- `sessions-pill` -> slot `status.pills` (`declarative`) — Sessions
- `sessions-settings` -> slot `settings.tabs` (`declarative`) — Sessions Overlay

### Contributed Commands & Hotkeys
- None

## Deep Technical Guide
See [docs/plugins/sessions-overlay.md](../../docs/plugins/sessions-overlay.md) ([فارسی](../../docs/plugins/sessions-overlay.fa.md)) for the Mermaid architecture diagram, internals, and build-from-scratch instructions.

## Install Descriptor
Use [`mt5tickdesk-plugin.json`](./mt5tickdesk-plugin.json) or package as `.mtdplug` via `scripts/pack-plugins.ps1`.
