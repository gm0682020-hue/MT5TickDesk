<div dir="rtl">

# راهنمای ریزمهندسی: Export Center (`export-center`)

[English](./export-center.md) · **فارسی** · **لایسنس:** `MIT` · **سورس‌کد:** [official-plugins/export-center/](../../official-plugins/export-center/)

## ۱. هدف و کاربرد
تولید گزارش‌های مستقل HTML، CSV، JSON و Markdown که آمار فقط داخل فایل خروجی محاسبه می‌شود (در طول ریپلی کور باقی می‌ماند).

## ۲. جریان معماری

</div>

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["export-center\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/export-center/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

<div dir="rtl">

## ۳. قرارداد مانیفست و مجوزها
- **شناسه:** `export-center`
- **نسخه API:** `2.1`
- **مجوزها:** "journal:read", "export:register", "fs:ask", "storage:own", "ui:slots"
- **سرویس‌ها (Provides):** none
- **وابستگی‌ها (Inject):** "journal@1?"
- **فعال‌سازی:** "onSlot:settings.tabs", "onSlot:export.sections"
- **سقف حافظه:** `32 MB`

### اسلات‌های UI
- `export-panel` -> slot `settings.tabs` (`iframe`) — Export
- `export-summary` -> slot `export.sections` (`declarative`) — Export

### دستورات
- None

## ۴. راهنمای ساخت مجدد از صفر
۱. پوشه `template-plugin/` را کپی کرده و نام آن را `export-center` بگذارید.  
۲. در `manifest.json` مقدار `apiVersion: "2.1"`، `license: "MIT"` و مجوزهای دقیق بالا را تعریف کنید.  
۳. تابع `export default function apply(ctx)` را فقط با API عمومی `mt5tickdesk-sdk.d.ts` پیاده‌سازی کنید.  
۴. تمام هوک‌ها، تایمرها، پنجره‌ها و دستورات را داخل `ctx.effect(...)` ثبت کنید تا در زمان خاموش‌کردن یا Reload هیچ نشت منبعی باقی نماند.  
۵. آیکون `assets/icon.svg`، مستندات دوزبانه، `LICENSE` و `mt5tickdesk-plugin.json` را اضافه کرده و با `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug` بسته‌بندی کنید.

</div>
