use cleanreplay_plugins::hooks::canonical;
use cleanreplay_plugins::lifecycle::PluginState;
use cleanreplay_plugins::manifest::{ActivationTrigger, PluginManifest};
use cleanreplay_plugins::{
    sha256_hex, tz_convert, DirEntryInfo, FsStat, HostApi, PluginError, PluginKernel,
    PluginPackage,
};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

static SEQ: AtomicU64 = AtomicU64::new(1);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let root = repo_root().join(".test-tmp").join(format!(
            "e2e_{label}_{}_{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create temp dir on E:");
        Self { path: root }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn load_package_from_dir(dir: &Path) -> PluginPackage {
    let raw_manifest =
        fs::read_to_string(dir.join("manifest.json")).expect("read manifest.json");
    let manifest = PluginManifest::from_json_str(&raw_manifest).expect("valid v2 manifest");
    assert!(
        manifest.api_version == "2.0" || manifest.api_version == "2.1",
        "unexpected apiVersion {}",
        manifest.api_version
    );
    let main_js = manifest
        .main
        .as_ref()
        .map(|rel| fs::read_to_string(dir.join(rel)).expect("read main js"));
    let theme_css = manifest
        .theme
        .as_ref()
        .map(|rel| fs::read_to_string(dir.join(rel)).expect("read theme css"));
    PluginPackage {
        manifest,
        main_js,
        theme_css,
        locales: std::collections::HashMap::new(),
        root_dir: Some(dir.to_path_buf()),
    }
}

fn load_all_official_plus_template() -> Vec<PluginPackage> {
    let root = repo_root();
    let official_dir = root.join("official-plugins");
    let mut dirs: Vec<PathBuf> = fs::read_dir(&official_dir)
        .expect("read official-plugins")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.join("manifest.json").is_file())
        .collect();
    dirs.sort();
    assert_eq!(dirs.len(), 15, "expected exactly 15 official plugins");

    let template_dir = root.join("template-plugin");
    assert!(
        template_dir.join("manifest.json").is_file(),
        "expected template-plugin/manifest.json"
    );
    dirs.push(template_dir);

    dirs.into_iter().map(|d| load_package_from_dir(&d)).collect()
}

fn load_selected_official(ids: &[&str]) -> Vec<PluginPackage> {
    let root = repo_root().join("official-plugins");
    ids.iter()
        .map(|id| load_package_from_dir(&root.join(id)))
        .collect()
}

struct E2eHostApi {
    replay_state_val: Mutex<Value>,
    cursor_val: Mutex<Option<Value>>,
    pause_calls: AtomicUsize,
    seeks: Mutex<Vec<(i64, Value)>>,
    chart_sets: Mutex<Vec<(String, Value)>>,
    chart_deletes: Mutex<Vec<(String, String)>>,
    chart_clears: Mutex<Vec<String>>,
    ui_renders: Mutex<Vec<(String, String, Value)>>,
    ui_posts: Mutex<Vec<(String, String, Value)>>,
    notices: Mutex<Vec<(String, String)>>,
    storage_json: Mutex<HashMap<(String, String), Value>>,
    storage_bytes: Mutex<HashMap<(String, String), Vec<u8>>>,
    saved_files: Mutex<HashMap<String, Vec<u8>>>,
    opened_file_bytes: Mutex<Option<Vec<u8>>>,
    pick_queue: Mutex<VecDeque<(String, Vec<u8>)>>,
    opened_files: Mutex<HashMap<String, (String, Vec<u8>)>>,
    next_pick_seq: AtomicU64,
    exported_drawings: Mutex<Value>,
    imported_drawings: Mutex<Vec<(Value, bool)>>,
    screenshot_data: Mutex<String>,
    session_dir: Option<PathBuf>,
}

impl E2eHostApi {
    fn new(session_dir: Option<PathBuf>) -> Self {
        Self {
            replay_state_val: Mutex::new(json!({
                "state": "Paused",
                "symbol": "EURUSD",
                "digits": 5,
                "speed": 1.0,
                "utc_sec": 1_705_320_000i64,
                "chart_ms": 1_705_327_200_000i64,
                "seq_in_sec": 0,
                "bid": 1.09500,
                "ask": 1.09512,
                "total_ticks_emitted": 10,
                "clamped_5310_count": 0,
                "day": 19737,
                "start_day": 19737,
                "end_day": 19740
            })),
            cursor_val: Mutex::new(Some(json!({
                "day": 19737,
                "tick_in_day": 10,
                "unix_sec": 1_705_320_000i64
            }))),
            pause_calls: AtomicUsize::new(0),
            seeks: Mutex::new(Vec::new()),
            chart_sets: Mutex::new(Vec::new()),
            chart_deletes: Mutex::new(Vec::new()),
            chart_clears: Mutex::new(Vec::new()),
            ui_renders: Mutex::new(Vec::new()),
            ui_posts: Mutex::new(Vec::new()),
            notices: Mutex::new(Vec::new()),
            storage_json: Mutex::new(HashMap::new()),
            storage_bytes: Mutex::new(HashMap::new()),
            saved_files: Mutex::new(HashMap::new()),
            opened_file_bytes: Mutex::new(None),
            pick_queue: Mutex::new(VecDeque::new()),
            opened_files: Mutex::new(HashMap::new()),
            next_pick_seq: AtomicU64::new(1),
            exported_drawings: Mutex::new(json!([])),
            imported_drawings: Mutex::new(Vec::new()),
            screenshot_data: Mutex::new(String::new()),
            session_dir,
        }
    }

    fn enqueue_picked_file(&self, name: &str, bytes: Vec<u8>) {
        self.pick_queue
            .lock()
            .unwrap()
            .push_back((name.to_string(), bytes));
    }

    fn set_utc(&self, utc_sec: i64) {
        let mut s = self.replay_state_val.lock().unwrap();
        s["utc_sec"] = json!(utc_sec);
        if let Ok(conv) = tz_convert(utc_sec, "NY_CLOSE_EET", None) {
            s["chart_ms"] = json!(conv.chart_ms);
        }
    }

    fn resolve_dir_rel(&self, rel_path: &str) -> Result<PathBuf, PluginError> {
        let base = self
            .session_dir
            .as_ref()
            .ok_or_else(|| PluginError::HostError("no session_dir configured".into()))?;
        let p = Path::new(rel_path);
        if p.is_absolute()
            || p.components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(PluginError::PermissionDenied {
                plugin_id: "fs".into(),
                permission: "path-traversal".into(),
            });
        }
        Ok(base.join(p))
    }
}

impl HostApi for E2eHostApi {
    fn replay_state(&self) -> Result<Value, PluginError> {
        Ok(self.replay_state_val.lock().unwrap().clone())
    }
    fn replay_get_cursor(&self) -> Result<Option<Value>, PluginError> {
        Ok(self.cursor_val.lock().unwrap().clone())
    }
    fn replay_play(&self) -> Result<(), PluginError> {
        Ok(())
    }
    fn replay_pause(&self) -> Result<(), PluginError> {
        self.pause_calls.fetch_add(1, Ordering::SeqCst);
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
    fn replay_seek_utc(&self, utc_sec: i64, opts: Value) -> Result<(), PluginError> {
        self.seeks.lock().unwrap().push((utc_sec, opts));
        self.set_utc(utc_sec);
        Ok(())
    }
    fn replay_restore_cursor(&self, cursor: Value) -> Result<(), PluginError> {
        if let Some(u) = cursor.get("unix_sec").and_then(|v| v.as_i64()) {
            self.set_utc(u);
        }
        *self.cursor_val.lock().unwrap() = Some(cursor);
        Ok(())
    }

    fn chart_set_object(&self, namespace: &str, obj: Value) -> Result<(), PluginError> {
        self.chart_sets
            .lock()
            .unwrap()
            .push((namespace.to_string(), obj));
        Ok(())
    }
    fn chart_delete_object(&self, namespace: &str, id: &str) -> Result<(), PluginError> {
        self.chart_deletes
            .lock()
            .unwrap()
            .push((namespace.to_string(), id.to_string()));
        Ok(())
    }
    fn chart_clear_namespace(&self, namespace: &str) -> Result<(), PluginError> {
        self.chart_clears
            .lock()
            .unwrap()
            .push(namespace.to_string());
        Ok(())
    }
    fn chart_export_drawings(&self) -> Result<Value, PluginError> {
        Ok(self.exported_drawings.lock().unwrap().clone())
    }
    fn chart_import_drawings(&self, drawings: Value, replace_all: bool) -> Result<(), PluginError> {
        self.imported_drawings
            .lock()
            .unwrap()
            .push((drawings, replace_all));
        Ok(())
    }
    fn chart_save_template(&self, _chart_tf: &str) -> Result<Vec<u8>, PluginError> {
        Ok(Vec::new())
    }
    fn chart_apply_template(&self, _chart_tf: &str, _bytes: &[u8]) -> Result<(), PluginError> {
        Ok(())
    }
    fn chart_screenshot(&self, _chart_tf: &str, _opts: Value) -> Result<String, PluginError> {
        Ok(self.screenshot_data.lock().unwrap().clone())
    }

    fn kernel_register_data_provider(
        &self,
        _plugin_id: &str,
        _plan: Value,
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
        _proj: Value,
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

    fn ui_render(&self, plugin_id: &str, widget_id: &str, spec: Value) -> Result<(), PluginError> {
        self.ui_renders
            .lock()
            .unwrap()
            .push((plugin_id.to_string(), widget_id.to_string(), spec));
        Ok(())
    }
    fn ui_remove_widget(&self, _plugin_id: &str, _widget_id: &str) -> Result<(), PluginError> {
        Ok(())
    }
    fn ui_post(&self, plugin_id: &str, widget_id: &str, message: Value) -> Result<(), PluginError> {
        self.ui_posts
            .lock()
            .unwrap()
            .push((plugin_id.to_string(), widget_id.to_string(), message));
        Ok(())
    }
    fn register_command(&self, _plugin_id: &str, _command_id: &str) -> Result<(), PluginError> {
        Ok(())
    }
    fn unregister_command(&self, _plugin_id: &str, _command_id: &str) -> Result<(), PluginError> {
        Ok(())
    }
    fn show_notice(&self, plugin_id: &str, text: &str) {
        self.notices
            .lock()
            .unwrap()
            .push((plugin_id.to_string(), text.to_string()));
    }

    fn storage_get(&self, plugin_id: &str, key: &str) -> Result<Option<Value>, PluginError> {
        Ok(self
            .storage_json
            .lock()
            .unwrap()
            .get(&(plugin_id.to_string(), key.to_string()))
            .cloned())
    }
    fn storage_set(
        &self,
        plugin_id: &str,
        key: &str,
        value: Value,
    ) -> Result<(), PluginError> {
        self.storage_json
            .lock()
            .unwrap()
            .insert((plugin_id.to_string(), key.to_string()), value);
        Ok(())
    }
    fn storage_get_bytes(&self, plugin_id: &str, key: &str) -> Result<Option<Vec<u8>>, PluginError> {
        Ok(self
            .storage_bytes
            .lock()
            .unwrap()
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
            .lock()
            .unwrap()
            .insert((plugin_id.to_string(), key.to_string()), bytes.to_vec());
        Ok(())
    }

    fn fs_pick_open(
        &self,
        _plugin_id: &str,
        _filters: Value,
    ) -> Result<Option<String>, PluginError> {
        if let Some((name, bytes)) = self.pick_queue.lock().unwrap().pop_front() {
            let seq = self.next_pick_seq.fetch_add(1, Ordering::Relaxed);
            let tok = format!("open-tok-{seq}");
            self.opened_files.lock().unwrap().insert(tok.clone(), (name, bytes));
            return Ok(Some(tok));
        }
        if self.opened_file_bytes.lock().unwrap().is_some() {
            Ok(Some("open-tok-1".into()))
        } else {
            Ok(None)
        }
    }
    fn fs_pick_save(
        &self,
        _plugin_id: &str,
        default_name: &str,
        _filters: Value,
    ) -> Result<Option<String>, PluginError> {
        Ok(Some(format!("save:{default_name}")))
    }
    fn fs_pick_folder(&self, _plugin_id: &str) -> Result<Option<String>, PluginError> {
        if self.session_dir.is_some() {
            Ok(Some("dir-tok-1".into()))
        } else {
            Ok(None)
        }
    }
    fn fs_list_dir(
        &self,
        _plugin_id: &str,
        _dir_token: &str,
        opts: Value,
    ) -> Result<Vec<DirEntryInfo>, PluginError> {
        let base = self
            .session_dir
            .as_ref()
            .ok_or_else(|| PluginError::HostError("no session_dir".into()))?;
        let recursive = opts
            .get("recursive")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let ext = opts
            .get("extension")
            .and_then(|v| v.as_str())
            .map(|e| e.trim_start_matches('.').to_ascii_lowercase());
        let mut out = Vec::new();
        fn walk(
            root: &Path,
            cur: &Path,
            recursive: bool,
            ext: Option<&str>,
            out: &mut Vec<DirEntryInfo>,
        ) {
            let Ok(rd) = fs::read_dir(cur) else { return };
            for entry in rd.filter_map(|e| e.ok()) {
                let p = entry.path();
                let rel = p
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                let is_dir = p.is_dir();
                if is_dir {
                    if recursive {
                        walk(root, &p, true, ext, out);
                    } else {
                        out.push(DirEntryInfo {
                            name: rel,
                            is_dir: true,
                            size: 0,
                        });
                    }
                } else {
                    if let Some(ext_want) = ext {
                        let matches = p
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|e| e.eq_ignore_ascii_case(ext_want))
                            .unwrap_or(false);
                        if !matches {
                            continue;
                        }
                    }
                    let size = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                    out.push(DirEntryInfo {
                        name: rel,
                        is_dir: false,
                        size,
                    });
                }
            }
        }
        walk(base, base, recursive, ext.as_deref(), &mut out);
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }
    fn fs_read_picked(&self, _plugin_id: &str, file_token: &str) -> Result<Vec<u8>, PluginError> {
        if let Some((_, bytes)) = self.opened_files.lock().unwrap().get(file_token) {
            return Ok(bytes.clone());
        }
        if let Some((_, rel)) = file_token.split_once("::") {
            let dst = self.resolve_dir_rel(rel)?;
            return fs::read(&dst).map_err(|e| PluginError::Io(e.to_string()));
        }
        self.opened_file_bytes
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| PluginError::HostError("no opened file".into()))
    }
    fn fs_read_slice(
        &self,
        _plugin_id: &str,
        file_token: &str,
        offset: u64,
        len: usize,
    ) -> Result<Vec<u8>, PluginError> {
        if let Some((_, bytes)) = self.opened_files.lock().unwrap().get(file_token) {
            let start = (offset as usize).min(bytes.len());
            let end = start.saturating_add(len).min(bytes.len());
            return Ok(bytes[start..end].to_vec());
        }
        if let Some((_, rel)) = file_token.split_once("::") {
            let dst = self.resolve_dir_rel(rel)?;
            let mut f = fs::File::open(&dst).map_err(|e| PluginError::Io(e.to_string()))?;
            let file_len = f.metadata().map_err(|e| PluginError::Io(e.to_string()))?.len();
            if offset >= file_len || len == 0 {
                return Ok(Vec::new());
            }
            let to_read = usize::min(len, (file_len - offset) as usize);
            f.seek(SeekFrom::Start(offset))
                .map_err(|e| PluginError::Io(e.to_string()))?;
            let mut buf = vec![0u8; to_read];
            f.read_exact(&mut buf)
                .map_err(|e| PluginError::Io(e.to_string()))?;
            return Ok(buf);
        }
        let guard = self.opened_file_bytes.lock().unwrap();
        let data = guard
            .as_ref()
            .ok_or_else(|| PluginError::HostError("no opened file".into()))?;
        let start = (offset as usize).min(data.len());
        let end = start.saturating_add(len).min(data.len());
        Ok(data[start..end].to_vec())
    }
    fn fs_write_atomic(
        &self,
        _plugin_id: &str,
        file_token: &str,
        bytes: &[u8],
    ) -> Result<(), PluginError> {
        self.saved_files
            .lock()
            .unwrap()
            .insert(file_token.to_string(), bytes.to_vec());
        Ok(())
    }
    fn fs_write_atomic_in_dir(
        &self,
        _plugin_id: &str,
        _dir_token: &str,
        rel_path: &str,
        bytes: &[u8],
    ) -> Result<(), PluginError> {
        let dst = self.resolve_dir_rel(rel_path)?;
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| PluginError::Io(e.to_string()))?;
        }
        let tmp = dst.with_extension("tmp");
        fs::write(&tmp, bytes).map_err(|e| PluginError::Io(e.to_string()))?;
        fs::rename(&tmp, &dst).map_err(|e| PluginError::Io(e.to_string()))?;
        Ok(())
    }
    fn fs_read_in_dir(
        &self,
        _plugin_id: &str,
        _dir_token: &str,
        rel_path: &str,
    ) -> Result<Vec<u8>, PluginError> {
        let dst = self.resolve_dir_rel(rel_path)?;
        fs::read(&dst).map_err(|e| PluginError::Io(e.to_string()))
    }
    fn fs_copy_in_dir(
        &self,
        _plugin_id: &str,
        _dir_token: &str,
        src_rel: &str,
        dst_rel: &str,
    ) -> Result<(), PluginError> {
        let src = self.resolve_dir_rel(src_rel)?;
        let dst = self.resolve_dir_rel(dst_rel)?;
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| PluginError::Io(e.to_string()))?;
        }
        fs::copy(&src, &dst).map_err(|e| PluginError::Io(e.to_string()))?;
        Ok(())
    }
    fn fs_remove_in_dir(
        &self,
        _plugin_id: &str,
        _dir_token: &str,
        rel_path: &str,
    ) -> Result<(), PluginError> {
        let dst = self.resolve_dir_rel(rel_path)?;
        if dst.is_dir() {
            fs::remove_dir_all(&dst).map_err(|e| PluginError::Io(e.to_string()))?;
        } else if dst.exists() {
            fs::remove_file(&dst).map_err(|e| PluginError::Io(e.to_string()))?;
        }
        Ok(())
    }
    fn fs_stat(&self, _plugin_id: &str, token: &str) -> Result<FsStat, PluginError> {
        if let Some((name, bytes)) = self.opened_files.lock().unwrap().get(token) {
            return Ok(FsStat {
                name: name.clone(),
                size: bytes.len() as u64,
                is_dir: false,
            });
        }
        if let Some((_, rel)) = token.split_once("::") {
            let dst = self.resolve_dir_rel(rel)?;
            let meta = fs::metadata(&dst).map_err(|e| PluginError::Io(e.to_string()))?;
            let is_dir = meta.is_dir();
            return Ok(FsStat {
                name: dst
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(rel)
                    .to_string(),
                size: if is_dir { 0 } else { meta.len() },
                is_dir,
            });
        }
        if token == "dir-tok-1" {
            let base = self
                .session_dir
                .as_ref()
                .ok_or_else(|| PluginError::HostError("no session_dir".into()))?;
            return Ok(FsStat {
                name: base
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("session")
                    .to_string(),
                size: 0,
                is_dir: true,
            });
        }
        if let Some(bytes) = self.opened_file_bytes.lock().unwrap().as_ref() {
            return Ok(FsStat {
                name: "opened.bin".into(),
                size: bytes.len() as u64,
                is_dir: false,
            });
        }
        Err(PluginError::HostError(format!("unknown token: {token}")))
    }
}

#[test]
fn test_all_13_official_plugins_and_template_dag_load_and_activate() {
    let host = Arc::new(E2eHostApi::new(None));
    let kernel = PluginKernel::new(host);
    let pkgs = load_all_official_plus_template();
    let order = kernel
        .register_packages(pkgs)
        .expect("all 13 official plugins + template-plugin pass static DAG");

    assert_eq!(order.len(), 16);
    let tz_pos = order.iter().position(|id| id == "timezone-presets").unwrap();
    let qj_pos = order.iter().position(|id| id == "quick-journal").unwrap();
    let jat_pos = order.iter().position(|id| id == "journal-addon-trader").unwrap();
    let ec_pos = order.iter().position(|id| id == "export-center").unwrap();
    let sp_pos = order.iter().position(|id| id == "session-persistence").unwrap();
    let dt_pos = order.iter().position(|id| id == "drawings-templates").unwrap();
    let pt_pos = order.iter().position(|id| id == "paper-trader").unwrap();
    assert!(tz_pos < qj_pos, "timezone-presets before quick-journal");
    assert!(qj_pos < jat_pos, "quick-journal parent before journal-addon-trader (extends)");
    assert!(qj_pos < ec_pos, "quick-journal before export-center");
    assert!(sp_pos < dt_pos, "session-persistence before drawings-templates");
    assert!(pt_pos < order.len(), "paper-trader loaded");

    kernel
        .trigger_activation(&ActivationTrigger::OnStartup)
        .expect("onStartup activations");
    kernel
        .trigger_activation(&ActivationTrigger::OnSessionOpen)
        .expect("onSessionOpen activations");

    for id in &order {
        kernel
            .activate_plugin(id)
            .unwrap_or_else(|e| panic!("activate '{id}' failed: {e}"));
    }

    let snaps = kernel.inspect_all();
    assert_eq!(snaps.len(), 16);
    for snap in &snaps {
        assert_eq!(
            snap.state,
            PluginState::Active,
            "plugin '{}' expected Active, got {:?} (err={:?})",
            snap.id,
            snap.state,
            snap.last_error
        );
        assert!(snap.last_error.is_none(), "plugin '{}' had error", snap.id);
    }

    let dark = kernel.inspect_plugin("theme-calm-dark").unwrap();
    assert!(dark.css_only);
    assert_eq!(dark.heap_bytes, 0);
    assert!(!kernel.has_sandbox("theme-calm-dark"));
    let sanitized = kernel.sanitized_theme_css("theme-calm-dark").unwrap();
    assert!(sanitized.properties.contains_key("--cr-bg"));
}

#[test]
fn test_quick_journal_blind_mode_and_export_center_stat_reveal() {
    let host = Arc::new(E2eHostApi::new(None));
    // 2024-01-15 12:00:00 UTC -> NY_CLOSE_EET 2024-01-15 14:00:00
    host.set_utc(1_705_320_000);
    let kernel = PluginKernel::new(host.clone());
    kernel
        .register_packages(load_selected_official(&[
            "timezone-presets",
            "quick-journal",
            "export-center",
        ]))
        .unwrap();
    kernel.activate_plugin("timezone-presets").unwrap();
    kernel.activate_plugin("quick-journal").unwrap();
    kernel.activate_plugin("export-center").unwrap();

    kernel
        .dispatch_command(
            "journal.save",
            json!({ "direction": "Buy", "setups": ["Setup A"], "result": "TP" }),
        )
        .unwrap();
    kernel
        .dispatch_command(
            "journal.save",
            json!({ "direction": "Sell", "setups": ["Setup B"], "result": "SL" }),
        )
        .unwrap();

    let live_view = kernel
        .call_service_method("quick-journal", "journal@1", "getLiveView", vec![])
        .expect("getLiveView");

    assert_eq!(live_view["blind_mode"], json!(true));
    assert_eq!(live_view["replay_date"], json!("MASKED"));
    assert!(
        live_view.get("total_trades").is_none(),
        "blind mode must omit total_trades: {live_view}"
    );
    let groups = live_view["schema"]["setupGroups"].as_array().unwrap();
    assert_eq!(groups.len(), 2, "expected distinct multi and exclusive setupGroups");
    assert_eq!(groups[0]["id"], json!("multi"));
    assert_eq!(groups[0]["selection"], json!("multi"));
    assert_eq!(groups[0]["items"], json!(["Setup A", "Setup B"]));
    assert_eq!(groups[1]["id"], json!("exclusive"));
    assert_eq!(groups[1]["selection"], json!("exclusive"));
    assert_eq!(groups[1]["items"], json!(["Setup C", "Setup D"]));

    let recent = live_view["recent_trades"].as_array().unwrap();
    assert_eq!(recent.len(), 2);
    for t in recent {
        assert_eq!(t["replay_date"], json!("MASKED"));
        assert_eq!(t["symbol"], json!("MASKED"));
        assert_eq!(t["result"], json!("MASKED"));
    }

    // Blind mode live view must NEVER leak statistics, equity fields, or unmasked date/symbol
    let live_str = serde_json::to_string(&live_view).unwrap();
    for forbidden in [
        "winRate",
        "totalTrades",
        "total_trades",
        "equityCurve",
        "expectancyR",
        "totalR",
        "2024-01-15",
        "EURUSD",
    ] {
        assert!(
            !live_str.contains(forbidden),
            "blind live view leaked '{forbidden}': {live_str}"
        );
    }

    // When blindMode is explicitly disabled, live view exposes real values and total_trades
    kernel
        .dispatch_ui_message(
            "quick-journal",
            "journal-schema",
            json!({ "action": "toggle-blind", "checked": false }),
        )
        .unwrap();
    let unblind_view = kernel
        .call_service_method("quick-journal", "journal@1", "getLiveView", vec![])
        .expect("getLiveView (unmasked)");
    assert_eq!(unblind_view["blind_mode"], json!(false));
    assert_eq!(unblind_view["replay_date"], json!("2024-01-15"));
    assert_eq!(unblind_view["total_trades"], json!(2));
    let unblind_recent = unblind_view["recent_trades"].as_array().unwrap();
    assert_eq!(unblind_recent[0]["replay_date"], json!("2024-01-15"));
    assert_eq!(unblind_recent[0]["symbol"], json!("EURUSD"));
    assert_eq!(unblind_recent[0]["result"], json!("SL"));
    assert_eq!(unblind_recent[1]["replay_date"], json!("2024-01-15"));
    assert_eq!(unblind_recent[1]["result"], json!("TP"));

    // 1. Without explicit R on TP, export-center must report Unknown (never assume +1R)
    kernel
        .dispatch_ui_message(
            "export-center",
            "export-panel",
            json!({ "type": "export", "format": "html", "includeSummaryStats": true }),
        )
        .unwrap();
    {
        let saved = host.saved_files.lock().unwrap();
        let html_bytes = saved
            .get("save:mt5tickdesk_export.html")
            .expect("HTML export written");
        let html = String::from_utf8(html_bytes.clone()).unwrap();
        assert!(html.contains("Win Rate"));
        assert!(html.contains("50%"));
        assert!(html.contains("Unknown"), "missing TP R must report Unknown, not assumed +1R");
    }

    // 2. With explicit per-setup default R configured, renders #1A1A1A SVG equity curve accurately
    kernel
        .dispatch_ui_message(
            "export-center",
            "export-panel",
            json!({ "type": "setOptions", "setupDefaultR": { "Setup A": 3 } }),
        )
        .unwrap();
    kernel
        .dispatch_ui_message(
            "export-center",
            "export-panel",
            json!({ "type": "export", "format": "html", "includeSummaryStats": true }),
        )
        .unwrap();

    let saved = host.saved_files.lock().unwrap();
    let html_bytes = saved
        .get("save:mt5tickdesk_export.html")
        .expect("HTML export written");
    let html = String::from_utf8(html_bytes.clone()).unwrap();
    assert!(html.contains("Win Rate"));
    assert!(html.contains("50%"));
    assert!(html.contains("Setup A"));
    assert!(html.contains("Setup B"));
    assert!(html.contains("2R"), "expected accurate net +2R (3R win - 1R loss)");
    assert!(html.contains("#1A1A1A"), "expected #1A1A1A SVG equity stroke/fill");
    assert!(html.contains("2024-01-15"));
}

#[test]
fn test_session_persistence_sha256_corruption_and_bak_fallback() {
    let tmp = TempDir::new("session_bak");
    let host = Arc::new(E2eHostApi::new(Some(tmp.path.clone())));
    host.set_utc(1_705_320_000);

    let kernel1 = PluginKernel::new(host.clone());
    kernel1
        .register_packages(load_selected_official(&[
            "timezone-presets",
            "quick-journal",
            "jump-slots",
            "target-markers",
            "session-persistence",
        ]))
        .unwrap();
    for id in [
        "timezone-presets",
        "quick-journal",
        "jump-slots",
        "target-markers",
        "session-persistence",
    ] {
        kernel1.activate_plugin(id).unwrap();
    }

    // Save #1 with 1 trade
    kernel1
        .dispatch_command(
            "journal.save",
            json!({ "direction": "Buy", "setups": ["Setup A"], "result": "TP" }),
        )
        .unwrap();
    kernel1
        .dispatch_ui_message(
            "session-persistence",
            "save-pill",
            json!({ "action": "save-now" }),
        )
        .unwrap();

    let primary_session = tmp.path.join("session.json");
    let primary_sums = tmp.path.join("checksums.sha256");
    assert!(primary_session.is_file());
    assert!(primary_sums.is_file());
    let sums_txt = fs::read_to_string(&primary_sums).unwrap();
    let expected_hash = sha256_hex(&fs::read(&primary_session).unwrap());
    assert!(
        sums_txt.contains(&expected_hash),
        "checksums.sha256 must contain primary session.json SHA-256"
    );

    // Wait >1s so formatStamp() produces a distinct snap_YYYYMMDD_HHMMSS backup directory
    std::thread::sleep(std::time::Duration::from_millis(1100));

    // Save #2 with 2nd trade -> rotates Save #1 into backups/snap_*/
    host.set_utc(1_705_323_600);
    *host.cursor_val.lock().unwrap() = Some(json!({
        "day": 19737,
        "tick_in_day": 99,
        "unix_sec": 1_705_323_600i64
    }));
    kernel1
        .dispatch_command(
            "journal.save",
            json!({ "direction": "Sell", "setups": ["Setup B"], "result": "SL" }),
        )
        .unwrap();
    // Flush session-persistence's 500ms debounced save triggered by journal.changed
    kernel1.pump_timers(600);

    let backups_dir = tmp.path.join("backups");
    let mut snap_dirs: Vec<PathBuf> = fs::read_dir(&backups_dir)
        .expect("backups dir created")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    snap_dirs.sort();
    assert!(!snap_dirs.is_empty(), "expected rotated backup snapshot");

    // Corrupt primary session.json (leave checksums.sha256 untouched -> SHA-256 mismatch)
    fs::write(&primary_session, br#"{"corrupted":true}"#).unwrap();

    // Fresh kernel instance loads & falls back to newest valid .bak automatically
    let host2 = Arc::new(E2eHostApi::new(Some(tmp.path.clone())));
    host2.set_utc(1_700_000_000);
    let kernel2 = PluginKernel::new(host2.clone());
    kernel2
        .register_packages(load_selected_official(&[
            "timezone-presets",
            "quick-journal",
            "jump-slots",
            "target-markers",
            "session-persistence",
        ]))
        .unwrap();
    for id in [
        "timezone-presets",
        "quick-journal",
        "jump-slots",
        "target-markers",
        "session-persistence",
    ] {
        kernel2.activate_plugin(id).unwrap();
    }

    kernel2
        .dispatch_ui_message(
            "session-persistence",
            "session-settings",
            json!({ "action": "load-now" }),
        )
        .unwrap();

    // Verified fallback restored 1 trade from backup #1 + cursor!
    let restored_trades = kernel2
        .call_service_method("quick-journal", "journal@1", "getAllTrades", vec![])
        .unwrap();
    assert_eq!(restored_trades.as_array().unwrap().len(), 1);
    assert_eq!(restored_trades[0]["setups"], json!(["Setup A"]));
    let restored_cursor = host2.cursor_val.lock().unwrap().clone().unwrap();
    assert_eq!(restored_cursor["unix_sec"], json!(1_705_320_000i64));
    assert!(
        host2
            .notices
            .lock()
            .unwrap()
            .iter()
            .any(|(_, msg)| msg.contains("restored verified backup")),
        "expected backup fallback notice"
    );
}

#[test]
fn test_jump_slots_and_target_markers_non_pausing_hide() {
    let host = Arc::new(E2eHostApi::new(None));
    // 2024-01-15 08:00:00 UTC -> NY_CLOSE_EET (UTC+2 in Jan) = 10:00:00 chart
    host.set_utc(1_705_305_600);

    let kernel = PluginKernel::new(host.clone());
    kernel
        .register_packages(load_selected_official(&[
            "timezone-presets",
            "jump-slots",
            "target-markers",
        ]))
        .unwrap();
    kernel.activate_plugin("timezone-presets").unwrap();
    kernel.activate_plugin("jump-slots").unwrap();
    kernel.activate_plugin("target-markers").unwrap();

    // Verify jump-slots bar renders sleek single Next button (no Jump label / slot pill clutter)
    {
        let renders = host.ui_renders.lock().unwrap();
        let jump_render = renders
            .iter()
            .rev()
            .find(|(p, w, _)| p == "jump-slots" && w == "jump-bar")
            .expect("jump-bar rendered");
        assert_eq!(jump_render.2["label"].as_str(), Some("Next 12:00"));
    }

    // Trigger Next from 10:00 -> 12:00 NY_CLOSE_EET (10:00 UTC), then Next -> 13:00 (11:00 UTC), then Next -> 14:00 (12:00 UTC)
    kernel.dispatch_command("jump.next", Value::Null).unwrap();
    kernel.dispatch_command("jump.next", Value::Null).unwrap();
    kernel.dispatch_command("jump.next", Value::Null).unwrap();
    let seeks: Vec<i64> = host.seeks.lock().unwrap().iter().map(|(u, _)| *u).collect();
    assert_eq!(
        seeks,
        vec![
            1_705_312_800, // 2024-01-15 12:00 EET = 10:00 UTC
            1_705_316_400, // 2024-01-15 13:00 EET = 11:00 UTC
            1_705_320_000, // 2024-01-15 14:00 EET = 12:00 UTC
        ]
    );

    // target-markers default 14:30 (hides 5 min before = 14:25, pauseOnHide: false)
    // Drawn during ArmedVisible (10:00 / 14:20 EET) and countdown badge updated at 14:20
    let utc_1420 = 1_705_321_200i64;
    host.set_utc(utc_1420);
    kernel.emit_action(
        canonical::TICK_BATCH,
        &json!({ "last_utc_sec": utc_1420, "count": 1 }),
    );
    assert!(
        host.chart_sets
            .lock()
            .unwrap()
            .iter()
            .any(|(ns, obj)| ns == "target-markers" && obj["id"] == "ny-open" && obj["type"] == "vline"),
        "expected target-markers vline drawn before 14:25"
    );
    // target-markers draws on MT5 chart without cluttering the Focus Bar dock
    assert_eq!(host.pause_calls.load(Ordering::SeqCst), 0);

    // At 14:25 EET (12:25 UTC = 1_705_321_500) -> HiddenPreTarget (vline deleted, ZERO pause calls!)
    let utc_1425 = 1_705_321_500i64;
    host.set_utc(utc_1425);
    kernel.emit_action(
        canonical::TICK_BATCH,
        &json!({ "last_utc_sec": utc_1425, "count": 1 }),
    );
    assert!(
        host.chart_deletes
            .lock()
            .unwrap()
            .iter()
            .any(|(ns, id)| ns == "target-markers" && id == "ny-open"),
        "expected target-markers vline deleted at 14:25"
    );
    assert_eq!(
        host.pause_calls.load(Ordering::SeqCst),
        0,
        "pauseOnHide MUST remain false (never pause replay)"
    );
}

#[test]
#[ignore = "requires MT5TD_SAMPLE_NEWS_ZIP pointing to a simulator_ff_events.zip archive"]
fn test_news_calendar_real_92502_events_zip_blind_actual() {
    let zip_str = std::env::var("MT5TD_SAMPLE_NEWS_ZIP")
        .expect("set MT5TD_SAMPLE_NEWS_ZIP to the path of simulator_ff_events.zip");
    let zip_path = Path::new(&zip_str);
    assert!(
        zip_path.is_file(),
        "missing real zip at {}",
        zip_path.display()
    );

    let tmp = TempDir::new("news_zip");
    let status = Command::new("tar")
        .arg("-xf")
        .arg(zip_path)
        .arg("-C")
        .arg(&tmp.path)
        .status()
        .expect("run tar to extract simulator_ff_events.zip");
    assert!(status.success(), "tar extraction failed");

    let bin_path = tmp.path.join("simulator_ff_events.bin");
    assert!(bin_path.is_file(), "simulator_ff_events.bin not found in zip");
    let bin_bytes = fs::read(&bin_path).expect("read simulator_ff_events.bin");
    let header_count = u32::from_le_bytes(bin_bytes[8..12].try_into().unwrap());
    println!("simulator_ff_events.bin size={} bytes, header_count={header_count}", bin_bytes.len());
    assert_eq!(header_count, 92_502, "expected 92,502 events in .bin header");

    let host = Arc::new(E2eHostApi::new(None));
    *host.opened_file_bytes.lock().unwrap() = Some(bin_bytes);
    // Start replay early in 2010 before most events, then we'll query a real future event
    host.set_utc(1_262_304_000); // 2010-01-01 00:00:00 UTC

    let kernel = PluginKernel::new(host.clone());
    kernel
        .register_packages(load_selected_official(&["timezone-presets", "news-calendar"]))
        .unwrap();
    kernel.activate_plugin("timezone-presets").unwrap();
    kernel.activate_plugin("news-calendar").unwrap();

    // Disable minImpact filter so all events in range are returned for assertion
    kernel
        .dispatch_ui_message(
            "news-calendar",
            "news-import",
            json!({
                "type": "setFilters",
                "filters": { "currency": "ALL", "minImpact": 0, "drawVlines": false, "revealActualEarly": false }
            }),
        )
        .unwrap();

    host.ui_posts.lock().unwrap().clear();
    kernel
        .dispatch_ui_message("news-calendar", "news-import", json!({ "type": "import" }))
        .unwrap();

    // Pump QuickJS chunked import timers (92,502 / 5,000 = 19 turns)
    let mut done_total: Option<u64> = None;
    for t in 1..=200u64 {
        kernel.pump_timers(t);
        let snap = kernel.inspect_plugin("news-calendar").unwrap();
        println!(
            "turn={t} state={:?} heap_bytes={} max_mem={} last_exec_us={}",
            snap.state, snap.heap_bytes, snap.max_memory_bytes, snap.last_exec_us
        );
        if snap.state == PluginState::Faulted {
            panic!("news-calendar faulted at turn {t}: {:?} (logs={:?})", snap.last_error, snap.logs);
        }
        let posts = host.ui_posts.lock().unwrap();
        for (pid, wid, msg) in posts.iter().rev() {
            if pid == "news-calendar" && wid == "news-import" {
                let st = msg["importStatus"]["state"].as_str();
                if st == Some("error") {
                    panic!("news-calendar import failed: {}", msg["importStatus"]);
                }
                if st == Some("done") {
                    done_total = msg["totalEvents"].as_u64();
                    break;
                }
            }
        }
        if done_total.is_some() {
            break;
        }
    }
    let snap_after = kernel.inspect_plugin("news-calendar").unwrap();
    println!(
        "news-calendar state={:?} heap_bytes={} last_exec_us={} last_error={:?}",
        snap_after.state, snap_after.heap_bytes, snap_after.last_exec_us, snap_after.last_error
    );

    let crnews = host
        .storage_bytes
        .lock()
        .unwrap()
        .get(&("news-calendar".into(), "news_cache_v1".into()))
        .cloned()
        .expect("news_cache_v1 persisted in storage");
    assert_eq!(&crnews[0..4], b"CRNW");
    let cached_count = u32::from_le_bytes(crnews[8..12].try_into().unwrap());
    println!(
        "simulator_ff_events.bin header_count={header_count}, crnews_count={cached_count}, done_total={done_total:?}, crnews_bytes={}",
        crnews.len()
    );
    assert_eq!(header_count, 92_502);
    assert!(done_total.is_some(), "chunked import did not finish within 200 turns");
    assert_eq!(done_total.unwrap(), cached_count as u64);
    assert!(cached_count >= 90_000, "unexpectedly low cached count: {cached_count}");

    // Probe a timestamp window with a known event that has a non-null actual in 2024 (e.g. 2024-01-11 13:30 UTC US CPI)
    // First find an event around 2024-01-10..2024-01-13 by moving replay_utc to 2024-01-13 00:00:00 UTC (after those events)
    let after_utc = 1_705_104_000i64; // 2024-01-13 00:00:00 UTC
    host.ui_posts.lock().unwrap().clear();
    host.set_utc(after_utc);
    kernel.emit_action(
        canonical::TICK_BATCH,
        &json!({ "last_utc_sec": after_utc, "count": 1 }),
    );
    let post_after = host
        .ui_posts
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|(p, w, _)| p == "news-calendar" && w == "news-drawer")
        .map(|(_, _, m)| m.clone())
        .expect("news-drawer state after");

    let events_after = post_after["events"].as_array().unwrap();
    // Pick an event from that window whose actual is non-null when replay_utc >= ts_utc
    let target_ev = events_after
        .iter()
        .find(|ev| ev["actual"].is_string())
        .expect("expected at least one event with non-null actual in Jan 2024 window");
    let ev_ts = target_ev["ts_utc"].as_i64().unwrap();
    let ev_title = target_ev["title"].as_str().unwrap().to_string();

    // Verify NBSP / "null" normalization across all returned events
    for ev in events_after {
        for field in ["actual", "forecast", "previous", "title"] {
            if let Some(s) = ev[field].as_str() {
                assert!(!s.contains('\u{00a0}'), "unnormalized NBSP in {field}: {s:?}");
                assert_ne!(s.to_ascii_lowercase(), "null", "unnormalized 'null' string in {field}");
            }
        }
    }

    // Now set replay_utc strictly BEFORE ev_ts -> blind guard MUST force actual === null!
    let before_ev_utc = ev_ts - 60;
    host.ui_posts.lock().unwrap().clear();
    host.set_utc(before_ev_utc);
    kernel.emit_action(
        canonical::TICK_BATCH,
        &json!({ "last_utc_sec": before_ev_utc, "count": 1 }),
    );
    let post_before = host
        .ui_posts
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|(p, w, _)| p == "news-calendar" && w == "news-drawer")
        .map(|(_, _, m)| m.clone())
        .expect("news-drawer state before");
    let masked_ev = post_before["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|ev| ev["ts_utc"].as_i64() == Some(ev_ts) && ev["title"].as_str() == Some(&ev_title))
        .expect("expected same event in pre-release window");
    assert!(
        masked_ev["actual"].is_null(),
        "blind guard failed: expected actual === null when replay_utc ({before_ev_utc}) < ts_utc ({ev_ts}), got {:?}",
        masked_ev["actual"]
    );
}

#[test]
fn test_news_calendar_mt5_csv_scaling_and_truncated_bin_eof() {
    let mt5_csv = "\
ValueID,EventID,DateTime,Currency,Importance,EventName,Actual,Forecast,Previous
1,100,2024.01.15 15:30:00,USD,3,CPI m/m,500000,-100000,-9223372036854775808
2,101,2024.01.15 16:00:00,EUR,2,Trade Balance,-9223372036854775808,0,1500000
3,102,2024.01.15 16:30:00,GBP,1,Retail Sales,250000,250000,100000
";

    let host = Arc::new(E2eHostApi::new(None));
    // After all 3 events (16:30 NY_CLOSE_EET Jan 2024 = 14:30 UTC)
    host.set_utc(1_705_334_400); // 2024-01-15 16:00:00 UTC = 18:00 EET
    host.enqueue_picked_file("mt5_calendar.csv", mt5_csv.as_bytes().to_vec());

    let kernel = PluginKernel::new(host.clone());
    kernel
        .register_packages(load_selected_official(&["timezone-presets", "news-calendar"]))
        .unwrap();
    kernel.activate_plugin("timezone-presets").unwrap();
    kernel.activate_plugin("news-calendar").unwrap();

    kernel
        .dispatch_ui_message(
            "news-calendar",
            "news-import",
            json!({
                "type": "setFilters",
                "filters": { "currency": "ALL", "minImpact": 0, "drawVlines": false, "revealActualEarly": false }
            }),
        )
        .unwrap();

    host.ui_posts.lock().unwrap().clear();
    kernel
        .dispatch_ui_message("news-calendar", "news-import", json!({ "type": "import" }))
        .unwrap();

    let drawer_post = host
        .ui_posts
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|(p, w, _)| p == "news-calendar" && w == "news-drawer")
        .map(|(_, _, m)| m.clone())
        .expect("news-drawer state after MT5 CSV import");

    let events = drawer_post["events"].as_array().unwrap();
    assert_eq!(events.len(), 3, "expected 3 MT5 CSV events");

    let cpi = events.iter().find(|e| e["title"] == "CPI m/m").unwrap();
    assert_eq!(cpi["actual"], json!("0.5"));
    assert_eq!(cpi["forecast"], json!("-0.1"));
    assert!(cpi["previous"].is_null(), "LONG_MIN must map to null");
    assert_eq!(cpi["impact"], json!("high"));

    let trade = events.iter().find(|e| e["title"] == "Trade Balance").unwrap();
    assert!(trade["actual"].is_null(), "LONG_MIN must map to null");
    assert_eq!(trade["forecast"], json!("0"));
    assert_eq!(trade["previous"], json!("1.5"));
    assert_eq!(trade["impact"], json!("medium"));

    let retail = events.iter().find(|e| e["title"] == "Retail Sales").unwrap();
    assert_eq!(retail["actual"], json!("0.25"));
    assert_eq!(retail["forecast"], json!("0.25"));
    assert_eq!(retail["previous"], json!("0.1"));
    assert_eq!(retail["impact"], json!("low"));

    // Truncated .bin must terminate cleanly at EOF (zero infinite loop!)
    fn push_7bit_str(buf: &mut Vec<u8>, s: &str) {
        let bytes = s.as_bytes();
        let mut len = bytes.len();
        loop {
            let mut b = (len & 0x7f) as u8;
            len >>= 7;
            if len > 0 {
                b |= 0x80;
            }
            buf.push(b);
            if len == 0 {
                break;
            }
        }
        buf.extend_from_slice(bytes);
    }

    let mut trunc_bin = Vec::new();
    trunc_bin.extend_from_slice(&19737u32.to_le_bytes()); // start_day
    trunc_bin.extend_from_slice(&19738u32.to_le_bytes()); // end_day
    trunc_bin.extend_from_slice(&5u32.to_le_bytes()); // claims 5 events
    // 1 complete record
    trunc_bin.extend_from_slice(&1_705_320_000u32.to_le_bytes());
    push_7bit_str(&mut trunc_bin, "USD");
    trunc_bin.extend_from_slice(&3i32.to_le_bytes());
    push_7bit_str(&mut trunc_bin, "NFP");
    push_7bit_str(&mut trunc_bin, "200K");
    push_7bit_str(&mut trunc_bin, "180K");
    push_7bit_str(&mut trunc_bin, "175K");
    // Partial truncated 2nd record (cuts off mid-string)
    trunc_bin.extend_from_slice(&1_705_323_600u32.to_le_bytes());
    trunc_bin.extend_from_slice(&[5u8, b'E', b'U']);

    host.enqueue_picked_file("truncated_ff_events.bin", trunc_bin);
    host.ui_posts.lock().unwrap().clear();
    kernel
        .dispatch_ui_message("news-calendar", "news-import", json!({ "type": "import" }))
        .unwrap();

    let mut finished_state: Option<String> = None;
    let mut finished_total: Option<u64> = None;
    let mut turns = 0u64;
    for t in 1..=20u64 {
        turns = t;
        kernel.pump_timers(t);
        let posts = host.ui_posts.lock().unwrap();
        if let Some((_, _, msg)) = posts
            .iter()
            .rev()
            .find(|(p, w, _)| p == "news-calendar" && w == "news-import")
        {
            let st = msg["importStatus"]["state"].as_str().unwrap_or("");
            if st == "done" || st == "error" {
                finished_state = Some(st.to_string());
                finished_total = msg["totalEvents"].as_u64();
                break;
            }
        }
    }

    assert_eq!(
        finished_state.as_deref(),
        Some("done"),
        "truncated .bin did not terminate cleanly within {turns} turns"
    );
    assert_eq!(finished_total, Some(1));
    assert!(turns <= 5, "expected immediate EOF termination, took {turns} turns");
}

fn make_ctf_bytes(start_day: u32, end_day: u32, digits: u32, total_size: usize) -> Vec<u8> {
    const CTF_HEADER_SIZE: usize = 64;
    const CTF_OFFSET_ENTRIES: usize = 30_000;
    const CTF_DATA_START: usize = CTF_HEADER_SIZE + CTF_OFFSET_ENTRIES * 8;

    let mut buf = vec![0u8; total_size.max(CTF_DATA_START + 13)];
    buf[0..4].copy_from_slice(&start_day.to_le_bytes());
    buf[4..8].copy_from_slice(&end_day.to_le_bytes());
    buf[8..12].copy_from_slice(&digits.to_le_bytes());

    let off_pos = CTF_HEADER_SIZE + (start_day as usize) * 8;
    buf[off_pos..off_pos + 8].copy_from_slice(&(CTF_DATA_START as u64).to_le_bytes());

    let fl: u8 = (3 << 6) | (7 << 3) | 7;
    buf[CTF_DATA_START] = fl;
    buf[CTF_DATA_START + 1..CTF_DATA_START + 5].copy_from_slice(&1_705_320_000u32.to_le_bytes());
    buf[CTF_DATA_START + 5..CTF_DATA_START + 9].copy_from_slice(&109_500u32.to_le_bytes());
    buf[CTF_DATA_START + 9..CTF_DATA_START + 13].copy_from_slice(&109_510u32.to_le_bytes());
    buf
}

#[test]
fn test_multi_file_catalog_stat_distinct_symbols_and_large_scan_folder() {
    let tmp = TempDir::new("catalog_stat");
    let big_path = tmp.path.join("sim_ticks_USDJPY_2.ctf");
    let big_bytes = make_ctf_bytes(19739, 19740, 3, 5 * 1024 * 1024);
    fs::write(&big_path, &big_bytes).unwrap();

    let host = Arc::new(E2eHostApi::new(Some(tmp.path.clone())));
    host.enqueue_picked_file(
        "sim_ticks_EURUSD_part1.ctf",
        make_ctf_bytes(19737, 19737, 5, 0),
    );
    host.enqueue_picked_file(
        "sim_ticks_XAUUSD_part1.ctf",
        make_ctf_bytes(19738, 19738, 2, 0),
    );

    let kernel = PluginKernel::new(host.clone());
    kernel
        .register_packages(load_selected_official(&["multi-file-catalog"]))
        .unwrap();
    kernel.activate_plugin("multi-file-catalog").unwrap();

    // Pick two distinct .ctf files -> ctx.fs.stat resolves real filenames so symbols do NOT collide as "archive"
    kernel
        .dispatch_ui_message("multi-file-catalog", "catalog-settings", json!({ "type": "addFile" }))
        .unwrap();
    kernel
        .dispatch_ui_message("multi-file-catalog", "catalog-settings", json!({ "type": "addFile" }))
        .unwrap();

    let catalog = kernel
        .call_service_method("multi-file-catalog", "data.provider@1", "getCatalog", vec![])
        .unwrap();
    let arr = catalog.as_array().unwrap();
    assert_eq!(arr.len(), 2, "expected 2 distinct symbols in catalog: {catalog}");
    let symbols: Vec<&str> = arr.iter().filter_map(|e| e["symbol"].as_str()).collect();
    assert_eq!(symbols, vec!["EURUSD", "XAUUSD"]);

    // scanFolder with > 4 MB .ctf file uses readSlice header scan cleanly
    host.ui_posts.lock().unwrap().clear();
    kernel
        .dispatch_ui_message(
            "multi-file-catalog",
            "catalog-settings",
            json!({ "type": "scanFolder" }),
        )
        .unwrap();

    let post = host
        .ui_posts
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|(p, w, _)| p == "multi-file-catalog" && w == "catalog-settings")
        .map(|(_, _, m)| m.clone())
        .expect("catalog-settings post after scanFolder");

    let folder_entries = post["folderEntries"].as_array().unwrap();
    assert_eq!(folder_entries.len(), 1);
    let big_entry = &folder_entries[0];
    assert_eq!(big_entry["name"], json!("sim_ticks_USDJPY_2.ctf"));
    assert_eq!(big_entry["symbol"], json!("USDJPY"));
    assert!(big_entry["size"].as_u64().unwrap() > 4 * 1024 * 1024);
    assert_eq!(big_entry["startDay"], json!(19739));
    assert_eq!(big_entry["endDay"], json!(19740));
    assert_eq!(big_entry["digits"], json!(3));
}

#[test]
fn test_drawings_templates_flat_roundtrip_and_chart_snap_data_uri() {
    let host = Arc::new(E2eHostApi::new(None));
    host.set_utc(1_705_320_000);
    *host.exported_drawings.lock().unwrap() = json!([
        {
            "name": "H1_TREND_1",
            "type": "trend",
            "chart_tf": "H1",
            "time_chart_sec": 1_705_327_200i64,
            "price": 1.09500,
            "time2_chart_sec": 1_705_330_800i64,
            "price2": 1.09800,
            "color": "#111827",
            "style": "solid",
            "width": 2
        }
    ]);

    let kernel = PluginKernel::new(host.clone());
    kernel
        .register_packages(load_selected_official(&[
            "timezone-presets",
            "quick-journal",
            "drawings-templates",
            "chart-snap",
            "export-center",
        ]))
        .unwrap();
    for id in [
        "timezone-presets",
        "quick-journal",
        "drawings-templates",
        "chart-snap",
        "export-center",
    ] {
        kernel.activate_plugin(id).unwrap();
    }

    // drawings-templates: flat ExportedDrawing[] round-trip via session.collect -> session.restore
    let collected = kernel.apply_filter(
        canonical::SESSION_COLLECT,
        json!({ "cursor": null, "plugins": {} }),
    );
    let saved_drawings = collected["plugins"]["drawings-templates"]["drawings"]
        .as_array()
        .expect("flat ExportedDrawing[] array");
    assert_eq!(saved_drawings.len(), 1);
    assert_eq!(saved_drawings[0]["name"], json!("H1_TREND_1"));
    assert_eq!(saved_drawings[0]["time_utc_sec"], json!(1_705_320_000i64));
    assert_eq!(saved_drawings[0]["time2_utc_sec"], json!(1_705_323_600i64));

    kernel.emit_action(canonical::SESSION_RESTORE, &collected["plugins"]);
    let imported = host.imported_drawings.lock().unwrap();
    assert_eq!(imported.len(), 1);
    let restored_arr = imported[0].0.as_array().expect("flat ExportedDrawing[]");
    assert_eq!(restored_arr.len(), 1);
    assert_eq!(restored_arr[0]["name"], json!("H1_TREND_1"));
    assert_eq!(restored_arr[0]["time_chart_sec"], json!(1_705_327_200i64));
    assert_eq!(restored_arr[0]["time2_chart_sec"], json!(1_705_330_800i64));

    // chart-snap v2.1+: writes real PNG bytes via ctx.workspace.saveSnapshotPng (zero base64 bloat in JSON/export!)
    let raw_b64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    *host.screenshot_data.lock().unwrap() = raw_b64.to_string();
    kernel
        .dispatch_ui_message("chart-snap", "snap-btn", json!({ "action": "capture" }))
        .unwrap();

    *host.screenshot_data.lock().unwrap() = format!("data:image/png;base64,{raw_b64}");
    kernel
        .dispatch_ui_message("chart-snap", "snap-btn", json!({ "action": "capture" }))
        .unwrap();

    // Also verify session.collect cleanly records chart-snap state without embedding huge base64 data URIs
    let collected = kernel.apply_filter(
        canonical::SESSION_COLLECT,
        json!({ "cursor": null, "plugins": {} }),
    );
    assert!(collected["plugins"]["chart-snap"].is_object());
    assert!(
        !serde_json::to_string(&collected["plugins"]["chart-snap"])
            .unwrap()
            .contains("data:image/png;base64,"),
        "chart-snap v2.1+ must NOT bloat session JSON with base64 PNGs"
    );
}

#[test]
fn test_official_plugins_persian_locales_and_portuguese_language_pack() {
    let tmp = TempDir::new("i18n_lang_pack");
    let plugins_dir = tmp.path.as_path();

    // 1. Copy all 13 official plugins? Even faster: load official-plugins directly via load_from_directory!
    let official_root = repo_root().join("official-plugins");
    let host = Arc::new(E2eHostApi::new(None));
    let kernel_off = PluginKernel::new(host.clone());
    let loaded = kernel_off.load_from_directory(&official_root).expect("load official plugins with locales");
    assert_eq!(loaded.len(), 15, "expected all 15 official plugins");
    for pid in &loaded {
        let locales = kernel_off.plugin_locales(pid);
        let fa = locales.get("fa").unwrap_or_else(|| panic!("{pid} missing locales/fa.json"));
        assert!(
            fa.get("meta").and_then(|m| m.get("name")).and_then(|v| v.as_str()).is_some(),
            "{pid} locales/fa.json must define meta.name"
        );
    }

    // 2. Test a zero-JS standalone Portuguese language-pack plugin (`lang-pt`) + a JS consumer plugin
    let pt_dir = plugins_dir.join("lang-pt");
    fs::create_dir_all(pt_dir.join("locales")).unwrap();
    fs::write(
        pt_dir.join("manifest.json"),
        serde_json::to_string_pretty(&json!({
            "id": "lang-pt",
            "name": "Portuguese Language Pack",
            "version": "1.0.0",
            "apiVersion": "2.1",
            "permissions": [],
            "activation": [],
            "contributes": {
                "locales": [
                    {
                        "code": "pt",
                        "name": "Portuguese",
                        "nativeName": "Português",
                        "dir": "ltr",
                        "file": "locales/pt.json"
                    }
                ]
            }
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        pt_dir.join("locales/pt.json"),
        serde_json::to_string_pretty(&json!({
            "app": {
                "startNewSession": "Iniciar nova sessão",
                "loadPrevSession": "Carregar sessão anterior",
                "settings": "Configurações"
            },
            "plugins": {
                "i18n-probe": {
                    "strings": {
                        "hello": "Olá"
                    }
                }
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let probe_dir = plugins_dir.join("i18n-probe");
    fs::create_dir_all(probe_dir.join("locales")).unwrap();
    fs::write(
        probe_dir.join("manifest.json"),
        serde_json::to_string_pretty(&json!({
            "id": "i18n-probe",
            "name": "i18n Probe",
            "version": "1.0.0",
            "apiVersion": "2.1",
            "permissions": ["ui:slots"],
            "activation": ["onStartup"],
            "main": "index.js"
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        probe_dir.join("locales/fa.json"),
        r#"{"meta":{"name":"تست زبان"},"strings":{"hello":"سلام"}}"#,
    )
    .unwrap();
    fs::write(
        probe_dir.join("index.js"),
        r#"export default function apply(ctx) {
            ctx.on("language.changed", (evt) => {
                ctx.notice(`${evt.lang}:${evt.dir}:${ctx.i18n.t("hello", "Hello")}`);
            });
        }"#,
    )
    .unwrap();

    // Reject invalid locale codes
    let bad_manifest = json!({
        "id": "bad-lang",
        "name": "Bad Lang",
        "version": "1.0.0",
        "apiVersion": "2.1",
        "permissions": [],
        "contributes": {
            "locales": [
                { "code": "../evil", "name": "Bad", "nativeName": "Bad", "dir": "ltr", "file": "locales/x.json" }
            ]
        }
    });
    assert!(PluginManifest::from_json_str(&bad_manifest.to_string()).is_err());

    let host2 = Arc::new(E2eHostApi::new(None));
    let kernel2 = PluginKernel::new(host2.clone());
    kernel2.load_from_directory(plugins_dir).expect("load lang-pt + i18n-probe");
    kernel2.activate_plugin("lang-pt").expect("zero-JS language pack activates with 0 QuickJS heap");
    let snap_pt = kernel2.inspect_plugin("lang-pt").unwrap();
    assert_eq!(snap_pt.heap_bytes, 0, "language-pack plugin must allocate 0 QuickJS heap");
    assert_eq!(
        kernel2.plugin_locales("lang-pt")["pt"]["app"]["startNewSession"],
        "Iniciar nova sessão"
    );

    kernel2.activate_plugin("i18n-probe").unwrap();
    kernel2.set_language("fa", "rtl");
    kernel2.set_language("pt", "ltr");
    let notices = host2.notices.lock().unwrap().clone();
    assert!(notices.iter().any(|n| n.1.ends_with("fa:rtl:سلام")), "got {notices:?}");
    assert!(notices.iter().any(|n| n.1.ends_with("pt:ltr:Olá")), "got {notices:?}");
}

#[test]
fn test_news_pill_shows_only_watchlisted_events() {
    let mt5_csv = "\
ValueID,EventID,DateTime,Currency,Importance,EventName,Actual,Forecast,Previous
1,100,2024.01.15 03:30:00,AUD,2,Monetary Policy Meeting Minutes,0,0,0
2,101,2024.01.15 15:30:00,USD,3,CPI m/m,500000,-100000,0
";
    let host = Arc::new(E2eHostApi::new(None));
    // 2024-01-15 00:00:00 UTC (02:00 EET) -> AUD Monetary Policy at 03:30 EET is upcoming, USD CPI at 15:30 EET is later
    host.set_utc(1_705_276_800);
    host.enqueue_picked_file("news_watchlist.csv", mt5_csv.as_bytes().to_vec());

    let kernel = PluginKernel::new(host.clone());
    kernel
        .register_packages(load_selected_official(&["timezone-presets", "news-calendar"]))
        .unwrap();
    kernel.activate_plugin("timezone-presets").unwrap();
    kernel.activate_plugin("news-calendar").unwrap();

    // First clear watchlist completely -> news-pill must show plain "News", never unmarked AUD event!
    kernel
        .dispatch_ui_message("news-calendar", "news-import", json!({ "type": "setWatchlist", "watchlist": [] }))
        .unwrap();
    host.ui_renders.lock().unwrap().clear();
    kernel
        .dispatch_ui_message("news-calendar", "news-import", json!({ "type": "import" }))
        .unwrap();

    let pill_empty = host
        .ui_renders
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|(p, w, _)| p == "news-calendar" && w == "news-pill")
        .map(|(_, _, s)| s["label"].as_str().unwrap_or("").to_string())
        .expect("news-pill render with empty watchlist");
    assert_eq!(pill_empty, "News", "unmarked AUD event must NOT show in news-pill");

    // Now watch ONLY USD CPI -> news-pill must skip unmarked AUD and show USD CPI!
    host.ui_renders.lock().unwrap().clear();
    kernel
        .dispatch_ui_message(
            "news-calendar",
            "news-import",
            json!({
                "type": "setWatchlist",
                "watchlist": [
                    { "id": "cpi", "keyword": "CPI", "currency": "USD", "minImpact": 4, "color": "#D97706" }
                ]
            }),
        )
        .unwrap();
    let pill_watched = host
        .ui_renders
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|(p, w, _)| p == "news-calendar" && w == "news-pill")
        .map(|(_, _, s)| s["label"].as_str().unwrap_or("").to_string())
        .expect("news-pill render with CPI watchlist");
    assert!(
        pill_watched.starts_with("USD CPI"),
        "expected watched USD CPI in news-pill, got {pill_watched}"
    );
    assert!(!pill_watched.contains("AUD"), "unmarked AUD must never leak into news-pill");
}

#[test]
fn test_official_pack_emit_ownership_and_spoof_blocking() {
    let host = Arc::new(E2eHostApi::new(None));
    let kernel = PluginKernel::new(host.clone());
    let mut pkgs = load_selected_official(&[
        "timezone-presets",
        "quick-journal",
        "paper-trader",
        "chart-snap",
        "session-persistence",
        "jump-slots",
        "hotkey-profiles",
    ]);
    pkgs.push(PluginPackage {
        manifest: PluginManifest::from_json_str(
            r#"{
              "id": "untrusted-observer",
              "name": "Untrusted Observer",
              "version": "1.0.0",
              "apiVersion": "2.1",
              "permissions": ["storage:own"],
              "activation": ["onStartup"],
              "main": "index.js"
            }"#,
        )
        .unwrap(),
        main_js: Some(
            r#"
            export default function apply(ctx) {
              const seen = [];
              for (const evt of ["timezone.changed", "journal.changed", "hotkeys.changed"]) {
                ctx.on(evt, () => { seen.push(evt); ctx.storage.set("seen", seen); });
              }
              const denied = {};
              for (const evt of [
                "beforeSeek", "onBeforeClose", "session.restore", "trade.opened",
                "journal.changed", "timezone.changed", "snap.captureMeta",
                "before.jump", "hotkeys.changed", "session.dirty"
              ]) {
                try {
                  ctx.emit(evt, { spoof: true });
                  denied[evt] = false;
                } catch (e) {
                  denied[evt] = String(e).includes("PermissionDenied");
                }
              }
              ctx.storage.set("denied", denied);
            }
            "#
            .to_string(),
        ),
        theme_css: None,
        locales: HashMap::new(),
        root_dir: None,
    });

    kernel.register_packages(pkgs).unwrap();
    kernel.trigger_activation(&ActivationTrigger::OnStartup).unwrap();

    let denied = host
        .storage_get("untrusted-observer", "denied")
        .unwrap()
        .expect("denied map recorded");
    for evt in [
        "beforeSeek",
        "onBeforeClose",
        "session.restore",
        "trade.opened",
        "journal.changed",
        "timezone.changed",
        "snap.captureMeta",
        "before.jump",
        "hotkeys.changed",
        "session.dirty",
    ] {
        assert_eq!(denied[evt], json!(true), "expected spoof of '{evt}' to be blocked");
    }

    // Legitimate official providers still emit their domain events cleanly!
    kernel
        .dispatch_ui_message(
            "timezone-presets",
            "tz-settings",
            json!({ "action": "set-mode", "value": "UTC" }),
        )
        .unwrap();
    kernel
        .dispatch_command(
            "journal.save",
            json!({ "direction": "Buy", "setups": ["Setup A"], "result": "TP" }),
        )
        .unwrap();
    kernel
        .dispatch_ui_message(
            "hotkey-profiles",
            "hotkey-settings",
            json!({ "action": "reset" }),
        )
        .unwrap();

    let seen = host
        .storage_get("untrusted-observer", "seen")
        .unwrap()
        .unwrap_or_else(|| json!([]));
    let seen_arr = seen.as_array().unwrap();
    assert!(seen_arr.iter().any(|v| v == "timezone.changed"), "timezone.changed not received: {seen}");
    assert!(seen_arr.iter().any(|v| v == "journal.changed"), "journal.changed not received: {seen}");
    assert!(seen_arr.iter().any(|v| v == "hotkeys.changed"), "hotkeys.changed not received: {seen}");
}
