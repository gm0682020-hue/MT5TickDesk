# Module 1.3 — Atomic Session, Blind Journal & Exporter (`session.rs` + `journal.rs` + `exporter.rs`)

> **Responsibility:** Eliminate the reference app's save-corruption bug forever, enforce strict Blind Mode + replay-date stamping during live sessions, and reveal analytics **only** inside standalone offline exports.

---

## 1. Atomic Session Persistence (`session.rs`)

### On-Disk Session Bundle Layout
```text
<AppData>/CleanReplay/sessions/<session-id>/
├── session.json          # Metadata, StitchPlan hashes, UTC cursor, TZ, speed, active modules, marker/jump states
├── journal.json          # Schema-driven ordered trade log (id, replay_date, direction, setups[], result, optional...)
├── drawings.json         # Portable MT5 chart objects across all open replay TFs (exported by Helper)
├── templates/            # Optional MT5 .tpl snapshots (e.g., M5.tpl, H1.tpl)
├── checksums.sha256      # SHA-256 of session.json, journal.json, drawings.json, templates/*
└── backups/              # Rotating valid snapshots (keepBackups = 10 by default, range 1..50)
    ├── snap_20261225_120102/
    └── ...
```

### Atomic Commit Protocol (Crash-Proof)
```mermaid
flowchart LR
  W1["1. Serialize to *.tmp"] --> W2["2. file.sync_all()\n(fsync to disk)"]
  W2 --> W3["3. Copy current valid\nfiles -> backups/snap_ts/"]
  W3 --> W4["4. Atomic rename\n*.tmp -> target.json"]
  W4 --> W5["5. Write checksums.sha256.tmp\n-> fsync -> rename"]
  W5 --> W6["6. Prune oldest backup\nbeyond keepBackups"]
```

- **Load & Integrity Verification:**
  1. Read `checksums.sha256` and verify SHA-256 of `session.json`, `journal.json`, and `drawings.json`.
  2. If primary passes → load cleanly.
  3. If primary fails (power cut, manual corruption, truncated file) → return `SessionError::CorruptPrimary { fallback_available }` pointing to the **newest checksum-verified snapshot** in `backups/` (never silently discard user data!).
  4. Verify `schemaVersion` matches supported migrators (`v1 -> ...`).
  5. Verify `.ctf` source files exist and match recorded identity (if moved, prompt user for folder relink without losing journal or cursor!).
- **Auto-Save Triggers (configurable):**
  - Periodic interval (`default 60s`) when dirty
  - Immediately after every trade Save / Edit / Delete
  - Immediately after every Jump / Teleport
  - Gracefully on window close

---

## 2. Blind Quick-Journal Store (`journal.rs`)

### Strict Blindness Invariant (Compile-Time Guarantee)
The live API returns `JournalLiveView`:
```text
JournalLiveView {
  replay_date: String,            // "YYYY-MM-DD" in active profile TZ at replay clock
  recent_trades: Vec<TradeEntry>, // strictly last N (default 5, configurable 1..25)
  blind_mode: bool,               // default true
}
```
Notice `JournalLiveView` **structurally has no fields** for `win_rate`, `profit_factor`, `total_trades`, `tp_count`, `sl_count`, `be_count`, `streak`, or `equity_curve`! It is mathematically impossible for a live HUD component to accidentally leak stats while `blind_mode == true`.

### `TradeEntry` Schema
```json
{
  "id": "tr_01JH...",
  "seq": 14,
  "replay_date": "2025-02-14",
  "symbol": "DJI30",
  "direction": "Buy",
  "setups": ["Setup A"],
  "result": "TP",
  "extra": {},
  "logged_at_utc": 1798185600,
  "edited_at_utc": null
}
```
- **Replay-Date Stamping Rule:** `replay_date` is formatted strictly from `replay_clock_utc` projected into `profile.timezone` (e.g., `"2025-02-14"`). **Time-of-day is intentionally omitted from exports/rows** per user specification. Host PC clock is used ONLY for `logged_at_utc`/`edited_at_utc` audit metadata (never displayed in live Blind view).
- **Edit/Delete Rules:** Editing an entry in the last-`N` dialog mutates `direction`, `setups`, `result`, and optional `extra` (`missed`, `note`, `r_multiple`, `rule_check`, etc.) while keeping **`replay_date` and `seq` immutable**. Soft-undo keeps the last action in memory for `5s` (`Ctrl+Z`).
- **Schema-Driven Hyper-Customization:** `journal.json` accepts arbitrary `directions`, `setupGroups` (`single`/`multi`), and `outcomes` defined in `profile.schema.json` — zero hardcoded strings in Rust!

---

## 3. Standalone Offline Exporter (`exporter.rs`)

Stats and performance analytics are computed **exclusively inside `exporter.rs`** on explicit user export request:

| Format | Contents | Offline? |
|---|---|---|
| **Standalone `.html` *(primary)*** | TradeMetrix-authentic monochrome report (`#F8F9FA`, `#FFFFFF`, `1px #E5E7EB`, `#1A1A1A` inline SVG equity curve when `R-Multiple` enabled or cumulative `R/+1/-1/0` curve otherwise), KPI grid (Total Trades, Win Rate, Loss/BE/Missed counts, Setup breakdown, Day-of-Week breakdown, Buy vs Sell), **chronological trade table showing `replay_date` only**, interactive vanilla-JS column/setup/outcome filters, **embedded fonts fallback + zero external CDNs** | **100% single self-contained `.html` file** |
| **`.csv`** | UTF-8 BOM-optional flat table (`Seq, ReplayDate, Symbol, Direction, Setups, Result, ...extra`) for Excel/Sheets | 100% |
| **`.md`** | Clean Markdown summary + tables for Obsidian/Notion | 100% |
| **`.json`** | Full structured session+journal backup (`schemaVersion: 1`) | 100% |

- **User Control:** Export Center lets the user toggle `Include Summary Statistics` ON/OFF (so even exported logs can remain pure chronological lists when desired!), pick date range / setups filter, and export either active session or merged multi-session comparison.
- **No XSS Risk:** All user-supplied strings (`setup` names, `note`, `symbol`) are strictly HTML-escaped before insertion into the generated `.html` template.
