# Module 1.5 — Binary Tick Codec & Cross-Platform Mailbox (`crates/bridge` + `schema/`)

> **Verified Contract:** Verified against live MT5 build `6410`.  
> **Transport:** Atomic file mailbox `Terminal/Common/Files/CleanReplay/` (`OrderSend = 0`; optional `shell32.dll::ShellExecuteW` ONLY for auto-launch) — works identically on Windows 10/11 and Linux (`Wine` / `Bottles` / `CrossOver`).

---

## 1. Exact `60`-Byte `RawMqlTick` Wire Layout (`tick.rs`)

> **CRITICAL PHASE 0 FINDING:** Standard C/Rust `#[repr(C)]` aligns `MqlTick` to **`64` bytes** and corrupts every tick after index 0. MT5 build `6410` packs `MqlTick` to **exactly `60` bytes** (`<qddddqId`).

| Byte Offset | Size | MQL5 Type | Rust Type | Field | Phase 0 Verification |
|---|---|---|---|---|---|
| `0..8` | `8` | `datetime` | `i64` LE | `time` | `60 4C AF 67 00 00 00 00` (`1739541600`) |
| `8..16` | `8` | `double` | `f64` LE | `bid` | `44600.125` |
| `16..24` | `8` | `double` | `f64` LE | `ask` | `44601.375` |
| `24..32` | `8` | `double` | `f64` LE | `last` | `0.0` |
| `32..40` | `8` | `ulong` | `u64` LE | `volume` | `0` |
| `40..48` | `8` | `long` | `i64` LE | `time_msc` | `1739541600250` |
| `48..52` | `4` | `uint` | `u32` LE | `flags` | `6` (`TICK_FLAG_BID \| TICK_FLAG_ASK`) |
| `52..60` | `8` | `double` | `f64` LE | `volume_real` | `42.5` lit bytes `[57..59]` |

- **Implementation Rule:** Prefer explicit `write_le_bytes(&self, out: &mut [u8; 60])` (zero UB from unaligned packed references) **plus** compile-time `const _: () = assert!(TICK_WIRE_SIZE == 60);` and unit test asserting exact equality to Phase 0 `known_tick_hex`.
- **Batch File Format (`batches/batch_<seq>.bin`):**
  - Header: **none** (pure packed `N × 60` bytes) OR tiny `16B` magic/checksum? **Use tiny `16B` header (`CRTB` + `u32 version=1` + `u32 count` + `u32 crc32`)** so MT5 rejects any half-written or mismatched batch immediately and knows exact `count` without relying only on `FileSize % 60 == 0`.

---

## 2. Mailbox Directory & File Protocol (`mailbox.rs`)

```text
Common/Files/CleanReplay/
├── cmd.json             # Rust -> MT5 (single active command, atomic rename)
├── evt.json             # MT5 -> Rust (last ack / hotkey / drawings_ready / error, atomic rename)
├── state.json           # MT5 -> Rust (heartbeat ~250ms, symbol, charts[], last_time_msc)
├── batches/
│   └── batch_<seq>.bin  # Immutable binary tick batch; deleted by MT5 after ack
├── drawings/
│   └── dump_<seq>.json  # Multi-chart portable object snapshots (UTF-8)
└── templates/
    └── <tf>_<seq>.tpl   # Native MT5 chart templates
```

- **Encoding:** Always **UTF-8** (`FileOpen(..., FILE_TXT | FILE_ANSI, '\t', CP_UTF8)` verified `utf8_roundtrip_ok=true` in Phase 0!).
- **Atomicity:** Write `<name>.tmp` → close/`sync_all` → atomic rename (`FileMove(..., FILE_REWRITE)` on MQL5; `fs::rename` on Rust — Windows retry loop `5×` over `2..10 ms` for transient AV/indexer sharing locks!).
- **Measured Overhead (Phase 0):** `0.75 ms` per full write+close+atomic-move+open+read+close cycle (`100/100` success).

---

## 3. Command & Event Contracts (`protocol.rs` + `schema/`)

### Rust → MT5 (`ipc-message.schema.json` — already exists)
`ping`, `init_symbol`, `reset_symbol`, `load_batch`, `open_chart`, `set_marker`, `clear_marker`, `export_drawings`, `import_drawings`, `save_template`, `apply_template`, `capture_screenshot`, `shutdown`.

### MT5 → Rust (Companion `ipc-event.schema.json` — planned addition in Phase 1)
```json
{
  "protocol": 1,
  "seq": 42,
  "ack_cmd_seq": 41,
  "ts_utc_ms": 1798185600123,
  "event": "hotkey | ack | drawings_ready | template_ready | screenshot_ready | error",
  "payload": {}
}
```

### Queue & Reconnect Semantics
- **Strictly monotonic `seq`:** Both sides ignore duplicate `seq <= last_processed_seq` (idempotency!).
- **Adaptive Poll Cadence:**
  - Playing: `16 ms` (`60 Hz` responsive feel)
  - Paused/Idle: `200 ms` (`~0%` CPU)
- **Heartbeat Watchdog:** `state.json` older than `2,000 ms` → `BridgeState::Disconnected` → `ReplayEngine` pauses safely at last **acked** tick cursor (never skips forward blindly!).
- **Graceful Cleanup:** On `shutdown` or `batch_<seq>.bin` ack, MT5 deletes processed batch files so `Common/Files/CleanReplay/batches/` never accumulates junk.
