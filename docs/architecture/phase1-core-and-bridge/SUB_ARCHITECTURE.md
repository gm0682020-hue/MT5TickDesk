# Phase 1 Sub-Architecture — Microkernel Engine, Bridge & Plugin Kernel

> **Paradigm Update (`v2.0-microkernel`):** Phase 1 builds **only** the irreducible replay microkernel (`crates/core`), the cross-platform MT5 wire layer (`crates/bridge`), and the **Plugin SDK v2 kernel** (`crates/plugins`) — with **zero** hardcoded feature logic (no Save/Load, no Jump Slots, no Markers, no Journal, no Export, no News, no Calm Dark inside Core!).  
> **Deliverables (when coding begins):** `Cargo.toml` workspace, `crates/core`, `crates/bridge`, `crates/plugins`, `schema/` v2 (`plugin-manifest.schema.json`, `ipc-event.schema.json`), `mt5tickdesk-sdk.d.ts`, and `cargo test` suite.  
> **Status:** Architecture Specification Only (no code started).

---

## 1. Crate & Responsibility Matrix

```mermaid
flowchart TB
  subgraph WORKSPACE["Cargo Workspace (target-dir: target/)"]
    direction TB
    subgraph CORE["crates/core (Irreducible Replay Microkernel)"]
      ERR["error.rs\nTyped Error Taxonomy"]
      CTF["ctf.rs\nSingle .ctf Streaming Reader (<8 MB)"]
      TZP["tz_guard.rs\nUTC Kernel + IANA primitive\n+ Mandatory Error 5310 Clamp"]
      REP["replay.rs\nPlay/Pause/Speed/+1t/+1b\n+ Dumb seekUtc() & get/restoreCursor()"]
      SEAM["seams.rs\nDataProvider · TimeProjector\nChartPrimitives · FsAskToken traits"]
    end

    subgraph BRIDGE["crates/bridge (Cross-Platform IPC)"]
      TICK["tick.rs\n60B Packed RawMqlTick (CRTB + CRC32)"]
      PROTO["protocol.rs\nCommand & Event Envelopes"]
      MBOX["mailbox.rs\nAtomic File Mailbox + Seq/Ack"]
    end

    subgraph PLUGINS["crates/plugins (Cordis-Inspired Plugin Kernel v2)"]
      MAN["manifest.rs\nStatic JSON Validator + DAG Cycle Check"]
      REG["registry.rs\nprovides / inject Spatial DI\n+ Lazy Activation"]
      BUS["hooks.rs\non() / filter() / intercept() Priority Bus"]
      LIFE["lifecycle.rs\nctx.effect() LIFO Disposables\n+ Fault Isolation"]
      QJS["sandbox.rs\nrquickjs VM (8 MB cap / 250 ms interrupt)"]
      CSS["theme_sanitize.rs\n--cr-* Only CSS Filter"]
    end

    CTF --> REP
    TZP --> REP
    SEAM --> REP
    REP --> TICK --> MBOX
    PROTO --> MBOX
    MAN --> REG --> LIFE
    BUS --> LIFE
    QJS --> LIFE
    CSS --> LIFE
    SEAM <--> QJS
    REP <--> QJS
  end
```

### Core vs Official Plugin Module Mapping (Zero Ambiguity!)
The Phase 1 module design docs hold the complete algorithms; this table marks **exactly** where each piece compiles:

| Design Doc | Compiles Into **Core Microkernel** | Ships as **Official Plugin (`official-plugins/`)** |
|---|---|---|
| [01-ctf-and-catalog.md](./modules/01-ctf-and-catalog.md) | `ctf.rs` (single-file `O(1)` reader + bounds/empty-day safety) + `DataProvider` trait | `multi-file-catalog` (multi-folder scanner, `StitchPlan`, gap report) |
| [02-timezone-and-replay.md](./modules/02-timezone-and-replay.md) | `UTC` kernel + `chrono-tz` primitive + **error `5310` clamp** + `Play/Pause/Speed/Step/seekUtc()` | `timezone-presets` (UI & `time.projector@1`), `jump-slots` (`12/13/14` + `Next`), `target-markers` (`14:30`, `-5m`) |
| [03-session-journal-export.md](./modules/03-session-journal-export.md) | Dumb `getCursor()`/`restoreCursor()`, `fs:ask` atomic file-token write primitive | `session-persistence` (FULL Save/Load/`.bak`/SHA-256), `drawings-templates`, `quick-journal`, `export-center` |
| [04-calendar-engine.md](./modules/04-calendar-engine.md) | None (zero news code in Core!) | `news-calendar` (12-format importer, sorted cache, blind `actual` masking) |
| [05-bridge-and-schemas.md](./modules/05-bridge-and-schemas.md) | `crates/bridge` (`60B MqlTick`, atomic mailbox, `ipc-message` / `ipc-event`) | Consumed indirectly via capability-gated `ctx.chart.*` / `ctx.replay.*` |

> **Why keep `chrono-tz` primitive in Core?** Exposing `tz.convert(utc, iana_zone)` as a tiny fast Rust primitive lets `timezone-presets` and `news-calendar` stay pure tiny JS files with zero bundled timezone database bloat (~300 KB saved per plugin!).

---

## 2. Shared Error Taxonomy (`error.rs`)
No `.unwrap()` on untrusted files, plugins, or IPC:
- `CtfError`: `TruncatedHeader`, `InvalidDayBounds`, `OffsetOutOfRange`, `CorruptChunk`, `Io`.
- `TzError`: `InvalidOffset`, `InvalidTimeOfDay`, `UnknownIanaZone`.
- `BridgeError`: `Timeout`, `Mt5Disconnected`, `SeqMismatch`, `Io`.
- `PluginError`: `InvalidManifest`, `ApiVersionMismatch`, `CyclicDependency`, `MissingRequiredService`, `PermissionDenied`, `MemoryExceeded`, `Timeout`, `RuntimeFault`.

---

## 3. Mandatory Phase 1 Acceptance Gate (`cargo test`)
1. **T1–T3 (`.ctf`):** All 25 real `.ctf` files open cleanly; `11,786` empty days return `0` ticks; stale-offset guard passes; overlap parity matches Python decoder.
2. **T4 (`tz` + `5310`):** Pre-2007 DST, 2024 fall-back, `NY_CLOSE_EET` summer/winter, and monotonic `5310` clamp pass.
3. **T5 (`60B MqlTick`):** `size_of == 60`, byte-exact match to Phase 0 `known_tick_hex`, `volume_real=42.5` lights `[57..59]`, `CRTB` header + CRC32 round-trip.
4. **T6 (Mailbox):** Atomic write/rename/seq idempotency/heartbeat timeout (`2s`) -> `Disconnected` pause.
5. **T7 (Plugin Kernel v2 — Cordis + VS Code + Figma rules):**
   - Static manifest parse executes `0` JS lines.
   - Circular `inject` graph rejected with `CyclicDependency`.
   - `ctx.provide` / `ctx.inject` mounts consumer strictly after provider, tears down consumer cleanly when provider unloads.
   - `ctx.effect` disposers execute in exact **LIFO** order; zero stray timers/listeners/hooks after reload.
   - `while(true){}` aborts at `250 ms` (`Timeout`) without panicking host.
   - `> 8 MB` allocation aborts with `MemoryExceeded` cleanly.
   - Unauthorized API call (`replay:control` missing) returns `PermissionDenied`.
   - `theme_sanitize` strips `@import` and `url(http...)`, preserves valid `--cr-*` overrides.
   - `session.collect` filter aggregates state from 3 mock plugins without any hardcoded names!
