<div dir="rtl">

# Market Sessions Overlay (`sessions-overlay`)

[English](./README.md) · **فارسی** · **لایسنس:** [MIT](./LICENSE) · **نسخه API:** `v2.1`

ترسیم محدوده‌های زمانی سشن‌های معاملاتی (آسیا، لندن، نیویورک) هماهنگ با منطقه زمانی فعال چارت.

## مشخصات فنی
- **مجوزها:** "data:read", "time:read", "chart:draw", "storage:own", "ui:slots"
- **سرویس‌های ارائه‌شده (Provides):** none
- **وابستگی‌ها (Inject):** "time.projector?"
- **فعال‌سازی:** "onSessionOpen", "onSlot:status.pills", "onSlot:settings.tabs"
- **سقف رم پیش‌فرض:** `32 MB`

### اسلات‌های رابط کاربری
- `sessions-pill` -> slot `status.pills` (`declarative`) — Sessions
- `sessions-settings` -> slot `settings.tabs` (`declarative`) — Sessions Overlay

### دستورات و میانبرها
- None

## مستندات عمیق و ساخت از صفر
برای مشاهده نمودار معماری Mermaid، جزئیات پیاده‌سازی و آموزش ساخت مجدد این پلاگین از صفر، فایل [docs/plugins/sessions-overlay.fa.md](../../docs/plugins/sessions-overlay.fa.md) را مطالعه کنید.

</div>
