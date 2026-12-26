# Changelog

All notable changes to **MT5TickDesk** *(internal engine codename: `cleanreplay`)* are documented here.

## [2.1.0] - 2026-12-26

### Added
- **Dual-License Split (`NOTICE`):** Core replay engine & desktop shell under **PolyForm Noncommercial 1.0.0** (source-available, attribution required, noncommercial use); entire plugin runtime (`crates/plugins/`), SDK types (`mt5tickdesk-sdk.d.ts`), schemas, templates, packaging scripts, plugin docs, and all **13 official plugins** under **MIT License**.
- **Event Trace Engine (`src-tauri/src/trace.rs`):** Replaces flat logger with correlated structured spans (`ts_utc_ns`, `seq`, `trace_id`, `span_id`, `parent_id`, `level`, `source`, `plugin_id`, `event`, `duration_us`, `replay_utc_sec`, `replay_date`, `symbol`, `payload_redacted`, `error`), `6,000`-span ring buffer, async background JSONL writer (`5 MiB x 5`), auto-flush full trace tree on `WARN`/`ERROR`, `Record Full Trace` toggle, secret/path redaction, waterfall/tree UI, and **Diagnostic Zip** export (trades strictly opt-in).
- **Plugin Kernel v3 (`crates/plugins/`):** `manifest` v2.1 metadata (`license`, `repository`, `summary`, `usageGuide`, `icon`, `cover`, `minAppVersion`, `variants`), adaptive RAM limit (`32 MB` default, burst/declare up to `512 MB`), global **Memory Governor** (`<= 1 GB`), `ctx.windows` sibling window manager, dynamic `ctx.hotkeys`, `ctx.workspace`, `ctx.db`, `ctx.trace`, `ctx.net` (deny-by-default), `ctx.workers`, `ctx.migrations`, and `before.jump`/`after.jump` hooks.
- **Focus-Scoped `CapsLock` Hook (`src-tauri/src/capslock_hook.rs`):** Windows `WH_KEYBOARD_LL` intercepts `CapsLock` (zero LED toggle) ONLY when actively bound, app/MT5 is focused and not minimized, and no text input is focused.
- **Enlarged Dock, Interactive Tooltip Popover, News Stripe & Sibling Toast:** Larger readable `mini` dock (`364×54`), clear `Journal` naming, `popover="auto"` active-plugin tooltip list, flexible `0..N` jump slots, right-edge vertical news watchlist color stripe (`dock.edge.right`), 3-segment Journal progress rail (`dock.rail`), and click-through sibling notification block (`dock-toast`) moving synchronously with dock drag/resize/DPI.
- **Keyboard-First Journal FSM + Mixed `multi`/`exclusive` Setups:** `1=Sell`, `2=Buy`, dynamic `Q/W/E/R+` setups (Last Decision Wins), `A=TP`, `S=SL`, `D=BE`, `Enter=Save`, `Esc=Reset`, in-level edits allowed, any skipped or backward step resets cleanly to `L0 EMPTY`.
- **Save-Centric Workspace (`MT5TickDesk_Workspace/`):** Reusable `templates/`, isolated `saves/<name>/`, configurable auto-save, **`10` verified rolling checkpoints**, per-save plugin surface visibility matrix, multi-style mini-dock presets, `Drawings & Templates` plain guide + live counts + strict `.tpl` -> `drawings.json` restore order, and real PNG `chart-snap` files inside `<save>/snapshots/`.
- **`.mtdplug` Packaging & Atomic Self-Cleaning Updater:** `scripts/pack-plugins.ps1` / `.sh`, `mt5tickdesk-plugin.json` descriptor, GitHub URL installer (`HTTPS`, `SHA-256`, `zip-slip`, `20 MB` cap), offline-proof `.staging/*.part`, automatic `.rollback/` deletion on success & auto-rollback on activation failure, and startup crash recovery.
- **Complete Bilingual Documentation (`EN` + `FA`):** Mermaid-illustrated root READMEs, core architecture/feature guides, and deep per-plugin micro-architecture docs for all 13 official plugins.

### Changed
- Official brand finalized as **`MT5TickDesk`** (compiled `MT5TickDesk.ex5` with `0 errors, 0 warnings`).
- Scrubbed all hardcoded local paths, internal campaign notes, and probe files from the repository.

### Fixed
- Preserved all v2.0.0 live-verified fixes (`CustomRatesUpdate` M1 bar heal guard, async corner journal toggle, non-reentrant `plugin_sync_dirty`, dual-mode logarithmic speed slider, and TZ clock re-projection).

## [2.0.0] - 2026-12-25
- Initial lossless MT5 `Custom Symbol` replay engine, 60-byte `MqlTick` + `CRTB` mailbox, `rquickjs` Plugin Kernel v2, 13 standalone official plugins, smart NSIS installer, and compact FocusBar with dual-mode speed slider and corner Journal window.
