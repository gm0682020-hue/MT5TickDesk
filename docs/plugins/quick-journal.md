# Micro-Architecture Guide: Blind Quick-Journal (`quick-journal`)

**English** · [فارسی](./quick-journal.fa.md) · **License:** `MIT` · **Source:** [official-plugins/quick-journal/](../../official-plugins/quick-journal/)

## 1. Purpose
Blind quick-log trade journal with strict keyboard FSM (1=Sell, 2=Buy, Q/W/E/R mixed multi/exclusive setups, A=TP, S=SL, D=BE, Enter=Save), 3-segment dock rail, and 5s Ctrl+Z undo.

## 2. Architecture Flow

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["quick-journal\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/quick-journal/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

## 3. Manifest & Capability Contract
- **ID:** `quick-journal`
- **API Version:** `2.1`
- **Permissions:** "data:read", "time:read", "storage:own", "hotkey:register", "ui:slots", "window:create"
- **Provides:** "journal@1"
- **Injects:** "time.projector?"
- **Activation Triggers:** "onStartup", "onSessionOpen", "onCommand:journal.save", "onSlot:drawer.tabs", "onSlot:bar.right", "onSlot:dock.rail", "onSlot:settings.tabs"
- **Memory Limit:** `32 MB`

### UI Contributions
- `journal-drawer` -> slot `drawer.tabs` (`iframe`) — Journal
- `journal-toggle` -> slot `bar.right` (`declarative`) — Journal
- `journal-rail` -> slot `dock.rail` (`declarative`) — Journal Rail
- `journal-schema` -> slot `settings.tabs` (`declarative`) — Journal Schema

### Commands
- `journal.dir.sell` — Journal: Direction Sell (default: `1`)
- `journal.dir.buy` — Journal: Direction Buy (default: `2`)
- `journal.res.tp` — Journal: Result TP (default: `A`)
- `journal.res.sl` — Journal: Result SL (default: `S`)
- `journal.res.be` — Journal: Result BE (default: `D`)
- `journal.save` — Journal: Save Trade (default: `Enter`)
- `journal.cancel` — Journal: Cancel / Reset Draft (default: `Escape`)
- `journal.undo` — Journal: Undo Last Action (default: `Ctrl+Z`)

## 4. Building From Scratch
1. Copy `template-plugin/` to a new folder named `quick-journal`.
2. Set `apiVersion: "2.1"`, `license: "MIT"`, and declare the exact permissions listed above in `manifest.json`.
3. Implement `export default function apply(ctx) { ... }` in `index.js` using only the public SDK (`mt5tickdesk-sdk.d.ts`) — zero private APIs, zero raw `fs` or `fetch`.
4. Register all timers, hooks, commands, and sibling windows inside `ctx.effect(() => { ... })` so LIFO teardown guarantees zero leaks on disable/reload.
5. Add `assets/icon.svg`, `README.md`, `README.fa.md`, `LICENSE`, and `mt5tickdesk-plugin.json`, then pack with `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug`.

## 5. Verification Checklist
- Loads cleanly in isolation with zero errors.
- Unloads/reloads cleanly with zero lingering chart objects, hotkeys, or windows.
- Validated by `cargo test --workspace`.
