<div dir="rtl" align="right">

# MT5TickDesk

**فارسی** · [English](./README.en.md)

نرم‌افزار رایگان، آفلاین و متن‌باز برای **بک‌تست و ریپلی تیک‌به‌تیک چارت داخل خود MetaTrader 5** (جایگزین ساده و مدرن Soft4FX و MT5 Simulator).

- **دیتای مورد نیاز:** از **همان فایل‌های استاندارد `.ctf` نرم‌افزار Soft4FX** (و MT5 Simulator) پشتیبانی می‌کند؛ اگر این فایل‌ها را دارید، مستقیماً قابل استفاده‌اند.
- **بدون معامله واقعی:** اکسپرت اصلی هیچ سفارش واقعی (`OrderSend`) روی حساب بروکر باز نمی‌کند.
- **حالت دمو برای ترید تمرینی:** اگر پلاگین ترید مجازی (`paper-trader`) را روشن می‌کنید، فقط روی **حساب دمو MetaQuotes** استفاده کنید.

![صفحه اصلی MT5TickDesk](./docs/screenshots/workspace-home.png)

---

## ۱. نصب (فقط چند کلیک)

### ویندوز ۱۰ و ۱۱

1. از [صفحه Releases](https://github.com/gm0682020-hue/MT5TickDesk/releases) فایل نصبی `MT5TickDesk_<version>_x64-setup.exe` را دانلود کنید.
2. آن را اجرا کنید:
   - نرم‌افزار در زمان نصب، محل نصب متاتریدر ۵ شما را **به‌صورت خودکار تشخیص می‌دهد**. اگر تشخیص نداد (مثلاً نسخه پرتابل)، با دکمه **Browse...** خودتان پوشه متاتریدر را به آن بدهید.
   - بعد از آن فقط پشت سر هم **Next** بزنید و در پایان **Finish** را کلیک کنید.
   - حساب‌ها، اندیکاتورها و اکسپرت‌های قبلی شما هیچ تغییری نمی‌کنند.

### لینوکس (Wine / Bottles)

1. فایل `.deb` یا `AppImage` را از [صفحه Releases](https://github.com/gm0682020-hue/MT5TickDesk/releases) نصب یا اجرا کنید.
2. اسکریپت اتصال به متاتریدر را اجرا کنید:
   ```sh
   /usr/share/cleanreplay/install-mt5.sh
   ```

---

## ۲. فعال‌سازی در متاتریدر ۵ و شروع بک‌تست

1. **متاتریدر ۵ را ببندید و دوباره باز کنید.**
2. از پنل **Navigator** وارد بخش **Expert Advisors** شوید.
3. اکسپرت **`MT5TickDesk`** را بکشید و روی یک چارت بیندازید تا فعال شود.
   - *(اختیاری)* اگر می‌خواهید برنامه دسکتاپ همراه اکسپرت خودکار باز شود، در تب **Common** تیک **Allow DLL imports** را بزنید.
4. چند لحظه صبر کنید تا بالای صفحه برنامه سبز شود (**متاتریدر متصل است**).
5. برای شروع بک‌تست، روی **شروع بکتست جدید** بزنید، فایل دیتای **`.ctf`** (همان فایل Soft4FX)، تاریخ شروع و تایم‌فریم را انتخاب کنید و دکمه **شروع** را بزنید.
6. برای ادامه تمرین قبلی، از صفحه اصلی **ادامه‌ی بکتست قبلی** را انتخاب کنید.

![نوار فوکوس MT5TickDesk روی متاتریدر ۵](./docs/screenshots/focus-bar.png)

### کنترل‌های ساده موقع بک‌تست
- **پخش / توقف:** دکمه Play یا کلید `Space`
- **جلو رفتن دستی:** `.` برای یک تیک جلو، `Shift+.` برای یک کندل جلو
- **تنظیم سرعت:** با اسلایدر می‌توانید بر اساس **زمان واقعی** یا **تعداد تیک در ثانیه** تنظیم کنید
- **ذخیره و بکاپ:** با دکمه **Save** همه چیز (ساعت چارت، ترسیم‌ها، ژورنال و تنظیمات) ذخیره می‌شود و تا ۱۰ نسخه قبلی نگه داشته می‌شود
- **تغییر زبان:** دکمه **`فارسی` / `EN`** بالای صفحه

---

## ۳. آپدیت خودکار داخل برنامه (اپ + پلاگین‌های رسمی)

- از بخش **تنظیمات ← پلاگین‌ها** می‌توانید با یک کلیک روی **بررسی آپدیت** هم نسخه جدید برنامه و هم آپدیت پلاگین‌های رسمی را ببینید و نصب کنید.
- **به‌روزرسانی امن و با امضای دیجیتال:** آپدیت برنامه و ۱۵ پلاگین رسمی هر دو با امضای دیجیتال **`Ed25519`** بررسی می‌شوند.
- **بکاپ و برگشت به نسخه قبلی:** قبل از هر آپدیت، یک بکاپ خودکار از تنظیمات و پلاگین‌های فعلی گرفته می‌شود؛ اگر آپدیتی شکست بخورد می‌توانید **تلاش دوباره** یا **برگشت (`Rollback`)** بزنید.
- **همگام‌سازی خودکار پلاگین‌ها و اکسپرت:** گزینه **آپدیت خودکار رسمی** به‌صورت پیش‌فرض روشن است (و می‌توانید هر پلاگین را **پین `Pin`** کنید تا آپدیت نشود). اگر نسخه اکسپرت متاتریدر قدیمی شود، برنامه نسخه جدید را کپی می‌کند و می‌گوید متاتریدر ۵ را ببندید و دوباره باز کنید.

---

## ۴. پلاگین‌های رسمی (همه رایگان با لایسنس MIT)

تمام این قابلیت‌ها از داخل **تنظیمات ← پلاگین‌ها** قابل روشن یا خاموش کردن هستند:

1. **Multi-File Catalog** — چند فایل `.ctf` مربوط به یک نماد را به هم وصل می‌کند تا پیوسته بک‌تست بگیرید.
2. **Timezone Presets** — ساعت چارت را روی منطقه زمانی دلخواهتان (مثل `NY Close`، `UTC`، لندن، نیویورک یا توکیو) می‌گذارد.
3. **Hotkey Profiles** — کلیدهای میانبر دلخواه برای پخش، توقف و کنترل سرعت تنظیم می‌کند.
4. **Jump Slots** — دکمه‌های پرش سریع به ساعت‌های مشخص روز می‌سازد.
5. **Target Markers** — روی یک ساعت مشخص خط عمودی می‌اندازد و چند دقیقه قبل از رسیدن، خودکار مخفی‌اش می‌کند.
6. **Quick Journal** — ژورنال ساده و بدون آمار زنده حین بک‌تست (فقط با کیبورد: `1`/`2` خرید یا فروش، `Q/W/E/R` ستاپ، `A/S/D` نتیجه، `Enter` ثبت).
7. **Paper Trader** — ترید تمرینی شبیه‌سازی‌شده با امکان کشیدن خطوط SL و TP روی چارت (فقط روی **حساب دمو MetaQuotes**).
8. **Journal Trader Link** — تریدهای تمرینی `Paper Trader` را به ژورنال وصل می‌کند و موقع خروجی، دستی‌ها و تمرینی‌ها را جدا نشان می‌دهد.
9. **Export Center** — آمار و نمودار سرمایه را **فقط موقع خروجی گرفتن** (HTML، CSV، Markdown یا JSON) می‌سازد.
10. **Session Persistence** — ذخیره خودکار دوره‌ای و نگهداری ۱۰ نسخه بکاپ قبلی.
11. **Drawings & Templates** — خطوط، باکس‌ها، فیبوناچی و تمپلیت چارت را ذخیره و برمی‌گرداند.
12. **News Calendar** — تقویم اقتصادی آفلاین که نتیجه واقعی خبر را تا لحظه انتشار مخفی نگه می‌دارد.
13. **Sessions Overlay** — نام و شمارش معکوس سشن بازار (آسیا، لندن، نیویورک) را نشان می‌دهد.
14. **Chart Snapshots** — عکس PNG از چارت در پوشه همان سشن ذخیره می‌کند (میانبر پیش‌فرض `CapsLock`).
15. **Calm Dark Theme** — تم تیره ساده و سبک برای کاهش خستگی چشم.

---

## بخش فنی و توسعه‌دهندگان

### ساخت فایل نصبی `.exe` از سورس‌کد

#### پیش‌نیازها
- **Rust** (`rustup` + `cargo`) و **MSVC Build Tools** (Visual Studio Build Tools با C++)
- **Node.js 22+** و `npm`
- **Tauri CLI**: `npx @tauri-apps/cli` (یا `cargo install tauri-cli`)
- *(اختیاری، فقط اگر کدهای `mt5/MQL5/` را تغییر می‌دهید)* **MetaEditor64.exe** که همراه متاتریدر ۵ نصب می‌شود.

#### مراحل بیلد و تست
```powershell
git clone https://github.com/gm0682020-hue/MT5TickDesk.git
cd MT5TickDesk

npm --prefix ui ci
npm --prefix ui run lint
npm --prefix ui run build
cargo test --workspace
```

*(اختیاری)* کامپایل مجدد فایل‌های MQL5 و کپی در `src-tauri/resources/mt5/`:
```powershell
& "C:\Program Files\MetaTrader 5\MetaEditor64.exe" /compile:"mt5\MQL5\Experts\MT5TickDesk.mq5" /inc:"mt5\MQL5" /log:"mt5_ea.log"
& "C:\Program Files\MetaTrader 5\MetaEditor64.exe" /compile:"mt5\MQL5\Indicators\CleanReplay\CleanReplayHelper.mq5" /inc:"mt5\MQL5" /log:"mt5_helper.log"
Copy-Item "mt5\MQL5\Experts\MT5TickDesk.ex5" "src-tauri\resources\mt5\MT5TickDesk.ex5" -Force
Copy-Item "mt5\MQL5\Indicators\CleanReplay\CleanReplayHelper.ex5" "src-tauri\resources\mt5\CleanReplayHelper.ex5" -Force
```

ساخت فایل نصبی نهایی ویندوز با Tauri:
```powershell
npx @tauri-apps/cli build
```
خروجی در مسیرهای زیر ساخته می‌شود:
- `target\release\bundle\nsis\MT5TickDesk_<version>_x64-setup.exe`
- `target\release\bundle\msi\MT5TickDesk_<version>_x64_en-US.msi`

### اتوماسیون CI/CD و انتشار
- **CI (`.github/workflows/ci.yml`):** روی هر push/PR برای **ویندوز و لینوکس** تست‌های `npm lint/build`، `cargo test --workspace` و بررسی صفر بودن `OrderSend` را اجرا می‌کند.
- **Release (`.github/workflows/release.yml`):** با زدن تگ `v*`، باینری‌ها و هر ۱۵ پلاگین رسمی را با کلید `Ed25519` (`TAURI_SIGNING_PRIVATE_KEY`) امضا می‌کند، `latest.json` و `registry.json` می‌سازد و **فقط پس از سبز شدن همه جاب‌ها** ریلیز را خودکار منتشر می‌کند.
- **هات‌فیکس تک‌کلیکه (`.github/workflows/hotfix.yml`):** ارتقای خودکار نسخه (`patch`/`minor`/`major`) و تگ‌گذاری برای شروع انتشار.
- **Dependabot (`.github/dependabot.yml`):** بررسی هفتگی آپدیت وابستگی‌های Rust، npm و GitHub Actions.

### لایسنس و مستندات تخصصی
- **هسته، پل MT5، UI و نصاب:** [PolyForm Noncommercial 1.0.0](./LICENSE) ([NOTICE](./NOTICE) · متن خام: [PolyForm-Noncommercial-1.0.0.txt](./docs/licenses/PolyForm-Noncommercial-1.0.0.txt)). تنها لینک رسمی: `https://github.com/gm0682020-hue/MT5TickDesk`.
- **هسته پلاگین، SDK و ۱۵ پلاگین رسمی:** [MIT License](./crates/plugins/LICENSE).
- **مستندات فنی:** [معماری](./docs/ARCHITECTURE.fa.md) · [پریزهای دوطرفه (`SOCKETS`)](./docs/SOCKETS.md) · [راهنمای فنی پلاگین‌ها](./docs/PLUGINS_TECHNICAL_GUIDE.fa.md) · [بسته‌بندی `.mtdplug`](./docs/PLUGIN_PACKAGING_AND_UPDATES.fa.md) · [Event Trace](./docs/EVENT_TRACE_AND_DIAGNOSTICS.fa.md) · [CHANGELOG](./CHANGELOG.md) · [SECURITY](./SECURITY.md)

</div>
