<div dir="rtl">

# بسته‌بندی `.mtdplug`، نصب از گیت‌هاب و آپدیت اتمیک

[English](./PLUGIN_PACKAGING_AND_UPDATES.md) · **فارسی**

## ساختار فایل `.mtdplug`

هر فایل `.mtdplug` یک آرشیو ZIP استاندارد شامل فایل‌های زیر است:
- `manifest.json` (`apiVersion: "2.1"`، `license: "MIT"`، فیلدهای اختیاری `repository`, `icon`, `summary`, `usageGuide`, `variants`, `limits.maxMemoryMb`)
- `index.js` (یا فقط `style.css` برای تم‌های CSS-Only)
- `README.md`، `README.fa.md`، `LICENSE`
- `assets/icon.svg`
- اختیاری: `widget.html`، `style.css`، `mt5tickdesk-plugin.json`

ساخت تمام ۱۵ بسته رسمی (جایگزین `pack-plugins.sh`):
</div>

```bash
node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug
```

<div dir="rtl">

## ماشین حالت آپدیت اتمیک و خودپاک‌شونده (مقاوم در برابر قطعی اینترنت)

</div>

```mermaid
stateDiagram-v2
  [*] --> CheckRemote
  CheckRemote --> DownloadPart: HTTPS URL validated
  DownloadPart --> AbortClean: network drops / timeout
  AbortClean: Delete .staging/*.part\nOld plugin stays 100% live!
  DownloadPart --> Verify: complete
  Verify --> AbortClean: SHA-256 / zip-slip / 20MB / manifest fail
  Verify --> SwapToRollback: valid
  SwapToRollback: Move plugins/<id> -> .rollback/<id>-<old>\nKeep plugin-storage/<id> untouched!
  SwapToRollback --> HealthProbe: move staged -> plugins/<id>
  HealthProbe --> CommitClean: activation PASS
  CommitClean: DELETE .rollback/<id>-<old>!\n(Zero leftover old files)
  HealthProbe --> AutoRollback: activation FAIL / crash
  AutoRollback: Restore .rollback -> plugins/<id>\nEmit ERROR Event Trace span
```

<div dir="rtl">

در زمان بالا آمدن برنامه نیز ریکاوری خودکار تمام پوشه‌های نیمه‌کاره `.staging/` را پاک کرده و پلاگین‌های گیرکرده در `.rollback/` را سالم برمی‌گرداند.

</div>
