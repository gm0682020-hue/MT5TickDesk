# Micro-Architecture Guide: Calm Dark Theme (`theme-calm-dark`)

**English** · [فارسی](./theme-calm-dark.fa.md) · **License:** `MIT` · **Source:** [official-plugins/theme-calm-dark/](../../official-plugins/theme-calm-dark/)

## 1. Purpose
Pure --cr-* CSS dark theme override with zero JavaScript runtime.

## 2. Architecture Flow

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v3)"]
  Plugin["theme-calm-dark\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/theme-calm-dark/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

## 3. Manifest & Capability Contract
- **ID:** `theme-calm-dark`
- **API Version:** `2.1`
- **Permissions:** "theme:override"
- **Provides:** none
- **Injects:** none
- **Activation Triggers:** "onStartup"
- **Memory Limit:** `32 MB`

### UI Contributions
- None (CSS/headless)

### Commands
- None

## 4. Building From Scratch
1. Copy `template-plugin/` to a new folder named `theme-calm-dark`.
2. Set `apiVersion: "2.1"`, `license: "MIT"`, and declare the exact permissions listed above in `manifest.json`.
3. Implement `export default function apply(ctx) { ... }` in `index.js` using only the public SDK (`mt5tickdesk-sdk.d.ts`) — zero private APIs, zero raw `fs` or `fetch`.
4. Register all timers, hooks, commands, and sibling windows inside `ctx.effect(() => { ... })` so LIFO teardown guarantees zero leaks on disable/reload.
5. Add `assets/icon.svg`, `README.md`, `README.fa.md`, `LICENSE`, and `mt5tickdesk-plugin.json`, then pack with `.\scripts\pack-plugins.ps1`.

## 5. Verification Checklist
- Loads cleanly in isolation with zero errors.
- Unloads/reloads cleanly with zero lingering chart objects, hotkeys, or windows.
- Validated by `cargo test --workspace`.
