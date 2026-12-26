<div dir="rtl">

# Export Center (`export-center`)

[English](./README.md) · **فارسی** · **لایسنس:** [MIT](./LICENSE) · **نسخه API:** `v2.1`

تولید گزارش‌های مستقل HTML، CSV، JSON و Markdown که آمار فقط داخل فایل خروجی محاسبه می‌شود (در طول ریپلی کور باقی می‌ماند).

## مشخصات فنی
- **مجوزها:** "journal:read", "export:register", "fs:ask", "storage:own", "ui:slots"
- **سرویس‌های ارائه‌شده (Provides):** none
- **وابستگی‌ها (Inject):** "journal@1"
- **فعال‌سازی:** "onSlot:settings.tabs", "onSlot:export.sections"
- **سقف رم پیش‌فرض:** `32 MB`

### اسلات‌های رابط کاربری
- `export-panel` -> slot `settings.tabs` (`iframe`) — Export
- `export-summary` -> slot `export.sections` (`declarative`) — Export

### دستورات و میانبرها
- None

## مستندات عمیق و ساخت از صفر
برای مشاهده نمودار معماری Mermaid، جزئیات پیاده‌سازی و آموزش ساخت مجدد این پلاگین از صفر، فایل [docs/plugins/export-center.fa.md](../../docs/plugins/export-center.fa.md) را مطالعه کنید.

</div>
