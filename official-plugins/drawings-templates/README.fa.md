<div dir="rtl">

# Drawings & Templates (`drawings-templates`)

[English](./README.md) · **فارسی** · **لایسنس:** [MIT](./LICENSE) · **نسخه API:** `v2.1`

ذخیره و بازیابی اشیاء ترسیمی کاربر و تمپلیت‌های چارت (.tpl) با ترتیب قطعی .tpl اول سپس drawings.json و شمارش زنده اشیاء.

## مشخصات فنی
- **مجوزها:** "chart:drawings", "chart:template", "time:read", "storage:own", "ui:slots"
- **سرویس‌های ارائه‌شده (Provides):** none
- **وابستگی‌ها (Inject):** "time.projector?"
- **فعال‌سازی:** "onStartup", "onSessionOpen", "onSlot:settings.tabs"
- **سقف رم پیش‌فرض:** `32 MB`

### اسلات‌های رابط کاربری
- `drawings-settings` -> slot `settings.tabs` (`declarative`) — Drawings & Templates

### دستورات و میانبرها
- None

## مستندات عمیق و ساخت از صفر
برای مشاهده نمودار معماری Mermaid، جزئیات پیاده‌سازی و آموزش ساخت مجدد این پلاگین از صفر، فایل [docs/plugins/drawings-templates.fa.md](../../docs/plugins/drawings-templates.fa.md) را مطالعه کنید.

</div>
