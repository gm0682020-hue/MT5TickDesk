# Module 3.3 — Official Standalone Plugins Pack (`official-plugins/`)

> **Rule:** **Zero private APIs.** Every plugin below lives in `official-plugins/<id>/`, declares its own `manifest.json` v2, and runs strictly on **Plugin SDK v2 (`Kernel v4` sockets)** — proving the plugin system works end-to-end and giving third-party authors 15 real production examples!  
> *(Core retains ONLY barebones raw `.ctf` replay, `UTC`/`5310` guard, MT5 mailbox/primitives, Plugin Kernel, `Crisp Light`, `Focus` collapse, and `Win32 Anchor` Item 16.)*

---

## 1. Complete Official Plugins Matrix (15 Plugins)

| # | Plugin ID | Default Pack State | `provides` / `inject` | Permissions | UI Slots | Purpose |
|---|---|---|---|---|---|---|
| 1 | `multi-file-catalog` | Recommended ON | provides `data.provider@1` | `kernel:data-provider`, `fs:ask`, `storage:own`, `ui:slots` | `settings.tabs`, `bar.left` | Multi-folder `.ctf` scanner, `StitchPlan` seamless stitching, gap transparency |
| 2 | `timezone-presets` | Recommended ON | provides `time.projector@1` | `kernel:time-projector`, `time:read`, `storage:own`, `ui:slots` | `bar.right`, `settings.tabs` | `NY-Close (UTC+2/+3)`, `America/New_York`, `London`, `Tokyo`, custom offset |
| 3 | `hotkey-profiles` | Recommended ON | injects `time.projector?` | `hotkey:register`, `replay:control`, `storage:own`, `ui:slots` | `settings.tabs` | Rebindable hotkey presets synced cleanly to `CleanReplayHelper.ex5` |
| 4 | `jump-slots` | Recommended ON | injects `time.projector?` | `data:read`, `replay:control`, `hotkey:register`, `storage:own`, `ui:slots` | `bar.center`, `settings.tabs` | Smart teleport slots (`12:00/13:00/14:00` + `Next`, same-day/next-day rule, `autoPauseOnJump`) |
| 5 | `target-markers` | Recommended ON | injects `time.projector?` | `data:read`, `chart:draw`, `storage:own`, `ui:slots` | `bar.center`, `settings.tabs` | Pre-marked target candle (`14:30`, hides `5m` before, **non-pausing!**) via `CR_PLG_target-markers_*` |
| 6 | `quick-journal` | Recommended ON | provides `journal@1`, injects `time.projector?` | `data:read`, `storage:own`, `hotkey:register`, `ui:slots` | `drawer.tabs`, `bar.right`, `settings.tabs` | Blind quick-log (`Buy/Sell`, setups, `TP/SL/BE`, optional `Missed/Note/R`), replay-date only, edit last `N` |
| 7 | `export-center` | Recommended ON | injects `journal@1` | `journal:read`, `export:register`, `fs:ask`, `ui:slots` | `settings.tabs`, `export.sections` | TradeMetrix-style standalone **HTML** (+ CSV/MD/JSON); aggregates `export.collect`; **stats only here** |
| 8 | `session-persistence` | Recommended ON | provides `session.manager@1` | `data:read`, `replay:control`, `fs:ask`, `storage:own`, `ui:slots` | `bar.right`, `settings.tabs` | **FULL atomic Save/Load/Auto-Save/Rotating `.bak`/SHA-256** collecting Core cursor + **all** `session.collect` plugins! |
| 9 | `drawings-templates` | Recommended ON | injects `session.manager?` | `chart:drawings`, `chart:template`, `storage:own`, `ui:slots` | `settings.tabs` | Snapshots/restores user MT5 drawings & `.tpl` files via `session.collect` / `session.restore` |
| 10 | `news-calendar` | Optional **OFF** | injects `time.projector?` | `data:read`, `chart:draw`, `storage:own`, `fs:ask`, `ui:slots` | `bar.right`, `drawer.tabs`, `settings.tabs` | 12-format offline news importer ([NEWS_CALENDAR_FORMATS.md](../../../research/NEWS_CALENDAR_FORMATS.md)), blind `actual` masking |
| 11 | `sessions-overlay` | Optional **OFF** | injects `time.projector?` | `data:read`, `chart:draw`, `ui:slots` | `status.pills`, `settings.tabs` | Quiet `Asia / London / NY` session label & countdown |
| 12 | `chart-snap` | Optional **OFF** | injects `journal@1` | `chart:snap`, `storage:own`, `ui:slots`, `export:register` | `journal.actions`, `export.sections` | Optional MT5 screenshot attached to trades & HTML Export |
| 13 | `theme-calm-dark` | Optional **OFF** | none | `theme:override` | none | Pure `--cr-*` CSS pack proving theming works with zero JS! |
| 14 | `paper-trader` | Official **ON** | provides `trader@1` | `data:read`, `chart:draw`, `chart:telemetry`, `storage:own`, `ui:slots`, `service:provide` | `bar.left`, `drawer.tabs`, `settings.tabs`, `export.sections` | Demo-only simulated trading (`OrderSend = 0`), Canvas/WebView bar, SL/TP & rewind sync |
| 15 | `journal-addon-trader` | Official **ON** | extends `quick-journal`, injects `journal@1?`, `trader@1?` | `data:read`, `storage:own`, `ui:slots` | `settings.tabs`, `export.sections` | Origin tagging (`manual`/`simulated`/`hybrid`) & 3-way `Manual` / `Trade` / `Master` exports |

---

## 2. Notice How `session-persistence` Proves True Microkernel Quality
Because `session-persistence` is **not** privileged inside Core:
- Any plugin (`quick-journal`, `drawings-templates`, `jump-slots`, `target-markers`, or a user's custom plugin) simply subscribes to `ctx.filter("session.collect", ...)` and `ctx.on("session.restore", ...)`.
- `session-persistence` orchestrates atomic `.tmp → fsync → backups/ → rename → checksums.sha256` with **zero knowledge** of what plugins are installed!
- Uninstalling `quick-journal` leaves `session-persistence` working cleanly; uninstalling `session-persistence` leaves barebones replay working cleanly!

---

## 3. `template-plugin/` (Developer Starter Kit)
Includes `manifest.json` v2, 20-line `index.js`, `style.css` (`--cr-*`), optional `widget.html`, `mt5tickdesk-sdk.d.ts`, and `README.md` showing `provide`, `inject`, `effect`, declarative UI, and `session.collect`.
