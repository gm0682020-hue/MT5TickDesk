<div dir="rtl">

# Multi-File Catalog (`multi-file-catalog`)

[English](./README.md) · **فارسی** · **لایسنس:** [MIT](./LICENSE) · **نسخه API:** `v2.1`

اسکن و اتصال چندین فایل .ctf تکه‌تکه به یک خط زمانی پیوسته همراه با تشخیص شفاف شکاف‌های دیتایی.

## مشخصات فنی
- **مجوزها:** "kernel:data-provider", "fs:ask", "storage:own", "ui:slots", "hotkey:register"
- **سرویس‌های ارائه‌شده (Provides):** "data.provider@1"
- **وابستگی‌ها (Inject):** none
- **فعال‌سازی:** "onStartup", "onSlot:bar.left", "onSlot:settings.tabs", "onCommand:catalog.add-files"
- **سقف رم پیش‌فرض:** `32 MB`

### اسلات‌های رابط کاربری
- `catalog-pill` -> slot `bar.left` (`declarative`) — Catalog
- `catalog-settings` -> slot `settings.tabs` (`iframe`) — Catalog

### دستورات و میانبرها
- `catalog.add-files` — Add .ctf Archive to Catalog (default: ``)
- `catalog.scan-folder` — Scan Folder for .ctf Archives (default: ``)

## مستندات عمیق و ساخت از صفر
برای مشاهده نمودار معماری Mermaid، جزئیات پیاده‌سازی و آموزش ساخت مجدد این پلاگین از صفر، فایل [docs/plugins/multi-file-catalog.fa.md](../../docs/plugins/multi-file-catalog.fa.md) را مطالعه کنید.

</div>
