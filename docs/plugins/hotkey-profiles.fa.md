<div dir="rtl">

# راهنمای ریزمهندسی: Hotkey Profiles (`hotkey-profiles`)

[English](./hotkey-profiles.md) · **فارسی** · **لایسنس:** `MIT` · **سورس‌کد:** [official-plugins/hotkey-profiles/](../../official-plugins/hotkey-profiles/)

## ۱. هدف و کاربرد
مدیریت پروفایل‌های کیبوردی (پیش‌فرض 1=Sell و 2=Buy) و تجمیع داینامیک تمام میانبرهای ثبت‌شده توسط سایر پلاگین‌ها.

## ۲. جریان معماری

</div>

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["hotkey-profiles\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/hotkey-profiles/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

<div dir="rtl">

## ۳. قرارداد مانیفست و مجوزها
- **شناسه:** `hotkey-profiles`
- **نسخه API:** `2.1`
- **مجوزها:** "hotkey:register", "replay:control", "data:read", "storage:own", "ui:slots"
- **سرویس‌ها (Provides):** none
- **وابستگی‌ها (Inject):** "time.projector?"
- **فعال‌سازی:** "onStartup", "onSlot:settings.tabs"
- **سقف حافظه:** `32 MB`

### اسلات‌های UI
- `hotkey-settings` -> slot `settings.tabs` (`declarative`) — Hotkeys

### دستورات
- `hotkeys.play-pause` — Play / Pause Replay (default: `Space`)
- `hotkeys.step-tick` — Step +1 Tick (default: `.`)
- `hotkeys.step-bar` — Step +1 Bar (M5) (default: `Shift+.`)
- `hotkeys.speed-up` — Speed Up Replay (default: `]`)
- `hotkeys.speed-down` — Slow Down Replay (default: `[`)

## ۴. راهنمای ساخت مجدد از صفر
۱. پوشه `template-plugin/` را کپی کرده و نام آن را `hotkey-profiles` بگذارید.  
۲. در `manifest.json` مقدار `apiVersion: "2.1"`، `license: "MIT"` و مجوزهای دقیق بالا را تعریف کنید.  
۳. تابع `export default function apply(ctx)` را فقط با API عمومی `mt5tickdesk-sdk.d.ts` پیاده‌سازی کنید.  
۴. تمام هوک‌ها، تایمرها، پنجره‌ها و دستورات را داخل `ctx.effect(...)` ثبت کنید تا در زمان خاموش‌کردن یا Reload هیچ نشت منبعی باقی نماند.  
۵. آیکون `assets/icon.svg`، مستندات دوزبانه، `LICENSE` و `mt5tickdesk-plugin.json` را اضافه کرده و با `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug` بسته‌بندی کنید.

</div>
