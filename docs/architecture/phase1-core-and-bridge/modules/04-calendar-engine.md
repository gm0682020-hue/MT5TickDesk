# Module 1.4 — Multi-Format News Calendar Engine (`calendar.rs`)

> **Full Format Research:** See [NEWS_CALENDAR_FORMATS.md](../../../research/NEWS_CALENDAR_FORMATS.md).  
> **Status:** Optional subsystem backing the default-`OFF` News Calendar plugin.

---

## 1. Module Pipeline

```mermaid
flowchart LR
  SRC["Local News File\n(.bin / .json / .jsonl / .xml / .csv / .tsv / .ics)"] --> DET["FormatDetector\n(Magic bytes + header sniff)"]
  DET --> ADPT["Adapter Trait\n(FfBin · FfJson · FfXml · Mt5Csv\nTeJson · Ics · GenericCsv · Jsonl)"]
  ADPT --> NORM["Normalizer\n(TZ->UTC · NBSP/'null'->None\nImpact u8 · ISO-3 · TimePrecision)"]
  NORM --> DEDUP["Deduplicator\nKey: (ts_utc/60, ccy, title_slug)"]
  DEDUP --> STORE["Sorted Binary Cache\nAppData/news_cache/{id}.crnews"]
  STORE --> QUERY["BlindSafeQuery(from_utc, to_utc, replay_utc, filters)"]
```

---

## 2. Internal Compact Representation

```text
NewsImpact: u8 { Holiday=0, None=1, Low=2, Medium=3, High=4 }
TimePrecision: u8 { Exact=0, AllDay=1, Tentative=2 }

NewsEvent {
  ts_utc: i64,
  precision: TimePrecision,
  currency: [u8; 3],        // uppercase ISO-3 (e.g., *b"USD", *b"ALL")
  impact: NewsImpact,
  title: String,
  actual: Option<String>,   // masked to None whenever replay_utc < ts_utc!
  forecast: Option<String>,
  previous: Option<String>,
  source_id: u16,
}
```
- `92,502` events from `simulator_ff_events.bin` fit comfortably in **`~3–4 MB`** RAM once interned/indexed, and range queries (`binary_search_by_key` on `ts_utc`) complete in **`< 50 µs`**.
- **Unloaded when Plugin OFF:** Zero memory cost when the user leaves News Calendar disabled.

---

## 3. Adapter Rules Summary

| Adapter | Key Parsing Rule | Edge-Case Guard |
|---|---|---|
| `FfBinAdapter` | Exact `simulator_ff_events.bin`: `12B` header (`start_day`, `end_day`, `count`) + LEB128 7-bit-len UTF-8 strings | Convert `"\u{00a0}"` and `"null"` → `None`; validate exact EOF |
| `FfJsonAdapter` | Array of `{ title, country, date, impact, forecast, previous, actual? }` | Parse RFC 3339 offset (`-04:00`/`-05:00`) → UTC; detect HTML *"Request Denied"* error page |
| `FfXmlAdapter` | Streaming `quick-xml` over `<weeklyevents><event>` | Parse `MM-DD-YYYY` + `12:30am` / `All Day` / `Tentative`; require explicit Source TZ if no offset |
| `Mt5CsvAdapter` | Header sniff for `ValueID,EventID,Time,Currency,Importance,...` | Convert server TZ → UTC; map `ENUM_CALENDAR_EVENT_IMPORTANCE` (NOT `impact_type`!); strip `LONG_MIN` placeholders |
| `TeJsonAdapter` | Trading Economics keys (`Date`, `Country`/`Currency`, `Event`, `Importance` `1/2/3`) | Treat naive ISO string as UTC per TE API contract |
| `IcsAdapter` | Lightweight RFC 5545 `VEVENT` parser (`DTSTART`, `SUMMARY`, `DESCRIPTION`) | Support `Z` (UTC) and `TZID=`; extract `[USD]` currency & impact tags if present |
| `GenericCsvAdapter` | User-provided `ColumnMap` + delimiter (`,`, `;`, `\t`) + `SourceTz` | Strip UTF-8 BOM; report skipped malformed rows honestly (never panic) |
| `CleanReplayJsonlAdapter` | One canonical `NewsEvent` JSON per line | Lossless shareable pack between users |

---

## 4. Strict Look-Ahead Bias Guard (Blind Replay Safety)

```text
function view_at_replay_time(ev: &NewsEvent, replay_utc: i64, reveal_actual_early: bool):
  visible_actual = if reveal_actual_early || replay_utc >= ev.ts_utc {
      ev.actual.clone()
  } else {
      None  // NEVER spoil the release result before its scheduled timestamp!
  }
```
Default `reveal_actual_early = false`. Only `forecast`, `previous`, `impact`, `currency`, `title`, and countdown remain visible prior to the event.
