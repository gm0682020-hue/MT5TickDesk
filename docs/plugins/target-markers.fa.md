<div dir="rtl">

# راهنمای ریزمهندسی: Target Candle Markers (`target-markers`)

[English](./target-markers.md) · **فارسی** · **لایسنس:** `MIT` · **سورس‌کد:** [official-plugins/target-markers/](../../official-plugins/target-markers/)

## ۱. هدف و کاربرد
رسم خط عمودی هدف روی کندل مشخص و حذف خودکار آن N دقیقه قبل از رسیدن (پیش‌فرض ۵ دقیقه) بدون توقف پخش.

## ۲. جریان معماری

</div>

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["target-markers\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/target-markers/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

<div dir="rtl">

## ۳. قرارداد مانیفست و مجوزها
- **شناسه:** `target-markers`
- **نسخه API:** `2.1`
- **مجوزها:** "data:read", "chart:draw", "time:read", "storage:own", "ui:slots"
- **سرویس‌ها (Provides):** none
- **وابستگی‌ها (Inject):** "time.projector?"
- **فعال‌سازی:** "onStartup", "onSessionOpen", "onSlot:bar.center", "onSlot:settings.tabs"
- **سقف حافظه:** `32 MB`

### اسلات‌های UI
- `marker-pill` -> slot `bar.center` (`declarative`) — Target Marker
- `marker-settings` -> slot `settings.tabs` (`declarative`) — Target Markers

### دستورات
- None

## ۴. راهنمای ساخت مجدد از صفر
۱. پوشه `template-plugin/` را کپی کرده و نام آن را `target-markers` بگذارید.  
۲. در `manifest.json` مقدار `apiVersion: "2.1"`، `license: "MIT"` و مجوزهای دقیق بالا را تعریف کنید.  
۳. تابع `export default function apply(ctx)` را فقط با API عمومی `mt5tickdesk-sdk.d.ts` پیاده‌سازی کنید.  
۴. تمام هوک‌ها، تایمرها، پنجره‌ها و دستورات را داخل `ctx.effect(...)` ثبت کنید تا در زمان خاموش‌کردن یا Reload هیچ نشت منبعی باقی نماند.  
۵. آیکون `assets/icon.svg`، مستندات دوزبانه، `LICENSE` و `mt5tickdesk-plugin.json` را اضافه کرده و با `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug` بسته‌بندی کنید.

</div>
