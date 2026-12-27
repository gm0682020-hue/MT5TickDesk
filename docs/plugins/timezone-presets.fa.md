<div dir="rtl">

# راهنمای ریزمهندسی: Timezone Presets (`timezone-presets`)

[English](./timezone-presets.md) · **فارسی** · **لایسنس:** `MIT` · **سورس‌کد:** [official-plugins/timezone-presets/](../../official-plugins/timezone-presets/)

## ۱. هدف و کاربرد
تغییر سریع منطقه زمانی چارت (NY-Close، نیویورک، لندن، توکیو، UTC و آفست دلخواه) با پشتیبانی کامل DST.

## ۲. جریان معماری

</div>

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["timezone-presets\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/timezone-presets/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

<div dir="rtl">

## ۳. قرارداد مانیفست و مجوزها
- **شناسه:** `timezone-presets`
- **نسخه API:** `2.1`
- **مجوزها:** "kernel:time-projector", "time:read", "storage:own", "ui:slots"
- **سرویس‌ها (Provides):** "time.projector@1"
- **وابستگی‌ها (Inject):** none
- **فعال‌سازی:** "onStartup", "onSessionOpen", "onSlot:bar.right", "onSlot:settings.tabs"
- **سقف حافظه:** `32 MB`

### اسلات‌های UI
- `tz-pill` -> slot `bar.right` (`declarative`) — Timezone
- `tz-settings` -> slot `settings.tabs` (`declarative`) — Timezones

### دستورات
- None

## ۴. راهنمای ساخت مجدد از صفر
۱. پوشه `template-plugin/` را کپی کرده و نام آن را `timezone-presets` بگذارید.  
۲. در `manifest.json` مقدار `apiVersion: "2.1"`، `license: "MIT"` و مجوزهای دقیق بالا را تعریف کنید.  
۳. تابع `export default function apply(ctx)` را فقط با API عمومی `mt5tickdesk-sdk.d.ts` پیاده‌سازی کنید.  
۴. تمام هوک‌ها، تایمرها، پنجره‌ها و دستورات را داخل `ctx.effect(...)` ثبت کنید تا در زمان خاموش‌کردن یا Reload هیچ نشت منبعی باقی نماند.  
۵. آیکون `assets/icon.svg`، مستندات دوزبانه، `LICENSE` و `mt5tickdesk-plugin.json` را اضافه کرده و با `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug` بسته‌بندی کنید.

</div>
