use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cleanreplay_bridge::mailbox::atomic_write_bytes;
use cleanreplay_bridge::{
    ApplyTemplatePayload, CaptureScreenshotPayload, ClearNamespacePayload, DeleteObjectPayload,
    ExportDrawingsPayload, ImportDrawingsPayload, IpcAction, ObjectStyle, ObjectType,
    SaveTemplatePayload, SetObjectPayload,
};
use cleanreplay_core::seams::{
    atomic_write_path, DataProvider, IanaTimeProjector, StitchPlanDescriptor,
    StitchSegmentDescriptor, StitchedDataProvider, TimeProjector, TzModeTimeProjector,
    UtcTimeProjector,
};
use cleanreplay_core::{SeekOpts, TickCursor, TzMode};
use cleanreplay_plugins::{DirEntryInfo, FsStat, HostApi, PluginError};
use serde_json::{json, Value};

use crate::state::{now_utc_ms, AppShared, FileFilterSpec};

const PNG_MAGIC: &[u8; 4] = b"\x89PNG";

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    if bytes.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(((bytes.len() + 2) / 3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let trip = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((trip >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((trip >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((trip >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(trip & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn normalize_drawing_object(val: Value) -> Value {
    let Value::Object(mut map) = val else {
        return val;
    };

    let existing_anchors: Vec<Value> = map
        .get("anchors")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    const ANCHOR_KEYS: [(&str, &str); 3] = [
        ("time_chart_sec", "price"),
        ("time2_chart_sec", "price2"),
        ("time3_chart_sec", "price3"),
    ];

    let mut normalized_anchors = Vec::new();
    for (idx, (t_key, p_key)) in ANCHOR_KEYS.iter().enumerate() {
        let top_t = map.get(*t_key).filter(|v| v.is_number()).cloned();
        let top_p = map.get(*p_key).filter(|v| v.is_number()).cloned();

        let existing = existing_anchors.get(idx).and_then(|a| a.as_object());
        let anc_t = existing
            .and_then(|o| o.get("time_chart_sec"))
            .filter(|v| v.is_number())
            .cloned();
        let anc_p = existing
            .and_then(|o| o.get("price"))
            .filter(|v| v.is_number())
            .cloned();

        if existing.is_some() || top_t.is_some() || top_p.is_some() {
            let final_t = top_t.or(anc_t);
            let final_p = top_p.or(anc_p);

            let mut anc_obj = existing.cloned().unwrap_or_default();
            if let Some(ref tv) = final_t {
                anc_obj.insert("time_chart_sec".to_string(), tv.clone());
                map.insert((*t_key).to_string(), tv.clone());
            } else {
                anc_obj.insert("time_chart_sec".to_string(), json!(0));
            }
            if let Some(ref pv) = final_p {
                anc_obj.insert("price".to_string(), pv.clone());
                map.insert((*p_key).to_string(), pv.clone());
            } else {
                anc_obj.insert("price".to_string(), json!(0.0));
            }
            normalized_anchors.push(Value::Object(anc_obj));
        }
    }

    if existing_anchors.len() > 3 {
        normalized_anchors.extend(existing_anchors.into_iter().skip(3));
    }
    map.insert("anchors".to_string(), Value::Array(normalized_anchors));
    Value::Object(map)
}

pub struct AppHostApi {
    shared: Arc<AppShared>,
}

impl AppHostApi {
    pub fn new(shared: Arc<AppShared>) -> Self {
        Self { shared }
    }

    fn next_handle(&self) -> u64 {
        self.shared.next_handle.fetch_add(1, Ordering::Relaxed)
    }

    fn resolve_read_token(&self, file_token: &str) -> Result<String, PluginError> {
        if let Some((dir_tok, rel_path)) = file_token.split_once("::") {
            self.shared
                .fs_tokens
                .open_read_token_in_dir(dir_tok, rel_path)
                .map_err(|e| PluginError::HostError(e.to_string()))
        } else {
            Ok(file_token.to_string())
        }
    }

    fn storage_file_path(&self, plugin_id: &str, key: &str, ext: &str) -> Result<PathBuf, PluginError> {
        self.shared
            .plugin_storage_path(plugin_id, key, ext)
            .map_err(PluginError::HostError)
    }
}

impl HostApi for AppHostApi {
    fn replay_state(&self) -> Result<Value, PluginError> {
        let snap = self.shared.replay.lock().unwrap().snapshot();
        serde_json::to_value(snap).map_err(|e| PluginError::HostError(e.to_string()))
    }

    fn replay_get_cursor(&self) -> Result<Option<Value>, PluginError> {
        let cur = self.shared.replay.lock().unwrap().get_cursor();
        cur.map(|c| serde_json::to_value(c).map_err(|e| PluginError::HostError(e.to_string())))
            .transpose()
    }

    fn replay_play(&self) -> Result<(), PluginError> {
        {
            let mut r = self.shared.replay.lock().unwrap();
            r.play().map_err(|e| PluginError::HostError(e.to_string()))?;
        }
        self.shared.emit_snapshot_if_due(true);
        Ok(())
    }

    fn replay_pause(&self) -> Result<(), PluginError> {
        {
            let mut r = self.shared.replay.lock().unwrap();
            r.pause();
        }
        self.shared.emit_snapshot_if_due(true);
        Ok(())
    }

    fn replay_set_speed(&self, speed: f64) -> Result<(), PluginError> {
        {
            let mut r = self.shared.replay.lock().unwrap();
            r.set_speed(speed)
                .map_err(|e| PluginError::HostError(e.to_string()))?;
        }
        self.shared.emit_snapshot_if_due(true);
        Ok(())
    }

    fn replay_step_ticks(&self, ticks: u32) -> Result<(), PluginError> {
        let batches = {
            let mut r = self.shared.replay.lock().unwrap();
            r.step_ticks(ticks)
                .map_err(|e| PluginError::HostError(e.to_string()))?
        };
        self.shared
            .dispatch_batches(&batches)
            .map_err(PluginError::HostError)?;
        self.shared
            .plugin_sync_dirty
            .store(true, Ordering::Release);
        self.shared.emit_snapshot_if_due(true);
        Ok(())
    }

    fn replay_step_bars(&self, bars: u32, tf_seconds: u32) -> Result<(), PluginError> {
        let batches = {
            let mut r = self.shared.replay.lock().unwrap();
            r.step_bars(bars, tf_seconds)
                .map_err(|e| PluginError::HostError(e.to_string()))?
        };
        self.shared
            .dispatch_batches(&batches)
            .map_err(PluginError::HostError)?;
        self.shared
            .plugin_sync_dirty
            .store(true, Ordering::Release);
        self.shared.emit_snapshot_if_due(true);
        Ok(())
    }

    fn replay_seek_utc(&self, utc_sec: i64, opts: Value) -> Result<(), PluginError> {
        let pause_after = opts
            .get("pauseAfter")
            .or_else(|| opts.get("pause_after"))
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let bulk = opts.get("bulk").and_then(|v| v.as_bool()).unwrap_or(true);
        let seek_opts = SeekOpts { pause_after, bulk };

        let (from_utc_sec, needs_reset, symbol) = {
            let r = self.shared.replay.lock().unwrap();
            let snap = r.snapshot();
            let rewind = snap.total_ticks_emitted > 0 && u32::try_from(utc_sec).is_ok_and(|t| snap.utc_sec > t);
            (snap.utc_sec, rewind, snap.symbol)
        };

        if needs_reset {
            if let Some(sym) = symbol {
                self.shared.logger.log(
                    "INFO",
                    "replay",
                    format!("Plugin seek rewind reset_symbol -> {sym} (from={from_utc_sec} -> target={utc_sec})"),
                    None,
                );
                let _ = self.shared.send_ipc_command(
                    IpcAction::ResetSymbol,
                    &cleanreplay_bridge::ResetSymbolPayload {
                        symbol: crate::state::mt5_symbol_name(&sym),
                    },
                );
                self.shared.last_dispatched_ms.store(0, Ordering::SeqCst);
            }
        } else {
            self.shared.logger.log(
                "INFO",
                "replay",
                format!("Plugin seek UTC {from_utc_sec} -> {utc_sec} (pause_after={pause_after}, bulk={bulk})"),
                None,
            );
        }

        let batches = {
            let mut r = self.shared.replay.lock().unwrap();
            r.seek_utc(utc_sec, seek_opts)
                .map_err(|e| PluginError::HostError(e.to_string()))?
        };
        self.shared
            .dispatch_batches(&batches)
            .map_err(PluginError::HostError)?;
        self.shared
            .plugin_sync_dirty
            .store(true, Ordering::Release);
        self.shared.emit_snapshot_if_due(true);
        Ok(())
    }

    fn replay_restore_cursor(&self, cursor_val: Value) -> Result<(), PluginError> {
        let cursor: TickCursor = serde_json::from_value(cursor_val)
            .map_err(|e| PluginError::HostError(format!("invalid TickCursor: {e}")))?;
        let sym = cursor.symbol.clone();
        let digits = cursor.digits;
        {
            let mut r = self.shared.replay.lock().unwrap();
            r.restore_cursor(cursor)
                .map_err(|e| PluginError::HostError(e.to_string()))?;
        }
        let _ = self.shared.notify_mt5_init_symbol(&sym, digits);
        self.shared
            .plugin_sync_dirty
            .store(true, Ordering::Release);
        self.shared.emit_snapshot_if_due(true);
        Ok(())
    }

    fn chart_set_object(&self, namespace: &str, obj: Value) -> Result<(), PluginError> {
        let obj_type_str = obj
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("vline");
        let object_type = match obj_type_str {
            "vline" => ObjectType::Vline,
            "hline" => ObjectType::Hline,
            "trend" => ObjectType::Trend,
            "rect" => ObjectType::Rect,
            "text" => ObjectType::Text,
            "label" => ObjectType::Label,
            other => {
                return Err(PluginError::HostError(format!(
                    "unsupported chart object type: {other}"
                )));
            }
        };

        let style = obj.get("style").and_then(|v| v.as_str()).map(|s| match s {
            "dash" => ObjectStyle::Dash,
            "dot" => ObjectStyle::Dot,
            "dashdot" => ObjectStyle::Dashdot,
            _ => ObjectStyle::Solid,
        });

        let id = obj
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| PluginError::HostError("chart object missing 'id'".into()))?
            .to_string();
        let time_chart_sec = obj
            .get("time_chart_sec")
            .and_then(|v| v.as_i64())
            .ok_or_else(|| PluginError::HostError("chart object missing 'time_chart_sec'".into()))?;
        let color = obj
            .get("color")
            .and_then(|v| v.as_str())
            .unwrap_or("#B45309")
            .to_string();

        let payload = SetObjectPayload {
            namespace: namespace.to_string(),
            id,
            object_type,
            chart_tf: obj.get("chart_tf").and_then(|v| v.as_str()).map(str::to_string),
            time_chart_sec,
            price: obj.get("price").and_then(|v| v.as_f64()),
            time2_chart_sec: obj.get("time2_chart_sec").and_then(|v| v.as_i64()),
            price2: obj.get("price2").and_then(|v| v.as_f64()),
            color,
            style,
            width: obj.get("width").and_then(|v| v.as_u64()).map(|w| w as u32),
            hidden: obj.get("hidden").and_then(|v| v.as_bool()),
            selectable: obj.get("selectable").and_then(|v| v.as_bool()),
            back: obj.get("back").and_then(|v| v.as_bool()),
            text: obj.get("text").and_then(|v| v.as_str()).map(str::to_string),
        };
        payload
            .validate()
            .map_err(|e| PluginError::HostError(e.to_string()))?;

        self.shared
            .send_ipc_command(IpcAction::SetObject, &payload)
            .map_err(PluginError::HostError)?;
        Ok(())
    }

    fn chart_delete_object(&self, namespace: &str, id: &str) -> Result<(), PluginError> {
        let payload = DeleteObjectPayload {
            namespace: namespace.to_string(),
            id: id.to_string(),
        };
        self.shared
            .send_ipc_command(IpcAction::DeleteObject, &payload)
            .map_err(PluginError::HostError)?;
        Ok(())
    }

    fn chart_clear_namespace(&self, namespace: &str) -> Result<(), PluginError> {
        let payload = ClearNamespacePayload {
            namespace: namespace.to_string(),
        };
        self.shared
            .send_ipc_command(IpcAction::ClearNamespace, &payload)
            .map_err(PluginError::HostError)?;
        Ok(())
    }

    fn chart_export_drawings(&self) -> Result<Value, PluginError> {
        let seq = self.next_handle();
        let rel = format!("drawings/dump_{seq}.json");
        let dump_path = {
            let guard = self.shared.mailbox.lock().unwrap();
            let Some(mb) = guard.as_ref() else {
                return Ok(json!([]));
            };
            let _ = std::fs::create_dir_all(mb.drawings_dir());
            mb.root().join(&rel)
        };

        self.shared
            .send_ipc_command(
                IpcAction::ExportDrawings,
                &ExportDrawingsPayload {
                    dump_file: rel,
                    seq: Some(seq),
                },
            )
            .map_err(PluginError::HostError)?;

        // Wait up to ~2000 ms for MT5 to write the dump file (falls back cleanly to [] if offline)
        let deadline = Instant::now() + Duration::from_millis(2000);
        loop {
            if dump_path.is_file() {
                if let Ok(bytes) = std::fs::read(&dump_path) {
                    if let Ok(val) = serde_json::from_slice::<Value>(&bytes) {
                        let raw_arr = match val {
                            Value::Array(arr) => arr,
                            Value::Object(ref obj) => obj
                                .get("drawings")
                                .and_then(|d| d.as_array())
                                .cloned()
                                .unwrap_or_default(),
                            _ => Vec::new(),
                        };
                        let normalized: Vec<Value> = raw_arr
                            .into_iter()
                            .map(normalize_drawing_object)
                            .collect();
                        return Ok(Value::Array(normalized));
                    }
                }
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        Ok(json!([]))
    }

    fn chart_import_drawings(&self, drawings: Value, replace_all: bool) -> Result<(), PluginError> {
        let raw_arr = match drawings {
            Value::Array(arr) => arr,
            Value::Object(ref obj) => obj
                .get("drawings")
                .and_then(|d| d.as_array())
                .cloned()
                .ok_or_else(|| {
                    PluginError::HostError("chart_import_drawings expects drawings array".into())
                })?,
            Value::Null => Vec::new(),
            _ => {
                return Err(PluginError::HostError(
                    "chart_import_drawings expects ExportedDrawing[] or { drawings: [...] }".into(),
                ));
            }
        };

        let normalized: Vec<Value> = raw_arr
            .into_iter()
            .map(normalize_drawing_object)
            .collect();
        let envelope = json!({
            "protocol": 1,
            "drawings": normalized,
        });

        let seq = self.next_handle();
        let rel = format!("drawings/import_{seq}.json");
        {
            let guard = self.shared.mailbox.lock().unwrap();
            let Some(mb) = guard.as_ref() else {
                return Ok(());
            };
            let _ = std::fs::create_dir_all(mb.drawings_dir());
            let target = mb.root().join(&rel);
            let bytes = serde_json::to_vec(&envelope)
                .map_err(|e| PluginError::HostError(e.to_string()))?;
            atomic_write_bytes(&target, &bytes)
                .map_err(|e| PluginError::HostError(e.to_string()))?;
        }
        self.shared
            .send_ipc_command(
                IpcAction::ImportDrawings,
                &ImportDrawingsPayload {
                    dump_file: rel,
                    replace_all,
                },
            )
            .map_err(PluginError::HostError)?;
        Ok(())
    }

    fn chart_save_template(&self, chart_tf: &str) -> Result<Vec<u8>, PluginError> {
        let seq = self.next_handle();
        let rel = format!("templates/save_{seq}.tpl");
        let (chart_id, tpl_path) = {
            let guard = self.shared.mailbox.lock().unwrap();
            let Some(mb) = guard.as_ref() else {
                return Ok(Vec::new());
            };
            let cid = mb
                .last_heartbeat()
                .and_then(|h| h.chart_ids.first().copied())
                .unwrap_or(0);
            (cid, mb.root().join(&rel))
        };

        let _ = chart_tf;
        self.shared
            .send_ipc_command(
                IpcAction::SaveTemplate,
                &SaveTemplatePayload {
                    chart_id,
                    tpl_file: rel,
                },
            )
            .map_err(PluginError::HostError)?;

        for _ in 0..20 {
            if tpl_path.is_file() {
                if let Ok(bytes) = std::fs::read(&tpl_path) {
                    return Ok(bytes);
                }
            }
            std::thread::sleep(Duration::from_millis(15));
        }

        Ok(Vec::new())
    }

    fn chart_apply_template(&self, chart_tf: &str, bytes: &[u8]) -> Result<(), PluginError> {
        let seq = self.next_handle();
        let rel = format!("templates/apply_{seq}.tpl");
        let chart_id = {
            let guard = self.shared.mailbox.lock().unwrap();
            let Some(mb) = guard.as_ref() else {
                return Ok(());
            };
            let target = mb.root().join(&rel);
            atomic_write_bytes(&target, bytes)
                .map_err(|e| PluginError::HostError(e.to_string()))?;
            mb.last_heartbeat()
                .and_then(|h| h.chart_ids.first().copied())
                .unwrap_or(0)
        };
        let _ = chart_tf;
        self.shared
            .send_ipc_command(
                IpcAction::ApplyTemplate,
                &ApplyTemplatePayload {
                    chart_id,
                    tpl_file: rel,
                },
            )
            .map_err(PluginError::HostError)?;
        Ok(())
    }

    fn chart_screenshot(&self, chart_tf: &str, opts: Value) -> Result<String, PluginError> {
        let seq = self.next_handle();
        let rel = format!("screenshots/shot_{seq}.png");
        let (chart_id, out_path) = {
            let guard = self.shared.mailbox.lock().unwrap();
            let Some(mb) = guard.as_ref() else {
                return Err(PluginError::HostError(
                    "MT5 bridge mailbox is not connected".into(),
                ));
            };
            let _ = std::fs::create_dir_all(mb.root().join("screenshots"));
            let cid = mb
                .last_heartbeat()
                .and_then(|h| h.chart_ids.first().copied())
                .unwrap_or(0);
            (cid, mb.root().join(&rel))
        };
        let _ = chart_tf;
        let width = opts.get("width").and_then(|v| v.as_u64()).map(|w| w as u32);
        let height = opts.get("height").and_then(|v| v.as_u64()).map(|h| h as u32);

        self.shared
            .send_ipc_command(
                IpcAction::CaptureScreenshot,
                &CaptureScreenshotPayload {
                    chart_id,
                    out_file: rel,
                    width,
                    height,
                },
            )
            .map_err(PluginError::HostError)?;

        let deadline = Instant::now() + Duration::from_millis(2000);
        loop {
            if out_path.is_file() {
                if let Ok(bytes) = std::fs::read(&out_path) {
                    if bytes.starts_with(PNG_MAGIC) {
                        let b64 = encode_base64(&bytes);
                        return Ok(format!("data:image/png;base64,{b64}"));
                    }
                }
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        Err(PluginError::HostError(format!(
            "timed out waiting for PNG screenshot at {}",
            out_path.display()
        )))
    }

    fn kernel_register_data_provider(
        &self,
        _plugin_id: &str,
        plan: Value,
    ) -> Result<u64, PluginError> {
        let raw_desc: StitchPlanDescriptor = serde_json::from_value(plan)
            .map_err(|e| PluginError::HostError(format!("invalid StitchPlanDescriptor: {e}")))?;

        let mut resolved_segments = Vec::with_capacity(raw_desc.segments.len());
        for seg in raw_desc.segments {
            let resolved_tok = self.resolve_read_token(&seg.file_token)?;
            resolved_segments.push(StitchSegmentDescriptor {
                file_token: resolved_tok,
                from_day: seg.from_day,
                to_day: seg.to_day,
                digits: seg.digits,
            });
        }
        let resolved_desc = StitchPlanDescriptor {
            symbol: raw_desc.symbol,
            digits: raw_desc.digits,
            segments: resolved_segments,
        };

        let stitched = StitchedDataProvider::from_descriptor(&resolved_desc, &self.shared.fs_tokens)
            .map_err(|e| PluginError::HostError(e.to_string()))?;
        let sym = stitched.symbol().to_string();
        let digits = stitched.digits();
        let provider_arc: Arc<dyn DataProvider> = Arc::new(stitched);

        {
            let mut r = self.shared.replay.lock().unwrap();
            r.open_source(provider_arc)
                .map_err(|e| PluginError::HostError(e.to_string()))?;
        }

        let handle = self.next_handle();
        *self.shared.active_provider_handle.lock().unwrap() = Some(handle);
        let _ = self.shared.notify_mt5_init_symbol(&sym, digits);
        self.shared
            .plugin_sync_dirty
            .store(true, Ordering::Release);
        self.shared.emit_snapshot_if_due(true);
        Ok(handle)
    }

    fn kernel_unregister_data_provider(
        &self,
        _plugin_id: &str,
        handle: u64,
    ) -> Result<(), PluginError> {
        let mut guard = self.shared.active_provider_handle.lock().unwrap();
        if *guard == Some(handle) {
            *guard = None;
            self.shared.replay.lock().unwrap().close_source();
            self.shared.emit_snapshot_if_due(true);
        }
        Ok(())
    }

    fn kernel_register_time_projector(
        &self,
        _plugin_id: &str,
        proj: Value,
    ) -> Result<u64, PluginError> {
        let mode_id = proj
            .get("modeId")
            .or_else(|| proj.get("mode"))
            .and_then(|v| v.as_str())
            .unwrap_or("UTC");
        let iana_zone = proj.get("ianaZone").and_then(|v| v.as_str());
        let extra_mins = proj
            .get("extraOffsetMinutes")
            .and_then(|v| v.as_i64())
            .unwrap_or(0) as i32;
        let fixed_mins = proj
            .get("fixedOffsetMinutes")
            .and_then(|v| v.as_i64())
            .unwrap_or(0) as i16;

        let projector: Arc<dyn TimeProjector> = match mode_id {
            "NY_CLOSE_EET" => Arc::new(
                TzModeTimeProjector::new(TzMode::NyCloseEet)
                    .map_err(|e| PluginError::HostError(e.to_string()))?,
            ),
            "AMERICA_NEW_YORK" => Arc::new(
                TzModeTimeProjector::new(TzMode::AmericaNewYork)
                    .map_err(|e| PluginError::HostError(e.to_string()))?,
            ),
            "EUROPE_LONDON" => Arc::new(
                TzModeTimeProjector::new(TzMode::EuropeLondon)
                    .map_err(|e| PluginError::HostError(e.to_string()))?,
            ),
            "ASIA_TOKYO" => Arc::new(
                TzModeTimeProjector::new(TzMode::AsiaTokyo)
                    .map_err(|e| PluginError::HostError(e.to_string()))?,
            ),
            "UTC" if iana_zone.is_none() && extra_mins == 0 => Arc::new(UtcTimeProjector),
            "CUSTOM_OFFSET" if iana_zone.is_none() => Arc::new(
                TzModeTimeProjector::new(TzMode::CustomOffset(fixed_mins))
                    .map_err(|e| PluginError::HostError(e.to_string()))?,
            ),
            _ => Arc::new(
                IanaTimeProjector::new(mode_id, iana_zone, extra_mins)
                    .map_err(|e| PluginError::HostError(e.to_string()))?,
            ),
        };

        {
            let mut r = self.shared.replay.lock().unwrap();
            r.set_time_projector(projector);
        }
        let updated_settings = {
            let mut s = self.shared.settings.lock().unwrap();
            s.tz_mode = mode_id.to_string();
            if mode_id == "CUSTOM_OFFSET" {
                s.custom_tz_offset_minutes = fixed_mins;
            }
            s.clone()
        };
        self.shared.save_app_settings();
        self.shared.emit_json("settings:changed", json!(updated_settings));
        self.shared.logger.log(
            "INFO",
            "tz",
            format!("Plugin registered timezone projector: {mode_id} (fixed={fixed_mins}m, extra={extra_mins}m)"),
            None,
        );
        let handle = self.next_handle();
        *self.shared.active_projector_handle.lock().unwrap() = Some(handle);
        self.shared.emit_snapshot_if_due(true);
        Ok(handle)
    }

    fn kernel_unregister_time_projector(
        &self,
        _plugin_id: &str,
        handle: u64,
    ) -> Result<(), PluginError> {
        let mut guard = self.shared.active_projector_handle.lock().unwrap();
        if *guard == Some(handle) {
            *guard = None;
            let mut r = self.shared.replay.lock().unwrap();
            r.set_time_projector(Arc::new(UtcTimeProjector));
            drop(r);
            self.shared.emit_snapshot_if_due(true);
        }
        Ok(())
    }

    fn ui_render(&self, plugin_id: &str, widget_id: &str, spec: Value) -> Result<(), PluginError> {
        if plugin_id == "quick-journal" && widget_id == "journal-rail" {
            let level = spec
                .get("text")
                .and_then(|v| v.as_str())
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
                .and_then(|v| v.get("level").and_then(|l| l.as_u64()))
                .unwrap_or(0);
            self.shared
                .capslock_guard
                .journal_ready_for_enter
                .store(level == 3, Ordering::Release);
        }
        self.shared
            .widgets
            .lock()
            .unwrap()
            .insert((plugin_id.to_string(), widget_id.to_string()), spec.clone());
        let slot = self.shared.find_widget_slot(plugin_id, widget_id);

        self.shared.emit_json(
            "plugin:slot_update",
            json!({
                "pluginId": plugin_id,
                "widgetId": widget_id,
                "slot": slot,
                "spec": spec,
            }),
        );
        Ok(())
    }

    fn ui_remove_widget(&self, plugin_id: &str, widget_id: &str) -> Result<(), PluginError> {
        if plugin_id == "quick-journal" && widget_id == "journal-rail" {
            self.shared
                .capslock_guard
                .journal_ready_for_enter
                .store(false, Ordering::Release);
        }
        self.shared
            .widgets
            .lock()
            .unwrap()
            .remove(&(plugin_id.to_string(), widget_id.to_string()));
        let slot = self.shared.find_widget_slot(plugin_id, widget_id);
        self.shared.emit_json(
            "plugin:slot_update",
            json!({
                "pluginId": plugin_id,
                "widgetId": widget_id,
                "slot": slot,
                "spec": Value::Null,
            }),
        );
        Ok(())
    }

    fn ui_post(&self, plugin_id: &str, widget_id: &str, message: Value) -> Result<(), PluginError> {
        if message.get("type").and_then(|v| v.as_str()) == Some("cr:focus") {
            let slot = self.shared.find_widget_slot(plugin_id, widget_id);
            self.shared.emit_json(
                "ui:focus_widget",
                json!({
                    "pluginId": plugin_id,
                    "widgetId": widget_id,
                    "slot": slot,
                }),
            );
            return Ok(());
        }
        self.shared.emit_json(
            "plugin:iframe_msg",
            json!({
                "pluginId": plugin_id,
                "widgetId": widget_id,
                "message": message,
            }),
        );
        Ok(())
    }

    fn register_command(&self, plugin_id: &str, command_id: &str) -> Result<(), PluginError> {
        self.shared
            .registered_commands
            .lock()
            .unwrap()
            .insert(command_id.to_string(), plugin_id.to_string());
        Ok(())
    }

    fn unregister_command(&self, plugin_id: &str, command_id: &str) -> Result<(), PluginError> {
        let mut cmds = self.shared.registered_commands.lock().unwrap();
        if cmds.get(command_id).is_some_and(|p| p == plugin_id) {
            cmds.remove(command_id);
        }
        Ok(())
    }

    fn show_notice(&self, plugin_id: &str, text: &str) {
        self.shared.emit_json(
            "toast:notice",
            json!({
                "pluginId": plugin_id,
                "text": text,
            }),
        );
    }

    fn storage_get(&self, plugin_id: &str, key: &str) -> Result<Option<Value>, PluginError> {
        let path = self.storage_file_path(plugin_id, key, "json")?;
        if !path.is_file() {
            return Ok(None);
        }
        let bytes = std::fs::read(&path).map_err(|e| PluginError::Io(e.to_string()))?;
        let val: Value =
            serde_json::from_slice(&bytes).map_err(|e| PluginError::HostError(e.to_string()))?;
        Ok(Some(val))
    }

    fn storage_set(&self, plugin_id: &str, key: &str, value: Value) -> Result<(), PluginError> {
        let path = self.storage_file_path(plugin_id, key, "json")?;
        let bytes =
            serde_json::to_vec(&value).map_err(|e| PluginError::HostError(e.to_string()))?;
        atomic_write_path(&path, &bytes).map_err(|e| PluginError::Io(e.to_string()))?;
        if key == "bridgeBindings" && !self.shared.suppress_hotkey_sync.load(Ordering::SeqCst) {
            let disabled = self
                .shared
                .disabled_plugins
                .lock()
                .unwrap()
                .contains(plugin_id);
            if !disabled {
                self.shared
                    .active_plugins
                    .lock()
                    .unwrap()
                    .insert(plugin_id.to_string());
                let _ = self.shared.sync_hotkeys_from_active_set();
            }
        }
        Ok(())
    }

    fn storage_get_bytes(&self, plugin_id: &str, key: &str) -> Result<Option<Vec<u8>>, PluginError> {
        let path = self.storage_file_path(plugin_id, key, "bin")?;
        if !path.is_file() {
            return Ok(None);
        }
        let bytes = std::fs::read(&path).map_err(|e| PluginError::Io(e.to_string()))?;
        Ok(Some(bytes))
    }

    fn storage_set_bytes(&self, plugin_id: &str, key: &str, bytes: &[u8]) -> Result<(), PluginError> {
        let path = self.storage_file_path(plugin_id, key, "bin")?;
        atomic_write_path(&path, bytes).map_err(|e| PluginError::Io(e.to_string()))
    }

    fn fs_pick_open(&self, _plugin_id: &str, filters: Value) -> Result<Option<String>, PluginError> {
        let parsed: Vec<FileFilterSpec> = serde_json::from_value(filters).unwrap_or_default();
        let dialog = self.shared.dialog.lock().unwrap().clone();
        let Some(path) = dialog.pick_open(None, &parsed) else {
            return Ok(None);
        };
        let token = self.shared.fs_tokens.register_read_file(path);
        self.shared.save_fs_grants();
        Ok(Some(token))
    }

    fn fs_pick_save(
        &self,
        _plugin_id: &str,
        default_name: &str,
        filters: Value,
    ) -> Result<Option<String>, PluginError> {
        let parsed: Vec<FileFilterSpec> = serde_json::from_value(filters).unwrap_or_default();
        let dialog = self.shared.dialog.lock().unwrap().clone();
        let def = if default_name.is_empty() {
            None
        } else {
            Some(default_name)
        };
        let Some(path) = dialog.pick_save(None, def, &parsed) else {
            return Ok(None);
        };
        let token = self.shared.fs_tokens.register_write_file(path);
        self.shared.save_fs_grants();
        Ok(Some(token))
    }

    fn fs_pick_folder(&self, _plugin_id: &str) -> Result<Option<String>, PluginError> {
        let dialog = self.shared.dialog.lock().unwrap().clone();
        let Some(path) = dialog.pick_folder(None) else {
            return Ok(None);
        };
        let token = self.shared.fs_tokens.register_dir(path);
        self.shared.save_fs_grants();
        Ok(Some(token))
    }

    fn fs_list_dir(
        &self,
        _plugin_id: &str,
        dir_token: &str,
        opts: Value,
    ) -> Result<Vec<DirEntryInfo>, PluginError> {
        let recursive = opts
            .get("recursive")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let ext = opts.get("extension").and_then(|v| v.as_str());
        let entries = self
            .shared
            .fs_tokens
            .list_dir(dir_token, recursive, ext)
            .map_err(|e| PluginError::HostError(e.to_string()))?;
        Ok(entries
            .into_iter()
            .map(|e| DirEntryInfo {
                name: e.name,
                is_dir: e.is_dir,
                size: e.size,
            })
            .collect())
    }

    fn fs_read_picked(&self, _plugin_id: &str, file_token: &str) -> Result<Vec<u8>, PluginError> {
        let tok = self.resolve_read_token(file_token)?;
        self.shared
            .fs_tokens
            .read_picked(&tok)
            .map_err(|e| PluginError::HostError(e.to_string()))
    }

    fn fs_read_slice(
        &self,
        _plugin_id: &str,
        file_token: &str,
        offset: u64,
        len: usize,
    ) -> Result<Vec<u8>, PluginError> {
        let tok = self.resolve_read_token(file_token)?;
        self.shared
            .fs_tokens
            .read_slice(&tok, offset, len)
            .map_err(|e| PluginError::HostError(e.to_string()))
    }

    fn fs_write_atomic(
        &self,
        _plugin_id: &str,
        file_token: &str,
        bytes: &[u8],
    ) -> Result<(), PluginError> {
        self.shared
            .fs_tokens
            .write_atomic(file_token, bytes)
            .map_err(|e| PluginError::HostError(e.to_string()))?;
        self.shared.emit_json(
            "session:saved",
            json!({
                "ts_utc_ms": now_utc_ms(),
                "ok": true,
            }),
        );
        Ok(())
    }

    fn fs_write_atomic_in_dir(
        &self,
        _plugin_id: &str,
        dir_token: &str,
        rel_path: &str,
        bytes: &[u8],
    ) -> Result<(), PluginError> {
        self.shared
            .fs_tokens
            .write_atomic_in_dir(dir_token, rel_path, bytes)
            .map_err(|e| PluginError::HostError(e.to_string()))?;
        self.shared.emit_json(
            "session:saved",
            json!({
                "ts_utc_ms": now_utc_ms(),
                "ok": true,
            }),
        );
        Ok(())
    }

    fn fs_read_in_dir(
        &self,
        _plugin_id: &str,
        dir_token: &str,
        rel_path: &str,
    ) -> Result<Vec<u8>, PluginError> {
        self.shared
            .fs_tokens
            .read_in_dir(dir_token, rel_path)
            .map_err(|e| PluginError::HostError(e.to_string()))
    }

    fn fs_copy_in_dir(
        &self,
        _plugin_id: &str,
        dir_token: &str,
        src_rel: &str,
        dst_rel: &str,
    ) -> Result<(), PluginError> {
        self.shared
            .fs_tokens
            .copy_in_dir(dir_token, src_rel, dst_rel)
            .map_err(|e| PluginError::HostError(e.to_string()))
    }

    fn fs_remove_in_dir(
        &self,
        _plugin_id: &str,
        dir_token: &str,
        rel_path: &str,
    ) -> Result<(), PluginError> {
        self.shared
            .fs_tokens
            .remove_in_dir(dir_token, rel_path)
            .map_err(|e| PluginError::HostError(e.to_string()))
    }

    fn fs_stat(&self, _plugin_id: &str, token: &str) -> Result<FsStat, PluginError> {
        let st = self
            .shared
            .fs_tokens
            .stat(token)
            .map_err(|e| PluginError::HostError(e.to_string()))?;
        Ok(FsStat {
            name: st.name,
            size: st.size,
            is_dir: st.is_dir,
        })
    }

    // Kernel v3: Sibling Windows
    fn window_create(&self, plugin_id: &str, spec: Value) -> Result<String, PluginError> {
        let app = self
            .shared
            .app_handle
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| PluginError::HostError("app handle unavailable".into()))?;
        self.shared
            .windows_mgr
            .create_plugin_window(&app, plugin_id, spec)
            .map_err(PluginError::HostError)
    }

    fn window_update(&self, plugin_id: &str, win_id: &str, patch: Value) -> Result<(), PluginError> {
        if let Some(app) = self.shared.app_handle.lock().unwrap().clone() {
            let _ = self
                .shared
                .windows_mgr
                .update_plugin_window(&app, plugin_id, win_id, patch);
        }
        Ok(())
    }

    fn window_post(&self, plugin_id: &str, win_id: &str, message: Value) -> Result<(), PluginError> {
        if let Some(app) = self.shared.app_handle.lock().unwrap().clone() {
            self.shared
                .windows_mgr
                .post_to_window(&app, plugin_id, win_id, message);
        }
        Ok(())
    }

    fn window_close(&self, plugin_id: &str, win_id: &str) -> Result<(), PluginError> {
        if let Some(app) = self.shared.app_handle.lock().unwrap().clone() {
            self.shared
                .windows_mgr
                .close_plugin_window(&app, plugin_id, win_id);
        }
        Ok(())
    }

    fn window_close_all_for_plugin(&self, plugin_id: &str) {
        if let Some(app) = self.shared.app_handle.lock().unwrap().clone() {
            self.shared.windows_mgr.close_all_for_plugin(&app, plugin_id);
        }
    }

    // Kernel v3: Dynamic Hotkeys
    fn hotkey_register(&self, plugin_id: &str, spec: Value) -> Result<(), PluginError> {
        let action_id = spec
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| PluginError::HostError("hotkey.register requires 'id'".into()))?
            .to_string();
        let entry = crate::state::DynamicHotkeyEntry {
            plugin_id: plugin_id.to_string(),
            action_id: action_id.clone(),
            label: spec
                .get("label")
                .and_then(|v| v.as_str())
                .unwrap_or(&action_id)
                .to_string(),
            group: spec
                .get("group")
                .and_then(|v| v.as_str())
                .unwrap_or(plugin_id)
                .to_string(),
            key: spec
                .get("defaultKey")
                .or_else(|| spec.get("key"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            allow_in_collapsed: spec
                .get("allowInCollapsed")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
        };
        self.shared
            .dynamic_hotkeys
            .lock()
            .unwrap()
            .insert(action_id, entry);
        if !self.shared.suppress_hotkey_sync.load(Ordering::SeqCst) {
            let _ = self.shared.sync_hotkeys_from_active_set();
            self.shared.emit_json("hotkeys:changed", json!({}));
        }
        Ok(())
    }

    fn hotkey_unregister(&self, plugin_id: &str, action_id: &str) -> Result<(), PluginError> {
        let mut hk = self.shared.dynamic_hotkeys.lock().unwrap();
        if hk
            .get(action_id)
            .is_some_and(|e| e.plugin_id == plugin_id)
        {
            hk.remove(action_id);
        }
        drop(hk);
        if !self.shared.suppress_hotkey_sync.load(Ordering::SeqCst) {
            let _ = self.shared.sync_hotkeys_from_active_set();
            self.shared.emit_json("hotkeys:changed", json!({}));
        }
        Ok(())
    }

    fn hotkey_list(&self) -> Result<Value, PluginError> {
        let hk = self.shared.dynamic_hotkeys.lock().unwrap();
        let mut list: Vec<&crate::state::DynamicHotkeyEntry> = hk.values().collect();
        list.sort_by(|a, b| a.group.cmp(&b.group).then_with(|| a.action_id.cmp(&b.action_id)));
        serde_json::to_value(list).map_err(|e| PluginError::HostError(e.to_string()))
    }

    fn hotkey_unregister_all_for_plugin(&self, plugin_id: &str) {
        self.shared
            .dynamic_hotkeys
            .lock()
            .unwrap()
            .retain(|_, v| v.plugin_id != plugin_id);
        if !self.shared.suppress_hotkey_sync.load(Ordering::SeqCst) {
            let _ = self.shared.sync_hotkeys_from_active_set();
        }
    }

    // Kernel v3: Save-Centric Workspace
    fn workspace_info(&self) -> Result<Value, PluginError> {
        let status = self.shared.workspace.lock().unwrap().status();
        serde_json::to_value(status).map_err(|e| PluginError::HostError(e.to_string()))
    }

    fn workspace_write_save_file(
        &self,
        _plugin_id: &str,
        rel_path: &str,
        bytes: &[u8],
    ) -> Result<(), PluginError> {
        self.shared
            .workspace
            .lock()
            .unwrap()
            .write_save_file(rel_path, bytes)
            .map(|_| ())
            .map_err(PluginError::HostError)
    }

    fn workspace_read_save_file(
        &self,
        _plugin_id: &str,
        rel_path: &str,
    ) -> Result<Option<Vec<u8>>, PluginError> {
        self.shared
            .workspace
            .lock()
            .unwrap()
            .read_save_file(rel_path)
            .map_err(PluginError::HostError)
    }

    fn workspace_save_snapshot_png(
        &self,
        _plugin_id: &str,
        name: &str,
        bytes: &[u8],
    ) -> Result<String, PluginError> {
        let (path, status_opt) = {
            let mut ws = self.shared.workspace.lock().unwrap();
            let had_active = ws.active_save.is_some();
            let p = ws
                .save_snapshot_png(name, bytes)
                .map_err(PluginError::HostError)?;
            let status_opt = if !had_active && ws.active_save.is_some() {
                Some(ws.status())
            } else {
                None
            };
            (p, status_opt)
        };
        if let Some(status) = status_opt {
            self.shared.emit_json("workspace:changed", json!(status));
        }
        Ok(path)
    }

    // Kernel v3: Sandboxed DB (`db:own`)
    fn db_get(&self, plugin_id: &str, table: &str, key: &str) -> Result<Option<Value>, PluginError> {
        crate::db_store::db_get(&self.shared.storage_dir, plugin_id, table, key)
            .map_err(PluginError::HostError)
    }

    fn db_set(&self, plugin_id: &str, table: &str, key: &str, val: Value) -> Result<(), PluginError> {
        crate::db_store::db_set(&self.shared.storage_dir, plugin_id, table, key, val)
            .map_err(PluginError::HostError)
    }

    fn db_delete(&self, plugin_id: &str, table: &str, key: &str) -> Result<(), PluginError> {
        crate::db_store::db_delete(&self.shared.storage_dir, plugin_id, table, key)
            .map_err(PluginError::HostError)
    }

    fn db_query_prefix(
        &self,
        plugin_id: &str,
        table: &str,
        prefix: &str,
    ) -> Result<Vec<Value>, PluginError> {
        crate::db_store::db_query_prefix(&self.shared.storage_dir, plugin_id, table, prefix)
            .map_err(PluginError::HostError)
    }

    // Kernel v3: Event Trace
    fn trace_span_record(&self, plugin_id: &str, span: Value) {
        let event = span
            .get("event")
            .and_then(|v| v.as_str())
            .unwrap_or("plugin.span");
        let payload = span.get("payload").cloned();
        self.shared.logger.span(
            "TRACE",
            "plugin",
            Some(plugin_id),
            event,
            None,
            None,
            None,
            payload,
            None,
        );
    }
}
