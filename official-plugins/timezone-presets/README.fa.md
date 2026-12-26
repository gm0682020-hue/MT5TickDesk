<div dir="rtl">

# Timezone Presets (`timezone-presets`)

[English](./README.md) · **فارسی** · **لایسنس:** [MIT](./LICENSE) · **نسخه API:** `v2.1`

تغییر سریع منطقه زمانی چارت (NY-Close، نیویورک، لندن، توکیو، UTC و آفست دلخواه) با پشتیبانی کامل DST.

## مشخصات فنی
- **مجوزها:** "kernel:time-projector", "time:read", "storage:own", "ui:slots"
- **سرویس‌های ارائه‌شده (Provides):** "time.projector@1"
- **وابستگی‌ها (Inject):** none
- **فعال‌سازی:** "onStartup", "onSessionOpen", "onSlot:bar.right", "onSlot:settings.tabs"
- **سقف رم پیش‌فرض:** `32 MB`

### اسلات‌های رابط کاربری
- `tz-pill` -> slot `bar.right` (`declarative`) — Timezone
- `tz-settings` -> slot `settings.tabs` (`declarative`) — Timezones

### دستورات و میانبرها
- None

## مستندات عمیق و ساخت از صفر
برای مشاهده نمودار معماری Mermaid، جزئیات پیاده‌سازی و آموزش ساخت مجدد این پلاگین از صفر، فایل [docs/plugins/timezone-presets.fa.md](../../docs/plugins/timezone-presets.fa.md) را مطالعه کنید.

</div>
