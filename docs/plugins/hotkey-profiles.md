# Micro-Architecture Guide: Hotkey Profiles (`hotkey-profiles`)

**English** · [فارسی](./hotkey-profiles.fa.md) · **License:** `MIT` · **Source:** [official-plugins/hotkey-profiles/](../../official-plugins/hotkey-profiles/)

## 1. Purpose
Dynamic keyboard shortcut hub aggregating actions from all active plugins (1=Sell, 2=Buy, A=TP, S=SL, D=BE, Enter=Save, CapsLock=Snap when focused).

## 2. Architecture Flow

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["hotkey-profiles\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/hotkey-profiles/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

## 3. Manifest & Capability Contract
- **ID:** `hotkey-profiles`
- **API Version:** `2.1`
- **Permissions:** "hotkey:register", "replay:control", "data:read", "storage:own", "ui:slots"
- **Provides:** none
- **Injects:** "time.projector?"
- **Activation Triggers:** "onStartup", "onSlot:settings.tabs"
- **Memory Limit:** `32 MB`

### UI Contributions
- `hotkey-settings` -> slot `settings.tabs` (`declarative`) — Hotkeys

### Commands
- `hotkeys.play-pause` — Play / Pause Replay (default: `Space`)
- `hotkeys.step-tick` — Step +1 Tick (default: `.`)
- `hotkeys.step-bar` — Step +1 Bar (M5) (default: `Shift+.`)
- `hotkeys.speed-up` — Speed Up Replay (default: `]`)
- `hotkeys.speed-down` — Slow Down Replay (default: `[`)

## 4. Building From Scratch
1. Copy `template-plugin/` to a new folder named `hotkey-profiles`.
2. Set `apiVersion: "2.1"`, `license: "MIT"`, and declare the exact permissions listed above in `manifest.json`.
3. Implement `export default function apply(ctx) { ... }` in `index.js` using only the public SDK (`mt5tickdesk-sdk.d.ts`) — zero private APIs, zero raw `fs` or `fetch`.
4. Register all timers, hooks, commands, and sibling windows inside `ctx.effect(() => { ... })` so LIFO teardown guarantees zero leaks on disable/reload.
5. Add `assets/icon.svg`, `README.md`, `README.fa.md`, `LICENSE`, and `mt5tickdesk-plugin.json`, then pack with `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug`.

## 5. Verification Checklist
- Loads cleanly in isolation with zero errors.
- Unloads/reloads cleanly with zero lingering chart objects, hotkeys, or windows.
- Validated by `cargo test --workspace`.
