<div dir="rtl">

# راهنمای ریزمهندسی: Market Sessions Overlay (`sessions-overlay`)

[English](./sessions-overlay.md) · **فارسی** · **لایسنس:** `MIT` · **سورس‌کد:** [official-plugins/sessions-overlay/](../../official-plugins/sessions-overlay/)

## ۱. هدف و کاربرد
ترسیم محدوده‌های زمانی سشن‌های معاملاتی (آسیا، لندن، نیویورک) هماهنگ با منطقه زمانی فعال چارت.

## ۲. جریان معماری

</div>

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["sessions-overlay\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/sessions-overlay/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

<div dir="rtl">

## ۳. قرارداد مانیفست و مجوزها
- **شناسه:** `sessions-overlay`
- **نسخه API:** `2.1`
- **مجوزها:** "data:read", "time:read", "chart:draw", "storage:own", "ui:slots"
- **سرویس‌ها (Provides):** none
- **وابستگی‌ها (Inject):** "time.projector?"
- **فعال‌سازی:** "onSessionOpen", "onSlot:status.pills", "onSlot:settings.tabs"
- **سقف حافظه:** `32 MB`

### اسلات‌های UI
- `sessions-pill` -> slot `status.pills` (`declarative`) — Sessions
- `sessions-settings` -> slot `settings.tabs` (`declarative`) — Sessions Overlay

### دستورات
- None

## ۴. راهنمای ساخت مجدد از صفر
۱. پوشه `template-plugin/` را کپی کرده و نام آن را `sessions-overlay` بگذارید.  
۲. در `manifest.json` مقدار `apiVersion: "2.1"`، `license: "MIT"` و مجوزهای دقیق بالا را تعریف کنید.  
۳. تابع `export default function apply(ctx)` را فقط با API عمومی `mt5tickdesk-sdk.d.ts` پیاده‌سازی کنید.  
۴. تمام هوک‌ها، تایمرها، پنجره‌ها و دستورات را داخل `ctx.effect(...)` ثبت کنید تا در زمان خاموش‌کردن یا Reload هیچ نشت منبعی باقی نماند.  
۵. آیکون `assets/icon.svg`، مستندات دوزبانه، `LICENSE` و `mt5tickdesk-plugin.json` را اضافه کرده و با `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug` بسته‌بندی کنید.

</div>
