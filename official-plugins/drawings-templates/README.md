# Drawings & Templates (`drawings-templates`)

**English** · [فارسی](./README.fa.md) · **License:** [MIT](./LICENSE) · **API:** `v2.1`

![Icon](./assets/icon.svg)

Saves and restores user-drawn MT5 chart objects (lines, boxes, fibos) AND chart .tpl templates in strict .tpl-first -> drawings-second order.

## How to Use
Drawings = your trendlines, rectangles, H-lines, fibs, and text. Templates (.tpl) = chart colors, grid, and indicators. On restore, .tpl always loads FIRST so drawings are never wiped.

## Contract Summary
- **Permissions:** "chart:drawings", "chart:template", "time:read", "storage:own", "ui:slots"
- **Provides:** none
- **Injects:** "time.projector?"
- **Activation:** "onStartup", "onSessionOpen", "onSlot:settings.tabs"
- **Default Memory Budget:** `32 MB`

### Contributed UI Slots
- `drawings-settings` -> slot `settings.tabs` (`declarative`) — Drawings & Templates

### Contributed Commands & Hotkeys
- None

## Deep Technical Guide
See [docs/plugins/drawings-templates.md](../../docs/plugins/drawings-templates.md) ([فارسی](../../docs/plugins/drawings-templates.fa.md)) for the Mermaid architecture diagram, internals, and build-from-scratch instructions.

## Install Descriptor
Use [`mt5tickdesk-plugin.json`](./mt5tickdesk-plugin.json) or package as `.mtdplug` via `scripts/pack-plugins.ps1`.
