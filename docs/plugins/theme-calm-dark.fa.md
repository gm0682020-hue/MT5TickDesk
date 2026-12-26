<div dir="rtl">

# راهنمای ریزمهندسی: Calm Dark Theme (`theme-calm-dark`)

[English](./theme-calm-dark.md) · **فارسی** · **لایسنس:** `MIT` · **سورس‌کد:** [official-plugins/theme-calm-dark/](../../official-plugins/theme-calm-dark/)

## ۱. هدف و کاربرد
تم تاریک تک‌رنگ آرام فقط با CSS و مصرف صفر رم QuickJS.

## ۲. جریان معماری

</div>

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v3)"]
  Plugin["theme-calm-dark\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/theme-calm-dark/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

<div dir="rtl">

## ۳. قرارداد مانیفست و مجوزها
- **شناسه:** `theme-calm-dark`
- **نسخه API:** `2.1`
- **مجوزها:** "theme:override"
- **سرویس‌ها (Provides):** none
- **وابستگی‌ها (Inject):** none
- **فعال‌سازی:** "onStartup"
- **سقف حافظه:** `32 MB`

### اسلات‌های UI
- None (CSS/headless)

### دستورات
- None

## ۴. راهنمای ساخت مجدد از صفر
۱. پوشه `template-plugin/` را کپی کرده و نام آن را `theme-calm-dark` بگذارید.  
۲. در `manifest.json` مقدار `apiVersion: "2.1"`، `license: "MIT"` و مجوزهای دقیق بالا را تعریف کنید.  
۳. تابع `export default function apply(ctx)` را فقط با API عمومی `mt5tickdesk-sdk.d.ts` پیاده‌سازی کنید.  
۴. تمام هوک‌ها، تایمرها، پنجره‌ها و دستورات را داخل `ctx.effect(...)` ثبت کنید تا در زمان خاموش‌کردن یا Reload هیچ نشت منبعی باقی نماند.  
۵. آیکون `assets/icon.svg`، مستندات دوزبانه، `LICENSE` و `mt5tickdesk-plugin.json` را اضافه کرده و با `.\scripts\pack-plugins.ps1` بسته‌بندی کنید.

</div>
