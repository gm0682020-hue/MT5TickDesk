<div dir="rtl">

# Economic News Calendar (`news-calendar`)

[English](./README.md) · **فارسی** · **لایسنس:** [MIT](./LICENSE) · **نسخه API:** `v2.1`

تقویم خبری آفلاین ۱۲ فرمته با ایندکس باینری .crnews، مخفی‌سازی خودکار Actual آینده و نوار رنگی سمت راست داک برای اخبار منتخب.

## مشخصات فنی
- **مجوزها:** "data:read", "time:read", "chart:draw", "storage:own", "fs:ask", "ui:slots"
- **سرویس‌های ارائه‌شده (Provides):** none
- **وابستگی‌ها (Inject):** "time.projector?"
- **فعال‌سازی:** "onStartup", "onSessionOpen", "onSlot:bar.right", "onSlot:dock.edge.right", "onSlot:drawer.tabs", "onSlot:settings.tabs"
- **سقف رم پیش‌فرض:** `64 MB`

### اسلات‌های رابط کاربری
- `news-pill` -> slot `bar.right` (`declarative`) — News
- `news-edge` -> slot `dock.edge.right` (`declarative`) — News Edge Stripe
- `news-drawer` -> slot `drawer.tabs` (`iframe`) — News
- `news-import` -> slot `settings.tabs` (`iframe`) — News Calendar

### دستورات و میانبرها
- None

## مستندات عمیق و ساخت از صفر
برای مشاهده نمودار معماری Mermaid، جزئیات پیاده‌سازی و آموزش ساخت مجدد این پلاگین از صفر، فایل [docs/plugins/news-calendar.fa.md](../../docs/plugins/news-calendar.fa.md) را مطالعه کنید.

</div>
