<div dir="rtl">

# Target Candle Markers (`target-markers`)

[English](./README.md) · **فارسی** · **لایسنس:** [MIT](./LICENSE) · **نسخه API:** `v2.1`

رسم خط عمودی هدف روی کندل مشخص و حذف خودکار آن N دقیقه قبل از رسیدن (پیش‌فرض ۵ دقیقه) بدون توقف پخش.

## مشخصات فنی
- **مجوزها:** "data:read", "chart:draw", "time:read", "storage:own", "ui:slots"
- **سرویس‌های ارائه‌شده (Provides):** none
- **وابستگی‌ها (Inject):** "time.projector?"
- **فعال‌سازی:** "onStartup", "onSessionOpen", "onSlot:bar.center", "onSlot:settings.tabs"
- **سقف رم پیش‌فرض:** `32 MB`

### اسلات‌های رابط کاربری
- `marker-pill` -> slot `bar.center` (`declarative`) — Target Marker
- `marker-settings` -> slot `settings.tabs` (`declarative`) — Target Markers

### دستورات و میانبرها
- None

## مستندات عمیق و ساخت از صفر
برای مشاهده نمودار معماری Mermaid، جزئیات پیاده‌سازی و آموزش ساخت مجدد این پلاگین از صفر، فایل [docs/plugins/target-markers.fa.md](../../docs/plugins/target-markers.fa.md) را مطالعه کنید.

</div>
