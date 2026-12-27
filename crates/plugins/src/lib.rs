pub mod hooks;
pub mod inspector;
pub mod lifecycle;
pub mod manifest;
pub mod registry;
pub mod sandbox;
pub mod theme_sanitize;

use chrono::{DateTime, FixedOffset, Timelike};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::Instant;

use crate::hooks::{HookEntry, HookRegistry, InterceptOutcome};
use crate::inspector::{MemoryGovernorSnapshot, PluginInspectorSnapshot, PluginMemoryEntry, ReloadReport};
use crate::lifecycle::{DisposerAction, PluginLifecycleRecord, PluginState, TimerRegistry};
use crate::manifest::{ActivationTrigger, InjectSpec, Permission, PluginManifest, UiSlot};
use crate::registry::ServiceRegistry;
use crate::sandbox::PluginSandbox;
use crate::theme_sanitize::{sanitize_theme_css, SanitizedTheme};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PluginError {
    ManifestInvalid(String),
    CyclicDependency(Vec<String>),
    MissingRequiredService { plugin_id: String, service: String },
    ServiceNotFound(String),
    PermissionDenied { plugin_id: String, permission: String },
    Timeout { plugin_id: String, max_exec_ms: u64 },
    MemoryExceeded { plugin_id: String, max_memory_mb: u32 },
    JsException { plugin_id: String, message: String },
    NotFound(String),
    NotActive(String),
    HostError(String),
    Io(String),
}

impl fmt::Display for PluginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ManifestInvalid(msg) => write!(f, "ManifestInvalid: {msg}"),
            Self::CyclicDependency(ids) => write!(f, "CyclicDependency: {}", ids.join(" -> ")),
            Self::MissingRequiredService { plugin_id, service } => {
                write!(f, "MissingRequiredService: plugin '{plugin_id}' requires '{service}'")
            }
            Self::ServiceNotFound(svc) => write!(f, "ServiceNotFound: '{svc}'"),
            Self::PermissionDenied {
                plugin_id,
                permission,
            } => write!(f, "PermissionDenied: plugin '{plugin_id}' lacks '{permission}'"),
            Self::Timeout {
                plugin_id,
                max_exec_ms,
            } => write!(f, "Timeout: plugin '{plugin_id}' exceeded {max_exec_ms}ms"),
            Self::MemoryExceeded {
                plugin_id,
                max_memory_mb,
            } => write!(f, "MemoryExceeded: plugin '{plugin_id}' exceeded {max_memory_mb}MB"),
            Self::JsException { plugin_id, message } => {
                write!(f, "JsException in '{plugin_id}': {message}")
            }
            Self::NotFound(id) => write!(f, "PluginNotFound: '{id}'"),
            Self::NotActive(id) => write!(f, "PluginNotActive: '{id}'"),
            Self::HostError(msg) => write!(f, "HostError: {msg}"),
            Self::Io(msg) => write!(f, "IoError: {msg}"),
        }
    }
}

impl std::error::Error for PluginError {}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DirEntryInfo {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FsStat {
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TzConversionResult {
    pub utc_sec: i64,
    pub chart_sec: i64,
    pub chart_ms: i64,
    pub offset_minutes: i32,
    pub date_iso: String,
    pub time_hms: String,
}

/// Host abstraction separating `crates/plugins` from `crates/core`, `crates/bridge`, and `src-tauri`.
pub trait HostApi: Send + Sync {
    // Replay primitives
    fn replay_state(&self) -> Result<serde_json::Value, PluginError>;
    fn replay_get_cursor(&self) -> Result<Option<serde_json::Value>, PluginError>;
    fn replay_play(&self) -> Result<(), PluginError>;
    fn replay_pause(&self) -> Result<(), PluginError>;
    fn replay_set_speed(&self, speed: f64) -> Result<(), PluginError>;
    fn replay_step_ticks(&self, ticks: u32) -> Result<(), PluginError>;
    fn replay_step_bars(&self, bars: u32, tf_seconds: u32) -> Result<(), PluginError>;
    fn replay_seek_utc(&self, utc_sec: i64, opts: serde_json::Value) -> Result<(), PluginError>;
    fn replay_restore_cursor(&self, cursor: serde_json::Value) -> Result<(), PluginError>;

    // Chart primitives (objects namespaced as CR_PLG_<namespace>_<id>)
    fn chart_set_object(&self, namespace: &str, obj: serde_json::Value) -> Result<(), PluginError>;
    fn chart_delete_object(&self, namespace: &str, id: &str) -> Result<(), PluginError>;
    fn chart_clear_namespace(&self, namespace: &str) -> Result<(), PluginError>;
    fn chart_export_drawings(&self) -> Result<serde_json::Value, PluginError>;
    fn chart_import_drawings(
        &self,
        drawings: serde_json::Value,
        replace_all: bool,
    ) -> Result<(), PluginError>;
    fn chart_save_template(&self, chart_tf: &str) -> Result<Vec<u8>, PluginError>;
    fn chart_apply_template(&self, chart_tf: &str, bytes: &[u8]) -> Result<(), PluginError>;
    fn chart_screenshot(
        &self,
        chart_tf: &str,
        opts: serde_json::Value,
    ) -> Result<String, PluginError>;

    // Kernel seams
    fn kernel_register_data_provider(
        &self,
        plugin_id: &str,
        plan: serde_json::Value,
    ) -> Result<u64, PluginError>;
    fn kernel_unregister_data_provider(
        &self,
        plugin_id: &str,
        handle: u64,
    ) -> Result<(), PluginError>;
    fn kernel_register_time_projector(
        &self,
        plugin_id: &str,
        proj: serde_json::Value,
    ) -> Result<u64, PluginError>;
    fn kernel_unregister_time_projector(
        &self,
        plugin_id: &str,
        handle: u64,
    ) -> Result<(), PluginError>;

    // UI, commands & notices
    fn ui_render(
        &self,
        plugin_id: &str,
        widget_id: &str,
        spec: serde_json::Value,
    ) -> Result<(), PluginError>;
    fn ui_remove_widget(&self, plugin_id: &str, widget_id: &str) -> Result<(), PluginError>;
    fn ui_post(
        &self,
        plugin_id: &str,
        widget_id: &str,
        message: serde_json::Value,
    ) -> Result<(), PluginError>;
    fn register_command(&self, plugin_id: &str, command_id: &str) -> Result<(), PluginError>;
    fn unregister_command(&self, plugin_id: &str, command_id: &str) -> Result<(), PluginError>;
    fn show_notice(&self, plugin_id: &str, text: &str);

    // Plugin-owned storage
    fn storage_get(
        &self,
        plugin_id: &str,
        key: &str,
    ) -> Result<Option<serde_json::Value>, PluginError>;
    fn storage_set(
        &self,
        plugin_id: &str,
        key: &str,
        value: serde_json::Value,
    ) -> Result<(), PluginError>;
    fn storage_get_bytes(&self, plugin_id: &str, key: &str) -> Result<Option<Vec<u8>>, PluginError>;
    fn storage_set_bytes(
        &self,
        plugin_id: &str,
        key: &str,
        bytes: &[u8],
    ) -> Result<(), PluginError>;

    // Capability-token FS (fs:ask)
    fn fs_pick_open(
        &self,
        plugin_id: &str,
        filters: serde_json::Value,
    ) -> Result<Option<String>, PluginError>;
    fn fs_pick_save(
        &self,
        plugin_id: &str,
        default_name: &str,
        filters: serde_json::Value,
    ) -> Result<Option<String>, PluginError>;
    fn fs_pick_folder(&self, plugin_id: &str) -> Result<Option<String>, PluginError>;
    fn fs_list_dir(
        &self,
        plugin_id: &str,
        dir_token: &str,
        opts: serde_json::Value,
    ) -> Result<Vec<DirEntryInfo>, PluginError>;
    fn fs_read_picked(&self, plugin_id: &str, file_token: &str) -> Result<Vec<u8>, PluginError>;
    fn fs_read_slice(
        &self,
        plugin_id: &str,
        file_token: &str,
        offset: u64,
        len: usize,
    ) -> Result<Vec<u8>, PluginError>;
    fn fs_write_atomic(
        &self,
        plugin_id: &str,
        file_token: &str,
        bytes: &[u8],
    ) -> Result<(), PluginError>;
    fn fs_write_atomic_in_dir(
        &self,
        plugin_id: &str,
        dir_token: &str,
        rel_path: &str,
        bytes: &[u8],
    ) -> Result<(), PluginError>;
    fn fs_read_in_dir(
        &self,
        plugin_id: &str,
        dir_token: &str,
        rel_path: &str,
    ) -> Result<Vec<u8>, PluginError>;
    fn fs_copy_in_dir(
        &self,
        plugin_id: &str,
        dir_token: &str,
        src_rel: &str,
        dst_rel: &str,
    ) -> Result<(), PluginError>;
    fn fs_remove_in_dir(
        &self,
        plugin_id: &str,
        dir_token: &str,
        rel_path: &str,
    ) -> Result<(), PluginError>;
    fn fs_stat(&self, plugin_id: &str, token: &str) -> Result<FsStat, PluginError>;

    // Kernel v3: Sibling Windows (`window:create`)
    fn window_create(&self, _plugin_id: &str, _spec: serde_json::Value) -> Result<String, PluginError> {
        Err(PluginError::HostError("sibling windows not supported by host".into()))
    }
    fn window_update(&self, _plugin_id: &str, _win_id: &str, _patch: serde_json::Value) -> Result<(), PluginError> {
        Ok(())
    }
    fn window_post(&self, _plugin_id: &str, _win_id: &str, _message: serde_json::Value) -> Result<(), PluginError> {
        Ok(())
    }
    fn window_close(&self, _plugin_id: &str, _win_id: &str) -> Result<(), PluginError> {
        Ok(())
    }
    fn window_close_all_for_plugin(&self, _plugin_id: &str) {}

    // Kernel v3: Dynamic Hotkeys (`hotkey:register`)
    fn hotkey_register(&self, _plugin_id: &str, _spec: serde_json::Value) -> Result<(), PluginError> {
        Ok(())
    }
    fn hotkey_unregister(&self, _plugin_id: &str, _action_id: &str) -> Result<(), PluginError> {
        Ok(())
    }
    fn hotkey_list(&self) -> Result<serde_json::Value, PluginError> {
        Ok(serde_json::json!([]))
    }
    fn hotkey_unregister_all_for_plugin(&self, _plugin_id: &str) {}

    // Kernel v3: Save-Centric Workspace (`storage:own` / `fs:ask`)
    fn workspace_info(&self) -> Result<serde_json::Value, PluginError> {
        Ok(serde_json::json!({ "root": null, "activeSave": null }))
    }
    fn workspace_write_save_file(&self, _plugin_id: &str, _rel_path: &str, _bytes: &[u8]) -> Result<(), PluginError> {
        Err(PluginError::HostError("workspace manager not supported by host".into()))
    }
    fn workspace_read_save_file(&self, _plugin_id: &str, _rel_path: &str) -> Result<Option<Vec<u8>>, PluginError> {
        Ok(None)
    }
    fn workspace_save_snapshot_png(&self, _plugin_id: &str, _name: &str, _bytes: &[u8]) -> Result<String, PluginError> {
        Err(PluginError::HostError("workspace snapshot writer not supported by host".into()))
    }

    // Kernel v3: Opt-in Sandboxed Indexed Store (`db:own`)
    fn db_get(&self, _plugin_id: &str, _table: &str, _key: &str) -> Result<Option<serde_json::Value>, PluginError> {
        Ok(None)
    }
    fn db_set(&self, _plugin_id: &str, _table: &str, _key: &str, _val: serde_json::Value) -> Result<(), PluginError> {
        Err(PluginError::HostError("db:own not supported by host".into()))
    }
    fn db_delete(&self, _plugin_id: &str, _table: &str, _key: &str) -> Result<(), PluginError> {
        Ok(())
    }
    fn db_query_prefix(&self, _plugin_id: &str, _table: &str, _prefix: &str) -> Result<Vec<serde_json::Value>, PluginError> {
        Ok(Vec::new())
    }

    // Kernel v3: Event Trace (`trace:write` or implicit plugin span emission)
    fn trace_span_record(&self, _plugin_id: &str, _span: serde_json::Value) {}

    // Kernel v3: Controlled network fetch (`net:fetch` — default OFF)
    fn net_fetch(&self, plugin_id: &str, _url: &str, _opts: serde_json::Value) -> Result<serde_json::Value, PluginError> {
        Err(PluginError::PermissionDenied {
            plugin_id: plugin_id.to_string(),
            permission: "net:fetch disabled by default".into(),
        })
    }

    // Kernel v4: Bidirectional Chart Scene, Telemetry & Snapshot Metadata Sockets
    fn chart_set_scene(&self, _namespace: &str, _scene: serde_json::Value) -> Result<(), PluginError> {
        Ok(())
    }
    fn chart_clear_all_plugin_scenes(&self) -> Result<(), PluginError> {
        Ok(())
    }
    fn chart_viewport(&self) -> Result<Option<serde_json::Value>, PluginError> {
        Ok(None)
    }
    fn symbol_spec(&self) -> Result<Option<serde_json::Value>, PluginError> {
        Ok(None)
    }
    fn account_info(&self) -> Result<Option<serde_json::Value>, PluginError> {
        Ok(None)
    }
    fn workspace_save_snapshot_meta(
        &self,
        _plugin_id: &str,
        _snap_id: &str,
        _meta: serde_json::Value,
    ) -> Result<(), PluginError> {
        Ok(())
    }
    fn workspace_read_snapshot_meta(
        &self,
        _snap_id: &str,
    ) -> Result<Option<serde_json::Value>, PluginError> {
        Ok(None)
    }
    fn workspace_list_snapshots(&self) -> Result<Vec<String>, PluginError> {
        Ok(Vec::new())
    }
}

/// No-op mockable HostApi for standalone unit tests and headless kernel verification.
#[derive(Default)]
pub struct NullHostApi {
    storage_json: Mutex<HashMap<(String, String), serde_json::Value>>,
    storage_bytes: Mutex<HashMap<(String, String), Vec<u8>>>,
}

impl NullHostApi {
    pub fn new() -> Self {
        Self::default()
    }
}

impl HostApi for NullHostApi {
    fn replay_state(&self) -> Result<serde_json::Value, PluginError> {
        Ok(serde_json::json!({
            "state": "Idle",
            "symbol": null,
            "digits": 5,
            "speed": 1.0,
            "utc_sec": 0,
            "chart_ms": 0,
            "seq_in_sec": 0,
            "bid": null,
            "ask": null,
            "total_ticks_emitted": 0,
            "clamped_5310_count": 0,
            "day": 0,
            "start_day": 0,
            "end_day": 0
        }))
    }

    fn replay_get_cursor(&self) -> Result<Option<serde_json::Value>, PluginError> {
        Ok(None)
    }

    fn replay_play(&self) -> Result<(), PluginError> {
        Ok(())
    }

    fn replay_pause(&self) -> Result<(), PluginError> {
        Ok(())
    }

    fn replay_set_speed(&self, _speed: f64) -> Result<(), PluginError> {
        Ok(())
    }

    fn replay_step_ticks(&self, _ticks: u32) -> Result<(), PluginError> {
        Ok(())
    }

    fn replay_step_bars(&self, _bars: u32, _tf_seconds: u32) -> Result<(), PluginError> {
        Ok(())
    }

    fn replay_seek_utc(&self, _utc_sec: i64, _opts: serde_json::Value) -> Result<(), PluginError> {
        Ok(())
    }

    fn replay_restore_cursor(&self, _cursor: serde_json::Value) -> Result<(), PluginError> {
        Ok(())
    }

    fn chart_set_object(&self, _namespace: &str, _obj: serde_json::Value) -> Result<(), PluginError> {
        Ok(())
    }

    fn chart_delete_object(&self, _namespace: &str, _id: &str) -> Result<(), PluginError> {
        Ok(())
    }

    fn chart_clear_namespace(&self, _namespace: &str) -> Result<(), PluginError> {
        Ok(())
    }

    fn chart_export_drawings(&self) -> Result<serde_json::Value, PluginError> {
        Ok(serde_json::json!([]))
    }

    fn chart_import_drawings(
        &self,
        _drawings: serde_json::Value,
        _replace_all: bool,
    ) -> Result<(), PluginError> {
        Ok(())
    }

    fn chart_save_template(&self, _chart_tf: &str) -> Result<Vec<u8>, PluginError> {
        Ok(Vec::new())
    }

    fn chart_apply_template(&self, _chart_tf: &str, _bytes: &[u8]) -> Result<(), PluginError> {
        Ok(())
    }

    fn chart_screenshot(
        &self,
        _chart_tf: &str,
        _opts: serde_json::Value,
    ) -> Result<String, PluginError> {
        Ok(String::new())
    }

    fn kernel_register_data_provider(
        &self,
        _plugin_id: &str,
        _plan: serde_json::Value,
    ) -> Result<u64, PluginError> {
        Ok(1)
    }

    fn kernel_unregister_data_provider(
        &self,
        _plugin_id: &str,
        _handle: u64,
    ) -> Result<(), PluginError> {
        Ok(())
    }

    fn kernel_register_time_projector(
        &self,
        _plugin_id: &str,
        _proj: serde_json::Value,
    ) -> Result<u64, PluginError> {
        Ok(1)
    }

    fn kernel_unregister_time_projector(
        &self,
        _plugin_id: &str,
        _handle: u64,
    ) -> Result<(), PluginError> {
        Ok(())
    }

    fn ui_render(
        &self,
        _plugin_id: &str,
        _widget_id: &str,
        _spec: serde_json::Value,
    ) -> Result<(), PluginError> {
        Ok(())
    }

    fn ui_remove_widget(&self, _plugin_id: &str, _widget_id: &str) -> Result<(), PluginError> {
        Ok(())
    }

    fn ui_post(
        &self,
        _plugin_id: &str,
        _widget_id: &str,
        _message: serde_json::Value,
    ) -> Result<(), PluginError> {
        Ok(())
    }

    fn register_command(&self, _plugin_id: &str, _command_id: &str) -> Result<(), PluginError> {
        Ok(())
    }

    fn unregister_command(&self, _plugin_id: &str, _command_id: &str) -> Result<(), PluginError> {
        Ok(())
    }

    fn show_notice(&self, _plugin_id: &str, _text: &str) {}

    fn storage_get(
        &self,
        plugin_id: &str,
        key: &str,
    ) -> Result<Option<serde_json::Value>, PluginError> {
        Ok(self
            .storage_json
            .lock().unwrap_or_else(|e| e.into_inner())
            .get(&(plugin_id.to_string(), key.to_string()))
            .cloned())
    }

    fn storage_set(
        &self,
        plugin_id: &str,
        key: &str,
        value: serde_json::Value,
    ) -> Result<(), PluginError> {
        self.storage_json
            .lock().unwrap_or_else(|e| e.into_inner())
            .insert((plugin_id.to_string(), key.to_string()), value);
        Ok(())
    }

    fn storage_get_bytes(&self, plugin_id: &str, key: &str) -> Result<Option<Vec<u8>>, PluginError> {
        Ok(self
            .storage_bytes
            .lock().unwrap_or_else(|e| e.into_inner())
            .get(&(plugin_id.to_string(), key.to_string()))
            .cloned())
    }

    fn storage_set_bytes(
        &self,
        plugin_id: &str,
        key: &str,
        bytes: &[u8],
    ) -> Result<(), PluginError> {
        self.storage_bytes
            .lock().unwrap_or_else(|e| e.into_inner())
            .insert((plugin_id.to_string(), key.to_string()), bytes.to_vec());
        Ok(())
    }

    fn fs_pick_open(
        &self,
        _plugin_id: &str,
        _filters: serde_json::Value,
    ) -> Result<Option<String>, PluginError> {
        Ok(None)
    }

    fn fs_pick_save(
        &self,
        _plugin_id: &str,
        _default_name: &str,
        _filters: serde_json::Value,
    ) -> Result<Option<String>, PluginError> {
        Ok(None)
    }

    fn fs_pick_folder(&self, _plugin_id: &str) -> Result<Option<String>, PluginError> {
        Ok(None)
    }

    fn fs_list_dir(
        &self,
        _plugin_id: &str,
        _dir_token: &str,
        _opts: serde_json::Value,
    ) -> Result<Vec<DirEntryInfo>, PluginError> {
        Ok(Vec::new())
    }

    fn fs_read_picked(&self, _plugin_id: &str, _file_token: &str) -> Result<Vec<u8>, PluginError> {
        Err(PluginError::HostError("no file token in NullHostApi".into()))
    }

    fn fs_read_slice(
        &self,
        _plugin_id: &str,
        _file_token: &str,
        _offset: u64,
        _len: usize,
    ) -> Result<Vec<u8>, PluginError> {
        Err(PluginError::HostError("no file token in NullHostApi".into()))
    }

    fn fs_write_atomic(
        &self,
        _plugin_id: &str,
        _file_token: &str,
        _bytes: &[u8],
    ) -> Result<(), PluginError> {
        Err(PluginError::HostError("no file token in NullHostApi".into()))
    }

    fn fs_write_atomic_in_dir(
        &self,
        _plugin_id: &str,
        _dir_token: &str,
        _rel_path: &str,
        _bytes: &[u8],
    ) -> Result<(), PluginError> {
        Err(PluginError::HostError("no dir token in NullHostApi".into()))
    }

    fn fs_read_in_dir(
        &self,
        _plugin_id: &str,
        _dir_token: &str,
        _rel_path: &str,
    ) -> Result<Vec<u8>, PluginError> {
        Err(PluginError::HostError("no dir token in NullHostApi".into()))
    }

    fn fs_copy_in_dir(
        &self,
        _plugin_id: &str,
        _dir_token: &str,
        _src_rel: &str,
        _dst_rel: &str,
    ) -> Result<(), PluginError> {
        Err(PluginError::HostError("no dir token in NullHostApi".into()))
    }

    fn fs_remove_in_dir(
        &self,
        _plugin_id: &str,
        _dir_token: &str,
        _rel_path: &str,
    ) -> Result<(), PluginError> {
        Err(PluginError::HostError("no dir token in NullHostApi".into()))
    }

    fn fs_stat(&self, _plugin_id: &str, _token: &str) -> Result<FsStat, PluginError> {
        Err(PluginError::HostError("no fs token in NullHostApi".into()))
    }
}

#[derive(Debug, Clone)]
pub struct PluginPackage {
    pub manifest: PluginManifest,
    pub main_js: Option<String>,
    pub theme_css: Option<String>,
    pub locales: HashMap<String, serde_json::Value>,
    pub root_dir: Option<PathBuf>,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

pub fn tz_convert(
    utc_sec: i64,
    iana_zone: &str,
    extra_offset_minutes: Option<i32>,
) -> Result<TzConversionResult, PluginError> {
    let utc_dt = DateTime::from_timestamp(utc_sec, 0)
        .ok_or_else(|| PluginError::HostError(format!("invalid utc_sec: {utc_sec}")))?;

    let base_offset_sec = if iana_zone.eq_ignore_ascii_case("NY_CLOSE_EET") {
        let ny: Tz = "America/New_York"
            .parse()
            .map_err(|e| PluginError::HostError(format!("tz parse error: {e}")))?;
        let local = utc_dt.with_timezone(&ny);
        use chrono::Offset;
        local.offset().fix().local_minus_utc() + 7 * 3600
    } else if iana_zone.eq_ignore_ascii_case("CUSTOM_OFFSET")
        || iana_zone.eq_ignore_ascii_case("UTC")
    {
        0
    } else if let Some(rest) = iana_zone
        .strip_prefix("UTC+")
        .or_else(|| iana_zone.strip_prefix("UTC-"))
    {
        let sign = if iana_zone.starts_with("UTC-") { -1 } else { 1 };
        let (hours, mins): (i32, i32) = if let Some((h_str, m_str)) = rest.split_once(':') {
            let h: i32 = h_str
                .parse()
                .map_err(|_| PluginError::HostError(format!("invalid UTC offset zone: {iana_zone}")))?;
            let m: i32 = m_str
                .parse()
                .map_err(|_| PluginError::HostError(format!("invalid UTC offset zone: {iana_zone}")))?;
            if !(0..=14).contains(&h) || !(0..60).contains(&m) {
                return Err(PluginError::HostError(format!("UTC offset out of range: {iana_zone}")));
            }
            (h, m)
        } else {
            let h: i32 = rest
                .parse()
                .map_err(|_| PluginError::HostError(format!("invalid UTC offset zone: {iana_zone}")))?;
            if !(0..=14).contains(&h) {
                return Err(PluginError::HostError(format!("UTC offset out of range: {iana_zone}")));
            }
            (h, 0)
        };
        sign * (hours * 3600 + mins * 60)
    } else {
        let tz: Tz = iana_zone
            .parse()
            .map_err(|_| PluginError::HostError(format!("unknown IANA zone: {iana_zone}")))?;
        let local = utc_dt.with_timezone(&tz);
        use chrono::Offset;
        local.offset().fix().local_minus_utc()
    };

    let extra_sec = extra_offset_minutes
        .unwrap_or(0)
        .clamp(-840, 840)
        .checked_mul(60)
        .ok_or_else(|| PluginError::HostError("extra offset overflow".into()))?;
    let total_offset_sec = base_offset_sec.saturating_add(extra_sec);
    let offset = FixedOffset::east_opt(total_offset_sec).ok_or_else(|| {
        PluginError::HostError(format!("offset out of range: {total_offset_sec}s"))
    })?;
    let projected = utc_dt.with_timezone(&offset);
    let chart_sec = utc_sec + i64::from(total_offset_sec);

    Ok(TzConversionResult {
        utc_sec,
        chart_sec,
        chart_ms: chart_sec * 1000,
        offset_minutes: total_offset_sec / 60,
        date_iso: projected.format("%Y-%m-%d").to_string(),
        time_hms: format!(
            "{:02}:{:02}:{:02}",
            projected.hour(),
            projected.minute(),
            projected.second()
        ),
    })
}

pub(crate) struct KernelInner {
    pub registry: ServiceRegistry,
    pub hooks: HookRegistry,
    pub timers: TimerRegistry,
    pub lifecycles: HashMap<String, PluginLifecycleRecord>,
    pub themes: HashMap<String, SanitizedTheme>,
    pub sources: HashMap<String, PluginPackage>,
    /// Tracks command_id -> plugin_id for registered command callbacks.
    pub command_owners: HashMap<String, (String, u64)>,
    /// Tracks (plugin_id, widget_id) -> callback_ref for UI message listeners.
    pub ui_message_handlers: HashMap<(String, String), Vec<u64>>,
    pub active_lang: String,
    pub active_dir: String,
    pub now_ms: u64,
}

impl Default for KernelInner {
    fn default() -> Self {
        Self {
            registry: ServiceRegistry::new(),
            hooks: HookRegistry::new(),
            timers: TimerRegistry::new(),
            lifecycles: HashMap::new(),
            themes: HashMap::new(),
            sources: HashMap::new(),
            command_owners: HashMap::new(),
            ui_message_handlers: HashMap::new(),
            active_lang: "en".to_string(),
            active_dir: "ltr".to_string(),
            now_ms: 0,
        }
    }
}

pub(crate) struct KernelShared {
    pub host: Arc<dyn HostApi>,
    pub inner: Mutex<KernelInner>,
    pub sandboxes: Mutex<HashMap<String, Arc<Mutex<PluginSandbox>>>>,
    /// Reentrant-per-thread kernel execution gate preventing cross-plugin AB-BA deadlocks.
    pub exec_mutex: Mutex<()>,
}

/// Reentrant execution gate keeping `exec_mutex` outermost across callbacks,
/// service RPCs, activation, and teardown. Drains thread-local deferred teardowns
/// once the outermost frame unwinds and all `Mutex<PluginSandbox>` guards are dropped.
struct ExecGuard<'a> {
    shared: &'a Arc<KernelShared>,
    mutex_guard: Option<std::sync::MutexGuard<'a, ()>>,
}

impl<'a> ExecGuard<'a> {
    fn enter(shared: &'a Arc<KernelShared>) -> Self {
        let mutex_guard = if sandbox::exec_lock_depth() == 0 {
            Some(shared.exec_mutex.lock().unwrap_or_else(|e| e.into_inner()))
        } else {
            None
        };
        sandbox::enter_exec_lock();
        Self {
            shared,
            mutex_guard,
        }
    }
}

impl Drop for ExecGuard<'_> {
    fn drop(&mut self) {
        sandbox::leave_exec_lock();
        if !std::thread::panicking()
            && sandbox::exec_lock_depth() == 0
            && self.mutex_guard.is_some()
        {
            loop {
                let pending = sandbox::take_deferred_teardowns();
                if pending.is_empty() {
                    break;
                }
                for (pid, final_state, fault_error) in pending {
                    self.shared
                        .teardown_single_locked(&pid, final_state, fault_error);
                }
            }
        }
    }
}

impl KernelShared {
    pub fn check_permission(
        &self,
        plugin_id: &str,
        perm: Permission,
    ) -> Result<(), PluginError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let manifest = inner
            .registry
            .manifest(plugin_id)
            .ok_or_else(|| PluginError::NotFound(plugin_id.to_string()))?;
        if manifest.has_permission(perm) {
            Ok(())
        } else {
            Err(PluginError::PermissionDenied {
                plugin_id: plugin_id.to_string(),
                permission: perm.as_str().to_string(),
            })
        }
    }

    pub fn is_healthy_active(&self, plugin_id: &str) -> bool {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.lifecycles.get(plugin_id).is_some_and(|lc| {
            matches!(lc.state, PluginState::Active | PluginState::Activating)
        })
    }

    pub fn push_log(&self, plugin_id: &str, level: &str, msg: String) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let ts_ms = inner.now_ms;
        if let Some(lc) = inner.lifecycles.get_mut(plugin_id) {
            lc.push_log(level, msg, ts_ms);
        }
    }

    pub fn get_sandbox(&self, plugin_id: &str) -> Option<Arc<Mutex<PluginSandbox>>> {
        self.sandboxes.lock().unwrap_or_else(|e| e.into_inner()).get(plugin_id).cloned()
    }

    pub(crate) fn handle_plugin_fault(self: &Arc<Self>, plugin_id: &str, err: &PluginError) {
        let dependents = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(lc) = inner.lifecycles.get_mut(plugin_id) {
                lc.last_error = Some(err.to_string());
                lc.transition(PluginState::Faulted);
            }
            inner.registry.cascade_dependents(plugin_id)
        };
        for dep in dependents {
            self.teardown_single(&dep, PluginState::Registered, None);
        }
        self.teardown_single(plugin_id, PluginState::Faulted, Some(err.to_string()));
    }

    pub(crate) fn teardown_single(
        self: &Arc<Self>,
        plugin_id: &str,
        final_state: PluginState,
        fault_error: Option<String>,
    ) {
        let _exec_guard = ExecGuard::enter(self);
        if sandbox::is_active_on_current_thread(plugin_id) {
            // Defer dropping/locking the active sandbox until its enclosing frame unwinds
            // to prevent Mutex<PluginSandbox> self-deadlock and dangling Ctx references.
            sandbox::queue_deferred_teardown(plugin_id.to_string(), final_state, fault_error);
            return;
        }
        self.teardown_single_locked(plugin_id, final_state, fault_error);
    }

    fn teardown_single_locked(
        &self,
        plugin_id: &str,
        final_state: PluginState,
        fault_error: Option<String>,
    ) {
        // Keep exec_lock_depth > 0 so JS disposers re-entering kernel APIs never self-deadlock on exec_mutex.
        sandbox::enter_exec_lock();
        struct DepthPop;
        impl Drop for DepthPop {
            fn drop(&mut self) {
                sandbox::leave_exec_lock();
            }
        }
        let _pop = DepthPop;

        let (actions, mut widgets, mut commands) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let lc = match inner.lifecycles.get_mut(plugin_id) {
                Some(lc) => lc,
                None => return,
            };
            if lc.state == PluginState::Registered && fault_error.is_none() {
                return;
            }
            lc.transition(PluginState::Suspending);
            let actions = lc.effects.drain_lifo();
            let widgets = std::mem::take(&mut lc.ui_widgets);
            let commands = std::mem::take(&mut lc.commands);
            (actions, widgets, commands)
        };

        let sandbox_opt = self.sandboxes.lock().unwrap_or_else(|e| e.into_inner()).remove(plugin_id);

        // Execute all EffectStack disposers in exact LIFO order
        for action in actions {
            match action {
                DisposerAction::JsEffect { effect_id } => {
                    if let Some(sb) = &sandbox_opt {
                        if let Err(e) = sb.lock().unwrap_or_else(|e| e.into_inner()).run_disposer(effect_id) {
                            self.push_log(
                                plugin_id,
                                "error",
                                format!("effect disposer #{effect_id} error: {e}"),
                            );
                        }
                    }
                }
                DisposerAction::Timer { timer_id } => {
                    self.inner.lock().unwrap_or_else(|e| e.into_inner()).timers.cancel(plugin_id, timer_id);
                }
                DisposerAction::Hook { hook_id } => {
                    self.inner.lock().unwrap_or_else(|e| e.into_inner()).hooks.remove_hook(hook_id);
                }
                DisposerAction::UiWidget { widget_id } => {
                    widgets.retain(|w| w != &widget_id);
                    let _ = self.host.ui_remove_widget(plugin_id, &widget_id);
                }
                DisposerAction::Service { .. } => {}
                DisposerAction::Command { command_id } => {
                    commands.retain(|c| c != &command_id);
                    self.inner.lock().unwrap_or_else(|e| e.into_inner()).command_owners.remove(&command_id);
                    let _ = self.host.unregister_command(plugin_id, &command_id);
                }
                DisposerAction::Custom(f) => f(),
            }
        }

        // Sweep any remaining tracked resources for this plugin
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.hooks.remove_plugin_hooks(plugin_id);
            inner.timers.remove_plugin_timers(plugin_id);
            inner.registry.mark_inactive(plugin_id);
            inner
                .command_owners
                .retain(|_, (owner, _)| owner != plugin_id);
            inner
                .ui_message_handlers
                .retain(|(owner, _), _| owner != plugin_id);
        }
        for widget_id in widgets {
            let _ = self.host.ui_remove_widget(plugin_id, &widget_id);
        }
        for command_id in commands {
            let _ = self.host.unregister_command(plugin_id, &command_id);
        }
        let _ = self.host.chart_clear_namespace(plugin_id);
        self.host.window_close_all_for_plugin(plugin_id);
        self.host.hotkey_unregister_all_for_plugin(plugin_id);

        // Drop QuickJS sandbox cleanly (0 heap)
        drop(sandbox_opt);

        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(lc) = inner.lifecycles.get_mut(plugin_id) {
            if let Some(err) = fault_error {
                lc.last_error = Some(err);
            }
            lc.transition(final_state);
        }
    }

    pub fn invoke_callback_shared(
        self: &Arc<Self>,
        plugin_id: &str,
        cb_ref: u64,
        arg: serde_json::Value,
    ) -> Result<serde_json::Value, PluginError> {
        if sandbox::exec_lock_depth() >= 16 {
            return Err(PluginError::HostError(
                "service call recursion limit (16) exceeded".to_string(),
            ));
        }
        let _exec_guard = ExecGuard::enter(self);
        let start = Instant::now();
        let res = if sandbox::is_active_on_current_thread(plugin_id) {
            sandbox::invoke_reentrant_callback(plugin_id, cb_ref, arg)
        } else {
            let sb = self
                .get_sandbox(plugin_id)
                .ok_or_else(|| PluginError::NotActive(plugin_id.to_string()))?;
            let guard = sb.lock().unwrap_or_else(|e| e.into_inner());
            guard.invoke_callback(cb_ref, arg)
        };
        let elapsed_us = start.elapsed().as_micros() as u64;
        if let Some(lc) = self.inner.lock().unwrap_or_else(|e| e.into_inner()).lifecycles.get_mut(plugin_id) {
            lc.last_exec_us = elapsed_us;
        }
        res
    }

    pub fn call_service_method_shared(
        self: &Arc<Self>,
        provider_id: &str,
        service_name: &str,
        method: &str,
        args: Vec<serde_json::Value>,
    ) -> Result<serde_json::Value, PluginError> {
        if sandbox::exec_lock_depth() >= 16 {
            return Err(PluginError::HostError(
                "service call recursion limit (16) exceeded".to_string(),
            ));
        }
        let _exec_guard = ExecGuard::enter(self);
        if sandbox::is_active_on_current_thread(provider_id) {
            sandbox::invoke_reentrant_service_method(provider_id, service_name, method, args)
        } else {
            let sb = self
                .get_sandbox(provider_id)
                .ok_or_else(|| PluginError::NotActive(provider_id.to_string()))?;
            let guard = sb.lock().unwrap_or_else(|e| e.into_inner());
            guard.call_service_method(service_name, method, args)
        }
    }
}

const MAX_MANIFEST_BYTES: usize = 256 * 1024;
const MAX_MAIN_JS_BYTES: usize = 4 * 1024 * 1024;
use crate::theme_sanitize::MAX_THEME_CSS_BYTES;
const MAX_LOCALE_JSON_BYTES: usize = 256 * 1024;

fn read_plugin_file_capped(
    dir: &Path,
    rel: &str,
    max_bytes: usize,
    label: &str,
) -> Result<String, PluginError> {
    use std::io::Read;
    if rel.is_empty()
        || rel.contains(':')
        || rel.contains('\\')
        || rel.starts_with('/')
        || rel.split('/').any(|seg| seg == ".." || seg.is_empty())
    {
        return Err(PluginError::ManifestInvalid(format!(
            "unsafe plugin relative path '{rel}'"
        )));
    }
    let root_canon = std::fs::canonicalize(dir)
        .map_err(|e| PluginError::Io(format!("canonicalize {}: {e}", dir.display())))?;
    let candidate = dir.join(rel);
    let meta = std::fs::symlink_metadata(&candidate)
        .map_err(|e| PluginError::Io(format!("stat {}: {e}", candidate.display())))?;
    if meta.file_type().is_symlink() {
        return Err(PluginError::ManifestInvalid(format!(
            "symlink rejected inside plugin directory: '{rel}'"
        )));
    }
    if meta.len() > max_bytes as u64 {
        return Err(PluginError::ManifestInvalid(format!(
            "{label} exceeds {max_bytes} byte cap"
        )));
    }
    let cand_canon = std::fs::canonicalize(&candidate)
        .map_err(|e| PluginError::Io(format!("canonicalize {}: {e}", candidate.display())))?;
    if !cand_canon.starts_with(&root_canon) {
        return Err(PluginError::ManifestInvalid(format!(
            "plugin file escapes plugin root: '{rel}'"
        )));
    }
    let file = std::fs::File::open(&cand_canon)
        .map_err(|e| PluginError::Io(format!("open {}: {e}", cand_canon.display())))?;
    let mut raw = Vec::new();
    file.take((max_bytes as u64) + 1)
        .read_to_end(&mut raw)
        .map_err(|e| PluginError::Io(format!("read {}: {e}", cand_canon.display())))?;
    if raw.len() > max_bytes {
        return Err(PluginError::ManifestInvalid(format!(
            "{label} exceeds {max_bytes} byte cap"
        )));
    }
    String::from_utf8(raw)
        .map_err(|e| PluginError::ManifestInvalid(format!("{label} is not valid UTF-8: {e}")))
}

fn load_plugin_locales_safe(
    dir: &Path,
    manifest: &PluginManifest,
) -> Result<HashMap<String, serde_json::Value>, PluginError> {
    let mut out = HashMap::new();

    // 1. Auto-discover optional locales/*.json bundles on any plugin
    let locales_dir = dir.join("locales");
    if locales_dir.is_dir()
        && !std::fs::symlink_metadata(&locales_dir)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(true)
    {
        if let Ok(rd) = std::fs::read_dir(&locales_dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if !p.is_file() {
                    continue;
                }
                let fname = match p.file_name().and_then(|s| s.to_str()) {
                    Some(n) => n.to_string(),
                    None => continue,
                };
                if !fname.to_ascii_lowercase().ends_with(".json") {
                    continue;
                }
                let stem = fname[..fname.len() - 5].to_ascii_lowercase();
                if !manifest::is_valid_locale_code(&stem) {
                    continue;
                }
                let raw = read_plugin_file_capped(
                    dir,
                    &format!("locales/{fname}"),
                    MAX_LOCALE_JSON_BYTES,
                    &format!("locale file 'locales/{fname}'"),
                )?;
                let parsed: serde_json::Value = serde_json::from_str(&raw).map_err(|e| {
                    PluginError::ManifestInvalid(format!("invalid JSON in 'locales/{fname}': {e}"))
                })?;
                if !parsed.is_object() {
                    return Err(PluginError::ManifestInvalid(format!(
                        "locale file 'locales/{fname}' must be a JSON object"
                    )));
                }
                out.insert(stem, parsed);
            }
        }
    }

    // 2. Load any explicitly declared contributes.locales[].file bundles
    for loc in &manifest.contributes.locales {
        let key = loc.code.to_ascii_lowercase();
        if out.contains_key(&key) {
            continue;
        }
        let raw = read_plugin_file_capped(
            dir,
            &loc.file,
            MAX_LOCALE_JSON_BYTES,
            &format!("locale file '{}'", loc.file),
        )?;
        let parsed: serde_json::Value = serde_json::from_str(&raw).map_err(|e| {
            PluginError::ManifestInvalid(format!("invalid JSON in '{}': {e}", loc.file))
        })?;
        if !parsed.is_object() {
            return Err(PluginError::ManifestInvalid(format!(
                "locale file '{}' must be a JSON object",
                loc.file
            )));
        }
        out.insert(key, parsed);
    }

    Ok(out)
}

fn load_and_stage_package(dir: &Path, expected_id: &str) -> Result<PluginPackage, PluginError> {
    if std::fs::symlink_metadata(dir)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(true)
    {
        return Err(PluginError::ManifestInvalid(format!(
            "plugin directory '{}' is a symlink or inaccessible",
            dir.display()
        )));
    }
    let raw_manifest = read_plugin_file_capped(
        dir,
        "manifest.json",
        MAX_MANIFEST_BYTES,
        "manifest.json",
    )?;
    let manifest = PluginManifest::from_json_str(&raw_manifest)?;
    if manifest.id != expected_id {
        return Err(PluginError::ManifestInvalid(format!(
            "manifest id '{}' does not match '{expected_id}'",
            manifest.id
        )));
    }
    let main_js = match &manifest.main {
        Some(rel) => Some(read_plugin_file_capped(
            dir,
            rel,
            MAX_MAIN_JS_BYTES,
            "plugin main JS",
        )?),
        None => None,
    };
    let theme_css = match &manifest.theme {
        Some(rel) => Some(read_plugin_file_capped(
            dir,
            rel,
            MAX_THEME_CSS_BYTES,
            "plugin theme CSS",
        )?),
        None => None,
    };
    let locales = load_plugin_locales_safe(dir, &manifest)?;
    Ok(PluginPackage {
        manifest,
        main_js,
        theme_css,
        locales,
        root_dir: Some(dir.to_path_buf()),
    })
}

pub struct PluginKernel {
    shared: Arc<KernelShared>,
}

impl PluginKernel {
    pub fn new(host: Arc<dyn HostApi>) -> Self {
        Self {
            shared: Arc::new(KernelShared {
                host,
                inner: Mutex::new(KernelInner::default()),
                sandboxes: Mutex::new(HashMap::new()),
                exec_mutex: Mutex::new(()),
            }),
        }
    }

    pub fn host(&self) -> &Arc<dyn HostApi> {
        &self.shared.host
    }

    /// Scans `plugins_dir` and loads manifests statically (**0 JS executed**).
    /// Non-existent or empty directory succeeds cleanly with `0` plugins.
    pub fn load_from_directory(&self, plugins_dir: &Path) -> Result<Vec<String>, PluginError> {
        if !plugins_dir.exists() {
            return self.register_packages(Vec::new());
        }
        let entries = std::fs::read_dir(plugins_dir)
            .map_err(|e| PluginError::Io(format!("read_dir {}: {e}", plugins_dir.display())))?;

        let mut dirs: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();

        let mut packages = Vec::new();
        for dir in dirs {
            // Check symlink BEFORE reading manifest.json so symlinks cannot escape plugins_dir
            if std::fs::symlink_metadata(&dir)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(true)
            {
                continue;
            }
            let manifest_path = dir.join("manifest.json");
            if !manifest_path.exists() {
                continue;
            }
            let folder_name = dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            match load_and_stage_package(&dir, &folder_name) {
                Ok(pkg) => packages.push(pkg),
                Err(e) => {
                    self.shared
                        .push_log(&folder_name, "error", format!("failed loading plugin: {e}"));
                    continue;
                }
            }
        }

        self.register_packages(packages)
    }

    /// Registers a batch of plugin packages statically (validates DAG BEFORE unloading live plugins, 0 JS executed).
    pub fn register_packages(&self, packages: Vec<PluginPackage>) -> Result<Vec<String>, PluginError> {
        let manifests: Vec<PluginManifest> = packages.iter().map(|p| p.manifest.clone()).collect();
        // Validate DAG up front so invalid candidate sets NEVER tear down currently working plugins!
        crate::manifest::resolve_load_order(&manifests)?;

        // Tear down any existing active plugins first in reverse order
        let existing_active: Vec<String> = {
            let inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner
                .registry
                .load_order()
                .iter()
                .rev()
                .filter(|id| inner.registry.is_active(id))
                .cloned()
                .collect()
        };
        for id in existing_active {
            let _ = self.unload_plugin(&id);
        }

        let mut inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
        let order = inner.registry.register_manifests(manifests)?;

        inner.hooks = HookRegistry::new();
        inner.timers = TimerRegistry::new();
        inner.lifecycles.clear();
        inner.themes.clear();
        inner.sources.clear();
        inner.command_owners.clear();
        inner.ui_message_handlers.clear();

        for pkg in packages {
            let id = pkg.manifest.id.clone();
            if let Some(raw_css) = &pkg.theme_css {
                if pkg.manifest.permissions.contains(&Permission::ThemeOverride) {
                    let sanitized = sanitize_theme_css(raw_css);
                    inner.themes.insert(id.clone(), sanitized);
                }
            }
            inner.lifecycles.insert(id.clone(), PluginLifecycleRecord::default());
            inner.sources.insert(id, pkg);
        }

        Ok(order)
    }

    /// Activates all registered plugins matching an activation trigger (lazy: unactivated plugins keep 0 QuickJS RAM).
    pub fn trigger_activation(&self, trigger: &ActivationTrigger) -> Result<Vec<String>, PluginError> {
        let plan = {
            let inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.registry.activation_plan_for_trigger(trigger)
        };
        let mut activated = Vec::with_capacity(plan.len());
        for id in plan {
            match self.activate_plugin(&id) {
                Ok(()) => activated.push(id),
                Err(err) => {
                    // Isolate activation failure so one broken plugin never stops sibling onStartup plugins!
                    self.shared.push_log(&id, "error", format!("activation failed: {err}"));
                    let mut inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(lc) = inner.lifecycles.get_mut(&id) {
                        lc.last_error = Some(err.to_string());
                        lc.transition(PluginState::Faulted);
                    }
                }
            }
        }
        Ok(activated)
    }

    /// Activates a specific plugin (and any inactive required dependency providers first).
    pub fn activate_plugin(&self, plugin_id: &str) -> Result<(), PluginError> {
        let plan = {
            let inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            if !inner.registry.manifest(plugin_id).is_some() {
                return Err(PluginError::NotFound(plugin_id.to_string()));
            }
            if inner.registry.is_active(plugin_id) {
                return Ok(());
            }
            inner
                .registry
                .expand_required_providers(&[plugin_id.to_string()])
        };

        for id in plan {
            self.activate_single(&id)?;
        }
        Ok(())
    }

    fn activate_single(&self, plugin_id: &str) -> Result<(), PluginError> {
        let pkg = {
            let mut inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.registry.is_active(plugin_id) {
                return Ok(());
            }
            if !inner.registry.is_enabled(plugin_id) {
                inner.registry.set_enabled(plugin_id, true);
            }
            let pkg = inner
                .sources
                .get(plugin_id)
                .cloned()
                .ok_or_else(|| PluginError::NotFound(plugin_id.to_string()))?;

            // Ensure required services are currently active
            for raw_inj in &pkg.manifest.inject {
                let spec = InjectSpec::parse(raw_inj)?;
                if !spec.optional && !inner.registry.has(raw_inj) {
                    return Err(PluginError::MissingRequiredService {
                        plugin_id: plugin_id.to_string(),
                        service: raw_inj.clone(),
                    });
                }
            }

            if let Some(lc) = inner.lifecycles.get_mut(plugin_id) {
                lc.last_error = None;
                lc.transition(PluginState::Activating);
            }
            pkg
        };

        // CSS-only themes and locale-only language packs never allocate a QuickJS Runtime/Context!
        if pkg.manifest.is_zero_js_plugin() {
            let mut inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.registry.mark_active(plugin_id);
            if let Some(lc) = inner.lifecycles.get_mut(plugin_id) {
                lc.transition(PluginState::Active);
            }
            return Ok(());
        }

        let main_js = pkg.main_js.as_deref().ok_or_else(|| {
            PluginError::ManifestInvalid(format!("plugin '{plugin_id}' missing main script"))
        })?;

        let started = Instant::now();
        let weak_shared: Weak<KernelShared> = Arc::downgrade(&self.shared);
        let self_fault_err = {
            let _exec_guard = ExecGuard::enter(&self.shared);
            let sandbox = match PluginSandbox::create_and_apply(
                pkg.manifest.clone(),
                main_js,
                weak_shared,
            ) {
                Ok(sb) => sb,
                Err(err) => {
                    self.handle_plugin_fault(plugin_id, &err);
                    return Err(err);
                }
            };

            let elapsed_us = started.elapsed().as_micros() as u64;
            self.shared
                .sandboxes
                .lock().unwrap_or_else(|e| e.into_inner())
                .insert(plugin_id.to_string(), Arc::new(Mutex::new(sandbox)));

            let mut inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.registry.mark_active(plugin_id);
            if let Some(lc) = inner.lifecycles.get_mut(plugin_id) {
                lc.last_exec_us = elapsed_us;
                lc.transition(PluginState::Active);
            }
            drop(inner);
            drop(_exec_guard);

            // If apply(ctx) triggered a deferred self-fault via reentrant ctx.emit, surface it now.
            let inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.lifecycles.get(plugin_id).and_then(|lc| {
                if lc.state == PluginState::Faulted {
                    Some(PluginError::JsException {
                        plugin_id: plugin_id.to_string(),
                        message: lc
                            .last_error
                            .clone()
                            .unwrap_or_else(|| "faulted during apply".into()),
                    })
                } else {
                    None
                }
            })
        };
        if let Some(err) = self_fault_err {
            return Err(err);
        }

        Ok(())
    }

    /// Unloads an active plugin cleanly:
    /// 1. Reactive cascade suspension of active dependents requiring its services.
    /// 2. Runs plugin's `EffectStack` in exact **LIFO** order.
    /// 3. Clears timers, hooks, UI widgets, commands, provided services, and `chart.clear_namespace(id)`.
    /// 4. Drops QuickJS VM (0 heap).
    pub fn unload_plugin(&self, plugin_id: &str) -> Result<(), PluginError> {
        let dependents = {
            let inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.registry.manifest(plugin_id).is_none() {
                return Err(PluginError::NotFound(plugin_id.to_string()));
            }
            inner.registry.cascade_dependents(plugin_id)
        };

        for dep in dependents {
            self.teardown_single(&dep, PluginState::Registered, None);
        }
        self.teardown_single(plugin_id, PluginState::Registered, None);
        Ok(())
    }

    /// Disables a plugin (cascade unloads dependents and marks disabled).
    pub fn disable_plugin(&self, plugin_id: &str) -> Result<(), PluginError> {
        self.unload_plugin(plugin_id)?;
        let mut inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.registry.set_enabled(plugin_id, false);
        Ok(())
    }

    /// Hot-reloads a plugin cleanly in < 50 ms (LIFO teardown -> re-read from disk if present -> re-activate).
    pub fn reload_plugin(&self, plugin_id: &str) -> Result<ReloadReport, PluginError> {
        let start = Instant::now();
        let was_faulted_or_registered = {
            let inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.registry.manifest(plugin_id).is_none() {
                return Err(PluginError::NotFound(plugin_id.to_string()));
            }
            inner.sources.get(plugin_id).and_then(|p| p.root_dir.clone())
        };

        // Read, size-cap, schema-validate, and DAG-validate ALL candidate files into a staged
        // package BEFORE tearing down the live plugin + dependents.
        let mut next_pkg: Option<PluginPackage> = None;
        if let Some(dir) = was_faulted_or_registered {
            let staged = load_and_stage_package(&dir, plugin_id)?;
            self.shared
                .inner
                .lock().unwrap_or_else(|e| e.into_inner())
                .registry
                .validate_upsert_manifest(&staged.manifest)?;
            next_pkg = Some(staged);
        }

        // Preserve enabled flag so reloading a disabled plugin never silently re-enables it
        let was_enabled = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner()).registry.is_enabled(plugin_id);

        // Cascade dependents before reloading
        let dependents = {
            let inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.registry.cascade_dependents(plugin_id)
        };
        for dep in &dependents {
            self.teardown_single(dep, PluginState::Registered, None);
        }
        self.teardown_single(plugin_id, PluginState::Registered, None);

        // Commit validated package
        if let Some(pkg) = next_pkg {
            let mut inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.registry.upsert_manifest(pkg.manifest.clone())?;
            if let Some(css) = &pkg.theme_css {
                if pkg.manifest.permissions.contains(&Permission::ThemeOverride) {
                    inner.themes.insert(plugin_id.to_string(), sanitize_theme_css(css));
                } else {
                    inner.themes.remove(plugin_id);
                }
            } else {
                inner.themes.remove(plugin_id);
            }
            inner.sources.insert(plugin_id.to_string(), pkg);
        }

        if was_enabled {
            self.activate_plugin(plugin_id)?;
            // Re-activate cascaded dependents in forward load_order (isolate individual failures)
            let to_reactivate: Vec<String> = {
                let inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                inner
                    .registry
                    .load_order()
                    .iter()
                    .filter(|id| dependents.contains(id) && inner.registry.is_enabled(id))
                    .cloned()
                    .collect()
            };
            for dep in to_reactivate {
                if let Err(err) = self.activate_plugin(&dep) {
                    self.shared.push_log(&dep, "error", format!("dependent re-activation failed: {err}"));
                }
            }
        }

        let state = {
            let inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner
                .lifecycles
                .get(plugin_id)
                .map_or(PluginState::Registered, |l| l.state)
        };

        Ok(ReloadReport {
            plugin_id: plugin_id.to_string(),
            duration_us: start.elapsed().as_micros() as u64,
            state,
        })
    }

    pub(crate) fn handle_plugin_fault(&self, plugin_id: &str, err: &PluginError) {
        self.shared.handle_plugin_fault(plugin_id, err);
    }

    fn teardown_single(
        &self,
        plugin_id: &str,
        final_state: PluginState,
        fault_error: Option<String>,
    ) {
        self.shared
            .teardown_single(plugin_id, final_state, fault_error);
    }

    /// Emits an action event (`tick.batch`, `replay.state`, `session.restore`, `hotkey.pressed`, `onBeforeClose`).
    /// Isolates plugin faults so Core and sibling plugins keep running!
    pub fn emit_action(&self, event: &str, payload: &serde_json::Value) {
        let handlers: Vec<HookEntry> = {
            let inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.hooks.actions_for(event)
        };
        for h in handlers {
            if let Err(err) = self.invoke_callback(&h.plugin_id, h.callback_ref, payload.clone()) {
                self.handle_plugin_fault(&h.plugin_id, &err);
            }
        }
    }

    /// Runs a priority-ordered waterfall filter (`session.collect`, `export.collect`).
    pub fn apply_filter(
        &self,
        hook: &str,
        initial: serde_json::Value,
    ) -> serde_json::Value {
        let handlers: Vec<HookEntry> = {
            let inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.hooks.filters_for(hook)
        };
        let mut current = initial;
        for h in handlers {
            match self.invoke_callback(&h.plugin_id, h.callback_ref, current.clone()) {
                Ok(next) => {
                    if !next.is_null() {
                        current = next;
                    }
                }
                Err(err) => {
                    self.handle_plugin_fault(&h.plugin_id, &err);
                }
            }
        }
        current
    }

    /// Evaluates bail/veto interceptors (`beforeSeek`). First `Cancel(reason)` short-circuits.
    pub fn evaluate_intercept(
        &self,
        guard: &str,
        context: &serde_json::Value,
    ) -> InterceptOutcome {
        let handlers: Vec<HookEntry> = {
            let inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.hooks.intercepts_for(guard)
        };
        for h in handlers {
            match self.invoke_callback(&h.plugin_id, h.callback_ref, context.clone()) {
                Ok(val) => {
                    if val.get("action").and_then(|v| v.as_str()) == Some("cancel") {
                        let reason = val
                            .get("reason")
                            .and_then(|v| v.as_str())
                            .unwrap_or("cancelled by plugin")
                            .to_string();
                        return InterceptOutcome::Cancel(reason);
                    }
                }
                Err(err) => {
                    self.handle_plugin_fault(&h.plugin_id, &err);
                }
            }
        }
        InterceptOutcome::Continue
    }

    /// Invokes a contributed command handler (auto-activating `onCommand:<id>` plugins if needed).
    pub fn dispatch_command(
        &self,
        command_id: &str,
        args: serde_json::Value,
    ) -> Result<(), PluginError> {
        let _ = self.trigger_activation(&ActivationTrigger::OnCommand(command_id.to_string()))?;
        let owner = {
            let inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.command_owners.get(command_id).cloned()
        };
        let Some((plugin_id, cb_ref)) = owner else {
            return Err(PluginError::NotFound(format!("command '{command_id}'")));
        };
        if let Err(err) = self.invoke_callback(&plugin_id, cb_ref, args) {
            self.handle_plugin_fault(&plugin_id, &err);
            return Err(err);
        }
        Ok(())
    }

    /// Delivers a message from a declarative or iframe UI widget to registered `ctx.ui.onMessage` handlers.
    pub fn dispatch_ui_message(
        &self,
        plugin_id: &str,
        widget_id: &str,
        message: serde_json::Value,
    ) -> Result<(), PluginError> {
        let cbs = {
            let inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner
                .ui_message_handlers
                .get(&(plugin_id.to_string(), widget_id.to_string()))
                .cloned()
                .unwrap_or_default()
        };
        for cb_ref in cbs {
            if let Err(err) = self.invoke_callback(plugin_id, cb_ref, message.clone()) {
                self.handle_plugin_fault(plugin_id, &err);
                self.shared.push_log(
                    plugin_id,
                    "error",
                    format!("onMessage('{widget_id}') handler fault: {err}"),
                );
                // Keep notifying remaining handlers only if plugin stayed active; break cleanly if faulted
                if !self.is_active(plugin_id) {
                    return Err(err);
                }
            }
        }
        Ok(())
    }

    /// Advances virtual/wall timer clock and fires due `setTimeout`/`setInterval` callbacks.
    pub fn pump_timers(&self, now_ms: u64) {
        let due = {
            let mut inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            // Rebase if caller jumps straight to epoch ms before any timer tick
            if inner.now_ms == 0 && now_ms > 86_400_000 {
                inner.now_ms = now_ms;
                return;
            }
            inner.now_ms = now_ms;
            inner.timers.collect_due(now_ms)
        };
        for timer in due {
            if let Err(err) =
                self.invoke_callback(&timer.plugin_id, timer.callback_ref, serde_json::Value::Null)
            {
                self.handle_plugin_fault(&timer.plugin_id, &err);
            } else if !timer.interval {
                // Free fired one-shot setTimeout closure & EffectStack entry to eliminate memory leak!
                if let Some(sb) = self.shared.get_sandbox(&timer.plugin_id) {
                    sb.lock().unwrap_or_else(|e| e.into_inner()).remove_callback(timer.callback_ref);
                }
                let mut inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(lc) = inner.lifecycles.get_mut(&timer.plugin_id) {
                    lc.effects.remove_timer(timer.timer_id);
                }
            }
        }
    }

    pub(crate) fn invoke_callback(
        &self,
        plugin_id: &str,
        cb_ref: u64,
        arg: serde_json::Value,
    ) -> Result<serde_json::Value, PluginError> {
        self.shared.invoke_callback_shared(plugin_id, cb_ref, arg)
    }

    pub fn call_service_method(
        &self,
        provider_id: &str,
        service_name: &str,
        method: &str,
        args: Vec<serde_json::Value>,
    ) -> Result<serde_json::Value, PluginError> {
        self.shared
            .call_service_method_shared(provider_id, service_name, method, args)
    }

    pub fn plugin_locales(&self, plugin_id: &str) -> HashMap<String, serde_json::Value> {
        self.shared
            .inner
            .lock().unwrap_or_else(|e| e.into_inner())
            .sources
            .get(plugin_id)
            .map(|p| p.locales.clone())
            .unwrap_or_default()
    }

    pub fn set_language(&self, lang: &str, dir: &str) {
        let norm_lang = lang.trim().to_ascii_lowercase();
        let norm_dir = if dir == "rtl" { "rtl" } else { "ltr" };
        {
            let mut inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.active_lang = norm_lang.clone();
            inner.active_dir = norm_dir.to_string();
        }
        self.emit_action(
            "language.changed",
            &serde_json::json!({ "lang": norm_lang, "dir": norm_dir }),
        );
    }

    pub fn active_language(&self) -> (String, String) {
        let inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
        (inner.active_lang.clone(), inner.active_dir.clone())
    }

    pub fn inspect_plugin(&self, plugin_id: &str) -> Result<PluginInspectorSnapshot, PluginError> {
        let sandbox = self.shared.get_sandbox(plugin_id);
        let heap_bytes = sandbox
            .as_ref()
            .map_or(0, |sb| sb.lock().unwrap_or_else(|e| e.into_inner()).heap_bytes());

        let inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
        let manifest = inner
            .registry
            .manifest(plugin_id)
            .ok_or_else(|| PluginError::NotFound(plugin_id.to_string()))?;
        let lc = inner
            .lifecycles
            .get(plugin_id)
            .ok_or_else(|| PluginError::NotFound(plugin_id.to_string()))?;

        Ok(PluginInspectorSnapshot {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            version: manifest.version.clone(),
            state: lc.state,
            css_only: manifest.is_css_only_theme(),
            summary: manifest.summary.clone(),
            usage_guide: manifest.usage_guide.clone(),
            license: manifest.license.clone(),
            repository: manifest.repository.clone(),
            homepage: manifest.homepage.clone(),
            icon: manifest.icon.clone(),
            cover: manifest.cover.clone(),
            variants: manifest.variants.clone(),
            provides: manifest.provides.clone(),
            inject_status: inner.registry.inject_status(plugin_id),
            permissions: manifest
                .permissions
                .iter()
                .map(|p| p.as_str().to_string())
                .collect(),
            activation: manifest.activation.clone(),
            heap_bytes,
            max_memory_bytes: u64::from(manifest.limits.max_memory_mb) * 1024 * 1024,
            active_hooks: inner.hooks.active_count_for(plugin_id),
            active_effects: lc.effects.len(),
            last_exec_us: lc.last_exec_us,
            last_error: lc.last_error.clone(),
            logs: lc.logs.iter().cloned().collect(),
        })
    }

    /// Global adaptive memory governor report (`<= 1 GB` ceiling: Normal < 750 MB, TrimCaches 750..950 MB, Throttle >= 950 MB).
    pub fn memory_governor_report(&self, extra_shell_bytes: u64) -> MemoryGovernorSnapshot {
        const BUDGET_BYTES: u64 = 1024 * 1024 * 1024;
        const TRIM_THRESHOLD: u64 = 750 * 1024 * 1024;
        const THROTTLE_THRESHOLD: u64 = 950 * 1024 * 1024;

        let all = self.inspect_all();
        let mut total_heap = 0u64;
        let mut per_plugin = Vec::with_capacity(all.len());
        for snap in all {
            total_heap = total_heap.saturating_add(snap.heap_bytes);
            per_plugin.push(PluginMemoryEntry {
                id: snap.id,
                heap_bytes: snap.heap_bytes,
                limit_bytes: snap.max_memory_bytes,
            });
        }
        let combined = total_heap.saturating_add(extra_shell_bytes);
        let pressure = if combined >= THROTTLE_THRESHOLD {
            "Throttle"
        } else if combined >= TRIM_THRESHOLD {
            "TrimCaches"
        } else {
            "Normal"
        }
        .to_string();
        MemoryGovernorSnapshot {
            total_plugin_heap_bytes: total_heap,
            budget_bytes: BUDGET_BYTES,
            pressure,
            per_plugin,
        }
    }

    pub fn inspect_all(&self) -> Vec<PluginInspectorSnapshot> {
        let ids: Vec<String> = {
            let inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.registry.load_order().to_vec()
        };
        ids.into_iter()
            .filter_map(|id| self.inspect_plugin(&id).ok())
            .collect()
    }

    pub fn sanitized_theme_css(&self, plugin_id: &str) -> Option<SanitizedTheme> {
        let inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !inner.registry.is_active(plugin_id) {
            return None;
        }
        inner.themes.get(plugin_id).cloned()
    }

    pub fn static_ui_for_slot(
        &self,
        slot: UiSlot,
    ) -> Vec<(String, crate::manifest::UiContribution)> {
        let inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner
            .registry
            .static_ui_for_slot(slot)
            .into_iter()
            .map(|(m, ui)| (m.id.clone(), ui.clone()))
            .collect()
    }

    pub fn is_active(&self, plugin_id: &str) -> bool {
        self.shared.inner.lock().unwrap_or_else(|e| e.into_inner()).registry.is_active(plugin_id)
    }

    pub fn has_sandbox(&self, plugin_id: &str) -> bool {
        self.shared.get_sandbox(plugin_id).is_some()
    }

    pub fn load_order(&self) -> Vec<String> {
        self.shared
            .inner
            .lock().unwrap_or_else(|e| e.into_inner())
            .registry
            .load_order()
            .to_vec()
    }

    pub fn state_history(&self, plugin_id: &str) -> Vec<PluginState> {
        self.shared
            .inner
            .lock().unwrap_or_else(|e| e.into_inner())
            .lifecycles
            .get(plugin_id)
            .map_or_else(Vec::new, |lc| lc.state_history.clone())
    }
}
