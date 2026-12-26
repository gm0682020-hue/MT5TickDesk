# Calm Dark Theme (`theme-calm-dark`)

**English** · [فارسی](./README.fa.md) · **License:** [MIT](./LICENSE) · **API:** `v2.1`

![Icon](./assets/icon.svg)

Pure --cr-* CSS dark theme override with zero JavaScript runtime.

## How to Use
Pure CSS-only dark monochrome theme using zero QuickJS RAM.

## Contract Summary
- **Permissions:** "theme:override"
- **Provides:** none
- **Injects:** none
- **Activation:** "onStartup"
- **Default Memory Budget:** `32 MB`

### Contributed UI Slots
- None (CSS/headless)

### Contributed Commands & Hotkeys
- None

## Deep Technical Guide
See [docs/plugins/theme-calm-dark.md](../../docs/plugins/theme-calm-dark.md) ([فارسی](../../docs/plugins/theme-calm-dark.fa.md)) for the Mermaid architecture diagram, internals, and build-from-scratch instructions.

## Install Descriptor
Use [`mt5tickdesk-plugin.json`](./mt5tickdesk-plugin.json) or package as `.mtdplug` via `scripts/pack-plugins.ps1`.
