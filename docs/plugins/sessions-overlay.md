# Micro-Architecture Guide: Market Sessions Overlay (`sessions-overlay`)

**English** · [فارسی](./sessions-overlay.fa.md) · **License:** `MIT` · **Source:** [official-plugins/sessions-overlay/](../../official-plugins/sessions-overlay/)

## 1. Purpose
Quiet Asia / London / New York session status pill with optional MT5 chart hairlines.

## 2. Architecture Flow

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["sessions-overlay\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/sessions-overlay/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

## 3. Manifest & Capability Contract
- **ID:** `sessions-overlay`
- **API Version:** `2.1`
- **Permissions:** "data:read", "time:read", "chart:draw", "storage:own", "ui:slots"
- **Provides:** none
- **Injects:** "time.projector?"
- **Activation Triggers:** "onSessionOpen", "onSlot:status.pills", "onSlot:settings.tabs"
- **Memory Limit:** `32 MB`

### UI Contributions
- `sessions-pill` -> slot `status.pills` (`declarative`) — Sessions
- `sessions-settings` -> slot `settings.tabs` (`declarative`) — Sessions Overlay

### Commands
- None

## 4. Building From Scratch
1. Copy `template-plugin/` to a new folder named `sessions-overlay`.
2. Set `apiVersion: "2.1"`, `license: "MIT"`, and declare the exact permissions listed above in `manifest.json`.
3. Implement `export default function apply(ctx) { ... }` in `index.js` using only the public SDK (`mt5tickdesk-sdk.d.ts`) — zero private APIs, zero raw `fs` or `fetch`.
4. Register all timers, hooks, commands, and sibling windows inside `ctx.effect(() => { ... })` so LIFO teardown guarantees zero leaks on disable/reload.
5. Add `assets/icon.svg`, `README.md`, `README.fa.md`, `LICENSE`, and `mt5tickdesk-plugin.json`, then pack with `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug`.

## 5. Verification Checklist
- Loads cleanly in isolation with zero errors.
- Unloads/reloads cleanly with zero lingering chart objects, hotkeys, or windows.
- Validated by `cargo test --workspace`.
