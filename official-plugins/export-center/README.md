# Export Center (`export-center`)

**English** · [فارسی](./README.fa.md) · **License:** [MIT](./LICENSE) · **API:** `v2.1`

![Icon](./assets/icon.svg)

Computes TradeMetrix KPIs and #1A1A1A equity curve strictly on export, producing offline HTML, CSV, Markdown, and JSON.

## How to Use
Open Studio -> Export to generate a self-contained HTML report (statistics live strictly in export, never during blind replay), CSV, JSON, or Markdown.

## Contract Summary
- **Permissions:** "journal:read", "export:register", "fs:ask", "storage:own", "ui:slots"
- **Provides:** none
- **Injects:** "journal@1"
- **Activation:** "onSlot:settings.tabs", "onSlot:export.sections"
- **Default Memory Budget:** `32 MB`

### Contributed UI Slots
- `export-panel` -> slot `settings.tabs` (`iframe`) — Export
- `export-summary` -> slot `export.sections` (`declarative`) — Export

### Contributed Commands & Hotkeys
- None

## Deep Technical Guide
See [docs/plugins/export-center.md](../../docs/plugins/export-center.md) ([فارسی](../../docs/plugins/export-center.fa.md)) for the Mermaid architecture diagram, internals, and build-from-scratch instructions.

## Install Descriptor
Use [`mt5tickdesk-plugin.json`](./mt5tickdesk-plugin.json) or package as `.mtdplug` via `scripts/pack-plugins.ps1`.
