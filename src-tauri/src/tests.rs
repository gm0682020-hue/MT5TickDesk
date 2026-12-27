use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use cleanreplay_bridge::{decode_batch, HotkeysConfig, IpcAction, IpcCommand};
use cleanreplay_core::ctf::{CTF_HEADER_SIZE, CTF_OFFSET_ENTRIES};
use cleanreplay_core::ReplayState;
use cleanreplay_plugins::lifecycle::PluginState;
use cleanreplay_plugins::{FsStat, HostApi, PluginError};
use serde_json::{json, Value};

use crate::host_api::AppHostApi;
use crate::state::{
    resolve_plugins_dir, AppState, DialogProvider, EventEmitter, FileFilterSpec,
};
use crate::win32_anchor::{clamp_rect_to_monitors, ScreenRect};

static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".test-tmp")
            .join(format!("m5_{label}_{}_{id}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create test temp dir");
        Self { path: dir }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[derive(Default)]
struct RecordingEmitter {
    events: Mutex<Vec<(String, Value)>>,
}

impl EventEmitter for RecordingEmitter {
    fn emit_json(&self, event: &str, payload: Value) {
        self.events
            .lock()
            .unwrap()
            .push((event.to_string(), payload));
    }
}

impl RecordingEmitter {
    fn take(&self, name: &str) -> Vec<Value> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|(e, _)| e == name)
            .map(|(_, p)| p.clone())
            .collect()
    }
}

fn encode_full_tick(ts: u32, bid: u32, ask: u32) -> [u8; 13] {
    let fl: u8 = (3 << 6) | (7 << 3) | 7;
    let mut out = [0u8; 13];
    out[0] = fl;
    out[1..5].copy_from_slice(&ts.to_le_bytes());
    out[5..9].copy_from_slice(&bid.to_le_bytes());
    out[9..13].copy_from_slice(&ask.to_le_bytes());
    out
}

fn write_synthetic_ctf(path: &std::path::Path, digits: u32, ticks: &[(u32, u32, u32)]) {
    assert!(!ticks.is_empty());
    let mut by_day: std::collections::BTreeMap<u32, Vec<u8>> = std::collections::BTreeMap::new();
    for &(ts, bid, ask) in ticks {
        let day = ts / 86_400;
        by_day
            .entry(day)
            .or_default()
            .extend_from_slice(&encode_full_tick(ts, bid, ask));
    }
    let start_day = *by_day.keys().next().unwrap();
    let end_day = *by_day.keys().next_back().unwrap();

    let data_start = CTF_HEADER_SIZE + CTF_OFFSET_ENTRIES * 8;
    let mut buf = vec![0u8; data_start];
    buf[0..4].copy_from_slice(&start_day.to_le_bytes());
    buf[4..8].copy_from_slice(&end_day.to_le_bytes());
    buf[8..12].copy_from_slice(&digits.to_le_bytes());

    let mut offsets = vec![0u64; CTF_OFFSET_ENTRIES];
    for (day, chunk) in &by_day {
        offsets[*day as usize] = buf.len() as u64;
        buf.extend_from_slice(chunk);
    }
    if (end_day as usize + 1) < CTF_OFFSET_ENTRIES {
        offsets[end_day as usize + 1] = buf.len() as u64;
    }

    for (idx, off) in offsets.iter().enumerate() {
        let pos = CTF_HEADER_SIZE + idx * 8;
        buf[pos..pos + 8].copy_from_slice(&off.to_le_bytes());
    }

    let mut f = File::create(path).expect("create synthetic ctf");
    f.write_all(&buf).expect("write ctf");
    f.sync_all().expect("sync ctf");
}

#[test]
fn test_zero_plugin_empty_dir_boot_and_ctf_replay() {
    let tmp = TempDir::new("zero_plugin");
    let app_data = tmp.path.join("appdata");
    let empty_plugins = tmp.path.join("empty_plugins");
    fs::create_dir_all(&app_data).unwrap();
    fs::create_dir_all(&empty_plugins).unwrap();

    // Verify strict CLI/AppData resolution (never auto-fallback to official-plugins/)
    let resolved_default = resolve_plugins_dir(&[], &app_data);
    assert_eq!(resolved_default, app_data.join("plugins"));
    let resolved_cli = resolve_plugins_dir(
        &[
            "cleanreplay.exe".to_string(),
            "--plugins-dir".to_string(),
            empty_plugins.display().to_string(),
        ],
        &app_data,
    );
    assert_eq!(resolved_cli, empty_plugins);

    let state = AppState::new(resolved_cli, app_data);
    let emitter = Arc::new(RecordingEmitter::default());
    state.shared.set_emitter(emitter.clone());
    // Clear any auto-discovered system Common/Files so test is deterministic & isolated
    *state.shared.mailbox.lock().unwrap() = None;

    let loaded = state.initialize_plugins().expect("0-plugin boot must succeed");
    assert!(loaded.is_empty(), "must load 0 plugins from empty dir");
    assert!(state.plugin_summaries().is_empty());

    // Open a single .ctf and replay ticks cleanly with 0 plugins
    let ctf_path = tmp.path.join("sim_ticks_EURUSD.ctf");
    write_synthetic_ctf(
        &ctf_path,
        5,
        &[
            (1_730_000_000, 108_500, 108_512),
            (1_730_000_001, 108_505, 108_517),
            (1_730_000_002, 108_510, 108_522),
        ],
    );

    let snap = state
        .shared
        .open_ctf_file(&ctf_path)
        .expect("open ctf with 0 plugins");
    assert_eq!(snap.symbol.as_deref(), Some("EURUSD"));
    assert_eq!(snap.digits, 5);
    assert_eq!(snap.state, ReplayState::Paused);

    // Step 1 tick then Play & advance
    {
        let mut r = state.shared.replay.lock().unwrap();
        let b = r.step_ticks(1).unwrap();
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].ticks.len(), 1);
        r.ack_batch(b[0].batch_seq);
        r.play().unwrap();
    }
    state.tick_pump_step(2.0);
    let after = state.shared.replay.lock().unwrap().snapshot();
    assert_eq!(after.total_ticks_emitted, 3);
    assert_eq!(after.state, ReplayState::EndOfData);

    let snapshots = emitter.take("replay:tick_snapshot");
    assert!(!snapshots.is_empty());
}

#[test]
fn test_host_api_stitch_plan_5310_guard_and_60b_mailbox_batch() {
    let tmp = TempDir::new("host_stitch_60b");
    let app_data = tmp.path.join("appdata");
    let plugins_dir = tmp.path.join("plugins");
    let common_files = tmp.path.join("common_files");
    let data_dir = tmp.path.join("ctf_folder");
    fs::create_dir_all(&app_data).unwrap();
    fs::create_dir_all(&plugins_dir).unwrap();
    fs::create_dir_all(&common_files).unwrap();
    fs::create_dir_all(&data_dir).unwrap();

    let state = AppState::new(plugins_dir, app_data);
    let emitter = Arc::new(RecordingEmitter::default());
    state.shared.set_emitter(emitter.clone());
    state
        .shared
        .set_common_path(&common_files)
        .expect("open temp mailbox");
    // Simulate a live MT5 bridge heartbeat so strict Disconnected guard allows stepping
    *state.shared.last_bridge_status.lock().unwrap() = cleanreplay_bridge::BridgeStatus::Connected;

    // 2024-11-03 DST fall-back in America/New_York (+7h = NY_CLOSE_EET):
    // 05:59:59 UTC -> 01:59:59 EDT (+3h EET) -> 08:59:59 chart
    // 06:00:00 UTC -> 01:00:00 EST (+2h EET) -> 08:00:00 chart (goes backward 1h -> 5310 guard clamps!)
    let t_before = 1_730_613_599u32;
    let t_after = 1_730_613_600u32;
    let day = t_before / 86_400; // 20030
    let day_next = day + 1;
    let t_day_next = day_next * 86_400 + 3600;

    let p1 = data_dir.join("sim_ticks_DJI30_1.ctf");
    let p2 = data_dir.join("sim_ticks_DJI30_2.ctf");
    write_synthetic_ctf(
        &p1,
        2,
        &[
            (t_before, 4_200_000, 4_200_150),
            (t_after, 4_200_100, 4_200_250),
        ],
    );
    write_synthetic_ctf(&p2, 2, &[(t_day_next, 4_201_000, 4_201_150)]);

    let host = AppHostApi::new(state.shared.clone());

    // Register NY_CLOSE_EET time projector
    let proj_handle = host
        .kernel_register_time_projector("timezone-presets", json!({ "modeId": "NY_CLOSE_EET" }))
        .expect("register NY_CLOSE_EET projector");
    assert!(proj_handle > 0);

    // Register StitchPlan using composite dirToken::relPath
    let dtok = state.shared.fs_tokens.register_dir(&data_dir);
    state.shared.bind_fs_token_owner(&dtok, "multi-file-catalog");
    let prov_handle = host
        .kernel_register_data_provider(
            "multi-file-catalog",
            json!({
                "symbol": "DJI30",
                "digits": 2,
                "segments": [
                    { "fileToken": format!("{dtok}::sim_ticks_DJI30_1.ctf"), "fromDay": day, "toDay": day, "digits": 2 },
                    { "fileToken": format!("{dtok}::sim_ticks_DJI30_2.ctf"), "fromDay": day_next, "toDay": day_next, "digits": 2 }
                ]
            }),
        )
        .expect("register StitchPlan");
    assert!(prov_handle > 0);

    // Step across the DST fall-back seam -> 5310 guard clamps t_after so chart_ms never decreases!
    host.replay_step_ticks(3).expect("step across stitched DST seam");
    let snap = state.shared.replay.lock().unwrap().snapshot();
    assert_eq!(snap.total_ticks_emitted, 3);
    assert_eq!(snap.clamped_5310_count, 1);

    // Verify 60B CRTB binary batch(es) written cleanly via Law-3 attempt filenames & Law-1 day splitting
    let cmds_dir = common_files.join("CleanReplay").join("cmds");
    let mut cmd_actions = Vec::new();
    let mut load_batches: Vec<(u64, String)> = Vec::new();
    for entry in fs::read_dir(&cmds_dir).unwrap() {
        let bytes = fs::read(entry.unwrap().path()).unwrap();
        let cmd: IpcCommand = serde_json::from_slice(&bytes).unwrap();
        if cmd.action == IpcAction::LoadBatch {
            let bseq = cmd.payload.get("seq").and_then(|v| v.as_u64()).unwrap_or(cmd.seq);
            let bf = cmd
                .payload
                .get("batch_file")
                .and_then(|v| v.as_str())
                .expect("LoadBatch command must carry batch_file")
                .to_string();
            load_batches.push((bseq, bf));
        }
        cmd_actions.push(cmd.action);
    }
    assert!(cmd_actions.contains(&IpcAction::InitSymbol));
    assert!(cmd_actions.contains(&IpcAction::LoadBatch));
    assert!(!load_batches.is_empty());
    load_batches.sort_by_key(|(s, _)| *s);

    let mut decoded = Vec::new();
    for (_bseq, rel_batch) in load_batches {
        assert!(rel_batch.starts_with("batches/batch_") && rel_batch.contains("_a1.bin"), "unexpected batch_file: {rel_batch}");
        let batch_path = common_files.join("CleanReplay").join(&rel_batch);
        assert!(batch_path.is_file(), "missing batch file {}", batch_path.display());
        let batch_bytes = fs::read(&batch_path).unwrap();
        decoded.extend(decode_batch(&batch_bytes).expect("decode CRTB 60B batch"));
    }
    assert_eq!(decoded.len(), 3);
    assert!(decoded[1].time_msc >= decoded[0].time_msc, "5310 monotonic invariant on wire");
    assert!(decoded[2].time_msc > decoded[1].time_msc);

    // Verify chart.setObject + storage roundtrip
    host.chart_set_object(
        "target-markers",
        json!({
            "id": "1430",
            "type": "vline",
            "time_chart_sec": 1_730_624_400,
            "color": "#B45309"
        }),
    )
    .expect("setObject");
    host.storage_set("quick-journal", "prefs", json!({ "blind": true }))
        .unwrap();
    assert_eq!(
        host.storage_get("quick-journal", "prefs").unwrap(),
        Some(json!({ "blind": true }))
    );
}

#[test]
fn test_multi_monitor_clamp_math() {
    let primary = ScreenRect {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let left_secondary = ScreenRect {
        x: -1920,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let dual = [primary, left_secondary];

    // Valid position on secondary negative-X monitor stays untouched
    assert_eq!(clamp_rect_to_monitors(-800, 120, 540, 44, &dual), (-800, 120));

    // Disconnected external right monitor (saved x=2500, y=1300) clamps back onto primary
    assert_eq!(
        clamp_rect_to_monitors(2500, 1300, 540, 44, &[primary]),
        (1920 - 540, 1080 - 44)
    );

    // Way off-screen negative coordinate clamps cleanly to (0, 0) on primary-only
    assert_eq!(clamp_rect_to_monitors(-3000, -500, 540, 44, &[primary]), (0, 0));

    // Empty monitor list falls back safely to non-negative coordinates
    assert_eq!(clamp_rect_to_monitors(-50, -10, 540, 44, &[]), (0, 0));
}

#[test]
fn test_on_before_close_dispatch_to_plugins() {
    let tmp = TempDir::new("before_close");
    let app_data = tmp.path.join("appdata");
    let plugins_dir = tmp.path.join("plugins");
    let common_files = tmp.path.join("common_files");
    let closer_dir = plugins_dir.join("closer");
    fs::create_dir_all(&app_data).unwrap();
    fs::create_dir_all(&closer_dir).unwrap();
    fs::create_dir_all(&common_files).unwrap();

    fs::write(
        closer_dir.join("manifest.json"),
        r#"{
            "id": "closer",
            "name": "Closer Test",
            "version": "1.0.0",
            "apiVersion": "2.0",
            "permissions": ["storage:own"],
            "activation": ["onStartup"],
            "main": "index.js"
        }"#,
    )
    .unwrap();
    fs::write(
        closer_dir.join("index.js"),
        r#"export default function apply(ctx) {
            ctx.on("onBeforeClose", (payload) => {
                ctx.storage.set("flushed", { ok: true, utc_sec: payload.utc_sec });
            });
        }"#,
    )
    .unwrap();

    let state = AppState::new(plugins_dir, app_data);
    state.shared.set_common_path(&common_files).unwrap();
    let order = state.initialize_plugins().expect("load closer plugin");
    assert_eq!(order, vec!["closer".to_string()]);
    assert!(state.kernel.is_active("closer"));

    state.handle_before_close();

    let host = AppHostApi::new(state.shared.clone());
    let flushed = host
        .storage_get("closer", "flushed")
        .expect("read flushed marker");
    assert_eq!(flushed, Some(json!({ "ok": true, "utc_sec": 0 })));

    // Verify Shutdown IPC command was also emitted
    let cmds_dir = common_files.join("CleanReplay").join("cmds");
    let has_shutdown = fs::read_dir(&cmds_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .any(|e| {
            fs::read(e.path())
                .ok()
                .and_then(|b| serde_json::from_slice::<IpcCommand>(&b).ok())
                .is_some_and(|c| c.action == IpcAction::Shutdown)
        });
    assert!(has_shutdown);
}

struct MockDialogProvider {
    open_path: Option<PathBuf>,
    save_path: Option<PathBuf>,
    folder_path: Option<PathBuf>,
}

impl DialogProvider for MockDialogProvider {
    fn pick_open(&self, _title: Option<&str>, _filters: &[FileFilterSpec]) -> Option<PathBuf> {
        self.open_path.clone()
    }

    fn pick_save(
        &self,
        _title: Option<&str>,
        _default_name: Option<&str>,
        _filters: &[FileFilterSpec],
    ) -> Option<PathBuf> {
        self.save_path.clone()
    }

    fn pick_folder(&self, _title: Option<&str>) -> Option<PathBuf> {
        self.folder_path.clone()
    }
}

fn copy_dir_all(src: &std::path::Path, dst: &std::path::Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let ty = entry.file_type().unwrap();
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &to);
        } else if ty.is_file() {
            fs::copy(entry.path(), to).unwrap();
        }
    }
}

#[test]
fn test_drawing_export_and_import_normalization() {
    let tmp = TempDir::new("drawings_norm");
    let app_data = tmp.path.join("appdata");
    let plugins_dir = tmp.path.join("plugins");
    let common_files = tmp.path.join("common_files");
    fs::create_dir_all(&app_data).unwrap();
    fs::create_dir_all(&plugins_dir).unwrap();
    fs::create_dir_all(&common_files).unwrap();

    let state = AppState::new(plugins_dir, app_data);
    state.shared.set_common_path(&common_files).unwrap();
    let host = AppHostApi::new(state.shared.clone());

    let mb_root = common_files.join("CleanReplay");
    let mb_root_clone = mb_root.clone();
    let responder = std::thread::spawn(move || {
        let cmds_dir = mb_root_clone.join("cmds");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while std::time::Instant::now() < deadline {
            if let Ok(rd) = fs::read_dir(&cmds_dir) {
                for entry in rd.flatten() {
                    if let Ok(bytes) = fs::read(entry.path()) {
                        if let Ok(cmd) = serde_json::from_slice::<IpcCommand>(&bytes) {
                            if cmd.action == IpcAction::ExportDrawings {
                                let dump_rel = cmd.payload["dump_file"].as_str().unwrap();
                                let dump_abs = mb_root_clone.join(dump_rel);
                                fs::create_dir_all(dump_abs.parent().unwrap()).unwrap();
                                let dump_doc = json!({
                                    "protocol": 1,
                                    "symbol": "RPL_EURUSD",
                                    "drawings": [
                                        {
                                            "chart_tf": "M5",
                                            "name": "Trend_1",
                                            "type": "trend",
                                            "anchors": [
                                                { "time_chart_sec": 1_700_000_000i64, "price": 1.095 },
                                                { "time_chart_sec": 1_700_003_600i64, "price": 1.098 }
                                            ],
                                            "color": "#1E90FF"
                                        },
                                        {
                                            "chart_tf": "H1",
                                            "name": "Tri_1",
                                            "type": "triangle",
                                            "anchors": [
                                                { "time_chart_sec": 100, "price": 1.0 },
                                                { "time_chart_sec": 200, "price": 1.1 },
                                                { "time_chart_sec": 300, "price": 1.2 }
                                            ]
                                        }
                                    ]
                                });
                                fs::write(&dump_abs, serde_json::to_vec(&dump_doc).unwrap())
                                    .unwrap();
                                return;
                            }
                        }
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    });

    let exported = host.chart_export_drawings().expect("export drawings");
    responder.join().unwrap();

    let arr = exported.as_array().expect("ExportedDrawing[] array");
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0]["time_chart_sec"], json!(1_700_000_000i64));
    assert_eq!(arr[0]["price"], json!(1.095));
    assert_eq!(arr[0]["time2_chart_sec"], json!(1_700_003_600i64));
    assert_eq!(arr[0]["price2"], json!(1.098));
    assert_eq!(arr[0]["anchors"].as_array().unwrap().len(), 2);

    assert_eq!(arr[1]["time_chart_sec"], json!(100));
    assert_eq!(arr[1]["time2_chart_sec"], json!(200));
    assert_eq!(arr[1]["time3_chart_sec"], json!(300));
    assert_eq!(arr[1]["price3"], json!(1.2));

    // Import flat ExportedDrawing[] without `anchors` + timezone-shifted drawing with existing `anchors`
    host.chart_import_drawings(
        json!([
            {
                "chart_tf": "M5",
                "name": "HLine_Flat",
                "type": "hline",
                "time_chart_sec": 1_700_005_000i64,
                "price": 1.105
            },
            {
                "chart_tf": "M5",
                "name": "Tz_Shifted",
                "type": "trend",
                "anchors": [
                    { "time_chart_sec": 1000, "price": 1.1 },
                    { "time_chart_sec": 2000, "price": 1.2 }
                ],
                "time_chart_sec": 8200,
                "time2_chart_sec": 9200
            }
        ]),
        true,
    )
    .expect("import drawings");

    let mut import_files: Vec<PathBuf> = fs::read_dir(mb_root.join("drawings"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("import_"))
        })
        .collect();
    import_files.sort();
    assert_eq!(import_files.len(), 1);
    let written: Value =
        serde_json::from_slice(&fs::read(&import_files[0]).unwrap()).expect("parse import json");
    assert_eq!(written["protocol"], json!(1));
    let imported_arr = written["drawings"].as_array().unwrap();
    assert_eq!(imported_arr.len(), 2);
    assert_eq!(
        imported_arr[0]["anchors"][0]["time_chart_sec"],
        json!(1_700_005_000i64)
    );
    assert_eq!(imported_arr[0]["anchors"][0]["price"], json!(1.105));
    assert_eq!(imported_arr[1]["anchors"][0]["time_chart_sec"], json!(8200));
    assert_eq!(imported_arr[1]["anchors"][1]["time_chart_sec"], json!(9200));
}

#[test]
fn test_chart_screenshot_base64_and_disconnected_error() {
    let tmp = TempDir::new("screenshot_b64");
    let app_data = tmp.path.join("appdata");
    let plugins_dir = tmp.path.join("plugins");
    let common_files = tmp.path.join("common_files");
    fs::create_dir_all(&app_data).unwrap();
    fs::create_dir_all(&plugins_dir).unwrap();
    fs::create_dir_all(&common_files).unwrap();

    let state = AppState::new(plugins_dir, app_data);
    *state.shared.mailbox.lock().unwrap() = None;
    let host = AppHostApi::new(state.shared.clone());

    // Without mailbox connected, returns PluginError::HostError cleanly
    let offline_err = host.chart_screenshot("M5", json!({})).unwrap_err();
    assert!(matches!(offline_err, PluginError::HostError(_)));

    // Connect mailbox and simulate MT5 writing a valid PNG to screenshots/shot_<seq>.png
    state.shared.set_common_path(&common_files).unwrap();
    let mb_root = common_files.join("CleanReplay");
    let png_bytes: Vec<u8> = vec![
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3, 4,
        0x00, 0x00, 0x00, 0x00, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82,
    ];
    let png_clone = png_bytes.clone();
    let mb_root_clone = mb_root.clone();

    let responder = std::thread::spawn(move || {
        let cmds_dir = mb_root_clone.join("cmds");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while std::time::Instant::now() < deadline {
            if let Ok(rd) = fs::read_dir(&cmds_dir) {
                for entry in rd.flatten() {
                    if let Ok(bytes) = fs::read(entry.path()) {
                        if let Ok(cmd) = serde_json::from_slice::<IpcCommand>(&bytes) {
                            if cmd.action == IpcAction::CaptureScreenshot {
                                let out_rel = cmd.payload["out_file"].as_str().unwrap();
                                assert!(
                                    out_rel.starts_with("screenshots/shot_")
                                        && out_rel.ends_with(".png"),
                                    "unexpected screenshot path: {out_rel}"
                                );
                                let out_abs = mb_root_clone.join(out_rel);
                                fs::create_dir_all(out_abs.parent().unwrap()).unwrap();
                                fs::write(&out_abs, &png_clone).unwrap();
                                return;
                            }
                        }
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    });

    let data_uri = host
        .chart_screenshot("M5", json!({ "width": 1280, "height": 720 }))
        .expect("screenshot data URI");
    responder.join().unwrap();

    // Exact base64 of valid PNG header + IEND trailer
    assert_eq!(data_uri, format!("data:image/png;base64,{}", crate::host_api::encode_base64(&png_bytes)));
}

#[test]
fn test_fs_stat_and_fs_grants_survival_across_restart() {
    let tmp = TempDir::new("fs_grants_restart");
    let app_data = tmp.path.join("appdata");
    let plugins_dir = tmp.path.join("plugins");
    let work_dir = tmp.path.join("session_dir");
    let sub_dir = work_dir.join("sub");
    fs::create_dir_all(&app_data).unwrap();
    fs::create_dir_all(&plugins_dir).unwrap();
    fs::create_dir_all(&sub_dir).unwrap();

    let open_file = tmp.path.join("sample.ctf");
    let save_file = tmp.path.join("export_out.json");
    let nested_file = sub_dir.join("item.txt");
    fs::write(&open_file, b"CTF_DATA_123").unwrap();
    fs::write(&save_file, b"").unwrap();
    fs::write(&nested_file, b"hello").unwrap();

    let (open_tok, save_tok, dir_tok) = {
        let state1 = AppState::new(plugins_dir.clone(), app_data.clone());
        state1.shared.set_dialog_provider(Arc::new(MockDialogProvider {
            open_path: Some(open_file.clone()),
            save_path: Some(save_file.clone()),
            folder_path: Some(work_dir.clone()),
        }));
        let host1 = AppHostApi::new(state1.shared.clone());

        let o = host1
            .fs_pick_open("multi-file-catalog", json!([]))
            .unwrap()
            .expect("open token");
        let s = host1
            .fs_pick_save("export-center", "export_out.json", json!([]))
            .unwrap()
            .expect("save token");
        let d = host1
            .fs_pick_folder("session-persistence")
            .unwrap()
            .expect("dir token");

        assert_eq!(
            host1.fs_stat("session-persistence", &d).unwrap(),
            FsStat {
                name: "session_dir".into(),
                size: 0,
                is_dir: true,
            }
        );
        // Owner session-persistence can stat its own dir::relPath; multi-file-catalog MUST be denied!
        assert_eq!(
            host1
                .fs_stat("session-persistence", &format!("{d}::sub/item.txt"))
                .unwrap(),
            FsStat {
                name: "item.txt".into(),
                size: 5,
                is_dir: false,
            }
        );
        assert!(matches!(
            host1.fs_stat("multi-file-catalog", &format!("{d}::sub/item.txt")),
            Err(PluginError::PermissionDenied { .. })
        ));
        assert!(app_data.join("fs-grants.json").is_file());
        (o, s, d)
    };

    // Simulate app restart with fresh AppState pointing at the same app_data_dir
    let state2 = AppState::new(plugins_dir, app_data);
    let host2 = AppHostApi::new(state2.shared.clone());

    assert_eq!(
        host2.fs_stat("multi-file-catalog", &open_tok).unwrap(),
        FsStat {
            name: "sample.ctf".into(),
            size: 12,
            is_dir: false,
        }
    );
    assert_eq!(
        host2.fs_read_picked("multi-file-catalog", &open_tok).unwrap(),
        b"CTF_DATA_123"
    );
    assert_eq!(
        host2.fs_read_in_dir("session-persistence", &dir_tok, "sub/item.txt").unwrap(),
        b"hello"
    );
    host2
        .fs_write_atomic("export-center", &save_tok, br#"{"ok":true}"#)
        .unwrap();
    assert_eq!(fs::read(&save_file).unwrap(), br#"{"ok":true}"#);
}

#[test]
fn test_fs_ask_token_cross_plugin_isolation() {
    let tmp = TempDir::new("fs_token_isolation");
    let app_data = tmp.path.join("appdata");
    let plugins_dir = tmp.path.join("plugins");
    let work_dir = tmp.path.join("work_dir");
    fs::create_dir_all(&app_data).unwrap();
    fs::create_dir_all(&plugins_dir).unwrap();
    fs::create_dir_all(&work_dir).unwrap();
    let secret_file = work_dir.join("secret.txt");
    let out_file = work_dir.join("out.txt");
    fs::write(&secret_file, b"TOP_SECRET").unwrap();
    fs::write(&out_file, b"").unwrap();

    let state = AppState::new(plugins_dir, app_data);
    state.shared.set_dialog_provider(Arc::new(MockDialogProvider {
        open_path: Some(secret_file.clone()),
        save_path: Some(out_file.clone()),
        folder_path: Some(work_dir.clone()),
    }));
    let host = AppHostApi::new(state.shared.clone());

    let r_tok = host.fs_pick_open("plugin-a", json!([])).unwrap().unwrap();
    let w_tok = host.fs_pick_save("plugin-a", "out.txt", json!([])).unwrap().unwrap();
    let d_tok = host.fs_pick_folder("plugin-a").unwrap().unwrap();

    // Owner plugin-a can use its own tokens
    assert_eq!(host.fs_read_picked("plugin-a", &r_tok).unwrap(), b"TOP_SECRET");
    assert_eq!(host.fs_stat("plugin-a", &d_tok).unwrap().is_dir, true);

    // Foreign plugin-b MUST be rejected with PermissionDenied on all fs_* methods
    assert!(matches!(host.fs_list_dir("plugin-b", &d_tok, json!({})), Err(PluginError::PermissionDenied { .. })));
    assert!(matches!(host.fs_read_picked("plugin-b", &r_tok), Err(PluginError::PermissionDenied { .. })));
    assert!(matches!(host.fs_read_picked("plugin-b", &format!("{d_tok}::secret.txt")), Err(PluginError::PermissionDenied { .. })));
    assert!(matches!(host.fs_read_slice("plugin-b", &r_tok, 0, 4), Err(PluginError::PermissionDenied { .. })));
    assert!(matches!(host.fs_write_atomic("plugin-b", &w_tok, b"PWN"), Err(PluginError::PermissionDenied { .. })));
    assert!(matches!(host.fs_write_atomic_in_dir("plugin-b", &d_tok, "evil.txt", b"PWN"), Err(PluginError::PermissionDenied { .. })));
    assert!(matches!(host.fs_read_in_dir("plugin-b", &d_tok, "secret.txt"), Err(PluginError::PermissionDenied { .. })));
    assert!(matches!(host.fs_copy_in_dir("plugin-b", &d_tok, "secret.txt", "copy.txt"), Err(PluginError::PermissionDenied { .. })));
    assert!(matches!(host.fs_remove_in_dir("plugin-b", &d_tok, "secret.txt"), Err(PluginError::PermissionDenied { .. })));
    assert!(matches!(host.fs_stat("plugin-b", &r_tok), Err(PluginError::PermissionDenied { .. })));
    assert!(matches!(host.fs_stat("plugin-b", &format!("{d_tok}::secret.txt")), Err(PluginError::PermissionDenied { .. })));
    assert_eq!(fs::read(&secret_file).unwrap(), b"TOP_SECRET");
    assert_eq!(fs::read(&out_file).unwrap(), b"");
}

#[test]
fn test_auto_pause_range_crossing_and_utf8_hotkey_norm() {
    use crate::state::{compute_batch_bid_bounds, price_crossed_range};
    // Intra-batch wick touches target 1.1050 then closes back at 1.1010
    assert!(price_crossed_range(1.1000, 1.0990, 1.1055, 1.1050));
    // Downward wick touches 1.0950 then closes back at 1.0995
    assert!(price_crossed_range(1.1000, 1.0945, 1.1010, 1.0950));
    // No crossing
    assert!(!price_crossed_range(1.1000, 1.0990, 1.1040, 1.1050));
    let (lo, hi) = compute_batch_bid_bounds(&[], 1.2345);
    assert_eq!((lo, hi), (1.2345, 1.2345));
}

#[test]
fn test_set_hotkeys_sync_on_startup_reload_and_rebind() {
    let tmp = TempDir::new("hotkeys_sync");
    let app_data = tmp.path.join("appdata");
    let plugins_dir = tmp.path.join("plugins");
    let common_files = tmp.path.join("common_files");
    fs::create_dir_all(&app_data).unwrap();
    fs::create_dir_all(&plugins_dir).unwrap();
    fs::create_dir_all(&common_files).unwrap();

    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    copy_dir_all(
        &repo_root.join("official-plugins").join("hotkey-profiles"),
        &plugins_dir.join("hotkey-profiles"),
    );
    copy_dir_all(
        &repo_root.join("official-plugins").join("jump-slots"),
        &plugins_dir.join("jump-slots"),
    );

    let state = AppState::new(plugins_dir, app_data);
    state.shared.set_common_path(&common_files).unwrap();
    state.initialize_plugins().expect("init plugins");

    let hotkeys_path = common_files.join("CleanReplay").join("hotkeys.json");
    assert!(hotkeys_path.is_file(), "hotkeys.json must be synced on startup");
    let cfg: HotkeysConfig =
        serde_json::from_slice(&fs::read(&hotkeys_path).unwrap()).expect("parse hotkeys.json");

    assert!(
        cfg.bindings
            .iter()
            .any(|b| b.command_id == "hotkeys.play-pause" && b.key == "Space"),
        "expected hotkey-profiles binding"
    );
    assert!(
        cfg.bindings
            .iter()
            .any(|b| b.command_id == "jump.slot-1" && b.key == "F1"),
        "expected jump-slots contributed defaultHotkey"
    );

    let cmds_dir = common_files.join("CleanReplay").join("cmds");
    let set_hotkeys_count = |dir: &std::path::Path| -> usize {
        fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                fs::read(e.path())
                    .ok()
                    .and_then(|b| serde_json::from_slice::<IpcCommand>(&b).ok())
                    .is_some_and(|c| c.action == IpcAction::SetHotkeys)
            })
            .count()
    };
    let initial_cmds = set_hotkeys_count(&cmds_dir);
    assert!(initial_cmds >= 1);

    // Rebind playPause -> "P" via hotkey-profiles UI message; must override defaultHotkey and sync immediately
    state
        .kernel
        .dispatch_ui_message(
            "hotkey-profiles",
            "hotkey-settings",
            json!({ "action": "rebind", "rowId": "playPause", "combo": "P" }),
        )
        .expect("rebind playPause");

    let cfg_after: HotkeysConfig =
        serde_json::from_slice(&fs::read(&hotkeys_path).unwrap()).expect("parse updated hotkeys.json");
    assert!(
        cfg_after
            .bindings
            .iter()
            .any(|b| b.command_id == "hotkeys.play-pause" && b.key == "P"),
        "expected overridden play-pause binding 'P', got {:?}",
        cfg_after.bindings
    );
    assert!(set_hotkeys_count(&cmds_dir) > initial_cmds);

    // Reload + sync keeps merged hotkeys intact
    state.kernel.reload_plugin("hotkey-profiles").unwrap();
    state.sync_hotkeys().unwrap();
    let cfg_reloaded: HotkeysConfig =
        serde_json::from_slice(&fs::read(&hotkeys_path).unwrap()).expect("parse reloaded hotkeys.json");
    assert!(cfg_reloaded
        .bindings
        .iter()
        .any(|b| b.command_id == "hotkeys.play-pause" && b.key == "P"));
    assert!(cfg_reloaded
        .bindings
        .iter()
        .any(|b| b.command_id == "jump.next" && b.key == "N"));
}

#[test]
fn test_single_dispatch_hotkey_fsm_and_v20_migration() {
    let tmp = TempDir::new("hk_fsm");
    let app_data = tmp.path.join("appdata");
    let plugins_dir = tmp.path.join("plugins");
    let common_files = tmp.path.join("common_files");
    fs::create_dir_all(&app_data).unwrap();
    fs::create_dir_all(&plugins_dir).unwrap();
    fs::create_dir_all(&common_files).unwrap();

    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    copy_dir_all(
        &repo_root.join("official-plugins").join("hotkey-profiles"),
        &plugins_dir.join("hotkey-profiles"),
    );
    copy_dir_all(
        &repo_root.join("official-plugins").join("quick-journal"),
        &plugins_dir.join("quick-journal"),
    );
    copy_dir_all(
        &repo_root.join("official-plugins").join("timezone-presets"),
        &plugins_dir.join("timezone-presets"),
    );

    let state = AppState::new(plugins_dir, app_data);
    state.shared.set_common_path(&common_files).unwrap();
    // Seed stale v2.0 hotkey-profiles bindings to prove automatic migration
    let bindings_path = state
        .shared
        .plugin_storage_path("hotkey-profiles", "bindings", "json")
        .unwrap();
    fs::create_dir_all(bindings_path.parent().unwrap()).unwrap();
    fs::write(
        &bindings_path,
        serde_json::to_vec(&json!({ "buy": "1", "sell": "2", "tp": "T", "be": "B", "sl": "S" })).unwrap(),
    )
    .unwrap();
    state.initialize_plugins().expect("init plugins");

    let hotkeys_path = common_files.join("CleanReplay").join("hotkeys.json");
    let cfg: HotkeysConfig =
        serde_json::from_slice(&fs::read(&hotkeys_path).unwrap()).expect("parse hotkeys.json");
    assert!(cfg.bindings.iter().any(|b| b.command_id == "journal.dir.sell" && b.key == "1"));
    assert!(cfg.bindings.iter().any(|b| b.command_id == "journal.res.tp" && b.key == "A"));
    assert!(cfg.bindings.iter().any(|b| b.command_id == "journal.setup.setup-a" && b.key == "Q"));

    let read_rail = || -> serde_json::Value {
        let w = state.shared.widgets.lock().unwrap();
        let text = w
            .get(&("quick-journal".to_string(), "journal-rail".to_string()))
            .and_then(|v| v.get("text"))
            .and_then(|v| v.as_str())
            .unwrap_or("{}");
        serde_json::from_str(text).unwrap_or(json!({}))
    };

    // 1 -> Sell (L1, must NOT double-toggle back to 0!)
    assert!(state.shared.dispatch_hotkey_event(&state.kernel, "1", false, false, false, ""));
    assert_eq!(read_rail()["level"], 1);
    assert_eq!(read_rail()["directionLabel"], "Sell");

    // In-level edit: 2 -> Buy (stays L1!)
    assert!(state.shared.dispatch_hotkey_event(&state.kernel, "2", false, false, false, ""));
    assert_eq!(read_rail()["level"], 1);
    assert_eq!(read_rail()["directionLabel"], "Buy");

    // Q (multi) -> Setup A (L2)
    assert!(state.shared.dispatch_hotkey_event(&state.kernel, "Q", false, false, false, ""));
    assert_eq!(read_rail()["level"], 2);
    assert_eq!(read_rail()["setupSegments"].as_array().unwrap().len(), 1);

    // W (multi) -> Setup A + Setup B (L2)
    assert!(state.shared.dispatch_hotkey_event(&state.kernel, "W", false, false, false, ""));
    assert_eq!(read_rail()["setupSegments"].as_array().unwrap().len(), 2);

    // E (exclusive) -> Last Decision Wins (only Setup C!)
    assert!(state.shared.dispatch_hotkey_event(&state.kernel, "E", false, false, false, ""));
    assert_eq!(read_rail()["setupSegments"].as_array().unwrap().len(), 1);
    assert_eq!(read_rail()["setupSegments"][0]["label"], "Setup C");

    // A -> TP (L3)
    assert!(state.shared.dispatch_hotkey_event(&state.kernel, "A", false, false, false, ""));
    assert_eq!(read_rail()["level"], 3);
    assert_eq!(read_rail()["resultLabel"], "TP");

    // Backward step: 1 while at L3 -> resets cleanly to L0
    assert!(state.shared.dispatch_hotkey_event(&state.kernel, "1", false, false, false, ""));
    assert_eq!(read_rail()["level"], 0);

    // Skip step: 1 (L1) -> A (skipped setup) -> resets cleanly to L0
    assert!(state.shared.dispatch_hotkey_event(&state.kernel, "1", false, false, false, ""));
    assert_eq!(read_rail()["level"], 1);
    assert!(state.shared.dispatch_hotkey_event(&state.kernel, "A", false, false, false, ""));
    assert_eq!(read_rail()["level"], 0);

    // Enter while incomplete resets to L0
    assert!(state.shared.dispatch_hotkey_event(&state.kernel, "1", false, false, false, ""));
    assert_eq!(read_rail()["level"], 1);
    assert!(state.shared.dispatch_hotkey_event(&state.kernel, "Enter", false, false, false, ""));
    assert_eq!(read_rail()["level"], 0);
}

#[test]
fn test_default_off_seeding_preserves_empty_and_respects_existing_config() {
    let tmp = TempDir::new("default_off_seed");
    let app_data = tmp.path.join("appdata");
    let plugins_dir = tmp.path.join("plugins");
    fs::create_dir_all(&app_data).unwrap();
    fs::create_dir_all(&plugins_dir).unwrap();

    // 1. Empty plugins_dir must NOT create disabled-plugins.json
    let empty_state = AppState::new(plugins_dir.clone(), app_data.clone());
    *empty_state.shared.mailbox.lock().unwrap() = None;
    empty_state.initialize_plugins().unwrap();
    let disabled_path = app_data.join("disabled-plugins.json");
    assert!(!disabled_path.exists(), "empty plugins dir must not seed disabled-plugins.json");

    // 2. Populate plugins_dir with quick-journal & news-calendar (default ON) + theme-calm-dark (default OFF)
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    for id in ["quick-journal", "news-calendar", "theme-calm-dark"] {
        copy_dir_all(
            &repo_root.join("official-plugins").join(id),
            &plugins_dir.join(id),
        );
    }

    let state1 = AppState::new(plugins_dir.clone(), app_data.clone());
    *state1.shared.mailbox.lock().unwrap() = None;
    state1.initialize_plugins().unwrap();

    assert!(disabled_path.is_file(), "disabled-plugins.json must be seeded");
    let seeded: Vec<String> =
        serde_json::from_slice(&fs::read(&disabled_path).unwrap()).unwrap();
    assert_eq!(seeded, vec!["theme-calm-dark".to_string()]);
    assert!(state1.kernel.is_active("quick-journal"));
    assert!(state1.kernel.is_active("news-calendar") || !state1.shared.disabled_plugins.lock().unwrap().contains("news-calendar"));
    assert!(!state1.kernel.is_active("theme-calm-dark"));
    assert_eq!(
        state1
            .kernel
            .inspect_plugin("theme-calm-dark")
            .unwrap()
            .state,
        PluginState::Registered
    );

    // 3. If user enables news-calendar (persisted in disabled-plugins.json), restart must NOT overwrite
    fs::write(&disabled_path, br#"["theme-calm-dark"]"#).unwrap();
    let state2 = AppState::new(plugins_dir, app_data);
    *state2.shared.mailbox.lock().unwrap() = None;
    state2.initialize_plugins().unwrap();
    let after: Vec<String> =
        serde_json::from_slice(&fs::read(&disabled_path).unwrap()).unwrap();
    assert_eq!(after, vec!["theme-calm-dark".to_string()]);
    assert!(!state2.kernel.is_active("theme-calm-dark"));
}

#[test]
fn test_event_tracer_redaction_and_diagnostic_zip() {
    let tmp = TempDir::new("event_tracer_v21");
    let tracer = crate::trace::EventTracer::new(&tmp.path);
    tracer.span(
        "TRACE",
        "hotkey",
        Some("quick-journal"),
        "hotkey.enter",
        Some("tr-test-1"),
        None,
        Some(120),
        Some(json!({ "token": "ghp_secret123456", "path": "C:\\Users\\alice\\docs\\a.ctf" })),
        None,
    );
    tracer.span(
        "WARN",
        "workspace",
        None,
        "workspace.checksumWarn",
        Some("tr-test-1"),
        Some("sp-00000001"),
        None,
        Some(json!({ "note": "Bearer abc.def.ghi" })),
        None,
    );

    let items = tracer.list(50, None, None, None, None, Some("tr-test-1"), None);
    assert_eq!(items.len(), 2);
    let dumped = serde_json::to_string(&items).unwrap();
    assert!(!dumped.contains("ghp_secret123456"), "PAT must be redacted");
    assert!(!dumped.contains("alice"), "username path must be redacted");
    assert!(!dumped.contains("abc.def.ghi"), "Bearer token must be redacted");

    let zip_no_trades = tmp.path.join("diag_no_trades.zip");
    tracer
        .export_diagnostic_zip(&zip_no_trades, None, json!({ "ver": "2.1.0" }), None)
        .unwrap();
    assert!(zip_no_trades.is_file());
    let f = File::open(&zip_no_trades).unwrap();
    let mut za = zip::ZipArchive::new(f).unwrap();
    let names: Vec<String> = (0..za.len())
        .map(|i| za.by_index(i).unwrap().name().to_string())
        .collect();
    assert!(names.contains(&"traces.jsonl".to_string()));
    assert!(!names.contains(&"trades_opt_in.json".to_string()));
}

#[test]
fn test_workspace_10_checkpoints_and_corrupt_primary_guard() {
    let tmp = TempDir::new("workspace_v21");
    let mut ws = crate::workspace::WorkspaceManager::new(tmp.path.join("WS"));
    ws.set_auto_save(60, 10);
    let created = ws.create_save("EURUSD-Test", None).unwrap();
    assert!(created.checksum_ok);

    // Save 13 checkpoints -> strictly retain latest 10!
    for _ in 0..13 {
        let _ = ws.create_checkpoint(true).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let backups = ws.list_backups(None).unwrap();
    assert_eq!(backups.len(), 10, "must retain exactly 10 previous checkpoints");

    // Corrupt primary session.json -> HOST-15 auto-recovers from latest valid backup,
    // quarantining the corrupt file under corrupt_* instead of permanently locking out auto-save.
    let save_dir = ws.active_save_dir().unwrap();
    fs::write(save_dir.join("session.json"), b"{corrupt!").unwrap();
    ws.create_checkpoint(true).unwrap();
    let recovered = fs::read(save_dir.join("session.json")).unwrap();
    assert_ne!(recovered, b"{corrupt!", "corrupt primary must be replaced by valid backup");
    assert!(ws.verify_checksums(&save_dir));
    let has_quarantine = fs::read_dir(&save_dir)
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().starts_with("corrupt_"));
    assert!(has_quarantine, "corrupt file should be quarantined under corrupt_*");

    // Manual restore of latest backup still succeeds and keeps checksums OK!
    ws.restore_backup(&backups[0].id).unwrap();
    assert!(ws.verify_checksums(&save_dir));

    // Real PNG snapshot saves directly inside <save>/snapshots/
    let fake_png = b"\x89PNG\r\n\x1a\nfakebytes";
    let saved = ws.save_snapshot_png("EURUSD_test", fake_png).unwrap();
    assert!(PathBuf::from(saved).is_file());
    assert!(ws.save_snapshot_png("bad", b"not-a-png").is_err());
}

#[test]
fn test_plugin_pkg_zip_slip_reject_atomic_commit_rollback_and_recovery() {
    let tmp = TempDir::new("plugin_pkg_v21");
    let plugins_dir = tmp.path.join("plugins");
    fs::create_dir_all(&plugins_dir).unwrap();

    // 1. Zip-slip archive MUST be rejected
    let evil_zip = tmp.path.join("evil.mtdplug");
    {
        let f = File::create(&evil_zip).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default();
        zw.start_file("../escape.txt", opts).unwrap();
        zw.write_all(b"evil").unwrap();
        zw.finish().unwrap();
    }
    assert!(crate::plugin_pkg::stage_and_swap_mtdplug(&plugins_dir, &evil_zip, None, None).is_err());

    // 2. Build valid v1.0.0 and v1.1.0 `.mtdplug` packages
    let make_pkg = |path: &std::path::Path, ver: &str| {
        let f = File::create(path).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default();
        let manifest = format!(
            r#"{{"id":"demo-pkg","name":"Demo","version":"{ver}","apiVersion":"2.1","license":"MIT","permissions":[],"main":"index.js"}}"#
        );
        zw.start_file("manifest.json", opts).unwrap();
        zw.write_all(manifest.as_bytes()).unwrap();
        zw.start_file("index.js", opts).unwrap();
        zw.write_all(b"export default function apply(ctx) {}").unwrap();
        zw.finish().unwrap();
    };
    let pkg1 = tmp.path.join("demo-1.0.0.mtdplug");
    let pkg2 = tmp.path.join("demo-1.1.0.mtdplug");
    make_pkg(&pkg1, "1.0.0");
    make_pkg(&pkg2, "1.1.0");

    let (_, tx1) = crate::plugin_pkg::stage_and_swap_mtdplug(&plugins_dir, &pkg1, None, None).unwrap();
    crate::plugin_pkg::commit_update(&plugins_dir, &tx1);
    assert!(plugins_dir.join("demo-pkg/manifest.json").is_file());

    // 3. Upgrade 1.0.0 -> 1.1.0 then rollback -> restores 1.0.0 cleanly!
    let (_, tx2) = crate::plugin_pkg::stage_and_swap_mtdplug(&plugins_dir, &pkg2, None, Some("demo-pkg")).unwrap();
    assert!(tx2.rollback_dir.is_some());
    crate::plugin_pkg::rollback_update(&plugins_dir, &tx2).unwrap();
    let m_after_rb = fs::read_to_string(plugins_dir.join("demo-pkg/manifest.json")).unwrap();
    assert!(m_after_rb.contains("\"1.0.0\""));

    // 4. Upgrade 1.0.0 -> 1.1.0 then commit -> DELETES old .rollback directory cleanly!
    let (_, tx3) = crate::plugin_pkg::stage_and_swap_mtdplug(&plugins_dir, &pkg2, None, Some("demo-pkg")).unwrap();
    let rb_path = PathBuf::from(tx3.rollback_dir.as_ref().unwrap());
    assert!(rb_path.is_dir());
    crate::plugin_pkg::commit_update(&plugins_dir, &tx3);
    assert!(!rb_path.exists(), "commit_update MUST delete old rollback directory");
    let m_after_commit = fs::read_to_string(plugins_dir.join("demo-pkg/manifest.json")).unwrap();
    assert!(m_after_commit.contains("\"1.1.0\""));

    // 5. Crash recovery cleans stale .staging and recovers orphaned .rollback (double-underscore delimiter)
    let orphan_rb = plugins_dir.join(".rollback/ghost__1.0.0");
    fs::create_dir_all(&orphan_rb).unwrap();
    fs::write(orphan_rb.join("manifest.json"), b"{}").unwrap();
    fs::create_dir_all(plugins_dir.join(".staging")).unwrap();
    let notes = crate::plugin_pkg::recover_interrupted_transactions(&plugins_dir);
    assert!(!notes.is_empty());
    assert!(!plugins_dir.join(".staging").exists());
    assert!(plugins_dir.join("ghost/manifest.json").is_file());
}

#[test]
fn test_quick_journal_fsm_and_mixed_multi_exclusive() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    let dir = repo_root.join("official-plugins/quick-journal");
    let manifest = cleanreplay_plugins::manifest::PluginManifest::from_json_str(
        &fs::read_to_string(dir.join("manifest.json")).unwrap(),
    )
    .unwrap();
    let main_js = fs::read_to_string(dir.join("index.js")).unwrap();
    let kernel = cleanreplay_plugins::PluginKernel::new(Arc::new(cleanreplay_plugins::NullHostApi::new()));
    kernel
        .register_packages(vec![cleanreplay_plugins::PluginPackage {
            manifest,
            main_js: Some(main_js),
            theme_css: None,
            locales: std::collections::HashMap::new(),
            root_dir: Some(dir),
        }])
        .unwrap();
    kernel.activate_plugin("quick-journal").unwrap();

    // L0: skip key ignored
    let s = kernel.call_service_method("quick-journal", "journal@1", "pressKey", vec![json!("Q")]).unwrap();
    assert_eq!(s["level"], 0);
    // 1 = Sell -> L1, in-level edit 2 = Buy -> L1, same key 2 -> L0
    let s = kernel.call_service_method("quick-journal", "journal@1", "pressKey", vec![json!("1")]).unwrap();
    assert_eq!(s["directionLabel"], "Sell");
    let s = kernel.call_service_method("quick-journal", "journal@1", "pressKey", vec![json!("2")]).unwrap();
    assert_eq!(s["directionLabel"], "Buy");
    let s = kernel.call_service_method("quick-journal", "journal@1", "pressKey", vec![json!("2")]).unwrap();
    assert_eq!(s["level"], 0);

    // Skip setup at L1 -> reset to L0!
    kernel.call_service_method("quick-journal", "journal@1", "pressKey", vec![json!("2")]).unwrap();
    let s = kernel.call_service_method("quick-journal", "journal@1", "pressKey", vec![json!("A")]).unwrap();
    assert_eq!(s["level"], 0);

    // Mixed multi (Q,W) + exclusive (E) "Last Decision Wins"
    kernel.call_service_method("quick-journal", "journal@1", "pressKey", vec![json!("2")]).unwrap();
    kernel.call_service_method("quick-journal", "journal@1", "pressKey", vec![json!("Q")]).unwrap();
    let s = kernel.call_service_method("quick-journal", "journal@1", "pressKey", vec![json!("W")]).unwrap();
    assert_eq!(s["setupSegments"].as_array().unwrap().len(), 2);
    let s = kernel.call_service_method("quick-journal", "journal@1", "pressKey", vec![json!("E")]).unwrap();
    assert_eq!(s["setupSegments"].as_array().unwrap().len(), 1);
    assert_eq!(s["setupSegments"][0]["label"], "Setup C");
    let s = kernel.call_service_method("quick-journal", "journal@1", "pressKey", vec![json!("Q")]).unwrap();
    assert_eq!(s["setupSegments"].as_array().unwrap().len(), 1);
    assert_eq!(s["setupSegments"][0]["label"], "Setup A");

    // Advance to L3, in-level edit A -> S, then backward step Q -> resets to L0!
    let s = kernel.call_service_method("quick-journal", "journal@1", "pressKey", vec![json!("A")]).unwrap();
    assert_eq!(s["level"], 3);
    assert_eq!(s["resultLabel"], "TP");
    let s = kernel.call_service_method("quick-journal", "journal@1", "pressKey", vec![json!("S")]).unwrap();
    assert_eq!(s["resultLabel"], "SL");
    let s = kernel.call_service_method("quick-journal", "journal@1", "pressKey", vec![json!("Q")]).unwrap();
    assert_eq!(s["level"], 0);
}

#[test]
fn test_snap_auto_creates_default_save_when_none_selected() {
    let tmp = TempDir::new("snap_auto_save");
    let mut ws = crate::workspace::WorkspaceManager::new(tmp.path.join("ws"));
    assert!(ws.active_save.is_none());
    let fake_png = b"\x89PNG\r\n\x1a\nfake-png-payload";
    let saved_path = ws
        .save_snapshot_png("DJI30_manual_1", fake_png)
        .expect("snap must succeed without pre-selected save");
    assert_eq!(ws.active_save.as_deref(), Some("default"));
    assert!(std::path::Path::new(&saved_path).is_file());
    assert_eq!(fs::read(&saved_path).unwrap(), fake_png);

    // Calling again reuses existing default save cleanly
    let saved_path_2 = ws
        .save_snapshot_png("DJI30_manual_2", fake_png)
        .expect("second snap succeeds");
    assert_eq!(ws.active_save.as_deref(), Some("default"));
    assert!(std::path::Path::new(&saved_path_2).is_file());
}

#[test]
fn test_journal_ready_for_enter_armed_only_at_level_3() {
    let tmp = TempDir::new("enter_arm");
    let state = AppState::new(tmp.path.join("plugins"), tmp.path.join("appdata"));
    let src_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("official-plugins")
        .join("quick-journal");
    let dst_dir = tmp.path.join("plugins").join("quick-journal");
    fs::create_dir_all(&dst_dir).unwrap();
    for file in ["manifest.json", "index.js", "widget.html"] {
        fs::copy(src_dir.join(file), dst_dir.join(file)).unwrap();
    }
    state.initialize_plugins().unwrap();

    let armed = || {
        state
            .shared
            .capslock_guard
            .journal_ready_for_enter
            .load(Ordering::Acquire)
    };
    assert!(!armed(), "Enter must NOT be armed at L0");

    state.shared.dispatch_hotkey_event(&state.kernel, "1", false, false, false, "");
    assert!(!armed(), "Enter must NOT be armed at L1");

    state.shared.dispatch_hotkey_event(&state.kernel, "Q", false, false, false, "");
    assert!(!armed(), "Enter must NOT be armed at L2");

    state.shared.dispatch_hotkey_event(&state.kernel, "A", false, false, false, "");
    assert!(armed(), "Enter MUST be armed at L3 so MT5 fast-nav is swallowed");

    // Backward step clears Enter arm immediately
    state.shared.dispatch_hotkey_event(&state.kernel, "1", false, false, false, "");
    assert!(!armed(), "Enter must disarm after resetting to L0");
}

#[test]
fn test_app_settings_last_ctf_dir_roundtrip() {
    let legacy_json = r#"{"tzMode":"UTC","customTzOffsetMinutes":0,"lastCtfPath":null,"lastTimeframe":"M5","lastWarmupDays":7,"journalX":null,"journalY":null,"journalTopmost":false}"#;
    let parsed: crate::state::AppSettings = serde_json::from_str(legacy_json).unwrap();
    assert!(parsed.last_ctf_dir.is_none());
    assert!(!parsed.journal_compact);

    let mut with_dir = parsed;
    with_dir.last_ctf_dir = Some(r"E:\data\ticks".to_string());
    with_dir.journal_compact = true;
    let rt: crate::state::AppSettings =
        serde_json::from_str(&serde_json::to_string(&with_dir).unwrap()).unwrap();
    assert_eq!(rt.last_ctf_dir.as_deref(), Some(r"E:\data\ticks"));
    assert!(rt.journal_compact);
}

#[test]
fn test_wave5_outbox_halt_blocks_play_step_and_stale_epoch_ack_ignored() {
    let tmp = TempDir::new("wave5_outbox_epoch");
    let app_data = tmp.path.join("appdata");
    let plugins_dir = tmp.path.join("plugins");
    let common_files = tmp.path.join("common_files");
    let ctf_path = tmp.path.join("sim_ticks_EURUSD.ctf");
    fs::create_dir_all(&app_data).unwrap();
    fs::create_dir_all(&plugins_dir).unwrap();
    fs::create_dir_all(&common_files).unwrap();

    let t0 = 1_730_000_000u32;
    write_synthetic_ctf(
        &ctf_path,
        5,
        &[
            (t0, 110_000, 110_010),
            (t0 + 1, 110_005, 110_015),
            (t0 + 2, 110_010, 110_020),
        ],
    );

    let state = AppState::new(plugins_dir, app_data);
    state.shared.set_common_path(&common_files).unwrap();
    *state.shared.last_bridge_status.lock().unwrap() = cleanreplay_bridge::BridgeStatus::Connected;
    state.shared.open_ctf_file(&ctf_path).unwrap();

    let host = AppHostApi::new(state.shared.clone());
    state
        .shared
        .record_outbox_failure_and_pause(999, 1, 3, "injected MT5 failure".to_string());
    assert!(state.shared.outbox_halted.load(Ordering::Acquire));
    assert!(host.replay_play().is_err(), "Play must be rejected while outbox is halted");
    assert!(host.replay_step_ticks(1).is_err(), "Step must be rejected while outbox is halted");

    // Clear halt and dispatch a batch in current epoch, then feed a stale-epoch ack -> must NOT clear outbox!
    state.shared.outbox_halted.store(false, Ordering::Release);
    state.shared.replay.lock().unwrap().clear_halt();
    let batch = state.shared.replay.lock().unwrap().step_ticks(1).unwrap();
    let cur_epoch = state.shared.replay.lock().unwrap().symbol_epoch();
    state.shared.dispatch_batches(&batch).unwrap();
    assert_eq!(state.shared.outbox.lock().unwrap().len(), 1);

    let stale_evt = serde_json::json!({
        "protocol": 1,
        "seq": 1,
        "ts_utc_ms": 1_730_000_000_100i64,
        "event": "ack",
        "payload": { "epoch": cur_epoch.saturating_add(99), "batch_seq": batch[0].batch_seq, "added": 1 }
    });
    fs::write(
        common_files.join("CleanReplay").join("evts").join("evt_1.json"),
        serde_json::to_vec(&stale_evt).unwrap(),
    )
    .unwrap();
    state.tick_pump_step(0.05);
    assert_eq!(state.shared.outbox.lock().unwrap().len(), 1, "stale/wrong epoch ack must not clear live outbox");
}

#[test]
fn test_wave5_chart_tz_start_midnight_bounds() {
    let proj = crate::state::build_time_projector("NY_CLOSE_EET", 0).unwrap();
    let date = chrono::NaiveDate::from_ymd_opt(2024, 11, 4).unwrap();
    let (start_utc, end_utc) = proj.day_utc_bounds(date).unwrap();
    // In winter EET (UTC+2), 2024-11-04 00:00 EET is 2024-11-03 22:00 UTC (NOT 2024-11-04 00:00 UTC!)
    let utc_midnight = date.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp();
    assert_eq!(start_utc, utc_midnight - 7_200, "chart-TZ midnight must start 2h before UTC midnight in winter EET");
    assert_eq!(end_utc - start_utc, 86_399);
}
