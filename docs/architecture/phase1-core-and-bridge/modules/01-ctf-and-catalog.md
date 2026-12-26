# Module 1.1 — `.ctf` Reader & Multi-File Catalog (`ctf.rs` + `catalog.rs`)

> **Responsibility:** Safe, read-only, O(1) day-seek streaming over raw `.ctf` tick archives and deterministic multi-folder stitching across overlapping/split files.

---

## 1. Verified `.ctf` Binary Layout (Phase 0 Audit: 25/25 Files, 0 Issues)

```text
Offset 0x000000 (0)
+-------------------------------------------------------------------+
| Header (64 bytes)                                                 |
|   [0..4]   u32 LE  start_day   (days since 1970-01-01 UTC)        |
|   [4..8]   u32 LE  end_day     (inclusive)                        |
|   [8..12]  u32 LE  digits      (e.g., BTCUSD=1, DJI30/XAU=3, FX=5)|
|   [12..64] [u8;52] reserved    (verified all zero across 25 files)|
+-------------------------------------------------------------------+
Offset 0x000040 (64)
+-------------------------------------------------------------------+
| Day Offset Table (240,000 bytes = 30,000 × u64 LE)                |
|   table[day] = byte offset from file start                        |
|   WARNING: indices outside [start_day..=end_day] may hold STALE   |
|            offsets > file_len! table[end_day + 1] may hold EOF!   |
+-------------------------------------------------------------------+
Offset 0x03A9C0 (240,064 = DATA_START)
+-------------------------------------------------------------------+
| Variable-length Day Chunks (consecutive, packed)                  |
|   Empty day: table[next_valid] == table[day]  (0 bytes -> 0 ticks)|
|   Non-empty day: sequential tick records (delta-encoded bids/asks)|
+-------------------------------------------------------------------+
```

> **Note:** Exact per-record decoding inside day chunks is already verified in Phase 0 across all 25 files (zero `cross`, zero `badOff`, 100% overlap parity). `ctf.rs` implements the exact streaming decoder with **zero** allocations per tick (writes into a reusable `Vec<RawTick>`).

---

## 2. Critical Defensive Rules (Learned from Phase 0)

1. **Strict Day Window:** NEVER read or index outside `start_day..=end_day` except capped `off1` lookup up to `min(30_000, end_day + 2)`.
2. **Offset Validation:** Reject any `off0` where `off0 < 240_064 || off0 > file_len`.
3. **Zero-Byte Empty Days:** When `off1 == off0` (observed **`11,786` times** across the 25 archives, e.g., holidays/weekends), return an empty slice cleanly — never treat as an error.
4. **EOF Sentinel Handling:** `table[end_day + 1]` may equal `file_len` (e.g., `HSI_2` day `20729`). Treat `off1 == file_len` as valid chunk end.
5. **Lossless Quotes:** Preserve flat quotes (observed `13,437` in 3 sampled `USDJPY` days!) and all intra-second ticks (observed max `19 ticks/sec`, still safe for `≥ 1,000 ticks/sec` via duplicate `time_msc`).
6. **Memory Bound:** Read at most one day chunk at a time (`~1–15 MB` worst-case raw chunk? Stream in `256 KB` buffered slices so RAM stays `< 4–8 MB` even on huge days!).

---

## 3. Data Structures & Interfaces

```text
CtfHeader { path, file_len, start_day, end_day, digits, header_sha256 }
RawTick   { unix_sec: u32, seq_in_sec: u16, bid: f64, ask: f64, flags: u8 }
TickCursor { source_idx: usize, day: u32, tick_in_day: u32, unix_sec: u32, seq_in_sec: u16 }

StitchSegment {
  file_path: PathBuf,
  file_sha256: String,      // sampled fast fingerprint + full hash on session create
  from_day: u32,            // inclusive
  to_day: u32,              // inclusive
  digits: u8,
}

CatalogGap { from_day: u32, to_day: u32, gap_days: u32 }

CatalogEntry {
  symbol: String,           // normalized e.g. "DJI30", "XAUUSD", "NQ100"
  digits: u8,
  segments: Vec<StitchSegment>,
  gaps: Vec<CatalogGap>,    // e.g., JP225 327d, NQ100 111d, WTI 60d
  total_days: u32,
  first_day: u32,
  last_day: u32,
}
```

---

## 4. Multi-File Stitching Algorithm (`catalog.rs`)

```mermaid
flowchart TD
  SCAN["Scan configured folders\n(recursive, *.ctf only)"] --> PARSE["Read 64B header + validate\nstart_day, end_day, digits, bounds"]
  PARSE --> GROUP["Group by normalized symbol\n(strip _2 / _part / suffix patterns)"]
  GROUP --> SORT["Sort files by (start_day ASC, end_day DESC, size DESC)"]
  SORT --> WALK["Greedy non-overlapping segment builder"]
  WALK --> OV{"Overlap with previous segment?"}
  OV -->|Yes| CHECK["Verify boundary day tick count/hash parity\n(warn if mismatch; trim new start_day = prev.end_day + 1)"]
  OV -->|No, gap > 0| GAP["Record CatalogGap(prev.end_day+1 .. next.start_day-1)"]
  OV -->|No, contiguous| ADD["Append StitchSegment"]
  CHECK --> ADD
  GAP --> ADD
  ADD --> OUT["CatalogEntry ready for UI & ReplayEngine"]
```

- **Zero Duplicate Ticks:** At overlap boundaries (like `DJI30` `2024-06-03`, `100,990` ticks exact match), the primary file owns through `prev.end_day`; the continuation starts strictly at `prev.end_day + 1`.
- **Gap Transparency:** Gaps (such as `JP225` `327d`, `NQ100` `111d`, `WTI` `60d`) are surfaced honestly in Data Catalog and cleanly skipped with a subtle info note during Jump/Play (never silently hanging).
- **Digit Normalization Guard:** If two segments for the same symbol declare different `digits`, pick `max(digits)` and normalize price rounding transparently with a catalog warning.

---

## 5. Performance & Complexity
- Header scan of 25 files: `< 15 ms` total.
- Seek to any day in 19 years of `XAUUSD` (`4 GB+`): **`O(1)`** single `pread`/seek (`< 0.2 ms`).
- Day chunk decode of `250,000` ticks: `< 20 ms` in release Rust.
- Peak RAM: **`< 8 MB`** regardless of total `.ctf` archive size on disk.
