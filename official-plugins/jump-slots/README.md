# Smart Jump Slots (`jump-slots`)

**English** · [فارسی](./README.fa.md) · **License:** [MIT](./LICENSE) · **API:** `v2.1`

![Icon](./assets/icon.svg)

Flexible 0..N time-of-day teleport slots (+ Next) respecting chart timezone, skipping empty/gap days, and emitting before.jump/after.jump hooks.

## How to Use
Configure any number of HH:MM slots in Settings -> Jump Slots. Remove all slots to hide Next (or enable '+1 day same time' fallback). Plugins like chart-snap listen to before.jump.

## Contract Summary
- **Permissions:** "data:read", "replay:control", "time:read", "hotkey:register", "storage:own", "ui:slots"
- **Provides:** none
- **Injects:** "time.projector?"
- **Activation:** "onStartup", "onSessionOpen", "onSlot:bar.center", "onSlot:settings.tabs", "onCommand:jump.next"
- **Default Memory Budget:** `32 MB`

### Contributed UI Slots
- `jump-bar` -> slot `bar.center` (`declarative`) — Jump Slots
- `jump-settings` -> slot `settings.tabs` (`declarative`) — Jump Slots

### Contributed Commands & Hotkeys
- `jump.next` — Jump to Next Slot (default: `N`)

## Deep Technical Guide
See [docs/plugins/jump-slots.md](../../docs/plugins/jump-slots.md) ([فارسی](../../docs/plugins/jump-slots.fa.md)) for the Mermaid architecture diagram, internals, and build-from-scratch instructions.

## Install Descriptor
Use [`mt5tickdesk-plugin.json`](./mt5tickdesk-plugin.json) or package as `.mtdplug` via `scripts/pack-plugins.ps1`.
