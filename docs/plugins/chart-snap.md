# Micro-Architecture Guide: Chart Snapshots (`chart-snap`)

**English** · [فارسی](./chart-snap.fa.md) · **License:** `MIT` · **Source:** [official-plugins/chart-snap/](../../official-plugins/chart-snap/)

## 1. Purpose
Captures real PNG chart snapshots preserving exact MT5 zoom & timeframe into <save>/snapshots/, with focus-scoped CapsLock hotkey and optional auto-snap before Next jump.

## 2. Architecture Flow

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["chart-snap\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/chart-snap/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

## 3. Manifest & Capability Contract
- **ID:** `chart-snap`
- **API Version:** `2.1`
- **Permissions:** "data:read", "chart:snap", "chart:telemetry", "hotkey:register", "storage:own", "ui:slots", "service:provide"
- **Provides:** "snap@1"
- **Injects:** none
- **Activation Triggers:** "onStartup", "onSessionOpen", "onCommand:chart-snap.capture", "onSlot:bar.right", "onSlot:settings.tabs", "onSlot:export.sections"
- **Memory Limit:** `32 MB`

### UI Contributions
- `snap-btn` -> slot `bar.right` (`declarative`) — Snap
- `snap-settings` -> slot `settings.tabs` (`declarative`) — Chart Snapshots
- `snap-export` -> slot `export.sections` (`declarative`) — Chart Snapshots

### Commands
- `chart-snap.capture` — Capture Chart Snapshot (PNG) (default: `CapsLock`)

## 4. Building From Scratch
1. Copy `template-plugin/` to a new folder named `chart-snap`.
2. Set `apiVersion: "2.1"`, `license: "MIT"`, and declare the exact permissions listed above in `manifest.json`.
3. Implement `export default function apply(ctx) { ... }` in `index.js` using only the public SDK (`mt5tickdesk-sdk.d.ts`) — zero private APIs, zero raw `fs` or `fetch`.
4. Register all timers, hooks, commands, and sibling windows inside `ctx.effect(() => { ... })` so LIFO teardown guarantees zero leaks on disable/reload.
5. Add `assets/icon.svg`, `README.md`, `README.fa.md`, `LICENSE`, and `mt5tickdesk-plugin.json`, then pack with `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug`.

## 5. Verification Checklist
- Loads cleanly in isolation with zero errors.
- Unloads/reloads cleanly with zero lingering chart objects, hotkeys, or windows.
- Validated by `cargo test --workspace`.
