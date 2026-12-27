# Micro-Architecture Guide: Calm Dark Theme (`theme-calm-dark`)

**English** · [فارسی](./theme-calm-dark.fa.md) · **License:** `MIT` · **Source:** [official-plugins/theme-calm-dark/](../../official-plugins/theme-calm-dark/)

## 1. Purpose
Pure --cr-* CSS dark theme override with zero JavaScript runtime.

## 2. Architecture Flow

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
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
- **Runtime:** Zero JS (CSS-only `style.css`; `0 MB` QuickJS heap)

### UI Contributions
- None (CSS/headless)

### Commands
- None

## 4. Building From Scratch
1. Create a folder named `theme-calm-dark` with `manifest.json` and `style.css` (no `index.js` required).
2. Set `apiVersion: "2.1"`, `license: "MIT"`, `"theme": "style.css"`, and `"permissions": ["theme:override"]` in `manifest.json`.
3. Define only `:root { --cr-*: ...; }` custom property overrides in `style.css` (Core strips `@import`, external `url()`, and non-`--cr-*` rules automatically).
4. Add `assets/icon.svg`, `README.md`, `README.fa.md`, `LICENSE`, and `mt5tickdesk-plugin.json`, then pack with `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug`.

## 5. Verification Checklist
- Loads cleanly in isolation with zero errors.
- Unloads/reloads cleanly with zero lingering chart objects, hotkeys, or windows.
- Validated by `cargo test --workspace`.
