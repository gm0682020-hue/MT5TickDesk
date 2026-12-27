import type { PluginLocaleMeta, PluginSummaryDto } from './types';

export type AppLang = string;

export interface LanguageOption {
  code: string;
  name: string;
  nativeName: string;
  dir: 'ltr' | 'rtl';
  sourcePluginId?: string;
}

const EN = {
  appName: 'MT5TickDesk',
  mt5Connected: 'MT5 Connected',
  mt5Waiting: 'Waiting for MT5',
  mt5WaitingHint: 'Open MetaTrader 5 and drag the MT5TickDesk expert onto any idle chart.',
  focusBarBtn: 'Focus Bar',
  startNewSession: 'Start a new session',
  startNewSessionDesc: 'Pick a .ctf tick file, check its clock & date range, and launch replay.',
  loadPrevSession: 'Load previous session',
  loadPrevSessionDesc: 'Continue a saved backtest with your trades, drawings, and date.',
  settings: 'Settings',
  settingsDesc: 'Language, plugins, hotkeys, MT5 bridge, and optional dock controls.',
  repeatLastSetup: 'Repeat last setup',
  back: 'Back',
  next: 'Next',
  step1Title: '1. Select Tick Data (.ctf)',
  step2Title: '2. Date, Timezone & Chart',
  step3Title: '3. Review & Start',
  browseFolder: 'Choose Folder',
  browseFile: 'Browse .ctf File',
  rescan: 'Rescan',
  noFilesFound: 'No .ctf files found yet. Choose the folder where you saved your downloaded .ctf files.',
  downloadDataCtf: 'Download Data (.ctf)',
  downloadDataCtfHint: 'Download free historical .ctf tick files from Telegram (@Soft4fxData)',
  availableData: 'Available data',
  activeDays: 'active days',
  digitsLabel: 'Digits',
  pointLabel: '1 point',
  clockUtc: 'Raw timestamps: UTC',
  clockShifted: 'May already be broker-shifted (EET)',
  clockUnknown: 'Clock format: Check timezone',
  cryptoWarning: '24/7 market detected — fixed UTC is recommended so DST fall-back never crushes candles.',
  startDate: 'Start Date',
  timezone: 'Chart Timezone',
  timezoneTip: 'Raw .ctf files use UTC. NY Close (EET) keeps daily candles and session hours aligned all year on forex/indices/gold. Use UTC for 24/7 crypto.',
  timeframe: 'Initial Timeframe',
  timeframeTip: 'Unlike other simulators, MT5TickDesk sends raw ticks so you can switch freely between M1 and MN1 anytime inside MT5.',
  warmupDays: 'History before start (days)',
  warmupTip: 'Loads several days of candles before your start date so indicators and market structure are visible immediately.',
  startBacktest: 'Start Backtest',
  starting: 'Starting...',
  savedSessions: 'Saved Sessions',
  noSavedSessions: 'No saved sessions yet. Start a new session first and save it from the dock.',
  openSession: 'Open Session',
  pluginsActive: 'plugins active',
  language: 'Language',
  optionalControls: 'Optional Controls (show/hide on dock)',
  barModeToggle: 'Show Bar Start / End toggle on Focus Bar',
  barModeTip: 'When stepping +1 candle, choose whether replay stops at the opening tick or closing tick of the new bar.',
  dailySavesToggle: 'Enable fast daily rewind snapshots',
  dailySavesTip: 'Keeps lightweight in-memory daily checkpoints so jumping backwards is much faster.',
  autoPauseToggle: 'Enable Auto-Pause rules',
  autoPauseTip: 'Automatically pause playback when price crosses a target level or the clock reaches a chosen time.',
  autoPausePrice: 'Pause at price',
  retryBatch: 'Retry',
  barStart: 'Bar Start',
  barEnd: 'Bar End',
  play: 'Play',
  pause: 'Pause',
  close: 'Close',
  home: 'Home',
  tabSession: 'Session & Bridge',
  tabPlugins: 'Plugins',
  tabExport: 'Export',
  tabLogs: 'Logs & Trace',
  managePlugin: 'Manage Plugin',
  remove: 'Remove',
  open: 'Open',
  offline: 'Offline',
  quickJournal: 'Quick Journal',
  retriedFailedBatch: 'Retried failed MT5 batch.',
  ctfFilesFilter: 'MT5TickDesk Tick Files',
  invalidCtfFile: 'Invalid or unreadable .ctf file',
  newSessionFolderName: 'New Session Folder Name (optional)',
  newSessionFolderHint: 'A dedicated session folder is created immediately on start so screenshots and journals stay isolated.',
  deleteSessionTitle: "Delete session '{name}' ({count} screenshots)",
  deleteSessionBody: 'Should screenshots in this session also be deleted, or moved safely to archived_snapshots?',
  deleteSessionAndSnaps: 'Delete Session & Screenshots',
  deleteSessionKeepSnaps: 'Delete Session, Keep Screenshots',
  deletedSessionAndSnaps: "Deleted '{name}' and its screenshots.",
  deletedSessionKeptSnaps: 'Session deleted; screenshots kept at: {path}',
  deletedSessionOnly: "Session '{name}' deleted.",
  deleteSessionBtn: 'Delete session',
  cancel: 'Cancel',
  apply: 'Apply',
  refresh: 'Refresh',
  clear: 'Clear',
  restore: 'Restore',
  browse: 'Browse',
  copied: 'Copied',
  checkingFile: 'Checking file clock & range...',
  realTime: 'Real Time',
  ticksPerSec: 'Ticks / s',
  stepButtonLabel: 'Step button',
  helpControls: 'Controls',
  helpPluginKeys: 'Plugin Bar & Keys',
  focusBarMini: 'Focus Bar (mini)',
  focusBarDock: 'Focus Bar (dock)',
  focusBar: 'Focus Bar',
  ready: 'Ready',
  allUpdatesCurrent: 'App and official plugins are up to date.',
  appUpdateCheckFailed: 'App update check failed: {err}',
  updateFailed: 'Update failed: {err}',
  rollbackFailed: 'Rollback failed: {err}',
  rolledBackTo: 'Rolled back to v{ver}. Close and reopen MetaTrader 5.',
  updatedOfficialPlugins: 'Updated {count} official plugin(s).',
  noPluginUpdatesLeft: 'No eligible plugin updates to apply.',
  pluginUpdateFailed: 'Plugin update failed: {err}',
  pinFailed: 'Pin failed: {err}',
  eaSyncedMsg: 'Synced MT5 EA v{ver} into {count} terminal(s). Close and reopen MetaTrader 5.',
  eaSyncFailed: 'EA sync failed: {err}',
  autoUpdateOfficial: 'Auto-update official',
  checkingUpdates: 'Checking...',
  checkUpdates: 'Check Updates',
  lastUpdateFailed: 'Last update failed: {err}',
  appUpdateAvailable: 'App update available: v{ver} (current v{cur})',
  pluginUpdatesReady: '{count} official plugin update(s) ready.',
  eaOutdatedMsg: 'MT5 EA is outdated (v{cur} -> v{target}).',
  retryUpdate: 'Retry Update',
  updateApp: 'Update App',
  updateAllOfficial: 'Update All Official',
  syncMt5Ea: 'Sync MT5 EA',
  rollback: 'Rollback',
  rollbackToTitle: 'Rollback to v{ver}',
  pinnedSkipAuto: 'Pinned (skip auto-update)',
  pinCurrentVer: 'Pin current version',
  pureMicrokernelDesc: 'MT5TickDesk is running in pure microkernel mode. Core .ctf replay, 5310 monotonic guard, and MT5 60B bridge operate without plugins.',
  allLevels: 'All Levels',
  allSources: 'All Sources',
  traceTree: 'Trace Tree',
  timeline: 'Timeline',
  tracesDir: 'Traces Dir',
  diagnosticZip: 'Diagnostic Zip',
  liveStream: 'Live Stream',
  recordFullTrace: 'Record Full Trace (persist TRACE/DEBUG to JSONL)',
  includeTradesInZip: 'Include Trades in Zip',
  noTraceMatch: 'No Event Trace spans match your filter. Correlated Rust, plugin, hotkey, workspace, and MT5 bridge events appear here automatically.',
  wsTitle: 'Workspace, Saves & Auto-Save Checkpoints',
  wsChangeFolder: 'Change Folder',
  wsOpenExplorer: 'Open Explorer',
  wsNoActiveSave: '(no active save selected)',
  wsNewSaveName: 'New Save Name',
  wsFromTemplate: 'From Template',
  wsBlankDefaults: 'Blank defaults',
  wsCreateSave: 'Create Save',
  wsActivate: 'Activate',
  wsActive: 'Active',
  wsAutoSaveInterval: 'Auto-Save Interval (seconds, 0=off)',
  wsKeepBackups: 'Keep Previous Backups (1..50)',
  wsCheckpoint: 'Checkpoint',
  wsSaveTemplateLabel: 'Save Current Settings as Template',
  wsSaveTemplateBtn: 'Save Template',
  wsMiniDockPreset: 'Mini-Dock Style Preset',
  wsRollingHistory: 'Rolling Checkpoint History ({count} / {max})',
  wsCreatedSave: "Created & switched to '{name}'",
  wsSavedTemplate: 'Saved reusable settings template (no trades/cursor)',
  wsRootUpdated: 'Workspace root updated',
  wsScheduleSaved: 'Auto-save schedule saved',
  wsCheckpointSaved: 'Saved checkpoint {id}',
  wsRestoredBackup: 'Restored {id}',
  wsDockStyleSet: "Mini-dock style set to '{id}'",
  studioWorkspace: 'Workspace',
  studioPluginSettings: 'Plugin Settings',
  studioNoPluginSettings: 'No plugin settings active.',
  studioCoreEngine: 'Core Replay Engine',
  studioOpenCtf: 'Open .ctf File',
  studioSymbol: 'Symbol',
  studioNone: 'None',
  studioChartClock: 'Chart Clock',
  studioTicksEmitted: 'Ticks Emitted',
  studioClamps5310: '5310 Clamps',
  studioOpenChartMt5: 'Open additional chart in MT5:',
  studioBridgeMailbox: 'MT5 Common/Files Mailbox',
  studioTzTitle: 'Timezone & Chart Clock',
  studioTzPreset: 'Chart Timezone Preset',
  studioOffsetMin: 'Offset (minutes)',
  studioWindowBehavior: 'Focus Bar & Window Behavior',
  studioAnchorTitle: 'Anchor Focus Bar to MT5 Window (Win32 Item 16)',
  studioAnchorDesc: 'Keeps the Focus Bar attached over MetaTrader 5 without covering unrelated apps.',
  studioAlwaysOnTop: 'Always on Top',
  studioAlwaysOnTopDesc: 'Pin Focus Bar above all windows when Win32 owner anchoring is off.',
  studioDrawerLayout: 'Drawer Dock Layout',
  studioDrawerStacked: 'Stacked',
  studioDrawerDock: 'Dock (256x420)',
  studioNoExportPlugins: 'No export plugins enabled',
  studioOpenPlugins: 'Open Plugins',
  studioLight: 'Light',
  studioDark: 'Dark',
  studioLicenseTitle: 'License & Official Source',
  showFullJournalForm: 'Show full journal form',
  tradesOnlyCompact: 'Trades only (hide new-entry form & shrink)',
  enableJournalHint: 'Enable the Blind Quick-Journal plugin in Settings -> Plugins to log trades here.',
  helpPlayStep: 'Play/Pause (Space) & step (.)',
  helpJumpSlot: 'Jump to session time',
  helpSpeedSlider: 'Drag slider (Time vs Ticks/s)',
  helpMarkLine: 'Auto-hiding vertical line',
  helpJournalBtn: 'Detachable corner logger',
  helpSaveBtn: 'Checkpoint session folder',
  helpPinBtn: 'Attach over MT5 (r-click: top)',
  helpTzNews: 'Switch timezone / open news',
  helpSlidersBtn: 'Settings, Timezone, Plugins, Logs',
  helpHomeFolder: 'Switch pair, date, or .ctf',
  backToBacktest: 'Back to Backtest',
  loadingWarmup: 'Loading...',
  confirmLeaveTitle: 'Leave active backtest?',
  confirmLeaveDesc: 'Your active replay stays paused while you pick another session, or you can return directly to the Focus Bar.',
  leaveToHome: 'Leave to Home',
  stayInBacktest: 'Stay',
  switchOrEndSession: 'Switch or End Session',
  switchOrEndSessionDesc: 'Return to the start screen to open a different .ctf file or load another saved session.',
  leaveBtnShort: 'Leave?',
  autoLaunchHint: 'Auto-launch: attaching Expert Advisors -> MT5TickDesk in MT5 opens this companion automatically when Allow DLL imports is enabled in the EA Common tab.',
  tzDesc: 'Projects raw UTC tick timestamps onto MT5 candles and Focus Bar clock (protected by Core 5310 monotonic guard).',
  drawerLayoutDesc: 'Choose stacked panel or compact side dock layout.',
  exportEmptyDesc: 'Enable the Export Center plugin in Plugins to generate HTML, CSV, Markdown, or JSON reports.',
  licenseDesc: 'Personal, noncommercial use only for the core engine. Brokers, prop firms, companies, educators, and influencers may not use MT5TickDesk for advertising, promotion, bundling, white-labeling, or re-hosting. Share only via the official GitHub repository:',
  searchPluginsPlaceholder: 'Search plugins or permissions...',
  enabledOfTotal: '{enabled} enabled / {total} total',
  noPluginsInstalled: 'No plugins installed',
  installPluginFolder: 'Install Plugin Folder',
  installMtdplug: 'Install .mtdplug',
  fromGithub: 'From GitHub',
  folderBtn: 'Folder',
  openSettingsBtn: 'Open Settings',
  reloadBtn: 'Reload',
  uninstallBtn: 'Uninstall',
  perSaveVisibility: 'Per-Save Visibility Matrix',
  providesServices: 'Provides Services',
  injectedDeps: 'Injected Dependencies (DAG)',
  capabilitiesPerms: 'Capabilities & Permissions',
  consoleOutput: 'Console Output',
  clearConsole: 'Clear Console',
  noConsoleLogs: 'No console logs.',
  selectPluginInspect: 'Select a plugin to inspect capabilities, heap usage, and logs.',
  howToUse: 'How to use:',
  noneLabel: 'None',
  noDrawerPlugins: 'No drawer plugins active. Core tick replay works independently, or you can enable journal and news plugins.',
  inFlightWarmup: 'Loading warmup batches ({count} pending)',
};

const FA: Record<keyof typeof EN, string> = {
  appName: 'MT5TickDesk',
  mt5Connected: 'متاتریدر متصل است',
  mt5Waiting: 'در انتظار متاتریدر',
  mt5WaitingHint: 'متاتریدر ۵ را باز کنید و اکسپرت MT5TickDesk را روی یک چارت خالی بیندازید.',
  focusBarBtn: 'نوار کنترل',
  startNewSession: 'شروع بکتست جدید',
  startNewSessionDesc: 'فایل تیک .ctf را انتخاب کنید، بازه و ساعت آن را ببینید و پخش را شروع کنید.',
  loadPrevSession: 'ادامه‌ی بکتست قبلی',
  loadPrevSessionDesc: 'یکی از سشن‌های ذخیره‌شده را با تریدها و ترسیم‌های قبلی ادامه دهید.',
  settings: 'تنظیمات',
  settingsDesc: 'زبان، پلاگین‌ها، کلیدهای میانبر، اتصال متاتریدر و گزینه‌های اختیاری داک.',
  repeatLastSetup: 'تکرار تنظیمات قبلی',
  back: 'قبلی',
  next: 'بعدی',
  step1Title: '۱. انتخاب فایل دیتا (.ctf)',
  step2Title: '۲. تاریخ شروع، منطقه‌ی زمانی و تایم‌فریم',
  step3Title: '۳. بررسی و شروع',
  browseFolder: 'انتخاب پوشه',
  browseFile: 'انتخاب فایل .ctf',
  rescan: 'اسکن دوباره',
  noFilesFound: 'هنوز فایل .ctf پیدا نشد. پوشه‌ای را که فایل‌های دانلودشده را گذاشته‌اید انتخاب کنید.',
  downloadDataCtf: 'دانلود دیتا (.ctf)',
  downloadDataCtfHint: 'دریافت فایل‌های تاریخی .ctf از کانال تلگرام (@Soft4fxData)',
  availableData: 'بازه‌ی موجود',
  activeDays: 'روز فعال',
  digitsLabel: 'اعشار قیمت',
  pointLabel: 'هر پوینت',
  clockUtc: 'ساعت خام فایل: UTC واقعی',
  clockShifted: 'ممکن است از قبل روی ساعت بروکر (EET) باشد',
  clockUnknown: 'فرمت ساعت نامشخص — منطقه‌ی زمانی را چک کنید',
  cryptoWarning: 'بازار ۲۴/۷ تشخیص داده شد — برای خراب نشدن کندل‌ها موقع عقب رفتن ساعت، بهتر است روی UTC بماند.',
  startDate: 'تاریخ شروع',
  timezone: 'منطقه‌ی زمانی چارت',
  timezoneTip: 'فایل‌های خام معمولاً UTC هستند. گزینه‌ی NY Close (EET) برای فارکس، طلا و شاخص‌ها ساعت سشن‌ها و بسته‌شدن روزانه را کل سال دقیق نگه می‌دارد. برای کریپتو ۲۴/۷ از UTC استفاده کنید.',
  timeframe: 'تایم‌فریم شروع',
  timeframeTip: 'چون MT5TickDesk تیک خام می‌فرستد، هر زمان وسط بکتست می‌توانید آزادانه داخل متاتریدر بین M1 تا MN1 جابه‌جا شوید.',
  warmupDays: 'تاریخچه‌ی قبل از شروع (روز)',
  warmupTip: 'چند روز قبل از تاریخ شروع را به‌عنوان پس‌زمینه بارگذاری می‌کند تا کندل‌های قبلی و اندیکاتورها آماده باشند.',
  startBacktest: 'شروع بکتست',
  starting: 'در حال شروع...',
  savedSessions: 'سشن‌های ذخیره‌شده',
  noSavedSessions: 'هنوز سشنی ذخیره نشده است. اول یک بکتست جدید شروع کنید و از داک ذخیره‌اش کنید.',
  openSession: 'باز کردن سشن',
  pluginsActive: 'پلاگین فعال',
  language: 'زبان برنامه',
  optionalControls: 'ابزارهای اختیاری (نمایش یا مخفی کردن روی داک)',
  barModeToggle: 'نمایش دکمه‌ی اول/آخر کندل (Bar Start / End) روی داک',
  barModeTip: 'موقع پرش +۱ کندل، مشخص کنید پخش روی اولین تیک کندل جدید متوقف شود یا آخرین تیک آن.',
  dailySavesToggle: 'فعال بودن عکس فوری روزانه برای برگشت سریع (Rewind)',
  dailySavesTip: 'نشانگرهای سبک روزانه در حافظه نگه می‌دارد تا عقب بردن زمان خیلی سریع‌تر انجام شود.',
  autoPauseToggle: 'فعال بودن توقف خودکار (Auto-Pause)',
  autoPauseTip: 'وقتی قیمت به عدد مشخصی رسید یا ساعت به زمان تعیین‌شده رسید، پخش خودکار متوقف می‌شود.',
  autoPausePrice: 'توقف روی قیمت',
  retryBatch: 'تلاش مجدد',
  barStart: 'اول کندل',
  barEnd: 'آخر کندل',
  play: 'پخش',
  pause: 'توقف',
  close: 'بستن',
  home: 'خانه',
  tabSession: 'جلسه و اتصال',
  tabPlugins: 'پلاگین‌ها',
  tabExport: 'خروجی',
  tabLogs: 'لاگ و ردیابی',
  managePlugin: 'مدیریت پلاگین',
  remove: 'حذف',
  open: 'باز کردن',
  offline: 'آفلاین',
  quickJournal: 'ژورنال سریع',
  retriedFailedBatch: 'تلاش دوباره برای ارسال بسته ناموفق MT5 انجام شد.',
  ctfFilesFilter: 'فایل‌های تیک MT5TickDesk',
  invalidCtfFile: 'فایل .ctf معتبر نیست یا خوانده نشد',
  newSessionFolderName: 'نام پوشه سشن جدید (اختیاری)',
  newSessionFolderHint: 'با شروع سشن، همین لحظه یک پوشه مستقل ساخته می‌شود و تمام عکس‌ها و ژورنال داخل آن ذخیره می‌شوند.',
  deleteSessionTitle: 'حذف سشن «{name}» ({count} عکس)',
  deleteSessionBody: 'آیا عکس‌های اسنپ‌شات داخل این سشن هم پاک شوند یا در پوشه archived_snapshots نگهداری شوند؟',
  deleteSessionAndSnaps: 'حذف سشن + عکس‌ها',
  deleteSessionKeepSnaps: 'حذف سشن، نگهداری عکس‌ها',
  deletedSessionAndSnaps: 'سشن و عکس‌های {name} حذف شدند.',
  deletedSessionKeptSnaps: 'سشن حذف شد؛ عکس‌ها نگهداری شدند: {path}',
  deletedSessionOnly: 'سشن {name} حذف شد.',
  deleteSessionBtn: 'حذف سشن',
  cancel: 'انصراف',
  apply: 'اعمال',
  refresh: 'بروزرسانی',
  clear: 'پاک کردن',
  restore: 'بازیابی',
  browse: 'انتخاب',
  copied: 'کپی شد',
  checkingFile: 'در حال بررسی ساعت و بازه فایل...',
  realTime: 'زمان واقعی',
  ticksPerSec: 'تیک بر ثانیه',
  stepButtonLabel: 'دکمه گام',
  helpControls: 'کنترل‌ها',
  helpPluginKeys: 'نوار پلاگین و کلیدها',
  focusBarMini: 'نوار کنترل (کوچک)',
  focusBarDock: 'نوار کنترل (داک)',
  focusBar: 'نوار کنترل',
  ready: 'آماده',
  allUpdatesCurrent: 'همه چیز به‌روز است.',
  appUpdateCheckFailed: 'بررسی آپدیت برنامه ناموفق بود: {err}',
  updateFailed: 'آپدیت ناموفق بود: {err}',
  rollbackFailed: 'بازگشت نسخه ناموفق بود: {err}',
  rolledBackTo: 'بازگشت به نسخه v{ver} انجام شد. متاتریدر ۵ را ببندید و باز کنید.',
  updatedOfficialPlugins: '{count} پلاگین رسمی به‌روزرسانی شد.',
  noPluginUpdatesLeft: 'پلاگینی برای آپدیت باقی نمانده است.',
  pluginUpdateFailed: 'آپدیت پلاگین ناموفق بود: {err}',
  pinFailed: 'پین کردن ناموفق بود: {err}',
  eaSyncedMsg: 'اکسپرت v{ver} در {count} ترمینال کپی شد؛ متاتریدر ۵ را ببندید و باز کنید.',
  eaSyncFailed: 'همگام‌سازی اکسپرت ناموفق بود: {err}',
  autoUpdateOfficial: 'آپدیت خودکار رسمی',
  checkingUpdates: 'در حال بررسی...',
  checkUpdates: 'بررسی آپدیت',
  lastUpdateFailed: 'آپدیت ناموفق بود: {err}',
  appUpdateAvailable: 'نسخه جدید برنامه آماده است: v{ver} (فعلی v{cur})',
  pluginUpdatesReady: '{count} پلاگین رسمی آپدیت جدید دارند.',
  eaOutdatedMsg: 'اکسپرت متاتریدر قدیمی است (v{cur} -> v{target}).',
  retryUpdate: 'تلاش دوباره',
  updateApp: 'به‌روزرسانی برنامه',
  updateAllOfficial: 'آپدیت همه رسمی‌ها',
  syncMt5Ea: 'آپدیت اکسپرت',
  rollback: 'برگشت',
  rollbackToTitle: 'برگشت به نسخه v{ver}',
  pinnedSkipAuto: 'پین شده (آپدیت خودکار خاموش)',
  pinCurrentVer: 'پین کردن نسخه فعلی',
  pureMicrokernelDesc: 'MT5TickDesk در حالت میکروکرنل خالص اجرا می‌شود. پخش فایل‌های .ctf، محافظ ۵۳۱۰ و بریج ۶۰ بایتی متاتریدر بدون پلاگین فعال هستند.',
  allLevels: 'همه سطوح',
  allSources: 'همه منابع',
  traceTree: 'درخت ردیابی',
  timeline: 'خط زمانی',
  tracesDir: 'پوشه لاگ‌ها',
  diagnosticZip: 'زیپ عیب‌یابی',
  liveStream: 'پخش زنده',
  recordFullTrace: 'ثبت کامل ردیابی (ذخیره TRACE/DEBUG در JSONL)',
  includeTradesInZip: 'افزودن تریدها به زیپ',
  noTraceMatch: 'هیچ رویدادی با فیلتر شما همخوانی ندارد. رویدادهای Rust، پلاگین‌ها، کلیدهای میانبر و متاتریدر خودکار اینجا نمایش داده می‌شوند.',
  wsTitle: 'فضای کاری، سشن‌ها و نقاط ذخیره خودکار',
  wsChangeFolder: 'تغییر پوشه',
  wsOpenExplorer: 'باز کردن پوشه',
  wsNoActiveSave: '(سشن فعالی انتخاب نشده)',
  wsNewSaveName: 'نام سشن جدید',
  wsFromTemplate: 'از قالب',
  wsBlankDefaults: 'تنظیمات پیش‌فرض',
  wsCreateSave: 'ساخت سشن',
  wsActivate: 'فعال‌سازی',
  wsActive: 'فعال',
  wsAutoSaveInterval: 'بازه ذخیره خودکار (ثانیه، ۰=خاموش)',
  wsKeepBackups: 'نگهداری پشتیبان‌های قبلی (۱ تا ۵۰)',
  wsCheckpoint: 'نقطه ذخیره',
  wsSaveTemplateLabel: 'ذخیره تنظیمات فعلی به عنوان قالب',
  wsSaveTemplateBtn: 'ذخیره قالب',
  wsMiniDockPreset: 'سبک داک کوچک',
  wsRollingHistory: 'تاریخچه پشتیبان‌ها ({count} از {max})',
  wsCreatedSave: 'سشن «{name}» ساخته و فعال شد',
  wsSavedTemplate: 'قالب تنظیمات ذخیره شد (بدون ترید و نشانگر)',
  wsRootUpdated: 'مسیر فضای کاری به‌روزرسانی شد',
  wsScheduleSaved: 'برنامه ذخیره خودکار ثبت شد',
  wsCheckpointSaved: 'نقطه ذخیره {id} ثبت شد',
  wsRestoredBackup: 'پشتیبان {id} بازیابی شد',
  wsDockStyleSet: 'سبک داک کوچک روی «{id}» تنظیم شد',
  studioWorkspace: 'فضای کاری',
  studioPluginSettings: 'تنظیمات پلاگین‌ها',
  studioNoPluginSettings: 'پلاگینی با تنظیمات فعال نیست.',
  studioCoreEngine: 'موتور اصلی پخش',
  studioOpenCtf: 'باز کردن فایل .ctf',
  studioSymbol: 'نماد',
  studioNone: 'ندارد',
  studioChartClock: 'ساعت چارت',
  studioTicksEmitted: 'تیک‌های ارسال‌شده',
  studioClamps5310: 'محدودسازی ۵۳۱۰',
  studioOpenChartMt5: 'باز کردن چارت اضافه در متاتریدر:',
  studioBridgeMailbox: 'صندوق پیام Common/Files متاتریدر',
  studioTzTitle: 'منطقه زمانی و ساعت چارت',
  studioTzPreset: 'پیش‌تنظیم منطقه زمانی',
  studioOffsetMin: 'اختلاف (دقیقه)',
  studioWindowBehavior: 'رفتار نوار کنترل و پنجره',
  studioAnchorTitle: 'چسباندن نوار کنترل به پنجره متاتریدر (Win32 Item 16)',
  studioAnchorDesc: 'نوار کنترل را روی پنجره متاتریدر ۵ نگه می‌دارد بدون اینکه روی سایر برنامه‌ها بیفتد.',
  studioAlwaysOnTop: 'همیشه رو',
  studioAlwaysOnTopDesc: 'وقتی چسباندن به متاتریدر خاموش است، نوار را بالای همه پنجره‌ها نگه می‌دارد.',
  studioDrawerLayout: 'چیدمان کشوی ابزار',
  studioDrawerStacked: 'زیر هم',
  studioDrawerDock: 'کناری (256x420)',
  studioNoExportPlugins: 'هیچ پلاگین خروجی فعال نیست',
  studioOpenPlugins: 'باز کردن پلاگین‌ها',
  studioLight: 'روشن',
  studioDark: 'تیره',
  studioLicenseTitle: 'مجوز و منبع رسمی',
  showFullJournalForm: 'نمایش فرم کامل ثبت معامله',
  tradesOnlyCompact: 'فقط لیست معاملات ثبت‌شده (اندازه کوچک)',
  enableJournalHint: 'برای ثبت معامله، پلاگین Blind Quick-Journal را از تنظیمات -> پلاگین‌ها فعال کنید.',
  helpPlayStep: 'پخش/توقف (Space) و گام بعدی (.)',
  helpJumpSlot: 'پرش به ساعت سشن',
  helpSpeedSlider: 'اسلایدر سرعت (زمان در برابر تیک/ثانیه)',
  helpMarkLine: 'خط عمودی با مخفی‌سازی خودکار',
  helpJournalBtn: 'پنجره مستقل ثبت سریع معامله',
  helpSaveBtn: 'ثبت نقطه ذخیره پوشه سشن',
  helpPinBtn: 'چسباندن روی MT5 (کلیک‌راست: همیشه رو)',
  helpTzNews: 'تغییر منطقه زمانی / باز کردن اخبار',
  helpSlidersBtn: 'تنظیمات، منطقه زمانی، پلاگین‌ها، لاگ‌ها',
  helpHomeFolder: 'تغییر نماد، تاریخ یا فایل .ctf',
  backToBacktest: 'بازگشت به بکتست',
  loadingWarmup: 'در حال بارگذاری...',
  confirmLeaveTitle: 'خروج از بکتست فعال؟',
  confirmLeaveDesc: 'پخش فعلی متوقف می‌شود تا بتوانید سشن دیگری انتخاب کنید؛ یا می‌توانید به نوار کنترل برگردید.',
  leaveToHome: 'خروج به صفحه اول',
  stayInBacktest: 'ماندن',
  switchOrEndSession: 'تغییر یا پایان سشن',
  switchOrEndSessionDesc: 'برای باز کردن فایل .ctf جدید یا سشن ذخیره‌شده دیگر به صفحه اول بروید.',
  leaveBtnShort: 'خروج؟',
  autoLaunchHint: 'اجرای خودکار: با انداختن اکسپرت MT5TickDesk روی چارت متاتریدر (با تیک Allow DLL imports)، این برنامه به‌طور خودکار باز می‌شود.',
  tzDesc: 'زمان خام UTC تیک‌ها را به ساعت کندل‌های متاتریدر و نوار کنترل تبدیل می‌کند (تحت محافظ ۵۳۱۰).',
  drawerLayoutDesc: 'چیدمان کشوی پایین یا نوار کناری کوچک را انتخاب کنید.',
  exportEmptyDesc: 'برای ساخت گزارش HTML، CSV، Markdown یا JSON، پلاگین Export Center را از بخش پلاگین‌ها فعال کنید.',
  licenseDesc: 'استفاده از هسته اصلی فقط برای مصرف شخصی و غیرتجاری مجاز است. بروکرها، پراپ‌ها، شرکت‌ها و اینفلوئنسرها اجازه استفاده تبلیغاتی، فروش یا میزبانی مجدد ندارند. تنها راه مجاز معرفی، لینک مستقیم ریپوی رسمی گیت‌هاب است:',
  searchPluginsPlaceholder: 'جستجوی پلاگین یا دسترسی...',
  enabledOfTotal: '{enabled} فعال از {total}',
  noPluginsInstalled: 'هیچ پلاگینی نصب نشده است',
  installPluginFolder: 'نصب پوشه پلاگین',
  installMtdplug: 'نصب فایل .mtdplug',
  fromGithub: 'از گیت‌هاب',
  folderBtn: 'پوشه',
  openSettingsBtn: 'باز کردن تنظیمات',
  reloadBtn: 'بارگذاری مجدد',
  uninstallBtn: 'حذف نصب',
  perSaveVisibility: 'ماتریس نمایش در این سشن',
  providesServices: 'سرویس‌های ارائه‌شده',
  injectedDeps: 'وابستگی‌ها (DAG)',
  capabilitiesPerms: 'دسترسی‌ها و مجوزها',
  consoleOutput: 'خروجی کنسول',
  clearConsole: 'پاک کردن کنسول',
  noConsoleLogs: 'لاگی ثبت نشده است.',
  selectPluginInspect: 'یک پلاگین را انتخاب کنید تا دسترسی‌ها، مصرف حافظه و لاگ آن نمایش داده شود.',
  howToUse: 'نحوه استفاده:',
  noneLabel: 'ندارد',
  noDrawerPlugins: 'هیچ پلاگین کشویی فعال نیست. هسته ری‌پلی مستقل کار می‌کند و می‌توانید پلاگین ژورنال یا اخبار را فعال کنید.',
  inFlightWarmup: 'در حال بارگذاری کندل‌های تاریخچه ({count} دسته)',
};

export type I18nKey = keyof typeof EN;

const BUILTIN_LANGS: LanguageOption[] = [
  { code: 'en', name: 'English', nativeName: 'English', dir: 'ltr' },
  { code: 'fa', name: 'Persian', nativeName: 'فارسی', dir: 'rtl' },
];

// Merged dynamic dictionaries supplied by enabled plugins & standalone language packs
let appDictByLang: Record<string, Record<string, string>> = {};
let pluginMetaByLang: Record<string, Record<string, PluginLocaleMeta>> = {};
let pluginStringsByLang: Record<string, Record<string, Record<string, string>>> = {};
let localeDirs: Record<string, 'ltr' | 'rtl'> = { en: 'ltr', fa: 'rtl' };

function normLang(lang: string | undefined): string {
  return (lang || 'en').trim().toLowerCase() || 'en';
}

function mergeMeta(base: PluginLocaleMeta | undefined, over: PluginLocaleMeta): PluginLocaleMeta {
  return {
    name: over.name ?? base?.name,
    description: over.description ?? base?.description,
    summary: over.summary ?? base?.summary,
    usageGuide: over.usageGuide ?? base?.usageGuide,
    widgets: { ...(base?.widgets ?? {}), ...(over.widgets ?? {}) },
    commands: { ...(base?.commands ?? {}), ...(over.commands ?? {}) },
  };
}

export function registerPluginLocales(plugins: PluginSummaryDto[]): void {
  const nextApp: Record<string, Record<string, string>> = {};
  const nextMeta: Record<string, Record<string, PluginLocaleMeta>> = {};
  const nextStrings: Record<string, Record<string, Record<string, string>>> = {};
  const nextDirs: Record<string, 'ltr' | 'rtl'> = { en: 'ltr', fa: 'rtl' };

  // Pass 1: Language-pack plugins (`contributes.locales`, `bundle.app`, `bundle.plugins`)
  for (const p of plugins) {
    if (!p.enabled) continue;
    for (const loc of p.contributes.locales ?? []) {
      const code = normLang(loc.code);
      nextDirs[code] = loc.dir === 'rtl' ? 'rtl' : 'ltr';
    }
    for (const [rawCode, bundle] of Object.entries(p.locales ?? {})) {
      const code = normLang(rawCode);
      if (bundle.app && typeof bundle.app === 'object') {
        nextApp[code] = { ...(nextApp[code] ?? {}), ...bundle.app };
      }
      if (bundle.plugins && typeof bundle.plugins === 'object') {
        nextMeta[code] = nextMeta[code] ?? {};
        nextStrings[code] = nextStrings[code] ?? {};
        for (const [targetId, entry] of Object.entries(bundle.plugins)) {
          if (entry.meta) {
            nextMeta[code][targetId] = mergeMeta(nextMeta[code][targetId], entry.meta);
          }
          if (entry.strings) {
            nextStrings[code][targetId] = {
              ...(nextStrings[code][targetId] ?? {}),
              ...entry.strings,
            };
          }
        }
      }
    }
  }

  // Pass 2: Each plugin's own `locales/<lang>.json` (wins over third-party overrides!)
  for (const p of plugins) {
    if (!p.enabled) continue;
    for (const [rawCode, bundle] of Object.entries(p.locales ?? {})) {
      const code = normLang(rawCode);
      if (bundle.meta) {
        nextMeta[code] = nextMeta[code] ?? {};
        nextMeta[code][p.id] = mergeMeta(nextMeta[code][p.id], bundle.meta);
      }
      if (bundle.strings) {
        nextStrings[code] = nextStrings[code] ?? {};
        nextStrings[code][p.id] = {
          ...(nextStrings[code][p.id] ?? {}),
          ...bundle.strings,
        };
      }
    }
  }

  appDictByLang = nextApp;
  pluginMetaByLang = nextMeta;
  pluginStringsByLang = nextStrings;
  localeDirs = nextDirs;
}

export function getAvailableLanguages(plugins: PluginSummaryDto[]): LanguageOption[] {
  const map = new Map<string, LanguageOption>();
  for (const b of BUILTIN_LANGS) map.set(b.code, b);
  for (const p of plugins) {
    if (!p.enabled) continue;
    for (const loc of p.contributes.locales ?? []) {
      const code = normLang(loc.code);
      if (!map.has(code)) {
        map.set(code, {
          code,
          name: loc.name,
          nativeName: loc.nativeName,
          dir: loc.dir === 'rtl' ? 'rtl' : 'ltr',
          sourcePluginId: p.id,
        });
      }
    }
  }
  return Array.from(map.values());
}

export function resolveLocaleDir(lang: AppLang, plugins?: PluginSummaryDto[]): 'ltr' | 'rtl' {
  const code = normLang(lang);
  if (plugins) {
    for (const p of plugins) {
      if (!p.enabled) continue;
      const found = (p.contributes.locales ?? []).find((l) => normLang(l.code) === code);
      if (found) return found.dir === 'rtl' ? 'rtl' : 'ltr';
    }
  }
  if (localeDirs[code]) return localeDirs[code];
  const base = code.split('-')[0];
  return base === 'fa' || base === 'ar' || base === 'he' || base === 'ur' ? 'rtl' : 'ltr';
}

export function t(
  lang: AppLang,
  key: I18nKey,
  vars?: Record<string, string | number>
): string {
  const code = normLang(lang);
  const base = code.split('-')[0];
  const pack = appDictByLang[code] ?? appDictByLang[base];
  let out =
    pack && typeof pack[key] === 'string' && pack[key].length > 0
      ? pack[key]
      : base === 'fa'
        ? FA[key] ?? EN[key]
        : EN[key];
  if (vars) {
    for (const [k, v] of Object.entries(vars)) {
      out = out.replace(new RegExp(`\\{${k}\\}`, 'g'), String(v));
    }
  }
  return out;
}

export function getPluginStrings(lang: AppLang, pluginId: string): Record<string, string> {
  const code = normLang(lang);
  const base = code.split('-')[0];
  return pluginStringsByLang[code]?.[pluginId] ?? pluginStringsByLang[base]?.[pluginId] ?? {};
}

export function trPlugin(lang: AppLang, pluginId: string, text: string | undefined): string {
  if (!text) return text ?? '';
  const code = normLang(lang);
  const base = code.split('-')[0];
  if (code === 'en' && !pluginStringsByLang['en']?.[pluginId]) return text;
  const dict = pluginStringsByLang[code]?.[pluginId] ?? pluginStringsByLang[base]?.[pluginId];
  if (!dict) return text;
  if (Object.prototype.hasOwnProperty.call(dict, text)) return dict[text];
  // Match compact counter labels like "Snap (3)" -> "<Snap> (3)"
  const countMatch = /^([^(]+?)\s*\((\d+)\)$/.exec(text);
  if (countMatch) {
    const stem = countMatch[1].trim();
    if (Object.prototype.hasOwnProperty.call(dict, stem)) {
      return `${dict[stem]} (${countMatch[2]})`;
    }
  }
  // Match jump button labels like "Next 12:00", "Next 12:00 (+1d)", or "Next 12:00+1"
  const nextMatch = /^Next\s+(\d{1,2}:\d{2}(?:\s*\(\+1d\)|\+\d+)?)$/.exec(text);
  if (nextMatch && Object.prototype.hasOwnProperty.call(dict, 'Next')) {
    return `${dict['Next']} \u2066${nextMatch[1]}\u2069`;
  }
  // Match "Key: T" style chips
  const keyMatch = /^Key:\s*(.+)$/.exec(text);
  if (keyMatch && Object.prototype.hasOwnProperty.call(dict, 'Key')) {
    return `${dict['Key']}: ${keyMatch[1]}`;
  }
  return text;
}

export function trPluginMeta(
  lang: AppLang,
  plugin: Pick<PluginSummaryDto, 'id' | 'name' | 'description' | 'summary' | 'usageGuide'>,
  field: 'name' | 'description' | 'summary' | 'usageGuide'
): string {
  const code = normLang(lang);
  const meta = pluginMetaByLang[code]?.[plugin.id];
  const val = meta?.[field];
  if (val && val.length > 0) return val;
  return (plugin[field] ?? '') as string;
}

export function trWidgetTitle(
  lang: AppLang,
  pluginId: string,
  widgetId: string,
  fallback: string
): string {
  const code = normLang(lang);
  return pluginMetaByLang[code]?.[pluginId]?.widgets?.[widgetId] || fallback;
}

export function applyDocumentLanguage(lang: AppLang, dir?: 'ltr' | 'rtl'): void {
  const code = normLang(lang);
  document.documentElement.lang = code;
  document.documentElement.dir = dir ?? resolveLocaleDir(code);
}
