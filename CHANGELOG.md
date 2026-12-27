# Changelog

All notable changes to **MT5TickDesk** *(internal engine codename: `cleanreplay`)* are documented here.

## [3.0.2] - 2026-12-27

### Fixed
- **Immediate Backtest Chart Opening, Restart-Safe Epoch & Stale-Epoch Purge:** `replay_start_simulation` now purges stale queued `load_batch` commands/files from older epochs and sends `OpenChart` **immediately after `init_symbol`/`reset_symbol` and before dispatching warmup batches**, preventing multi-minute MT5 stalls behind zombie queues. `notify_mt5_init_symbol` reads MT5's live `current_epoch` and `last_applied_batch_seq` from `state.json` and advances the desktop `symbol_epoch`/`batch_seq` floor strictly above MT5, eliminating `stale epoch X < Y` rejections after restarting the desktop app while MT5 stays open. `MT5TickDesk.mq5` skips stale-epoch `load_batch` commands in `OnTimer()`, raises bulk catch-up throughput (`bulkProcessed < 8`), silences `set_scene` errors when no replay chart is open yet, and `OUTBOX_BULK_ACK_TIMEOUT_MS` increased to `45s`. Weekend `warmup=1..2` on Sunday/Monday now walks back to Friday's trading session so charts open with real prior candles.
- **Dynamic FocusBar Auto-Sizing (Zero Clipping):** Added `window_fit_focus_size` command paired with a live `ResizeObserver` on `FocusBar` so the OS window height always matches its exact rendered DOM height across expanded, mini, speed-slider, help, RTL/FA, EN, and wrapped plugin rows. Widened expanded FocusBar to `660px`, mini dock to `492px`, and removed horizontal `overflow-x-auto` clipping.
- **Compact / Mini FocusBar Speed Slider:** Enabled the playback speed trigger (`Time` vs `Ticks/sec` logarithmic slider + quick presets + step unit selector) directly inside the collapsed/mini FocusBar.
- **Active-Backtest `Home` Navigation Guard:** Mid-backtest (`hasSession === true`), `StudioModal`'s top-left button now returns straight to `FocusBar` (**Back to Backtest** / **بازگشت به بکتست**) instead of exiting to `WorkspaceHome`. Leaving to Home moved into **Session & Bridge** behind an explicit inline confirmation (plus 2-click confirmation on the side-dock Home button).
- **Full UI & Official Plugin Widget Audit:**
  - `news-calendar`: Fixed High impact (`4`) silently clamped down to Medium (`3`) in watchlist rules, tightened word-boundary pill truncation, added dark-mode input/select colors, RTL-safe alignment, responsive horizontal table scrolling, `word-break` wrapping on long headlines, masked-actual tooltip, distinct impact level colors, and Persian `placeholder`/status translations.
  - `quick-journal`: Fixed undefined `t("Delete")` `ReferenceError` inside trade edit/delete dialog, aligned exclusive/multi setup group checks, and improved RTL row layout.
  - `jump-slots`: Spaced out `Next 12:00 (+1d)` label cleanly (with Persian regex update) and labeled the Slot Rules / Remove Slots sections.
  - `export-center` & `multi-file-catalog`: Replaced fixed 4-column KPI grid with responsive `auto-fit`, fixed dark-mode inputs, RTL logical margins (`margin-inline-*`), long filename wrapping, and `placeholder` translation hooks.
  - `StudioModal`, `PluginManager`, `DrawerPanel`, `DeclarativeSlot`, `DockToastWindow`, `WorkspaceSavesPanel`: Added Persian localization across remaining labels, compact pill/badge/toast `max-w` + `truncate` overflow guards, `WarmingUp` status label, `Array.isArray` guard on `workspaceListBackups`, `Repeat last setup` preserving `lastStartDate`, and responsive sidebar widths.

## [3.0.1] - 2026-12-27

### Fixed
- **Core Replay, Bridge & MQL5 Integrity:** Preserved continuous monotonic timestamps across DST fall-back (`overlap_offset_ms` + `dst_overlap_offset_ms` cursor persistence), prevented bulk batch splits mid-`time_msc` run, used `CustomTicksAdd` on continuation bulk chunks, fixed non-mutating `peek_cache_day` & `ack_batch_partial` cursor updates, executed commands before deleting command files in `OnTimer()`, deduplicated overlapping stitched boundary ticks by full `(unix_sec, bid, ask, flags)` identity, bumped `symbol_epoch` on backward timezone shifts, added transient read retries for bridge heartbeats/events, and enforced `OrderSend = 0` with `0 errors, 0 warnings`.
- **Plugin Kernel, SDK & Tauri Host Security:** Enforced canonical event emit ownership (`ALL_CANONICAL_EVENTS`, 45/45), added `ctx.checkIntercept`, staged validation before teardown in `reload_plugin`, propagated deadlines into reentrant calls, bound `fs:ask` tokens to `owner_plugin_id`, fixed MT5 minimize/restore Smart Z-Order, required complete PNG `IEND` trailer + axis masking in Blind Mode, hardened atomic pre-update backups & rollback (`settings.json` / `disabled-plugins.json` reload), added Linux Wine/Bottles/CrossOver terminal discovery, and replaced global `DB_LOCK` with per-table cached `BTreeMap` locks.
- **All 15 Official Plugins & UI:** Fixed `hotkey-profiles` (`actionId` + `snap.plugins` guard), `jump-slots` (`snap.plugins` guard), `drawings-templates` (live `onBeforeClose` poll + `anchors[]` + binary template keys), `export-center` (Blind gate + partial `N/M` R-metrics + Profit Factor/Drawdown + negative CSV cells), `chart-snap` (`dataUri` + Blind gate), `paper-trader` (partial-close rewind + `initialSl` + `checkIntercept` + spec-clamped partial close), `quick-journal` (strict Blind mode + `multi`/`exclusive` groups), `journal-addon-trader`, `news-calendar` (case-insensitive `AM`/`PM`), `multi-file-catalog` (`SPX_500` + `session.restore`), `sessions-overlay`, `target-markers`, `timezone-presets`, `session-persistence`, and `theme-calm-dark` tokens.
- **Release Pipeline & Standardized Template:** Fixed the `\Z` regex truncation bug in `scripts/release-artifacts.mjs`, locked one permanent bilingual release download table template for all releases, enforced `workflow_dispatch` `dry_run` safety in `release.yml`, fixed `hooks.nsh` clean-install overwrite check and path deduplication, and cleaned nested `Cargo.lock` files.

### Added
- **In-App Historical Data Link:** Added a direct `@Soft4fxData` (`https://t.me/Soft4fxData`) link in the New Session `.ctf` picker and About panel.
- **Author Contact:** Added creator Telegram link (`https://t.me/A_leff`) to `README.md` and `README.en.md`.

## [3.0.0] - 2026-12-27

### Changed
- **Rebuilt Zero-Race CI/CD & Release Architecture:** Replaced the parallel matrix release race and broken `hotfix.yml` with two deterministic, SHA-pinned workflows (`ci.yml` + `release.yml`), two Node 22 ESM scripts (`scripts/check-release-integrity.mjs` + `scripts/release-artifacts.mjs`), Cargo `[workspace.package]` single-source versioning (`3.0.0`), pinned local `@tauri-apps/cli@2.13.1`, `.gitattributes` LF enforcement, and monthly grouped `dependabot.yml` (blocking uncoordinated semver-major floods).
- **Hardened Signed App & Official Plugin Updates:** Added mandatory `registry.json.sig` Ed25519 verification, official release URL prefix pinning, `minAppVersion` enforcement, real `manifest.version` & `manifest.permissions` downgrade/escalation checks, real `semver` prerelease ordering, timestamp-first pre-update backups, atomic `.ex5` syncing, and `build-manifest.json` `.mq5`/`.ex5` parity verification.
- **Fixed Static `OrderSend = 0` Gate & Installer Guardrails:** Replaced broken `grep` regex with a comment-/string-stripping UTF-8/UTF-16LE scanner (with CI self-test), fixed `hooks.nsh` upgrade plugin preservation, removed stale hardcoded versions (`2.1.1` / `2.00`), and added `curl` to `.deb` dependencies.

## [2.1.4] - 2026-12-27

### Added
- **In-App Signed Updates (`Ed25519`):** Added `tauri-plugin-updater` (`latest.json`) for the main app and `registry.json` + `minisign-verify` `.sig` verification for all 15 official `.mtdplug` plugins. Non-official plugins remain on HTTPS + SHA-256 + explicit permission approval.
- **Pre-Update Backup, Rollback & Retry (`src-tauri/src/updater.rs`):** Saves settings, plugin snapshot, active workspace checkpoint, and bundled `.ex5` files before every update; tracks `pending_update.json` health status and exposes Retry / Rollback buttons in **Plugins**.
- **Per-Plugin Pin & Auto-Update Toggle:** Default-ON `autoUpdateOfficialPlugins` with per-plugin `Pin` button to keep a specific plugin version. Never updates mid-playback (`Playing`).
- **MT5 EA Version Sync (`ea_version`):** `MT5TickDesk.mq5` reports `ea_version` in heartbeat; app detects mismatches and syncs bundled `.ex5` files into detected MT5 terminals.
- **Automated CI/CD:** Dual-OS (`windows-latest` + `ubuntu-22.04`) CI with `OrderSend = 0` check, automated `Ed25519` signing + `registry.json` + `latest.json` generation (`scripts/build-release-manifests.mjs`), conditional auto-publish only when all jobs pass, `.github/workflows/hotfix.yml`, and `.github/dependabot.yml`.

### Changed
- **Simplified `README.md` & `README.en.md`:** Plain everyday instructions for Soft4FX `.ctf` compatibility, auto-detect install, MT5 close/reopen activation, all 15 plugins, and automatic updates; moved build-from-source and CI/CD details to the bottom.

## [2.1.3] - 2026-12-27

### Fixed
- **3-Law Replay Core Integrity (`crates/core/`, `crates/bridge/`, `src-tauri/`, `mt5/MQL5/`):**
  - Strictly separated `acked_cursor` vs `sent_cursor` with day-bounded `TickBatch` + `BatchCursorMeta` for O(1) partial-ack advancement.
  - Fail-stop & streaming rebuild (`StreamJob`): corrupt day reads (e.g., `ask < bid`) roll back and halt playback atomically instead of silently skipping days; `step_bars_mode(at_bar_end=true)` stops inside the current bar when mid-bar; chart-TZ start midnight bounds (`NY_CLOSE_EET`, etc.); uniform intra-second tick pacing (`paced_intra_sec_ms`), gap auto-skip (`DEFAULT_GAP_SKIP_THRESHOLD_SEC = 300`), and `dst_fallback_guard` enforcement.
  - Idempotent writes with `symbol_epoch` + attempt filenames (`batches/batch_<epoch>_<seq>_a<attempt>.bin`), `(symbol, epoch, batch_seq)` deduplication in `MT5TickDesk.mq5`, `CustomTicksReplace` for bulk warm-up / `CustomTicksAdd` for live ticks, `load_rates` (`CRRB`), and `REASON_CHARTCHANGE` runtime state persistence (`ea_runtime_<ChartID>.json`).
  - Hardened `reset_symbol` with full custom-symbol snapshot/delete/recreate on residual ticks, default `InpUseRatesSync = false` (single source of truth), single O(n) sorted `cmds/` scan per `OnTimer()`, strict `protocol: 1` & subdirectory traversal validation, and `FILE_SHARE_READ | FILE_SHARE_WRITE` bridge logging.
- **Standalone MQL5 Oracle (`mt5/MQL5/Scripts/MT5TickDeskOracle.mq5` & `MT5TickDeskOracleProbe.mq5`):** Added A/B verification script (`ticks-only` vs `ticks+rates`, `residual_tick_ms`, `prev_calculated == 0` counter, atomic JSON/CSV + SHA-256 report). Zero `OrderSend` confirmed.

## [2.1.2] - 2026-12-27

### Fixed
- **`paper-trader` & MT5 Canvas HUD (`MT5TickDesk.mq5`, `CleanReplayHelper.mq5`):** Fixed HUD button clicks (`CHARTEVENT_OBJECT_CLICK` + pixel hitboxes without `ChartXYToTimePrice`), font sizing (`11 * dpi`), scene cache cleanup & re-sync across all charts (`chart.opened` / `templateApplied` / `scene.reset`), real `symbolSpec` PnL/commission/risk sizing, intra-batch `min/max` SL/TP triggers, partial close, SL/TP side validation, UTC rewind reconciliation (`after.seek`), fail-closed Demo-only telemetry lock (`OrderSend = 0`), and `FocusBar` row clipping / `DeclarativeInput` draft persistence.
- **Plugin Kernel (`crates/plugins/`) & Tauri Host (`src-tauri/`):** Hardened manifest/symlink/DAG validation, recursion & quota caps, reserved event spoof protection, `CapsLock` modifier release, `Enter` modifier guard, `window.create` CRC-32 labels & quota cleanup, `workspace_restore_backup` payload, `news-calendar` `cacheCleared` sentinel respecting user Clear across restarts, and `tick.batch` extreme accumulation.
- **All 15 Official MIT Plugins:** Fixed `journal-addon-trader` export priority/IDs/R-multiple & interactive scope selector, `quick-journal` `chart_ms` fallback & 15 Hz typing flicker, `export-center` trade columns & escaping, `hotkey-profiles` `speed-up`/`speed-down` + plugin action listing + conflict warnings, `session-persistence` autosave error isolation & `keepBackups` (`1..50`, default `10`), `jump-slots` veto handling & hotkey unregister, `sessions-overlay` `onStartup`, `news-calendar` streaming `nextSliceLen` fix / vline diffing / `CHF`+`NZD` filter / hex color check, `multi-file-catalog` date & part suffix normalization + `try/catch`, `drawings-templates` non-blocking autosave, `target-markers` midnight wrap, `timezone-presets` flash-free swap, `chart-snap` blind redaction, and `theme-calm-dark` WCAG contrast.
- **SDK, Schemas & Docs:** Synced `mt5tickdesk-sdk.d.ts`, `schema/*.json`, `template-plugin/`, `docs/SOCKETS.md`, and added `assets/icon.svg` + `mt5tickdesk-plugin.json` descriptors for `paper-trader` and `journal-addon-trader`. Pointed all 15 plugin descriptors to `v2.1.2` release assets with exact matching SHA-256 hashes.

## [2.1.1] - 2026-12-26

### Added
- **Bidirectional Socket Architecture (`Kernel v4`, [docs/SOCKETS.md](./docs/SOCKETS.md)):** Plugin ⇄ Plugin, Plugin ⇄ Core, and Plugin ⇄ MT5 contracts (`set_scene`, `clear_all_plugin_scenes`, `query_chart_state`, `query_symbol_spec`, `upload_sprite`, `chart_viewport`, `pointer_event`, `object_changed`, `chart_lifecycle`, `symbol_spec`, `account_info`, `scene_action`), `extends` plugin DAG ordering, and 63-char CRC-32 `CR_PLG_<CRC32:08X>_<id>` naming parity between Rust and MQL5.
- **Single-Surface ARGB Scene Canvas & Rasterizer (`src-tauri/src/chart_graphics.rs`):** Renders plugin HUD pills and graphics onto one `OBJ_BITMAP_LABEL` canvas with `generation_id` lifecycle cleanup, `TextOut` labels, hitbox routing, and `hide_hud` snapshot isolation.
- **Two New Official MIT Plugins (`15` total):**
  - **`paper-trader` (`v1.0.0`, `trader@1`):** Simulated trading engine strictly inside the plugin/Core layer (`OrderSend = 0`) with MetaQuotes Demo-only warning & fail-closed lock on real accounts, selectable `canvas` vs `webview` trade bar, Bid/Ask or fixed spread override, round-turn commission, and draggable SL/TP lines.
  - **`journal-addon-trader` (`v1.0.0`, `extends: ["quick-journal"]`):** Origin tagging (`manual`, `simulated`, `hybrid`), chart setup tagging toggle, and 3-way export buckets (`Manual` / `Trade` / `Master`).
- **`chart-snap` (`snap@1` v2) Blind Vault:** Fast `ReplayMoment` sidecar capture with `viewport_calibration` and redaction of sensitive IDs/paths in Blind Mode.
- **Per-Session Workspace Folders & Archive-Aware Delete:** Immediately creates an isolated save directory on starting a new session; deleting a session prompts whether to remove snapshots or move them into `archived_snapshots/`.
- **30-Day Gzip Event Trace & Panic Hook:** Compresses rotated trace logs (`.jsonl.gz`), retains up to 30 days with size caps, and captures panic crash reports safely.
- **Persian Main README & Clean Root License Layout:** Switched root `README.md` to Persian (`فارسی`, RTL) with `README.en.md` for English; relocated verbatim `LICENSE-POLYFORM-NC.txt` to `docs/licenses/PolyForm-Noncommercial-1.0.0.txt` to eliminate GitHub's duplicate `License` tab.

### Fixed
- Resolved 16+ tick-pipeline bugs, 12.8-year linear seek hang (`initial_jump_ahead` / `far_forward_skip`), AB-BA plugin lock deadlock, MQL5 uninitialized struct warnings (`0 errors, 0 warnings`), `.tpl` template sanitizer hardening, `fs_ask` Linux path traversal test failure (CI green), and EGM Goldfish re-audit findings across core, bridge, plugins, packaging (`hooks.nsh`), and UI.
- Refreshed all 15 `.mtdplug` bundles and SHA-256 descriptors (`dist/mtdplug/SHA256SUMS.txt`).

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
