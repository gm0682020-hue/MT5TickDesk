<div dir="rtl">

# Atomic Session Persistence (`session-persistence`)

[English](./README.md) · **فارسی** · **لایسنس:** [MIT](./LICENSE) · **نسخه API:** `v2.1`

ذخیره‌سازی اتمیک و راستی‌آزمایی‌شده با SHA-256، اتوسیو قابل تنظیم و نگهداری ۱۰ بکاپ معتبر قبلی.

## مشخصات فنی
- **مجوزها:** "data:read", "replay:control", "fs:ask", "storage:own", "ui:slots"
- **سرویس‌های ارائه‌شده (Provides):** "session.manager@1"
- **وابستگی‌ها (Inject):** none
- **فعال‌سازی:** "onStartup", "onSessionOpen", "onSlot:bar.right", "onSlot:settings.tabs"
- **سقف رم پیش‌فرض:** `32 MB`

### اسلات‌های رابط کاربری
- `save-pill` -> slot `bar.right` (`declarative`) — Save
- `session-settings` -> slot `settings.tabs` (`declarative`) — Sessions

### دستورات و میانبرها
- None

## مستندات عمیق و ساخت از صفر
برای مشاهده نمودار معماری Mermaid، جزئیات پیاده‌سازی و آموزش ساخت مجدد این پلاگین از صفر، فایل [docs/plugins/session-persistence.fa.md](../../docs/plugins/session-persistence.fa.md) را مطالعه کنید.

</div>
