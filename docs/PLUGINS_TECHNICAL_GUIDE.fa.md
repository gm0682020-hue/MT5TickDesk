<div dir="rtl">

# راهنمای فنی توسعه پلاگین — MT5TickDesk Plugin Kernel v3 (`MIT`)

[English](./PLUGINS_TECHNICAL_GUIDE.md) · **فارسی**

تمامی بخش‌های هسته پلاگین (`crates/plugins/`)، تعاریف تایپ‌اسکریپت (`mt5tickdesk-sdk.d.ts`)، قالب `template-plugin/` و هر **۱۳ پلاگین رسمی** تحت لایسنس آزاد **MIT** منتشر می‌شوند.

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
  - `ctx.workers.runChunked(items, size, fn)` — پردازش تکه‌تکه بدون بلاک کردن پخش تیک
  - `ctx.migrations.onUpgrade(targetVer, fn)` — مهاجرت امن داده‌های ذخیره‌شده

## فهرست راهنمای ریزمهندسی ۱۳ پلاگین رسمی

تمام ۱۳ پلاگین دارای مستندات دوزبانه در `docs/plugins/<id>.fa.md` و `docs/plugins/<id>.md` و همچنین فایل‌های `README.md`، `README.fa.md`، `LICENSE` (MIT)، `assets/icon.svg` و `mt5tickdesk-plugin.json` هستند.

</div>
