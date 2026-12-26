# Blind Quick-Journal (`quick-journal`)

**English** · [فارسی](./README.fa.md) · **License:** [MIT](./LICENSE) · **API:** `v2.1`

![Icon](./assets/icon.svg)

Blind quick-log trade journal with strict keyboard FSM (1=Sell, 2=Buy, Q/W/E/R mixed multi/exclusive setups, A=TP, S=SL, D=BE, Enter=Save), 3-segment dock rail, and 5s Ctrl+Z undo.

## How to Use
Press 1 (Sell) or 2 (Buy) -> setup key(s) Q/W/E/R (in-level edits allowed) -> A (TP), S (SL), or D (BE) -> Enter to save. Any skipped or backward step resets to empty. Esc cancels. Mixed multi + exclusive setups follow Last Decision Wins.

## Contract Summary
- **Permissions:** "data:read", "time:read", "storage:own", "hotkey:register", "ui:slots", "window:create"
- **Provides:** "journal@1"
- **Injects:** "time.projector?"
- **Activation:** "onStartup", "onSessionOpen", "onCommand:journal.save", "onSlot:drawer.tabs", "onSlot:bar.right", "onSlot:dock.rail", "onSlot:settings.tabs"
- **Default Memory Budget:** `32 MB`

### Contributed UI Slots
- `journal-drawer` -> slot `drawer.tabs` (`iframe`) — Journal
- `journal-toggle` -> slot `bar.right` (`declarative`) — Journal
- `journal-rail` -> slot `dock.rail` (`declarative`) — Journal Rail
- `journal-schema` -> slot `settings.tabs` (`declarative`) — Journal Schema

### Contributed Commands & Hotkeys
- `journal.dir.sell` — Journal: Direction Sell (default: `1`)
- `journal.dir.buy` — Journal: Direction Buy (default: `2`)
- `journal.res.tp` — Journal: Result TP (default: `A`)
- `journal.res.sl` — Journal: Result SL (default: `S`)
- `journal.res.be` — Journal: Result BE (default: `D`)
- `journal.save` — Journal: Save Trade (default: `Enter`)
- `journal.cancel` — Journal: Cancel / Reset Draft (default: `Escape`)
- `journal.undo` — Journal: Undo Last Action (default: `Ctrl+Z`)

## Deep Technical Guide
See [docs/plugins/quick-journal.md](../../docs/plugins/quick-journal.md) ([فارسی](../../docs/plugins/quick-journal.fa.md)) for the Mermaid architecture diagram, internals, and build-from-scratch instructions.

## Install Descriptor
Use [`mt5tickdesk-plugin.json`](./mt5tickdesk-plugin.json) or package as `.mtdplug` via `scripts/pack-plugins.ps1`.
