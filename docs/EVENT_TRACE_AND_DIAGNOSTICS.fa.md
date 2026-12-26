<div dir="rtl">

# سیستم Event Trace و خروجی عیب‌یابی Zip

[English](./EVENT_TRACE_AND_DIAGNOSTICS.md) · **فارسی**

سیستم لاگ ساده قبلی به‌طور کامل با موتور حرفه‌ای **Event Trace** (`src-tauri/src/trace.rs`) جایگزین شده است.

## درخت همبسته رویدادها (Trace Waterfall)

</div>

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

<div dir="rtl">

## فیلدهای هر Span (JSONL با چرخش `5 MiB × 5`)

- `seq`, `tsUtcNs`, `tsUtc`
- `traceId`, `spanId`, `parentId`
- `level` (`TRACE | DEBUG | INFO | WARN | ERROR`)
- `source`, `pluginId`, `event`, `durationUs`
- `replayUtcSec`, `replayDate`, `symbol`
- `payloadRedacted`, `error`

## بدون هیچ لگ روی پخش تیک

- بافر حلقه‌ای درون حافظه تا **`6,000` رویداد** نگه می‌دارد.
- نوشتن روی دیسک در ترد پس‌زمینه با `try_send` بدون مسدود کردن حلقه پخش انجام می‌شود.
- در حالت عادی فقط `INFO`/`WARN`/`ERROR` روی دیسک نوشته می‌شوند ولی به محض رخ دادن هر `WARN`/`ERROR`، کل درخت همبسته آن `traceId` از رم روی دیسک ذخیره می‌شود.
- گزینه **Record Full Trace** در تب **Logs & Trace** تمام رویدادهای `TRACE`/`DEBUG` را هم زنده ثبت می‌کند.

## پاک‌سازی خودکار اطلاعات حساس و Diagnostic Zip

توکن‌ها و مسیر کاربر (`C:\Users\<name>`) خودکار سانسور می‌شوند. تاریخچه معاملات **فقط** در صورت تیک زدن گزینه _Include Trades in Zip_ داخل فایل خروجی قرار می‌گیرد.

</div>
