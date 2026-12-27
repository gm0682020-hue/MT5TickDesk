<div dir="rtl">

# راهنمای ریزمهندسی: Multi-File Catalog (`multi-file-catalog`)

[English](./multi-file-catalog.md) · **فارسی** · **لایسنس:** `MIT` · **سورس‌کد:** [official-plugins/multi-file-catalog/](../../official-plugins/multi-file-catalog/)

## ۱. هدف و کاربرد
اسکن و اتصال چندین فایل .ctf تکه‌تکه به یک خط زمانی پیوسته همراه با تشخیص شفاف شکاف‌های دیتایی.

## ۲. جریان معماری

</div>

```mermaid
flowchart LR
  Host["MT5TickDesk Host\n(Plugin Kernel v4)"]
  Plugin["multi-file-catalog\n(v2.1.0 / MIT)"]
  Storage["Scoped Storage\n(plugin-storage/multi-file-catalog/)"]
  UI["UI Slots\n(declarative / iframe)"]

  Host -- "events / commands" --> Plugin
  Plugin -- "ctx.ui / ctx.chart / ctx.replay" --> Host
  Plugin <--> Storage
  Plugin --> UI
```

<div dir="rtl">

## ۳. قرارداد مانیفست و مجوزها
- **شناسه:** `multi-file-catalog`
- **نسخه API:** `2.1`
- **مجوزها:** "kernel:data-provider", "fs:ask", "storage:own", "ui:slots", "hotkey:register"
- **سرویس‌ها (Provides):** "data.provider@1"
- **وابستگی‌ها (Inject):** none
- **فعال‌سازی:** "onStartup", "onSlot:bar.left", "onSlot:settings.tabs", "onCommand:catalog.add-files"
- **سقف حافظه:** `32 MB`

### اسلات‌های UI
- `catalog-pill` -> slot `bar.left` (`declarative`) — Catalog
- `catalog-settings` -> slot `settings.tabs` (`iframe`) — Catalog

### دستورات
- `catalog.add-files` — Add .ctf Archive to Catalog (default: ``)
- `catalog.scan-folder` — Scan Folder for .ctf Archives (default: ``)

## ۴. راهنمای ساخت مجدد از صفر
۱. پوشه `template-plugin/` را کپی کرده و نام آن را `multi-file-catalog` بگذارید.  
۲. در `manifest.json` مقدار `apiVersion: "2.1"`، `license: "MIT"` و مجوزهای دقیق بالا را تعریف کنید.  
۳. تابع `export default function apply(ctx)` را فقط با API عمومی `mt5tickdesk-sdk.d.ts` پیاده‌سازی کنید.  
۴. تمام هوک‌ها، تایمرها، پنجره‌ها و دستورات را داخل `ctx.effect(...)` ثبت کنید تا در زمان خاموش‌کردن یا Reload هیچ نشت منبعی باقی نماند.  
۵. آیکون `assets/icon.svg`، مستندات دوزبانه، `LICENSE` و `mt5tickdesk-plugin.json` را اضافه کرده و با `node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug` بسته‌بندی کنید.

</div>
