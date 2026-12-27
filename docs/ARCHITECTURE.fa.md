<div dir="rtl">

# معماری سیستم MT5TickDesk

[English](./ARCHITECTURE.md) · **فارسی**

## ۱. لایه‌های اصلی سیستم

</div>

```mermaid
flowchart TB
  UI["React + Vite Shell (ui/)\nFocusBar · DockToast · CornerJournal · StudioModal"]
  Tauri["Tauri v2 Host (src-tauri/)\nEventTracer · SiblingWindowManager · CapsLockHook\nWorkspaceManager · PluginPkg Updater · AppHostApi"]
  Core["Replay Core (crates/core/)\n.ctf Reader · ReplayEngine · TzGuard 5310"]
  Bridge["MT5 Bridge Codec (crates/bridge/)\n60B MqlTick · CRTB CRC-32 · Atomic Mailbox"]
  Plugins["Plugin Kernel v4 (crates/plugins/ — MIT)\nDAG Registry · LIFO Effects · rquickjs Sandboxes"]
  MT5["MetaTrader 5\nMT5TickDesk.ex5 · CleanReplayHelper.ex5"]

  UI <--> Tauri
  Tauri <--> Core
  Tauri <--> Bridge
  Tauri <--> Plugins
  Bridge <--> MT5
```

<div dir="rtl">

## ۲. ساختار پوشه سیومحور (`MT5TickDesk_Workspace`)

</div>

```mermaid
flowchart LR
  Root["MT5TickDesk_Workspace/"]
  Tpl["templates/\n<name>.json\n(settings only, no trades)"]
  Saves["saves/<save-name>/"]
  S1["session.json · journal.json · drawings.json · plugins.json"]
  S2["templates/*.tpl (real MT5 template files)"]
  S3["snapshots/*.png (real PNG screenshots)"]
  S4["backups/snap_*/ (10 verified previous checkpoints)"]
  S5["checksums.sha256"]

  Root --> Tpl
  Root --> Saves
  Saves --> S1
  Saves --> S2
  Saves --> S3
  Saves --> S4
  Saves --> S5
```

<div dir="rtl">

## ۳. مدیریت رم تطبیقی (سقف `<= 1 GB`)

</div>

```mermaid
stateDiagram-v2
  [*] --> Normal
  Normal: < 750 MB\nFull performance, warm caches
  TrimCaches: 750 – 950 MB\nEvict cold inactive UI/icon caches
  Throttle: >= 950 MB\nPause non-essential preloads + WARN Trace
  Normal --> TrimCaches: total >= 750 MB
  TrimCaches --> Throttle: total >= 950 MB
  TrimCaches --> Normal: total < 750 MB
  Throttle --> TrimCaches: total < 950 MB
```

<div dir="rtl">

- پلاگین‌های ساده معمولاً زیر `1 MB` رم مصرف می‌کنند. سقف پیش‌فرض هر پلاگین `32 MB` است و پلاگین‌های سنگین می‌توانند تا `512 MB` تعریف کنند.
- پخش تیک و پلاگین‌های فعال هیچ‌گاه به دلیل فشار نرم رم متوقف یا کشته نمی‌شوند.

## ۴. ترتیب بازیابی `Drawings & Templates`

۱. ابتدا فایل‌های تمپلیت چارت (`.tpl`) اعمال می‌شوند (رنگ‌ها، گرید و اندیکاتورها).  
۲. سپس اشیاء ترسیمی کاربر (`drawings.json`) بازیابی می‌شوند تا لود شدن تمپلیت آن‌ها را پاک نکند و اشیاء پلاگین‌ها دست‌نخورده بمانند.

## ۵. قوانین ایمن `CapsLock`

در ویندوز ۱۰ و ۱۱، هوک `WH_KEYBOARD_LL` کلید `CapsLock` را (بدون تغییر چراغ کیبورد) **فقط** زمانی دریافت می‌کند که:
۱. `CapsLock` در هات‌کی‌های فعال تعریف شده باشد.  
۲. پنجره فعال متعلق به `MT5TickDesk` (غیر مینیمایز) یا `terminal64.exe` باشد.  
۳. کاربر داخل فیلد متنی تایپ نکند.  
۴. با خروج فوکوس یا برداشتن کلید، وضعیت فوراً پاک می‌شود.

</div>
