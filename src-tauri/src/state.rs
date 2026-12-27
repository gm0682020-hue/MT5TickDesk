use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use cleanreplay_bridge::{
    discover_common_files_path, BridgeStatus, HotkeyBinding as BridgeHotkeyBinding, HotkeysConfig,
    InitSymbolPayload, IpcAction, IpcCommand, IpcEventKind, LoadBatchPayload, Mailbox,
    RawMqlTickWire, ResetSymbolPayload,
};
use cleanreplay_core::seams::FsGrantEntry;
use cleanreplay_core::{
    DataProvider, FsAskTokenRegistry, ReplayEngine, ReplaySnapshot, ReplayState,
    SingleFileDataProvider, TickBatch, TzMode,
};
use cleanreplay_core::seams::{
    IanaTimeProjector, TimeProjector, TzModeTimeProjector, UtcTimeProjector,
};
use cleanreplay_plugins::manifest::{ActivationTrigger, Contributes, PluginManifest};
use cleanreplay_plugins::PluginKernel;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::capslock_hook::CapsLockGuardState;
use crate::win32_anchor::SmartZOrderState;
use crate::host_api::AppHostApi;
use crate::trace::EventTracer;
use crate::windows_mgr::SiblingWindowManager;
use crate::workspace::{default_workspace_root, WorkspaceManager};

pub const SNAPSHOT_THROTTLE_MS: u64 = 66; // <= 15 Hz
pub const DEFAULT_DISABLED_PLUGINS: [&str; 3] = [
    "sessions-overlay",
    "chart-snap",
    "theme-calm-dark",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileFilterSpec {
    pub name: String,
    #[serde(default)]
    pub extensions: Vec<String>,
}

pub trait EventEmitter: Send + Sync {
    fn emit_json(&self, event: &str, payload: Value);
}

#[derive(Default)]
pub struct NoopEmitter;

impl EventEmitter for NoopEmitter {
    fn emit_json(&self, _event: &str, _payload: Value) {}
}

pub struct TauriEventEmitter {
    app: tauri::AppHandle,
}

impl TauriEventEmitter {
    pub fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

impl EventEmitter for TauriEventEmitter {
    fn emit_json(&self, event: &str, payload: Value) {
        use tauri::Emitter;
        let _ = self.app.emit(event, payload);
    }
}

pub trait DialogProvider: Send + Sync {
    fn pick_open(&self, title: Option<&str>, filters: &[FileFilterSpec]) -> Option<PathBuf>;
    fn pick_save(
        &self,
        title: Option<&str>,
        default_name: Option<&str>,
        filters: &[FileFilterSpec],
    ) -> Option<PathBuf>;
    fn pick_folder(&self, title: Option<&str>) -> Option<PathBuf>;
}

#[derive(Default)]
pub struct NullDialogProvider;

impl DialogProvider for NullDialogProvider {
    fn pick_open(&self, _title: Option<&str>, _filters: &[FileFilterSpec]) -> Option<PathBuf> {
        None
    }

    fn pick_save(
        &self,
        _title: Option<&str>,
        _default_name: Option<&str>,
        _filters: &[FileFilterSpec],
    ) -> Option<PathBuf> {
        None
    }

    fn pick_folder(&self, _title: Option<&str>) -> Option<PathBuf> {
        None
    }
}

pub struct TauriDialogProvider {
    app: tauri::AppHandle,
}

impl TauriDialogProvider {
    pub fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

impl DialogProvider for TauriDialogProvider {
    fn pick_open(&self, title: Option<&str>, filters: &[FileFilterSpec]) -> Option<PathBuf> {
        use tauri_plugin_dialog::DialogExt;
        let mut builder = self.app.dialog().file();
        if let Some(t) = title {
            builder = builder.set_title(t);
        }
        for f in filters {
            let exts: Vec<&str> = f.extensions.iter().map(String::as_str).collect();
            if !exts.is_empty() {
                builder = builder.add_filter(&f.name, &exts);
            }
        }
        builder.blocking_pick_file().and_then(|p| p.into_path().ok())
    }

    fn pick_save(
        &self,
        title: Option<&str>,
        default_name: Option<&str>,
        filters: &[FileFilterSpec],
    ) -> Option<PathBuf> {
        use tauri_plugin_dialog::DialogExt;
        let mut builder = self.app.dialog().file();
        if let Some(t) = title {
            builder = builder.set_title(t);
        }
        if let Some(name) = default_name {
            builder = builder.set_file_name(name);
        }
        for f in filters {
            let exts: Vec<&str> = f.extensions.iter().map(String::as_str).collect();
            if !exts.is_empty() {
                builder = builder.add_filter(&f.name, &exts);
            }
        }
        builder.blocking_save_file().and_then(|p| p.into_path().ok())
    }

    fn pick_folder(&self, title: Option<&str>) -> Option<PathBuf> {
        use tauri_plugin_dialog::DialogExt;
        let mut builder = self.app.dialog().file();
        if let Some(t) = title {
            builder = builder.set_title(t);
        }
        builder
            .blocking_pick_folder()
            .and_then(|p| p.into_path().ok())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowMode {
    WorkspaceHome,
    FocusBar,
    FocusBarWithDrawer,
    StudioModal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DrawerLayout {
    Stacked,
    Dock,
}

impl Default for DrawerLayout {
    fn default() -> Self {
        Self::Stacked
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowPrefs {
    pub mode: WindowMode,
    pub collapsed: bool,
    pub drawer_layout: DrawerLayout,
    pub anchored: bool,
    pub topmost: bool,
    pub focus_x: Option<i32>,
    pub focus_y: Option<i32>,
}

impl Default for WindowPrefs {
    fn default() -> Self {
        Self {
            mode: WindowMode::WorkspaceHome,
            collapsed: false,
            drawer_layout: DrawerLayout::Stacked,
            anchored: false,
            topmost: false,
            focus_x: None,
            focus_y: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeStatusDto {
    pub status: String,
    pub common_path: Option<String>,
    pub symbol: Option<String>,
    pub chart_ids: Vec<i64>,
    pub m1_bars: Option<u64>,
    pub active_timer_ms: Option<u32>,
    pub last_heartbeat_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginSummaryDto {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: Option<String>,
    pub summary: Option<String>,
    pub usage_guide: Option<String>,
    pub author: Option<String>,
    pub license: Option<String>,
    pub repository: Option<String>,
    pub homepage: Option<String>,
    pub icon: Option<String>,
    pub cover: Option<String>,
    pub variants: Option<HashMap<String, Vec<String>>>,
    pub enabled: bool,
    pub state: String,
    pub css_only: bool,
    pub provides: Vec<String>,
    pub inject: Vec<String>,
    pub permissions: Vec<String>,
    pub activation: Vec<String>,
    pub contributes: Contributes,
    pub theme_css: Option<String>,
    pub widgets: HashMap<String, Value>,
    #[serde(default)]
    pub locales: HashMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PickedPathDto {
    pub token: String,
    pub path: String,
    pub name: String,
}

pub fn now_utc_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn default_app_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            if !appdata.is_empty() {
                return PathBuf::from(appdata).join("CleanReplay");
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            if !home.is_empty() {
                return PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("CleanReplay");
            }
        }
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join("CleanReplay");
            }
        }
        if let Some(home) = std::env::var_os("HOME") {
            if !home.is_empty() {
                return PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("CleanReplay");
            }
        }
    }
    std::env::temp_dir().join("CleanReplay")
}

/// Strictly resolves the runtime plugin directory (`<AppData>/CleanReplay/plugins/` or explicit `--plugins-dir`).
/// NEVER falls back to `official-plugins/` when empty!
pub fn resolve_plugins_dir(args: &[String], app_data_dir: &Path) -> PathBuf {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--plugins-dir" {
            if let Some(val) = iter.next() {
                if !val.trim().is_empty() {
                    return PathBuf::from(val);
                }
            }
        } else if let Some(val) = arg.strip_prefix("--plugins-dir=") {
            if !val.trim().is_empty() {
                return PathBuf::from(val);
            }
        }
    }
    app_data_dir.join("plugins")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub tz_mode: String,
    pub custom_tz_offset_minutes: i16,
    pub last_ctf_path: Option<String>,
    #[serde(default)]
    pub last_ctf_dir: Option<String>,
    pub last_timeframe: String,
    pub last_warmup_days: u32,
    pub journal_x: Option<i32>,
    pub journal_y: Option<i32>,
    pub journal_topmost: bool,
    #[serde(default)]
    pub journal_compact: bool,
    #[serde(default)]
    pub workspace_root: Option<String>,
    #[serde(default = "default_auto_save_sec")]
    pub auto_save_interval_sec: u64,
    #[serde(default = "default_keep_backups")]
    pub keep_backups: usize,
    #[serde(default)]
    pub record_full_trace: bool,
    #[serde(default = "default_dock_style_id")]
    pub dock_style_id: String,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default)]
    pub show_bar_mode_toggle: bool,
    #[serde(default)]
    pub bar_step_at_end: bool,
    #[serde(default = "default_true")]
    pub daily_saves_enabled: bool,
    #[serde(default)]
    pub auto_pause_enabled: bool,
    #[serde(default)]
    pub auto_pause_price: Option<f64>,
    #[serde(default)]
    pub auto_pause_utc_sec: Option<i64>,
    #[serde(default)]
    pub auto_pause_on_high_news: bool,
    #[serde(default)]
    pub last_start_date: Option<String>,
    #[serde(default = "default_true")]
    pub auto_update_official_plugins: bool,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default)]
    pub pinned_plugins: Vec<String>,
}

fn default_language() -> String {
    "en".to_string()
}

fn default_true() -> bool {
    true
}

fn default_auto_save_sec() -> u64 {
    60
}

fn default_keep_backups() -> usize {
    10
}

fn default_dock_style_id() -> String {
    "swiss-crisp".to_string()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            tz_mode: "NY_CLOSE_EET".to_string(),
            custom_tz_offset_minutes: 0,
            last_ctf_path: None,
            last_ctf_dir: None,
            last_timeframe: "M5".to_string(),
            last_warmup_days: 7,
            journal_x: None,
            journal_y: None,
            journal_topmost: false,
            journal_compact: false,
            workspace_root: None,
            auto_save_interval_sec: default_auto_save_sec(),
            keep_backups: default_keep_backups(),
            record_full_trace: true,
            dock_style_id: default_dock_style_id(),
            language: default_language(),
            show_bar_mode_toggle: false,
            bar_step_at_end: false,
            daily_saves_enabled: true,
            auto_pause_enabled: false,
            auto_pause_price: None,
            auto_pause_utc_sec: None,
            auto_pause_on_high_news: false,
            last_start_date: None,
            auto_update_official_plugins: true,
            auto_check_updates: true,
            pinned_plugins: Vec::new(),
        }
    }
}

pub fn build_time_projector(mode_id: &str, custom_offset_minutes: i16) -> Result<Arc<dyn TimeProjector>, String> {
    match mode_id {
        "NY_CLOSE_EET" => Ok(Arc::new(
            TzModeTimeProjector::new(TzMode::NyCloseEet).map_err(|e| e.to_string())?,
        )),
        "AMERICA_NEW_YORK" => Ok(Arc::new(
            TzModeTimeProjector::new(TzMode::AmericaNewYork).map_err(|e| e.to_string())?,
        )),
        "EUROPE_LONDON" => Ok(Arc::new(
            TzModeTimeProjector::new(TzMode::EuropeLondon).map_err(|e| e.to_string())?,
        )),
        "ASIA_TOKYO" => Ok(Arc::new(
            TzModeTimeProjector::new(TzMode::AsiaTokyo).map_err(|e| e.to_string())?,
        )),
        "UTC" => Ok(Arc::new(UtcTimeProjector)),
        "CUSTOM_OFFSET" => {
            let clamped = custom_offset_minutes.clamp(-720, 840);
            Ok(Arc::new(
                TzModeTimeProjector::new(TzMode::CustomOffset(clamped)).map_err(|e| e.to_string())?,
            ))
        }
        other => Ok(Arc::new(
            IanaTimeProjector::new(other, Some(other), 0).map_err(|e| e.to_string())?,
        )),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DynamicHotkeyEntry {
    pub plugin_id: String,
    pub action_id: String,
    pub label: String,
    pub group: String,
    pub key: String,
    #[serde(default)]
    pub allow_in_collapsed: bool,
}

pub const OUTBOX_MAX_RETRIES: u32 = 3;
pub const OUTBOX_ACK_TIMEOUT_MS: u64 = 5_000;
pub const OUTBOX_BULK_ACK_TIMEOUT_MS: u64 = 45_000;

#[derive(Debug, Clone)]
pub struct OutboxEntry {
    pub batch: TickBatch,
    pub epoch: u64,
    pub symbol: String,
    pub sent_at_ms: u64,
    pub attempts: u32,
    pub halted: bool,
}

fn emitted_to_wire(t: &cleanreplay_core::EmittedTick) -> Option<RawMqlTickWire> {
    if !t.bid.is_finite() || !t.ask.is_finite() || t.bid <= 0.0 || t.ask < t.bid || t.chart_ms <= 0 {
        return None;
    }
    let safe_flags = u32::from(t.flags & 0x06).max(0x06);
    Some(RawMqlTickWire::new(
        t.chart_ms.div_euclid(1000),
        t.bid,
        t.ask,
        0.0,
        0,
        t.chart_ms,
        safe_flags,
        0.0,
    ))
}

pub struct SuppressTzGuard<'a>(&'a AtomicBool);
impl<'a> SuppressTzGuard<'a> {
    pub fn acquire(flag: &'a AtomicBool) -> Self {
        flag.store(true, Ordering::SeqCst);
        Self(flag)
    }
}
impl Drop for SuppressTzGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone)]
pub struct PendingTickExtremes {
    pub symbol: String,
    pub digits: u8,
    pub count: usize,
    pub first_utc_sec: i64,
    pub last_utc_sec: i64,
    pub last_chart_ms: i64,
    pub last_bid: f64,
    pub last_ask: f64,
    pub min_bid: f64,
    pub max_bid: f64,
    pub min_ask: f64,
    pub max_ask: f64,
    pub state: ReplayState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutboxFailureInfo {
    pub batch_seq: u64,
    pub count: usize,
    pub attempts: u32,
    pub reason: String,
}

pub struct AppShared {
    /// Serializes replay state transitions with MT5 `ResetSymbol` and `dispatch_batches`
    /// so `replay_step`, `replay_seek_utc`, `apply_timezone`, `open_ctf_file`, and `tick_pump_step`
    /// can never dispatch batches out of order.
    pub replay_io_lock: Mutex<()>,
    pub replay: Mutex<ReplayEngine>,
    pub mailbox: Mutex<Option<Mailbox>>,
    pub outbox: Mutex<VecDeque<OutboxEntry>>,
    pub outbox_halted: AtomicBool,
    pub last_outbox_error: Mutex<Option<OutboxFailureInfo>>,
    pub last_auto_pause_bid: Mutex<Option<f64>>,
    pub common_path: Mutex<Option<PathBuf>>,
    pub logger: Arc<EventTracer>,
    pub settings: Mutex<AppSettings>,
    pub workspace: Mutex<WorkspaceManager>,
    pub windows_mgr: Arc<SiblingWindowManager>,
    pub capslock_guard: CapsLockGuardState,
    pub smart_z_order: SmartZOrderState,
    pub dynamic_hotkeys: Mutex<HashMap<String, DynamicHotkeyEntry>>,
    pub app_handle: Mutex<Option<tauri::AppHandle>>,
    pub icon_cache_dir: PathBuf,
    pub last_auto_save_ms: AtomicU64,
    pub last_dispatched_ms: AtomicI64,
    pub plugin_sync_dirty: AtomicBool,
    pub fs_tokens: FsAskTokenRegistry,
    pub fs_token_owners: Mutex<HashMap<String, String>>,
    pub plugins_dir: PathBuf,
    pub storage_dir: PathBuf,
    pub config_dir: PathBuf,
    pub emitter: Mutex<Arc<dyn EventEmitter>>,
    pub dialog: Mutex<Arc<dyn DialogProvider>>,
    pub manifests: Mutex<HashMap<String, PluginManifest>>,
    pub plugin_dirs: Mutex<HashMap<String, PathBuf>>,
    pub disabled_plugins: Mutex<HashSet<String>>,
    pub active_plugins: Mutex<HashSet<String>>,
    pub suppress_hotkey_sync: AtomicBool,
    pub widgets: Mutex<HashMap<(String, String), Value>>,
    pub registered_commands: Mutex<HashMap<String, String>>,
    pub next_handle: AtomicU64,
    pub active_provider_handle: Mutex<Option<u64>>,
    pub active_projector_handle: Mutex<Option<u64>>,
    pub last_bridge_status: Mutex<BridgeStatus>,
    pub last_replay_state: Mutex<ReplayState>,
    pub last_snapshot_emit_ms: AtomicU64,
    pub last_desktop_hb_ms: AtomicU64,
    pub start_instant: Instant,
    pub hotkeys_cache: Mutex<Vec<BridgeHotkeyBinding>>,
    // Kernel v4 telemetry caches & scene generation tracking (guarantees orphan cleanup on crash/disable/reconnect)
    pub last_viewport: Mutex<Option<Value>>,
    pub last_symbol_spec: Mutex<Option<Value>>,
    pub last_account_info: Mutex<Option<Value>>,
    pub plugin_scene_generations: Mutex<HashMap<String, u64>>,
    pub plugin_scene_cache: Mutex<HashMap<String, Value>>,
    pub pending_tick_extremes: Mutex<Option<PendingTickExtremes>>,
    pub pending_kernel_events: Mutex<VecDeque<(String, Value)>>,
    pub pending_on_session_open: AtomicBool,
    pub pending_scene_repush: AtomicBool,
    pub suppress_tz_plugin_feedback: AtomicBool,
    pub next_scene_generation: AtomicU64,
    pub auto_save_in_flight: AtomicBool,
}

impl AppShared {
    pub fn new(plugins_dir: PathBuf, app_data_dir: PathBuf) -> Self {
        let storage_dir = app_data_dir.join("plugin-storage");
        let icon_cache_dir = app_data_dir.join("icon-cache");
        let config_dir = app_data_dir.clone();
        let logger = EventTracer::new(&app_data_dir);
        let settings = load_app_settings(&config_dir);
        logger.set_record_full_trace(settings.record_full_trace);
        let ws_root = settings
            .workspace_root
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(default_workspace_root);
        let mut ws = WorkspaceManager::new(ws_root);
        ws.set_auto_save(settings.auto_save_interval_sec, settings.keep_backups);
        let windows_mgr = Arc::new(SiblingWindowManager::new());
        let capslock_guard = CapsLockGuardState::default();
        let smart_z_order = SmartZOrderState::default();
        let disabled_plugins = load_disabled_set(&config_dir);
        let fs_tokens = FsAskTokenRegistry::new();
        let fs_token_owners = load_fs_grants(&config_dir, &fs_tokens);

        let mut replay = ReplayEngine::new();
        replay.set_daily_saves_enabled(settings.daily_saves_enabled);
        replay.seed_batch_seq_floor(now_utc_ms().max(1) as u64);
        if let Ok(proj) = build_time_projector(&settings.tz_mode, settings.custom_tz_offset_minutes) {
            let _ = replay.set_time_projector(proj);
        }

        let mut mailbox = None;
        let mut common_path = None;
        if let Some(found) = discover_common_files_path(None) {
            if let Ok(mut mb) = Mailbox::open(&found) {
                mb.sync_for_new_desktop_session();
                logger.log(
                    "INFO",
                    "bridge",
                    format!("Mailbox connected at {}", found.display()),
                    Some(json!({ "next_cmd_seq": mb.next_cmd_seq() })),
                );
                common_path = Some(found);
                mailbox = Some(mb);
            }
        }
        logger.log(
            "INFO",
            "app",
            format!("MT5TickDesk initialized (tz={})", settings.tz_mode),
            Some(json!({ "plugins_dir": plugins_dir.display().to_string() })),
        );

        Self {
            replay_io_lock: Mutex::new(()),
            replay: Mutex::new(replay),
            mailbox: Mutex::new(mailbox),
            outbox: Mutex::new(VecDeque::new()),
            outbox_halted: AtomicBool::new(false),
            last_outbox_error: Mutex::new(None),
            last_auto_pause_bid: Mutex::new(None),
            common_path: Mutex::new(common_path),
            logger,
            settings: Mutex::new(settings),
            workspace: Mutex::new(ws),
            windows_mgr,
            capslock_guard,
            smart_z_order,
            dynamic_hotkeys: Mutex::new(HashMap::new()),
            app_handle: Mutex::new(None),
            icon_cache_dir,
            last_auto_save_ms: AtomicU64::new(0),
            last_dispatched_ms: AtomicI64::new(0),
            plugin_sync_dirty: AtomicBool::new(false),
            fs_tokens,
            fs_token_owners: Mutex::new(fs_token_owners),
            plugins_dir,
            storage_dir,
            config_dir,
            emitter: Mutex::new(Arc::new(NoopEmitter)),
            dialog: Mutex::new(Arc::new(NullDialogProvider)),
            manifests: Mutex::new(HashMap::new()),
            plugin_dirs: Mutex::new(HashMap::new()),
            disabled_plugins: Mutex::new(disabled_plugins),
            active_plugins: Mutex::new(HashSet::new()),
            suppress_hotkey_sync: AtomicBool::new(false),
            widgets: Mutex::new(HashMap::new()),
            registered_commands: Mutex::new(HashMap::new()),
            next_handle: AtomicU64::new(1),
            active_provider_handle: Mutex::new(None),
            active_projector_handle: Mutex::new(None),
            last_bridge_status: Mutex::new(BridgeStatus::Disconnected),
            last_replay_state: Mutex::new(ReplayState::Idle),
            last_snapshot_emit_ms: AtomicU64::new(0),
            last_desktop_hb_ms: AtomicU64::new(0),
            start_instant: Instant::now(),
            hotkeys_cache: Mutex::new(Vec::new()),
            last_viewport: Mutex::new(None),
            last_symbol_spec: Mutex::new(None),
            last_account_info: Mutex::new(None),
            plugin_scene_generations: Mutex::new(HashMap::new()),
            plugin_scene_cache: Mutex::new(HashMap::new()),
            pending_tick_extremes: Mutex::new(None),
            pending_kernel_events: Mutex::new(VecDeque::new()),
            pending_on_session_open: AtomicBool::new(false),
            pending_scene_repush: AtomicBool::new(false),
            suppress_tz_plugin_feedback: AtomicBool::new(false),
            next_scene_generation: AtomicU64::new(1),
            auto_save_in_flight: AtomicBool::new(false),
        }
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.start_instant.elapsed().as_millis() as u64
    }

    pub fn emit_json(&self, event: &str, payload: Value) {
        let emitter = self.emitter.lock().unwrap_or_else(|e| e.into_inner()).clone();
        emitter.emit_json(event, payload);
    }

    pub fn set_emitter(&self, emitter: Arc<dyn EventEmitter>) {
        *self.emitter.lock().unwrap_or_else(|e| e.into_inner()) = emitter;
    }

    pub fn set_dialog_provider(&self, dialog: Arc<dyn DialogProvider>) {
        *self.dialog.lock().unwrap_or_else(|e| e.into_inner()) = dialog;
    }

    pub fn save_app_settings(&self) {
        let s = self.settings.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let path = self.config_dir.join("settings.json");
        if let Ok(bytes) = serde_json::to_vec_pretty(&s) {
            let _ = cleanreplay_core::seams::atomic_write_path(&path, &bytes);
        }
    }

    pub fn mt5_bridge_log_path(&self) -> Option<PathBuf> {
        let common = self.common_path.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
        Some(common.join("CleanReplay").join("mt5_bridge.log"))
    }

    pub fn apply_timezone(&self, mode: &str, custom_offset_minutes: i16) -> Result<AppSettings, String> {
        let clean_mode = match mode.trim() {
            "NY_CLOSE_EET" | "AMERICA_NEW_YORK" | "EUROPE_LONDON" | "ASIA_TOKYO" | "UTC" | "CUSTOM_OFFSET" => mode.trim().to_string(),
            other if !other.is_empty() => other.to_string(),
            _ => "NY_CLOSE_EET".to_string(),
        };
        let clamped_off = custom_offset_minutes.clamp(-720, 840);
        let proj = build_time_projector(&clean_mode, clamped_off)?;
        self.apply_timezone_with_projector(&clean_mode, clamped_off, proj)
    }

    pub fn apply_timezone_with_projector(
        &self,
        clean_mode: &str,
        clamped_off: i16,
        proj: Arc<dyn TimeProjector>,
    ) -> Result<AppSettings, String> {
        let updated = {
            let _io_guard = self.replay_io_lock.lock().unwrap_or_else(|e| e.into_inner());
            let old_proj = self.replay.lock().unwrap_or_else(|e| e.into_inner()).projector();
            let warmup_days = self.settings.lock().unwrap_or_else(|e| e.into_inner()).last_warmup_days.min(60);
            let (cur_opt, sym, was_playing) = {
                let r = self.replay.lock().unwrap_or_else(|e| e.into_inner());
                let snap = r.snapshot();
                (r.get_cursor(), snap.symbol, r.state() == ReplayState::Playing)
            };
            let has_history = cur_opt
                .as_ref()
                .is_some_and(|c| c.tick_in_day > 0 || c.unix_sec > 0);
            if has_history {
                let cur = cur_opt.unwrap();
                let (epoch, reseed_batches) = {
                    let mut r = self.replay.lock().unwrap_or_else(|e| e.into_inner());
                    if r.state() == ReplayState::Disconnected {
                        return Err("cannot re-project timezone while MT5 bridge is disconnected".to_string());
                    }
                    r.set_time_projector(proj).map_err(|e| e.to_string())?;
                    let ep = r.bump_symbol_epoch();
                    match r.rehydrate_to_cursor(&cur, warmup_days) {
                        Ok(bs) => {
                            if was_playing {
                                let _ = r.play();
                            }
                            (ep, bs)
                        }
                        Err(e) => {
                            let _ = r.set_time_projector(old_proj);
                            return Err(e.to_string());
                        }
                    }
                };
                self.outbox.lock().unwrap_or_else(|e| e.into_inner()).clear();
                self.outbox_halted.store(false, Ordering::Release);
                *self.last_outbox_error.lock().unwrap_or_else(|e| e.into_inner()) = None;
                *self.last_auto_pause_bid.lock().unwrap_or_else(|e| e.into_inner()) = None;
                *self.pending_tick_extremes.lock().unwrap_or_else(|e| e.into_inner()) = None;
                self.last_dispatched_ms.store(0, Ordering::SeqCst);
                if let Some(mb) = self.mailbox.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                    let _ = mb.purge_pending_load_batches(Some(epoch));
                }
                if let Some(s) = sym {
                    if let Err(e) = self.send_ipc_command(
                        IpcAction::ResetSymbol,
                        &ResetSymbolPayload {
                            symbol: mt5_symbol_name(&s),
                            epoch: Some(epoch),
                        },
                    ) {
                        let mut r = self.replay.lock().unwrap_or_else(|e| e.into_inner());
                        let _ = r.set_time_projector(old_proj);
                        r.halt(e.clone());
                        return Err(e);
                    }
                }
                if let Err(e) = self.dispatch_batches(&reseed_batches) {
                    let mut r = self.replay.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = r.set_time_projector(old_proj);
                    r.halt(e.clone());
                    self.outbox_halted.store(true, Ordering::Release);
                    return Err(e);
                }
            } else {
                let mut r = self.replay.lock().unwrap_or_else(|e| e.into_inner());
                r.set_time_projector(proj).map_err(|e| e.to_string())?;
            }
            let updated = {
                let mut s = self.settings.lock().unwrap_or_else(|e| e.into_inner());
                s.tz_mode = clean_mode.to_string();
                s.custom_tz_offset_minutes = clamped_off;
                s.clone()
            };
            updated
        };
        self.save_app_settings();
        self.plugin_sync_dirty.store(true, Ordering::Release);
        self.pending_kernel_events.lock().unwrap_or_else(|e| e.into_inner()).push_back((
            "timezone.changed".to_string(),
            json!({
                "mode": updated.tz_mode,
                "customOffsetMinutes": updated.custom_tz_offset_minutes,
            }),
        ));
        self.logger.log(
            "INFO",
            "tz",
            format!("Timezone set to {} (offset={}m)", updated.tz_mode, updated.custom_tz_offset_minutes),
            None,
        );
        self.emit_json("settings:changed", json!(updated));
        self.emit_snapshot_if_due(true);
        Ok(updated)
    }

    pub fn save_disabled_set(&self) {
        let set = self.disabled_plugins.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut sorted: Vec<String> = set.into_iter().collect();
        sorted.sort();
        let path = self.config_dir.join("disabled-plugins.json");
        if let Ok(bytes) = serde_json::to_vec_pretty(&sorted) {
            let _ = cleanreplay_core::seams::atomic_write_path(&path, &bytes);
        }
    }

    pub fn bind_fs_token_owner(&self, token: &str, plugin_id: &str) {
        self.fs_token_owners
            .lock().unwrap_or_else(|e| e.into_inner())
            .insert(token.to_string(), plugin_id.to_string());
    }

    pub fn verify_fs_token_owner(
        &self,
        plugin_id: &str,
        token: &str,
    ) -> Result<(), cleanreplay_plugins::PluginError> {
        // Composite `dirToken::relPath` tokens inherit ownership from the base `dirToken`.
        let base_token = token.split_once("::").map_or(token, |(dir_tok, _)| dir_tok);
        let owners = self.fs_token_owners.lock().unwrap_or_else(|e| e.into_inner());
        match owners.get(base_token) {
            Some(owner) if owner == plugin_id => Ok(()),
            Some(_) => Err(cleanreplay_plugins::PluginError::PermissionDenied {
                plugin_id: plugin_id.to_string(),
                permission: format!("fs:ask token '{base_token}' belongs to another plugin"),
            }),
            None => Err(cleanreplay_plugins::PluginError::PermissionDenied {
                plugin_id: plugin_id.to_string(),
                permission: format!("fs:ask token '{base_token}' has no verified owner"),
            }),
        }
    }

    pub fn save_fs_grants(&self) {
        let grants = self.fs_tokens.export_grants();
        let owners = self.fs_token_owners.lock().unwrap_or_else(|e| e.into_inner());
        let persisted: Vec<PersistedFsGrant> = grants
            .into_iter()
            .map(|entry| PersistedFsGrant {
                owner_plugin_id: owners.get(&entry.token).cloned(),
                entry,
            })
            .collect();
        drop(owners);
        let path = self.config_dir.join("fs-grants.json");
        if let Ok(bytes) = serde_json::to_vec_pretty(&persisted) {
            let _ = cleanreplay_core::seams::atomic_write_path(&path, &bytes);
        }
    }

    pub fn plugin_storage_path(
        &self,
        plugin_id: &str,
        key: &str,
        ext: &str,
    ) -> Result<PathBuf, String> {
        if plugin_id.is_empty()
            || !plugin_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(format!("invalid plugin_id for storage: '{plugin_id}'"));
        }
        let mut hasher = Sha256::new();
        hasher.update(key.as_bytes());
        let digest = hasher.finalize();
        let mut hex = String::with_capacity(64);
        for b in digest {
            use std::fmt::Write;
            let _ = write!(&mut hex, "{b:02x}");
        }
        Ok(self.storage_dir.join(plugin_id).join(format!("{hex}.{ext}")))
    }

    pub fn read_plugin_storage_json(&self, plugin_id: &str, key: &str) -> Option<Value> {
        let path = self.plugin_storage_path(plugin_id, key, "json").ok()?;
        let bytes = fs::read(&path).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub fn set_common_path(&self, path: &Path) -> Result<BridgeStatusDto, String> {
        let mut mb = Mailbox::open(path).map_err(|e| e.to_string())?;
        mb.sync_for_new_desktop_session();
        *self.common_path.lock().unwrap_or_else(|e| e.into_inner()) = Some(path.to_path_buf());
        *self.mailbox.lock().unwrap_or_else(|e| e.into_inner()) = Some(mb);
        Ok(self.bridge_status_dto())
    }

    pub fn bridge_status_dto(&self) -> BridgeStatusDto {
        let common_path = self
            .common_path
            .lock().unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|p| p.display().to_string());
        let mb_guard = self.mailbox.lock().unwrap_or_else(|e| e.into_inner());
        match mb_guard.as_ref() {
            None => BridgeStatusDto {
                status: "Disconnected".to_string(),
                common_path,
                symbol: None,
                chart_ids: Vec::new(),
                m1_bars: None,
                active_timer_ms: None,
                last_heartbeat_ms: None,
            },
            Some(mb) => {
                let st = mb.watchdog_status(now_utc_ms());
                let status_str = match st {
                    BridgeStatus::Connected => "Connected",
                    BridgeStatus::Reconnecting => "Reconnecting",
                    BridgeStatus::Disconnected => "Disconnected",
                };
                let hb = mb.last_heartbeat();
                BridgeStatusDto {
                    status: status_str.to_string(),
                    common_path,
                    symbol: hb.and_then(|h| h.symbol.clone()),
                    chart_ids: hb.map(|h| h.chart_ids.clone()).unwrap_or_default(),
                    m1_bars: hb.map(|h| h.m1_bars),
                    active_timer_ms: hb.map(|h| h.active_timer_ms),
                    last_heartbeat_ms: hb.map(|h| h.ts_utc_ms),
                }
            }
        }
    }

    pub fn send_ipc_command<T: Serialize>(&self, action: IpcAction, payload: &T) -> Result<u64, String> {
        let mut guard = self.mailbox.lock().unwrap_or_else(|e| e.into_inner());
        let Some(mb) = guard.as_mut() else {
            return Ok(0);
        };
        let cmd = IpcCommand::with_typed_payload(0, now_utc_ms(), action, payload)
            .map_err(|e| e.to_string())?;
        mb.write_command(cmd).map_err(|e| e.to_string())
    }

    pub fn notify_mt5_init_symbol(&self, symbol: &str, digits: u8) -> Result<(), String> {
        let mt5_sym = mt5_symbol_name(symbol);
        let point = 10f64.powi(-(digits as i32));
        // Strictly advance desktop symbol_epoch and batch_seq above MT5's live state.json floor
        // so restarting the desktop app while MT5 stays open never triggers `stale epoch X < Y`.
        let (hb_epoch_floor, hb_batch_floor) = {
            let mut mb_guard = self.mailbox.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(mb) = mb_guard.as_mut() {
                let _ = mb.read_heartbeat();
                let hb = mb.last_heartbeat();
                (
                    hb.and_then(|h| h.current_epoch).unwrap_or(0).saturating_add(1),
                    hb.and_then(|h| h.last_applied_batch_seq).unwrap_or(0).saturating_add(1),
                )
            } else {
                (0, 0)
            }
        };
        let epoch = {
            let mut r = self.replay.lock().unwrap_or_else(|e| e.into_inner());
            if hb_epoch_floor > 0 {
                r.seed_symbol_epoch_floor(hb_epoch_floor);
            }
            if hb_batch_floor > 0 {
                r.seed_batch_seq_floor(hb_batch_floor);
            }
            r.symbol_epoch()
        };
        let payload = InitSymbolPayload {
            symbol: mt5_sym.clone(),
            digits: u32::from(digits),
            point,
            tick_size: point,
            spread_mode: Some("float".to_string()),
            group: Some("MT5TickDesk".to_string()),
        };
        let _ = self.send_ipc_command(IpcAction::InitSymbol, &payload)?;
        let _ = self.send_ipc_command(
            IpcAction::ResetSymbol,
            &ResetSymbolPayload {
                symbol: mt5_sym.clone(),
                epoch: Some(epoch),
            },
        )?;
        self.last_dispatched_ms.store(0, Ordering::SeqCst);
        self.logger.log(
            "INFO",
            "bridge",
            format!("init_symbol + reset_symbol -> {mt5_sym} (digits={digits}, epoch={epoch})"),
            None,
        );
        Ok(())
    }

    pub fn record_step_extremes(&self, batches: &[TickBatch], snap: &ReplaySnapshot) {
        if batches.is_empty() {
            return;
        }
        let mut batch_count = 0usize;
        let mut first_utc = 0i64;
        let mut last_tick_utc = 0i64;
        let mut last_tick_chart_ms = 0i64;
        let mut last_tick_bid = 0.0f64;
        let mut last_tick_ask = 0.0f64;
        let mut min_bid = f64::INFINITY;
        let mut max_bid = f64::NEG_INFINITY;
        let mut min_ask = f64::INFINITY;
        let mut max_ask = f64::NEG_INFINITY;
        for b in batches {
            for t in &b.ticks {
                if batch_count == 0 {
                    first_utc = i64::from(t.utc_sec);
                }
                last_tick_utc = i64::from(t.utc_sec);
                last_tick_chart_ms = t.chart_ms;
                last_tick_bid = t.bid;
                let ask = if t.ask >= t.bid { t.ask } else { t.bid };
                last_tick_ask = ask;
                if t.bid < min_bid { min_bid = t.bid; }
                if t.bid > max_bid { max_bid = t.bid; }
                if ask < min_ask { min_ask = ask; }
                if ask > max_ask { max_ask = ask; }
                batch_count += 1;
            }
        }
        if batch_count == 0 {
            return;
        }
        let sym_now = snap.symbol.clone().unwrap_or_default();
        let mut pend = self.pending_tick_extremes.lock().unwrap_or_else(|e| e.into_inner());
        match pend.as_mut() {
            Some(acc) if acc.symbol == sym_now => {
                acc.count += batch_count;
                acc.last_utc_sec = last_tick_utc;
                acc.last_chart_ms = last_tick_chart_ms;
                acc.last_bid = last_tick_bid;
                acc.last_ask = last_tick_ask;
                if min_bid < acc.min_bid { acc.min_bid = min_bid; }
                if max_bid > acc.max_bid { acc.max_bid = max_bid; }
                if min_ask < acc.min_ask { acc.min_ask = min_ask; }
                if max_ask > acc.max_ask { acc.max_ask = max_ask; }
                acc.state = snap.state;
            }
            _ => {
                *pend = Some(PendingTickExtremes {
                    symbol: sym_now,
                    digits: snap.digits,
                    count: batch_count,
                    first_utc_sec: first_utc,
                    last_utc_sec: last_tick_utc,
                    last_chart_ms: last_tick_chart_ms,
                    last_bid: last_tick_bid,
                    last_ask: last_tick_ask,
                    min_bid,
                    max_bid,
                    min_ask,
                    max_ask,
                    state: snap.state,
                });
            }
        }
    }

    pub fn dispatch_batches(&self, batches: &[TickBatch]) -> Result<(), String> {
        self.dispatch_batches_detailed(batches)
            .map_err(|(_seq, msg)| msg)
    }

    pub fn dispatch_batches_detailed(&self, batches: &[TickBatch]) -> Result<(), (u64, String)> {
        if batches.is_empty() {
            return Ok(());
        }

        let (symbol, epoch) = {
            let r = self.replay.lock().unwrap_or_else(|e| e.into_inner());
            let s = r.snapshot();
            (s.symbol.unwrap_or_else(|| "SYMBOL".to_string()), r.symbol_epoch())
        };
        let mt5_sym = mt5_symbol_name(&symbol);

        let mut mb_guard = self.mailbox.lock().unwrap_or_else(|e| e.into_inner());
        match mb_guard.as_mut() {
            Some(mb) => {
                for batch in batches {
                    let mut wire = Vec::with_capacity(batch.ticks.len());
                    for t in &batch.ticks {
                        let w = emitted_to_wire(t).ok_or_else(|| {
                            (
                                batch.batch_seq,
                                format!("invalid wire quote at utc={} bid={} ask={}", t.utc_sec, t.bid, t.ask),
                            )
                        })?;
                        wire.push(w);
                    }
                    let first_ms = wire.first().map(|t| t.time_msc).unwrap_or(0);
                    let last_ms = wire.last().map(|t| t.time_msc).unwrap_or(0);
                    let prev_ms = self.last_dispatched_ms.load(Ordering::Relaxed);
                    if prev_ms > 0 && first_ms > 0 && first_ms < prev_ms {
                        self.logger.log(
                            "WARN",
                            "bridge",
                            format!(
                                "Out-of-order batch detected before dispatch: seq={} bulk={} first_ms={} < prev_ms={}",
                                batch.batch_seq, batch.bulk, first_ms, prev_ms
                            ),
                            Some(json!({ "symbol": mt5_sym, "count": wire.len() })),
                        );
                    }
                    if last_ms > prev_ms {
                        self.last_dispatched_ms.store(last_ms, Ordering::Relaxed);
                    }
                    let rel_file = mb
                        .write_batch_attempt(epoch, batch.batch_seq, 1, &wire)
                        .map_err(|e| (batch.batch_seq, e.to_string()))?;
                    let cmd = IpcCommand::with_typed_payload(
                        0,
                        now_utc_ms(),
                        IpcAction::LoadBatch,
                        &LoadBatchPayload {
                            symbol: mt5_sym.clone(),
                            batch_file: rel_file,
                            seq: batch.batch_seq,
                            bulk: batch.bulk,
                            epoch: Some(epoch),
                            attempt: Some(1),
                        },
                    )
                    .map_err(|e| (batch.batch_seq, e.to_string()))?;
                    mb.write_command(cmd)
                        .map_err(|e| (batch.batch_seq, e.to_string()))?;
                    let now_ms = self.elapsed_ms();
                    let mut ob = self.outbox.lock().unwrap_or_else(|e| e.into_inner());
                    if !ob.iter().any(|e| e.batch.batch_seq == batch.batch_seq && e.epoch == epoch) {
                        ob.push_back(OutboxEntry {
                            batch: batch.clone(),
                            epoch,
                            symbol: mt5_sym.clone(),
                            sent_at_ms: now_ms,
                            attempts: 1,
                            halted: false,
                        });
                    }
                }
                drop(mb_guard);
            }
            None => {
                drop(mb_guard);
                let mut r = self.replay.lock().unwrap_or_else(|e| e.into_inner());
                for batch in batches {
                    let _ = r.ack_batch_partial(epoch, batch.batch_seq, batch.ticks.len());
                }
            }
        }
        Ok(())
    }

    pub fn resend_outbox_entry(&self, entry: &OutboxEntry) -> Result<(), String> {
        let mut mb_guard = self.mailbox.lock().unwrap_or_else(|e| e.into_inner());
        let Some(mb) = mb_guard.as_mut() else {
            return Err("MT5 mailbox not connected".to_string());
        };
        let mut wire = Vec::with_capacity(entry.batch.ticks.len());
        for t in &entry.batch.ticks {
            let w = emitted_to_wire(t).ok_or_else(|| {
                format!("invalid wire quote on resend seq={}", entry.batch.batch_seq)
            })?;
            wire.push(w);
        }
        let rel_file = mb
            .write_batch_attempt(entry.epoch, entry.batch.batch_seq, entry.attempts, &wire)
            .map_err(|e| e.to_string())?;
        let cmd = IpcCommand::with_typed_payload(
            0,
            now_utc_ms(),
            IpcAction::LoadBatch,
            &LoadBatchPayload {
                symbol: entry.symbol.clone(),
                batch_file: rel_file,
                seq: entry.batch.batch_seq,
                bulk: entry.batch.bulk,
                epoch: Some(entry.epoch),
                attempt: Some(entry.attempts),
            },
        )
        .map_err(|e| e.to_string())?;
        mb.write_command(cmd).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn retry_failed_outbox(&self) -> Result<usize, String> {
        let _io_guard = self.replay_io_lock.lock().unwrap_or_else(|e| e.into_inner());
        let has_mb = self.mailbox.lock().unwrap_or_else(|e| e.into_inner()).is_some();
        if has_mb && *self.last_bridge_status.lock().unwrap_or_else(|e| e.into_inner()) != BridgeStatus::Connected {
            return Err("MT5 bridge is not connected; reconnect MT5 before retrying.".to_string());
        }
        let pending: Vec<OutboxEntry> = {
            let ob = self.outbox.lock().unwrap_or_else(|e| e.into_inner());
            ob.iter().cloned().collect()
        };
        if pending.is_empty() {
            self.outbox_halted.store(false, Ordering::Release);
            *self.last_outbox_error.lock().unwrap_or_else(|e| e.into_inner()) = None;
            self.replay.lock().unwrap_or_else(|e| e.into_inner()).clear_halt();
            return Ok(0);
        }
        let now_ms = self.elapsed_ms();
        let mut retried = 0usize;
        let mut updated_attempts: Vec<(u64, u64, u32)> = Vec::new();
        for mut entry in pending {
            let next_attempt = entry.attempts.saturating_add(1);
            entry.attempts = next_attempt;
            self.resend_outbox_entry(&entry)?;
            updated_attempts.push((entry.epoch, entry.batch.batch_seq, next_attempt));
            retried += 1;
        }
        {
            let mut ob = self.outbox.lock().unwrap_or_else(|e| e.into_inner());
            for (ep, seq, next_attempt) in updated_attempts {
                if let Some(live) = ob
                    .iter_mut()
                    .find(|e| e.epoch == ep && e.batch.batch_seq == seq)
                {
                    live.attempts = next_attempt;
                    live.sent_at_ms = now_ms;
                    live.halted = false;
                }
            }
        }
        self.outbox_halted.store(false, Ordering::Release);
        self.replay.lock().unwrap_or_else(|e| e.into_inner()).clear_halt();
        *self.last_outbox_error.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.emit_json("replay:outbox_error", Value::Null);
        Ok(retried)
    }

    pub fn record_outbox_failure_and_pause(&self, batch_seq: u64, count: usize, attempts: u32, reason: String) {
        self.outbox_halted.store(true, Ordering::Release);
        {
            let mut ob = self.outbox.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(entry) = ob.iter_mut().find(|e| e.batch.batch_seq == batch_seq) {
                if entry.halted {
                    return; // Already reported & paused; do not spam at 50 Hz
                }
                entry.halted = true;
            }
        }
        {
            let mut r = self.replay.lock().unwrap_or_else(|e| e.into_inner());
            r.halt(reason.clone());
        }
        let info = OutboxFailureInfo {
            batch_seq,
            count,
            attempts,
            reason: reason.clone(),
        };
        *self.last_outbox_error.lock().unwrap_or_else(|e| e.into_inner()) = Some(info.clone());
        self.logger.log("ERROR", "bridge", format!("Outbox paused on batch {batch_seq}: {reason}"), Some(json!(info)));
        self.emit_json("replay:outbox_error", json!(info));
        self.emit_json("toast:notice", json!({
            "pluginId": null,
            "text": format!("Playback paused: MT5 failed batch #{batch_seq} ({reason}). Click Retry to resume."),
        }));
    }

    pub fn open_ctf_file(&self, path: &Path) -> Result<ReplaySnapshot, String> {
        let snap = {
            let _io_guard = self.replay_io_lock.lock().unwrap_or_else(|e| e.into_inner());
            self.open_ctf_file_unlocked(path)?
        };
        self.emit_snapshot_if_due(true);
        Ok(snap)
    }

    pub(crate) fn open_ctf_file_unlocked(&self, path: &Path) -> Result<ReplaySnapshot, String> {
        let provider = SingleFileDataProvider::open(path).map_err(|e| e.to_string())?;
        let sym = provider.symbol().to_string();
        let digits = provider.digits();
        let provider_arc: Arc<dyn DataProvider> = Arc::new(provider);
        let has_mailbox = self.mailbox.lock().unwrap_or_else(|e| e.into_inner()).is_some();
        let bridge_connected = *self.last_bridge_status.lock().unwrap_or_else(|e| e.into_inner()) == BridgeStatus::Connected;

        self.outbox.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.outbox_halted.store(false, Ordering::Release);
        *self.last_outbox_error.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *self.last_auto_pause_bid.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *self.pending_tick_extremes.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if let Some(mb) = self.mailbox.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = mb.purge_pending_load_batches(None);
        }

        let snap = {
            let mut r = self.replay.lock().unwrap_or_else(|e| e.into_inner());
            r.open_source(provider_arc).map_err(|e| e.to_string())?;
            if has_mailbox && !bridge_connected {
                r.on_bridge_heartbeat(false);
            }
            r.snapshot()
        };
        let _ = self.notify_mt5_init_symbol(&sym, digits);
        Ok(snap)
    }

    /// Emits `replay:tick_snapshot` at `<= 15 Hz` (`>= 66 ms`), or immediately when `force == true`.
    pub fn emit_snapshot_if_due(&self, force: bool) -> bool {
        let now = self.elapsed_ms();
        let last = self.last_snapshot_emit_ms.load(Ordering::Relaxed);
        if !force && now.saturating_sub(last) < SNAPSHOT_THROTTLE_MS {
            return false;
        }
        let (snap, throttled_batch) = {
            let mut r = self.replay.lock().unwrap_or_else(|e| e.into_inner());
            let s = r.snapshot();
            let batch_snap = r.take_throttled_snapshot(now, force);
            (s, batch_snap)
        };
        if !force && throttled_batch.is_none() && snap.state != ReplayState::Playing {
            return false;
        }

        self.last_snapshot_emit_ms.store(now, Ordering::Relaxed);
        let payload = if let Some(b) = throttled_batch {
            json!({
                "symbol": b.symbol,
                "digits": b.digits,
                "count": b.count,
                "first_utc_sec": b.first_utc_sec,
                "last_utc_sec": b.last_utc_sec,
                "last_chart_ms": b.last_chart_ms,
                "last_bid": b.last_bid,
                "last_ask": b.last_ask,
                "state": snap.state,
                "speed": snap.speed,
                "speed_mode": snap.speed_mode,
                "speed_value": snap.speed_value,
                "total_ticks_emitted": snap.total_ticks_emitted,
                "clamped_5310_count": snap.clamped_5310_count,
            })
        } else {
            json!({
                "symbol": snap.symbol,
                "digits": snap.digits,
                "count": 0,
                "first_utc_sec": snap.utc_sec,
                "last_utc_sec": snap.utc_sec,
                "last_chart_ms": snap.chart_ms,
                "last_bid": snap.bid.unwrap_or(0.0),
                "last_ask": snap.ask.unwrap_or(0.0),
                "state": snap.state,
                "speed": snap.speed,
                "speed_mode": snap.speed_mode,
                "speed_value": snap.speed_value,
                "total_ticks_emitted": snap.total_ticks_emitted,
                "clamped_5310_count": snap.clamped_5310_count,
            })
        };

        self.emit_json("replay:tick_snapshot", payload);
        true
    }

    pub fn set_hotkeys_sync(&self, bindings: Vec<BridgeHotkeyBinding>) -> Result<(), String> {
        *self.hotkeys_cache.lock().unwrap_or_else(|e| e.into_inner()) = bindings.clone();
        let mut guard = self.mailbox.lock().unwrap_or_else(|e| e.into_inner());
        let Some(mb) = guard.as_mut() else {
            return Ok(());
        };
        let cfg = HotkeysConfig::new(now_utc_ms(), bindings.clone());
        mb.write_hotkeys(&cfg).map_err(|e| e.to_string())?;
        let cmd = IpcCommand::with_typed_payload(
            0,
            now_utc_ms(),
            IpcAction::SetHotkeys,
            &cleanreplay_bridge::SetHotkeysPayload { bindings },
        )
        .map_err(|e| e.to_string())?;
        mb.write_command(cmd).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Builds merged MT5 hotkey bindings from active plugins' `contributes.commands`
    /// (`defaultHotkey`) overlaid with any active plugin's `bridgeBindings` storage overrides.
    pub fn build_hotkeys_for_plugins(&self, active_ids: &[String]) -> Vec<BridgeHotkeyBinding> {
        let manifests = self.manifests.lock().unwrap_or_else(|e| e.into_inner());
        let mut ordered_ids: Vec<String> = Vec::new();
        let mut by_command: BTreeMap<String, BridgeHotkeyBinding> = BTreeMap::new();

        // 1. Base bindings from active plugins' manifest `contributes.commands`
        for pid in active_ids {
            if let Some(m) = manifests.get(pid) {
                for cmd in &m.contributes.commands {
                    if let Some(ref hk) = cmd.default_hotkey {
                        if let Some(binding) = parse_hotkey_combo(hk, &cmd.id) {
                            if !by_command.contains_key(&binding.command_id) {
                                ordered_ids.push(binding.command_id.clone());
                            }
                            by_command.insert(binding.command_id.clone(), binding);
                        }
                    }
                }
            }
        }
        drop(manifests);

        // 2. Overlay dynamic plugin-registered hotkeys (`ctx.hotkeys.register`); empty key explicitly clears manifest default!
        {
            let dyn_hk = self.dynamic_hotkeys.lock().unwrap_or_else(|e| e.into_inner());
            let mut dyn_entries: Vec<&DynamicHotkeyEntry> = dyn_hk.values().collect();
            dyn_entries.sort_by(|a, b| a.action_id.cmp(&b.action_id));
            for entry in dyn_entries {
                if !active_ids.contains(&entry.plugin_id) {
                    continue;
                }
                if entry.key.trim().is_empty() {
                    by_command.remove(&entry.action_id);
                    continue;
                }
                if let Some(binding) = parse_hotkey_combo(&entry.key, &entry.action_id) {
                    if !by_command.contains_key(&binding.command_id) {
                        ordered_ids.push(binding.command_id.clone());
                    }
                    by_command.insert(binding.command_id.clone(), binding);
                }
            }
        }

        // 3. Overlay `bridgeBindings` from active plugins' storage (e.g., hotkey-profiles)
        for pid in active_ids {
            if let Some(Value::Array(arr)) = self.read_plugin_storage_json(pid, "bridgeBindings") {
                for item in arr {
                    if let Ok(binding) = serde_json::from_value::<BridgeHotkeyBinding>(item) {
                        if !binding.key.trim().is_empty() && !binding.command_id.trim().is_empty() {
                            if !by_command.contains_key(&binding.command_id) {
                                ordered_ids.push(binding.command_id.clone());
                            }
                            by_command.insert(binding.command_id.clone(), binding);
                        }
                    }
                }
            }
        }

        let merged: Vec<BridgeHotkeyBinding> = ordered_ids
            .into_iter()
            .filter_map(|id| by_command.remove(&id))
            .collect();

        // Update focus-scoped CapsLock guard live (`true` ONLY if CapsLock is actively bound!)
        let caps_bound = merged.iter().any(|b| {
            let k = b.key.trim().to_ascii_lowercase();
            k == "capslock" || k == "caps" || k == "capital"
        });
        self.capslock_guard
            .capslock_bound
            .store(caps_bound, Ordering::Release);

        merged
    }

    pub fn sync_hotkeys_for_plugins(&self, active_ids: &[String]) -> Result<(), String> {
        let bindings = self.build_hotkeys_for_plugins(active_ids);
        self.set_hotkeys_sync(bindings)
    }

    pub fn sync_hotkeys_from_active_set(&self) -> Result<(), String> {
        let mut active_ids: Vec<String> = {
            let active = self.active_plugins.lock().unwrap_or_else(|e| e.into_inner());
            let disabled = self.disabled_plugins.lock().unwrap_or_else(|e| e.into_inner());
            active
                .iter()
                .filter(|id| !disabled.contains(*id))
                .cloned()
                .collect()
        };
        active_ids.sort();
        self.sync_hotkeys_for_plugins(&active_ids)
    }

    /// Unified single-dispatch hotkey router used by MT5 `CleanReplayHelper`,
    /// Windows `CapsLock` hook, and local desktop `keydown`.
    /// Calls `kernel.dispatch_command` first; ONLY emits `hotkey.pressed` if
    /// no command handler handled the keystroke (eliminates double-fire toggling!).
    pub fn dispatch_hotkey_event(
        &self,
        kernel: &PluginKernel,
        raw_key: &str,
        ctrl: bool,
        shift: bool,
        alt: bool,
        explicit_command_id: &str,
    ) -> bool {
        let key_norm = {
            let t = raw_key.trim();
            if t == " " || t.eq_ignore_ascii_case("space") {
                "Space".to_string()
            } else if t.eq_ignore_ascii_case("esc") || t.eq_ignore_ascii_case("escape") {
                "Escape".to_string()
            } else if t.eq_ignore_ascii_case("return") || t.eq_ignore_ascii_case("enter") {
                "Enter".to_string()
            } else if t.chars().count() == 1 {
                t.to_ascii_uppercase()
            } else {
                t.to_string()
            }
        };

        let mut cmd_id = explicit_command_id.trim().to_string();
        if cmd_id.is_empty() {
            let cache = self.hotkeys_cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(found) = cache.iter().find(|b| {
                let bk = b.key.trim();
                let bk_norm = if bk == " " || bk.eq_ignore_ascii_case("space") {
                    "Space".to_string()
                } else if bk.eq_ignore_ascii_case("esc") || bk.eq_ignore_ascii_case("escape") {
                    "Escape".to_string()
                } else if bk.eq_ignore_ascii_case("return") || bk.eq_ignore_ascii_case("enter") {
                    "Enter".to_string()
                } else if bk.chars().count() == 1 {
                    bk.to_ascii_uppercase()
                } else {
                    bk.to_string()
                };
                bk_norm.eq_ignore_ascii_case(&key_norm)
                    && b.ctrl == ctrl
                    && b.shift == shift
                    && b.alt == alt
            }) {
                cmd_id = found.command_id.clone();
            }
        }

        if !cmd_id.is_empty() {
            match kernel.dispatch_command(&cmd_id, Value::Null) {
                Ok(()) => return true,
                Err(cleanreplay_plugins::PluginError::NotFound(_)) => {
                    // Fall through to broadcast hotkey.pressed for non-command listeners
                }
                Err(err) => {
                    self.logger.log(
                        "warn",
                        "hotkeys",
                        &format!("bound command '{cmd_id}' failed: {err}"),
                        None,
                    );
                    return true;
                }
            }
        }

        kernel.emit_action(
            "hotkey.pressed",
            &json!({
                "commandId": cmd_id,
                "key": key_norm,
                "ctrl": ctrl,
                "shift": shift,
                "alt": alt,
            }),
        );
        !cmd_id.is_empty()
    }

    pub fn find_widget_slot(&self, plugin_id: &str, widget_id: &str) -> Option<String> {
        let manifests = self.manifests.lock().unwrap_or_else(|e| e.into_inner());
        manifests.get(plugin_id).and_then(|m| {
            m.contributes
                .ui
                .iter()
                .find(|u| u.id == widget_id)
                .map(|u| u.slot.as_str().to_string())
        })
    }
}

pub struct AppState {
    pub shared: Arc<AppShared>,
    pub kernel: Arc<PluginKernel>,
    pub window_prefs: Mutex<WindowPrefs>,
    pub pump_stop: Arc<AtomicBool>,
}

impl AppState {
    pub fn new(plugins_dir: PathBuf, app_data_dir: PathBuf) -> Self {
        let shared = Arc::new(AppShared::new(plugins_dir, app_data_dir));
        let host = Arc::new(AppHostApi::new(shared.clone()));
        let kernel = Arc::new(PluginKernel::new(host));
        Self {
            shared,
            kernel,
            window_prefs: Mutex::new(WindowPrefs::default()),
            pump_stop: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Seeds bundled `default_news.crnews` into `news-calendar` storage if absent/empty
    /// or still on the pre-v2.1.1 inverted-impact cache.
    pub fn seed_default_news_cache(&self) {
        let Ok(dst) = self
            .shared
            .plugin_storage_path("news-calendar", "news_cache_v1", "bin")
        else {
            return;
        };
        // Respect explicit user Clear action in news-calendar
        if self
            .shared
            .read_plugin_storage_json("news-calendar", "cacheCleared")
            .and_then(|v| v.as_bool())
            == Some(true)
        {
            return;
        }
        let marker = self
            .shared
            .storage_dir
            .join("news-calendar")
            .join(".impact_v2_fixed");
        let existing_len = fs::metadata(&dst).map(|m| m.len()).unwrap_or(0);
        let is_missing = !dst.is_file() || existing_len < 16;
        // Pre-v2.1.1 default_news.crnews had inverted High/Low impact (2 <-> 4) with identical byte size 2,403,222.
        // Only migrate when marker is missing AND file matches the exact legacy inverted SHA-256 or is missing.
        let mut candidates = vec![self
            .shared
            .plugins_dir
            .join("news-calendar")
            .join("data")
            .join("default_news.crnews")];
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                candidates.push(
                    dir.join("official-plugins")
                        .join("news-calendar")
                        .join("data")
                        .join("default_news.crnews"),
                );
                candidates.push(dir.join("data").join("news").join("default_news.crnews"));
            }
        }
        #[cfg(debug_assertions)]
        if let Some(repo_root) = Path::new(env!("CARGO_MANIFEST_DIR")).parent() {
            candidates.push(
                repo_root
                    .join("official-plugins")
                    .join("news-calendar")
                    .join("data")
                    .join("default_news.crnews"),
            );
        }
        let Some(src) = candidates.into_iter().find(|p| p.is_file()) else {
            return;
        };
        let Ok(src_bytes) = fs::read(&src) else {
            return;
        };
        if src_bytes.len() < 16 {
            return;
        }
        let src_sha = {
            let mut h = Sha256::new();
            h.update(&src_bytes);
            format!("{:x}", h.finalize())
        };
        let needs_impact_fix = if !marker.is_file() && !is_missing && existing_len == 2_403_222 {
            fs::read(&dst)
                .map(|b| {
                    let mut h = Sha256::new();
                    h.update(&b);
                    format!("{:x}", h.finalize()) != src_sha
                })
                .unwrap_or(false)
        } else {
            false
        };
        if !is_missing && !needs_impact_fix {
            return;
        }
        let _ = cleanreplay_core::seams::atomic_write_path(&dst, &src_bytes);
        let _ = cleanreplay_core::seams::atomic_write_path(&marker, src_sha.as_bytes());
    }

    /// Scans `self.shared.plugins_dir` strictly (0 fallback to `official-plugins/`)
    /// and triggers `onStartup` for enabled plugins.
    pub fn initialize_plugins(&self) -> Result<Vec<String>, String> {
        let dir = self.shared.plugins_dir.clone();
        self.scan_and_load_manifests(&dir)?;
        self.seed_default_news_cache();
        let order = self
            .kernel
            .load_from_directory(&dir)
            .map_err(|e| e.to_string())?;

        // Default-OFF seeding: if disabled-plugins.json does not exist yet and plugins exist,
        // seed disabled-plugins.json with any of DEFAULT_DISABLED_PLUGINS present in plugins_dir.
        let disabled_path = self.shared.config_dir.join("disabled-plugins.json");
        if !disabled_path.exists() && !order.is_empty() {
            {
                let mut disabled = self.shared.disabled_plugins.lock().unwrap_or_else(|e| e.into_inner());
                for default_off in DEFAULT_DISABLED_PLUGINS {
                    if order.iter().any(|id| id == default_off) {
                        disabled.insert(default_off.to_string());
                    }
                }
            }
            self.shared.save_disabled_set();
        }

        // Apply persisted disabled state before onStartup activation
        let disabled: Vec<String> = self
            .shared
            .disabled_plugins
            .lock().unwrap_or_else(|e| e.into_inner())
            .iter()
            .cloned()
            .collect();
        for id in disabled {
            let _ = self.kernel.disable_plugin(&id);
        }

        self.shared
            .suppress_hotkey_sync
            .store(true, Ordering::SeqCst);
        let startup_res = self
            .kernel
            .trigger_activation(&ActivationTrigger::OnStartup)
            .map_err(|e| e.to_string());
        self.shared
            .suppress_hotkey_sync
            .store(false, Ordering::SeqCst);
        startup_res?;

        let _ = self.sync_hotkeys();
        self.emit_plugins_changed();
        Ok(order)
    }

    pub fn sync_hotkeys(&self) -> Result<(), String> {
        let order = self.kernel.load_order();
        let active_ids: Vec<String> = order
            .into_iter()
            .filter(|id| self.kernel.is_active(id))
            .collect();
        {
            let mut active = self.shared.active_plugins.lock().unwrap_or_else(|e| e.into_inner());
            *active = active_ids.iter().cloned().collect();
        }
        self.shared.sync_hotkeys_for_plugins(&active_ids)
    }

    pub fn scan_and_load_manifests(&self, dir: &Path) -> Result<(), String> {
        let mut manifests_map = HashMap::new();
        let mut dirs_map = HashMap::new();
        if dir.is_dir() {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if !p.is_dir() {
                        continue;
                    }
                    let manifest_path = p.join("manifest.json");
                    if !manifest_path.is_file() {
                        continue;
                    }
                    if let Ok(raw) = fs::read_to_string(&manifest_path) {
                        if let Ok(m) = PluginManifest::from_json_str(&raw) {
                            dirs_map.insert(m.id.clone(), p);
                            manifests_map.insert(m.id.clone(), m);
                        }
                    }
                }
            }
        }
        *self.shared.manifests.lock().unwrap_or_else(|e| e.into_inner()) = manifests_map;
        *self.shared.plugin_dirs.lock().unwrap_or_else(|e| e.into_inner()) = dirs_map;
        Ok(())
    }

    pub fn emit_plugins_changed(&self) {
        let snapshots = self.kernel.inspect_all();
        let disabled = self.shared.disabled_plugins.lock().unwrap_or_else(|e| e.into_inner());
        let active_ids: Vec<String> = snapshots
            .iter()
            .filter(|s| s.state == cleanreplay_plugins::lifecycle::PluginState::Active)
            .map(|s| s.id.clone())
            .collect();
        let mut themes = Vec::new();
        for s in &snapshots {
            if !disabled.contains(&s.id) {
                if let Some(theme) = self.kernel.sanitized_theme_css(&s.id) {
                    if !theme.css.is_empty() {
                        themes.push(json!({ "pluginId": s.id, "css": theme.css }));
                    }
                }
            }
        }
        self.shared.emit_json(
            "plugins:changed",
            json!({
                "pluginsDir": self.shared.plugins_dir.display().to_string(),
                "count": snapshots.len(),
                "activeIds": active_ids,
                "themes": themes,
            }),
        );
    }

    pub fn plugin_summaries(&self) -> Vec<PluginSummaryDto> {
        let snapshots = self.kernel.inspect_all();
        let manifests = self.shared.manifests.lock().unwrap_or_else(|e| e.into_inner());
        let disabled = self.shared.disabled_plugins.lock().unwrap_or_else(|e| e.into_inner());
        let widgets = self.shared.widgets.lock().unwrap_or_else(|e| e.into_inner());

        snapshots
            .into_iter()
            .map(|snap| {
                let m = manifests.get(&snap.id);
                let is_enabled = !disabled.contains(&snap.id);
                let theme_css = if is_enabled {
                    self.kernel
                        .sanitized_theme_css(&snap.id)
                        .map(|t| t.css)
                        .filter(|c| !c.is_empty())
                } else {
                    None
                };

                let mut plugin_widgets = HashMap::new();
                for ((pid, wid), spec) in widgets.iter() {
                    if pid == &snap.id {
                        plugin_widgets.insert(wid.clone(), spec.clone());
                    }
                }

                PluginSummaryDto {
                    id: snap.id.clone(),
                    name: snap.name,
                    version: snap.version,
                    description: m.and_then(|x| x.description.clone()),
                    summary: m.and_then(|x| x.summary.clone()),
                    usage_guide: m.and_then(|x| x.usage_guide.clone()),
                    author: m.and_then(|x| x.author.clone()),
                    license: m.and_then(|x| x.license.clone()),
                    repository: m.and_then(|x| x.repository.clone()),
                    homepage: m.and_then(|x| x.homepage.clone()),
                    icon: m.and_then(|x| x.icon.clone()),
                    cover: m.and_then(|x| x.cover.clone()),
                    variants: m.and_then(|x| x.variants.clone()),
                    enabled: is_enabled,
                    state: snap.state.as_str().to_string(),
                    css_only: snap.css_only,
                    provides: snap.provides,
                    inject: m.map(|x| x.inject.clone()).unwrap_or_default(),
                    permissions: snap.permissions,
                    activation: snap.activation,
                    contributes: m.map(|x| x.contributes.clone()).unwrap_or_default(),
                    theme_css,
                    widgets: plugin_widgets,
                    locales: self.kernel.plugin_locales(&snap.id),
                }
            })
            .collect()
    }

    /// Ensures a lazy plugin (`onSlot:*` / `onCommand:*`) is activated if enabled.
    pub fn repush_cached_scenes(&self) {
        let cached: Vec<(String, Value)> = self
            .shared
            .plugin_scene_cache
            .lock().unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (ns, scene) in cached {
            if !self.kernel.is_active(&ns) {
                continue;
            }
            let gen = self
                .shared
                .next_scene_generation
                .fetch_add(1, Ordering::Relaxed);
            let mut payload = scene;
            if let Some(obj) = payload.as_object_mut() {
                obj.insert("generation_id".to_string(), json!(gen));
            }
            if let Ok(parsed) = serde_json::from_value::<cleanreplay_bridge::SetScenePayload>(payload) {
                if self
                    .shared
                    .send_ipc_command(IpcAction::SetScene, &parsed)
                    .is_ok()
                {
                    self.shared
                        .plugin_scene_generations
                        .lock().unwrap_or_else(|e| e.into_inner())
                        .insert(ns, gen);
                }
            }
        }
    }

    pub fn ensure_plugin_active(&self, plugin_id: &str) -> Result<(), String> {
        if self
            .shared
            .disabled_plugins
            .lock().unwrap_or_else(|e| e.into_inner())
            .contains(plugin_id)
        {
            return Err(format!("plugin '{plugin_id}' is disabled"));
        }
        if !self.kernel.is_active(plugin_id) {
            self.kernel
                .activate_plugin(plugin_id)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Single step of the background replay + mailbox + plugin timer loop.
    pub fn tick_pump_step(&self, dt_real_sec: f64) {
        // 1. Poll MT5 mailbox heartbeat & incoming events
        let mut acked_seqs: Vec<(Option<u64>, u64, Option<usize>)> = Vec::new();
        let mut quarantined_msgs: Vec<String> = Vec::new();
        let mut hotkeys = Vec::new();
        let mut errors = Vec::new();
        let mut telemetry_hooks: Vec<(&'static str, Value)> = Vec::new();
        let mut status_changed = None;
        let mut ea_restarted = false;

        {
            let mut mb_guard = self.shared.mailbox.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(mb) = mb_guard.as_mut() {
                if let Err(e) = mb.read_heartbeat() {
                    self.shared.logger.warn("bridge", format!("heartbeat read error: {e}"));
                }
                if mb.take_ea_restarted() {
                    ea_restarted = true;
                }
                let cur_status = mb.watchdog_status(now_utc_ms());
                let mut last_st = self.shared.last_bridge_status.lock().unwrap_or_else(|e| e.into_inner());
                if *last_st != cur_status {
                    *last_st = cur_status;
                    status_changed = Some(cur_status);
                }

                if let Ok(evts) = mb.poll_events() {
                    if mb.take_ea_restarted() {
                        ea_restarted = true;
                    }
                    for evt in evts {
                        match evt.event {
                            IpcEventKind::Ack => {
                                let is_reset_ack = evt
                                    .payload
                                    .get("deleted_ticks")
                                    .is_some()
                                    || evt.payload.get("rebuilt").is_some();
                                if is_reset_ack
                                    && self.shared.pending_scene_repush.swap(false, Ordering::AcqRel)
                                {
                                    telemetry_hooks.push(("scene.resetAck", evt.payload.clone()));
                                }
                                if let Some(bseq) = evt
                                    .payload
                                    .get("batch_seq")
                                    .and_then(|v| v.as_u64())
                                {
                                    let added = evt
                                        .payload
                                        .get("added")
                                        .or_else(|| evt.payload.get("added_count"))
                                        .and_then(|v| v.as_u64())
                                        .map(|n| n as usize);
                                    let ep = evt.payload.get("epoch").and_then(|v| v.as_u64());
                                    acked_seqs.push((ep, bseq, added));
                                }
                            }
                            IpcEventKind::Hotkey => {
                                if let Ok(Some(hk)) = evt.as_hotkey() {
                                    hotkeys.push(hk);
                                }
                            }
                            IpcEventKind::Error => {
                                if let Ok(Some(err)) = evt.as_error() {
                                    errors.push(err);
                                }
                            }
                            IpcEventKind::ChartViewport => {
                                *self.shared.last_viewport.lock().unwrap_or_else(|e| e.into_inner()) = Some(evt.payload.clone());
                                telemetry_hooks.push(("chart.viewportChanged", evt.payload));
                            }
                            IpcEventKind::PointerEvent => {
                                let kind = evt
                                    .payload
                                    .get("kind")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("click");
                                let hook = match kind {
                                    "hover" => "chart.pointerHover",
                                    "mouse_down" => "chart.pointerDown",
                                    "mouse_up" => "chart.pointerUp",
                                    _ => "chart.pointerClick",
                                };
                                telemetry_hooks.push((hook, evt.payload));
                            }
                            IpcEventKind::ObjectChanged => {
                                let change = evt
                                    .payload
                                    .get("change")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("drag_end");
                                let hook = if change == "deleted" {
                                    "chart.objectDeleted"
                                } else {
                                    "chart.objectDragged"
                                };
                                telemetry_hooks.push((hook, evt.payload));
                            }
                            IpcEventKind::ChartLifecycle => {
                                let ev_name = evt
                                    .payload
                                    .get("event")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");
                                match ev_name {
                                    "opened" => telemetry_hooks.push(("chart.opened", evt.payload)),
                                    "tf_changed" => telemetry_hooks.push(("chart.tfChanged", evt.payload)),
                                    "closed" => telemetry_hooks.push(("chart.closed", evt.payload)),
                                    "template_applied" => telemetry_hooks.push(("chart.templateApplied", evt.payload)),
                                    _ => {}
                                }
                            }
                            IpcEventKind::SymbolSpec => {
                                *self.shared.last_symbol_spec.lock().unwrap_or_else(|e| e.into_inner()) = Some(evt.payload.clone());
                                telemetry_hooks.push(("symbol.specUpdated", evt.payload));
                            }
                            IpcEventKind::AccountInfo => {
                                *self.shared.last_account_info.lock().unwrap_or_else(|e| e.into_inner()) = Some(evt.payload.clone());
                                telemetry_hooks.push(("account.infoUpdated", evt.payload));
                            }
                            IpcEventKind::SceneAction => {
                                telemetry_hooks.push(("scene.action", evt.payload));
                            }
                            _ => {}
                        }
                    }
                }
                quarantined_msgs = mb.take_quarantined_errors();
            }
        }

        for qmsg in quarantined_msgs {
            self.shared.logger.log("ERROR", "bridge", qmsg.clone(), None);
            self.shared.emit_json("toast:notice", json!({ "pluginId": null, "text": qmsg }));
        }

        if let Some(st) = status_changed {
            self.shared.logger.info("bridge", format!("Bridge status -> {st:?}"));
            if st != BridgeStatus::Connected {
                // Fail-closed: clear stale demo/viewport/spec caches on disconnect so demo->real swap can never bypass lock
                *self.shared.last_account_info.lock().unwrap_or_else(|e| e.into_inner()) = None;
                *self.shared.last_viewport.lock().unwrap_or_else(|e| e.into_inner()) = None;
                *self.shared.last_symbol_spec.lock().unwrap_or_else(|e| e.into_inner()) = None;
                telemetry_hooks.push(("account.infoUpdated", Value::Null));
            } else {
                let sym_opt = self.shared.replay.lock().unwrap_or_else(|e| e.into_inner()).snapshot().symbol;
                if let Some(s) = sym_opt.filter(|s| !s.trim().is_empty()) {
                    let _ = self.shared.send_ipc_command(
                        IpcAction::QuerySymbolSpec,
                        &json!({ "symbol": mt5_symbol_name(&s) }),
                    );
                }
            }
            self.replay_handle_bridge_status(st);
            self.shared
                .emit_json("bridge:status", json!(self.shared.bridge_status_dto()));
        }

        if ea_restarted {
            self.shared.logger.warn("bridge", "MT5 EA restart detected; resetting & streaming rebuild from acked_cursor");
            let _io_guard = self.shared.replay_io_lock.lock().unwrap_or_else(|e| e.into_inner());
            self.shared.last_dispatched_ms.store(0, Ordering::SeqCst);
            self.shared.outbox.lock().unwrap_or_else(|e| e.into_inner()).clear();
            self.shared.outbox_halted.store(false, Ordering::Release);
            *self.shared.last_outbox_error.lock().unwrap_or_else(|e| e.into_inner()) = None;
            *self.shared.last_auto_pause_bid.lock().unwrap_or_else(|e| e.into_inner()) = None;
            *self.shared.pending_tick_extremes.lock().unwrap_or_else(|e| e.into_inner()) = None;
            *self.shared.last_account_info.lock().unwrap_or_else(|e| e.into_inner()) = None;
            *self.shared.last_viewport.lock().unwrap_or_else(|e| e.into_inner()) = None;
            *self.shared.last_symbol_spec.lock().unwrap_or_else(|e| e.into_inner()) = None;
            self.shared.plugin_scene_generations.lock().unwrap_or_else(|e| e.into_inner()).clear();
            let _ = self.shared.send_ipc_command(IpcAction::ClearAllPluginScenes, &json!({}));

            let warmup_days = self.shared.settings.lock().unwrap_or_else(|e| e.into_inner()).last_warmup_days.min(60);
            let (sym_digits_epoch, mt5_sym) = {
                let mut r = self.shared.replay.lock().unwrap_or_else(|e| e.into_inner());
                r.clear_in_flight();
                r.clear_halt();
                let was_playing = r.state() == ReplayState::Playing;
                let acked_opt = r.acked_cursor();
                let snap = r.snapshot();
                let sym = snap.symbol.clone();
                let digits = snap.digits;
                let epoch = if let Some(acked) = acked_opt.filter(|c| c.tick_in_day > 0 || c.unix_sec > 0) {
                    let start_utc = r
                        .session_start_utc()
                        .or(acked.session_start_utc)
                        .unwrap_or_else(|| {
                            i64::from(acked.day.saturating_sub(warmup_days).max(snap.start_day)) * 86_400
                        });
                    match r.begin_stream_rehydrate(start_utc, &acked, was_playing) {
                        Ok(ep) => ep,
                        Err(e) => {
                            r.halt(format!("EA restart rebuild failed: {e}"));
                            r.symbol_epoch()
                        }
                    }
                } else {
                    r.bump_symbol_epoch()
                };
                let ms = sym.as_ref().map(|s| mt5_symbol_name(s)).unwrap_or_default();
                (sym.map(|s| (s, digits, epoch)), ms)
            };
            if let Some((sym, digits, epoch)) = sym_digits_epoch {
                let target_sym = mt5_symbol_name(&sym);
                let point = 10f64.powi(-(digits as i32));
                let _ = self.shared.send_ipc_command(
                    IpcAction::InitSymbol,
                    &InitSymbolPayload {
                        symbol: target_sym.clone(),
                        digits: u32::from(digits),
                        point,
                        tick_size: point,
                        spread_mode: Some("float".to_string()),
                        group: Some("MT5TickDesk".to_string()),
                    },
                );
                let _ = self.shared.send_ipc_command(
                    IpcAction::ResetSymbol,
                    &ResetSymbolPayload {
                        symbol: target_sym,
                        epoch: Some(epoch),
                    },
                );
            }
            let _ = self.shared.sync_hotkeys_from_active_set();
            if !mt5_sym.is_empty() {
                let _ = self.shared.send_ipc_command(
                    IpcAction::QuerySymbolSpec,
                    &json!({ "symbol": mt5_sym }),
                );
            }
            drop(_io_guard);
            self.shared.plugin_sync_dirty.store(true, Ordering::Release);
            // Defer scene repush until MT5 acknowledges ResetSymbol / finishes warmup
            self.shared.pending_scene_repush.store(true, Ordering::Release);
            telemetry_hooks.push(("account.infoUpdated", Value::Null));
            telemetry_hooks.push(("scene.reset", json!({ "reason": "ea_restarted" })));
        }

        let mut to_retry: Vec<(u64, u64)> = Vec::new();
        let mut failed_pause: Option<(u64, usize, u32, String)> = None;
        if !acked_seqs.is_empty() {
            let mut ack_updates: Vec<(u64, u64, usize)> = Vec::new();
            let now_ms = self.shared.elapsed_ms();
            {
                let mut ob = self.shared.outbox.lock().unwrap_or_else(|e| e.into_inner());
                let initial_front_key = ob.front().map(|e| (e.epoch, e.batch.batch_seq));
                let mut front_advanced = false;
                for (ep_opt, seq, added_opt) in acked_seqs {
                    if let Some(pos) = ob.iter().position(|e| {
                        e.batch.batch_seq == seq && ep_opt.map_or(true, |ep| ep == e.epoch)
                    }) {
                        let expected = ob[pos].batch.ticks.len();
                        let ep = ob[pos].epoch;
                        let partial = added_opt.is_some_and(|a| a < expected);
                        if partial {
                            let added = added_opt.unwrap_or(0);
                            if added > 0 {
                                ack_updates.push((ep, seq, added));
                                if pos == 0 {
                                    front_advanced = true;
                                }
                            }
                            let entry = &mut ob[pos];
                            if entry.attempts < OUTBOX_MAX_RETRIES {
                                if added > 0 && added < entry.batch.ticks.len() {
                                    entry.batch.ticks.drain(0..added);
                                }
                                entry.attempts += 1;
                                entry.sent_at_ms = now_ms;
                                to_retry.push((entry.epoch, seq));
                            } else {
                                failed_pause = Some((
                                    seq,
                                    expected,
                                    entry.attempts,
                                    format!("partial tick add ({added}/{expected} accepted)"),
                                ));
                            }
                        } else {
                            if pos == 0 {
                                front_advanced = true;
                            }
                            ob.remove(pos);
                            ack_updates.push((ep, seq, expected));
                        }
                    }
                }
                let new_front_key = ob.front().map(|e| (e.epoch, e.batch.batch_seq));
                if front_advanced || new_front_key != initial_front_key {
                    if let Some(front) = ob.front_mut() {
                        front.sent_at_ms = now_ms;
                    }
                }
            }
            if !ack_updates.is_empty() {
                let mut r = self.shared.replay.lock().unwrap_or_else(|e| e.into_inner());
                for (ep, seq, added) in ack_updates {
                    let _ = r.ack_batch_partial(ep, seq, added);
                }
            }
        }

        for hk in hotkeys {
            self.shared.dispatch_hotkey_event(
                &self.kernel,
                &hk.key,
                hk.ctrl,
                hk.shift,
                hk.alt,
                &hk.command_id,
            );
        }

        for (hook_name, payload) in telemetry_hooks {
            if hook_name == "scene.resetAck" {
                self.repush_cached_scenes();
                continue;
            }
            if hook_name == "chart.opened" || hook_name == "chart.templateApplied" {
                self.repush_cached_scenes();
            }
            self.kernel.emit_action(hook_name, &payload);
        }

        if self.shared.pending_on_session_open.swap(false, Ordering::AcqRel) {
            let _ = self
                .kernel
                .trigger_activation(&cleanreplay_plugins::manifest::ActivationTrigger::OnSessionOpen);
        }

        let queued_events: Vec<(String, Value)> = self
            .shared
            .pending_kernel_events
            .lock().unwrap_or_else(|e| e.into_inner())
            .drain(..)
            .collect();
        for (ev_name, payload) in queued_events {
            self.kernel.emit_action(&ev_name, &payload);
        }

        for err in errors {
            let level = if err.action == "rates_sync_evict" { "WARN" } else { "ERROR" };
            self.shared.logger.log(
                level,
                "bridge",
                format!("MT5 Bridge {} {} ({}): {}", if level == "WARN" { "warning" } else { "error" }, err.err_code, err.action, err.message),
                Some(json!({ "err_code": err.err_code, "action": err.action })),
            );
            if err.action == "rates_sync_evict" {
                continue;
            }
            if err.action == "load_batch" {
                let Some(bseq) = err.batch_seq else {
                    self.shared.emit_json(
                        "toast:notice",
                        json!({
                            "pluginId": null,
                            "text": format!("MT5 un-tagged batch error {}: {}", err.err_code, err.message),
                        }),
                    );
                    continue;
                };
                let mut ob = self.shared.outbox.lock().unwrap_or_else(|e| e.into_inner());
                let target_entry = ob.iter_mut().find(|e| {
                    e.batch.batch_seq == bseq && err.epoch.map_or(true, |ep| ep == e.epoch)
                });
                if let Some(entry) = target_entry {
                    if entry.halted {
                        continue;
                    }
                    // Handle optional MT5 partial-add `added_count` field gracefully
                    if let Some(added) = err.added_count {
                        let expected = entry.batch.ticks.len();
                        if added > 0 && added < expected {
                            let ep = entry.epoch;
                            entry.batch.ticks.drain(0..added);
                            drop(ob);
                            let _ = self.shared.replay.lock().unwrap_or_else(|e| e.into_inner()).ack_batch_partial(ep, bseq, added);
                            ob = self.shared.outbox.lock().unwrap_or_else(|e| e.into_inner());
                            let Some(entry) = ob.iter_mut().find(|e| {
                                e.batch.batch_seq == bseq && e.epoch == ep
                            }) else {
                                continue;
                            };
                            if entry.attempts < OUTBOX_MAX_RETRIES {
                                entry.attempts += 1;
                                entry.sent_at_ms = self.shared.elapsed_ms();
                                to_retry.push((entry.epoch, entry.batch.batch_seq));
                            } else if failed_pause.is_none() {
                                failed_pause = Some((
                                    entry.batch.batch_seq,
                                    entry.batch.ticks.len(),
                                    entry.attempts,
                                    format!("MT5 error {}: {} (added_count={added}/{expected})", err.err_code, err.message),
                                ));
                            }
                            continue;
                        }
                    }
                    if entry.attempts < OUTBOX_MAX_RETRIES {
                        entry.attempts += 1;
                        entry.sent_at_ms = self.shared.elapsed_ms();
                        to_retry.push((entry.epoch, entry.batch.batch_seq));
                    } else if failed_pause.is_none() {
                        failed_pause = Some((
                            entry.batch.batch_seq,
                            entry.batch.ticks.len(),
                            entry.attempts,
                            format!("MT5 error {}: {}", err.err_code, err.message),
                        ));
                    }
                }
            } else {
                self.shared.emit_json(
                    "toast:notice",
                    json!({
                        "pluginId": null,
                        "text": format!("MT5 Bridge error {} ({}): {}", err.err_code, err.action, err.message),
                    }),
                );
            }
        }

        if *self.shared.last_bridge_status.lock().unwrap_or_else(|e| e.into_inner()) == BridgeStatus::Connected {
            let now_ms = self.shared.elapsed_ms();
            let mut ob = self.shared.outbox.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(entry) = ob.front_mut() {
                let timeout_ms = if entry.batch.bulk {
                    OUTBOX_BULK_ACK_TIMEOUT_MS
                } else {
                    OUTBOX_ACK_TIMEOUT_MS
                };
                if !entry.halted && now_ms.saturating_sub(entry.sent_at_ms) >= timeout_ms {
                    if entry.attempts < OUTBOX_MAX_RETRIES {
                        entry.attempts += 1;
                        entry.sent_at_ms = now_ms;
                        to_retry.push((entry.epoch, entry.batch.batch_seq));
                    } else if failed_pause.is_none() {
                        failed_pause = Some((
                            entry.batch.batch_seq,
                            entry.batch.ticks.len(),
                            entry.attempts,
                            "ack timeout from MT5".to_string(),
                        ));
                    }
                }
            }
        }

        if !to_retry.is_empty() {
            let _io_guard = self.shared.replay_io_lock.lock().unwrap_or_else(|e| e.into_inner());
            for (ep, seq) in to_retry {
                let live_entry = self
                    .shared
                    .outbox
                    .lock().unwrap_or_else(|e| e.into_inner())
                    .iter()
                    .find(|e| e.epoch == ep && e.batch.batch_seq == seq && !e.halted)
                    .cloned();
                let Some(entry) = live_entry else {
                    continue;
                };
                if let Err(e) = self.shared.resend_outbox_entry(&entry) {
                    if failed_pause.is_none() {
                        failed_pause = Some((entry.batch.batch_seq, entry.batch.ticks.len(), entry.attempts, e));
                    }
                }
            }
        }
        if let Some((seq, count, attempts, reason)) = failed_pause {
            self.shared.record_outbox_failure_and_pause(seq, count, attempts, reason);
        }

        let (batches, cur_state, snapshot_after) = {
            let _io_guard = self.shared.replay_io_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut advance_err: Option<String> = None;
            let (batches, cur_state, snapshot_after) = {
                let mut r = self.shared.replay.lock().unwrap_or_else(|e| e.into_inner());
                let batches = if r.is_streaming() {
                    let ob_len = self.shared.outbox.lock().unwrap_or_else(|e| e.into_inner()).len();
                    if ob_len < cleanreplay_core::replay::MAX_STREAM_IN_FLIGHT_BULK && !self.shared.outbox_halted.load(Ordering::Acquire) {
                        match r.next_stream_batch(cleanreplay_core::replay::BULK_BATCH_TICKS) {
                            Ok(Some(b)) => vec![b],
                            Ok(None) => Vec::new(),
                            Err(e) => {
                                advance_err = Some(e.to_string());
                                Vec::new()
                            }
                        }
                    } else {
                        Vec::new()
                    }
                } else if r.state() == ReplayState::Playing && !self.shared.outbox_halted.load(Ordering::Acquire) {
                    match r.advance(dt_real_sec) {
                        Ok(bs) => bs,
                        Err(e) => {
                            advance_err = Some(e.to_string());
                            Vec::new()
                        }
                    }
                } else {
                    Vec::new()
                };
                let cur = r.state();
                let snap = r.snapshot();
                (batches, cur, snap)
            };

            if let Some(err_msg) = advance_err {
                self.shared.outbox_halted.store(true, Ordering::Release);
                self.shared.logger.log("ERROR", "replay", format!("Playback halted on read/advance error: {err_msg}"), None);
                let info = OutboxFailureInfo {
                    batch_seq: 0,
                    count: 0,
                    attempts: 1,
                    reason: err_msg.clone(),
                };
                *self.shared.last_outbox_error.lock().unwrap_or_else(|e| e.into_inner()) = Some(info.clone());
                self.shared.emit_json("replay:outbox_error", json!(info));
                self.shared.emit_json("toast:notice", json!({
                    "pluginId": null,
                    "text": format!("Playback halted: {err_msg}"),
                }));
            }

            if !batches.is_empty() {
                if let Err((failing_seq, err)) = self.shared.dispatch_batches_detailed(&batches) {
                    let failing_count = batches
                        .iter()
                        .find(|b| b.batch_seq == failing_seq)
                        .map(|b| b.ticks.len())
                        .unwrap_or(0);
                    self.shared.record_outbox_failure_and_pause(
                        failing_seq,
                        failing_count,
                        OUTBOX_MAX_RETRIES,
                        err,
                    );
                }
            }
            (batches, cur_state, snapshot_after)
        };

        // 2b. Optional Auto-Pause rules (price cross or target UTC time)
        if cur_state == ReplayState::Playing {
            let (ap_on, ap_price, ap_utc) = {
                let s = self.shared.settings.lock().unwrap_or_else(|e| e.into_inner());
                (s.auto_pause_enabled, s.auto_pause_price, s.auto_pause_utc_sec)
            };
            if ap_on {
                let mut hit_reason: Option<String> = None;
                let mut clear_price = false;
                let mut clear_utc = false;
                if let (Some(target_p), Some(cur_bid)) = (ap_price, snapshot_after.bid) {
                    let (batch_min_bid, batch_max_bid) = compute_batch_bid_bounds(&batches, cur_bid);
                    let mut prev_bid_guard = self.shared.last_auto_pause_bid.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(prev_bid) = *prev_bid_guard {
                        if price_crossed_range(prev_bid, batch_min_bid, batch_max_bid, target_p) {
                            hit_reason = Some(format!("Auto-Pause: price reached {target_p}"));
                            clear_price = true;
                        }
                    }
                    *prev_bid_guard = Some(cur_bid);
                }
                if hit_reason.is_none() {
                    if let Some(target_utc) = ap_utc {
                        if i64::from(snapshot_after.utc_sec) >= target_utc {
                            hit_reason = Some("Auto-Pause: reached target time".to_string());
                            clear_utc = true;
                        }
                    }
                }
                if let Some(reason) = hit_reason {
                    self.shared.replay.lock().unwrap_or_else(|e| e.into_inner()).pause();
                    {
                        let mut s = self.shared.settings.lock().unwrap_or_else(|e| e.into_inner());
                        if clear_price {
                            s.auto_pause_price = None;
                        }
                        if clear_utc {
                            s.auto_pause_utc_sec = None;
                        }
                    }
                    self.shared.save_app_settings();
                    self.shared.emit_json("toast:notice", json!({ "pluginId": null, "text": reason }));
                    self.shared.emit_snapshot_if_due(true);
                }
            }
        }

        // 3. Emit throttled replay:tick_snapshot & plugin hooks
        let (prev_logged, state_changed) = {
            let mut last = self.shared.last_replay_state.lock().unwrap_or_else(|e| e.into_inner());
            let prev = *last;
            let changed = prev != cur_state;
            *last = cur_state;
            (prev, changed)
        };

        if state_changed {
            self.shared.logger.log(
                "INFO",
                "replay",
                format!("State {:?} -> {:?}", prev_logged, cur_state),
                Some(json!({ "utc_sec": snapshot_after.utc_sec, "chart_ms": snapshot_after.chart_ms, "symbol": snapshot_after.symbol })),
            );
            self.kernel.emit_action(
                "replay.state",
                &json!({
                    "previous": prev_logged,
                    "current": cur_state,
                    "utc_sec": snapshot_after.utc_sec,
                    "chart_ms": snapshot_after.chart_ms,
                }),
            );
        }

        let force_plugin_sync = self
            .shared
            .plugin_sync_dirty
            .swap(false, Ordering::AcqRel);

        if !batches.is_empty() {
            let mut batch_count = 0usize;
            let mut first_utc = 0i64;
            let mut last_tick_utc = 0i64;
            let mut last_tick_chart_ms = 0i64;
            let mut last_tick_bid = 0.0f64;
            let mut last_tick_ask = 0.0f64;
            let mut min_bid = f64::INFINITY;
            let mut max_bid = f64::NEG_INFINITY;
            let mut min_ask = f64::INFINITY;
            let mut max_ask = f64::NEG_INFINITY;
            for b in &batches {
                for t in &b.ticks {
                    if batch_count == 0 {
                        first_utc = i64::from(t.utc_sec);
                    }
                    last_tick_utc = i64::from(t.utc_sec);
                    last_tick_chart_ms = t.chart_ms;
                    last_tick_bid = t.bid;
                    last_tick_ask = if t.ask >= t.bid { t.ask } else { t.bid };
                    if t.bid < min_bid { min_bid = t.bid; }
                    if t.bid > max_bid { max_bid = t.bid; }
                    if last_tick_ask < min_ask { min_ask = last_tick_ask; }
                    if last_tick_ask > max_ask { max_ask = last_tick_ask; }
                    batch_count += 1;
                }
            }
            if batch_count > 0 {
                let sym_now = snapshot_after.symbol.clone().unwrap_or_default();
                let mut pend = self.shared.pending_tick_extremes.lock().unwrap_or_else(|e| e.into_inner());
                match pend.as_mut() {
                    Some(acc) if acc.symbol == sym_now => {
                        acc.count += batch_count;
                        acc.last_utc_sec = last_tick_utc;
                        acc.last_chart_ms = last_tick_chart_ms;
                        acc.last_bid = last_tick_bid;
                        acc.last_ask = last_tick_ask;
                        if min_bid < acc.min_bid { acc.min_bid = min_bid; }
                        if max_bid > acc.max_bid { acc.max_bid = max_bid; }
                        if min_ask < acc.min_ask { acc.min_ask = min_ask; }
                        if max_ask > acc.max_ask { acc.max_ask = max_ask; }
                        acc.state = snapshot_after.state;
                    }
                    _ => {
                        *pend = Some(PendingTickExtremes {
                            symbol: sym_now,
                            digits: snapshot_after.digits,
                            count: batch_count,
                            first_utc_sec: first_utc,
                            last_utc_sec: last_tick_utc,
                            last_chart_ms: last_tick_chart_ms,
                            last_bid: last_tick_bid,
                            last_ask: last_tick_ask,
                            min_bid,
                            max_bid,
                            min_ask,
                            max_ask,
                            state: snapshot_after.state,
                        });
                    }
                }
            }
        }

        let has_pending_ticks = self.shared.pending_tick_extremes.lock().unwrap_or_else(|e| e.into_inner()).is_some();
        if has_pending_ticks {
            // Emit accumulated tick extremes whenever 15Hz gate allows — NEVER drop intra-window min/max spikes!
            if self.shared.emit_snapshot_if_due(state_changed || force_plugin_sync) {
                if let Some(acc) = self.shared.pending_tick_extremes.lock().unwrap_or_else(|e| e.into_inner()).take() {
                    self.kernel.emit_action(
                        "tick.batch",
                        &json!({
                            "symbol": acc.symbol,
                            "digits": acc.digits,
                            "count": acc.count,
                            "first_utc_sec": acc.first_utc_sec,
                            "last_utc_sec": acc.last_utc_sec,
                            "last_chart_ms": acc.last_chart_ms,
                            "last_bid": acc.last_bid,
                            "last_ask": acc.last_ask,
                            "min_bid": acc.min_bid,
                            "max_bid": acc.max_bid,
                            "min_ask": acc.min_ask,
                            "max_ask": acc.max_ask,
                            "state": acc.state,
                        }),
                    );
                }
            }
        } else if force_plugin_sync {
            // Non-play seek / jump / step / warm-up: notify plugins immediately (count = 0 so SL/TP guards ignore it)
            self.shared.emit_snapshot_if_due(true);
            let cur_bid = snapshot_after.bid.unwrap_or(0.0);
            let cur_ask = snapshot_after.ask.unwrap_or(cur_bid);
            self.kernel.emit_action(
                "tick.batch",
                &json!({
                    "symbol": snapshot_after.symbol.clone().unwrap_or_default(),
                    "digits": snapshot_after.digits,
                    "count": 0,
                    "first_utc_sec": snapshot_after.utc_sec,
                    "last_utc_sec": snapshot_after.utc_sec,
                    "last_chart_ms": snapshot_after.chart_ms,
                    "last_bid": cur_bid,
                    "last_ask": cur_ask,
                    "min_bid": cur_bid,
                    "max_bid": cur_bid,
                    "min_ask": cur_ask,
                    "max_ask": cur_ask,
                    "state": snapshot_after.state,
                }),
            );
        } else if state_changed {
            self.shared.emit_snapshot_if_due(true);
        }

        // 4. Pump plugin timers
        self.kernel.pump_timers(self.shared.elapsed_ms());

        // 5. Refresh desktop_state.json heartbeat every 1000 ms so MT5 EA auto-launch knows we are alive
        //    + refresh live MT5 HWND for focus-scoped CapsLock intercept
        let elapsed = self.shared.elapsed_ms();
        let prev_hb = self.shared.last_desktop_hb_ms.load(Ordering::Relaxed);
        if prev_hb == 0 || elapsed.saturating_sub(prev_hb) >= 1000 {
            self.shared
                .last_desktop_hb_ms
                .store(elapsed.max(1), Ordering::Relaxed);
            self.write_desktop_heartbeat();
            let cur_hwnd = self.shared.smart_z_order.mt5_hwnd.load(Ordering::Relaxed);
            let cur_pid = self.shared.smart_z_order.mt5_pid.load(Ordering::Relaxed);
            let (mt5_hwnd, mt5_pid) = if crate::win32_anchor::is_window_alive(cur_hwnd) && cur_pid != 0 {
                (cur_hwnd, cur_pid)
            } else {
                crate::win32_anchor::find_mt5_main_window().unwrap_or((0, 0))
            };
            self.shared
                .capslock_guard
                .mt5_hwnd
                .store(mt5_hwnd, Ordering::Relaxed);
            self.shared
                .capslock_guard
                .mt5_pid
                .store(mt5_pid, Ordering::Relaxed);
            self.shared
                .smart_z_order
                .mt5_hwnd
                .store(mt5_hwnd, Ordering::Relaxed);
            self.shared
                .smart_z_order
                .mt5_pid
                .store(mt5_pid, Ordering::Relaxed);
            self.shared.logger.update_replay_context(
                Some(i64::from(snapshot_after.utc_sec)),
                None,
                snapshot_after.symbol.clone(),
            );
        }

        // 6. Configurable auto-save verified checkpoint (`keep_backups = 10` default)
        //    Offloaded off the tick_pump_step critical path so playback never stalls.
        let (interval_sec, has_active_save) = {
            let ws = self.shared.workspace.lock().unwrap_or_else(|e| e.into_inner());
            (ws.auto_save_interval_sec, ws.active_save.is_some())
        };
        if interval_sec > 0 && has_active_save {
            let prev_as = self.shared.last_auto_save_ms.load(Ordering::Relaxed);
            if elapsed.saturating_sub(prev_as) >= interval_sec * 1000
                && self
                    .shared
                    .auto_save_in_flight
                    .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
                    .is_ok()
            {
                self.shared.last_auto_save_ms.store(elapsed.max(1), Ordering::Relaxed);
                let shared_bg = self.shared.clone();
                std::thread::Builder::new()
                    .name("mt5tickdesk-autosave".to_string())
                    .spawn(move || {
                        let res = {
                            let mut ws = shared_bg.workspace.lock().unwrap_or_else(|e| e.into_inner());
                            ws.create_checkpoint(true)
                        };
                        match res {
                            Ok(entry) => {
                                shared_bg.logger.span(
                                    "INFO",
                                    "workspace",
                                    None,
                                    "workspace.autoSave",
                                    None,
                                    None,
                                    None,
                                    Some(json!({ "backupId": entry.id, "files": entry.file_count })),
                                    None,
                                );
                                shared_bg.emit_json("workspace:autosaved", json!(entry));
                            }
                            Err(err) => {
                                shared_bg
                                    .logger
                                    .warn("workspace", format!("Auto-save skipped: {err}"));
                            }
                        }
                        shared_bg.auto_save_in_flight.store(false, Ordering::Release);
                    })
                    .unwrap_or_else(|_| {
                        self.shared.auto_save_in_flight.store(false, Ordering::Release);
                        std::thread::spawn(|| {})
                    });
            }
        }
    }

    pub fn write_desktop_heartbeat(&self) {
        let Some(common) = self.shared.common_path.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
            return;
        };
        let dir = common.join("CleanReplay");
        let _ = fs::create_dir_all(&dir);
        let payload = json!({
            "ts_utc_ms": now_utc_ms(),
            "pid": std::process::id(),
        });
        if let Ok(bytes) = serde_json::to_vec(&payload) {
            let _ = cleanreplay_core::seams::atomic_write_path(
                &dir.join("desktop_state.json"),
                &bytes,
            );
        }
    }

    fn replay_handle_bridge_status(&self, st: BridgeStatus) {
        let mut r = self.shared.replay.lock().unwrap_or_else(|e| e.into_inner());
        r.on_bridge_heartbeat(st.is_connected());
    }

    /// Dispatches `onBeforeClose` hook cleanly to all active plugins and sends `Shutdown` to MT5.
    pub fn handle_before_close(&self) {
        let snap = self.shared.replay.lock().unwrap_or_else(|e| e.into_inner()).snapshot();
        let acked_utc = self
            .shared
            .replay
            .lock().unwrap_or_else(|e| e.into_inner())
            .acked_cursor()
            .map(|c| c.unix_sec)
            .filter(|&u| u > 0)
            .unwrap_or(snap.utc_sec);
        self.kernel.emit_action(
            "onBeforeClose",
            &json!({
                "ts_utc_ms": now_utc_ms(),
                "state": snap.state,
                "utc_sec": acked_utc,
            }),
        );
        let _ = self.shared.send_ipc_command(
            IpcAction::Shutdown,
            &cleanreplay_bridge::ShutdownPayload { close_charts: false },
        );
        if let Some(common) = self.shared.common_path.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            let _ = fs::remove_file(common.join("CleanReplay").join("desktop_state.json"));
        }
    }
}

pub fn mt5_symbol_name(symbol: &str) -> String {
    if symbol.starts_with("RPL_") {
        symbol.to_string()
    } else {
        format!("RPL_{symbol}")
    }
}

pub fn parse_hotkey_combo(combo: &str, command_id: &str) -> Option<BridgeHotkeyBinding> {
    let raw = combo.trim();
    if raw.is_empty() || command_id.is_empty() {
        return None;
    }
    let mut ctrl = false;
    let mut shift = false;
    let mut alt = false;
    let mut key = String::new();

    if raw == "+" {
        key = "+".to_string();
    } else {
        let tokens: Vec<&str> = raw.split('+').collect();
        for (i, tok_raw) in tokens.iter().enumerate() {
            let tok = tok_raw.trim();
            if tok.is_empty() && i == tokens.len() - 1 && tokens.len() >= 2 {
                key = "+".to_string();
                break;
            }
            if tok.is_empty() {
                continue;
            }
            let low = tok.to_ascii_lowercase();
            match low.as_str() {
                "ctrl" | "control" => ctrl = true,
                "shift" => shift = true,
                "alt" => alt = true,
                "space" => key = "Space".to_string(),
                "enter" | "return" => key = "Enter".to_string(),
                "esc" | "escape" => key = "Escape".to_string(),
                _ if tok.len() == 1 => key = tok.to_ascii_uppercase(),
                _ => key = tok.to_string(),
            }
        }
    }
    if key.is_empty() {
        return None;
    }
    Some(BridgeHotkeyBinding {
        key,
        ctrl,
        shift,
        alt,
        command_id: command_id.to_string(),
    })
}

fn load_disabled_set(config_dir: &Path) -> HashSet<String> {
    let path = config_dir.join("disabled-plugins.json");
    let Ok(bytes) = fs::read(path) else {
        return HashSet::new();
    };
    serde_json::from_slice::<Vec<String>>(&bytes)
        .map(|v| v.into_iter().collect())
        .unwrap_or_default()
}

fn load_app_settings(config_dir: &Path) -> AppSettings {
    let path = config_dir.join("settings.json");
    let Ok(bytes) = fs::read(path) else {
        return AppSettings::default();
    };
    serde_json::from_slice::<AppSettings>(&bytes).unwrap_or_default()
}

pub(crate) fn compute_batch_bid_bounds(batches: &[TickBatch], fallback_bid: f64) -> (f64, f64) {
    let mut min_bid = f64::INFINITY;
    let mut max_bid = f64::NEG_INFINITY;
    for b in batches {
        for t in &b.ticks {
            if t.bid.is_finite() {
                if t.bid < min_bid {
                    min_bid = t.bid;
                }
                if t.bid > max_bid {
                    max_bid = t.bid;
                }
            }
        }
    }
    if min_bid.is_finite() && max_bid.is_finite() {
        (min_bid, max_bid)
    } else {
        (fallback_bid, fallback_bid)
    }
}

pub(crate) fn price_crossed_range(prev_bid: f64, min_bid: f64, max_bid: f64, target_p: f64) -> bool {
    let range_min = min_bid.min(prev_bid);
    let range_max = max_bid.max(prev_bid);
    if prev_bid < target_p {
        max_bid >= target_p || range_max >= target_p
    } else if prev_bid > target_p {
        min_bid <= target_p || range_min <= target_p
    } else {
        false
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedFsGrant {
    #[serde(flatten)]
    entry: FsGrantEntry,
    #[serde(default)]
    owner_plugin_id: Option<String>,
}

fn load_fs_grants(config_dir: &Path, registry: &FsAskTokenRegistry) -> HashMap<String, String> {
    let mut owners = HashMap::new();
    let path = config_dir.join("fs-grants.json");
    let Ok(bytes) = fs::read(path) else {
        return owners;
    };
    if let Ok(grants) = serde_json::from_slice::<Vec<PersistedFsGrant>>(&bytes) {
        let raw_entries: Vec<FsGrantEntry> = grants.iter().map(|g| g.entry.clone()).collect();
        registry.import_grants(&raw_entries);
        // Only bind owners for tokens explicitly carrying owner_plugin_id;
        // legacy entries without an owner fail closed until re-granted.
        for g in grants {
            if let Some(owner) = g.owner_plugin_id.filter(|s| !s.is_empty()) {
                owners.insert(g.entry.token, owner);
            }
        }
    }
    owners
}
