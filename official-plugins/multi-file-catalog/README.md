# Multi-File Catalog (`multi-file-catalog`)

**English** · [فارسی](./README.fa.md) · **License:** [MIT](./LICENSE) · **API:** `v2.1`

![Icon](./assets/icon.svg)

Scans and stitches split .ctf tick archives into seamless non-overlapping symbol timelines with gap transparency.

## How to Use
Pick a folder of split .ctf tick archives to stitch them into one continuous timeline with transparent gap detection.

## Contract Summary
- **Permissions:** "kernel:data-provider", "fs:ask", "storage:own", "ui:slots", "hotkey:register"
- **Provides:** "data.provider@1"
- **Injects:** none
- **Activation:** "onStartup", "onSlot:bar.left", "onSlot:settings.tabs", "onCommand:catalog.add-files"
- **Default Memory Budget:** `32 MB`

### Contributed UI Slots
- `catalog-pill` -> slot `bar.left` (`declarative`) — Catalog
- `catalog-settings` -> slot `settings.tabs` (`iframe`) — Catalog

### Contributed Commands & Hotkeys
- `catalog.add-files` — Add .ctf Archive to Catalog (default: ``)
- `catalog.scan-folder` — Scan Folder for .ctf Archives (default: ``)

## Deep Technical Guide
See [docs/plugins/multi-file-catalog.md](../../docs/plugins/multi-file-catalog.md) ([فارسی](../../docs/plugins/multi-file-catalog.fa.md)) for the Mermaid architecture diagram, internals, and build-from-scratch instructions.

## Install Descriptor
Use [`mt5tickdesk-plugin.json`](./mt5tickdesk-plugin.json) or package as `.mtdplug` via `scripts/pack-plugins.ps1`.
