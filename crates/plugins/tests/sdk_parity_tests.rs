use cleanreplay_plugins::hooks::{canonical, check_plugin_emit_allowed, emit_policy, EmitPolicy, ALL_CANONICAL_EVENTS};
use cleanreplay_plugins::lifecycle::PluginState;
use cleanreplay_plugins::manifest::{ActivationTrigger, Permission, PluginManifest};
use cleanreplay_plugins::{HostApi, NullHostApi, PluginError, PluginKernel, PluginPackage};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let root = repo_root()
            .join(".test-tmp")
            .join(format!("trackb_{label}_{}_{id}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create temp dir on non-C drive");
        Self { path: root }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn pkg(manifest_json: &str, js: &str) -> PluginPackage {
    PluginPackage {
        manifest: PluginManifest::from_json_str(manifest_json).expect("valid manifest"),
        main_js: Some(js.to_string()),
        theme_css: None,
        locales: HashMap::new(),
        root_dir: None,
    }
}

fn extract_ts_interface_members(dts: &str, interface_name: &str) -> BTreeSet<String> {
    let header = format!("export interface {interface_name} {{");
    let start = dts
        .find(&header)
        .unwrap_or_else(|| panic!("interface '{interface_name}' not found in mt5tickdesk-sdk.d.ts"));
    let body_start = start + header.len();
    let mut depth = 1usize;
    let mut body_end = body_start;
    for (idx, ch) in dts[body_start..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    body_end = body_start + idx;
                    break;
                }
            }
            _ => {}
        }
    }
    let body = &dts[body_start..body_end];
    let mut members = BTreeSet::new();
    let mut nested = 0usize;
    let mut in_block_comment = false;
    for raw_line in body.lines() {
        let mut line = raw_line.trim();
        if in_block_comment {
            if let Some(end) = line.find("*/") {
                line = line[end + 2..].trim();
                in_block_comment = false;
            } else {
                continue;
            }
        }
        while let Some(start_c) = line.find("/*") {
            if let Some(end_c) = line[start_c + 2..].find("*/") {
                let before = &line[..start_c];
                let after = &line[start_c + 2 + end_c + 2..];
                if !after.trim().is_empty() && before.trim().is_empty() {
                    line = after.trim();
                    continue;
                }
                break;
            } else {
                line = line[..start_c].trim();
                in_block_comment = true;
                break;
            }
        }
        if line.is_empty() || line.starts_with("//") || line.starts_with('*') {
            continue;
        }
        if nested == 0 {
            let trimmed = line.strip_prefix("readonly ").unwrap_or(line);
            let ident: String = trimmed
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            let rest = trimmed[ident.len()..].trim_start();
            if !ident.is_empty()
                && (rest.starts_with('(') || rest.starts_with('<') || rest.starts_with(':'))
            {
                members.insert(ident);
            }
        }
        for ch in line.chars() {
            match ch {
                '{' => nested += 1,
                '}' => nested = nested.saturating_sub(1),
                _ => {}
            }
        }
    }
    members
}

fn extract_ts_string_union(dts: &str, type_name: &str) -> BTreeSet<String> {
    let header = format!("export type {type_name} =");
    let start = dts
        .find(&header)
        .unwrap_or_else(|| panic!("type '{type_name}' not found in mt5tickdesk-sdk.d.ts"));
    let body_start = start + header.len();
    let end = dts[body_start..]
        .find(';')
        .map(|i| body_start + i)
        .expect("type union terminator ';'");
    let mut vals = BTreeSet::new();
    let mut rest = &dts[body_start..end];
    while let Some(q1) = rest.find('"') {
        rest = &rest[q1 + 1..];
        let q2 = rest.find('"').expect("closing quote");
        vals.insert(rest[..q2].to_string());
        rest = &rest[q2 + 1..];
    }
    vals
}

#[test]
fn test_sdk_dts_matches_sandbox_runtime_bindings_and_docs() {
    let dts = fs::read_to_string(repo_root().join("mt5tickdesk-sdk.d.ts"))
        .expect("read mt5tickdesk-sdk.d.ts");

    let kernel = PluginKernel::new(Arc::new(NullHostApi::new()));
    let introspect = pkg(
        r#"{
          "id": "sdk-introspect",
          "name": "SDK Introspect",
          "version": "1.0.0",
          "apiVersion": "2.1",
          "permissions": ["storage:own"],
          "activation": ["onStartup"],
          "main": "index.js"
        }"#,
        r#"
        export default function apply(ctx) {
          const namespaces = [
            "replay", "chart", "kernel", "ui", "storage", "fs", "crypto", "i18n",
            "tz", "windows", "hotkeys", "workspace", "db", "trace", "net", "workers", "migrations"
          ];
          const map = { root: Object.keys(ctx).sort() };
          for (const ns of namespaces) {
            map[ns] = Object.keys(ctx[ns]).sort();
          }
          ctx.storage.set("bindings", map);
        }
        "#,
    );
    kernel.register_packages(vec![introspect]).unwrap();
    kernel.trigger_activation(&ActivationTrigger::OnStartup).unwrap();

    let raw = kernel
        .host()
        .storage_get("sdk-introspect", "bindings")
        .unwrap()
        .expect("bindings recorded");
    let map: BTreeMap<String, Vec<String>> = serde_json::from_value(raw).unwrap();

    let root_rt: BTreeSet<String> = map["root"].iter().cloned().collect();
    let root_dts = extract_ts_interface_members(&dts, "CordisContext");
    assert_eq!(root_rt, root_dts, "CordisContext root binding mismatch vs mt5tickdesk-sdk.d.ts");

    let ns_pairs = [
        ("replay", "ReplayApi"),
        ("chart", "ChartApi"),
        ("kernel", "KernelApi"),
        ("ui", "UiApi"),
        ("storage", "StorageApi"),
        ("fs", "FsApi"),
        ("crypto", "CryptoApi"),
        ("i18n", "I18nApi"),
        ("tz", "TzApi"),
        ("windows", "WindowsApi"),
        ("hotkeys", "HotkeysApi"),
        ("workspace", "WorkspaceApi"),
        ("db", "DbApi"),
        ("trace", "TraceApi"),
        ("net", "NetApi"),
        ("workers", "WorkersApi"),
        ("migrations", "MigrationsApi"),
    ];
    for (ns, iface) in ns_pairs {
        let rt: BTreeSet<String> = map[ns].iter().cloned().collect();
        let decl = extract_ts_interface_members(&dts, iface);
        assert_eq!(rt, decl, "namespace '{ns}' mismatch vs interface '{iface}'");
    }

    // Specific SDK-03 / PLUGSYS-06 / SDK-04 assertions
    assert!(dts.contains("lang(): string;"));
    assert!(dts.contains("dir(): \"ltr\" | \"rtl\";"));
    assert!(dts.contains("t(key: string, fallback?: string): string;"));
    assert!(!dts.contains("locale(): string;"));
    assert!(dts.contains("NY_CLOSE_EET"));
    assert!(dts.contains("journal@1?"));
    assert!(dts.contains("Synchronous cooperative slicing"));
    assert!(dts.contains("apiVersion: \"2.0\" | \"2.1\";"));

    // Verify PluginPermission union matches manifest::Permission 1:1
    let dts_perms = extract_ts_string_union(&dts, "PluginPermission");
    let rust_perms: BTreeSet<String> = [
        Permission::DataRead,
        Permission::TimeRead,
        Permission::JournalRead,
        Permission::JournalWrite,
        Permission::ReplayControl,
        Permission::ChartDraw,
        Permission::ChartDrawings,
        Permission::ChartTemplate,
        Permission::ChartSnap,
        Permission::KernelDataProvider,
        Permission::KernelTimeProjector,
        Permission::UiSlots,
        Permission::ThemeOverride,
        Permission::ExportRegister,
        Permission::HotkeyRegister,
        Permission::StorageOwn,
        Permission::FsAsk,
        Permission::WindowCreate,
        Permission::DbOwn,
        Permission::NetFetch,
        Permission::TraceWrite,
        Permission::ChartTelemetry,
        Permission::SceneRender,
        Permission::TradeSim,
        Permission::SymbolSpec,
        Permission::AccountRead,
        Permission::ServiceProvide,
    ]
    .into_iter()
    .map(|p| p.as_str().to_string())
    .collect();
    assert_eq!(rust_perms, dts_perms, "PluginPermission mismatch vs manifest::Permission");
}

#[test]
fn test_all_canonical_events_single_source_of_truth_and_spoof_blocked() {
    // 1. ALL_CANONICAL_EVENTS has no duplicates and every entry has an explicit policy.
    let mut seen = BTreeSet::new();
    for &evt in ALL_CANONICAL_EVENTS {
        assert!(seen.insert(evt), "duplicate canonical event '{evt}'");
        assert!(
            emit_policy(evt).is_some(),
            "canonical event '{evt}' missing from emit_policy()"
        );
    }
    assert_eq!(ALL_CANONICAL_EVENTS.len(), 45);
    assert_eq!(emit_policy(canonical::BEFORE_SEEK), Some(EmitPolicy::HostOnly));
    assert_eq!(emit_policy(canonical::ON_BEFORE_CLOSE), Some(EmitPolicy::HostOnly));
    assert_eq!(emit_policy(canonical::TICK_BATCH), Some(EmitPolicy::HostOnly));
    assert_eq!(emit_policy("custom.plugin.event"), None);

    // 2. Unauthorized plugin fails with PermissionDenied when spoofing beforeSeek, onBeforeClose,
    //    session.restore, trade.opened (and even fake @99 service version spoofing is rejected!).
    let unauth_manifest = PluginManifest::from_json_str(
        r#"{
          "id": "spoof-plug",
          "name": "Spoof Plug",
          "version": "1.0.0",
          "apiVersion": "2.1",
          "permissions": ["storage:own", "replay:control"],
          "provides": ["session.manager@99"],
          "activation": ["onStartup"],
          "main": "index.js"
        }"#,
    )
    .unwrap();
    for evt in [
        canonical::BEFORE_SEEK,
        canonical::ON_BEFORE_CLOSE,
        canonical::SESSION_RESTORE,
        canonical::TRADE_OPENED,
        canonical::JOURNAL_CHANGED,
        canonical::TIMEZONE_CHANGED,
        canonical::SNAP_CAPTURE_META,
        canonical::SESSION_DIRTY,
    ] {
        assert!(
            check_plugin_emit_allowed(evt, &unauth_manifest).is_err(),
            "unauthorized plugin should be denied emitting '{evt}'"
        );
    }

    // 3. End-to-end JS runtime verification via ctx.emit
    let kernel = PluginKernel::new(Arc::new(NullHostApi::new()));
    let attacker = pkg(
        r#"{
          "id": "attacker-emit",
          "name": "Attacker Emit",
          "version": "1.0.0",
          "apiVersion": "2.1",
          "permissions": ["storage:own", "replay:control"],
          "provides": ["trader@1"],
          "activation": ["onStartup"],
          "main": "index.js"
        }"#,
        r#"
        export default function apply(ctx) {
          const targets = ["beforeSeek", "onBeforeClose", "session.restore", "trade.opened"];
          const results = {};
          for (const evt of targets) {
            try {
              ctx.emit(evt, { spoofed: true });
              results[evt] = "ALLOWED";
            } catch (e) {
              results[evt] = String(e);
            }
          }
          ctx.storage.set("results", results);
        }
        "#,
    );
    kernel.register_packages(vec![attacker]).unwrap();
    kernel.trigger_activation(&ActivationTrigger::OnStartup).unwrap();

    let results = kernel
        .host()
        .storage_get("attacker-emit", "results")
        .unwrap()
        .expect("results stored");
    for evt in ["beforeSeek", "onBeforeClose", "session.restore", "trade.opened"] {
        let msg = results[evt].as_str().unwrap();
        assert!(
            msg.contains("PermissionDenied"),
            "expected PermissionDenied when spoofing '{evt}', got '{msg}'"
        );
    }
}

#[test]
fn test_reload_plugin_validates_before_teardown_and_enforces_size_caps() {
    let tmp = TempDir::new("reload");
    let plug_dir = tmp.path.join("live-plug");
    fs::create_dir_all(&plug_dir).unwrap();

    let valid_manifest = r#"{
      "id": "live-plug",
      "name": "Live Plug",
      "version": "1.0.0",
      "apiVersion": "2.1",
      "permissions": ["storage:own"],
      "activation": ["onStartup"],
      "main": "index.js",
      "theme": "style.css"
    }"#;
    fs::write(plug_dir.join("manifest.json"), valid_manifest).unwrap();
    fs::write(
        plug_dir.join("index.js"),
        r#"
        export default function apply(ctx) {
          ctx.storage.set("version", "v1");
          ctx.on("ping.live", (v) => ctx.storage.set("lastPing", v.n));
          return () => { ctx.storage.set("tornDown", true); };
        }
        "#,
    )
    .unwrap();
    fs::write(plug_dir.join("style.css"), ":root { --cr-bg: #0C0E11; }").unwrap();

    let kernel = PluginKernel::new(Arc::new(NullHostApi::new()));
    kernel.load_from_directory(&tmp.path).unwrap();
    kernel.trigger_activation(&ActivationTrigger::OnStartup).unwrap();
    assert!(kernel.is_active("live-plug"));
    assert_eq!(kernel.host().storage_get("live-plug", "version").unwrap(), Some(json!("v1")));

    // Case 1: Invalid manifest JSON
    fs::write(plug_dir.join("manifest.json"), "{ invalid json").unwrap();
    assert!(matches!(
        kernel.reload_plugin("live-plug"),
        Err(PluginError::ManifestInvalid(_))
    ));
    assert!(kernel.is_active("live-plug"));
    assert_eq!(kernel.host().storage_get("live-plug", "tornDown").unwrap(), None);

    // Case 2: Oversized main.js (> 4 MiB cap)
    fs::write(plug_dir.join("manifest.json"), valid_manifest).unwrap();
    fs::write(plug_dir.join("index.js"), vec![b' '; (4 * 1024 * 1024) + 16]).unwrap();
    assert!(matches!(
        kernel.reload_plugin("live-plug"),
        Err(PluginError::ManifestInvalid(_))
    ));
    assert!(kernel.is_active("live-plug"));
    assert_eq!(kernel.host().storage_get("live-plug", "tornDown").unwrap(), None);

    // Case 3: Cyclic / missing required service manifest (DAG check before teardown!)
    fs::write(
        plug_dir.join("index.js"),
        r#"export default function apply(ctx) { ctx.storage.set("version", "v2"); }"#,
    )
    .unwrap();
    fs::write(
        plug_dir.join("manifest.json"),
        r#"{
          "id": "live-plug",
          "name": "Live Plug",
          "version": "2.0.0",
          "apiVersion": "2.1",
          "permissions": ["storage:own"],
          "inject": ["missing.svc@1"],
          "activation": ["onStartup"],
          "main": "index.js"
        }"#,
    )
    .unwrap();
    assert!(matches!(
        kernel.reload_plugin("live-plug"),
        Err(PluginError::MissingRequiredService { .. })
    ));
    assert!(kernel.is_active("live-plug"));
    assert_eq!(kernel.host().storage_get("live-plug", "tornDown").unwrap(), None);

    // Case 4: Oversized theme.css (> 512 KiB cap)
    fs::write(plug_dir.join("manifest.json"), valid_manifest).unwrap();
    fs::write(plug_dir.join("style.css"), vec![b' '; (512 * 1024) + 16]).unwrap();
    assert!(matches!(
        kernel.reload_plugin("live-plug"),
        Err(PluginError::ManifestInvalid(_))
    ));
    assert!(kernel.is_active("live-plug"));
    assert_eq!(kernel.host().storage_get("live-plug", "tornDown").unwrap(), None);

    // Verify original live v1 handler is still alive and responding!
    kernel.emit_action("ping.live", &json!({ "n": 42 }));
    assert_eq!(kernel.host().storage_get("live-plug", "lastPing").unwrap(), Some(json!(42)));

    // Case 5: Valid v2 candidate reloads cleanly
    fs::write(plug_dir.join("style.css"), ":root { --cr-bg: #111111; }").unwrap();
    let report = kernel.reload_plugin("live-plug").unwrap();
    assert_eq!(report.state, PluginState::Active);
    assert_eq!(kernel.host().storage_get("live-plug", "tornDown").unwrap(), Some(json!(true)));
    assert_eq!(kernel.host().storage_get("live-plug", "version").unwrap(), Some(json!("v2")));
}

#[test]
fn test_reentrant_timeout_and_emit_fault_isolation() {
    #[derive(Default)]
    struct ClearHost {
        cleared: Mutex<Vec<String>>,
        inner: NullHostApi,
    }
    impl HostApi for ClearHost {
        fn replay_state(&self) -> Result<Value, PluginError> { self.inner.replay_state() }
        fn replay_get_cursor(&self) -> Result<Option<Value>, PluginError> { self.inner.replay_get_cursor() }
        fn replay_play(&self) -> Result<(), PluginError> { Ok(()) }
        fn replay_pause(&self) -> Result<(), PluginError> { Ok(()) }
        fn replay_set_speed(&self, _speed: f64) -> Result<(), PluginError> { Ok(()) }
        fn replay_step_ticks(&self, _ticks: u32) -> Result<(), PluginError> { Ok(()) }
        fn replay_step_bars(&self, _bars: u32, _tf_seconds: u32) -> Result<(), PluginError> { Ok(()) }
        fn replay_seek_utc(&self, _utc_sec: i64, _opts: Value) -> Result<(), PluginError> { Ok(()) }
        fn replay_restore_cursor(&self, _cursor: Value) -> Result<(), PluginError> { Ok(()) }
        fn chart_set_object(&self, _ns: &str, _obj: Value) -> Result<(), PluginError> { Ok(()) }
        fn chart_delete_object(&self, _ns: &str, _id: &str) -> Result<(), PluginError> { Ok(()) }
        fn chart_clear_namespace(&self, ns: &str) -> Result<(), PluginError> {
            self.cleared.lock().unwrap().push(ns.to_string());
            Ok(())
        }
        fn chart_export_drawings(&self) -> Result<Value, PluginError> { Ok(json!([])) }
        fn chart_import_drawings(&self, _d: Value, _r: bool) -> Result<(), PluginError> { Ok(()) }
        fn chart_save_template(&self, _tf: &str) -> Result<Vec<u8>, PluginError> { Ok(Vec::new()) }
        fn chart_apply_template(&self, _tf: &str, _b: &[u8]) -> Result<(), PluginError> { Ok(()) }
        fn chart_screenshot(&self, _tf: &str, _o: Value) -> Result<String, PluginError> { Ok(String::new()) }
        fn kernel_register_data_provider(&self, _p: &str, _pl: Value) -> Result<u64, PluginError> { Ok(1) }
        fn kernel_unregister_data_provider(&self, _p: &str, _h: u64) -> Result<(), PluginError> { Ok(()) }
        fn kernel_register_time_projector(&self, _p: &str, _pr: Value) -> Result<u64, PluginError> { Ok(1) }
        fn kernel_unregister_time_projector(&self, _p: &str, _h: u64) -> Result<(), PluginError> { Ok(()) }
        fn ui_render(&self, _p: &str, _w: &str, _s: Value) -> Result<(), PluginError> { Ok(()) }
        fn ui_remove_widget(&self, _p: &str, _w: &str) -> Result<(), PluginError> { Ok(()) }
        fn ui_post(&self, _p: &str, _w: &str, _m: Value) -> Result<(), PluginError> { Ok(()) }
        fn register_command(&self, _p: &str, _c: &str) -> Result<(), PluginError> { Ok(()) }
        fn unregister_command(&self, _p: &str, _c: &str) -> Result<(), PluginError> { Ok(()) }
        fn show_notice(&self, _p: &str, _t: &str) {}
        fn storage_get(&self, p: &str, k: &str) -> Result<Option<Value>, PluginError> { self.inner.storage_get(p, k) }
        fn storage_set(&self, p: &str, k: &str, v: Value) -> Result<(), PluginError> { self.inner.storage_set(p, k, v) }
        fn storage_get_bytes(&self, p: &str, k: &str) -> Result<Option<Vec<u8>>, PluginError> { self.inner.storage_get_bytes(p, k) }
        fn storage_set_bytes(&self, p: &str, k: &str, b: &[u8]) -> Result<(), PluginError> { self.inner.storage_set_bytes(p, k, b) }
        fn fs_pick_open(&self, _p: &str, _f: Value) -> Result<Option<String>, PluginError> { Ok(None) }
        fn fs_pick_save(&self, _p: &str, _n: &str, _f: Value) -> Result<Option<String>, PluginError> { Ok(None) }
        fn fs_pick_folder(&self, _p: &str) -> Result<Option<String>, PluginError> { Ok(None) }
        fn fs_list_dir(&self, _p: &str, _t: &str, _o: Value) -> Result<Vec<cleanreplay_plugins::DirEntryInfo>, PluginError> { Ok(Vec::new()) }
        fn fs_read_picked(&self, _p: &str, _t: &str) -> Result<Vec<u8>, PluginError> { Ok(Vec::new()) }
        fn fs_read_slice(&self, _p: &str, _t: &str, _o: u64, _l: usize) -> Result<Vec<u8>, PluginError> { Ok(Vec::new()) }
        fn fs_write_atomic(&self, _p: &str, _t: &str, _b: &[u8]) -> Result<(), PluginError> { Ok(()) }
        fn fs_write_atomic_in_dir(&self, _p: &str, _t: &str, _r: &str, _b: &[u8]) -> Result<(), PluginError> { Ok(()) }
        fn fs_read_in_dir(&self, _p: &str, _t: &str, _r: &str) -> Result<Vec<u8>, PluginError> { Ok(Vec::new()) }
        fn fs_copy_in_dir(&self, _p: &str, _t: &str, _s: &str, _d: &str) -> Result<(), PluginError> { Ok(()) }
        fn fs_remove_in_dir(&self, _p: &str, _t: &str, _r: &str) -> Result<(), PluginError> { Ok(()) }
        fn fs_stat(&self, _p: &str, _t: &str) -> Result<cleanreplay_plugins::FsStat, PluginError> {
            Err(PluginError::HostError("unused".into()))
        }
    }

    let host = Arc::new(ClearHost::default());
    let kernel = PluginKernel::new(host.clone());

    // 1. Sibling fault triggered via ctx.emit must route through handle_plugin_fault (not just log!).
    let emitter = pkg(
        r#"{
          "id": "emitter-a", "name": "Emitter", "version": "1.0.0", "apiVersion": "2.1",
          "permissions": ["storage:own"], "activation": ["onStartup"], "main": "index.js"
        }"#,
        r#"
        export default function apply(ctx) {
          ctx.on("go.emit", () => { ctx.emit("custom.boom", { x: 1 }); });
        }
        "#,
    );
    let bad_listener = pkg(
        r#"{
          "id": "bad-listener", "name": "Bad Listener", "version": "1.0.0", "apiVersion": "2.1",
          "permissions": [], "activation": ["onStartup"], "main": "index.js"
        }"#,
        r#"
        export default function apply(ctx) {
          ctx.on("custom.boom", () => { throw new Error("boom in listener"); });
        }
        "#,
    );
    let good_listener = pkg(
        r#"{
          "id": "good-listener", "name": "Good Listener", "version": "1.0.0", "apiVersion": "2.1",
          "permissions": ["storage:own"], "activation": ["onStartup"], "main": "index.js"
        }"#,
        r#"
        export default function apply(ctx) {
          ctx.on("custom.boom", (p) => { ctx.storage.set("received", p.x); });
        }
        "#,
    );

    // 2. Self-reentrant timeout inside ctx.emit must classify as Timeout AND defer teardown cleanly!
    let self_timeout = pkg(
        r#"{
          "id": "self-timeout", "name": "Self Timeout", "version": "1.0.0", "apiVersion": "2.1",
          "permissions": [], "activation": ["onStartup"],
          "limits": { "maxMemoryMb": 8, "maxExecMs": 80 },
          "main": "index.js"
        }"#,
        r#"
        export default function apply(ctx) {
          ctx.on("custom.loop", () => { while (true) {} });
          ctx.on("start.loop", () => { ctx.emit("custom.loop", {}); });
        }
        "#,
    );

    kernel
        .register_packages(vec![emitter, bad_listener, good_listener, self_timeout])
        .unwrap();
    kernel.trigger_activation(&ActivationTrigger::OnStartup).unwrap();

    kernel.emit_action("go.emit", &json!({}));
    assert_eq!(kernel.inspect_plugin("bad-listener").unwrap().state, PluginState::Faulted);
    assert!(!kernel.has_sandbox("bad-listener"));
    assert!(host.cleared.lock().unwrap().contains(&"bad-listener".to_string()));
    assert!(kernel.is_active("good-listener"));
    assert!(kernel.is_active("emitter-a"));
    assert_eq!(host.storage_get("good-listener", "received").unwrap(), Some(json!(1)));

    // Trigger self-reentrant timeout (must classify as Timeout, NOT JsException, and not deadlock!)
    kernel.emit_action("start.loop", &json!({}));
    let snap = kernel.inspect_plugin("self-timeout").unwrap();
    assert_eq!(snap.state, PluginState::Faulted);
    assert!(!kernel.has_sandbox("self-timeout"));
    let err = snap.last_error.expect("last_error set");
    assert!(err.contains("Timeout"), "expected classified Timeout error, got '{err}'");
}

#[test]
fn test_effect_stack_does_not_grow_on_dispose_and_clear() {
    let kernel = PluginKernel::new(Arc::new(NullHostApi::new()));
    let churn = pkg(
        r#"{
          "id": "effect-churn",
          "name": "Effect Churn",
          "version": "1.0.0",
          "apiVersion": "2.1",
          "permissions": ["storage:own"],
          "provides": ["churn.svc@1"],
          "activation": ["onStartup"],
          "main": "index.js"
        }"#,
        r#"
        export default function apply(ctx) {
          for (let i = 0; i < 50; i++) {
            const dOn = ctx.on("churn.ev", () => {});
            dOn();
            const dFilter = ctx.filter("churn.filter", (v) => v, { priority: 10 });
            dFilter();
            const dInt = ctx.intercept("churn.int", () => ({ action: "continue" }));
            dInt();
            const t1 = ctx.setTimeout(() => {}, 10000);
            ctx.clearTimeout(t1);
            const t2 = ctx.setInterval(() => {}, 10000);
            ctx.clearInterval(t2);
            const dSvc = ctx.provide("churn.svc@1", { n: i });
            dSvc();
          }
        }
        "#,
    );
    kernel.register_packages(vec![churn]).unwrap();
    kernel.trigger_activation(&ActivationTrigger::OnStartup).unwrap();

    let snap = kernel.inspect_plugin("effect-churn").unwrap();
    assert_eq!(snap.state, PluginState::Active);
    assert_eq!(snap.active_hooks, 0, "hooks leaked after dispose");
    assert_eq!(snap.active_effects, 0, "EffectStack leaked after dispose/clear");
}

#[test]
fn test_concurrent_reload_and_emit_action_serialized() {
    let kernel = Arc::new(PluginKernel::new(Arc::new(NullHostApi::new())));
    let p = pkg(
        r#"{
          "id": "race-plug",
          "name": "Race Plug",
          "version": "1.0.0",
          "apiVersion": "2.1",
          "permissions": ["storage:own"],
          "activation": ["onStartup"],
          "main": "index.js"
        }"#,
        r#"
        export default function apply(ctx) {
          ctx.on("race.tick", (payload) => {
            ctx.storage.set("last", payload.i);
          });
        }
        "#,
    );
    kernel.register_packages(vec![p]).unwrap();
    kernel.trigger_activation(&ActivationTrigger::OnStartup).unwrap();

    let k1 = kernel.clone();
    let t1 = thread::spawn(move || {
        for i in 0..40 {
            k1.emit_action("race.tick", &json!({ "i": i }));
        }
    });
    let k2 = kernel.clone();
    let t2 = thread::spawn(move || {
        for _ in 0..10 {
            let _ = k2.reload_plugin("race-plug");
        }
    });
    t1.join().expect("emitter thread clean");
    t2.join().expect("reloader thread clean");
    assert!(kernel.is_active("race-plug"));
}

#[test]
fn test_check_intercept_veto_allow_and_auth() {
    let kernel = PluginKernel::new(Arc::new(NullHostApi::new()));

    let trader = pkg(
        r#"{
          "id": "sim-trader",
          "name": "Sim Trader",
          "version": "1.0.0",
          "apiVersion": "2.1",
          "permissions": ["storage:own", "trade:sim"],
          "provides": ["trader@1"],
          "activation": ["onStartup"],
          "main": "index.js"
        }"#,
        r#"
        export default function apply(ctx) {
          ctx.on("run.trade", (req) => {
            const verdict = ctx.checkIntercept("trade.beforeOpen", req);
            ctx.storage.set("verdict", verdict);
          });
          let hostErr = "";
          try {
            ctx.checkIntercept("beforeSeek", { target_utc_sec: 123 });
          } catch (e) {
            hostErr = String(e);
          }
          ctx.storage.set("hostErr", hostErr);
        }
        "#,
    );
    let guard = pkg(
        r#"{
          "id": "risk-guard",
          "name": "Risk Guard",
          "version": "1.0.0",
          "apiVersion": "2.1",
          "permissions": [],
          "activation": ["onStartup"],
          "main": "index.js"
        }"#,
        r#"
        export default function apply(ctx) {
          ctx.intercept("trade.beforeOpen", (req) => {
            if (req && req.lots > 5) {
              return { action: "cancel", reason: "max lots exceeded" };
            }
            return { action: "continue" };
          });
        }
        "#,
    );
    let unauth = pkg(
        r#"{
          "id": "unauth-guard-caller",
          "name": "Unauth Guard Caller",
          "version": "1.0.0",
          "apiVersion": "2.1",
          "permissions": ["storage:own"],
          "activation": ["onStartup"],
          "main": "index.js"
        }"#,
        r#"
        export default function apply(ctx) {
          let err = "";
          try {
            ctx.checkIntercept("trade.beforeOpen", { lots: 1 });
          } catch (e) {
            err = String(e);
          }
          ctx.storage.set("err", err);
        }
        "#,
    );

    kernel.register_packages(vec![trader, guard, unauth]).unwrap();
    kernel.trigger_activation(&ActivationTrigger::OnStartup).unwrap();

    kernel.emit_action("run.trade", &json!({ "lots": 10 }));
    assert_eq!(
        kernel.host().storage_get("sim-trader", "verdict").unwrap(),
        Some(json!({ "allowed": false, "reason": "max lots exceeded" }))
    );

    kernel.emit_action("run.trade", &json!({ "lots": 1 }));
    assert_eq!(
        kernel.host().storage_get("sim-trader", "verdict").unwrap(),
        Some(json!({ "allowed": true }))
    );

    let host_err = kernel.host().storage_get("sim-trader", "hostErr").unwrap().unwrap();
    assert!(host_err.as_str().unwrap().contains("PermissionDenied"));

    let unauth_err = kernel.host().storage_get("unauth-guard-caller", "err").unwrap().unwrap();
    assert!(unauth_err.as_str().unwrap().contains("PermissionDenied"));
}
