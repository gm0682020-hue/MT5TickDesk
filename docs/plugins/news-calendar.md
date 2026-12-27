# Micro-Architecture Guide: Economic News Calendar (`news-calendar`)

**English** · [فارسی](./news-calendar.fa.md) · **License:** `MIT` · **Source:** [official-plugins/news-calendar/](../../official-plugins/news-calendar/)

## 1. Purpose
12-format offline news importer (incl. 92k-event simulator_ff_events.bin), .crnews binary index, blind actual masking, and per-event colored right-edge dock stripe.

## 2. Architecture Flow

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["news-calendar\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/news-calendar/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

## 3. Manifest & Capability Contract
- **ID:** `news-calendar`
- **API Version:** `2.1`
- **Permissions:** "data:read", "time:read", "chart:draw", "storage:own", "fs:ask", "ui:slots"
- **Provides:** none
- **Injects:** "time.projector?"
- **Activation Triggers:** "onStartup", "onSessionOpen", "onSlot:bar.right", "onSlot:dock.edge.right", "onSlot:drawer.tabs", "onSlot:settings.tabs"
- **Memory Limit:** `64 MB`

### UI Contributions
- `news-pill` -> slot `bar.right` (`declarative`) — News
- `news-edge` -> slot `dock.edge.right` (`declarative`) — News Edge Stripe
- `news-drawer` -> slot `drawer.tabs` (`iframe`) — News
- `news-import` -> slot `settings.tabs` (`iframe`) — News Calendar

### Commands
- None

## 4. Building From Scratch
1. Copy `template-plugin/` to a new folder named `news-calendar`.
2. Set `apiVersion: "2.1"`, `license: "MIT"`, and declare the exact permissions listed above in `manifest.json`.
3. Implement `export default function apply(ctx) { ... }` in `index.js` using only the public SDK (`mt5tickdesk-sdk.d.ts`) — zero private APIs, zero raw `fs` or `fetch`.
4. Register all timers, hooks, commands, and sibling windows inside `ctx.effect(() => { ... })` so LIFO teardown guarantees zero leaks on disable/reload.
5. Add `assets/icon.svg`, `README.md`, `README.fa.md`, `LICENSE`, and `mt5tickdesk-plugin.json`, then pack with `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug`.

## 5. Verification Checklist
- Loads cleanly in isolation with zero errors.
- Unloads/reloads cleanly with zero lingering chart objects, hotkeys, or windows.
- Validated by `cargo test --workspace`.
