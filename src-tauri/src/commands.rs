use std::fs;
use std::path::{Path, PathBuf};

use cleanreplay_core::seams::safe_join_relative;
use cleanreplay_core::{ReplaySnapshot, SeekOpts, SpeedMode, TickCursor};
use cleanreplay_plugins::hooks::canonical;
use cleanreplay_plugins::hooks::InterceptOutcome;
use cleanreplay_plugins::inspector::{PluginInspectorSnapshot, ReloadReport};
use cleanreplay_plugins::manifest::PluginManifest;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{LogicalPosition, LogicalSize, State, WebviewWindow};

use crate::state::{
    mt5_symbol_name, AppSettings, AppState, BridgeStatusDto, DrawerLayout, FileFilterSpec,
    PickedPathDto, PluginSummaryDto, WindowMode,
};
use crate::trace::TraceSpan;
use crate::win32_anchor::{apply_window_anchor, clamp_rect_to_monitors, AnchorResult, ScreenRect};
use crate::workspace::{SavePluginsConfig, WorkspaceBackupEntry, WorkspaceSaveSummary, WorkspaceStatusDto};
use crate::plugin_pkg::{
    cache_plugin_icon, commit_update, download_https_to_file, fetch_descriptor,
    inspect_mtdplug_manifest, is_high_risk_permission, parse_strict_https_url, rollback_update,
    stage_and_swap_mtdplug, stage_and_swap_mtdplug_ex, validate_sha256_hex, RemoteInstallPreview,
    MAX_PACKAGE_BYTES,
};
use cleanreplay_plugins::inspector::MemoryGovernorSnapshot;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowModeResult {
    pub mode: WindowMode,
    pub width: i32,
    pub height: i32,
    pub x: i32,
    pub y: i32,
    pub collapsed: bool,
    pub drawer_layout: DrawerLayout,
    pub anchored: bool,
    pub topmost: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopmostResult {
    pub topmost: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalCtfEntry {
    pub path: String,
    pub file_name: String,
    pub symbol: String,
    pub digits: u8,
    pub start_day: u32,
    pub end_day: u32,
    pub start_date: String,
    pub end_date: String,
    pub size_mb: f64,
}

fn days_to_iso(days: u32) -> String {
    // Howard Hinnant civil_from_days algorithm (exact Gregorian, UTC)
    let z = i64::from(days) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

fn iso_to_days(iso: &str) -> Option<u32> {
    let parts: Vec<&str> = iso.trim().split('-').collect();
    if parts.len() != 3 {
        return None;
    }
    let y: i32 = parts[0].parse().ok()?;
    let m: u32 = parts[1].parse().ok()?;
    let d: u32 = parts[2].parse().ok()?;
    let date = chrono::NaiveDate::from_ymd_opt(y, m, d)?;
    let epoch = chrono::NaiveDate::from_ymd_opt(1970, 1, 1)?;
    u32::try_from(date.signed_duration_since(epoch).num_days()).ok()
}

fn infer_ctf_symbol(file_name: &str) -> String {
    let mut s = file_name
        .trim_end_matches(".ctf")
        .trim_end_matches(".CTF")
        .to_string();
    if let Some(stripped) = s.strip_prefix("sim_ticks_") {
        s = stripped.to_string();
    }
    s.to_uppercase()
}

fn collect_ctf_files_shallow(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    if depth == 0 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_ctf_files_shallow(&p, depth - 1, out);
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("ctf"))
        {
            out.push(p);
        }
    }
}

/// Scans common & remembered local folders for `.ctf` historical data headers (`< 1 ms` per file).
#[tauri::command]
pub fn replay_scan_local_ctfs(
    state: State<'_, AppState>,
    extra_dir: Option<String>,
) -> Vec<LocalCtfEntry> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(ed) = extra_dir.filter(|s| !s.trim().is_empty()) {
        roots.push(PathBuf::from(ed));
    }
    {
        let s = state.shared.settings.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref d) = s.last_ctf_dir.as_ref().filter(|x| !x.trim().is_empty()) {
            roots.push(PathBuf::from(d));
        }
        if let Some(ref p) = s.last_ctf_path.as_ref().filter(|x| !x.trim().is_empty()) {
            if let Some(parent) = Path::new(p).parent() {
                roots.push(parent.to_path_buf());
            }
        }
    }
    if let Some(env_dir) = std::env::var_os("MT5TD_CTF_DIR").filter(|s| !s.is_empty()) {
        roots.push(PathBuf::from(env_dir));
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let home_pb = PathBuf::from(home);
        roots.push(home_pb.join("Documents").join("MT5TickDesk"));
        roots.push(home_pb.join("Documents"));
        roots.push(home_pb.join("Downloads"));
        roots.push(home_pb.join("Desktop"));
    }

    let mut seen = std::collections::HashSet::new();
    let mut files = Vec::new();
    for root in roots {
        if root.exists() {
            collect_ctf_files_shallow(&root, 3, &mut files);
        }
    }

    let mut entries = Vec::new();
    for p in files {
        let key = p.to_string_lossy().to_lowercase();
        if !seen.insert(key) {
            continue;
        }
        let Ok(reader) = cleanreplay_core::ctf::CtfReader::open(&p) else {
            continue;
        };
        let hdr = reader.header();
        let file_name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("archive.ctf")
            .to_string();
        entries.push(LocalCtfEntry {
            path: p.to_string_lossy().to_string(),
            symbol: infer_ctf_symbol(&file_name),
            file_name,
            digits: hdr.digits,
            start_day: hdr.start_day,
            end_day: hdr.end_day,
            start_date: days_to_iso(hdr.start_day),
            end_date: days_to_iso(hdr.end_day),
            size_mb: (hdr.file_len as f64) / (1024.0 * 1024.0),
        });
    }

    entries.sort_by(|a, b| {
        a.symbol
            .cmp(&b.symbol)
            .then_with(|| a.start_day.cmp(&b.start_day))
    });
    entries
}

/// 1-click simulation startup workflow:
/// opens `.ctf`, initializes `RPL_<SYMBOL>`, injects historical warm-up ticks,
/// and opens the live native chart in MetaTrader 5 with `CleanReplayHelper` auto-attached.
#[tauri::command]
pub async fn replay_start_simulation(
    state: State<'_, AppState>,
    path: String,
    start_date: Option<String>,
    timeframe: Option<String>,
    warmup_days: Option<u32>,
    tz_mode: Option<String>,
    custom_tz_offset_minutes: Option<i16>,
    session_name: Option<String>,
    create_new_session: Option<bool>,
) -> Result<ReplaySnapshot, String> {
    let shared = state.shared.clone();
    // Apply timezone strictly before opening/seeking, failing loudly on invalid zone
    let resolved_tz = tz_mode
        .as_ref()
        .filter(|s| !s.trim().is_empty())
        .cloned();
    let resolved_off = custom_tz_offset_minutes.unwrap_or_else(|| {
        shared.settings.lock().unwrap_or_else(|e| e.into_inner()).custom_tz_offset_minutes
    });
    if let Some(ref tz) = resolved_tz {
        shared.apply_timezone(tz, resolved_off)?;
    }
    shared.logger.log(
        "INFO",
        "replay",
        format!(
            "Start simulation: path={} start={:?} tf={:?} warmup={:?} tz={:?}",
            path, start_date, timeframe, warmup_days, tz_mode
        ),
        None,
    );
    let sd_for_session = start_date.clone();
    let tf_for_settings = timeframe.clone();
    let path_for_settings = path.clone();
    let should_create_session = create_new_session.unwrap_or(true);
    tauri::async_runtime::spawn_blocking(move || {
        // Refresh bridge heartbeat once before opening so we don't hit a stale initial Disconnected race!
        {
            let mut mb_guard = shared.mailbox.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(mb) = mb_guard.as_mut() {
                let _ = mb.read_heartbeat();
                let st = mb.watchdog_status(crate::state::now_utc_ms());
                *shared.last_bridge_status.lock().unwrap_or_else(|e| e.into_inner()) = st;
            }
        }
        let snap = {
            let _io_guard = shared.replay_io_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut snap = shared.open_ctf_file_unlocked(Path::new(&path))?;
            if snap.start_day > snap.end_day {
                return Err("archive has invalid day bounds (start_day > end_day)".to_string());
            }
            let sym = snap
                .symbol
                .clone()
                .ok_or_else(|| "opened .ctf has no symbol".to_string())?;
            // Persist settings only AFTER archive opens and validates cleanly
            {
                let mut s = shared.settings.lock().unwrap_or_else(|e| e.into_inner());
                s.last_ctf_path = Some(path_for_settings.clone());
                if let Some(parent) = Path::new(&path_for_settings).parent() {
                    let pstr = parent.to_string_lossy().to_string();
                    if !pstr.trim().is_empty() {
                        s.last_ctf_dir = Some(pstr);
                    }
                }
                if let Some(ref tf) = tf_for_settings.clone().filter(|t| !t.trim().is_empty()) {
                    s.last_timeframe = tf.clone();
                }
                if let Some(wu) = warmup_days {
                    s.last_warmup_days = wu.min(60);
                }
                if let Some(ref sd) = sd_for_session.clone().filter(|d| !d.trim().is_empty()) {
                    s.last_start_date = Some(sd.clone());
                }
            }
            shared.save_app_settings();

            if should_create_session {
                let mut ws = shared.workspace.lock().unwrap_or_else(|e| e.into_inner());
                let summary = ws.create_unique_session(
                    session_name.as_deref(),
                    &sym,
                    sd_for_session.as_deref(),
                )?;
                let st = ws.status();
                drop(ws);
                shared.emit_json("workspace:changed", json!(st));
                shared.pending_kernel_events.lock().unwrap_or_else(|e| e.into_inner()).push_back((
                    "workspace.saveChanged".to_string(),
                    json!({ "activeSave": summary.name }),
                ));
                shared.logger.log(
                    "INFO",
                    "workspace",
                    format!("Created new session folder '{}'", summary.name),
                    Some(json!({ "path": summary.path })),
                );
            }
            shared
                .pending_on_session_open
                .store(true, std::sync::atomic::Ordering::Release);
            let tf = timeframe
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "M5".to_string());
            let requested_wu = warmup_days.unwrap_or(7).min(60);

            // Open and bring the RPL_<SYMBOL> chart to top IMMEDIATELY after init_symbol/reset_symbol,
            // BEFORE dispatching bulk warmup batches, so MT5 never hides behind a stale-epoch backlog.
            shared.send_ipc_command(
                cleanreplay_bridge::IpcAction::OpenChart,
                &cleanreplay_bridge::OpenChartPayload {
                    symbol: mt5_symbol_name(&sym),
                    timeframe: tf.clone(),
                    template_opt: None,
                },
            )?;

            if let Some(date_str) = start_date.filter(|s| !s.trim().is_empty()) {
                if let Some(target_day_raw) = iso_to_days(&date_str) {
                    let target_day = target_day_raw.clamp(snap.start_day, snap.end_day);
                    let target_date = chrono::NaiveDate::from_num_days_from_ce_opt(719_163 + target_day as i32)
                        .ok_or_else(|| format!("invalid target date '{date_str}'"))?;
                    // Ensure warmup=1 on Sunday/Monday still reaches Friday's trading candles instead of an empty weekend.
                    let effective_wu = if requested_wu > 0 && requested_wu <= 2 {
                        use chrono::Datelike;
                        let extra = match target_date.weekday() {
                            chrono::Weekday::Sun => 1,
                            chrono::Weekday::Mon => 2,
                            _ => 0,
                        };
                        (requested_wu + extra).min(60)
                    } else {
                        requested_wu
                    };
                    // Bug #2 fix: compute chart-TZ midnight (NOT UTC midnight!) via TimeProjector::day_utc_bounds
                    let (target_utc, warmup_start_utc) = {
                        let proj = shared.replay.lock().unwrap_or_else(|e| e.into_inner()).projector();
                        let (t_start, _) = proj
                            .day_utc_bounds(target_date)
                            .map_err(|e| e.to_string())?;
                        let wu_date = target_date - chrono::Duration::days(i64::from(effective_wu));
                        let (w_start, _) = proj
                            .day_utc_bounds(wu_date)
                            .unwrap_or((t_start - i64::from(effective_wu) * 86_400, t_start));
                        (t_start.max(0), w_start.max(i64::from(snap.start_day) * 86_400))
                    };

                    let has_mb = shared.mailbox.lock().unwrap_or_else(|e| e.into_inner()).is_some();
                    let bridge_ok = *shared.last_bridge_status.lock().unwrap_or_else(|e| e.into_inner())
                        == cleanreplay_bridge::BridgeStatus::Connected;
                    let mut r = shared.replay.lock().unwrap_or_else(|e| e.into_inner());
                    r.set_session_start_utc(Some(warmup_start_utc));
                    if !has_mb || bridge_ok {
                        let res = r
                            .seek_utc_with_warmup(
                                target_utc,
                                effective_wu,
                                SeekOpts {
                                    pause_after: true,
                                    bulk: true,
                                },
                            )
                            .map_err(|e| e.to_string())?;
                        snap = r.snapshot();
                        let bs = res.batches;
                        drop(r);
                        shared.dispatch_batches(&bs)?;
                    } else {
                        snap = r.snapshot();
                    }
                }
            }
            snap
        };
        shared
            .plugin_sync_dirty
            .store(true, std::sync::atomic::Ordering::Release);
        shared.emit_snapshot_if_due(true);
        Ok(snap)
    })
    .await
    .map_err(|e| format!("simulation task failed: {e}"))?
}

#[tauri::command]
pub fn replay_open_chart(state: State<'_, AppState>, timeframe: String) -> Result<(), String> {
    let sym = state
        .shared
        .replay
        .lock().unwrap_or_else(|e| e.into_inner())
        .snapshot()
        .symbol
        .ok_or_else(|| "no active replay symbol".to_string())?;
    state.shared.send_ipc_command(
        cleanreplay_bridge::IpcAction::OpenChart,
        &cleanreplay_bridge::OpenChartPayload {
            symbol: mt5_symbol_name(&sym),
            timeframe,
            template_opt: None,
        },
    )?;
    Ok(())
}

#[tauri::command]
pub async fn replay_inspect_ctf_profile(
    path: String,
) -> Result<cleanreplay_core::ctf::CtfProfile, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut reader = cleanreplay_core::ctf::CtfReader::open(&path).map_err(|e| e.to_string())?;
        reader.inspect_profile().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn replay_retry_failed_outbox(state: State<'_, AppState>) -> Result<usize, String> {
    state.shared.retry_failed_outbox()
}

#[tauri::command]
pub fn app_settings_update(
    state: State<'_, AppState>,
    patch: Value,
) -> Result<crate::state::AppSettings, String> {
    let mut changed_lang: Option<(String, String)> = None;
    let updated = {
        let mut s = state.shared.settings.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(lang) = patch.get("language").and_then(|v| v.as_str()) {
            let trimmed = lang.trim().to_ascii_lowercase();
            if cleanreplay_plugins::manifest::is_valid_locale_code(&trimmed) {
                let mut dir = match trimmed.split('-').next().unwrap_or("en") {
                    "fa" | "ar" | "he" | "ur" => "rtl",
                    _ => "ltr",
                };
                // Lock order matches state.rs::plugin_summaries: manifests -> disabled_plugins
                let manifests = state.shared.manifests.lock().unwrap_or_else(|e| e.into_inner());
                let disabled = state.shared.disabled_plugins.lock().unwrap_or_else(|e| e.into_inner());
                for (pid, m) in manifests.iter() {
                    if disabled.contains(pid) {
                        continue;
                    }
                    if let Some(loc) = m
                        .contributes
                        .locales
                        .iter()
                        .find(|l| l.code.eq_ignore_ascii_case(&trimmed))
                    {
                        dir = if loc.dir == "rtl" { "rtl" } else { "ltr" };
                        break;
                    }
                }
                s.language = trimmed.clone();
                changed_lang = Some((trimmed, dir.to_string()));
            }
        }
        if let Some(v) = patch.get("showBarModeToggle").and_then(|v| v.as_bool()) {
            s.show_bar_mode_toggle = v;
        }
        if let Some(v) = patch.get("barStepAtEnd").and_then(|v| v.as_bool()) {
            s.bar_step_at_end = v;
        }
        if let Some(v) = patch.get("dailySavesEnabled").and_then(|v| v.as_bool()) {
            s.daily_saves_enabled = v;
            state.shared.replay.lock().unwrap_or_else(|e| e.into_inner()).set_daily_saves_enabled(v);
        }
        if let Some(v) = patch.get("autoPauseEnabled").and_then(|v| v.as_bool()) {
            s.auto_pause_enabled = v;
        }
        if patch.get("autoPausePrice").is_some() {
            s.auto_pause_price = patch
                .get("autoPausePrice")
                .and_then(|v| v.as_f64())
                .filter(|n| n.is_finite() && *n > 0.0);
        }
        if patch.get("autoPauseUtcSec").is_some() {
            s.auto_pause_utc_sec = patch
                .get("autoPauseUtcSec")
                .and_then(|v| v.as_i64())
                .filter(|n| *n > 0);
        }
        if let Some(v) = patch.get("autoPauseOnHighNews").and_then(|v| v.as_bool()) {
            s.auto_pause_on_high_news = v;
        }
        if patch.get("lastCtfDir").is_some() {
            s.last_ctf_dir = patch
                .get("lastCtfDir")
                .and_then(|v| v.as_str())
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty());
        }
        if let Some(v) = patch.get("journalCompact").and_then(|v| v.as_bool()) {
            s.journal_compact = v;
        }
        if let Some(v) = patch.get("autoUpdateOfficialPlugins").and_then(|v| v.as_bool()) {
            s.auto_update_official_plugins = v;
        }
        if let Some(v) = patch.get("autoCheckUpdates").and_then(|v| v.as_bool()) {
            s.auto_check_updates = v;
        }
        if let Some(arr) = patch.get("pinnedPlugins").and_then(|v| v.as_array()) {
            s.pinned_plugins = arr
                .iter()
                .filter_map(|x| x.as_str())
                .filter(|id| cleanreplay_plugins::manifest::is_valid_plugin_id(id))
                .map(|id| id.to_string())
                .collect();
        }
        s.clone()
    };
    state.shared.save_app_settings();
    if let Some((lang, dir)) = changed_lang {
        state.kernel.set_language(&lang, &dir);
    }
    state.shared.emit_json("settings:changed", json!(updated));
    Ok(updated)
}

#[tauri::command]
pub fn replay_open_ctf(state: State<'_, AppState>, path: String) -> Result<ReplaySnapshot, String> {
    state.shared.open_ctf_file(Path::new(&path))
}

#[tauri::command]
pub fn replay_play_pause(state: State<'_, AppState>) -> Result<ReplaySnapshot, String> {
    let snap = {
        let mut r = state.shared.replay.lock().unwrap_or_else(|e| e.into_inner());
        match r.state() {
            cleanreplay_core::ReplayState::Playing => r.pause(),
            _ => {
                if state
                    .shared
                    .outbox_halted
                    .load(std::sync::atomic::Ordering::Acquire)
                {
                    return Err(
                        "Playback is halted on a failed MT5 batch. Retry or reset before pressing Play."
                            .to_string(),
                    );
                }
                r.play().map_err(|e| e.to_string())?;
                *state.shared.last_auto_pause_bid.lock().unwrap_or_else(|e| e.into_inner()) = r.snapshot().bid;
            }
        }
        r.snapshot()
    };
    state.shared.emit_snapshot_if_due(true);
    Ok(snap)
}

#[tauri::command]
pub fn replay_step(
    state: State<'_, AppState>,
    ticks: Option<u32>,
    bars: Option<u32>,
    tf_seconds: Option<u32>,
    bar_end: Option<bool>,
) -> Result<ReplaySnapshot, String> {
    if state
        .shared
        .outbox_halted
        .load(std::sync::atomic::Ordering::Acquire)
    {
        return Err(
            "Playback is halted on a failed MT5 batch. Retry or reset before stepping.".to_string(),
        );
    }
    let at_bar_end = bar_end.unwrap_or_else(|| state.shared.settings.lock().unwrap_or_else(|e| e.into_inner()).bar_step_at_end);
    if bars == Some(0) || (bars.is_none() && ticks == Some(0)) {
        return Ok(state.shared.replay.lock().unwrap_or_else(|e| e.into_inner()).snapshot());
    }
    let snap = {
        let _io_guard = state.shared.replay_io_lock.lock().unwrap_or_else(|e| e.into_inner());
        let (batches, snap) = {
            let mut r = state.shared.replay.lock().unwrap_or_else(|e| e.into_inner());
            let batches = if let Some(b) = bars {
                r.step_bars_mode(b, tf_seconds.unwrap_or(60), at_bar_end)
                    .map_err(|e| e.to_string())?
            } else {
                r.step_ticks(ticks.unwrap_or(1))
                    .map_err(|e| e.to_string())?
            };
            (batches, r.snapshot())
        };
        if let Err((failing_seq, err)) = state.shared.dispatch_batches_detailed(&batches) {
            let cnt = batches
                .iter()
                .find(|b| b.batch_seq == failing_seq)
                .map(|b| b.ticks.len())
                .unwrap_or(0);
            state
                .shared
                .record_outbox_failure_and_pause(failing_seq, cnt, 3, err.clone());
            return Err(err);
        }
        state.shared.record_step_extremes(&batches, &snap);
        snap
    };
    state
        .shared
        .plugin_sync_dirty
        .store(true, std::sync::atomic::Ordering::Release);
    state.shared.emit_snapshot_if_due(true);
    Ok(snap)
}

#[tauri::command]
pub fn replay_set_speed(state: State<'_, AppState>, speed: f64) -> Result<ReplaySnapshot, String> {
    let snap = {
        let mut r = state.shared.replay.lock().unwrap_or_else(|e| e.into_inner());
        r.set_speed(speed).map_err(|e| e.to_string())?;
        r.snapshot()
    };
    state.shared.emit_snapshot_if_due(true);
    Ok(snap)
}

#[tauri::command]
pub fn replay_set_speed_mode(
    state: State<'_, AppState>,
    mode: String,
    value: f64,
) -> Result<ReplaySnapshot, String> {
    let speed_mode = match mode.trim().to_ascii_lowercase().as_str() {
        "ticks" | "tick" => SpeedMode::Ticks(value),
        "time" | "sec" => SpeedMode::Time(value),
        other => return Err(format!("invalid speed mode: '{other}' (expected 'time' or 'ticks')")),
    };
    let snap = {
        let mut r = state.shared.replay.lock().unwrap_or_else(|e| e.into_inner());
        r.set_speed_mode(speed_mode).map_err(|e| e.to_string())?;
        r.snapshot()
    };
    state.shared.emit_snapshot_if_due(true);
    Ok(snap)
}

#[tauri::command]
pub fn replay_seek_utc(
    state: State<'_, AppState>,
    utc_sec: i64,
    pause_after: Option<bool>,
    bulk: Option<bool>,
) -> Result<ReplaySnapshot, String> {
    let seek_opts = SeekOpts {
        pause_after: pause_after.unwrap_or(true),
        bulk: bulk.unwrap_or(true),
    };

    let (from_utc_sec, symbol) = {
        let r = state.shared.replay.lock().unwrap_or_else(|e| e.into_inner());
        let snap = r.snapshot();
        (snap.utc_sec, snap.symbol)
    };

    let intercept_ctx = json!({
        "from_utc_sec": from_utc_sec,
        "target_utc_sec": utc_sec,
        "opts": {
            "pauseAfter": seek_opts.pause_after,
            "bulk": seek_opts.bulk,
        }
    });
    if let InterceptOutcome::Cancel(reason) = state
        .kernel
        .evaluate_intercept(canonical::BEFORE_SEEK, &intercept_ctx)
    {
        return Err(reason);
    }

    let warmup_days = state.shared.settings.lock().unwrap_or_else(|e| e.into_inner()).last_warmup_days.min(60);
    let snap = {
        let _io_guard = state.shared.replay_io_lock.lock().unwrap_or_else(|e| e.into_inner());
        let res = {
            let mut r = state.shared.replay.lock().unwrap_or_else(|e| e.into_inner());
            r.seek_utc_with_warmup(utc_sec, warmup_days, seek_opts)
                .map_err(|e| e.to_string())?
        };
        let snap = state.shared.replay.lock().unwrap_or_else(|e| e.into_inner()).snapshot();
        *state.shared.pending_tick_extremes.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *state.shared.last_auto_pause_bid.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if res.requires_mt5_reset {
            state.shared.outbox.lock().unwrap_or_else(|e| e.into_inner()).clear();
            state
                .shared
                .outbox_halted
                .store(false, std::sync::atomic::Ordering::Release);
            *state.shared.last_outbox_error.lock().unwrap_or_else(|e| e.into_inner()) = None;
            state
                .shared
                .last_dispatched_ms
                .store(0, std::sync::atomic::Ordering::SeqCst);
            if let Some(sym) = symbol.or_else(|| snap.symbol.clone()) {
                state.shared.logger.log(
                    "INFO",
                    "replay",
                    format!(
                        "Rewind/reset reset_symbol -> {sym} (from_utc={from_utc_sec} -> target_utc={utc_sec}, warmup_days={warmup_days}, epoch={})",
                        snap.symbol_epoch
                    ),
                    None,
                );
                state.shared.send_ipc_command(
                    cleanreplay_bridge::IpcAction::ResetSymbol,
                    &cleanreplay_bridge::ResetSymbolPayload {
                        symbol: mt5_symbol_name(&sym),
                        epoch: Some(snap.symbol_epoch),
                    },
                )?;
            }
        } else {
            state.shared.logger.log(
                "INFO",
                "replay",
                format!(
                    "Seek UTC {from_utc_sec} -> {utc_sec} (pause_after={}, bulk={})",
                    seek_opts.pause_after, seek_opts.bulk
                ),
                None,
            );
        }
        state.shared.dispatch_batches(&res.batches)?;
        snap
    };
    state.shared.emit_snapshot_if_due(true);
    // Emit sync tick.batch BEFORE after.seek so plugins never see stale pre-seek quote!
    let cur_bid = snap.bid.unwrap_or(0.0);
    let cur_ask = snap.ask.unwrap_or(cur_bid);
    state.kernel.emit_action(
        "tick.batch",
        &json!({
            "symbol": snap.symbol.clone().unwrap_or_default(),
            "digits": snap.digits,
            "count": 0,
            "first_utc_sec": snap.utc_sec,
            "last_utc_sec": snap.utc_sec,
            "last_chart_ms": snap.chart_ms,
            "last_bid": cur_bid,
            "last_ask": cur_ask,
            "min_bid": cur_bid,
            "max_bid": cur_bid,
            "min_ask": cur_ask,
            "max_ask": cur_ask,
            "state": snap.state,
        }),
    );
    state.kernel.emit_action(
        cleanreplay_plugins::hooks::canonical::AFTER_SEEK,
        &json!({
            "from_utc_sec": from_utc_sec,
            "target_utc_sec": utc_sec,
            "landed_utc_sec": snap.utc_sec,
            "opts": {
                "pauseAfter": seek_opts.pause_after,
                "bulk": seek_opts.bulk,
            }
        }),
    );
    Ok(snap)
}

#[tauri::command]
pub fn replay_get_cursor(state: State<'_, AppState>) -> Option<TickCursor> {
    state.shared.replay.lock().unwrap_or_else(|e| e.into_inner()).get_cursor()
}

#[tauri::command]
pub fn replay_restore_cursor(
    state: State<'_, AppState>,
    cursor: TickCursor,
) -> Result<ReplaySnapshot, String> {
    let warmup_days = state.shared.settings.lock().unwrap_or_else(|e| e.into_inner()).last_warmup_days.min(60);
    let snap = {
        let _io_guard = state.shared.replay_io_lock.lock().unwrap_or_else(|e| e.into_inner());
        let sym_digits = {
            let mut r = state.shared.replay.lock().unwrap_or_else(|e| e.into_inner());
            r.restore_cursor(cursor.clone()).map_err(|e| e.to_string())?;
            let s = r.snapshot();
            (s.symbol, s.digits)
        };
        let (sym_opt, digits) = sym_digits;
        state.shared.outbox.lock().unwrap_or_else(|e| e.into_inner()).clear();
        state
            .shared
            .outbox_halted
            .store(false, std::sync::atomic::Ordering::Release);
        *state.shared.last_outbox_error.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *state.shared.last_auto_pause_bid.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *state.shared.pending_tick_extremes.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if let Some(sym) = sym_opt {
            state.shared.notify_mt5_init_symbol(&sym, digits)?;
        }
        // Re-hydrate warmup bars up to exact restored cursor tick_in_day (zero mid-second shift)
        let reseed = {
            let mut r = state.shared.replay.lock().unwrap_or_else(|e| e.into_inner());
            r.rehydrate_to_cursor(&cursor, warmup_days)
                .map_err(|e| e.to_string())?
        };
        state.shared.dispatch_batches(&reseed)?;
        state.shared.replay.lock().unwrap_or_else(|e| e.into_inner()).snapshot()
    };
    state
        .shared
        .plugin_sync_dirty
        .store(true, std::sync::atomic::Ordering::Release);
    state.shared.emit_snapshot_if_due(true);
    state.kernel.emit_action(
        cleanreplay_plugins::hooks::canonical::AFTER_SEEK,
        &json!({
            "from_utc_sec": snap.utc_sec,
            "target_utc_sec": snap.utc_sec,
            "landed_utc_sec": snap.utc_sec,
            "restored": true,
        }),
    );
    Ok(snap)
}

#[tauri::command]
pub fn replay_snapshot(state: State<'_, AppState>) -> ReplaySnapshot {
    state.shared.replay.lock().unwrap_or_else(|e| e.into_inner()).snapshot()
}

#[tauri::command]
pub fn window_set_mode(
    state: State<'_, AppState>,
    window: WebviewWindow,
    mode: WindowMode,
    collapsed: Option<bool>,
    drawer_layout: Option<DrawerLayout>,
    has_bar_plugins: Option<bool>,
    speed_popover_open: Option<bool>,
    help_popover_open: Option<bool>,
    tooltip_popover_open: Option<bool>,
) -> Result<WindowModeResult, String> {
    let mut prefs = state.window_prefs.lock().unwrap_or_else(|e| e.into_inner());
    let was_focus = matches!(
        prefs.mode,
        WindowMode::FocusBar | WindowMode::FocusBarWithDrawer
    );

    if was_focus {
        if let Ok(pos) = window.outer_position() {
            let scale = window.scale_factor().unwrap_or(1.0);
            prefs.focus_x = Some((pos.x as f64 / scale).round() as i32);
            prefs.focus_y = Some((pos.y as f64 / scale).round() as i32);
        }
    }

    let is_focus = matches!(mode, WindowMode::FocusBar | WindowMode::FocusBarWithDrawer);
    if !is_focus {
        prefs.collapsed = false;
    } else if let Some(c) = collapsed {
        prefs.collapsed = c;
    }
    if let Some(dl) = drawer_layout {
        prefs.drawer_layout = dl;
    }
    prefs.mode = mode;

    let extra_bar = has_bar_plugins.unwrap_or(false) && !prefs.collapsed;
    let speed_tray = speed_popover_open.unwrap_or(false);
    let help_tray = help_popover_open.unwrap_or(false) && !prefs.collapsed;
    let _tooltip_tray = tooltip_popover_open.unwrap_or(false);
    let (width, height) = match mode {
        WindowMode::WorkspaceHome => (920, 620),
        WindowMode::StudioModal => (1080, 720),
        WindowMode::FocusBar => {
            if prefs.collapsed {
                if speed_tray {
                    (492, 200)
                } else {
                    (492, 62)
                }
            } else if help_tray {
                (660, if extra_bar { 256 } else { 216 })
            } else if speed_tray {
                (660, if extra_bar { 260 } else { 220 })
            } else if extra_bar {
                (660, 108)
            } else {
                (560, 66)
            }
        }
        WindowMode::FocusBarWithDrawer => match prefs.drawer_layout {
            DrawerLayout::Stacked => (660, if extra_bar { 460 } else { 416 }),
            DrawerLayout::Dock => (276, 444),
        },
    };

    let monitors: Vec<ScreenRect> = window
        .available_monitors()
        .unwrap_or_default()
        .into_iter()
        .map(|m| {
            let scale = m.scale_factor();
            let pos = m.position();
            let sz = m.size();
            ScreenRect {
                x: (pos.x as f64 / scale).round() as i32,
                y: (pos.y as f64 / scale).round() as i32,
                width: (sz.width as f64 / scale).round() as i32,
                height: (sz.height as f64 / scale).round() as i32,
            }
        })
        .collect();

    let is_focus = matches!(mode, WindowMode::FocusBar | WindowMode::FocusBarWithDrawer);

    let (final_x, final_y, anchored) = if is_focus {
        let default_x = monitors
            .first()
            .map(|m| m.x + (m.width - width).max(0) / 2)
            .unwrap_or(100);
        let default_y = monitors.first().map(|m| m.y + 24).unwrap_or(24);
        let raw_x = prefs.focus_x.unwrap_or(default_x);
        let raw_y = prefs.focus_y.unwrap_or(default_y);
        let (cx, cy) = clamp_rect_to_monitors(raw_x, raw_y, width, height, &monitors);
        prefs.focus_x = Some(cx);
        prefs.focus_y = Some(cy);

        let _ = window.set_min_size(Some(LogicalSize::new(200.0, 40.0)));
        if !was_focus {
            let _ = window.set_decorations(false);
        }
        let allow_resize = matches!(mode, WindowMode::FocusBarWithDrawer);
        let _ = window.set_resizable(allow_resize);
        let _ = window.set_size(LogicalSize::new(width as f64, height as f64));
        let _ = window.set_position(LogicalPosition::new(cx as f64, cy as f64));

        #[cfg(windows)]
        if let Ok(hwnd) = window.hwnd() {
            let scale = window.scale_factor().unwrap_or(1.0);
            let px = (cx as f64 * scale).round() as i32;
            let py = (cy as f64 * scale).round() as i32;
            let pw = (width as f64 * scale).round() as i32;
            let ph = (height as f64 * scale).round() as i32;
            unsafe {
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    SetWindowPos, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER,
                };
                SetWindowPos(
                    hwnd.0 as windows_sys::Win32::Foundation::HWND,
                    std::ptr::null_mut(),
                    px,
                    py,
                    pw,
                    ph,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }

        let actual_sz = window.outer_size().ok();
        state.shared.logger.info(
            "window",
            format!(
                "Window mode -> {mode:?} collapsed={} req=({width}x{height})@({cx},{cy}) actual={actual_sz:?}",
                prefs.collapsed
            ),
        );

        // Activate smart Z-order (topmost above MT5, hide on MT5 minimize, behind other apps!)
        state
            .shared
            .smart_z_order
            .manual_override_topmost
            .store(prefs.topmost, std::sync::atomic::Ordering::Release);
        state
            .shared
            .smart_z_order
            .active
            .store(true, std::sync::atomic::Ordering::Release);
        state.shared.smart_z_order.reset_cache();
        let anch = apply_window_anchor(&window, prefs.anchored).anchored;
        (cx, cy, anch)
    } else {
        state
            .shared
            .smart_z_order
            .active
            .store(false, std::sync::atomic::Ordering::Release);
        state
            .shared
            .smart_z_order
            .manual_override_topmost
            .store(false, std::sync::atomic::Ordering::Release);
        state.shared.smart_z_order.reset_cache();
        let _ = apply_window_anchor(&window, false);
        let _ = window.set_always_on_top(false);
        let _ = window.set_min_size(Some(LogicalSize::new(640.0, 480.0)));
        let _ = window.set_resizable(true);
        if was_focus {
            let _ = window.set_decorations(true);
        }
        let _ = window.unminimize();
        let _ = window.set_size(LogicalSize::new(width as f64, height as f64));
        let _ = window.center();
        state.shared.logger.info(
            "window",
            format!("Window mode -> {mode:?} ({width}x{height})"),
        );
        let pos = window.outer_position().ok();
        let scale = window.scale_factor().unwrap_or(1.0);
        let cx = pos.map(|p| (p.x as f64 / scale).round() as i32).unwrap_or(0);
        let cy = pos.map(|p| (p.y as f64 / scale).round() as i32).unwrap_or(0);
        (cx, cy, false)
    };

    Ok(WindowModeResult {
        mode,
        width,
        height,
        x: final_x,
        y: final_y,
        collapsed: prefs.collapsed,
        drawer_layout: prefs.drawer_layout,
        anchored,
        topmost: if is_focus { prefs.topmost } else { false },
    })
}

/// Auto-fits the OS FocusBar window to the live rendered DOM height so wrapped plugin rows,
/// speed sliders, news badges, or RTL/FA text are never clipped vertically.
#[tauri::command]
pub fn window_fit_focus_size(
    state: State<'_, AppState>,
    window: WebviewWindow,
    height: f64,
    width: Option<f64>,
) -> Result<(), String> {
    let mut prefs = state.window_prefs.lock().unwrap_or_else(|e| e.into_inner());
    if prefs.mode != WindowMode::FocusBar {
        return Ok(());
    }
    let scale = window.scale_factor().unwrap_or(1.0);
    let (cur_w, cur_h) = window
        .outer_size()
        .map(|s| (s.width as f64 / scale, s.height as f64 / scale))
        .unwrap_or((if prefs.collapsed { 492.0 } else { 660.0 }, height));
    let target_h = height.ceil().clamp(48.0, 560.0);
    let target_w = width
        .map(|w| w.ceil().clamp(260.0, 920.0))
        .unwrap_or(cur_w.round());
    if (target_h - cur_h).abs() < 1.5 && (target_w - cur_w).abs() < 1.5 {
        return Ok(());
    }

    let monitors: Vec<ScreenRect> = window
        .available_monitors()
        .unwrap_or_default()
        .into_iter()
        .map(|m| {
            let ms = m.scale_factor();
            let pos = m.position();
            let sz = m.size();
            ScreenRect {
                x: (pos.x as f64 / ms).round() as i32,
                y: (pos.y as f64 / ms).round() as i32,
                width: (sz.width as f64 / ms).round() as i32,
                height: (sz.height as f64 / ms).round() as i32,
            }
        })
        .collect();

    let (raw_x, raw_y) = window
        .outer_position()
        .map(|p| (
            (p.x as f64 / scale).round() as i32,
            (p.y as f64 / scale).round() as i32,
        ))
        .unwrap_or((prefs.focus_x.unwrap_or(100), prefs.focus_y.unwrap_or(24)));
    let (cx, cy) = clamp_rect_to_monitors(
        raw_x,
        raw_y,
        target_w.round() as i32,
        target_h.round() as i32,
        &monitors,
    );
    prefs.focus_x = Some(cx);
    prefs.focus_y = Some(cy);

    let _ = window.set_size(LogicalSize::new(target_w, target_h));
    if cx != raw_x || cy != raw_y {
        let _ = window.set_position(LogicalPosition::new(cx as f64, cy as f64));
    }
    #[cfg(windows)]
    if let Ok(hwnd) = window.hwnd() {
        let px = (cx as f64 * scale).round() as i32;
        let py = (cy as f64 * scale).round() as i32;
        let pw = (target_w * scale).round() as i32;
        let ph = (target_h * scale).round() as i32;
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER,
            };
            SetWindowPos(
                hwnd.0 as windows_sys::Win32::Foundation::HWND,
                std::ptr::null_mut(),
                px,
                py,
                pw,
                ph,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
    Ok(())
}

#[tauri::command]
pub fn window_set_anchor(
    state: State<'_, AppState>,
    window: WebviewWindow,
    enabled: bool,
) -> AnchorResult {
    let mut prefs = state.window_prefs.lock().unwrap_or_else(|e| e.into_inner());
    prefs.anchored = enabled;
    apply_window_anchor(&window, enabled)
}

#[tauri::command]
pub fn window_set_topmost(
    state: State<'_, AppState>,
    window: WebviewWindow,
    enabled: bool,
) -> Result<TopmostResult, String> {
    let mut prefs = state.window_prefs.lock().unwrap_or_else(|e| e.into_inner());
    prefs.topmost = enabled;
    state
        .shared
        .smart_z_order
        .manual_override_topmost
        .store(enabled, std::sync::atomic::Ordering::Release);
    state.shared.smart_z_order.reset_cache();
    window
        .set_always_on_top(enabled)
        .map_err(|e| e.to_string())?;
    Ok(TopmostResult { topmost: enabled })
}

#[tauri::command]
pub fn bridge_set_common_path(
    state: State<'_, AppState>,
    path: String,
) -> Result<BridgeStatusDto, String> {
    let dto = state.shared.set_common_path(Path::new(&path))?;
    let _ = state.sync_hotkeys();
    state.shared.emit_json("bridge:status", json!(dto));
    Ok(dto)
}

#[tauri::command]
pub fn bridge_status(state: State<'_, AppState>) -> BridgeStatusDto {
    state.shared.bridge_status_dto()
}

#[tauri::command]
pub fn plugins_list(state: State<'_, AppState>) -> Vec<PluginSummaryDto> {
    state.plugin_summaries()
}

#[tauri::command]
pub fn plugin_toggle(
    state: State<'_, AppState>,
    plugin_id: String,
    enabled: bool,
) -> Result<PluginInspectorSnapshot, String> {
    if !cleanreplay_plugins::manifest::is_valid_plugin_id(&plugin_id) {
        return Err(format!("invalid plugin id: '{plugin_id}'"));
    }
    if enabled {
        if plugin_id == "news-calendar" {
            state.seed_default_news_cache();
        }
        state
            .kernel
            .activate_plugin(&plugin_id)
            .map_err(|e| e.to_string())?;
        state.shared.disabled_plugins.lock().unwrap_or_else(|e| e.into_inner()).remove(&plugin_id);
    } else {
        if plugin_id == "quick-journal" {
            state
                .shared
                .capslock_guard
                .journal_ready_for_enter
                .store(false, std::sync::atomic::Ordering::Release);
        }
        state
            .kernel
            .disable_plugin(&plugin_id)
            .map_err(|e| e.to_string())?;
        state
            .shared
            .disabled_plugins
            .lock().unwrap_or_else(|e| e.into_inner())
            .insert(plugin_id.clone());
        // Guarantee orphan MT5 chart objects/scenes are cleared when plugin disables
        state
            .shared
            .plugin_scene_generations
            .lock().unwrap_or_else(|e| e.into_inner())
            .remove(&plugin_id);
        let _ = state.shared.send_ipc_command(
            cleanreplay_bridge::IpcAction::ClearNamespace,
            &cleanreplay_bridge::ClearNamespacePayload {
                namespace: plugin_id.clone(),
            },
        );
    }
    state.shared.save_disabled_set();

    let _ = state.sync_hotkeys();
    state.emit_plugins_changed();
    state
        .kernel
        .inspect_plugin(&plugin_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn plugin_reload(
    state: State<'_, AppState>,
    plugin_id: String,
) -> Result<ReloadReport, String> {
    let res = state.kernel.reload_plugin(&plugin_id);
    let _ = state.scan_and_load_manifests(&state.shared.plugins_dir);
    let _ = state.sync_hotkeys();
    state.emit_plugins_changed();
    let report = res.map_err(|e| e.to_string())?;
    // Sync disabled_plugins with kernel state and re-push active telemetry/scenes after reload
    if report.state == cleanreplay_plugins::lifecycle::PluginState::Active {
        state.shared.disabled_plugins.lock().unwrap_or_else(|e| e.into_inner()).remove(&plugin_id);
        state.shared.save_disabled_set();
        state.shared.plugin_sync_dirty.store(true, std::sync::atomic::Ordering::Release);
        state.repush_cached_scenes();
        if let Some(acc) = state.shared.last_account_info.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            state.kernel.emit_action("account.infoUpdated", &acc);
        }
        if let Some(spec) = state.shared.last_symbol_spec.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            state.kernel.emit_action("symbol.specUpdated", &spec);
        }
        if let Some(vp) = state.shared.last_viewport.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            state.kernel.emit_action("chart.viewportChanged", &vp);
        }
    }
    Ok(report)
}

#[tauri::command]
pub fn plugin_install(
    state: State<'_, AppState>,
    source_path: String,
) -> Result<PluginInspectorSnapshot, String> {
    let src = PathBuf::from(&source_path);
    let manifest_path = src.join("manifest.json");
    let raw = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("failed to read {}: {e}", manifest_path.display()))?;
    let manifest = PluginManifest::from_json_str(&raw).map_err(|e| e.to_string())?;

    let dst = state.shared.plugins_dir.join(&manifest.id);
    let staging = state
        .shared
        .plugins_dir
        .join(".staging")
        .join(format!("install-{}-{}", manifest.id, std::process::id()));
    if staging.exists() {
        let _ = fs::remove_dir_all(&staging);
    }
    copy_dir_recursive(&src, &staging).map_err(|e| {
        let _ = fs::remove_dir_all(&staging);
        format!("failed to stage plugin files: {e}")
    })?;
    if dst.exists() {
        let backup = state
            .shared
            .plugins_dir
            .join(".rollback")
            .join(format!("{}__prev_{}", manifest.id, std::process::id()));
        if let Some(p) = backup.parent() {
            let _ = fs::create_dir_all(p);
        }
        if backup.exists() {
            let _ = fs::remove_dir_all(&backup);
        }
        fs::rename(&dst, &backup).map_err(|e| {
            let _ = fs::remove_dir_all(&staging);
            format!("failed to back up existing plugin: {e}")
        })?;
        if let Err(e) = fs::rename(&staging, &dst) {
            let _ = fs::rename(&backup, &dst);
            let _ = fs::remove_dir_all(&staging);
            return Err(format!("failed to swap plugin files: {e}"));
        }
        let _ = fs::remove_dir_all(&backup);
    } else if let Err(e) = fs::rename(&staging, &dst) {
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("failed to install plugin files: {e}"));
    }

    {
        state
            .shared
            .disabled_plugins
            .lock().unwrap_or_else(|e| e.into_inner())
            .remove(&manifest.id);
    }
    state.shared.save_disabled_set();

    state.initialize_plugins()?;
    state
        .kernel
        .inspect_plugin(&manifest.id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn plugin_uninstall(state: State<'_, AppState>, plugin_id: String) -> Result<(), String> {
    if plugin_id.is_empty()
        || plugin_id.contains(['/', '\\', '.'])
        || !plugin_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(format!("invalid plugin id: '{plugin_id}'"));
    }

    if plugin_id == "quick-journal" {
        state
            .shared
            .capslock_guard
            .journal_ready_for_enter
            .store(false, std::sync::atomic::Ordering::Release);
    }
    let _ = state.kernel.unload_plugin(&plugin_id);
    state
        .shared
        .plugin_scene_generations
        .lock().unwrap_or_else(|e| e.into_inner())
        .remove(&plugin_id);
    state
        .shared
        .plugin_scene_cache
        .lock().unwrap_or_else(|e| e.into_inner())
        .remove(&plugin_id);
    state
        .shared
        .widgets
        .lock().unwrap_or_else(|e| e.into_inner())
        .retain(|(pid, _), _| pid != &plugin_id);
    let _ = state.shared.send_ipc_command(
        cleanreplay_bridge::IpcAction::ClearNamespace,
        &cleanreplay_bridge::ClearNamespacePayload {
            namespace: plugin_id.clone(),
        },
    );
    let target = state.shared.plugins_dir.join(&plugin_id);
    if target.is_dir() {
        fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
    }
    let st_dir = state.shared.storage_dir.join(&plugin_id);
    if st_dir.is_dir() {
        let _ = fs::remove_dir_all(&st_dir);
    }
    if let Ok(entries) = fs::read_dir(&state.shared.icon_cache_dir) {
        let prefix = format!("{plugin_id}.");
        for ent in entries.flatten() {
            if ent.file_name().to_string_lossy().starts_with(&prefix) {
                let _ = fs::remove_file(ent.path());
            }
        }
    }
    {
        state
            .shared
            .disabled_plugins
            .lock().unwrap_or_else(|e| e.into_inner())
            .remove(&plugin_id);
    }
    state.shared.save_disabled_set();
    state.initialize_plugins()?;
    Ok(())
}

#[tauri::command]
pub fn plugin_inspector(
    state: State<'_, AppState>,
    plugin_id: Option<String>,
) -> Result<Vec<PluginInspectorSnapshot>, String> {
    match plugin_id {
        Some(id) => Ok(vec![state
            .kernel
            .inspect_plugin(&id)
            .map_err(|e| e.to_string())?]),
        None => Ok(state.kernel.inspect_all()),
    }
}

#[tauri::command]
pub fn plugin_rpc(
    state: State<'_, AppState>,
    plugin_id: String,
    widget_id: Option<String>,
    command_id: Option<String>,
    message: Option<Value>,
) -> Result<Value, String> {
    let was_active = state.kernel.is_active(&plugin_id);
    state.ensure_plugin_active(&plugin_id)?;
    if !was_active {
        let _ = state.sync_hotkeys();
        state.emit_plugins_changed();
    }
    let payload = message.unwrap_or(Value::Null);

    if let Some(cmd) = command_id {
        state
            .kernel
            .dispatch_command(&cmd, payload)
            .map_err(|e| e.to_string())?;
    } else if let Some(wid) = widget_id {
        state
            .kernel
            .dispatch_ui_message(&plugin_id, &wid, payload)
            .map_err(|e| e.to_string())?;
    } else {
        return Err("plugin_rpc requires widgetId or commandId".to_string());
    }

    Ok(json!({ "ok": true }))
}

#[tauri::command]
pub fn plugin_iframe_asset(
    state: State<'_, AppState>,
    plugin_id: String,
    entry: String,
) -> Result<String, String> {
    let dir = {
        let map = state.shared.plugin_dirs.lock().unwrap_or_else(|e| e.into_inner());
        map.get(&plugin_id)
            .cloned()
            .ok_or_else(|| format!("plugin '{plugin_id}' directory not found"))?
    };
    let safe_path = safe_join_relative(&dir, &entry).map_err(|e| e.to_string())?;
    fs::read_to_string(&safe_path).map_err(|e| format!("failed to read iframe asset: {e}"))
}

#[tauri::command]
pub fn fs_pick_open(
    state: State<'_, AppState>,
    filters: Option<Vec<FileFilterSpec>>,
    title: Option<String>,
) -> Option<PickedPathDto> {
    let dialog = state.shared.dialog.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let f = filters.unwrap_or_default();
    let path = dialog.pick_open(title.as_deref(), &f)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();
    let token = state.shared.fs_tokens.register_read_file(&path);
    state.shared.save_fs_grants();
    Some(PickedPathDto {
        token,
        path: path.display().to_string(),
        name,
    })
}

#[tauri::command]
pub fn fs_pick_save(
    state: State<'_, AppState>,
    default_name: Option<String>,
    filters: Option<Vec<FileFilterSpec>>,
    title: Option<String>,
) -> Option<PickedPathDto> {
    let dialog = state.shared.dialog.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let f = filters.unwrap_or_default();
    let path = dialog.pick_save(title.as_deref(), default_name.as_deref(), &f)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();
    let token = state.shared.fs_tokens.register_write_file(&path);
    state.shared.save_fs_grants();
    Some(PickedPathDto {
        token,
        path: path.display().to_string(),
        name,
    })
}

#[tauri::command]
pub fn app_settings_get(state: State<'_, AppState>) -> AppSettings {
    state.shared.settings.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[tauri::command]
pub fn replay_set_timezone(
    state: State<'_, AppState>,
    mode: String,
    custom_offset_minutes: Option<i16>,
) -> Result<AppSettings, String> {
    let off = custom_offset_minutes.unwrap_or(0);
    let updated = state.shared.apply_timezone(&mode, off)?;
    // Sync timezone-presets plugin without feedback-looping back into apply_timezone
    if state.kernel.is_active("timezone-presets") {
        let _tz_guard = crate::state::SuppressTzGuard::acquire(&state.shared.suppress_tz_plugin_feedback);
        let _ = state.kernel.dispatch_ui_message(
            "timezone-presets",
            "tz-settings",
            json!({
                "action": if updated.tz_mode == "CUSTOM_OFFSET" { "set-offset" } else { "set-mode" },
                "value": if updated.tz_mode == "CUSTOM_OFFSET" {
                    json!(updated.custom_tz_offset_minutes)
                } else {
                    json!(updated.tz_mode)
                }
            }),
        );
    }
    Ok(updated)
}

#[tauri::command]
pub fn logs_list(
    state: State<'_, AppState>,
    limit: Option<usize>,
    level: Option<String>,
    source: Option<String>,
    plugin_id: Option<String>,
    replay_date: Option<String>,
    query: Option<String>,
) -> Vec<TraceSpan> {
    let mt5_log = state.shared.mt5_bridge_log_path();
    state.shared.logger.list(
        limit.unwrap_or(500),
        level.as_deref(),
        source.as_deref(),
        plugin_id.as_deref(),
        replay_date.as_deref(),
        query.as_deref(),
        mt5_log.as_deref(),
    )
}

#[tauri::command]
pub fn logs_clear(state: State<'_, AppState>) -> Result<(), String> {
    let mt5_log = state.shared.mt5_bridge_log_path();
    state.shared.logger.clear(mt5_log.as_deref());
    Ok(())
}

#[tauri::command]
pub fn logs_export_text(state: State<'_, AppState>) -> String {
    let mt5_log = state.shared.mt5_bridge_log_path();
    state.shared.logger.export_jsonl(mt5_log.as_deref())
}

#[tauri::command]
pub fn logs_open_dir(state: State<'_, AppState>) -> Result<String, String> {
    let dir = state.shared.logger.traces_dir().to_path_buf();
    let _ = fs::create_dir_all(&dir);
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer.exe").arg(&dir).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
    }
    Ok(dir.display().to_string())
}

#[tauri::command]
pub fn trace_set_full_mode(state: State<'_, AppState>, enabled: bool) -> bool {
    state.shared.logger.set_record_full_trace(enabled);
    {
        let mut s = state.shared.settings.lock().unwrap_or_else(|e| e.into_inner());
        s.record_full_trace = enabled;
    }
    state.shared.save_app_settings();
    enabled
}

#[tauri::command]
pub fn trace_get_full_mode(state: State<'_, AppState>) -> bool {
    state.shared.logger.record_full_trace()
}

#[tauri::command]
pub fn trace_export_diagnostic_zip(
    state: State<'_, AppState>,
    include_trades: Option<bool>,
) -> Result<Option<String>, String> {
    let dialog = state.shared.dialog.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some(out_path) = dialog.pick_save(
        Some("Export Diagnostic Zip"),
        Some("mt5tickdesk-diagnostics.zip"),
        &[FileFilterSpec {
            name: "ZIP Archive".to_string(),
            extensions: vec!["zip".to_string()],
        }],
    ) else {
        return Ok(None);
    };
    let mt5_log = state.shared.mt5_bridge_log_path();
    let gov = state.kernel.memory_governor_report(0);
    let bridge = state.shared.bridge_status_dto();
    let ws = state.shared.workspace.lock().unwrap_or_else(|e| e.into_inner()).status();
    let meta = json!({
        "appVersion": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "bridge": bridge,
        "memoryGovernor": gov,
        "workspaceRoot": ws.root,
        "activeSave": ws.active_save,
    });
    let trades = if include_trades.unwrap_or(false) {
        let mut t = state
            .shared
            .read_plugin_storage_json("quick-journal", "trades_v1");
        if t.is_none() {
            if let Ok(Some(bytes)) = state
                .shared
                .workspace
                .lock().unwrap_or_else(|e| e.into_inner())
                .read_save_file("journal.json")
            {
                t = serde_json::from_slice(&bytes).ok();
            }
        }
        t
    } else {
        None
    };
    let saved = state.shared.logger.export_diagnostic_zip(
        &out_path,
        mt5_log.as_deref(),
        meta,
        trades,
    )?;
    Ok(Some(saved.display().to_string()))
}

#[tauri::command]
pub fn memory_governor_get(state: State<'_, AppState>) -> MemoryGovernorSnapshot {
    state.kernel.memory_governor_report(0)
}

#[tauri::command]
pub fn input_focus_set(state: State<'_, AppState>, focused: bool) {
    state
        .shared
        .capslock_guard
        .text_input_focused
        .store(focused, std::sync::atomic::Ordering::Release);
}

#[tauri::command]
pub fn hotkey_list_dynamic(state: State<'_, AppState>) -> Vec<crate::state::DynamicHotkeyEntry> {
    let hk = state.shared.dynamic_hotkeys.lock().unwrap_or_else(|e| e.into_inner());
    let mut list: Vec<crate::state::DynamicHotkeyEntry> = hk.values().cloned().collect();
    list.sort_by(|a, b| a.group.cmp(&b.group).then_with(|| a.action_id.cmp(&b.action_id)));
    list
}

#[tauri::command]
pub fn hotkey_dispatch_local(
    state: State<'_, AppState>,
    key: String,
    ctrl: bool,
    shift: bool,
    alt: bool,
) -> bool {
    state
        .shared
        .dispatch_hotkey_event(&state.kernel, &key, ctrl, shift, alt, "")
}

#[tauri::command]
pub fn dock_toast_show(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    tokens: Vec<Value>,
    duration_ms: Option<u64>,
) -> Result<(), String> {
    state.shared.windows_mgr.show_dock_toast(
        &app,
        json!({
            "tokens": tokens,
            "durationMs": duration_ms.unwrap_or(2000),
        }),
    )
}

#[tauri::command]
pub fn dock_toast_hide(app: tauri::AppHandle, state: State<'_, AppState>) {
    state.shared.windows_mgr.hide_dock_toast(&app);
}

#[tauri::command]
pub fn workspace_status(state: State<'_, AppState>) -> WorkspaceStatusDto {
    state.shared.workspace.lock().unwrap_or_else(|e| e.into_inner()).status()
}

#[tauri::command]
pub fn workspace_set_root(
    state: State<'_, AppState>,
    root_path: String,
) -> Result<WorkspaceStatusDto, String> {
    let pb = PathBuf::from(&root_path);
    fs::create_dir_all(&pb).map_err(|e| e.to_string())?;
    let status = {
        let mut ws = state.shared.workspace.lock().unwrap_or_else(|e| e.into_inner());
        ws.set_root(pb);
        ws.status()
    };
    {
        let mut s = state.shared.settings.lock().unwrap_or_else(|e| e.into_inner());
        s.workspace_root = Some(root_path);
    }
    state.shared.save_app_settings();
    state.shared.emit_json("workspace:changed", json!(status));
    Ok(status)
}

#[tauri::command]
pub fn workspace_set_auto_save(
    state: State<'_, AppState>,
    interval_sec: u64,
    keep_backups: usize,
) -> WorkspaceStatusDto {
    let status = {
        let mut ws = state.shared.workspace.lock().unwrap_or_else(|e| e.into_inner());
        ws.set_auto_save(interval_sec, keep_backups);
        ws.status()
    };
    {
        let mut s = state.shared.settings.lock().unwrap_or_else(|e| e.into_inner());
        s.auto_save_interval_sec = status.auto_save_interval_sec;
        s.keep_backups = status.keep_backups;
    }
    state.shared.save_app_settings();
    status
}

#[tauri::command]
pub fn workspace_create_save(
    state: State<'_, AppState>,
    name: String,
    template_name: Option<String>,
) -> Result<WorkspaceSaveSummary, String> {
    let summary = state
        .shared
        .workspace
        .lock().unwrap_or_else(|e| e.into_inner())
        .create_save(&name, template_name.as_deref())?;
    let status = state.shared.workspace.lock().unwrap_or_else(|e| e.into_inner()).status();
    state.shared.emit_json("workspace:changed", json!(status));
    state.kernel.emit_action("workspace.saveChanged", &json!(summary));
    Ok(summary)
}

#[tauri::command]
pub fn workspace_switch_save(
    state: State<'_, AppState>,
    name: String,
) -> Result<WorkspaceSaveSummary, String> {
    let summary = state.shared.workspace.lock().unwrap_or_else(|e| e.into_inner()).switch_save(&name)?;
    let status = state.shared.workspace.lock().unwrap_or_else(|e| e.into_inner()).status();
    state.shared.emit_json("workspace:changed", json!(status));
    state.kernel.emit_action("workspace.saveChanged", &json!(summary));
    Ok(summary)
}

#[tauri::command]
pub fn workspace_rename_save(
    state: State<'_, AppState>,
    old_name: String,
    new_name: String,
) -> Result<WorkspaceSaveSummary, String> {
    let summary = state
        .shared
        .workspace
        .lock().unwrap_or_else(|e| e.into_inner())
        .rename_save(&old_name, &new_name)?;
    let status = state.shared.workspace.lock().unwrap_or_else(|e| e.into_inner()).status();
    state.shared.emit_json("workspace:changed", json!(status));
    Ok(summary)
}

#[tauri::command]
pub fn workspace_delete_save(
    state: State<'_, AppState>,
    name: String,
    delete_snapshots: bool,
) -> Result<Option<String>, String> {
    let archived = state
        .shared
        .workspace
        .lock().unwrap_or_else(|e| e.into_inner())
        .delete_save(&name, delete_snapshots)?;
    let status = state.shared.workspace.lock().unwrap_or_else(|e| e.into_inner()).status();
    state.shared.emit_json("workspace:changed", json!(status));
    state.shared.logger.log(
        "INFO",
        "workspace",
        format!(
            "Deleted session '{name}' (delete_snapshots={delete_snapshots}, archived={:?})",
            archived
        ),
        None,
    );
    Ok(archived.map(|p| p.display().to_string()))
}

#[tauri::command]
pub fn workspace_open_save_dir(
    state: State<'_, AppState>,
    name: Option<String>,
) -> Result<String, String> {
    let dir = {
        let ws = state.shared.workspace.lock().unwrap_or_else(|e| e.into_inner());
        match name.as_deref() {
            Some(n) => ws.save_dir(n)?,
            None => ws.root.clone(),
        }
    };
    let _ = fs::create_dir_all(&dir);
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer.exe").arg(&dir).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
    }
    Ok(dir.display().to_string())
}

#[tauri::command]
pub fn workspace_save_template(
    state: State<'_, AppState>,
    name: String,
    payload: Value,
) -> Result<String, String> {
    let p = state
        .shared
        .workspace
        .lock().unwrap_or_else(|e| e.into_inner())
        .save_template(&name, payload)?;
    let status = state.shared.workspace.lock().unwrap_or_else(|e| e.into_inner()).status();
    state.shared.emit_json("workspace:changed", json!(status));
    Ok(p.display().to_string())
}

#[tauri::command]
pub fn workspace_checkpoint_now(state: State<'_, AppState>) -> Result<WorkspaceBackupEntry, String> {
    let entry = state.shared.workspace.lock().unwrap_or_else(|e| e.into_inner()).create_checkpoint(false)?;
    state.shared.logger.span(
        "INFO",
        "workspace",
        None,
        "workspace.manualCheckpoint",
        None,
        None,
        None,
        Some(json!({ "backupId": entry.id, "files": entry.file_count })),
        None,
    );
    Ok(entry)
}

#[tauri::command]
pub fn workspace_list_backups(
    state: State<'_, AppState>,
    name: Option<String>,
) -> Result<Vec<WorkspaceBackupEntry>, String> {
    state
        .shared
        .workspace
        .lock().unwrap_or_else(|e| e.into_inner())
        .list_backups(name.as_deref())
}

#[tauri::command]
pub fn workspace_restore_backup(
    state: State<'_, AppState>,
    backup_id: String,
) -> Result<(), String> {
    let plugins_map = {
        let ws = state.shared.workspace.lock().unwrap_or_else(|e| e.into_inner());
        ws.restore_backup(&backup_id)?;
        let _active = ws.status().active_save;
        let mut map = Value::Object(serde_json::Map::new());
        if ws.status().active_save.is_some() {
            if let Ok(Some(bytes)) = ws.read_save_file("session.json") {
                if let Ok(sess) = serde_json::from_slice::<Value>(&bytes) {
                    if let Some(p) = sess.get("plugins").cloned() {
                        map = p;
                    }
                }
            }
        }
        map
    };
    state.kernel.emit_action("session.restore", &plugins_map);
    Ok(())
}

#[tauri::command]
pub fn workspace_list_snapshots(
    state: State<'_, AppState>,
    name: Option<String>,
) -> Result<Vec<String>, String> {
    state
        .shared
        .workspace
        .lock().unwrap_or_else(|e| e.into_inner())
        .list_snapshots(name.as_deref())
}

#[tauri::command]
pub fn save_plugins_config_get(
    state: State<'_, AppState>,
    name: Option<String>,
) -> Result<SavePluginsConfig, String> {
    let ws = state.shared.workspace.lock().unwrap_or_else(|e| e.into_inner());
    if ws.active_save.is_none() && name.is_none() {
        return Ok(SavePluginsConfig::default());
    }
    ws.read_save_plugins_config(name.as_deref())
}

#[tauri::command]
pub fn save_plugins_config_set(
    state: State<'_, AppState>,
    cfg: SavePluginsConfig,
    name: Option<String>,
) -> Result<(), String> {
    {
        let mut s = state.shared.settings.lock().unwrap_or_else(|e| e.into_inner());
        s.dock_style_id = cfg.dock_style_id.clone();
    }
    state.shared.save_app_settings();
    let ws = state.shared.workspace.lock().unwrap_or_else(|e| e.into_inner());
    if ws.active_save.is_some() || name.is_some() {
        ws.write_save_plugins_config(&cfg, name.as_deref())?;
    }
    state.shared.emit_json("plugins:visibility_changed", json!(cfg));
    Ok(())
}

#[tauri::command]
pub fn plugin_install_mtdplug(
    state: State<'_, AppState>,
    mtdplug_path: String,
    expected_sha256: Option<String>,
) -> Result<PluginInspectorSnapshot, String> {
    let plugins_dir = state.shared.plugins_dir.clone();
    let zip_path = PathBuf::from(&mtdplug_path);
    let staging = plugins_dir.join(".staging");
    let candidate = inspect_mtdplug_manifest(
        &zip_path,
        expected_sha256.as_deref(),
        false,
        None,
        &staging,
    )?;

    // Enforce pinned_plugins and downgrade protection (same policy as remote updates)
    let is_pinned = state
        .shared
        .settings
        .lock().unwrap_or_else(|e| e.into_inner())
        .pinned_plugins
        .iter()
        .any(|id| id == &candidate.id);
    if is_pinned {
        return Err(format!(
            "plugin '{}' is pinned; unpin it before installing a package update",
            candidate.id
        ));
    }
    if let Some(existing) = state
        .shared
        .manifests
        .lock().unwrap_or_else(|e| e.into_inner())
        .get(&candidate.id)
        .cloned()
    {
        if let (Ok(new_v), Ok(old_v)) = (
            semver::Version::parse(candidate.version.trim().trim_start_matches(['v', 'V'])),
            semver::Version::parse(existing.version.trim().trim_start_matches(['v', 'V'])),
        ) {
            if new_v < old_v {
                return Err(format!(
                    "refusing downgrade of '{}' from v{} to v{}",
                    candidate.id, existing.version, candidate.version
                ));
            }
        }
    }

    let (manifest, tx) = stage_and_swap_mtdplug(
        &plugins_dir,
        &zip_path,
        expected_sha256.as_deref(),
        Some(&candidate.id),
    )?;

    // Health-probe activation; auto-rollback on error, delete `.rollback` on success!
    let reload_res = if tx.old_version.is_some() {
        let _ = state.scan_and_load_manifests(&plugins_dir);
        state
            .kernel
            .reload_plugin(&manifest.id)
            .map(|_| vec![manifest.id.clone()])
            .map_err(|e| e.to_string())
    } else {
        state.initialize_plugins()
    };
    match reload_res {
        Ok(_) => finalize_plugin_tx_after_init(&state, &plugins_dir, &manifest, &tx, "Plugin"),
        Err(err) => rollback_plugin_tx(&state, &plugins_dir, &manifest, &tx, &err, "Plugin"),
    }
}

fn rollback_plugin_tx(
    state: &AppState,
    plugins_dir: &Path,
    manifest: &cleanreplay_plugins::manifest::PluginManifest,
    tx: &crate::plugin_pkg::PendingUpdateTx,
    err_detail: &str,
    label: &str,
) -> Result<PluginInspectorSnapshot, String> {
    if let Err(rb_err) = rollback_update(plugins_dir, tx) {
        state.shared.logger.log(
            "error",
            "plugin_pkg",
            &format!("rollback failed for '{}': {rb_err}", manifest.id),
            None,
        );
        return Err(format!("{label} failed ({err_detail}) and rollback failed: {rb_err}"));
    }
    let _ = state.scan_and_load_manifests(plugins_dir);
    if tx.old_version.is_some() {
        if let Err(re_err) = state.kernel.reload_plugin(&manifest.id) {
            state.shared.logger.log(
                "warn",
                "plugin_pkg",
                &format!("failed to reactivate rolled-back plugin '{}': {re_err}", manifest.id),
                None,
            );
        }
    } else {
        let _ = state.initialize_plugins();
    }
    state.shared.logger.span(
        "ERROR",
        "plugin_pkg",
        Some(&manifest.id),
        "plugin.updateRolledBack",
        None,
        None,
        None,
        Some(json!({ "oldVersion": tx.old_version, "newVersion": tx.new_version })),
        Some(err_detail.to_string()),
    );
    Err(format!("{label} failed health-probe; rolled back cleanly: {err_detail}"))
}

fn finalize_plugin_tx_after_init(
    state: &AppState,
    plugins_dir: &Path,
    manifest: &cleanreplay_plugins::manifest::PluginManifest,
    tx: &crate::plugin_pkg::PendingUpdateTx,
    label: &str,
) -> Result<PluginInspectorSnapshot, String> {
    let snap_res = state.kernel.inspect_plugin(&manifest.id);
    let bad_state = snap_res
        .as_ref()
        .map(|s| {
            matches!(
                s.state,
                cleanreplay_plugins::lifecycle::PluginState::Faulted
                    | cleanreplay_plugins::lifecycle::PluginState::Invalid
            )
        })
        .unwrap_or(true);
    if bad_state {
        let err_detail = snap_res
            .as_ref()
            .ok()
            .and_then(|s| s.last_error.clone())
            .unwrap_or_else(|| "plugin entered faulted/invalid state".to_string());
        return rollback_plugin_tx(state, plugins_dir, manifest, tx, &err_detail, label);
    }
    if let Some(icon_ref) = manifest.icon.as_deref() {
        let pdir = plugins_dir.join(&manifest.id);
        let _ = cache_plugin_icon(&state.shared.icon_cache_dir, &pdir, &manifest.id, icon_ref);
    }
    commit_update(plugins_dir, tx);
    if matches!(
        snap_res.as_ref().map(|s| s.state),
        Ok(cleanreplay_plugins::lifecycle::PluginState::Active)
    ) {
        state
            .shared
            .disabled_plugins
            .lock().unwrap_or_else(|e| e.into_inner())
            .remove(&manifest.id);
        state.shared.save_disabled_set();
    }
    let _ = state.sync_hotkeys();
    state.emit_plugins_changed();
    state.shared.logger.span(
        "INFO",
        "plugin_pkg",
        Some(&manifest.id),
        "plugin.updateCommitted",
        None,
        None,
        None,
        Some(json!({ "oldVersion": tx.old_version, "newVersion": tx.new_version })),
        None,
    );
    snap_res.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn plugin_preview_remote(
    state: State<'_, AppState>,
    url: String,
    pat_token: Option<String>,
) -> Result<RemoteInstallPreview, String> {
    let staging = state.shared.plugins_dir.join(".staging");
    let manifests_copy = state.shared.manifests.lock().unwrap_or_else(|e| e.into_inner()).clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (desc, source_url) = fetch_descriptor(&url, &staging, pat_token.as_deref())?;
        let pkg_url_raw = desc
            .package_url
            .clone()
            .ok_or_else(|| "descriptor missing packageUrl (.mtdplug asset)".to_string())?;
        let parsed_pkg = parse_strict_https_url(&pkg_url_raw)?;
        let sha_raw = desc
            .sha256
            .clone()
            .ok_or_else(|| "remote descriptor must provide a 64-hex sha256 digest".to_string())?;
        let sha256 = validate_sha256_hex(&sha_raw)?;

        // Download & verify real archive manifest permissions BEFORE user confirms install
        let preview_part = staging.join(format!("{}.preview.mtdplug.part", desc.id));
        download_https_to_file(
            parsed_pkg.as_str(),
            &preview_part,
            MAX_PACKAGE_BYTES,
            pat_token.as_deref(),
        )?;
        let manifest_res = inspect_mtdplug_manifest(
            &preview_part,
            Some(&sha256),
            true,
            Some(&desc.id),
            &staging,
        );
        let _ = fs::remove_file(&preview_part);
        let manifest = manifest_res?;

        let installed = manifests_copy.get(&desc.id);
        let is_update = installed.is_some();
        let installed_version = installed.map(|m| m.version.clone());
        let installed_perms: std::collections::BTreeSet<String> = installed
            .map(|m| m.permissions.iter().map(|p| p.as_str().to_string()).collect())
            .unwrap_or_default();
        let mut new_permissions = Vec::new();
        let mut high_risk_permissions = Vec::new();
        for p in &manifest.permissions {
            let ps = p.as_str().to_string();
            if !installed_perms.contains(&ps) {
                if is_high_risk_permission(&ps) {
                    high_risk_permissions.push(ps.clone());
                }
                new_permissions.push(ps);
            }
        }
        Ok(RemoteInstallPreview {
            descriptor: desc,
            source_url,
            package_url: parsed_pkg.to_string(),
            sha256,
            integrity_note: "SHA-256 from the same source verifies file integrity only, not publisher identity.".to_string(),
            new_permissions,
            high_risk_permissions,
            is_update,
            installed_version,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn plugin_install_remote(
    state: State<'_, AppState>,
    package_url: String,
    expected_id: String,
    expected_sha256: Option<String>,
    pat_token: Option<String>,
    approved_permissions: Option<Vec<String>>,
) -> Result<PluginInspectorSnapshot, String> {
    if !cleanreplay_plugins::manifest::is_valid_plugin_id(&expected_id) {
        return Err(format!("invalid plugin id '{expected_id}'"));
    }
    let sha_req = expected_sha256
        .as_deref()
        .ok_or_else(|| "remote plugin install requires a 64-hex SHA-256 digest".to_string())?;
    let sha_norm = validate_sha256_hex(sha_req)?;
    let parsed_pkg = parse_strict_https_url(&package_url)?;

    // Enforce pinned_plugins check for existing remote installs (consistent with updater)
    let is_pinned = state
        .shared
        .settings
        .lock().unwrap_or_else(|e| e.into_inner())
        .pinned_plugins
        .iter()
        .any(|id| id == &expected_id);
    if is_pinned {
        return Err(format!(
            "plugin '{expected_id}' is pinned; unpin it before installing an update"
        ));
    }

    let plugins_dir = state.shared.plugins_dir.clone();
    let staging = plugins_dir.join(".staging");
    let part_file = staging.join(format!("{expected_id}.mtdplug.part"));
    let installed_perms: std::collections::BTreeSet<String> = state
        .shared
        .manifests
        .lock().unwrap_or_else(|e| e.into_inner())
        .get(&expected_id)
        .map(|m| m.permissions.iter().map(|p| p.as_str().to_string()).collect())
        .unwrap_or_default();

    let part_clone = part_file.clone();
    let sha_clone = sha_norm.clone();
    let exp_id_clone = expected_id.clone();
    let staging_clone = staging.clone();
    let downloaded_manifest = tauri::async_runtime::spawn_blocking(move || {
        download_https_to_file(
            parsed_pkg.as_str(),
            &part_clone,
            MAX_PACKAGE_BYTES,
            pat_token.as_deref(),
        )?;
        let m = inspect_mtdplug_manifest(
            &part_clone,
            Some(&sha_clone),
            true,
            Some(&exp_id_clone),
            &staging_clone,
        );
        if m.is_err() {
            let _ = fs::remove_file(&part_clone);
        }
        m
    })
    .await
    .map_err(|e| e.to_string())??;

    // Require explicit approval for any newly requested permissions before swapping/activating
    let approved_set: std::collections::BTreeSet<String> = approved_permissions
        .unwrap_or_default()
        .into_iter()
        .collect();
    let unapproved: Vec<String> = downloaded_manifest
        .permissions
        .iter()
        .map(|p| p.as_str().to_string())
        .filter(|p| !installed_perms.contains(p) && !approved_set.contains(p))
        .collect();
    if !unapproved.is_empty() {
        let _ = fs::remove_file(&part_file);
        return Err(format!(
            "explicit permission approval required before activating: {}",
            unapproved.join(", ")
        ));
    }

    let (manifest, tx) = match stage_and_swap_mtdplug_ex(
        &plugins_dir,
        &part_file,
        Some(&sha_norm),
        true,
        Some(&expected_id),
    ) {
        Ok(res) => {
            let _ = fs::remove_file(&part_file);
            res
        }
        Err(e) => {
            let _ = fs::remove_file(&part_file);
            return Err(e);
        }
    };

    // Use targeted kernel.reload_plugin for existing plugins so unrelated plugins stay untouched
    let init_res = if tx.old_version.is_some() {
        let _ = state.scan_and_load_manifests(&plugins_dir);
        state
            .kernel
            .reload_plugin(&manifest.id)
            .map(|_| vec![manifest.id.clone()])
            .map_err(|e| e.to_string())
    } else {
        state.initialize_plugins()
    };
    match init_res {
        Ok(_) => finalize_plugin_tx_after_init(&state, &plugins_dir, &manifest, &tx, "Update"),
        Err(err) => rollback_plugin_tx(&state, &plugins_dir, &manifest, &tx, &err, "Update"),
    }
}

#[tauri::command]
pub async fn plugin_icon_data_url(
    state: State<'_, AppState>,
    plugin_id: String,
) -> Result<Option<String>, String> {
    let icon_ref = state
        .shared
        .manifests
        .lock().unwrap_or_else(|e| e.into_inner())
        .get(&plugin_id)
        .and_then(|m| m.icon.clone());
    let Some(icon_ref) = icon_ref else {
        return Ok(None);
    };
    let pdir = state
        .shared
        .plugin_dirs
        .lock().unwrap_or_else(|e| e.into_inner())
        .get(&plugin_id)
        .cloned();
    let Some(pdir) = pdir else {
        return Ok(None);
    };
    let cache_dir = state.shared.icon_cache_dir.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let path = cache_plugin_icon(&cache_dir, &pdir, &plugin_id, &icon_ref)?;
        let bytes = fs::read(&path).ok()?;
        let ext = path
            .extension()
            .and_then(|x| x.to_str())
            .unwrap_or("svg")
            .to_ascii_lowercase();
        let mime = match ext.as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "webp" => "image/webp",
            _ => "image/svg+xml",
        };
        const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut b64 = String::with_capacity(((bytes.len() + 2) / 3) * 4);
        for chunk in bytes.chunks(3) {
            let b0 = chunk[0] as u32;
            let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
            let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
            let trip = (b0 << 16) | (b1 << 8) | b2;
            b64.push(TABLE[((trip >> 18) & 0x3F) as usize] as char);
            b64.push(TABLE[((trip >> 12) & 0x3F) as usize] as char);
            b64.push(if chunk.len() > 1 { TABLE[((trip >> 6) & 0x3F) as usize] as char } else { '=' });
            b64.push(if chunk.len() > 2 { TABLE[(trip & 0x3F) as usize] as char } else { '=' });
        }
        Some(format!("data:{mime};base64,{b64}"))
    })
    .await
    .map_err(|e| format!("icon worker error: {e}"))?;
    Ok(res)
}

#[tauri::command]
pub fn plugin_asset_data_url(
    state: State<'_, AppState>,
    plugin_id: String,
    rel_path: String,
) -> Option<String> {
    let pdir = state
        .shared
        .plugin_dirs
        .lock().unwrap_or_else(|e| e.into_inner())
        .get(&plugin_id)
        .cloned()?;
    let safe_path = safe_join_relative(&pdir, &rel_path).ok()?;
    let bytes = fs::read(&safe_path).ok()?;
    let ext = safe_path
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or("png")
        .to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        _ => return None,
    };
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut b64 = String::with_capacity(((bytes.len() + 2) / 3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let trip = (b0 << 16) | (b1 << 8) | b2;
        b64.push(TABLE[((trip >> 18) & 0x3F) as usize] as char);
        b64.push(TABLE[((trip >> 12) & 0x3F) as usize] as char);
        b64.push(if chunk.len() > 1 { TABLE[((trip >> 6) & 0x3F) as usize] as char } else { '=' });
        b64.push(if chunk.len() > 2 { TABLE[(trip & 0x3F) as usize] as char } else { '=' });
    }
    Some(format!("data:{mime};base64,{b64}"))
}

#[tauri::command]
pub fn journal_commit_trade_hook(
    state: State<'_, AppState>,
    tokens: Vec<Value>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    state.shared.windows_mgr.show_dock_toast(
        &app,
        json!({
            "tokens": tokens,
            "durationMs": 2000,
        }),
    )
}

#[tauri::command]
pub fn jump_emit_hook(
    state: State<'_, AppState>,
    phase: String,
    payload: Option<Value>,
) {
    let hook_name = if phase == "before" {
        "before.jump"
    } else {
        "after.jump"
    };
    state
        .kernel
        .emit_action(hook_name, &payload.unwrap_or(Value::Null));
}

#[tauri::command]
pub fn log_ui_event(
    state: State<'_, AppState>,
    level: String,
    source: Option<String>,
    message: String,
    meta: Option<Value>,
) {
    state
        .shared
        .logger
        .log(&level, source.as_deref().unwrap_or("ui"), message, meta);
}

#[tauri::command]
pub async fn journal_window_toggle(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    open: Option<bool>,
) -> Result<bool, String> {
    use tauri::Manager;
    let collect_monitors = |ref_win: Option<&tauri::WebviewWindow>| -> Vec<ScreenRect> {
        let list = ref_win
            .and_then(|w| w.available_monitors().ok())
            .or_else(|| app.primary_monitor().ok().flatten().map(|m| vec![m]))
            .unwrap_or_default();
        list.into_iter()
            .map(|m| {
                let scale = m.scale_factor();
                let pos = m.position();
                let sz = m.size();
                ScreenRect {
                    x: (pos.x as f64 / scale).round() as i32,
                    y: (pos.y as f64 / scale).round() as i32,
                    width: (sz.width as f64 / scale).round() as i32,
                    height: (sz.height as f64 / scale).round() as i32,
                }
            })
            .collect()
    };

    let existing = app.get_webview_window("journal");
    if let Some(win) = existing {
        let is_vis = win.is_visible().unwrap_or(false);
        let want_open = open.unwrap_or(!is_vis);
        if want_open {
            let monitors = collect_monitors(Some(&win));
            let scale = win.scale_factor().unwrap_or(1.0);
            let sz = win.outer_size().ok();
            let w_log = sz.map(|s| (s.width as f64 / scale).round() as i32).unwrap_or(236);
            let h_log = sz.map(|s| (s.height as f64 / scale).round() as i32).unwrap_or(344);
            let (raw_x, raw_y) = {
                let pos = win.outer_position().ok();
                let s = state.shared.settings.lock().unwrap_or_else(|e| e.into_inner());
                (
                    s.journal_x.or_else(|| pos.map(|p| (p.x as f64 / scale).round() as i32)).unwrap_or(40),
                    s.journal_y.or_else(|| pos.map(|p| (p.y as f64 / scale).round() as i32)).unwrap_or(80),
                )
            };
            let (cx, cy) = clamp_rect_to_monitors(raw_x, raw_y, w_log, h_log, &monitors);
            let _ = win.set_position(LogicalPosition::new(cx as f64, cy as f64));
            let _ = win.unminimize();
            let _ = win.show();
            let _ = win.set_focus();
            state.shared.smart_z_order.reset_cache();
            crate::win32_anchor::apply_smart_z_order(&state.shared.smart_z_order, &app);
            state.shared.logger.info("window", format!("Journal corner window shown at ({cx},{cy})"));
            return Ok(true);
        } else {
            if let Ok(pos) = win.outer_position() {
                let scale = win.scale_factor().unwrap_or(1.0);
                let mut s = state.shared.settings.lock().unwrap_or_else(|e| e.into_inner());
                s.journal_x = Some((pos.x as f64 / scale).round() as i32);
                s.journal_y = Some((pos.y as f64 / scale).round() as i32);
            }
            state.shared.save_app_settings();
            let _ = win.hide();
            state.shared.logger.info("window", "Journal corner window hidden");
            return Ok(false);
        }
    }

    if open == Some(false) {
        return Ok(false);
    }

    let (saved_x, saved_y, topmost, compact) = {
        let s = state.shared.settings.lock().unwrap_or_else(|e| e.into_inner());
        (s.journal_x, s.journal_y, s.journal_topmost, s.journal_compact)
    };

    let (width, height) = if compact {
        (220.0_f64, 176.0_f64)
    } else {
        (236.0_f64, 344.0_f64)
    };
    let mut builder = tauri::WebviewWindowBuilder::new(
        &app,
        "journal",
        tauri::WebviewUrl::App("index.html?window=journal".into()),
    )
    .title("MT5TickDesk Journal")
    .inner_size(width, height)
    .min_inner_size(196.0, 112.0)
    .decorations(false)
    .resizable(true)
    .always_on_top(topmost);
    state
        .shared
        .smart_z_order
        .journal_topmost
        .store(topmost, std::sync::atomic::Ordering::Release);

    let main_win = app.get_webview_window("main");
    let monitors = collect_monitors(main_win.as_ref());
    let (init_x, init_y) = if let (Some(x), Some(y)) = (saved_x, saved_y) {
        clamp_rect_to_monitors(x, y, width as i32, height as i32, &monitors)
    } else if let Some(ref mw_ref) = main_win {
        if let Ok(Some(mon)) = mw_ref.current_monitor() {
            let scale = mon.scale_factor();
            let pos = mon.position();
            let sz = mon.size();
            let mx = pos.x as f64 / scale;
            let my = pos.y as f64 / scale;
            let mw = sz.width as f64 / scale;
            let mh = sz.height as f64 / scale;
            (
                (mx + mw - width - 16.0).max(mx).round() as i32,
                (my + mh - height - 56.0).max(my).round() as i32,
            )
        } else {
            clamp_rect_to_monitors(40, 80, width as i32, height as i32, &monitors)
        }
    } else {
        clamp_rect_to_monitors(40, 80, width as i32, height as i32, &monitors)
    };
    builder = builder.position(init_x as f64, init_y as f64);

    let win = builder.build().map_err(|e| e.to_string())?;
    let _ = win.show();
    let _ = win.unminimize();
    let _ = win.set_focus();
    let app_clone = app.clone();
    let win_clone = win.clone();
    win.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let st = app_clone.state::<AppState>();
            if let Ok(pos) = win_clone.outer_position() {
                let scale = win_clone.scale_factor().unwrap_or(1.0);
                let mut s = st.shared.settings.lock().unwrap_or_else(|e| e.into_inner());
                s.journal_x = Some((pos.x as f64 / scale).round() as i32);
                s.journal_y = Some((pos.y as f64 / scale).round() as i32);
            }
            st.shared.save_app_settings();
            let _ = win_clone.hide();
        }
    });
    state.shared.smart_z_order.reset_cache();
    crate::win32_anchor::apply_smart_z_order(&state.shared.smart_z_order, &app);
    state.shared.logger.info("window", format!("Journal corner window created at ({init_x},{init_y})"));
    Ok(true)
}

#[tauri::command]
pub fn journal_window_set_topmost(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<bool, String> {
    use tauri::Manager;
    {
        let mut s = state.shared.settings.lock().unwrap_or_else(|e| e.into_inner());
        s.journal_topmost = enabled;
    }
    state.shared.save_app_settings();
    state
        .shared
        .smart_z_order
        .journal_topmost
        .store(enabled, std::sync::atomic::Ordering::Release);
    state.shared.smart_z_order.reset_cache();
    if let Some(win) = app.get_webview_window("journal") {
        let _ = win.set_always_on_top(enabled);
    }
    Ok(enabled)
}

#[tauri::command]
pub fn journal_window_set_compact(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    compact: bool,
) -> Result<bool, String> {
    use tauri::Manager;
    let updated = {
        let mut s = state.shared.settings.lock().unwrap_or_else(|e| e.into_inner());
        s.journal_compact = compact;
        s.clone()
    };
    state.shared.save_app_settings();

    if let Some(win) = app.get_webview_window("journal") {
        let (width, height) = if compact {
            (220_i32, 176_i32)
        } else {
            (236_i32, 344_i32)
        };
        let scale = win.scale_factor().unwrap_or(1.0);
        let pos = win.outer_position().ok();
        let raw_x = pos
            .map(|p| (p.x as f64 / scale).round() as i32)
            .or(updated.journal_x)
            .unwrap_or(40);
        let raw_y = pos
            .map(|p| (p.y as f64 / scale).round() as i32)
            .or(updated.journal_y)
            .unwrap_or(80);
        let monitors: Vec<ScreenRect> = win
            .available_monitors()
            .unwrap_or_default()
            .into_iter()
            .map(|m| {
                let ms = m.scale_factor();
                let mp = m.position();
                let msz = m.size();
                ScreenRect {
                    x: (mp.x as f64 / ms).round() as i32,
                    y: (mp.y as f64 / ms).round() as i32,
                    width: (msz.width as f64 / ms).round() as i32,
                    height: (msz.height as f64 / ms).round() as i32,
                }
            })
            .collect();
        let (cx, cy) = clamp_rect_to_monitors(raw_x, raw_y, width, height, &monitors);
        let _ = win.set_min_size(Some(LogicalSize::new(196.0, 112.0)));
        let _ = win.set_size(LogicalSize::new(width as f64, height as f64));
        let _ = win.set_position(LogicalPosition::new(cx as f64, cy as f64));
        #[cfg(windows)]
        if let Ok(hwnd) = win.hwnd() {
            let px = (cx as f64 * scale).round() as i32;
            let py = (cy as f64 * scale).round() as i32;
            let pw = (width as f64 * scale).round() as i32;
            let ph = (height as f64 * scale).round() as i32;
            unsafe {
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    SetWindowPos, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER,
                };
                SetWindowPos(
                    hwnd.0 as windows_sys::Win32::Foundation::HWND,
                    std::ptr::null_mut(),
                    px,
                    py,
                    pw,
                    ph,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
        state.shared.logger.info(
            "window",
            format!("Journal corner window compact={compact} -> ({width}x{height})@({cx},{cy})"),
        );
    }

    state.shared.emit_json("settings:changed", json!(updated));
    Ok(compact)
}

#[tauri::command]
pub fn fs_pick_folder(state: State<'_, AppState>, title: Option<String>) -> Option<PickedPathDto> {
    let dialog = state.shared.dialog.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let path = dialog.pick_folder(title.as_deref())?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();
    let token = state.shared.fs_tokens.register_dir(&path);
    state.shared.save_fs_grants();
    Some(PickedPathDto {
        token,
        path: path.display().to_string(),
        name,
    })
}

#[tauri::command]
pub fn app_update_status(state: State<'_, AppState>) -> crate::updater::UpdateStatusDto {
    crate::updater::update_status(&state)
}

#[tauri::command]
pub fn app_confirm_update_healthy(state: State<'_, AppState>) -> Result<(), String> {
    crate::updater::clear_pending_update(&state.shared.config_dir);
    Ok(())
}

#[tauri::command]
pub async fn app_check_update(
    app: tauri::AppHandle,
) -> Result<crate::updater::AppUpdateInfo, String> {
    crate::updater::check_app_update(app).await
}

#[tauri::command]
pub async fn app_install_update(app: tauri::AppHandle) -> Result<(), String> {
    crate::updater::install_app_update(app).await
}

#[tauri::command]
pub fn app_rollback_update(
    state: State<'_, AppState>,
) -> Result<crate::updater::BackupSummary, String> {
    crate::updater::rollback_last_update(&state)
}

#[tauri::command]
pub async fn plugins_check_official_updates(
    app: tauri::AppHandle,
) -> Result<Vec<crate::updater::OfficialPluginUpdateItem>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        let st = app.state::<AppState>();
        crate::updater::check_official_plugin_updates(&st)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn plugins_update_official(
    app: tauri::AppHandle,
    plugin_ids: Option<Vec<String>>,
    approved_new_perms_ids: Option<Vec<String>>,
) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        let st = app.state::<AppState>();
        crate::updater::update_official_plugins(&st, plugin_ids, approved_new_perms_ids)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn plugin_set_pinned(
    state: State<'_, AppState>,
    plugin_id: String,
    pinned: bool,
) -> Result<Vec<String>, String> {
    if !cleanreplay_plugins::manifest::is_valid_plugin_id(&plugin_id) {
        return Err(format!("invalid plugin id '{plugin_id}'"));
    }
    let updated = {
        let mut s = state.shared.settings.lock().unwrap_or_else(|e| e.into_inner());
        s.pinned_plugins.retain(|x| x != &plugin_id);
        if pinned {
            s.pinned_plugins.push(plugin_id);
            s.pinned_plugins.sort();
        }
        s.pinned_plugins.clone()
    };
    state.shared.save_app_settings();
    let full = state.shared.settings.lock().unwrap_or_else(|e| e.into_inner()).clone();
    state.shared.emit_json("settings:changed", json!(full));
    Ok(updated)
}

#[tauri::command]
pub fn ea_sync_bundled(state: State<'_, AppState>) -> Result<crate::updater::EaSyncStatus, String> {
    let cur_ver = env!("CARGO_PKG_VERSION").to_string();
    let updated_terminals = crate::updater::sync_bundled_mt5_ex5(None)?;
    let ea_ver = state
        .shared
        .mailbox
        .lock().unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|mb| mb.last_heartbeat())
        .and_then(|hb| hb.ea_version.clone());
    let outdated = ea_ver
        .as_deref()
        .is_some_and(|v| crate::updater::is_newer_version(&cur_ver, v));
    Ok(crate::updater::EaSyncStatus {
        app_version: cur_ver,
        ea_version: ea_ver,
        outdated,
        updated_terminals,
    })
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        let target = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else if file_type.is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}
