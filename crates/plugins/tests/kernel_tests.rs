use cleanreplay_plugins::hooks::{canonical, InterceptOutcome};
use cleanreplay_plugins::lifecycle::PluginState;
use cleanreplay_plugins::manifest::{resolve_load_order, ActivationTrigger, PluginManifest, UiSlot};
use cleanreplay_plugins::theme_sanitize::sanitize_theme_css;
use cleanreplay_plugins::{
    DirEntryInfo, FsStat, HostApi, NullHostApi, PluginError, PluginKernel, PluginPackage,
};
use serde_json::json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct RecordingHostApi {
    cleared_namespaces: Mutex<Vec<String>>,
    chart_objects: Mutex<Vec<(String, serde_json::Value)>>,
    ui_renders: Mutex<Vec<(String, String, serde_json::Value)>>,
    ui_removals: Mutex<Vec<(String, String)>>,
    notices: Mutex<Vec<(String, String)>>,
    seeks: Mutex<Vec<i64>>,
    storage_json: Mutex<HashMap<(String, String), serde_json::Value>>,
    storage_bytes: Mutex<HashMap<(String, String), Vec<u8>>>,
    dir_files: Mutex<HashMap<String, Vec<u8>>>,
}

impl RecordingHostApi {
    fn new() -> Self {
        Self::default()
    }
}

impl HostApi for RecordingHostApi {
    fn replay_state(&self) -> Result<serde_json::Value, PluginError> {
        Ok(json!({ "state": "Paused", "utc_sec": 1705320000 }))
    }
    fn replay_get_cursor(&self) -> Result<Option<serde_json::Value>, PluginError> {
        Ok(Some(json!({ "day": 19737, "tick_in_day": 42, "unix_sec": 1705320000 })))
    }
    fn replay_play(&self) -> Result<(), PluginError> { Ok(()) }
    fn replay_pause(&self) -> Result<(), PluginError> { Ok(()) }
    fn replay_set_speed(&self, _speed: f64) -> Result<(), PluginError> { Ok(()) }
    fn replay_step_ticks(&self, _ticks: u32) -> Result<(), PluginError> { Ok(()) }
    fn replay_step_bars(&self, _bars: u32, _tf_seconds: u32) -> Result<(), PluginError> { Ok(()) }
    fn replay_seek_utc(&self, utc_sec: i64, _opts: serde_json::Value) -> Result<(), PluginError> {
        self.seeks.lock().unwrap().push(utc_sec);
        Ok(())
    }
    fn replay_restore_cursor(&self, _cursor: serde_json::Value) -> Result<(), PluginError> { Ok(()) }

    fn chart_set_object(&self, namespace: &str, obj: serde_json::Value) -> Result<(), PluginError> {
        self.chart_objects.lock().unwrap().push((namespace.to_string(), obj));
        Ok(())
    }
    fn chart_delete_object(&self, _namespace: &str, _id: &str) -> Result<(), PluginError> { Ok(()) }
    fn chart_clear_namespace(&self, namespace: &str) -> Result<(), PluginError> {
        self.cleared_namespaces.lock().unwrap().push(namespace.to_string());
        Ok(())
    }
    fn chart_export_drawings(&self) -> Result<serde_json::Value, PluginError> { Ok(json!([])) }
    fn chart_import_drawings(&self, _drawings: serde_json::Value, _replace_all: bool) -> Result<(), PluginError> { Ok(()) }
    fn chart_save_template(&self, _chart_tf: &str) -> Result<Vec<u8>, PluginError> { Ok(Vec::new()) }
    fn chart_apply_template(&self, _chart_tf: &str, _bytes: &[u8]) -> Result<(), PluginError> { Ok(()) }
    fn chart_screenshot(&self, _chart_tf: &str, _opts: serde_json::Value) -> Result<String, PluginError> { Ok(String::new()) }

    fn kernel_register_data_provider(&self, _plugin_id: &str, _plan: serde_json::Value) -> Result<u64, PluginError> { Ok(1) }
    fn kernel_unregister_data_provider(&self, _plugin_id: &str, _handle: u64) -> Result<(), PluginError> { Ok(()) }
    fn kernel_register_time_projector(&self, _plugin_id: &str, _proj: serde_json::Value) -> Result<u64, PluginError> { Ok(1) }
    fn kernel_unregister_time_projector(&self, _plugin_id: &str, _handle: u64) -> Result<(), PluginError> { Ok(()) }

    fn ui_render(&self, plugin_id: &str, widget_id: &str, spec: serde_json::Value) -> Result<(), PluginError> {
        self.ui_renders.lock().unwrap().push((plugin_id.to_string(), widget_id.to_string(), spec));
        Ok(())
    }
    fn ui_remove_widget(&self, plugin_id: &str, widget_id: &str) -> Result<(), PluginError> {
        self.ui_removals.lock().unwrap().push((plugin_id.to_string(), widget_id.to_string()));
        Ok(())
    }
    fn ui_post(&self, _plugin_id: &str, _widget_id: &str, _message: serde_json::Value) -> Result<(), PluginError> { Ok(()) }
    fn register_command(&self, _plugin_id: &str, _command_id: &str) -> Result<(), PluginError> { Ok(()) }
    fn unregister_command(&self, _plugin_id: &str, _command_id: &str) -> Result<(), PluginError> { Ok(()) }
    fn show_notice(&self, plugin_id: &str, text: &str) {
        self.notices.lock().unwrap().push((plugin_id.to_string(), text.to_string()));
    }

    fn storage_get(&self, plugin_id: &str, key: &str) -> Result<Option<serde_json::Value>, PluginError> {
        Ok(self.storage_json.lock().unwrap().get(&(plugin_id.to_string(), key.to_string())).cloned())
    }
    fn storage_set(&self, plugin_id: &str, key: &str, value: serde_json::Value) -> Result<(), PluginError> {
        self.storage_json.lock().unwrap().insert((plugin_id.to_string(), key.to_string()), value);
        Ok(())
    }
    fn storage_get_bytes(&self, plugin_id: &str, key: &str) -> Result<Option<Vec<u8>>, PluginError> {
        Ok(self.storage_bytes.lock().unwrap().get(&(plugin_id.to_string(), key.to_string())).cloned())
    }
    fn storage_set_bytes(&self, plugin_id: &str, key: &str, bytes: &[u8]) -> Result<(), PluginError> {
        self.storage_bytes.lock().unwrap().insert((plugin_id.to_string(), key.to_string()), bytes.to_vec());
        Ok(())
    }

    fn fs_pick_open(&self, _plugin_id: &str, _filters: serde_json::Value) -> Result<Option<String>, PluginError> {
        Ok(Some("file-tok-1".into()))
    }
    fn fs_pick_save(&self, _plugin_id: &str, _default_name: &str, _filters: serde_json::Value) -> Result<Option<String>, PluginError> {
        Ok(Some("save-tok-1".into()))
    }
    fn fs_pick_folder(&self, _plugin_id: &str) -> Result<Option<String>, PluginError> {
        Ok(Some("dir-tok-1".into()))
    }
    fn fs_list_dir(&self, _plugin_id: &str, _dir_token: &str, _opts: serde_json::Value) -> Result<Vec<DirEntryInfo>, PluginError> {
        let files = self.dir_files.lock().unwrap();
        Ok(files
            .iter()
            .map(|(name, bytes)| DirEntryInfo {
                name: name.clone(),
                is_dir: false,
                size: bytes.len() as u64,
            })
            .collect())
    }
    fn fs_read_picked(&self, _plugin_id: &str, _file_token: &str) -> Result<Vec<u8>, PluginError> {
        Ok(b"hello-picked".to_vec())
    }
    fn fs_read_slice(&self, _plugin_id: &str, _file_token: &str, offset: u64, len: usize) -> Result<Vec<u8>, PluginError> {
        let data = b"0123456789ABCDEF";
        let start = (offset as usize).min(data.len());
        let end = (start + len).min(data.len());
        Ok(data[start..end].to_vec())
    }
    fn fs_write_atomic(&self, _plugin_id: &str, _file_token: &str, _bytes: &[u8]) -> Result<(), PluginError> {
        Ok(())
    }
    fn fs_write_atomic_in_dir(&self, _plugin_id: &str, _dir_token: &str, rel_path: &str, bytes: &[u8]) -> Result<(), PluginError> {
        self.dir_files.lock().unwrap().insert(rel_path.to_string(), bytes.to_vec());
        Ok(())
    }
    fn fs_read_in_dir(&self, _plugin_id: &str, _dir_token: &str, rel_path: &str) -> Result<Vec<u8>, PluginError> {
        self.dir_files
            .lock()
            .unwrap()
            .get(rel_path)
            .cloned()
            .ok_or_else(|| PluginError::Io(format!("not found: {rel_path}")))
    }
    fn fs_copy_in_dir(&self, _plugin_id: &str, _dir_token: &str, src_rel: &str, dst_rel: &str) -> Result<(), PluginError> {
        let mut files = self.dir_files.lock().unwrap();
        let bytes = files.get(src_rel).cloned().ok_or_else(|| PluginError::Io("missing src".into()))?;
        files.insert(dst_rel.to_string(), bytes);
        Ok(())
    }
    fn fs_remove_in_dir(&self, _plugin_id: &str, _dir_token: &str, rel_path: &str) -> Result<(), PluginError> {
        self.dir_files.lock().unwrap().remove(rel_path);
        Ok(())
    }
    fn fs_stat(&self, _plugin_id: &str, token: &str) -> Result<FsStat, PluginError> {
        if let Some((_dir, rel)) = token.split_once("::") {
            let files = self.dir_files.lock().unwrap();
            let bytes = files
                .get(rel)
                .ok_or_else(|| PluginError::Io(format!("not found: {rel}")))?;
            Ok(FsStat {
                name: rel.rsplit('/').next().unwrap_or(rel).to_string(),
                size: bytes.len() as u64,
                is_dir: false,
            })
        } else if token == "dir-tok-1" {
            Ok(FsStat {
                name: "session".into(),
                size: 0,
                is_dir: true,
            })
        } else {
            Ok(FsStat {
                name: "EURUSD_2024.ctf".into(),
                size: 16,
                is_dir: false,
            })
        }
    }
}

fn pkg(manifest_json: &str, js: Option<&str>, css: Option<&str>) -> PluginPackage {
    PluginPackage {
        manifest: PluginManifest::from_json_str(manifest_json).expect("valid manifest"),
        main_js: js.map(str::to_string),
        theme_css: css.map(str::to_string),
        locales: std::collections::HashMap::new(),
        root_dir: None,
    }
}

#[test]
fn test_static_manifest_zero_js_and_validation() {
    let kernel = PluginKernel::new(Arc::new(NullHostApi::new()));

    // Invalid JS syntax would fail if executed — proves static registration executes 0 JS!
    let p = pkg(
        r#"{
          "id": "lazy-pill",
          "name": "Lazy Pill",
          "version": "1.0.0",
          "apiVersion": "2.0",
          "permissions": ["ui:slots"],
          "activation": ["onCommand:pill.open"],
          "main": "index.js",
          "contributes": {
            "ui": [
              { "id": "pill", "slot": "bar.right", "mode": "declarative", "title": "Pill" }
            ]
          }
        }"#,
        Some("this is invalid JS syntax {{{{ !!!"),
        None,
    );

    let order = kernel.register_packages(vec![p]).unwrap();
    assert_eq!(order, vec!["lazy-pill"]);
    assert!(!kernel.is_active("lazy-pill"));
    assert!(!kernel.has_sandbox("lazy-pill"));

    let snap = kernel.inspect_plugin("lazy-pill").unwrap();
    assert_eq!(snap.state, PluginState::Registered);
    assert_eq!(snap.heap_bytes, 0);

    let slot_ui = kernel.static_ui_for_slot(UiSlot::BarRight);
    assert_eq!(slot_ui.len(), 1);
    assert_eq!(slot_ui[0].0, "lazy-pill");
    assert!(slot_ui[0].1.entry.is_none());

    // Triggering unrelated event leaves lazy plugin unactivated (0 MB RAM)
    let activated = kernel.trigger_activation(&ActivationTrigger::OnStartup).unwrap();
    assert!(activated.is_empty());
    assert!(!kernel.has_sandbox("lazy-pill"));

    // Validation edge cases: iframe requires entry, limits bounds, apiVersion
    let bad_iframe = PluginManifest::from_json_str(
        r#"{
          "id": "bad-ui",
          "name": "Bad UI",
          "version": "1.0.0",
          "apiVersion": "2.0",
          "permissions": [],
          "main": "index.js",
          "contributes": {
            "ui": [{ "id": "w", "slot": "drawer.tabs", "mode": "iframe", "title": "W" }]
          }
        }"#,
    );
    assert!(matches!(bad_iframe, Err(PluginError::ManifestInvalid(_))));

    let bad_limits = PluginManifest::from_json_str(
        r#"{
          "id": "bad-lim",
          "name": "Bad Lim",
          "version": "1.0.0",
          "apiVersion": "2.0",
          "permissions": [],
          "main": "index.js",
          "limits": { "maxMemoryMb": 513, "maxExecMs": 250 }
        }"#,
    );
    assert!(matches!(bad_limits, Err(PluginError::ManifestInvalid(_))));
}

#[test]
fn test_circular_dependency_and_missing_required_service_rejection() {
    let a = PluginManifest::from_json_str(
        r#"{
          "id": "plug-a",
          "name": "A",
          "version": "1.0.0",
          "apiVersion": "2.0",
          "permissions": [],
          "provides": ["svc.a@1"],
          "inject": ["svc.b@1"],
          "main": "index.js"
        }"#,
    )
    .unwrap();
    let b = PluginManifest::from_json_str(
        r#"{
          "id": "plug-b",
          "name": "B",
          "version": "1.0.0",
          "apiVersion": "2.0",
          "permissions": [],
          "provides": ["svc.b@1"],
          "inject": ["svc.a@1"],
          "main": "index.js"
        }"#,
    )
    .unwrap();

    let res = resolve_load_order(&[a, b.clone()]);
    assert!(matches!(res, Err(PluginError::CyclicDependency(ref ids)) if ids.len() == 2));

    let missing = resolve_load_order(&[b]);
    assert!(matches!(
        missing,
        Err(PluginError::MissingRequiredService { ref plugin_id, ref service })
            if plugin_id == "plug-b" && service == "svc.a@1"
    ));
}

#[test]
fn test_prefix_di_match_and_cross_sandbox_rpc() {
    let kernel = PluginKernel::new(Arc::new(NullHostApi::new()));

    let tz = pkg(
        r#"{
          "id": "timezone-presets",
          "name": "TZ Presets",
          "version": "1.0.0",
          "apiVersion": "2.0",
          "permissions": ["time:read"],
          "activation": ["onStartup"],
          "provides": ["time.projector@1"],
          "main": "index.js"
        }"#,
        Some(
            r#"
            export default function apply(ctx) {
              ctx.provide("time.projector@1", {
                modeId: "NY_CLOSE_EET",
                projectLabel(utcSec) {
                  return ctx.tz.convert(utcSec, "NY_CLOSE_EET").date_iso;
                }
              });
            }
            "#,
        ),
        None,
    );

    let consumer = pkg(
        r#"{
          "id": "jump-slots",
          "name": "Jump Slots",
          "version": "1.0.0",
          "apiVersion": "2.0",
          "permissions": ["storage:own"],
          "activation": ["onStartup"],
          "inject": ["time.projector?"],
          "main": "index.js"
        }"#,
        Some(
            r#"
            export default function apply(ctx) {
              const hasPrefix = ctx.has("time.projector");
              const hasOpt = ctx.has("time.projector?");
              const proj = ctx.inject("time.projector?");
              const label = proj ? proj.projectLabel(1705320000) : "none";
              ctx.storage.set("di_result", {
                hasPrefix,
                hasOpt,
                modeId: proj ? proj.modeId : null,
                label
              });
            }
            "#,
        ),
        None,
    );

    let order = kernel.register_packages(vec![consumer, tz]).unwrap();
    assert_eq!(order, vec!["timezone-presets", "jump-slots"]);

    kernel.trigger_activation(&ActivationTrigger::OnStartup).unwrap();
    let stored = kernel
        .host()
        .storage_get("jump-slots", "di_result")
        .unwrap()
        .unwrap();
    assert_eq!(stored["hasPrefix"], json!(true));
    assert_eq!(stored["hasOpt"], json!(true));
    assert_eq!(stored["modeId"], json!("NY_CLOSE_EET"));
    assert_eq!(stored["label"], json!("2024-01-15"));

    let snap = kernel.inspect_plugin("jump-slots").unwrap();
    assert_eq!(snap.inject_status.len(), 1);
    assert_eq!(
        snap.inject_status[0].resolved_service.as_deref(),
        Some("time.projector@1")
    );
    assert!(snap.inject_status[0].satisfied);
}

#[test]
fn test_provider_unload_cascade() {
    let kernel = PluginKernel::new(Arc::new(NullHostApi::new()));

    let prov_a = pkg(
        r#"{
          "id": "prov-a", "name": "A", "version": "1.0.0", "apiVersion": "2.0",
          "permissions": [], "activation": ["onStartup"], "provides": ["svc.a@1"], "main": "index.js"
        }"#,
        Some(r#"export default function apply(ctx) { ctx.provide("svc.a@1", { ok: true }); }"#),
        None,
    );
    let mid_b = pkg(
        r#"{
          "id": "mid-b", "name": "B", "version": "1.0.0", "apiVersion": "2.0",
          "permissions": [], "activation": ["onStartup"], "provides": ["svc.b@1"], "inject": ["svc.a@1"], "main": "index.js"
        }"#,
        Some(r#"export default function apply(ctx) { ctx.provide("svc.b@1", { ok: true }); }"#),
        None,
    );
    let leaf_c = pkg(
        r#"{
          "id": "leaf-c", "name": "C", "version": "1.0.0", "apiVersion": "2.0",
          "permissions": [], "activation": ["onStartup"], "inject": ["svc.b@1"], "main": "index.js"
        }"#,
        Some(r#"export default function apply(ctx) {}"#),
        None,
    );
    let opt_d = pkg(
        r#"{
          "id": "opt-d", "name": "D", "version": "1.0.0", "apiVersion": "2.0",
          "permissions": [], "activation": ["onStartup"], "inject": ["svc.a?"], "main": "index.js"
        }"#,
        Some(r#"export default function apply(ctx) {}"#),
        None,
    );

    kernel
        .register_packages(vec![leaf_c, opt_d, mid_b, prov_a])
        .unwrap();
    kernel.trigger_activation(&ActivationTrigger::OnStartup).unwrap();

    assert!(kernel.is_active("prov-a"));
    assert!(kernel.is_active("mid-b"));
    assert!(kernel.is_active("leaf-c"));
    assert!(kernel.is_active("opt-d"));

    kernel.unload_plugin("prov-a").unwrap();

    assert!(!kernel.is_active("prov-a"));
    assert!(!kernel.is_active("mid-b"));
    assert!(!kernel.is_active("leaf-c"));
    // Optional dependent stays active!
    assert!(kernel.is_active("opt-d"));
}

#[test]
fn test_lifo_effect_teardown_and_namespace_clear() {
    let host = Arc::new(RecordingHostApi::new());
    let kernel = PluginKernel::new(host.clone());

    let p = pkg(
        r#"{
          "id": "lifo-plugin",
          "name": "LIFO Plugin",
          "version": "1.0.0",
          "apiVersion": "2.0",
          "permissions": ["storage:own", "chart:draw", "ui:slots"],
          "activation": ["onStartup"],
          "main": "index.js"
        }"#,
        Some(
            r##"
            export default function apply(ctx) {
              const order = [];
              ctx.storage.set("teardown", order);

              ctx.ui.render("w1", { kind: "badge", text: "hi" });
              ctx.chart.setObject("lifo-plugin", {
                id: "m1", type: "vline", time_chart_sec: 1705320000, color: "#111827"
              });

              ctx.effect(() => {
                return () => {
                  const arr = ctx.storage.get("teardown") || [];
                  arr.push("first");
                  ctx.storage.set("teardown", arr);
                };
              });
              ctx.effect(() => {
                return () => {
                  const arr = ctx.storage.get("teardown") || [];
                  arr.push("second");
                  ctx.storage.set("teardown", arr);
                };
              });
              ctx.effect(() => {
                const tid = ctx.setInterval(() => {}, 100);
                return () => {
                  ctx.clearInterval(tid);
                  const arr = ctx.storage.get("teardown") || [];
                  arr.push("third");
                  ctx.storage.set("teardown", arr);
                };
              });
            }
            "##,
        ),
        None,
    );

    kernel.register_packages(vec![p]).unwrap();
    kernel.trigger_activation(&ActivationTrigger::OnStartup).unwrap();
    assert_eq!(host.chart_objects.lock().unwrap().len(), 1);
    assert_eq!(host.ui_renders.lock().unwrap().len(), 1);

    kernel.unload_plugin("lifo-plugin").unwrap();

    let teardown = kernel
        .host()
        .storage_get("lifo-plugin", "teardown")
        .unwrap()
        .unwrap();
    assert_eq!(teardown, json!(["third", "second", "first"]));
    assert_eq!(
        host.cleared_namespaces.lock().unwrap().as_slice(),
        &["lifo-plugin"]
    );
    assert_eq!(
        host.ui_removals.lock().unwrap().as_slice(),
        &[("lifo-plugin".to_string(), "w1".to_string())]
    );
    assert!(!kernel.has_sandbox("lifo-plugin"));
}

#[test]
fn test_infinite_loop_timeout_and_isolation() {
    let kernel = PluginKernel::new(Arc::new(NullHostApi::new()));

    let bad = pkg(
        r#"{
          "id": "looper",
          "name": "Looper",
          "version": "1.0.0",
          "apiVersion": "2.0",
          "permissions": [],
          "activation": ["onStartup"],
          "limits": { "maxMemoryMb": 8, "maxExecMs": 250 },
          "main": "index.js"
        }"#,
        Some(r#"export default function apply() { while (true) {} }"#),
        None,
    );
    let good = pkg(
        r#"{
          "id": "healthy",
          "name": "Healthy",
          "version": "1.0.0",
          "apiVersion": "2.0",
          "permissions": ["storage:own"],
          "activation": ["onStartup"],
          "main": "index.js"
        }"#,
        Some(r#"export default function apply(ctx) { ctx.storage.set("ok", true); }"#),
        None,
    );

    kernel.register_packages(vec![bad, good]).unwrap();
    let err = kernel.activate_plugin("looper").unwrap_err();
    assert!(
        matches!(err, PluginError::Timeout { ref plugin_id, max_exec_ms: 250 } if plugin_id == "looper"),
        "expected Timeout, got {err:?}"
    );

    let snap = kernel.inspect_plugin("looper").unwrap();
    assert_eq!(snap.state, PluginState::Faulted);
    assert!(!kernel.has_sandbox("looper"));
    let hist = kernel.state_history("looper");
    assert!(hist.contains(&PluginState::Faulted));
    assert!(hist.contains(&PluginState::Suspending));

    // Sibling plugin activates and runs completely unaffected
    kernel.activate_plugin("healthy").unwrap();
    assert!(kernel.is_active("healthy"));
    assert_eq!(
        kernel.host().storage_get("healthy", "ok").unwrap(),
        Some(json!(true))
    );
}

#[test]
fn test_memory_limit_exceeded_abort() {
    let kernel = PluginKernel::new(Arc::new(NullHostApi::new()));

    let hog = pkg(
        r#"{
          "id": "mem-hog",
          "name": "Mem Hog",
          "version": "1.0.0",
          "apiVersion": "2.0",
          "permissions": [],
          "activation": ["onStartup"],
          "limits": { "maxMemoryMb": 8, "maxExecMs": 1000 },
          "main": "index.js"
        }"#,
        Some(
            r#"
            export default function apply() {
              const chunks = [];
              for (let i = 0; i < 16; i++) {
                chunks.push(new Uint8Array(1024 * 1024));
              }
              return chunks.length;
            }
            "#,
        ),
        None,
    );

    kernel.register_packages(vec![hog]).unwrap();
    let err = kernel.activate_plugin("mem-hog").unwrap_err();
    assert!(
        matches!(err, PluginError::MemoryExceeded { ref plugin_id, max_memory_mb: 8 } if plugin_id == "mem-hog"),
        "expected MemoryExceeded, got {err:?}"
    );
    assert_eq!(kernel.inspect_plugin("mem-hog").unwrap().state, PluginState::Faulted);
}

#[test]
fn test_permission_denied_and_deny_by_default_globals() {
    let kernel = PluginKernel::new(Arc::new(NullHostApi::new()));

    let no_replay = pkg(
        r#"{
          "id": "no-replay",
          "name": "No Replay",
          "version": "1.0.0",
          "apiVersion": "2.0",
          "permissions": ["data:read", "storage:own", "chart:draw"],
          "activation": ["onStartup"],
          "main": "index.js"
        }"#,
        Some(
            r##"
            export default function apply(ctx) {
              ctx.storage.set("globals", {
                fetch: typeof fetch,
                xhr: typeof XMLHttpRequest,
                proc: typeof process,
                req: typeof require
              });
              // Attempt cross-namespace chart write
              try {
                ctx.chart.setObject("other-plugin", { id: "x", type: "vline", time_chart_sec: 1, color: "#000000" });
              } catch (e) {
                ctx.storage.set("nsErr", String(e));
              }
              // Uncaught PermissionDenied on replay.play()
              ctx.replay.play();
            }
            "##,
        ),
        None,
    );

    kernel.register_packages(vec![no_replay]).unwrap();
    let err = kernel.activate_plugin("no-replay").unwrap_err();
    assert!(
        matches!(err, PluginError::PermissionDenied { ref plugin_id, .. } if plugin_id == "no-replay"),
        "expected PermissionDenied, got {err:?}"
    );

    let globals = kernel
        .host()
        .storage_get("no-replay", "globals")
        .unwrap()
        .unwrap();
    assert_eq!(
        globals,
        json!({ "fetch": "undefined", "xhr": "undefined", "proc": "undefined", "req": "undefined" })
    );
    let ns_err = kernel
        .host()
        .storage_get("no-replay", "nsErr")
        .unwrap()
        .unwrap();
    assert!(ns_err.as_str().unwrap().contains("PermissionDenied"));
}

#[test]
fn test_css_theme_sanitizer_and_css_only_theme_calm_dark() {
    let dirty_css = r#"
      @import url("https://evil.example/font.css");
      @font-face { font-family: "Evil"; src: url("http://evil.example/f.woff2"); }
      body { background: red !important; display: none; }
      :root {
        --cr-bg: #0C0E11;
        --cr-surface: #13161B;
        --cr-bad-url: url("https://evil.example/track.png");
        --not-cr: #ffffff;
        color: pink;
      }
      .cr-theme, .raw-selector {
        --cr-border: #252B34;
        --cr-primary: #F3F4F6;
      }
    "#;

    let sanitized = sanitize_theme_css(dirty_css);
    assert!(!sanitized.css.contains("@import"));
    assert!(!sanitized.css.contains("@font-face"));
    assert!(!sanitized.css.contains("url("));
    assert!(!sanitized.css.contains("body"));
    assert!(!sanitized.css.contains(".raw-selector"));
    assert!(!sanitized.css.contains("--not-cr"));
    assert!(!sanitized.css.contains("color:"));
    assert_eq!(sanitized.properties.get("--cr-bg").map(String::as_str), Some("#0C0E11"));
    assert_eq!(sanitized.properties.get("--cr-surface").map(String::as_str), Some("#13161B"));
    assert_eq!(sanitized.properties.get("--cr-border").map(String::as_str), Some("#252B34"));
    assert_eq!(sanitized.properties.get("--cr-primary").map(String::as_str), Some("#F3F4F6"));
    assert_eq!(sanitized.properties.len(), 4);
    assert!(sanitized.stripped_count >= 6);

    // Load CSS-only theme-calm-dark with 0 JS runtime
    let kernel = PluginKernel::new(Arc::new(NullHostApi::new()));
    let calm_dark = pkg(
        r#"{
          "id": "theme-calm-dark",
          "name": "Calm Dark",
          "version": "1.0.0",
          "apiVersion": "2.0",
          "permissions": ["theme:override"],
          "activation": ["onStartup"],
          "theme": "style.css"
        }"#,
        None,
        Some(dirty_css),
    );
    kernel.register_packages(vec![calm_dark]).unwrap();
    kernel.trigger_activation(&ActivationTrigger::OnStartup).unwrap();

    assert!(kernel.is_active("theme-calm-dark"));
    assert!(!kernel.has_sandbox("theme-calm-dark"));
    let snap = kernel.inspect_plugin("theme-calm-dark").unwrap();
    assert!(snap.css_only);
    assert_eq!(snap.heap_bytes, 0);
    assert_eq!(snap.state, PluginState::Active);
    assert!(kernel.sanitized_theme_css("theme-calm-dark").is_some());
}

#[test]
fn test_three_plugin_session_collect_priority_and_session_restore() {
    let kernel = PluginKernel::new(Arc::new(NullHostApi::new()));

    let journal = pkg(
        r#"{
          "id": "quick-journal", "name": "Journal", "version": "1.0.0", "apiVersion": "2.0",
          "permissions": ["storage:own"], "activation": ["onStartup"], "main": "index.js"
        }"#,
        Some(
            r#"
            export default function apply(ctx) {
              let trades = [{ id: 1, setup: "A" }];
              ctx.filter("session.collect", (snap) => {
                snap.order.push("quick-journal");
                snap.plugins["quick-journal"] = { trades };
                return snap;
              }, { priority: 10 });
              ctx.on("session.restore", (plugins) => {
                if (plugins["quick-journal"]) {
                  trades = plugins["quick-journal"].trades;
                  ctx.storage.set("restored_trades", trades);
                }
              });
            }
            "#,
        ),
        None,
    );
    let drawings = pkg(
        r#"{
          "id": "drawings-templates", "name": "Drawings", "version": "1.0.0", "apiVersion": "2.0",
          "permissions": ["storage:own"], "activation": ["onStartup"], "main": "index.js"
        }"#,
        Some(
            r#"
            export default function apply(ctx) {
              ctx.filter("session.collect", (snap) => {
                snap.order.push("drawings-templates");
                snap.plugins["drawings-templates"] = { drawings: ["H1_LINE"] };
                return snap;
              }, { priority: 20 });
              ctx.on("session.restore", (plugins) => {
                if (plugins["drawings-templates"]) {
                  ctx.storage.set("restored_drawings", plugins["drawings-templates"].drawings);
                }
              });
            }
            "#,
        ),
        None,
    );
    let markers = pkg(
        r#"{
          "id": "target-markers", "name": "Markers", "version": "1.0.0", "apiVersion": "2.0",
          "permissions": ["storage:own"], "activation": ["onStartup"], "main": "index.js"
        }"#,
        Some(
            r#"
            export default function apply(ctx) {
              ctx.filter("session.collect", (snap) => {
                snap.order.push("target-markers");
                snap.plugins["target-markers"] = { target: "14:30" };
                return snap;
              }, { priority: 5 });
              ctx.on("session.restore", (plugins) => {
                if (plugins["target-markers"]) {
                  ctx.storage.set("restored_target", plugins["target-markers"].target);
                }
              });
            }
            "#,
        ),
        None,
    );

    kernel.register_packages(vec![drawings, journal, markers]).unwrap();
    kernel.trigger_activation(&ActivationTrigger::OnStartup).unwrap();

    let collected = kernel.apply_filter(
        canonical::SESSION_COLLECT,
        json!({ "cursor": { "day": 10 }, "order": [], "plugins": {} }),
    );
    assert_eq!(
        collected["order"],
        json!(["target-markers", "quick-journal", "drawings-templates"])
    );
    assert_eq!(
        collected["plugins"]["quick-journal"]["trades"],
        json!([{ "id": 1, "setup": "A" }])
    );
    assert_eq!(
        collected["plugins"]["drawings-templates"]["drawings"],
        json!(["H1_LINE"])
    );
    assert_eq!(
        collected["plugins"]["target-markers"]["target"],
        json!("14:30")
    );

    // Restore from modified snapshot
    let mut restored_plugins = collected["plugins"].clone();
    restored_plugins["quick-journal"]["trades"] = json!([{ "id": 99, "setup": "B" }]);
    kernel.emit_action(canonical::SESSION_RESTORE, &restored_plugins);

    assert_eq!(
        kernel.host().storage_get("quick-journal", "restored_trades").unwrap(),
        Some(json!([{ "id": 99, "setup": "B" }]))
    );
    assert_eq!(
        kernel.host().storage_get("drawings-templates", "restored_drawings").unwrap(),
        Some(json!(["H1_LINE"]))
    );
    assert_eq!(
        kernel.host().storage_get("target-markers", "restored_target").unwrap(),
        Some(json!("14:30"))
    );
}

#[test]
fn test_on_before_close_and_sdk_bindings_roundtrip() {
    let host = Arc::new(RecordingHostApi::new());
    let kernel = PluginKernel::new(host.clone());

    let p = pkg(
        r#"{
          "id": "session-persistence",
          "name": "Session Persistence",
          "version": "1.0.0",
          "apiVersion": "2.0",
          "permissions": ["data:read", "replay:control", "storage:own", "fs:ask"],
          "activation": ["onStartup"],
          "main": "index.js"
        }"#,
        Some(
            r#"
            export default function apply(ctx) {
              console.log("session-persistence ready");
              const enc = new TextEncoder();
              const dec = new TextDecoder();
              const bytes = enc.encode("cleanreplay-bytes");
              ctx.storage.setBytes("bin_key", bytes);
              const readBack = dec.decode(ctx.storage.getBytes("bin_key"));
              const digest = ctx.crypto.sha256(bytes);
              ctx.storage.set("meta", { readBack, digest });

              const dirTok = ctx.fs.pickFolder();
              ctx.on("onBeforeClose", (evt) => {
                const payload = enc.encode(JSON.stringify({ closedAt: evt.ts, digest }));
                ctx.fs.writeAtomicInDir(dirTok, "session.json", payload);
                ctx.fs.copyInDir(dirTok, "session.json", "backups/snap_1.json");
                ctx.storage.set("flushed", true);
              });

              ctx.intercept("beforeSeek", (info) => {
                if (info.target_utc_sec < 0) {
                  return { action: "cancel", reason: "negative utc disallowed" };
                }
                return { action: "continue" };
              });
            }
            "#,
        ),
        None,
    );

    kernel.register_packages(vec![p]).unwrap();
    kernel.trigger_activation(&ActivationTrigger::OnStartup).unwrap();

    // Check storage bytes + sha256 + TextEncoder/TextDecoder + console logs
    let meta = host.storage_get("session-persistence", "meta").unwrap().unwrap();
    assert_eq!(meta["readBack"], json!("cleanreplay-bytes"));
    assert_eq!(meta["digest"].as_str().unwrap().len(), 64);

    // Emit onBeforeClose
    kernel.emit_action(canonical::ON_BEFORE_CLOSE, &json!({ "ts": 1705320123 }));
    assert_eq!(
        host.storage_get("session-persistence", "flushed").unwrap(),
        Some(json!(true))
    );
    let saved = host
        .fs_read_in_dir("session-persistence", "dir-tok-1", "backups/snap_1.json")
        .unwrap();
    let saved_json: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(saved_json["closedAt"], json!(1705320123));

    // Verify beforeSeek intercept
    let veto = kernel.evaluate_intercept(canonical::BEFORE_SEEK, &json!({ "target_utc_sec": -10 }));
    assert_eq!(veto, InterceptOutcome::Cancel("negative utc disallowed".into()));
    let allow = kernel.evaluate_intercept(canonical::BEFORE_SEEK, &json!({ "target_utc_sec": 100 }));
    assert_eq!(allow, InterceptOutcome::Continue);

    // Verify Inspector logs & < 50 ms hot reload
    let snap = kernel.inspect_plugin("session-persistence").unwrap();
    assert_eq!(snap.logs.len(), 1);
    assert_eq!(snap.logs[0].message, "session-persistence ready");

    let reload = kernel.reload_plugin("session-persistence").unwrap();
    assert_eq!(reload.state, PluginState::Active);
    assert!(reload.duration_us < 50_000, "reload took {}us", reload.duration_us);
}

#[test]
fn test_tz_convert_timers_lazy_command_and_directory_load() {
    let host = Arc::new(RecordingHostApi::new());
    let kernel = PluginKernel::new(host.clone());

    // 1. Create a real temporary plugin folder in the OS temp directory
    let tmp_dir = std::env::temp_dir().join("cleanreplay_m3_dir_test");
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let plug_dir = tmp_dir.join("hello-cmd");
    std::fs::create_dir_all(&plug_dir).unwrap();

    std::fs::write(
        plug_dir.join("manifest.json"),
        r#"{
          "id": "hello-cmd",
          "name": "Hello Cmd",
          "version": "1.0.0",
          "apiVersion": "2.0",
          "permissions": ["time:read", "hotkey:register", "storage:own", "ui:slots"],
          "activation": ["onCommand:hello.run"],
          "main": "index.js",
          "contributes": {
            "commands": [{ "id": "hello.run", "title": "Run Hello", "defaultHotkey": "H" }],
            "ui": [{ "id": "pill", "slot": "bar.center", "mode": "declarative", "title": "Hello" }]
          }
        }"#,
    )
    .unwrap();

    std::fs::write(
        plug_dir.join("index.js"),
        r#"
        export default function apply(ctx) {
          let ticks = 0;
          ctx.command("hello.run", (arg) => {
            const winter = ctx.tz.convert(1705320000, "NY_CLOSE_EET"); // 2024-01-15 12:00 UTC -> 14:00 (+120m)
            const summer = ctx.tz.convert(1721044800, "NY_CLOSE_EET"); // 2024-07-15 12:00 UTC -> 15:00 (+180m)
            ctx.storage.set("tz", { winter, summer, arg });
          });
          ctx.setInterval(() => {
            ticks += 1;
            ctx.storage.set("timer_ticks", ticks);
          }, 100);
          ctx.ui.onMessage("pill", (msg) => {
            ctx.storage.set("ui_msg", msg);
          });
        }
        "#,
    )
    .unwrap();

    // Non-existent dir returns 0 plugins cleanly
    assert!(kernel
        .load_from_directory(&tmp_dir.join("missing"))
        .unwrap()
        .is_empty());

    let loaded = kernel.load_from_directory(&tmp_dir).unwrap();
    assert_eq!(loaded, vec!["hello-cmd"]);
    assert!(!kernel.is_active("hello-cmd"));
    assert!(!kernel.has_sandbox("hello-cmd"));

    // Dispatching command lazily activates the plugin and executes handler!
    kernel
        .dispatch_command("hello.run", json!({ "source": "hotkey" }))
        .unwrap();
    assert!(kernel.is_active("hello-cmd"));

    let tz_data = host.storage_get("hello-cmd", "tz").unwrap().unwrap();
    assert_eq!(tz_data["winter"]["offset_minutes"], json!(120));
    assert_eq!(tz_data["winter"]["time_hms"], json!("14:00:00"));
    assert_eq!(tz_data["summer"]["offset_minutes"], json!(180));
    assert_eq!(tz_data["summer"]["time_hms"], json!("15:00:00"));
    assert_eq!(tz_data["arg"], json!({ "source": "hotkey" }));

    // Pump interval timers
    kernel.pump_timers(100);
    kernel.pump_timers(200);
    assert_eq!(host.storage_get("hello-cmd", "timer_ticks").unwrap(), Some(json!(2)));

    // UI message delivery
    kernel
        .dispatch_ui_message("hello-cmd", "pill", json!({ "clicked": true }))
        .unwrap();
    assert_eq!(
        host.storage_get("hello-cmd", "ui_msg").unwrap(),
        Some(json!({ "clicked": true }))
    );

    // Unload clears timers so pumping further doesn't increment
    kernel.unload_plugin("hello-cmd").unwrap();
    kernel.pump_timers(400);
    assert_eq!(host.storage_get("hello-cmd", "timer_ticks").unwrap(), Some(json!(2)));

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn test_reentrant_hooks_js_seek_veto_and_kernel_seams() {
    let host = Arc::new(RecordingHostApi::new());
    let kernel = PluginKernel::new(host.clone());

    let p = pkg(
        r#"{
          "id": "kernel-user",
          "name": "Kernel User",
          "version": "2.0.0",
          "apiVersion": "2.0",
          "permissions": [
            "data:read",
            "replay:control",
            "kernel:data-provider",
            "kernel:time-projector",
            "fs:ask",
            "storage:own"
          ],
          "activation": ["onStartup"],
          "main": "index.js"
        }"#,
        Some(
            r#"
            export default function apply(ctx) {
              const dispDp = ctx.kernel.registerDataProvider({ symbol: "EURUSD", digits: 5, segments: [] });
              const dispTp = ctx.kernel.registerTimeProjector({ modeId: "NY_CLOSE_EET" });

              // Self-subscribed filter & action called re-entrantly from inside apply(ctx)
              ctx.filter("export.collect", (p) => {
                p.sections.push({ pluginId: ctx.pluginId, title: "Summary", kind: "cards", data: {} });
                return p;
              }, { priority: 1 });
              const exported = ctx.applyFilter("export.collect", { sections: [] });
              ctx.storage.set("exported", exported);

              let pinged = false;
              ctx.on("ping.self", (v) => { pinged = v.ok; });
              ctx.emit("ping.self", { ok: true });
              ctx.storage.set("pinged", pinged);

              // Intercept beforeSeek and test seekUtc from JS
              ctx.intercept("beforeSeek", (info) => {
                if (info.target_utc_sec === 999) {
                  return { action: "cancel", reason: "blocked 999" };
                }
                return { action: "continue" };
              });
              let vetoMsg = "";
              try {
                ctx.replay.seekUtc(999, { pauseAfter: true });
              } catch (e) {
                vetoMsg = String(e);
              }
              ctx.replay.seekUtc(1705320500, { bulk: false });
              ctx.storage.set("vetoMsg", vetoMsg);

              // fs.readSlice & fs.listDir
              const ftok = ctx.fs.pickOpen([]);
              const slice = new TextDecoder().decode(ctx.fs.readSlice(ftok, 2, 4));
              ctx.storage.set("slice", slice);

              // Manual disposers work cleanly
              dispDp();
              dispTp();
            }
            "#,
        ),
        None,
    );

    kernel.register_packages(vec![p]).unwrap();
    kernel.trigger_activation(&ActivationTrigger::OnStartup).unwrap();

    assert_eq!(host.storage_get("kernel-user", "pinged").unwrap(), Some(json!(true)));
    assert_eq!(
        host.storage_get("kernel-user", "exported").unwrap().unwrap()["sections"].as_array().unwrap().len(),
        1
    );
    assert!(host
        .storage_get("kernel-user", "vetoMsg")
        .unwrap()
        .unwrap()
        .as_str()
        .unwrap()
        .contains("blocked 999"));
    assert_eq!(host.seeks.lock().unwrap().as_slice(), &[1705320500]);
    assert_eq!(host.storage_get("kernel-user", "slice").unwrap(), Some(json!("2345")));
}

#[test]
fn test_fs_stat_and_oom_null_classification() {
    let host = Arc::new(RecordingHostApi::new());
    let kernel = PluginKernel::new(host.clone());

    let fs_plug = pkg(
        r#"{
          "id": "fs-stat-user",
          "name": "FS Stat User",
          "version": "1.0.0",
          "apiVersion": "2.0",
          "permissions": ["fs:ask", "storage:own"],
          "activation": ["onStartup"],
          "main": "index.js"
        }"#,
        Some(
            r#"
            export default function apply(ctx) {
              const ftok = ctx.fs.pickOpen([]);
              const dtok = ctx.fs.pickFolder();
              ctx.fs.writeAtomicInDir(dtok, "sub/data.ctf", new TextEncoder().encode("1234567"));
              const fileStat = ctx.fs.stat(ftok);
              const dirStat = ctx.fs.stat(dtok);
              const relStat = ctx.fs.stat(`${dtok}::sub/data.ctf`);
              ctx.storage.set("stats", { fileStat, dirStat, relStat });
            }
            "#,
        ),
        None,
    );

    let no_perm = pkg(
        r#"{
          "id": "fs-stat-denied",
          "name": "FS Stat Denied",
          "version": "1.0.0",
          "apiVersion": "2.0",
          "permissions": [],
          "activation": ["onStartup"],
          "main": "index.js"
        }"#,
        Some(r#"export default function apply(ctx) { ctx.fs.stat("file-tok-1"); }"#),
        None,
    );

    // Small-object growth OOM (1MB limit) that can surface as QuickJS Null OOM
    let small_oom = pkg(
        r#"{
          "id": "small-oom",
          "name": "Small OOM",
          "version": "1.0.0",
          "apiVersion": "2.0",
          "permissions": [],
          "activation": ["onStartup"],
          "limits": { "maxMemoryMb": 1, "maxExecMs": 2000 },
          "main": "index.js"
        }"#,
        Some(
            r#"
            export default function apply() {
              const items = [];
              for (let i = 0; i < 200000; i++) {
                items.push({ i, s: "payload_" + i });
              }
              return items.length;
            }
            "#,
        ),
        None,
    );

    // Explicit `throw null` at low memory usage must remain JsException, not MemoryExceeded
    let explicit_null = pkg(
        r#"{
          "id": "throw-null",
          "name": "Throw Null",
          "version": "1.0.0",
          "apiVersion": "2.0",
          "permissions": [],
          "activation": ["onStartup"],
          "limits": { "maxMemoryMb": 8, "maxExecMs": 250 },
          "main": "index.js"
        }"#,
        Some(r#"export default function apply() { throw null; }"#),
        None,
    );

    kernel
        .register_packages(vec![fs_plug, no_perm, small_oom, explicit_null])
        .unwrap();

    kernel.activate_plugin("fs-stat-user").unwrap();
    let stats = host.storage_get("fs-stat-user", "stats").unwrap().unwrap();
    assert_eq!(stats["fileStat"], json!({ "name": "EURUSD_2024.ctf", "size": 16, "isDir": false }));
    assert_eq!(stats["dirStat"], json!({ "name": "session", "size": 0, "isDir": true }));
    assert_eq!(stats["relStat"], json!({ "name": "data.ctf", "size": 7, "isDir": false }));

    let denied_err = kernel.activate_plugin("fs-stat-denied").unwrap_err();
    assert!(matches!(
        denied_err,
        PluginError::PermissionDenied { ref plugin_id, .. } if plugin_id == "fs-stat-denied"
    ));

    let oom_err = kernel.activate_plugin("small-oom").unwrap_err();
    assert!(
        matches!(oom_err, PluginError::MemoryExceeded { ref plugin_id, max_memory_mb: 1 } if plugin_id == "small-oom"),
        "expected MemoryExceeded for small-object OOM, got {oom_err:?}"
    );

    let null_err = kernel.activate_plugin("throw-null").unwrap_err();
    assert!(
        matches!(null_err, PluginError::JsException { ref plugin_id, .. } if plugin_id == "throw-null"),
        "expected JsException for low-memory throw null, got {null_err:?}"
    );
}
