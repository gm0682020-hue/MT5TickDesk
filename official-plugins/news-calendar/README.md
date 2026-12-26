# Economic News Calendar (`news-calendar`)

**English** · [فارسی](./README.fa.md) · **License:** [MIT](./LICENSE) · **API:** `v2.1`

![Icon](./assets/icon.svg)

12-format offline news importer (incl. 92k-event simulator_ff_events.bin), .crnews binary index, blind actual masking, and per-event colored right-edge dock stripe.

## How to Use
Import any supported format (.bin, .json, .xml, .csv, .ics) in Settings -> News Calendar, then add watched keywords & colors to highlight matching replay days on the dock's right edge.

## Contract Summary
- **Permissions:** "data:read", "time:read", "chart:draw", "storage:own", "fs:ask", "ui:slots"
- **Provides:** none
- **Injects:** "time.projector?"
- **Activation:** "onStartup", "onSessionOpen", "onSlot:bar.right", "onSlot:dock.edge.right", "onSlot:drawer.tabs", "onSlot:settings.tabs"
- **Default Memory Budget:** `64 MB`

### Contributed UI Slots
- `news-pill` -> slot `bar.right` (`declarative`) — News
- `news-edge` -> slot `dock.edge.right` (`declarative`) — News Edge Stripe
- `news-drawer` -> slot `drawer.tabs` (`iframe`) — News
- `news-import` -> slot `settings.tabs` (`iframe`) — News Calendar

### Contributed Commands & Hotkeys
- None

## Deep Technical Guide
See [docs/plugins/news-calendar.md](../../docs/plugins/news-calendar.md) ([فارسی](../../docs/plugins/news-calendar.fa.md)) for the Mermaid architecture diagram, internals, and build-from-scratch instructions.

## Install Descriptor
Use [`mt5tickdesk-plugin.json`](./mt5tickdesk-plugin.json) or package as `.mtdplug` via `scripts/pack-plugins.ps1`.
