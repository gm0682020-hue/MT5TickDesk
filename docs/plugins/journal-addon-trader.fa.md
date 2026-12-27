<div dir="rtl">

# `journal-addon-trader` — پل اتصال ژورنال و تریدر تمرینی

- **لایسنس:** MIT (`official-plugins/journal-addon-trader/LICENSE`)
- **نسخه:** `1.0.0` · **API:** `2.1` (پریزهای `Kernel v4`)
- **افزونه روی:** `quick-journal` · **وابستگی اختیاری:** `journal@1?`, `trader@1?`
- **دسترسی‌ها:** `data:read`, `storage:own`, `ui:slots`
- **بخش‌های خروجی:** `manual`، `simulated` و `all` (از طریق فیلتر `export.collect`)

## معماری و امکانات
- با `"extends": ["quick-journal"]` بدون تغییر در کد پلاگین والد، پس از `quick-journal` بارگذاری می‌شود.
- هر رکورد را با منشأ `origin` (`manual`، `simulated` یا `hybrid`) به همراه نماد، سود/زیان خالص و شماره ترتیب غیرتکراری (`seq`) برچسب‌گذاری می‌کند.
- کلید روشن/خاموش **نمایش انتخاب ستاپ روی چارت** را در تنظیمات اضافه می‌کند تا در صورت تمایل ثبت ستاپ فقط از پنجره ژورنال انجام شود.
- خروجی را از طریق `export.collect` به سه بخش مجزا تقسیم می‌کند: **ژورنال دستی**، **تریدهای شبیه‌سازی‌شده** و **ژورنال اصلی (`Master`)**.

سورس و راهنمای کوتاه: [`official-plugins/journal-addon-trader/`](../../official-plugins/journal-addon-trader/README.fa.md)

</div>
