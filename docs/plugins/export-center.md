# Micro-Architecture Guide: Export Center (`export-center`)

**English** · [فارسی](./export-center.fa.md) · **License:** `MIT` · **Source:** [official-plugins/export-center/](../../official-plugins/export-center/)

## 1. Purpose
Computes TradeMetrix KPIs and #1A1A1A equity curve strictly on export, producing offline HTML, CSV, Markdown, and JSON.

## 2. Architecture Flow

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["export-center\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/export-center/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

## 3. Manifest & Capability Contract
- **ID:** `export-center`
- **API Version:** `2.1`
- **Permissions:** "journal:read", "export:register", "fs:ask", "storage:own", "ui:slots"
- **Provides:** none
- **Injects:** "journal@1?"
- **Activation Triggers:** "onSlot:settings.tabs", "onSlot:export.sections"
- **Memory Limit:** `32 MB`

### UI Contributions
- `export-panel` -> slot `settings.tabs` (`iframe`) — Export
- `export-summary` -> slot `export.sections` (`declarative`) — Export

### Commands
- None

## 4. Building From Scratch
1. Copy `template-plugin/` to a new folder named `export-center`.
2. Set `apiVersion: "2.1"`, `license: "MIT"`, and declare the exact permissions listed above in `manifest.json`.
3. Implement `export default function apply(ctx) { ... }` in `index.js` using only the public SDK (`mt5tickdesk-sdk.d.ts`) — zero private APIs, zero raw `fs` or `fetch`.
4. Register all timers, hooks, commands, and sibling windows inside `ctx.effect(() => { ... })` so LIFO teardown guarantees zero leaks on disable/reload.
5. Add `assets/icon.svg`, `README.md`, `README.fa.md`, `LICENSE`, and `mt5tickdesk-plugin.json`, then pack with `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug`.

## 5. Verification Checklist
- Loads cleanly in isolation with zero errors.
- Unloads/reloads cleanly with zero lingering chart objects, hotkeys, or windows.
- Validated by `cargo test --workspace`.
