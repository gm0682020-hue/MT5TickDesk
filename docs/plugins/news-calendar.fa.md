<div dir="rtl">

# راهنمای ریزمهندسی: Economic News Calendar (`news-calendar`)

[English](./news-calendar.md) · **فارسی** · **لایسنس:** `MIT` · **سورس‌کد:** [official-plugins/news-calendar/](../../official-plugins/news-calendar/)

## ۱. هدف و کاربرد
تقویم خبری آفلاین ۱۲ فرمته با ایندکس باینری .crnews، مخفی‌سازی خودکار Actual آینده و نوار رنگی سمت راست داک برای اخبار منتخب.

## ۲. جریان معماری

</div>

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["news-calendar\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/news-calendar/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

<div dir="rtl">

## ۳. قرارداد مانیفست و مجوزها
- **شناسه:** `news-calendar`
- **نسخه API:** `2.1`
- **مجوزها:** "data:read", "time:read", "chart:draw", "storage:own", "fs:ask", "ui:slots"
- **سرویس‌ها (Provides):** none
- **وابستگی‌ها (Inject):** "time.projector?"
- **فعال‌سازی:** "onStartup", "onSessionOpen", "onSlot:bar.right", "onSlot:dock.edge.right", "onSlot:drawer.tabs", "onSlot:settings.tabs"
- **سقف حافظه:** `64 MB`

### اسلات‌های UI
- `news-pill` -> slot `bar.right` (`declarative`) — News
- `news-edge` -> slot `dock.edge.right` (`declarative`) — News Edge Stripe
- `news-drawer` -> slot `drawer.tabs` (`iframe`) — News
- `news-import` -> slot `settings.tabs` (`iframe`) — News Calendar

### دستورات
- None

## ۴. راهنمای ساخت مجدد از صفر
۱. پوشه `template-plugin/` را کپی کرده و نام آن را `news-calendar` بگذارید.  
۲. در `manifest.json` مقدار `apiVersion: "2.1"`، `license: "MIT"` و مجوزهای دقیق بالا را تعریف کنید.  
۳. تابع `export default function apply(ctx)` را فقط با API عمومی `mt5tickdesk-sdk.d.ts` پیاده‌سازی کنید.  
۴. تمام هوک‌ها، تایمرها، پنجره‌ها و دستورات را داخل `ctx.effect(...)` ثبت کنید تا در زمان خاموش‌کردن یا Reload هیچ نشت منبعی باقی نماند.  
۵. آیکون `assets/icon.svg`، مستندات دوزبانه، `LICENSE` و `mt5tickdesk-plugin.json` را اضافه کرده و با `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug` بسته‌بندی کنید.

</div>
