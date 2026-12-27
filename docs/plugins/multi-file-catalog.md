# Micro-Architecture Guide: Multi-File Catalog (`multi-file-catalog`)

**English** · [فارسی](./multi-file-catalog.fa.md) · **License:** `MIT` · **Source:** [official-plugins/multi-file-catalog/](../../official-plugins/multi-file-catalog/)

## 1. Purpose
Scans and stitches split .ctf tick archives into seamless non-overlapping symbol timelines with gap transparency.

## 2. Architecture Flow

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["multi-file-catalog\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/multi-file-catalog/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

## 3. Manifest & Capability Contract
- **ID:** `multi-file-catalog`
- **API Version:** `2.1`
- **Permissions:** "kernel:data-provider", "fs:ask", "storage:own", "ui:slots", "hotkey:register"
- **Provides:** "data.provider@1"
- **Injects:** none
- **Activation Triggers:** "onStartup", "onSlot:bar.left", "onSlot:settings.tabs", "onCommand:catalog.add-files"
- **Memory Limit:** `32 MB`

### UI Contributions
- `catalog-pill` -> slot `bar.left` (`declarative`) — Catalog
- `catalog-settings` -> slot `settings.tabs` (`iframe`) — Catalog

### Commands
- `catalog.add-files` — Add .ctf Archive to Catalog (default: ``)
- `catalog.scan-folder` — Scan Folder for .ctf Archives (default: ``)

## 4. Building From Scratch
1. Copy `template-plugin/` to a new folder named `multi-file-catalog`.
2. Set `apiVersion: "2.1"`, `license: "MIT"`, and declare the exact permissions listed above in `manifest.json`.
3. Implement `export default function apply(ctx) { ... }` in `index.js` using only the public SDK (`mt5tickdesk-sdk.d.ts`) — zero private APIs, zero raw `fs` or `fetch`.
4. Register all timers, hooks, commands, and sibling windows inside `ctx.effect(() => { ... })` so LIFO teardown guarantees zero leaks on disable/reload.
5. Add `assets/icon.svg`, `README.md`, `README.fa.md`, `LICENSE`, and `mt5tickdesk-plugin.json`, then pack with `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug`.

## 5. Verification Checklist
- Loads cleanly in isolation with zero errors.
- Unloads/reloads cleanly with zero lingering chart objects, hotkeys, or windows.
- Validated by `cargo test --workspace`.
