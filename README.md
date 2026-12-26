<div dir="rtl">

# MT5TickDesk

**فارسی** · [English](./README.en.md)

[![CI](https://github.com/gm0682020-hue/MT5TickDesk/actions/workflows/ci.yml/badge.svg)](https://github.com/gm0682020-hue/MT5TickDesk/actions/workflows/ci.yml)
[![Latest Release](https://img.shields.io/github/v/release/gm0682020-hue/MT5TickDesk)](https://github.com/gm0682020-hue/MT5TickDesk/releases)
[![Core License](https://img.shields.io/badge/Core-PolyForm%20NC%201.0-111827.svg)](./LICENSE)
[![Plugins License](https://img.shields.io/badge/Plugins%20%26%20SDK-MIT-059669.svg)](./crates/plugins/LICENSE)

ابزار آفلاین برای بازپخش کندل‌به‌کندل و تیک‌به‌تیک چارت و بک‌تست دستی در **MetaTrader 5**. این برنامه فایل‌های تاریخی `.ctf` را می‌خواند و آن‌ها را روی چارت‌های بومی **Custom Symbol** متاتریدر ۵ (`RPL_<SYMBOL>`) پخش می‌کند؛ بنابراین اندیکاتورها، تمپلیت‌ها و خطوط خودتان دقیقاً داخل فضای خود متاتریدر باقی می‌مانند.

- **مناسب برای چه کسانی:** معامله‌گرانی که می‌خواهند روی دیتای تیک تاریخی واقعی داخل متاتریدر ۵ تمرین کنند، بدون نیاز به سرور ابری، اکانت آنلاین یا ارسال سفارش واقعی.
- **بدون هیچ دستور معاملاتی (`OrderSend = 0`):** اکسپرت `MT5TickDesk.ex5` و اندیکاتور `CleanReplayHelper.ex5` هیچ دستور `OrderSend`، `PositionOpen`، `CTrade` یا کد خواندن رمز حساب ندارند.
- **هشدار مهم حساب دمو برای ترید شبیه‌سازی‌شده:** اگر پلاگین اختیاری `paper-trader` را فعال می‌کنید، حتماً متاتریدر ۵ را روی یک **حساب دمو در بروکر MetaQuotes** باز کنید و هرگز روی حساب واقعی اجرا نکنید. در صورت تشخیص حساب واقعی (`ACCOUNT_TRADE_MODE_REAL`)، ثبت سفارش شبیه‌سازی‌شده به‌صورت خودکار قفل می‌شود.

![صفحه اصلی MT5TickDesk](./docs/screenshots/workspace-home.png)
![نوار فوکوس MT5TickDesk روی متاتریدر ۵](./docs/screenshots/focus-bar.png)

<sub>تصاویر بالا از رابط دسکتاپ نسخه `v2.1` گرفته شده‌اند.</sub>

## قابلیت‌های کلیدی

- **هسته ریپلی دقیق و بدون افت تیک:** خواندن باینری `.ctf` با فریم‌بندی `60` بایتی `MqlTick` و `CRTB` (CRC-32)، پرش سریع روی فایل‌های چندساله بدون هنگ کردن، همگام‌سازی خودکار `M1` و محافظ اجباری ساعت (`error 5310`).
- **معماری پریزهای دوطرفه (`Kernel v4`):** ارتباط استاندارد میان **پلاگین ⇄ پلاگین**، **پلاگین ⇄ هسته** و **پلاگین ⇄ MT5** (صحنه ARGB تک‌سطحی `OBJ_BITMAP_LABEL`، رویدادهای ویوپورت/ماوس/درگ، مشخصات نماد و حالت حساب) — جزئیات در [docs/SOCKETS.md](./docs/SOCKETS.md).
- **۱۵ پلاگین رسمی مستقل با لایسنس MIT:** هر قابلیت خارج از ریپلی پایه به‌صورت پلاگین ایزوله داخل `rquickjs` اجرا می‌شود و با بستن یا آپدیت، منابع و اشیاء چارت آن به‌صورت خودکار پاک‌سازی می‌شوند.
- **ژورنال نابینا با صفحه‌کلید (`Blind Quick-Journal`):** ثبت سریع بدون نمایش آمار زنده (`1=Sell`، `2=Buy`، `Q/W/E/R+` ستاپ‌ها، `A=TP`، `S=SL`، `D=BE`، `Enter=Save`) با تاریخ خودِ ریپلی، به‌علاوه افزونهٔ `journal-addon-trader` برای تفکیک خروجی دستی / شبیه‌سازی‌شده / اصلی.
- **مدیریت جلسه واقعی (`MT5TickDesk_Workspace`):** با شروع هر جلسه جدید یک پوشه اختصاصی ساخته می‌شود؛ اسنپ‌شات‌های PNG در همان پوشه ذخیره می‌شوند، **۱۰ نسخه بکاپ چرخشی** با `SHA-256` نگه داشته می‌شود و هنگام حذف جلسه، درباره حذف یا بایگانی اسنپ‌شات‌ها از شما پرسیده می‌شود.
- **ثبت رویدادهای ۳۰ روزه (`Event Trace`):** ثبت همبسته رخدادها با فشرده‌سازی خودکار `.jsonl.gz` (نگهداری ۳۰ روزه)، گزارش‌گیر `panic` برای خطاهای غیرمنتظره و خروجی زیپ عیب‌یابی (با پنهان‌سازی خودکار توکن‌ها و مسیر کاربر).
- **دوزبانه آفلاین:** پشتیبانی کامل از **فارسی (RTL)** و **انگلیسی (LTR)** به همراه فونت **وزیرمتن (`Vazirmatn`)** باندل‌شده در برنامه و قابلیت افزودن زبان جدید توسط پلاگین‌های بسته زبان (`contributes.locales`).

## ۱۵ پلاگین رسمی (`MIT`)

تمام پلاگین‌های زیر مستقل هستند، از طریق صفحه **Plugins** در برنامه قابل فعال/غیرفعال‌سازی یا نصب هستند و مستندات فارسی جداگانه دارند:

| پلاگین | نسخه | سرویس / افزونه | توضیح کوتاه |
|---|---|---|---|
| [`multi-file-catalog`](./docs/plugins/multi-file-catalog.fa.md) | `2.1.0` | `data.provider@1` | اسکن و اتصال چند فایل `.ctf` بدون هم‌پوشانی و نمایش گپ‌های دیتا |
| [`timezone-presets`](./docs/plugins/timezone-presets.fa.md) | `2.1.0` | `time.projector@1` | تغییر منطقه زمانی چارت (`NY Close`، `UTC`، `New York`، `London`، `Tokyo` و سفارشی) |
| [`hotkey-profiles`](./docs/plugins/hotkey-profiles.fa.md) | `2.1.0` | — | پروفایل کلیدهای میانبر قابل تنظیم و هماهنگ با چارت MT5 (شامل `CapsLock` محدود به فوکوس) |
| [`jump-slots`](./docs/plugins/jump-slots.fa.md) | `2.1.0` | — | پرش یک‌کلیکه به ساعت‌های مشخص روز (یا روز معاملاتی بعد) |
| [`target-markers`](./docs/plugins/target-markers.fa.md) | `2.1.0` | — | خط عمودی هدف و مخفی‌سازی خودکار چند دقیقه پیش از رسیدن قیمت بدون مکث ریپلی |
| [`quick-journal`](./docs/plugins/quick-journal.fa.md) | `2.1.0` | `journal@1` | ژورنال سریع نابینا با FSM صفحه‌کلید و ثبت تاریخ ریپلی |
| [`paper-trader`](./docs/plugins/paper-trader.fa.md) | `1.0.0` | `trader@1` | ترید شبیه‌سازی‌شده (**فقط دمو MetaQuotes**، `OrderSend = 0`) با نوار `canvas` یا `webview`، اسپرد/کمیسیون و درگ SL/TP |
| [`journal-addon-trader`](./docs/plugins/journal-addon-trader.fa.md) | `1.0.0` | `extends: quick-journal` | اتصال تریدهای شبیه‌سازی‌شده به ژورنال با برچسب `origin` و خروجی سه‌مسیره |
| [`export-center`](./docs/plugins/export-center.fa.md) | `2.1.0` | — | محاسبه آمار فقط هنگام خروجی گرفتن (`HTML`، `CSV`، `Markdown`، `JSON`) |
| [`session-persistence`](./docs/plugins/session-persistence.fa.md) | `2.1.0` | `session.manager@1` | ذخیره/بارگذاری اتمیک، ذخیره خودکار و ۱۰ نسخه بکاپ چرخشی با `SHA-256` |
| [`drawings-templates`](./docs/plugins/drawings-templates.fa.md) | `2.1.0` | — | ذخیره و بازیابی ترسیم‌های کاربر و تمپلیت‌های `.tpl` (با پاک‌سازی امنیتی در Rust) |
| [`news-calendar`](./docs/plugins/news-calendar.fa.md) | `2.1.0` | — | تقویم اقتصادی آفلاین (۱۲ فرمت + مخفی‌سازی مقدار `actual` تا زمان انتشار خبر) |
| [`sessions-overlay`](./docs/plugins/sessions-overlay.fa.md) | `2.1.0` | — | نمایش سشن‌های آسیا، لندن و نیویورک و خطوط مرزی روی چارت |
| [`chart-snap`](./docs/plugins/chart-snap.fa.md) | `2.1.0` | `snap@1` | اسنپ‌شات PNG واقعی با `ReplayMoment`، کالیبراسیون ویوپورت و Blind Vault |
| [`theme-calm-dark`](./docs/plugins/theme-calm-dark.fa.md) | `2.1.0` | — | تم تیره مینیمال فقط با CSS (`0` رم جاوااسکریپت) |

## راهنمای نصب قدم‌به‌قدم (برای تازه‌کارها)

### ویندوز ۱۰ و ۱۱

1. **دانلود فایل نصب:** از [صفحه رسمی Releases در گیتهاب](https://github.com/gm0682020-hue/MT5TickDesk/releases)، فایل `MT5TickDesk_<version>_x64-setup.exe` و `SHA256SUMS.txt` را دانلود کنید.
2. *(پیشنهادی)* **بررسی سلامت فایل:** در PowerShell دستور زیر را اجرا و هش را با `SHA256SUMS.txt` مقایسه کنید:
   ```powershell
   Get-FileHash .\MT5TickDesk_*_x64-setup.exe -Algorithm SHA256
   ```
3. **اجرای نصاب:**
   - در صفحه **MetaTrader 5 Bridge Setup**، تیک نصب خودکار را روشن بگذارید (اگر متاتریدر شما پرتابل است و در لیست نبود، با **Browse...** پوشه آن را انتخاب کنید).
   - در صفحه **Official Plugins Pack**، پلاگین‌های دلخواه خود (از جمله ۱۵ پلاگین رسمی) را انتخاب کنید؛ بعداً داخل برنامه هم می‌توانید هر کدام را خاموش یا روشن کنید.
   - **Next** و سپس **Finish** را بزنید. حساب‌ها، اندیکاتورها و اکسپرت‌های قبلی شما هیچ تغییری نمی‌کنند.
4. **قرار دادن اکسپرت روی چارت متاتریدر ۵:**
   - متاتریدر ۵ را باز کنید.
   - پنل **Navigator** (`Ctrl+N`) را باز کنید، روی **Expert Advisors** راست‌کلیک کنید و **Refresh** را بزنید.
   - یک چارت خالی (مثلاً `EURUSD` تایم‌فریم `H1`) باز کنید و **MT5TickDesk** را روی آن بیندازید.
   - برای اجرای خودکار برنامه هنگام انداختن اکسپرت، در تب **Common** گزینه **Allow DLL imports** را تیک بزنید و **OK** را بزنید. *(اجرای خودکار فقط از مسیر ثابت `%LOCALAPPDATA%\MT5TickDesk\cleanreplay.exe` استفاده می‌کند و هیچ فایل مسیر دلخواهی را نمی‌خواند؛ در صورت خاموش بودن این گزینه هم می‌توانید برنامه را از منوی استارت باز کنید.)*
5. **شروع بکتست:**
   - صبر کنید نشانگر بالای پنجره **MT5TickDesk** سبز شود (**متاتریدر متصل است**).
   - روی **شروع جلسه جدید** بزنید، فایل `.ctf` را انتخاب کنید، تاریخ شروع، تایم‌فریم و منطقه زمانی را مشخص کنید و **شروع بکتست** را بزنید.

> **نکته:** برای تغییر زبان بین فارسی (راست‌به‌چپ) و انگلیسی (چپ‌به‌راست)، دکمه **`فارسی` / `EN`** را در گوشه بالا یا داخل **تنظیمات** بزنید.

### لینوکس (Wine / Bottles)

1. بسته `.deb` را از Releases نصب کنید (یا AppImage را اجرا کنید).
2. برای کپی شدن `MT5TickDesk.ex5` و `CleanReplayHelper.ex5` داخل متاتریدر Wine یا Bottles:
   ```sh
   /usr/share/cleanreplay/install-mt5.sh --dry-run
   /usr/share/cleanreplay/install-mt5.sh
   ```
   برای مسیر سفارشی، `--terminal-dir <path-to-MetaQuotes/Terminal/<32-hex-id>>` را اضافه کنید.
3. سپس مراحل ۴ و ۵ بالا را انجام دهید.

## بیلد و تست از سورس (برای توسعه‌دهندگان)

```powershell
# رابط کاربری
npm --prefix ui ci
npm --prefix ui run lint
npm --prefix ui run build

# تست‌های Rust (core, bridge, plugins, tauri)
cargo test --workspace
```

## وضعیت فعلی و محدودیت‌های شناخته‌شده

- **فرمت دیتا:** فعلاً فقط فایل‌های تاریخی `.ctf` خوانده می‌شوند (مبدل CSV به `.ctf` در نقشه راه است).
- **نمادهای ۲۴/۷ و ساعت رسمی (DST):** فایل‌های ۲۴/۷ (مثل کریپتو) توسط ویزارد شناسایی می‌شوند و به‌صورت پیش‌فرض روی `UTC` ثابت می‌مانند تا کندل‌ها فشرده نشوند.
- **ترید شبیه‌سازی‌شده (`paper-trader`):** اکسپرت اصلی هیچ `OrderSend` واقعی ندارد. ترید مجازی به‌صورت محلی در پلاگین `paper-trader` انجام می‌شود و فقط برای استفاده روی **حساب دمو MetaQuotes** طراحی شده است (روی حساب واقعی به‌طور خودکار قفل می‌شود).
- **امضای ناشر برای پلاگین‌های راه دور:** نصب از اینترنت هش ۶۴ کاراکتری `SHA-256` را اجباری می‌کند و دسترسی‌های جدید را با تأیید صریح کاربر بررسی می‌کند؛ اما امضای دیجیتال `Ed25519` برای تأیید هویت ناشر هنوز اضافه نشده است.
- **محیط تست:** این بیلد به‌صورت زنده روی ویندوز ۱۱ تست شده و CI لینوکس روی Ubuntu 22.04 سبز است؛ اسکریپت `install-mt5.sh` با `sh -n` و `--dry-run` راستی‌آزمایی شده است (آزمون تعاملی کامل روی Wine هنوز گزارش نشده).
- **انتشار بعدی:** تگ رسمی قبلی (`v2.1.0`) شامل نسخه قدیمی‌تر با ۱۳ پلاگین بود؛ تغییرات فعلی `v2.1.1` (۱۵ پلاگین، Kernel v4 و اصلاحات EGM) روی شاخه `main` قرار دارد و CI آن سبز است.

## لایسنس

- **هسته اصلی، پل متاتریدر، رابط کاربری و نصاب:** [PolyForm Noncommercial 1.0.0](./LICENSE) به همراه متمم منع استفاده تجاری، تبلیغاتی و بازتوزیع ([NOTICE](./NOTICE) · متن خام: [PolyForm-Noncommercial-1.0.0.txt](./docs/licenses/PolyForm-Noncommercial-1.0.0.txt)). استفاده شخصی و غیرتجاری با ذکر منبع آزاد است؛ هیچ بروکر، پراپ‌فرم، شرکت یا اینفلوئنسری مجاز به تبلیغ، باندل یا آپلود مجدد نیست و تنها راه مجاز معرفی، لینک مستقیم به `https://github.com/gm0682020-hue/MT5TickDesk` است.
- **هسته پلاگین، SDK، اسکیماها و هر ۱۵ پلاگین رسمی:** [لایسنس MIT](./crates/plugins/LICENSE).

## مستندات تکمیلی

- [معماری سیستم](./docs/ARCHITECTURE.fa.md) · [معماری پریزهای دوطرفه (`SOCKETS`)](./docs/SOCKETS.md) · [راهنمای شروع سریع](./docs/QUICKSTART_FA.md)
- [راهنمای فنی پلاگین‌ها](./docs/PLUGINS_TECHNICAL_GUIDE.fa.md) · [بسته‌بندی و آپدیت `.mtdplug`](./docs/PLUGIN_PACKAGING_AND_UPDATES.fa.md)
- [ژورنال FSM و داک](./docs/JOURNAL_FSM_AND_DOCK.fa.md) · [Event Trace و عیب‌یابی](./docs/EVENT_TRACE_AND_DIAGNOSTICS.fa.md)
- [تغییرات نسخه (`CHANGELOG`)](./CHANGELOG.md) · [مشارکت (`CONTRIBUTING`)](./CONTRIBUTING.md) · [سیاست امنیتی (`SECURITY`)](./SECURITY.md) · [محدوده لایسنس‌ها (`NOTICE`)](./NOTICE)

</div>
