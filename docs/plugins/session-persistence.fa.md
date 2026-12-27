<div dir="rtl">

# راهنمای ریزمهندسی: Atomic Session Persistence (`session-persistence`)

[English](./session-persistence.md) · **فارسی** · **لایسنس:** `MIT` · **سورس‌کد:** [official-plugins/session-persistence/](../../official-plugins/session-persistence/)

## ۱. هدف و کاربرد
ذخیره‌سازی اتمیک و راستی‌آزمایی‌شده با SHA-256، اتوسیو قابل تنظیم و نگهداری ۱۰ بکاپ معتبر قبلی.

## ۲. جریان معماری

</div>

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["session-persistence\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/session-persistence/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

<div dir="rtl">

## ۳. قرارداد مانیفست و مجوزها
- **شناسه:** `session-persistence`
- **نسخه API:** `2.1`
- **مجوزها:** "data:read", "replay:control", "fs:ask", "storage:own", "ui:slots"
- **سرویس‌ها (Provides):** "session.manager@1"
- **وابستگی‌ها (Inject):** none
- **فعال‌سازی:** "onStartup", "onSessionOpen", "onSlot:bar.right", "onSlot:settings.tabs"
- **سقف حافظه:** `32 MB`

### اسلات‌های UI
- `save-pill` -> slot `bar.right` (`declarative`) — Save
- `session-settings` -> slot `settings.tabs` (`declarative`) — Sessions

### دستورات
- None

## ۴. راهنمای ساخت مجدد از صفر
۱. پوشه `template-plugin/` را کپی کرده و نام آن را `session-persistence` بگذارید.  
۲. در `manifest.json` مقدار `apiVersion: "2.1"`، `license: "MIT"` و مجوزهای دقیق بالا را تعریف کنید.  
۳. تابع `export default function apply(ctx)` را فقط با API عمومی `mt5tickdesk-sdk.d.ts` پیاده‌سازی کنید.  
۴. تمام هوک‌ها، تایمرها، پنجره‌ها و دستورات را داخل `ctx.effect(...)` ثبت کنید تا در زمان خاموش‌کردن یا Reload هیچ نشت منبعی باقی نماند.  
۵. آیکون `assets/icon.svg`، مستندات دوزبانه، `LICENSE` و `mt5tickdesk-plugin.json` را اضافه کرده و با `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug` بسته‌بندی کنید.

</div>
