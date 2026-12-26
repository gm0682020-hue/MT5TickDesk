<div dir="rtl">

# Chart Snapshots (`chart-snap`)

[English](./README.md) · **فارسی** · **لایسنس:** [MIT](./LICENSE) · **نسخه API:** `v2.1`

ذخیره اسنپ‌شات PNG واقعی چارت در پوشه snapshots سیو فعال بدون تبدیل به base64 و بدون محدودیت ۲۰ عکس، با کلید CapsLock ایمن و گزینه عکس قبل از Next.

## مشخصات فنی
- **مجوزها:** "data:read", "chart:snap", "hotkey:register", "storage:own", "ui:slots"
- **سرویس‌های ارائه‌شده (Provides):** none
- **وابستگی‌ها (Inject):** none
- **فعال‌سازی:** "onStartup", "onSessionOpen", "onCommand:chart-snap.capture", "onSlot:bar.right", "onSlot:settings.tabs", "onSlot:export.sections"
- **سقف رم پیش‌فرض:** `32 MB`

### اسلات‌های رابط کاربری
- `snap-btn` -> slot `bar.right` (`declarative`) — Snap
- `snap-settings` -> slot `settings.tabs` (`declarative`) — Chart Snapshots
- `snap-export` -> slot `export.sections` (`declarative`) — Chart Snapshots

### دستورات و میانبرها
- `chart-snap.capture` — Capture Chart Snapshot (PNG) (default: `CapsLock`)

## مستندات عمیق و ساخت از صفر
برای مشاهده نمودار معماری Mermaid، جزئیات پیاده‌سازی و آموزش ساخت مجدد این پلاگین از صفر، فایل [docs/plugins/chart-snap.fa.md](../../docs/plugins/chart-snap.fa.md) را مطالعه کنید.

</div>
