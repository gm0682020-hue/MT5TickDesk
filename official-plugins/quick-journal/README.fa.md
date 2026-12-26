<div dir="rtl">

# Blind Quick-Journal (`quick-journal`)

[English](./README.md) · **فارسی** · **لایسنس:** [MIT](./LICENSE) · **نسخه API:** `v2.1`

ژورنال سریع کیبوردی با FSM سخت‌گیرانه (1=Sell, 2=Buy -> Q/W/E/R -> A/S/D -> Enter)، ستاپ‌های ترکیبی multi/exclusive، ریل ۳تکه و نوتیفیکیشن کشویی.

## مشخصات فنی
- **مجوزها:** "data:read", "time:read", "storage:own", "hotkey:register", "ui:slots", "window:create"
- **سرویس‌های ارائه‌شده (Provides):** "journal@1"
- **وابستگی‌ها (Inject):** "time.projector?"
- **فعال‌سازی:** "onStartup", "onSessionOpen", "onCommand:journal.save", "onSlot:drawer.tabs", "onSlot:bar.right", "onSlot:dock.rail", "onSlot:settings.tabs"
- **سقف رم پیش‌فرض:** `32 MB`

### اسلات‌های رابط کاربری
- `journal-drawer` -> slot `drawer.tabs` (`iframe`) — Journal
- `journal-toggle` -> slot `bar.right` (`declarative`) — Journal
- `journal-rail` -> slot `dock.rail` (`declarative`) — Journal Rail
- `journal-schema` -> slot `settings.tabs` (`declarative`) — Journal Schema

### دستورات و میانبرها
- `journal.dir.sell` — Journal: Direction Sell (default: `1`)
- `journal.dir.buy` — Journal: Direction Buy (default: `2`)
- `journal.res.tp` — Journal: Result TP (default: `A`)
- `journal.res.sl` — Journal: Result SL (default: `S`)
- `journal.res.be` — Journal: Result BE (default: `D`)
- `journal.save` — Journal: Save Trade (default: `Enter`)
- `journal.cancel` — Journal: Cancel / Reset Draft (default: `Escape`)
- `journal.undo` — Journal: Undo Last Action (default: `Ctrl+Z`)

## مستندات عمیق و ساخت از صفر
برای مشاهده نمودار معماری Mermaid، جزئیات پیاده‌سازی و آموزش ساخت مجدد این پلاگین از صفر، فایل [docs/plugins/quick-journal.fa.md](../../docs/plugins/quick-journal.fa.md) را مطالعه کنید.

</div>
