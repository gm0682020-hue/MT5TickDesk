<div dir="rtl">

# راهنمای ریزمهندسی: Blind Quick-Journal (`quick-journal`)

[English](./quick-journal.md) · **فارسی** · **لایسنس:** `MIT` · **سورس‌کد:** [official-plugins/quick-journal/](../../official-plugins/quick-journal/)

## ۱. هدف و کاربرد
ژورنال سریع کیبوردی با FSM سخت‌گیرانه (1=Sell, 2=Buy -> Q/W/E/R -> A/S/D -> Enter)، ستاپ‌های ترکیبی multi/exclusive، ریل ۳تکه و نوتیفیکیشن کشویی.

## ۲. جریان معماری

</div>

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["quick-journal\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/quick-journal/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

<div dir="rtl">

## ۳. قرارداد مانیفست و مجوزها
- **شناسه:** `quick-journal`
- **نسخه API:** `2.1`
- **مجوزها:** "data:read", "time:read", "storage:own", "hotkey:register", "ui:slots", "window:create"
- **سرویس‌ها (Provides):** "journal@1"
- **وابستگی‌ها (Inject):** "time.projector?"
- **فعال‌سازی:** "onStartup", "onSessionOpen", "onCommand:journal.save", "onSlot:drawer.tabs", "onSlot:bar.right", "onSlot:dock.rail", "onSlot:settings.tabs"
- **سقف حافظه:** `32 MB`

### اسلات‌های UI
- `journal-drawer` -> slot `drawer.tabs` (`iframe`) — Journal
- `journal-toggle` -> slot `bar.right` (`declarative`) — Journal
- `journal-rail` -> slot `dock.rail` (`declarative`) — Journal Rail
- `journal-schema` -> slot `settings.tabs` (`declarative`) — Journal Schema

### دستورات
- `journal.dir.sell` — Journal: Direction Sell (default: `1`)
- `journal.dir.buy` — Journal: Direction Buy (default: `2`)
- `journal.res.tp` — Journal: Result TP (default: `A`)
- `journal.res.sl` — Journal: Result SL (default: `S`)
- `journal.res.be` — Journal: Result BE (default: `D`)
- `journal.save` — Journal: Save Trade (default: `Enter`)
- `journal.cancel` — Journal: Cancel / Reset Draft (default: `Escape`)
- `journal.undo` — Journal: Undo Last Action (default: `Ctrl+Z`)

## ۴. راهنمای ساخت مجدد از صفر
۱. پوشه `template-plugin/` را کپی کرده و نام آن را `quick-journal` بگذارید.  
۲. در `manifest.json` مقدار `apiVersion: "2.1"`، `license: "MIT"` و مجوزهای دقیق بالا را تعریف کنید.  
۳. تابع `export default function apply(ctx)` را فقط با API عمومی `mt5tickdesk-sdk.d.ts` پیاده‌سازی کنید.  
۴. تمام هوک‌ها، تایمرها، پنجره‌ها و دستورات را داخل `ctx.effect(...)` ثبت کنید تا در زمان خاموش‌کردن یا Reload هیچ نشت منبعی باقی نماند.  
۵. آیکون `assets/icon.svg`، مستندات دوزبانه، `LICENSE` و `mt5tickdesk-plugin.json` را اضافه کرده و با `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug` بسته‌بندی کنید.

</div>
