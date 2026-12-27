# Micro-Architecture Guide: Target Candle Markers (`target-markers`)

**English** · [فارسی](./target-markers.fa.md) · **License:** `MIT` · **Source:** [official-plugins/target-markers/](../../official-plugins/target-markers/)

## 1. Purpose
Pre-marks target times (14:30) and hides them N minutes prior (14:25) without ever pausing replay.

## 2. Architecture Flow

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["target-markers\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/target-markers/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

## 3. Manifest & Capability Contract
- **ID:** `target-markers`
- **API Version:** `2.1`
- **Permissions:** "data:read", "chart:draw", "time:read", "storage:own", "ui:slots"
- **Provides:** none
- **Injects:** "time.projector?"
- **Activation Triggers:** "onStartup", "onSessionOpen", "onSlot:bar.center", "onSlot:settings.tabs"
- **Memory Limit:** `32 MB`

### UI Contributions
- `marker-pill` -> slot `bar.center` (`declarative`) — Target Marker
- `marker-settings` -> slot `settings.tabs` (`declarative`) — Target Markers

### Commands
- None

## 4. Building From Scratch
1. Copy `template-plugin/` to a new folder named `target-markers`.
2. Set `apiVersion: "2.1"`, `license: "MIT"`, and declare the exact permissions listed above in `manifest.json`.
3. Implement `export default function apply(ctx) { ... }` in `index.js` using only the public SDK (`mt5tickdesk-sdk.d.ts`) — zero private APIs, zero raw `fs` or `fetch`.
4. Register all timers, hooks, commands, and sibling windows inside `ctx.effect(() => { ... })` so LIFO teardown guarantees zero leaks on disable/reload.
5. Add `assets/icon.svg`, `README.md`, `README.fa.md`, `LICENSE`, and `mt5tickdesk-plugin.json`, then pack with `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug`.

## 5. Verification Checklist
- Loads cleanly in isolation with zero errors.
- Unloads/reloads cleanly with zero lingering chart objects, hotkeys, or windows.
- Validated by `cargo test --workspace`.
