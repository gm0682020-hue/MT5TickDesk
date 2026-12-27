<div dir="rtl">

# راهنمای ریزمهندسی: Smart Jump Slots (`jump-slots`)

[English](./jump-slots.md) · **فارسی** · **لایسنس:** `MIT` · **سورس‌کد:** [official-plugins/jump-slots/](../../official-plugins/jump-slots/)

## ۱. هدف و کاربرد
اسلات‌های زمانی انعطاف‌پذیر 0..N برای تلپورت به ساعت‌های مشخص و رد کردن روزهای تعطیل همراه با هوک‌های before.jump و after.jump.

## ۲. جریان معماری

</div>

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["jump-slots\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/jump-slots/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

<div dir="rtl">

## ۳. قرارداد مانیفست و مجوزها
- **شناسه:** `jump-slots`
- **نسخه API:** `2.1`
- **مجوزها:** "data:read", "replay:control", "time:read", "hotkey:register", "storage:own", "ui:slots"
- **سرویس‌ها (Provides):** none
- **وابستگی‌ها (Inject):** "time.projector?"
- **فعال‌سازی:** "onStartup", "onSessionOpen", "onSlot:bar.center", "onSlot:settings.tabs", "onCommand:jump.next"
- **سقف حافظه:** `32 MB`

### اسلات‌های UI
- `jump-bar` -> slot `bar.center` (`declarative`) — Jump Slots
- `jump-settings` -> slot `settings.tabs` (`declarative`) — Jump Slots

### دستورات
- `jump.next` — Jump to Next Slot (default: `N`)

## ۴. راهنمای ساخت مجدد از صفر
۱. پوشه `template-plugin/` را کپی کرده و نام آن را `jump-slots` بگذارید.  
۲. در `manifest.json` مقدار `apiVersion: "2.1"`، `license: "MIT"` و مجوزهای دقیق بالا را تعریف کنید.  
۳. تابع `export default function apply(ctx)` را فقط با API عمومی `mt5tickdesk-sdk.d.ts` پیاده‌سازی کنید.  
۴. تمام هوک‌ها، تایمرها، پنجره‌ها و دستورات را داخل `ctx.effect(...)` ثبت کنید تا در زمان خاموش‌کردن یا Reload هیچ نشت منبعی باقی نماند.  
۵. آیکون `assets/icon.svg`، مستندات دوزبانه، `LICENSE` و `mt5tickdesk-plugin.json` را اضافه کرده و با `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug` بسته‌بندی کنید.

</div>
