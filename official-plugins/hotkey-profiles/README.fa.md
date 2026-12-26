<div dir="rtl">

# Hotkey Profiles (`hotkey-profiles`)

[English](./README.md) · **فارسی** · **لایسنس:** [MIT](./LICENSE) · **نسخه API:** `v2.1`

مدیریت پروفایل‌های کیبوردی (پیش‌فرض 1=Sell و 2=Buy) و تجمیع داینامیک تمام میانبرهای ثبت‌شده توسط سایر پلاگین‌ها.

## مشخصات فنی
- **مجوزها:** "hotkey:register", "replay:control", "data:read", "storage:own", "ui:slots"
- **سرویس‌های ارائه‌شده (Provides):** none
- **وابستگی‌ها (Inject):** "time.projector?"
- **فعال‌سازی:** "onStartup", "onSlot:settings.tabs"
- **سقف رم پیش‌فرض:** `32 MB`

### اسلات‌های رابط کاربری
- `hotkey-settings` -> slot `settings.tabs` (`declarative`) — Hotkeys

### دستورات و میانبرها
- `hotkeys.play-pause` — Play / Pause Replay (default: `Space`)
- `hotkeys.step-tick` — Step +1 Tick (default: `.`)
- `hotkeys.step-bar` — Step +1 Bar (M5) (default: `Shift+.`)

## مستندات عمیق و ساخت از صفر
برای مشاهده نمودار معماری Mermaid، جزئیات پیاده‌سازی و آموزش ساخت مجدد این پلاگین از صفر، فایل [docs/plugins/hotkey-profiles.fa.md](../../docs/plugins/hotkey-profiles.fa.md) را مطالعه کنید.

</div>
