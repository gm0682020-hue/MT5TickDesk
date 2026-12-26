# Timezone Presets (`timezone-presets`)

**English** · [فارسی](./README.fa.md) · **License:** [MIT](./LICENSE) · **API:** `v2.1`

![Icon](./assets/icon.svg)

Projects UTC replay ticks into NY Close (UTC+2/+3), New York, London, Tokyo, UTC, or custom offset.

## How to Use
Switch chart clock presets (NY-Close, New York, London, Tokyo, UTC, custom offset) with full DST handling.

## Contract Summary
- **Permissions:** "kernel:time-projector", "time:read", "storage:own", "ui:slots"
- **Provides:** "time.projector@1"
- **Injects:** none
- **Activation:** "onStartup", "onSessionOpen", "onSlot:bar.right", "onSlot:settings.tabs"
- **Default Memory Budget:** `32 MB`

### Contributed UI Slots
- `tz-pill` -> slot `bar.right` (`declarative`) — Timezone
- `tz-settings` -> slot `settings.tabs` (`declarative`) — Timezones

### Contributed Commands & Hotkeys
- None

## Deep Technical Guide
See [docs/plugins/timezone-presets.md](../../docs/plugins/timezone-presets.md) ([فارسی](../../docs/plugins/timezone-presets.fa.md)) for the Mermaid architecture diagram, internals, and build-from-scratch instructions.

## Install Descriptor
Use [`mt5tickdesk-plugin.json`](./mt5tickdesk-plugin.json) or package as `.mtdplug` via `scripts/pack-plugins.ps1`.
