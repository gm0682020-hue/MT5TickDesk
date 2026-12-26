<div dir="rtl">

> **کدام فایل را دانلود کنم؟** اگر می‌خواهید روی ویندوز ۱۰ یا ۱۱ نصب کنید، **فقط این یک فایل** کافی است:
> **[دانلود نصاب ویندوز — `MT5TickDesk_<VERSION>_x64-setup.exe`](https://github.com/gm0682020-hue/MT5TickDesk/releases/download/v<VERSION>/MT5TickDesk_<VERSION>_x64-setup.exe)**
> *(برنامه + بریج متاتریدر ۵ + تمام ۱۵ پلاگین رسمی داخل همین نصاب قرار دارند.)*

## ۱. فایل‌های نصب اصلی

| سیستم‌عامل | فایل | توضیح |
|---|---|---|
| **ویندوز ۱۰ / ۱۱ (پیشنهادی)** | `MT5TickDesk_<VERSION>_x64-setup.exe` | نصاب کامل برنامه + بریج MT5 + پلاگین‌ها |
| ویندوز (جایگزین) | `MT5TickDesk_<VERSION>_x64_en-US.msi` | بسته استاندارد MSI |
| لینوکس | `cleanreplay_<VERSION>_amd64.deb` / `.AppImage` | بسته دسکتاپ + اسکریپت `install-mt5.sh` |
| بررسی سلامت | `SHA256SUMS-windows.txt` / `SHA256SUMS-linux.txt` | کدهای `SHA-256` |

## ۲. فایل‌های کمکی (فقط در صورت نیاز دستی)

| فایل | توضیح |
|---|---|
| `MT5TickDesk-Plugins-Pack.zip` | تمام ۱۵ پلاگین رسمی `.mtdplug` در یک فایل زیپ |
| `MT5TickDesk.ex5` | اکسپرت بریج متاتریدر ۵ (`OrderSend = 0`) |
| `CleanReplayHelper.ex5` | اندیکاتور کمکی روی چارت |
| `install-mt5.sh` | اسکریپت نصب بریج در Wine / Bottles |

<details>
<summary><strong>۳. فایل‌های تکی پلاگین (<code>.mtdplug</code>)</strong></summary>

فایل‌های `.mtdplug` جداگانه برای پشتیبانی از نصب و آپدیت از راه دور داخل برنامه پیوست شده‌اند.

</details>

</div>
