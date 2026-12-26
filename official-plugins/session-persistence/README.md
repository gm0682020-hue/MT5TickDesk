# Atomic Session Persistence (`session-persistence`)

**English** · [فارسی](./README.fa.md) · **License:** [MIT](./LICENSE) · **API:** `v2.1`

![Icon](./assets/icon.svg)

Crash-proof session Save/Load/Auto-Save with rotating .bak snapshots and SHA-256 verification.

## How to Use
Links your replay save folder with SHA-256 checksums, auto-save scheduling, and 10 verified previous checkpoints.

## Contract Summary
- **Permissions:** "data:read", "replay:control", "fs:ask", "storage:own", "ui:slots"
- **Provides:** "session.manager@1"
- **Injects:** none
- **Activation:** "onStartup", "onSessionOpen", "onSlot:bar.right", "onSlot:settings.tabs"
- **Default Memory Budget:** `32 MB`

### Contributed UI Slots
- `save-pill` -> slot `bar.right` (`declarative`) — Save
- `session-settings` -> slot `settings.tabs` (`declarative`) — Sessions

### Contributed Commands & Hotkeys
- None

## Deep Technical Guide
See [docs/plugins/session-persistence.md](../../docs/plugins/session-persistence.md) ([فارسی](../../docs/plugins/session-persistence.fa.md)) for the Mermaid architecture diagram, internals, and build-from-scratch instructions.

## Install Descriptor
Use [`mt5tickdesk-plugin.json`](./mt5tickdesk-plugin.json) or package as `.mtdplug` via `scripts/pack-plugins.ps1`.
