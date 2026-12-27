<div dir="rtl">

# راهنمای فنی توسعه پلاگین — MT5TickDesk Plugin Kernel v4 (`MIT`)

[English](./PLUGINS_TECHNICAL_GUIDE.md) · **فارسی**

تمامی بخش‌های هسته پلاگین (`crates/plugins/`)، تعاریف تایپ‌اسکریپت (`mt5tickdesk-sdk.d.ts`)، قالب `template-plugin/` و هر **۱۵ پلاگین رسمی** تحت لایسنس آزاد **MIT** منتشر می‌شوند.

## فضای نام‌های موجود روی `ctx`

- `ctx.provide(service, api)` / `ctx.inject(service)` / `ctx.has(service)` — تزریق وابستگی الهام‌گرفته از Cordis (DAG بدون چرخه)
- `ctx.on(event, fn)` / `ctx.emit(event, payload)` / `ctx.filter(hook, fn)` / `ctx.intercept(guard, fn)` — سیستم هوک و فیلتر
- `ctx.effect(fn)` — پشته آزادسازی معکوس (LIFO) خودکار روی Unload/Reload/Fault
- `ctx.replay` / `ctx.chart` / `ctx.kernel` / `ctx.ui` / `ctx.storage` / `ctx.fs` / `ctx.crypto` / `ctx.tz`
- **جدید در نسخه ۳:**
  - `ctx.windows` (`window:create`) — پنجره‌های سیبلینگ (`toast`, `floating`, `anchored-panel`, `edge-overlay`, `modal`) با بستن خودکار روی غیرفعال شدن پلاگین
  - `ctx.hotkeys` (`hotkey:register`) — ثبت داینامیک میانبرها در روتر واحد
  - `ctx.workspace` (`storage:own` / `chart:snap`) — نوشتن مستقیم PNG واقعی و فایل در پوشه سیو فعال
  - `ctx.db` (`db:own`) — جدول ایندکس‌شده مستقل هر پلاگین
  - `ctx.trace.span(event, payload)` — ثبت رویداد همبسته در سیستم Event Trace
  - `ctx.net.fetch(...)` (`net:fetch`) — پیش‌فرض کاملاً خاموش و نیازمند allowlist دامنه‌ها
  - `ctx.fs.listDir(...)` (`fs:ask`) — فهرست کردن فایل‌های یک پوشه تأییدشده توسط کاربر (توکن مبهم، بدون دسترسی مستقیم به دیسک)
  - `ctx.tz.convert(...)` (`time:read`) — تبدیل زمان UTC به منطقه زمانی IANA یا `NY_CLOSE_EET`
  - `ctx.workers.runChunked(items, size, fn)` — برش‌دهی همکارانه **همگام (synchronous)** روی همان رشته QuickJS (ترد پس‌زمینه جداگانه نیست؛ کار هر دسته را کوچک نگه دارید تا در محدوده `maxExecMs` بماند)
  - `ctx.migrations.onUpgrade(targetVer, fn)` — مهاجرت امن داده‌های ذخیره‌شده

## فهرست راهنمای ریزمهندسی ۱۵ پلاگین رسمی

تمام ۱۵ پلاگین دارای مستندات دوزبانه در `docs/plugins/<id>.fa.md` و `docs/plugins/<id>.md` و همچنین فایل‌های `README.md`، `README.fa.md`، `LICENSE` (MIT) و ترجمه فارسی در `locales/fa.json` هستند. دو پلاگین جدید **`paper-trader`** (`trader@1`) و **`journal-addon-trader`** (`extends: quick-journal`) بر پایه پریزهای دوطرفه [`docs/SOCKETS.md`](./SOCKETS.md) ساخته شده‌اند.

</div>


---

## چندزبانه‌سازی پلاگین‌ها و بسته‌های زبان (`contributes.locales`)

هر پلاگین می‌تواند فایل ترجمه خودش را در مسیر `locales/<code>.json` قرار دهد (تمام ۱۵ پلاگین رسمی فایل `locales/fa.json` دارند). علاوه بر این، **هر پلاگین مستقل و بدون نیاز به جاوااسکریپت (`0` رم)** می‌تواند یک **زبان جدید (مثل پرتغالی `pt`) به کل برنامه اضافه کند**:

```json
{
  "id": "lang-pt",
  "name": "Portuguese Language Pack",
  "version": "1.0.0",
  "apiVersion": "2.1",
  "permissions": [],
  "contributes": {
    "locales": [
      {
        "code": "pt",
        "name": "Portuguese",
        "nativeName": "Português",
        "dir": "ltr",
        "file": "locales/pt.json"
      }
    ]
  }
}
```

در فایل `locales/pt.json`:
- بخش `"app"` متن‌های هسته و صفحه اصلی برنامه را ترجمه می‌کند.
- بخش `"meta"` و `"strings"` نام، توضیحات و متن‌های خود پلاگین را ترجمه می‌کند.
- بخش `"plugins"` به یک بسته زبان اجازه می‌دهد ترجمه پلاگین‌های دیگر (مثل `quick-journal`) را بدون تغییر کد آن‌ها ارائه دهد.
- در پلاگین‌های JS نیز `ctx.i18n.lang()`، `ctx.i18n.dir()`، `ctx.i18n.t(key, fallback?)` و رویداد `language.changed` در دسترس است.
- ویجت‌های `iframe` پیام `{ type: "cr:i18n", lang, dir, strings }` را هنگام لود و تغییر زبان به‌صورت خودکار دریافت می‌کنند.
