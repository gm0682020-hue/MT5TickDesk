# Event Trace & Diagnostic Zip

**English** · [فارسی](./EVENT_TRACE_AND_DIAGNOSTICS.fa.md)

The legacy flat logger has been replaced with a structured, non-blocking **Event Trace** engine (`src-tauri/src/trace.rs`).

## Correlated Trace Waterfall

```mermaid
sequenceDiagram
  participant User as User (Enter)
  participant HK as HotkeyRouter
  participant QJ as quick-journal FSM
  participant WS as WorkspaceManager
  participant Rail as Dock 3-Segment Rail
  participant Toast as dock-toast Sibling

  User->>HK: trace_id = tr-0042
  HK->>QJ: hotkey.pressed (span sp-01)
  QJ->>WS: storage.atomicWrite (span sp-02)
  QJ->>Rail: dock.railReset (span sp-03)
  QJ->>Toast: window:toast.slideDown (span sp-04)
```

## Span Schema (JSONL, `5 MiB × 5` rotating)

Every span contains:
- `seq`, `tsUtcNs`, `tsUtc`
- `traceId`, `spanId`, `parentId`
- `level` (`TRACE | DEBUG | INFO | WARN | ERROR`)
- `source`, `pluginId`, `event`, `durationUs`
- `replayUtcSec`, `replayDate`, `symbol`
- `payloadRedacted`, `error`

## Zero Replay Lag Guarantee

- In-memory ring buffer holds **`6,000` spans**.
- Dedicated background writer thread consumes lines via non-blocking `try_send`.
- Normal mode persists `INFO`/`WARN`/`ERROR` to disk while retaining `TRACE`/`DEBUG` in RAM; **any `WARN`/`ERROR` auto-flushes its entire correlated `traceId` tree**.
- Toggle **Record Full Trace** in **Studio -> Logs & Trace** to stream every `TRACE`/`DEBUG` span continuously to JSONL.

## Secret & Path Redaction + Diagnostic Zip

Tokens (`ghp_*`, `github_pat_*`, `Bearer *`) and local home paths (`C:\Users\<name>`) are automatically redacted. Clicking **Diagnostic Zip** exports `traces.jsonl`, `diagnostics_meta.json`, `summary.json`, and **excludes trade history unless you explicitly tick _Include Trades in Zip_**.
