<div align="center">

# MT5TickDesk

**فارسی** · [English](./README.en.md)

نرم‌افزار رایگان، آفلاین و متن‌باز برای **بک‌تست و ریپلی تیک‌به‌تیک چارت داخل خود MetaTrader 5**  
جایگزین ساده، سریع و مدرن برای Soft4FX و MT5 Simulator — با پشتیبانی مستقیم از **فایل‌های استاندارد `.ctf` (همان دیتای Soft4FX)**

[![Version](https://img.shields.io/badge/release-v3.0.0-111827?style=flat-square)](https://github.com/gm0682020-hue/MT5TickDesk/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/gm0682020-hue/MT5TickDesk/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/gm0682020-hue/MT5TickDesk/actions)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20%7C%20Linux-2563eb?style=flat-square)](https://github.com/gm0682020-hue/MT5TickDesk/releases)
[![Plugins](https://img.shields.io/badge/official%20plugins-15%20MIT-16a34a?style=flat-square)](#۳-پلاگین‌های-رسمی-۱۵-پلاگین-رایگان-با-لایسنس-mit)
[![No Live Trading](https://img.shields.io/badge/OrderSend-0%20calls-0f766e?style=flat-square)](#امنیت-و-لایسنس)
[![Signed Updates](https://img.shields.io/badge/updates-Ed25519%20signed-7c3aed?style=flat-square)](#آپدیت-خودکار-داخل-برنامه)

<br />

<img src="./docs/assets/hero-flow.svg" alt="MT5TickDesk Animated Replay Flow" width="100%" />

<br />

![صفحه اصلی MT5TickDesk](./docs/screenshots/workspace-home.png)

</div>

---

<div dir="rtl" align="right">

## ۱. نصب و شروع (ساده و سریع)

### ویندوز ۱۰ و ۱۱

1. از [صفحه Releases](https://github.com/gm0682020-hue/MT5TickDesk/releases) فایل نصبی `MT5TickDesk_<version>_x64-setup.exe` را دانلود کنید.
2. فایل نصبی را اجرا کنید: محل نصب متاتریدر ۵ **به‌صورت خودکار تشخیص داده می‌شود**. اگر به هر دلیلی تشخیص داده نشد (مثل نسخه پرتابل)، با دکمه **Browse...** پوشه متاتریدر را انتخاب کنید.
3. پشت سر هم **Next** بزنید و در پایان **Finish** را کلیک کنید. حساب‌ها، اندیکاتورها و اکسپرت‌های قبلی شما دست‌نخورده می‌مانند.

### لینوکس (Wine / Bottles)

1. فایل `.deb` یا `AppImage` را از [صفحه Releases](https://github.com/gm0682020-hue/MT5TickDesk/releases) نصب یا اجرا کنید.
2. اسکریپت اتصال به متاتریدر را اجرا کنید:

</div>

```sh
/usr/share/cleanreplay/install-mt5.sh
```

<div dir="rtl" align="right">

---

## ۲. فعال‌سازی در متاتریدر ۵ و کار با برنامه

1. **متاتریدر ۵ را ببندید و دوباره باز کنید.**
2. از پنل **Navigator** وارد بخش **Expert Advisors** شوید.
3. اکسپرت **`MT5TickDesk`** را بکشید و روی یک چارت بیندازید تا فعال شود.
   - *(اختیاری)* اگر می‌خواهید برنامه همراه اکسپرت خودکار باز شود، در تب **Common** تیک **Allow DLL imports** را بزنید.
4. چند لحظه صبر کنید تا بالای صفحه سبز شود (**متاتریدر متصل است**).
5. روی **شروع بکتست جدید** بزنید، فایل دیتای **`.ctf`** (همان فایل‌های استاندارد **Soft4FX** / MT5 Simulator)، تاریخ شروع و تایم‌فریم را انتخاب کنید و **شروع** را بزنید.

</div>

<div align="center">

![نوار فوکوس MT5TickDesk روی متاتریدر ۵](./docs/screenshots/focus-bar.png)

| کنترل | کلید / عملکرد |
|:---:|:---|
| پخش / توقف | دکمه Play یا کلید `Space` |
| یک تیک جلو | `.` |
| یک کندل جلو | `Shift + .` |
| تنظیم سرعت | اسلایدر **زمان واقعی** یا **تعداد تیک در ثانیه** |
| ذخیره و بکاپ | دکمه **Save** (تا ۱۰ نسخه بکاپ چرخشی) |
| زبان برنامه | تغییر زنده بین **فارسی** و **English** از نوار بالا |

</div>

<div dir="rtl" align="right">

### آپدیت خودکار داخل برنامه

</div>

<div align="center">

<img src="./docs/assets/update-flow.svg" alt="MT5TickDesk Signed Ed25519 Update Pipeline" width="100%" />

</div>

<div dir="rtl" align="right">

- از بخش **تنظیمات ← پلاگین‌ها** با یک کلیک روی **بررسی آپدیت** هم نسخه جدید برنامه و هم آپدیت ۱۵ پلاگین رسمی بررسی و نصب می‌شوند.
- آپدیت برنامه و پلاگین‌های رسمی هر دو با امضای دیجیتال **`Ed25519`** تأیید می‌شوند.
- قبل از هر آپدیت یک بکاپ خودکار گرفته می‌شود؛ در صورت خطا می‌توانید **تلاش دوباره** یا **برگشت (`Rollback`)** بزنید.
- گزینه **آپدیت خودکار رسمی** به‌صورت پیش‌فرض روشن است و هر پلاگین دکمه **پین (`Pin`)** دارد. اگر نسخه اکسپرت قدیمی شود، برنامه نسخه جدید را کپی می‌کند و می‌گوید متاتریدر ۵ را ببندید و دوباره باز کنید.

---

## ۳. پلاگین‌های رسمی (۱۵ پلاگین رایگان با لایسنس MIT)

تمام قابلیت‌های اضافه از بخش **تنظیمات ← پلاگین‌ها** با یک کلیک روشن یا خاموش می‌شوند:

</div>

| آیکون | پلاگین | کار اصلی | راهنما |
|:---:|:---|:---|:---:|
| <img src="./official-plugins/multi-file-catalog/assets/icon.svg" width="24" height="24" alt="" /> | **Multi-File Catalog** | چند فایل `.ctf` مربوط به یک نماد را پیوسته به هم وصل می‌کند | [مشاهده](./docs/plugins/multi-file-catalog.fa.md) |
| <img src="./official-plugins/timezone-presets/assets/icon.svg" width="24" height="24" alt="" /> | **Timezone Presets** | ساعت چارت را روی منطقه زمانی دلخواه (`NY Close`، `UTC`، لندن و...) می‌گذارد | [مشاهده](./docs/plugins/timezone-presets.fa.md) |
| <img src="./official-plugins/hotkey-profiles/assets/icon.svg" width="24" height="24" alt="" /> | **Hotkey Profiles** | شخصی‌سازی کلیدهای میانبر پخش، توقف و کنترل سرعت | [مشاهده](./docs/plugins/hotkey-profiles.fa.md) |
| <img src="./official-plugins/jump-slots/assets/icon.svg" width="24" height="24" alt="" /> | **Jump Slots** | دکمه‌های پرش سریع یک‌کلیکه به ساعت‌های مشخص روز | [مشاهده](./docs/plugins/jump-slots.fa.md) |
| <img src="./official-plugins/target-markers/assets/icon.svg" width="24" height="24" alt="" /> | **Target Markers** | خط عمودی روی ساعت هدف می‌اندازد و چند دقیقه قبل بدون توقف مخفی‌اش می‌کند | [مشاهده](./docs/plugins/target-markers.fa.md) |
| <img src="./official-plugins/quick-journal/assets/icon.svg" width="24" height="24" alt="" /> | **Quick Journal** | ژورنال ساده و بدون آمار زنده با کیبورد (`1`/`2`، `Q/W/E/R`، `A/S/D`، `Enter`) | [مشاهده](./docs/plugins/quick-journal.fa.md) |
| <img src="./official-plugins/paper-trader/assets/icon.svg" width="24" height="24" alt="" /> | **Paper Trader** | ترید تمرینی با کشیدن خطوط SL/TP روی چارت (**فقط حساب دمو MetaQuotes**) | [مشاهده](./docs/plugins/paper-trader.fa.md) |
| <img src="./official-plugins/journal-addon-trader/assets/icon.svg" width="24" height="24" alt="" /> | **Journal Trader Link** | تریدهای تمرینی را به ژورنال وصل و خروجی دستی/تمرینی را جدا می‌کند | [مشاهده](./docs/plugins/journal-addon-trader.fa.md) |
| <img src="./official-plugins/export-center/assets/icon.svg" width="24" height="24" alt="" /> | **Export Center** | آمار و نمودار سرمایه را فقط هنگام خروجی (HTML / CSV / Markdown / JSON) می‌سازد | [مشاهده](./docs/plugins/export-center.fa.md) |
| <img src="./official-plugins/session-persistence/assets/icon.svg" width="24" height="24" alt="" /> | **Session Persistence** | ذخیره خودکار دوره‌ای سشن و نگهداری ۱۰ نسخه بکاپ قبلی | [مشاهده](./docs/plugins/session-persistence.fa.md) |
| <img src="./official-plugins/drawings-templates/assets/icon.svg" width="24" height="24" alt="" /> | **Drawings & Templates** | خطوط، باکس‌ها، فیبوناچی و تمپلیت چارت را ذخیره و بازیابی می‌کند | [مشاهده](./docs/plugins/drawings-templates.fa.md) |
| <img src="./official-plugins/news-calendar/assets/icon.svg" width="24" height="24" alt="" /> | **News Calendar** | تقویم اقتصادی آفلاین با مخفی‌سازی مقدار واقعی خبر تا لحظه انتشار | [مشاهده](./docs/plugins/news-calendar.fa.md) |
| <img src="./official-plugins/sessions-overlay/assets/icon.svg" width="24" height="24" alt="" /> | **Sessions Overlay** | نمایش سشن فعال بازار (آسیا، لندن، نیویورک) و شمارش معکوس | [مشاهده](./docs/plugins/sessions-overlay.fa.md) |
| <img src="./official-plugins/chart-snap/assets/icon.svg" width="24" height="24" alt="" /> | **Chart Snapshots** | ذخیره عکس PNG واقعی از چارت در پوشه همان سشن (کلید پیش‌فرض `CapsLock`) | [مشاهده](./docs/plugins/chart-snap.fa.md) |
| <img src="./official-plugins/theme-calm-dark/assets/icon.svg" width="24" height="24" alt="" /> | **Calm Dark Theme** | تم تیره مینیمال و سبک بدون مصرف حافظه اضافه | [مشاهده](./docs/plugins/theme-calm-dark.fa.md) |

<div dir="rtl" align="right">

---

## ۴. هسته پلاگین و SDK (لایسنس آزاد MIT)

اگر می‌خواهید پلاگین خودتان را برای **MT5TickDesk** بسازید، هسته پلاگین، SDK و قالب آماده کاملاً تحت لایسنس **MIT** ارائه شده‌اند:

</div>

| لایه | فایل / مسیر | قابلیت‌های کلیدی |
|:---|:---|:---|
| **هسته پلاگین (`Plugin Kernel`)** | [`crates/plugins/`](./crates/plugins/) | اجرای ایزوله `rquickjs` با سهمیه حافظه و تایم‌اوت، تزریق وابستگی (DI)، پاک‌سازی خودکار (`LIFO`) و **Reload زنده** |
| **پریزهای دوطرفه (`Sockets v4`)** | [`docs/SOCKETS.md`](./docs/SOCKETS.md) | ارتباط پلاگین ⇄ پلاگین، پلاگین ⇄ هسته و پلاگین ⇄ چارت MT5 (`set_scene`، هات‌کی، ترسیم و اسنپ‌شات) |
| **تایپ‌های SDK (`TypeScript`)** | [`mt5tickdesk-sdk.d.ts`](./mt5tickdesk-sdk.d.ts) | تکمیل خودکار کامل برای تمام APIها، هوک‌ها، زبان‌ها (`en`/`fa`/سفارشی) و پنجره‌های کمکی |
| **اسکیماهای اعتبارسنجی** | [`schema/`](./schema/) | بررسی JSON Schema برای `manifest.json` و بسته‌های `.mtdplug` |
| **پروژه نمونه آماده** | [`template-plugin/`](./template-plugin/) | شروع ساخت پلاگین جدید در چند دقیقه + راهنمای کامل در [PLUGINS_TECHNICAL_GUIDE.fa.md](./docs/PLUGINS_TECHNICAL_GUIDE.fa.md) |

<div align="center">

<details>
<summary><b>مشاهده تصاویر مدیریت پلاگین‌ها و Event Trace</b></summary>
<br />
<img src="./docs/screenshots/plugins-manager.png" alt="Plugin Manager" width="48%" />
<img src="./docs/screenshots/event-trace.png" alt="Event Trace" width="48%" />
</details>

</div>

<div dir="rtl" align="right">

---

## ۵. بخش فنی: ساخت فایل نصبی `.exe` از سورس‌کد و CI/CD

### پیش‌نیازها
- **Rust** (`rustup` + `cargo`) و **MSVC Build Tools** (C++)
- **Node.js 22+** و `npm`
- *(اختیاری، فقط برای تغییر `mt5/MQL5/`)* **MetaEditor64.exe** همراه متاتریدر ۵

### دستورات بیلد و تست

</div>

```powershell
git clone https://github.com/gm0682020-hue/MT5TickDesk.git
cd MT5TickDesk

npm --prefix ui ci
npm --prefix ui run lint
npm --prefix ui run build
node scripts/check-release-integrity.mjs
cargo test --workspace --locked

# ساخت فایل نصبی نهایی ویندوز (.exe) با CLI پین‌شده
.\ui\node_modules\.bin\tauri build --bundles nsis
```

<div dir="rtl" align="right">

خروجی نهایی نصاب در مسیر `target\release\bundle\nsis\MT5TickDesk_<version>_x64-setup.exe` ساخته می‌شود.  
برای کامپایل مجدد بریج متاتریدر (اختیاری):

</div>

```powershell
& "C:\Program Files\MetaTrader 5\MetaEditor64.exe" /compile:"mt5\MQL5\Experts\MT5TickDesk.mq5" /inc:"mt5\MQL5" /log:"mt5_ea.log"
& "C:\Program Files\MetaTrader 5\MetaEditor64.exe" /compile:"mt5\MQL5\Indicators\CleanReplay\CleanReplayHelper.mq5" /inc:"mt5\MQL5" /log:"mt5_helper.log"
Copy-Item "mt5\MQL5\Experts\MT5TickDesk.ex5" "src-tauri\resources\mt5\MT5TickDesk.ex5" -Force
Copy-Item "mt5\MQL5\Indicators\CleanReplay\CleanReplayHelper.ex5" "src-tauri\resources\mt5\CleanReplayHelper.ex5" -Force
```

<div dir="rtl" align="right">

### اتوماسیون CI/CD (نسخه ۳.۰.۰)
- **`ci.yml`:** تست دوسیستمی ویندوز + لینوکس (`npm lint/build`، `cargo test --workspace --locked`، اسکن `OrderSend = 0`، و اعتبارسنجی یکپارچگی تمام ۱۵ پلاگین).
- **`release.yml`:** پایپ‌لاین بدون تداخل سه‌مرحله‌ای (`validate` → `build` بدون دسترسی به کلید خصوصی → `publish` ایزوله با امضای `Ed25519` روی `.exe`، `.AppImage`، هر ۱۵ `.mtdplug` و `registry.json` + تولید یکپارچه `latest.json` و `SHA256SUMS.txt` + انتشار خودکار فقط پس از سبز شدن همه جاب‌ها).
- **`scripts/check-release-integrity.mjs` و `scripts/release-artifacts.mjs`:** هم‌گام‌سازی خودکار نسخه Workspace (`3.0.0`)، هش `build-manifest.json` و بسته‌بندی قطعی ZIP.
- **`dependabot.yml`:** بررسی ماهانه و گروه‌بندی‌شده آپدیت‌های امن بدون سیل PRهای ناسازگار.

---

## امنیت و لایسنس

- **هسته اصلی، پل MT5، رابط کاربری و نصاب:** [PolyForm Noncommercial 1.0.0](./LICENSE) ([NOTICE](./NOTICE) · متن خام: [PolyForm-Noncommercial-1.0.0.txt](./docs/licenses/PolyForm-Noncommercial-1.0.0.txt)). تنها لینک رسمی: `https://github.com/gm0682020-hue/MT5TickDesk`.
- **هسته پلاگین، SDK و ۱۵ پلاگین رسمی:** [MIT License](./crates/plugins/LICENSE).
- **مستندات تکمیلی:** [معماری](./docs/ARCHITECTURE.fa.md) · [بسته‌بندی `.mtdplug`](./docs/PLUGIN_PACKAGING_AND_UPDATES.fa.md) · [Event Trace](./docs/EVENT_TRACE_AND_DIAGNOSTICS.fa.md) · [CHANGELOG](./CHANGELOG.md) · [SECURITY](./SECURITY.md)

---

## آمار پروژه

<sub>اندازه‌گیری زنده از `git ls-files` بدون `lockfile` و فایل‌های باینری (`307` فایل، `65,808` خط).</sub>

</div>

| بخش (زبان اصلی) | توضیح | فایل | خط | سهم |
|:---|:---|---:|---:|---:|
| پوسته دسکتاپ (`Rust`) | `src-tauri/` — میزبان Tauri، آپدیتر `Ed25519` و Event Trace | `24` | `18,874` | `28.7%` |
| هسته پلاگین (`Rust`) | `crates/plugins/` — سندباکس `rquickjs` و DI | `13` | `9,824` | `14.9%` |
| ۱۵ پلاگین رسمی (`JS / SVG`) | `official-plugins/` — ژورنال، تریدر، اخبار و... | `125` | `9,669` | `14.7%` |
| رابط کاربری (`TS / React`) | `ui/` — ویزارد، Focus Bar و مدیریت پلاگین | `27` | `8,660` | `13.2%` |
| هسته ریپلی (`Rust`) | `crates/core/` — خواننده `.ctf` و محافظ `5310` | `8` | `5,656` | `8.6%` |
| بریج MT5 (`MQL5`) | `mt5/` — اکسپرت `OrderSend = 0`، هلپر و اوراکل | `5` | `4,599` | `7.0%` |
| مستندات (`Markdown`) | `docs/` و ریشه (فارسی و انگلیسی) | `73` | `3,846` | `5.8%` |
| پروتکل IPC (`Rust`) | `crates/bridge/` — کدک `60B` و صف اتمیک | `5` | `2,476` | `3.8%` |
| SDK و CI/CD (`MJS / YAML / SH`) | `schema/`، `template-plugin/` و ورک‌فلوها | `27` | `2,204` | `3.3%` |
| **جمع کل** | **سورس + مستندات + CI/CD** | **`307`** | **`65,808`** | **`100%`** |

| لایسنس ([NOTICE](./NOTICE)) | محدوده | فایل | خط | سهم |
|:---|:---|---:|---:|---:|
| **`PolyForm NC 1.0`** | هسته، پروتکل، پوسته، UI و `mt5/` | `69` | `40,265` | `61.2%` |
| **`MIT` و مستندات / SDK** | هسته پلاگین، ۱۵ پلاگین، SDK و مستندات | `238` | `25,543` | `38.8%` |
| **جمع کل** | — | **`307`** | **`65,808`** | **`100%`** |
