# Micro-Architecture Guide: Smart Jump Slots (`jump-slots`)

**English** · [فارسی](./jump-slots.fa.md) · **License:** `MIT` · **Source:** [official-plugins/jump-slots/](../../official-plugins/jump-slots/)

## 1. Purpose
Flexible 0..N time-of-day teleport slots (+ Next) respecting chart timezone, skipping empty/gap days, and emitting before.jump/after.jump hooks.

## 2. Architecture Flow

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["jump-slots\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/jump-slots/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

## 3. Manifest & Capability Contract
- **ID:** `jump-slots`
- **API Version:** `2.1`
- **Permissions:** "data:read", "replay:control", "time:read", "hotkey:register", "storage:own", "ui:slots"
- **Provides:** none
- **Injects:** "time.projector?"
- **Activation Triggers:** "onStartup", "onSessionOpen", "onSlot:bar.center", "onSlot:settings.tabs", "onCommand:jump.next"
- **Memory Limit:** `32 MB`

### UI Contributions
- `jump-bar` -> slot `bar.center` (`declarative`) — Jump Slots
- `jump-settings` -> slot `settings.tabs` (`declarative`) — Jump Slots

### Commands
- `jump.next` — Jump to Next Slot (default: `N`)

## 4. Building From Scratch
1. Copy `template-plugin/` to a new folder named `jump-slots`.
2. Set `apiVersion: "2.1"`, `license: "MIT"`, and declare the exact permissions listed above in `manifest.json`.
3. Implement `export default function apply(ctx) { ... }` in `index.js` using only the public SDK (`mt5tickdesk-sdk.d.ts`) — zero private APIs, zero raw `fs` or `fetch`.
4. Register all timers, hooks, commands, and sibling windows inside `ctx.effect(() => { ... })` so LIFO teardown guarantees zero leaks on disable/reload.
5. Add `assets/icon.svg`, `README.md`, `README.fa.md`, `LICENSE`, and `mt5tickdesk-plugin.json`, then pack with `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug`.

## 5. Verification Checklist
- Loads cleanly in isolation with zero errors.
- Unloads/reloads cleanly with zero lingering chart objects, hotkeys, or windows.
- Validated by `cargo test --workspace`.
