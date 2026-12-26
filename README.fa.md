<div dir="rtl" align="center">

# MT5TickDesk

[English](./README.md) · **فارسی**

**میکروکرنل ری‌پلی تیک‌به‌تیک بدون اتلاف (آفلاین) و بکتست کور برای متاتریدر ۵**  
چارت‌های بومی `Custom Symbol` در MT5 (`RPL_<SYMBOL>`) · هسته پلاگین نسخه ۳ (`rquickjs`) · **۱۳ پلاگین رسمی `.mtdplug` با لایسنس آزاد MIT** · رم زنده **`~212 MB`** (بودجه تطبیقی `<= 1 GB`) · ویندوز ۱۰/۱۱ و لینوکس (Wine)

[![Release v2.1.0](https://img.shields.io/badge/release-v2.1.0-171717?style=flat-square)](https://github.com/gm0682020-hue/MT5TickDesk/releases/tag/v2.1.0)
[![Core License: PolyForm NC 1.0.0](https://img.shields.io/badge/core-PolyForm%20NC%201.0.0-4B5563?style=flat-square)](./LICENSE)
[![Plugins License: MIT](https://img.shields.io/badge/plugins%20%26%20SDK-MIT-047857?style=flat-square)](./crates/plugins/LICENSE)
[![Zero OrderSend](https://img.shields.io/badge/trading%20calls-Zero%20OrderSend-047857?style=flat-square)](./SECURITY.md)

![پیش‌نمایش MT5TickDesk — ابزار ری‌پلی تیک‌به‌تیک و بکتست کور آفلاین متاتریدر ۵](./docs/brand/social-preview.png)

[شروع سریع](#شروع-سریع) · [تصاویر برنامه](#تصاویر-برنامه) · [مقایسه با ابزارهای مشابه](#چرا-mt5tickdesk) · [معماری](#معماری-کلی) · [۱۳ پلاگین رسمی](#۱۳-پلاگین-رسمی-لایسنس-mit) · [سوالات متداول](#سوالات-متداول) · [لایسنس دوگانه](#لایسنس-دوگانه-مرز-دقیق-قانونی)

</div>

<div dir="rtl">

---

## معرفی

**MT5TickDesk** *(نام رمز داخلی موتور: `cleanreplay`)* یک جایگزین رایگان، آفلاین و فوق‌العاده سبک برای نرم‌افزارهای ری‌پلی متاتریدر ۵ (مشابه Soft4FX و شبیه‌سازهای قدیمی بسته) است. فایل‌های خام تیک تاریخی (`.ctf`) را بدون هیچ افت یا دست‌کاری مستقیماً روی چارت‌های واقعی **Custom Symbol** متاتریدر ۵ (`RPL_<SYMBOL>`) پخش می‌کند؛ بنابراین تمام اندیکاتورها، تمپلیت‌ها، ابزارهای ترسیم و کلیدهای میانبر خودتان داخل خود MT5 باقی می‌مانند.

- **میکروکرنل خالص:** هسته فقط وظیفه خواندن بدون اتلاف `.ctf`، تبدیل دقیق ساعت/منطقه زمانی با محافظ خطای `5310`، کدگذاری دقیق `60` بایتی `MqlTick` و ارتباط اتمیک `CP_UTF8` با متاتریدر را بر عهده دارد.
- **تمام قابلیت‌های جانبی به‌صورت پلاگین:** اسلات‌های پرش (`0..N`)، ژورنال سریع با ماشین حالت کیبوردی (FSM)، تقویم خبری آفلاین (۹۲ هزار رویداد با پنهان‌سازی خودکار `Actual` آینده و خط رنگی سمت راست داک)، ترسیم‌ها و تمپلیت‌ها، اسنپ‌شات PNG واقعی، تم، خروجی HTML و مدیریت سیو همگی به‌شکل پلاگین مستقل **MIT** پیاده‌سازی شده‌اند.
- **مصرف رم واقعی بسیار پایین (`~212 MB`):** بر پایه `Rust + Tauri v2 + WebView2/WebKitGTK` (بدون Electron). پلاگین‌های ساده کمتر از `1 MB` مصرف می‌کنند و پلاگین‌های سنگین با مدیریت `Memory Governor` تا `512 MB` فضا می‌گیرند.
- **کلید `CapsLock` ایمن برای اسنپ‌شات:** فقط زمانی عمل می‌کند که بایند شده باشد، پنجره `MT5TickDesk` یا متاتریدر فوکوس باشد (نه مینیمایز)، و کاربر در فیلد متنی تایپ نکند.
- **بدون هیچ ریسک معاملاتی:** اکسپرت `MT5TickDesk.ex5` فاقد هرگونه دستور `OrderSend`، `PositionOpen` یا دسترسی به رمز حساب است.

---

## تصاویر برنامه

| صفحه اصلی انتخاب دیتا (`v2.1.0`) | مدیریت پلاگین‌ها و حافظه |
|---|---|
| ![صفحه اصلی MT5TickDesk برای انتخاب فایل تاریخی ctf، تاریخ شروع، تایم‌فریم و منطقه زمانی](./docs/screenshots/workspace-home.png) | ![مدیریت پلاگین‌های MT5TickDesk با نصب mtdplug، نصب از گیتهاب و ماتریس نمایش هر سیو](./docs/screenshots/plugins-manager.png) |

| نوار فوکوس (خط اخبار + ریل ۳تکه ژورنال) | تحلیلگر Event Trace (آبشاری و ریدکت‌شده) |
|---|---|
| ![نوار فوکوس MT5TickDesk روی متاتریدر ۵ با نوار بنفش اخبار در لبه راست و ریل ۳تکه ژورنال در پایین](./docs/screenshots/focus-bar.png) | ![پنل Event Trace با گروه‌بندی traceId و خروجی Diagnostic Zip با پنهان‌سازی اطلاعات حساس](./docs/screenshots/event-trace.png) |

---

## چرا MT5TickDesk؟

| قابلیت | MT5TickDesk (`v2.1.0`) | شبیه‌سازهای بسته قدیمی | اسکرول دستی MT5 |
|---|---|---|---|
| **چارت واقعی `Custom Symbol` در MT5** | بله (`RPL_<SYMBOL>`) | محدود / غیربومی | بله |
| **ری‌پلی تیک‌به‌تیک بدون اتلاف (آفلاین)** | بله (`60B MqlTick` + CRC-32) | معمولاً وابسته به سرور | فقط کندل |
| **بکتست کور واقعی (پنهان بودن آمار حین ری‌پلی)** | بله (آمار فقط در فایل خروجی) | به‌ندرت | دستی |
| **ژورنال کیبوردی FSM + قوانین ترکیبی `multi`/`exclusive`** | بله (`1/2 -> Q/W/E/R -> A/S/D -> Enter`) | خیر | خیر |
| **اسلات پرش انعطاف‌پذیر (`0..N`) + هوک `before.jump`** | بله | ثابت / محدود | خیر |
| **تقویم خبری آفلاین ۱۲ فرمته + خط رنگی لبه داک** | بله (۹۲ هزار رویداد) | معمولاً پولی / سرور بسته | خیر |
| **اسنپ‌شات PNG واقعی با `CapsLock` (حفظ زوم و TF)** | بله (`<save>/snapshots/*.png`) | دستی | دستی |
| **سیستم پلاگین `.mtdplug` + نصب از گیتهاب + آپدیت اتمیک** | بله (لایسنس MIT) | بسته | خیر |
| **سیستم حرفه‌ای Event Trace + Zip عیب‌یابی** | بله (`6,000` span + JSONL) | لاگ متنی ساده | محدود |
| **پشتیبانی ویندوز ۱۰/۱۱ و لینوکس (Wine)** | بله | فقط ویندوز | بله |
| **مصرف رم زنده اندازه‌گیری‌شده** | **`~212 MB` Private** | متغیر | کم |

---

## معماری کلی

</div>

```mermaid
flowchart LR
  subgraph MT5["MetaTrader 5 (Native Charts)"]
    EA["MT5TickDesk.ex5\n(Zero OrderSend)"]
    Helper["CleanReplayHelper.ex5"]
    Chart["RPL_<SYMBOL> Charts"]
  end

  subgraph Core["MT5TickDesk Core (PolyForm NC 1.0.0)"]
    Engine["ReplayEngine\n(.ctf + TZ + 5310 guard)"]
    Mailbox["Atomic File Mailbox\n(60B MqlTick + CRTB CRC-32)"]
    Trace["Event Trace Engine\n(6k Ring + JSONL + Zip)"]
    WS["Workspace Manager\n(templates/ + saves/ + 10 backups)"]
    WinMgr["Sibling Windows & CapsLock Hook"]
  end

  subgraph Plugins["Plugin System & Official Pack (MIT)"]
    Kernel["Plugin Kernel v3\n(rquickjs + DAG + LIFO Effects)"]
    Pack["13 Official Plugins\n(.mtdplug / GitHub URL)"]
  end

  EA <--> Mailbox
  Mailbox <--> Engine
  EA --> Chart
  Helper --> Chart
  Engine --> Kernel
  Kernel <--> Pack
  Kernel --> WinMgr
  Kernel --> WS
  Engine --> Trace
  Kernel --> Trace
```

<div dir="rtl">

---

## شروع سریع

۱. فایل نصب **`MT5TickDesk_2.1.0_x64-setup.exe`** و **`SHA256SUMS.txt`** را از صفحه [Releases](https://github.com/gm0682020-hue/MT5TickDesk/releases/tag/v2.1.0) دریافت کنید.  
۲. نصب‌کننده هوشمند پوشه‌های متاتریدر ۵ را خودکار پیدا می‌کند (یا می‌توانید دستی انتخاب کنید) و اکسپرت **`MT5TickDesk.ex5`** و پلاگین‌های انتخابی را بدون دست‌زدن به حساب‌ها و اکسپرت‌های قبلی نصب می‌کند.  
۳. داخل متاتریدر ۵، بخش **Navigator** را رفرش کنید، **`Expert Advisors -> MT5TickDesk`** را روی یک چارت خالی بیندازید و گزینه **`Allow DLL imports`** را فعال کنید *(فقط برای اجرای خودکار اپلیکیشن دسکتاپ استفاده می‌شود و هیچ تابع معامله یا `OrderSend` وجود ندارد)*.  
۴. فایل `.ctf`، تاریخ شروع، تایم‌فریم و منطقه زمانی را انتخاب کرده و **Start Replay** را بزنید.

---

## لایسنس دوگانه (مرز دقیق قانونی)

> این توضیح صرفاً پیکربندی فنی لایسنس است و مشاوره حقوقی رسمی محسوب نمی‌شود.

| بخش | لایسنس | استفاده تجاری |
|---|---|---|
| هسته ری‌پلی و پوسته دسکتاپ (`crates/core/`، `crates/bridge/`، `src-tauri/`، `ui/`، `mt5/`، `packaging/`، اسکریپت‌های اصلی) | **[PolyForm Noncommercial 1.0.0](./LICENSE)** | خیر (بدون مجوز کتبی) |
| کل سیستم پلاگین، SDK، اسکیماها، تمپلیت و هر ۱۳ پلاگین رسمی (`crates/plugins/`، `mt5tickdesk-sdk.d.ts`، `schema/`، `official-plugins/*`، `template-plugin/`، `scripts/pack-plugins.*`، `docs/plugins/`) | **[MIT License](./crates/plugins/LICENSE)** | بله (کاملاً آزاد) |

هسته برنامه تحت **PolyForm Noncommercial 1.0.0** به همراه **متمم منع تبلیغات و بازتوزیع (`Additional Terms Addendum`)** منتشر شده است *(Source-Available، نه متن‌باز مطلق OSI)*: مطالعه، یادگیری و استفاده شخصی/غیرتجاری با ذکر نام نویسنده آزاد است؛ اما **هیچ بروکر، پراپ‌فرم، شرکت، آموزشگاه، کانال سیگنال، اینفلوئنسر یا شخص ثالثی** مجاز به استفاده از `MT5TickDesk` (کد، فایل اجرایی، نصاب، رابط کاربری، اسکرین‌شات، نام یا لوگو) برای تبلیغات، بازاریابی، اسپانسری، افیلیت، باندل کردن، وایت‌لیبل یا آپلود مجدد/میرور نیست. **تنها روش مجاز برای معرفی این پروژه** قرار دادن **لینک مستقیم و بدون تغییر صفحه رسمی گیتهاب** (`https://github.com/gm0682020-hue/MT5TickDesk`) است. کل بخش پلاگین و ۱۳ پلاگین رسمی همچنان کاملاً آزاد با لایسنس **MIT** هستند. جزئیات کامل در [LICENSE](./LICENSE)، [LICENSE-POLYFORM-NC.txt](./LICENSE-POLYFORM-NC.txt) و [NOTICE](./NOTICE).

---

## ۱۳ پلاگین رسمی (`MIT`)

| پلاگین | کاربرد | راهنمای فارسی | English |
|---|---|---|---|
| `quick-journal` | ماشین حالت کیبوردی (`1=Sell, 2=Buy -> Q/W/E/R -> A/S/D -> Enter`)، ریل ۳تکه و نوتیفیکیشن کشویی | [راهنما](./docs/plugins/quick-journal.fa.md) | [Guide](./docs/plugins/quick-journal.md) |
| `jump-slots` | اسلات‌های انعطاف‌پذیر `0..N` به همراه هوک‌های `before.jump`/`after.jump` | [راهنما](./docs/plugins/jump-slots.fa.md) | [Guide](./docs/plugins/jump-slots.md) |
| `news-calendar` | تقویم خبری آفلاین ۱۲ فرمته + پنهان‌سازی `Actual` آینده + خط رنگی سمت راست داک | [راهنما](./docs/plugins/news-calendar.fa.md) | [Guide](./docs/plugins/news-calendar.md) |
| `hotkey-profiles` | مرکز داینامیک میانبرها برای هسته و تمام پلاگین‌ها | [راهنما](./docs/plugins/hotkey-profiles.fa.md) | [Guide](./docs/plugins/hotkey-profiles.md) |
| `chart-snap` | ذخیره PNG واقعی داخل پوشه سیو با `CapsLock` و گزینه عکس قبل از `Next` | [راهنما](./docs/plugins/chart-snap.fa.md) | [Guide](./docs/plugins/chart-snap.md) |
| `drawings-templates` | راهنمای ساده، شمارش زنده اشیاء و بازیابی قطعی `.tpl` سپس `drawings.json` | [راهنما](./docs/plugins/drawings-templates.fa.md) | [Guide](./docs/plugins/drawings-templates.md) |
| `session-persistence` | فضای سیومحور، اتوسیو و نگهداری `10` بکاپ معتبر قبلی | [راهنما](./docs/plugins/session-persistence.fa.md) | [Guide](./docs/plugins/session-persistence.md) |
| `export-center` | خروجی مستقل HTML/CSV/JSON/MD (آمار فقط در فایل خروجی) | [راهنما](./docs/plugins/export-center.fa.md) | [Guide](./docs/plugins/export-center.md) |
| `multi-file-catalog` | اتصال چند فایل `.ctf` تکه‌تکه به یک خط زمانی یکپارچه | [راهنما](./docs/plugins/multi-file-catalog.fa.md) | [Guide](./docs/plugins/multi-file-catalog.md) |
| `sessions-overlay` | نمایش محدوده سشن‌های معاملاتی هماهنگ با منطقه زمانی چارت | [راهنما](./docs/plugins/sessions-overlay.fa.md) | [Guide](./docs/plugins/sessions-overlay.md) |
| `target-markers` | خط عمودی هدف که ۵ دقیقه قبل از رسیدن خودکار مخفی می‌شود | [راهنما](./docs/plugins/target-markers.fa.md) | [Guide](./docs/plugins/target-markers.md) |
| `theme-calm-dark` | تم تاریک مینیمال فقط با CSS و بدون مصرف رم QuickJS | [راهنما](./docs/plugins/theme-calm-dark.fa.md) | [Guide](./docs/plugins/theme-calm-dark.md) |
| `timezone-presets` | تغییر سریع تایم‌زون (NY-Close، نیویورک، لندن، توکیو، UTC، آفست دلخواه) | [راهنما](./docs/plugins/timezone-presets.fa.md) | [Guide](./docs/plugins/timezone-presets.md) |

---

## سوالات متداول

**آیا MT5TickDesk جایگزین رایگان Soft4FX برای متاتریدر ۵ است؟**  
بله. به‌صورت کاملاً آفلاین و بدون نیاز به سرور لایسنس، دیتای خام تیک را روی چارت‌های بومی `Custom Symbol` در MT5 پخش می‌کند و استفاده شخصی/غیرتجاری آن رایگان است.

**آیا به حساب واقعی متاتریدر دست می‌زند؟**  
خیر. تمام چارت‌ها روی نماد مصنوعی `RPL_<SYMBOL>` ساخته می‌شوند و هیچ فراخوانی `OrderSend` یا خواندن رمز حساب در کد وجود ندارد.

**چطور پلاگین‌های `.mtdplug` را نصب یا آپدیت کنم؟**  
در بخش **Studio -> Plugins** می‌توانید فایل `.mtdplug` را مستقیم نصب کنید یا لینک گیتهاب دارای فایل `mt5tickdesk-plugin.json` را بدهید. آپدیت‌ها اتمیک هستند و در صورت قطع اینترنت یا خطا نسخه قبلی سالم باقی می‌ماند.

---

## فهرست مستندات

- **معماری سیستم:** [فارسی](./docs/ARCHITECTURE.fa.md) · [English](./docs/ARCHITECTURE.md)
- **راهنمای فنی SDK پلاگین نسخه ۳:** [فارسی](./docs/PLUGINS_TECHNICAL_GUIDE.fa.md) · [English](./docs/PLUGINS_TECHNICAL_GUIDE.md)
- **بسته‌بندی `.mtdplug` و آپدیت اتمیک:** [فارسی](./docs/PLUGIN_PACKAGING_AND_UPDATES.fa.md) · [English](./docs/PLUGIN_PACKAGING_AND_UPDATES.md)
- **ماشین حالت ژورنال، داک و نوتیفیکیشن سیبلینگ:** [فارسی](./docs/JOURNAL_FSM_AND_DOCK.fa.md) · [English](./docs/JOURNAL_FSM_AND_DOCK.md)
- **سیستم Event Trace و خروجی Zip عیب‌یابی:** [فارسی](./docs/EVENT_TRACE_AND_DIAGNOSTICS.fa.md) · [English](./docs/EVENT_TRACE_AND_DIAGNOSTICS.md)
- **شروع سریع فارسی:** [docs/QUICKSTART_FA.md](./docs/QUICKSTART_FA.md)
- **امنیت:** [SECURITY.md](./SECURITY.md) · **تغییرات:** [CHANGELOG.md](./CHANGELOG.md) · **جدول لایسنس:** [NOTICE](./NOTICE)

</div>
