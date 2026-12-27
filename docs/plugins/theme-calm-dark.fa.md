<div dir="rtl">

# راهنمای ریزمهندسی: Calm Dark Theme (`theme-calm-dark`)

[English](./theme-calm-dark.md) · **فارسی** · **لایسنس:** `MIT` · **سورس‌کد:** [official-plugins/theme-calm-dark/](../../official-plugins/theme-calm-dark/)

## ۱. هدف و کاربرد
تم تاریک تک‌رنگ آرام فقط با CSS و مصرف صفر رم QuickJS.

## ۲. جریان معماری

</div>

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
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
- **سقف حافظه:** `0 MB` (فقط CSS با `style.css` و بدون اجرای QuickJS)

### اسلات‌های UI
- None (CSS/headless)

### دستورات
- None

## ۴. راهنمای ساخت مجدد از صفر
۱. یک پوشه با نام `theme-calm-dark` همراه با `manifest.json` و `style.css` بسازید (نیازی به `index.js` نیست).  
۲. در `manifest.json` مقدار `apiVersion: "2.1"`، `license: "MIT"`، `"theme": "style.css"` و `"permissions": ["theme:override"]` را تعریف کنید.  
۳. در `style.css` فقط متغیرهای `:root { --cr-*: ...; }` را بازنویسی کنید (هسته دستورات `@import`، لینک‌های بیرونی و قواعد غیر `--cr-*` را حذف می‌کند).  
۴. آیکون `assets/icon.svg`، مستندات دوزبانه، `LICENSE` و `mt5tickdesk-plugin.json` را اضافه کرده و با `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug` بسته‌بندی کنید.

</div>
