# Economic News Calendar File Formats — Research & Universal Adapter Spec

> **Purpose:** Research every major economic calendar file format available locally or online, document exact schemas/quirks/rate limits, and design CleanReplay's **multi-format, offline-first News Calendar plugin** so users can import *any* standard format without lock-in.  
> **Status:** Research & Specification Complete (no code started).  
> **Sources Verified:** Local Phase 0 binary audit (`simulator_ff_events.bin`), Fair Economy / Forex Factory docs, MQL5 official Calendar API docs, Kaggle (`Ehsanrs2` / Investing.com), Trading Economics API docs, JBlanked API docs, iCalendar RFC 5545 `.ics`.

---

## 1. Landscape Summary: All Formats Traders Use

| # | Format / Source | History Depth | Native Export? | Typical Fields & Separator | Timestamp / TZ Quirk | Rate Limit / Access | CleanReplay Support Tier |
|---|---|---|---|---|---|---|---|
| 1 | **`simulator_ff_events.bin`** (Local binary) | **2007–2027** (`92,502` events verified!) | Local file already owned | Binary LE: `u32 ts`, 7-bit len UTF-8 strings, `i32 impact` | UTC Unix seconds (`0` ambiguity) | Offline local (`4.6 MB`) | **Tier 1 (Built-in Native)** |
| 2 | **Forex Factory / Fair Economy JSON** (`ff_calendar_thisweek.json`) | Current week only (official); multi-year via archives | Yes (`nfs.faireconomy.media`) | Array of objects: `title`, `country`, `date`, `impact`, `forecast`, `previous` (optional `actual`, `url`) | ISO 8601 with explicit offset (e.g. `-04:00` / `-05:00` NY) | **Strict: 2 req / 5 min** per IP/LAN; updated ~1/hr | **Tier 1 (Built-in Adapter)** |
| 3 | **Forex Factory XML** (`ff_calendar_thisweek.xml`) | Current week only | Yes (`nfs.faireconomy.media`) | `<weeklyevents><event>` with `<title>`, `<country>`, `<date>`, `<time>`, `<impact>`, `<forecast>`, `<previous>`, `<url>` (`CDATA`) | Split `MM-DD-YYYY` + `12:30am` / `All Day` / `Tentative` (US Eastern / GMT depending on feed) | Same `2 req / 5 min` limit | **Tier 1 (Built-in Adapter)** |
| 4 | **Forex Factory CSV** (Faireconomy + Kaggle `Ehsanrs2` / Hugging Face) | **Multi-year** (2007–present via community datasets) | Yes (Faireconomy weekly + community CSV/Parquet) | `DateTime`/`Date`+`Time`, `Currency`/`Country`, `Impact`, `Event`/`Title`, `Actual`, `Forecast`, `Previous` | Often naive local/UTC or `MM-DD-YYYY`; requires explicit TZ selector on import! | Offline local file | **Tier 1 (Built-in Adapter)** |
| 5 | **MT5 Native Calendar Export CSV** (`CalendarValueHistory`) | Deep history from broker's MT5 server | Via tiny MQL5 script export (`MQL5\Files\*.csv`) | `ValueID`, `EventID`, `Time`, `Currency`, `Importance`, `EventName`, `Actual`, `Forecast`, `Previous`, `ImpactType` | **Trade Server Time** (usually `NY-Close UTC+2/+3` — must convert via `tz.rs`!) | Free inside MT5 (requires live terminal once to export) | **Tier 1 (Built-in Adapter + optional helper exporter script)** |
| 6 | **Investing.com CSV** (Kaggle archives / browser exports) | Multi-year (2011–2020s via Kaggle) | No bulk button; community CSVs common | Date/Time, Country/Region, `exc_currency`, `exc_importance` (1–3 bulls), Event, `exc_actual`, `exc_forecast`, `exc_previous` | Often NY or UTC depending on scraper; header names vary across dumps | Anti-scraping on live site; offline CSV OK | **Tier 2 (Generic CSV Column Mapper + Preset)** |
| 7 | **Trading Economics JSON / CSV** | Deep historical (200 countries) | Official paid developer API | `CalendarId`, `Date`, `Country`, `Category`, `Event`, `Reference`, `Source`, `Actual`, `Forecast`, `TEForecast`, `Previous`, `Unit`, `Currency`, `Importance` (`1/2/3`) | UTC ISO 8601 without `Z` (`"2023-04-03T13:45:00"`) | API key / commercial plan | **Tier 2 (Auto-detected JSON/CSV Preset)** |
| 8 | **JBlanked / Fin2Dev / Apify JSON** | Multi-year (depending on tier) | Developer APIs | `event_id`, `title`/`event`, `currency`/`country`, `date`/`date_utc`, `impact`/`importance`, `actual`, `forecast`, `previous` | Usually UTC ISO 8601 or Unix epoch | API key / rate limits | **Tier 2 (JSON Field Mapper)** |
| 9 | **iCalendar (`.ics` / RFC 5545)** | Any subscribed/exported feed | Common export from brokers/Google/Outlook | `VEVENT`: `UID`, `DTSTART`, `DTEND`, `SUMMARY` (e.g. `[USD] CPI m/m`), `DESCRIPTION` (Impact/Forecast/Prev), `CATEGORIES` | `Z` (UTC) or `TZID=...` | Offline `.ics` file | **Tier 2 (Lightweight VEVENT Parser)** |
| 10 | **Myfxbook / FXStreet / Dukascopy** | Real-time + scraped archives | No free public historical bulk dump | Same core 6-tuple (`date`, `currency`, `impact`, `title`, `actual`, `forecast`, `previous`) | Varies per scraper | Commercial or scraper dumps | **Tier 2 (Covered via Generic CSV/JSON Mapper)** |
| 11 | **CleanReplay Normalized JSONL / NDJSON** | Custom / shareable packs | CleanReplay native export | One canonical `NewsEvent` JSON object per line (streamable, git-diffable!) | UTC Unix seconds + original source TZ tag | Offline local | **Tier 1 (Native Shareable Format)** |
| 12 | **Parquet / SQLite** (Power users / Quant datasets) | Huge multi-decade archives | Hugging Face / Kaggle / custom DB | Same canonical columns | Depends on file | Optional future adapter (not bundled to keep binary slim & RAM low) | **Tier 3 (Deferred / Plugin)** |

---

## 2. Verified Exact Format Notes & Edge Cases

### A. `simulator_ff_events.bin` (Phase 0 Verified — 100% Exact)
- Source: Local `simulator_ff_events.zip` archive (`4,601,869` bytes unpacked).
- Header (12 bytes LE): `u32 start_day (13514 = 2007-01-01)`, `u32 end_day (20824 = 2027-01-06)`, `u32 count (92502)`.
- Record sequence (92,502 records to exact EOF):
  - `u32 unix_ts_utc`
  - `7-bit-len UTF-8 currency` (C# `BinaryReader.ReadString()` LEB128 length prefix)
  - `i32 impact`
  - `7-bit-len UTF-8 name`
  - `7-bit-len UTF-8 actual`
  - `7-bit-len UTF-8 forecast`
  - `7-bit-len UTF-8 previous`
- **Data Catch:** Empty strings often encode `"\u{00a0}"` (NBSP `0xC2 0xA0`) or literal `"null"` → normalize both to `None`.
- **Zero network required:** Covers 20 years instantly offline!

### B. Fair Economy / Forex Factory Live Feeds (`nfs.faireconomy.media`)
- JSON payload uses ISO 8601 with explicit timezone offset (`"2026-05-08T08:30:00-04:00"`), keys: `title`, `country`, `date`, `impact`, `forecast`, `previous` (optional `actual`, `url`).
- XML payload wraps `<event>` inside `<weeklyevents>`, splits `<date>` (`MM-DD-YYYY`) and `<time>` (`12:30am`, `All Day`, `Tentative`) in `CDATA`.
- **Operational Trap:** Polling faster than **2 requests per 5 minutes** returns an HTML *"Request Denied"* page instead of JSON/XML! If optional online sync is ever added, enforce a local disk cache with **minimum 6-hour TTL** and validate `Content-Type` + first byte (`[` or `<`) before parsing. Default CleanReplay mode remains **100% offline local file import**.

### C. MetaTrader 5 Native Economic Calendar (`CalendarValueHistory`)
- **`MqlCalendarValue` scaling trap:** `actual_value`, `prev_value`, `revised_prev_value`, and `forecast_value` are stored as `long` **multiplied by `1,000,000`**. Missing values equal `LONG_MIN` (`-9223372036854775808`). Formatting uses `MqlCalendarEvent.digits`.
- **`importance` vs `impact_type` trap:**
  - `ENUM_CALENDAR_EVENT_IMPORTANCE` = volatility severity (`NONE=0`, `LOW=1`, `MODERATE=2`, `HIGH=3`) — matches Forex Factory's Low/Medium/High!
  - `ENUM_CALENDAR_EVENT_IMPACT` = directional currency bias (`NA=0`, `POSITIVE=1`, `NEGATIVE=2`) — do **not** confuse these two enums!
- **Timezone trap:** `MqlCalendarValue.time` is in **trade server time** (typically `NY-Close UTC+2/+3`). Exporter must record the server timezone so CleanReplay converts accurately to UTC.

### D. Generic Historical CSVs (Kaggle / Investing.com / Excel Saves)
- Common pitfalls to handle cleanly:
  - UTF-8 BOM (`EF BB BF`) from Excel CSV exports.
  - Delimiter variations: `,`, `;` (European Excel), `\t` (TSV).
  - Impact strings: `"High"`, `"High Impact Expected"`, `"3"`, `"3 bulls"`, `"Red"`, `"Holiday"`, `"Non-Economic"`.
  - Naive timestamps with NO timezone offset → **mandatory explicit Source Timezone dropdown** in the Import Wizard (never guess silently!).
  - Special times: `"All Day"`, `"Tentative"`, `"Day 1"` → store `time_precision: "all_day" | "tentative" | "exact"`.
  - **Look-ahead bias guard (crucial for Blind Backtesting!):** During live replay at timestamp `T`, the News Calendar widget shows `actual` **ONLY if `T >= event.ts_utc`** (before release time, show `forecast` and `previous`, hide `actual`!).

---

## 3. Canonical Internal `NewsEvent` Schema (All Adapters Converge Here)

```json
{
  "id": "sha256_prefix_16",
  "ts_utc": 1739539800,
  "time_precision": "exact",
  "currency": "USD",
  "impact": "high",
  "title": "Non-Farm Employment Change",
  "actual": "228K",
  "forecast": "175K",
  "previous": "151K",
  "direction_hint": null,
  "source": "simulator_ff_events.bin",
  "source_tz": "UTC"
}
```

- **Impact enum normalization:** `holiday | none | low | medium | high` (`u8` compact internally).
- **Currency normalization:** Uppercase ISO-3 (`USD`, `EUR`, `GBP`, `JPY`, `CHF`, `AUD`, `NZD`, `CAD`, `CNY`, `ALL`).
- **Source deduplication:** Deterministic key `(ts_utc / 60, currency, normalized_title_slug)` so merging two overlapping files (e.g., `simulator_ff_events.bin` through 2026 + a 2027 CSV) deduplicates cleanly and lets the user choose conflict priority (`prefer newer source` / `prefer non-empty actual`).
- **Indexed Cache Format (`.crnews` or SQLite-free binary + sidecar index):**
  - Importing any supported file converts/normalizes it once into `<AppData>/CleanReplay/news_cache/<source-id>.bin` (compact sorted-by-`ts_utc` array + day-offset index or binary search).
  - Range lookup for a visible replay day/week takes **`< 50 µs`**, RAM overhead `< 4 MB` even for 100,000+ events!

---

## 4. Universal Importer & Auto-Detection Pipeline

```mermaid
flowchart LR
  IN["Input File\n(.bin / .json / .jsonl / .xml / .csv / .tsv / .ics)"] --> SNIFF["Magic & Header Sniffer\n(FF Bin · FF JSON · FF XML · TE JSON · MT5 CSV · Generic CSV/JSON · iCal)"]
  SNIFF -->|Preset matched| MAP["Preset Field Mapper\n(Zero-click preview)"]
  SNIFF -->|Unknown columns| WIZ["Manual Column Mapper\n(User picks cols + Source TZ)"]
  MAP --> NORM["Normalizer\n(TZ->UTC · NBSP/'null'->None · Impact enum · ISO-3 · All-Day flag)"]
  WIZ --> NORM
  NORM --> DEDUP["Deduplicator & Validator\n(Preview sample rows + error count + gap summary)"]
  DEDUP --> CACHE["Sorted Local Cache\n(news_cache/*.crnews + SHA-256)"]
  CACHE --> RT["Blind-Safe Replay Filter\n(Hide 'actual' while replay_ts < event.ts_utc!)"]
```

---

## 5. Why This Fits CleanReplay's Principles
- **Offline-first & legal-safe:** No scraping bots, no CAPTCHA bypassing, no hammering Forex Factory servers. Users bring their own local files (`simulator_ff_events.bin`, exported MT5 CSV, Kaggle CSV, `.ics`, etc.).
- **Default `OFF` plugin:** Zero RAM/UI overhead for traders who ignore news during pure price-action backtests; toggle ON in 1 click inside `Settings → Plugins`.
- **Blind-mode compliant:** Hides `actual` numbers until the replay clock passes the exact release timestamp!
- **Optional MT5 visual markers:** When enabled, `CleanReplayHelper.ex5` can draw subtle vertical event hairlines (filtered by currency & impact, e.g., `USD High` only) — and respects a configurable `hide_before` rule if the user wants zero pre-announcement bias.
