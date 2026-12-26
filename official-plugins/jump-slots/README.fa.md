<div dir="rtl">

# Smart Jump Slots (`jump-slots`)

[English](./README.md) · **فارسی** · **لایسنس:** [MIT](./LICENSE) · **نسخه API:** `v2.1`

اسلات‌های زمانی انعطاف‌پذیر 0..N برای تلپورت به ساعت‌های مشخص و رد کردن روزهای تعطیل همراه با هوک‌های before.jump و after.jump.

## مشخصات فنی
- **مجوزها:** "data:read", "replay:control", "time:read", "hotkey:register", "storage:own", "ui:slots"
- **سرویس‌های ارائه‌شده (Provides):** none
- **وابستگی‌ها (Inject):** "time.projector?"
- **فعال‌سازی:** "onStartup", "onSessionOpen", "onSlot:bar.center", "onSlot:settings.tabs", "onCommand:jump.next"
- **سقف رم پیش‌فرض:** `32 MB`

### اسلات‌های رابط کاربری
- `jump-bar` -> slot `bar.center` (`declarative`) — Jump Slots
- `jump-settings` -> slot `settings.tabs` (`declarative`) — Jump Slots

### دستورات و میانبرها
- `jump.next` — Jump to Next Slot (default: `N`)

## مستندات عمیق و ساخت از صفر
برای مشاهده نمودار معماری Mermaid، جزئیات پیاده‌سازی و آموزش ساخت مجدد این پلاگین از صفر، فایل [docs/plugins/jump-slots.fa.md](../../docs/plugins/jump-slots.fa.md) را مطالعه کنید.

</div>
