<div dir="rtl">

# راهنمای ریزمهندسی: Drawings & Templates (`drawings-templates`)

[English](./drawings-templates.md) · **فارسی** · **لایسنس:** `MIT` · **سورس‌کد:** [official-plugins/drawings-templates/](../../official-plugins/drawings-templates/)

## ۱. هدف و کاربرد
ذخیره و بازیابی اشیاء ترسیمی کاربر و تمپلیت‌های چارت (.tpl) با ترتیب قطعی .tpl اول سپس drawings.json و شمارش زنده اشیاء.

## ۲. جریان معماری

</div>

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["drawings-templates\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/drawings-templates/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

<div dir="rtl">

## ۳. قرارداد مانیفست و مجوزها
- **شناسه:** `drawings-templates`
- **نسخه API:** `2.1`
- **مجوزها:** "chart:drawings", "chart:template", "time:read", "storage:own", "ui:slots"
- **سرویس‌ها (Provides):** none
- **وابستگی‌ها (Inject):** "time.projector?"
- **فعال‌سازی:** "onStartup", "onSessionOpen", "onSlot:settings.tabs"
- **سقف حافظه:** `32 MB`

### اسلات‌های UI
- `drawings-settings` -> slot `settings.tabs` (`declarative`) — Drawings & Templates

### دستورات
- None

## ۴. راهنمای ساخت مجدد از صفر
۱. پوشه `template-plugin/` را کپی کرده و نام آن را `drawings-templates` بگذارید.  
۲. در `manifest.json` مقدار `apiVersion: "2.1"`، `license: "MIT"` و مجوزهای دقیق بالا را تعریف کنید.  
۳. تابع `export default function apply(ctx)` را فقط با API عمومی `mt5tickdesk-sdk.d.ts` پیاده‌سازی کنید.  
۴. تمام هوک‌ها، تایمرها، پنجره‌ها و دستورات را داخل `ctx.effect(...)` ثبت کنید تا در زمان خاموش‌کردن یا Reload هیچ نشت منبعی باقی نماند.  
۵. آیکون `assets/icon.svg`، مستندات دوزبانه، `LICENSE` و `mt5tickdesk-plugin.json` را اضافه کرده و با `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug` بسته‌بندی کنید.

</div>
