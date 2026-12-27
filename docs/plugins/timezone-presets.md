# Micro-Architecture Guide: Timezone Presets (`timezone-presets`)

**English** · [فارسی](./timezone-presets.fa.md) · **License:** `MIT` · **Source:** [official-plugins/timezone-presets/](../../official-plugins/timezone-presets/)

## 1. Purpose
Projects UTC replay ticks into NY Close (UTC+2/+3), New York, London, Tokyo, UTC, or custom offset.

## 2. Architecture Flow

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["timezone-presets\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/timezone-presets/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

## 3. Manifest & Capability Contract
- **ID:** `timezone-presets`
- **API Version:** `2.1`
- **Permissions:** "kernel:time-projector", "time:read", "storage:own", "ui:slots"
- **Provides:** "time.projector@1"
- **Injects:** none
- **Activation Triggers:** "onStartup", "onSessionOpen", "onSlot:bar.right", "onSlot:settings.tabs"
- **Memory Limit:** `32 MB`

### UI Contributions
- `tz-pill` -> slot `bar.right` (`declarative`) — Timezone
- `tz-settings` -> slot `settings.tabs` (`declarative`) — Timezones

### Commands
- None

## 4. Building From Scratch
1. Copy `template-plugin/` to a new folder named `timezone-presets`.
2. Set `apiVersion: "2.1"`, `license: "MIT"`, and declare the exact permissions listed above in `manifest.json`.
3. Implement `export default function apply(ctx) { ... }` in `index.js` using only the public SDK (`mt5tickdesk-sdk.d.ts`) — zero private APIs, zero raw `fs` or `fetch`.
4. Register all timers, hooks, commands, and sibling windows inside `ctx.effect(() => { ... })` so LIFO teardown guarantees zero leaks on disable/reload.
5. Add `assets/icon.svg`, `README.md`, `README.fa.md`, `LICENSE`, and `mt5tickdesk-plugin.json`, then pack with `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug`.

## 5. Verification Checklist
- Loads cleanly in isolation with zero errors.
- Unloads/reloads cleanly with zero lingering chart objects, hotkeys, or windows.
- Validated by `cargo test --workspace`.
