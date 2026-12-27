<div dir="rtl">

# راهنمای ریزمهندسی: Chart Snapshots (`chart-snap`)

[English](./chart-snap.md) · **فارسی** · **لایسنس:** `MIT` · **سورس‌کد:** [official-plugins/chart-snap/](../../official-plugins/chart-snap/)

## ۱. هدف و کاربرد
ذخیره اسنپ‌شات PNG واقعی چارت در پوشه snapshots سیو فعال بدون تبدیل به base64 و بدون محدودیت ۲۰ عکس، با کلید CapsLock ایمن و گزینه عکس قبل از Next.

## ۲. جریان معماری

</div>

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["chart-snap\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/chart-snap/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

<div dir="rtl">

## ۳. قرارداد مانیفست و مجوزها
- **شناسه:** `chart-snap`
- **نسخه API:** `2.1`
- **مجوزها:** "data:read", "chart:snap", "chart:telemetry", "hotkey:register", "storage:own", "ui:slots", "service:provide"
- **سرویس‌ها (Provides):** "snap@1"
- **وابستگی‌ها (Inject):** none
- **فعال‌سازی:** "onStartup", "onSessionOpen", "onCommand:chart-snap.capture", "onSlot:bar.right", "onSlot:settings.tabs", "onSlot:export.sections"
- **سقف حافظه:** `32 MB`

### اسلات‌های UI
- `snap-btn` -> slot `bar.right` (`declarative`) — Snap
- `snap-settings` -> slot `settings.tabs` (`declarative`) — Chart Snapshots
- `snap-export` -> slot `export.sections` (`declarative`) — Chart Snapshots

### دستورات
- `chart-snap.capture` — Capture Chart Snapshot (PNG) (default: `CapsLock`)

## ۴. راهنمای ساخت مجدد از صفر
۱. پوشه `template-plugin/` را کپی کرده و نام آن را `chart-snap` بگذارید.  
۲. در `manifest.json` مقدار `apiVersion: "2.1"`، `license: "MIT"` و مجوزهای دقیق بالا را تعریف کنید.  
۳. تابع `export default function apply(ctx)` را فقط با API عمومی `mt5tickdesk-sdk.d.ts` پیاده‌سازی کنید.  
۴. تمام هوک‌ها، تایمرها، پنجره‌ها و دستورات را داخل `ctx.effect(...)` ثبت کنید تا در زمان خاموش‌کردن یا Reload هیچ نشت منبعی باقی نماند.  
۵. آیکون `assets/icon.svg`، مستندات دوزبانه، `LICENSE` و `mt5tickdesk-plugin.json` را اضافه کرده و با `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug` بسته‌بندی کنید.

</div>
