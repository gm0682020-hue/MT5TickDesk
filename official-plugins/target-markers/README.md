# Target Candle Markers (`target-markers`)

**English** · [فارسی](./README.fa.md) · **License:** [MIT](./LICENSE) · **API:** `v2.1`

![Icon](./assets/icon.svg)

Pre-marks target times (14:30) and hides them N minutes prior (14:25) without ever pausing replay.

## How to Use
Marks a target HH:MM candle with a vertical line that hides automatically N minutes before arrival (default 5 min) without pausing replay.

## Contract Summary
- **Permissions:** "data:read", "chart:draw", "time:read", "storage:own", "ui:slots"
- **Provides:** none
- **Injects:** "time.projector?"
- **Activation:** "onStartup", "onSessionOpen", "onSlot:bar.center", "onSlot:settings.tabs"
- **Default Memory Budget:** `32 MB`

### Contributed UI Slots
- `marker-pill` -> slot `bar.center` (`declarative`) — Target Marker
- `marker-settings` -> slot `settings.tabs` (`declarative`) — Target Markers

### Contributed Commands & Hotkeys
- None

## Deep Technical Guide
See [docs/plugins/target-markers.md](../../docs/plugins/target-markers.md) ([فارسی](../../docs/plugins/target-markers.fa.md)) for the Mermaid architecture diagram, internals, and build-from-scratch instructions.

## Install Descriptor
Use [`mt5tickdesk-plugin.json`](./mt5tickdesk-plugin.json) or package as `.mtdplug` via `scripts/pack-plugins.ps1`.
