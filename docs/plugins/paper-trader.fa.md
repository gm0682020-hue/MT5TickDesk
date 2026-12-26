<div dir="rtl">

# `paper-trader` — تریدر تمرینی شبیه‌سازی‌شده (`trader@1`)

- **لایسنس:** MIT (`official-plugins/paper-trader/LICENSE`)
- **نسخه:** `1.0.0` · **API:** `2.1` (پریزهای `Kernel v4`)
- **سرویس ارائه‌شده:** `trader@1` · **وابستگی اختیاری:** `snap@1?`
- **دسترسی‌ها:** `data:read`, `time:read`, `trade:sim`, `chart:draw`, `scene:render`, `chart:telemetry`, `symbol:spec`, `account:read`, `storage:own`, `ui:slots`, `hotkey:register`, `service:provide`

> **هشدار ایمنی حساب دمو:** برای استفاده از این پلاگین، حتماً متاتریدر ۵ را روی یک **حساب دمو در بروکر MetaQuotes** باز کنید. اکسپرت `MT5TickDesk.mq5` هیچ دستور `OrderSend` واقعی ندارد (`OrderSend = 0`) و اگر `accountInfo()` موجود نباشد یا حالت حساب برابر `demo` نباشد، ثبت سفارش به‌صورت خودکار قفل می‌شود.

## معماری و امکانات
- **دو حالت نوار ترید:** قابل انتخاب بین **بوم ARGB داخل چارت MT5 (`canvas`)** و **دکمه‌های فشرده داخل FocusBar (`webview`)**.
- **قیمت‌گذاری و کمیسیون:** استفاده از Bid/Ask واقعی (ایمن روی تیک‌های با اسپرد صفر) یا اسپرد ثابت دلخواه + کمیسیون هر لات.
- **تعامل مستقیم روی چارت:** رسم فلش‌های ورود/خروج و خطوط قابل درگ SL/TP از طریق `chart.objectDragged` / `chart.objectDeleted`.
- **ایمنی در بازگشت زمان (`Rewind`):** بررسی برخورد SL/TP در هر `tick.batch`، پاک‌سازی پوزیشن‌های بعد از مقصد `rewind` در `after.seek` و پشتیبانی از `session.collect` / `session.restore`.

سورس و راهنمای کوتاه: [`official-plugins/paper-trader/`](../../official-plugins/paper-trader/README.fa.md)

</div>
