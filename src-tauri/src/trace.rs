//! Complete Event Trace engine replacing the legacy flat logger.
//!
//! Features:
//! - Structured correlated spans (`ts_utc_ns`, `seq`, `trace_id`, `span_id`, `parent_id`,
//!   `level`, `source`, `plugin_id`, `event`, `duration_us`, `replay_utc_sec`, `replay_date`,
//!   `symbol`, `payload_redacted`, `error`).
//! - Non-blocking in-memory ring buffer (`6,000` spans) + dedicated background JSONL writer
//!   (`try_send` so the tick replay pump never blocks on disk I/O).
//! - Rotating gzipped JSONL (`8 MiB` rotation, 30-day retention, `250 MiB` safety cap) under `<AppData>/traces/`.
//! - Full trace recording enabled by default with panic crash-report hook and secret redaction.
//! - Redacts tokens/PATs and user home paths; exports clean diagnostic `.zip` archives
//!   with trade history strictly opt-in.

use std::collections::{HashMap, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::Utc;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

const MAX_TRACE_FILE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_TRACE_AGE_DAYS: u64 = 30;
const MAX_TRACE_TOTAL_BYTES: u64 = 250 * 1024 * 1024;
const RING_CAPACITY: usize = 6_000;
const WRITER_QUEUE_CAP: usize = 8_192;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceSpan {
    pub seq: u64,
    pub ts_utc_ns: u64,
    pub ts_utc: String,
    pub trace_id: String,
    pub span_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    pub level: String, // TRACE | DEBUG | INFO | WARN | ERROR
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin_id: Option<String>,
    pub event: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_us: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replay_utc_sec: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replay_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload_redacted: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ReplayContextMeta {
    pub replay_utc_sec: Option<i64>,
    pub replay_date: Option<String>,
    pub symbol: Option<String>,
}

pub struct EventTracer {
    traces_dir: PathBuf,
    ring: Mutex<VecDeque<TraceSpan>>,
    replay_ctx: Mutex<ReplayContextMeta>,
    writer_tx: SyncSender<WriterMsg>,
    next_seq: AtomicU64,
    record_full_trace: AtomicBool,
    dropped_disk_spans: AtomicU64,
}

enum WriterMsg {
    WriteLine(String),
    Clear,
}

fn now_ns() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}

fn level_norm(level: &str) -> String {
    match level.trim().to_ascii_uppercase().as_str() {
        "TRACE" => "TRACE",
        "DEBUG" => "DEBUG",
        "WARN" | "WARNING" => "WARN",
        "ERROR" | "ERR" => "ERROR",
        _ => "INFO",
    }
    .to_string()
}

fn level_rank(level: &str) -> u8 {
    match level {
        "ERROR" => 4,
        "WARN" => 3,
        "INFO" => 2,
        "DEBUG" => 1,
        _ => 0,
    }
}

pub fn redact_string(input: &str) -> String {
    let mut out = input.to_string();
    // Redact common API / GitHub / cloud tokens across all occurrences
    for prefix in [
        "ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_", "sk-", "AIza", "AKIA",
    ] {
        let mut cursor = 0usize;
        while let Some(rel) = out[cursor..].find(prefix) {
            let idx = cursor + rel;
            let end = out[idx..]
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
                .map(|off| idx + off)
                .unwrap_or(out.len());
            let repl = "[REDACTED_TOKEN]";
            out.replace_range(idx..end, repl);
            cursor = idx + repl.len();
        }
    }
    // Redact ALL case-insensitive `bearer <token>` occurrences
    let mut cursor = 0usize;
    while cursor < out.len() {
        let lower_tail = out[cursor..].to_ascii_lowercase();
        let Some(rel) = lower_tail.find("bearer ") else {
            break;
        };
        let pos = cursor + rel;
        let start = pos + 7;
        let end = out[start..]
            .find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == ',')
            .map(|off| start + off)
            .unwrap_or(out.len());
        if end > start && &out[start..end] != "[REDACTED]" {
            out.replace_range(start..end, "[REDACTED]");
            cursor = start + "[REDACTED]".len();
        } else {
            cursor = start;
        }
    }
    // Redact Windows (`C:\Users\<name>`) and POSIX (`/home/<name>`) home directories across all occurrences
    for needle in ["C:\\Users\\", "c:\\Users\\", "C:/Users/", "c:/Users/", "/home/"] {
        let mut pos_scan = 0usize;
        while pos_scan < out.len() {
            let Some(rel) = out[pos_scan..].find(needle) else {
                break;
            };
            let idx = pos_scan + rel;
            let name_start = idx + needle.len();
            let sep_rel = out[name_start..]
                .find(|c: char| c == '\\' || c == '/' || c.is_whitespace() || c == '"' || c == '\'');
            let name_end = sep_rel.map(|o| name_start + o).unwrap_or(out.len());
            if &out[name_start..name_end] == "<USER>" {
                pos_scan = name_end;
                continue;
            }
            out.replace_range(name_start..name_end, "<USER>");
            pos_scan = name_start + "<USER>".len();
        }
    }
    out
}

pub fn redact_json(val: Value) -> Value {
    match val {
        Value::String(s) => Value::String(redact_string(&s)),
        Value::Array(arr) => Value::Array(arr.into_iter().map(redact_json).collect()),
        Value::Object(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (k, v) in map {
                let kl = k.to_ascii_lowercase();
                if kl.contains("token")
                    || kl.contains("password")
                    || kl.contains("secret")
                    || kl.contains("api_key")
                    || kl.contains("apikey")
                    || kl == "authorization"
                    || kl == "pat"
                {
                    out.insert(k, Value::String("[REDACTED]".to_string()));
                } else {
                    out.insert(k, redact_json(v));
                }
            }
            Value::Object(out)
        }
        other => other,
    }
}

fn current_trace_path(dir: &Path) -> PathBuf {
    let day = Utc::now().format("%Y-%m-%d").to_string();
    dir.join(format!("trace-{day}.jsonl"))
}

fn compress_to_gz(src: &Path) -> Option<PathBuf> {
    if src.extension().and_then(|e| e.to_str()) == Some("gz") {
        return Some(src.to_path_buf());
    }
    let gz_path = PathBuf::from(format!("{}.gz", src.display()));
    let mut input = fs::File::open(src).ok()?;
    let tmp = PathBuf::from(format!("{}.gz.tmp", src.display()));
    {
        let out = fs::File::create(&tmp).ok()?;
        let mut enc = GzEncoder::new(out, Compression::fast());
        let mut buf = [0u8; 16 * 1024];
        loop {
            let n = input.read(&mut buf).ok()?;
            if n == 0 {
                break;
            }
            enc.write_all(&buf[..n]).ok()?;
        }
        enc.finish().ok()?;
    }
    if fs::rename(&tmp, &gz_path).is_ok() {
        let _ = fs::remove_file(src);
        Some(gz_path)
    } else {
        let _ = fs::remove_file(&tmp);
        None
    }
}

fn rotate_if_needed(dir: &Path, path: &Path) {
    let Ok(meta) = fs::metadata(path) else {
        return;
    };
    if meta.len() < MAX_TRACE_FILE_BYTES {
        return;
    }
    let stamp = Utc::now().format("%H%M%S_%3f").to_string();
    let mut rotated = path.with_file_name(format!(
        "{}-{stamp}.jsonl",
        path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("trace")
    ));
    let mut bump = 2u32;
    while rotated.exists() || PathBuf::from(format!("{}.gz", rotated.display())).exists() {
        rotated = path.with_file_name(format!(
            "{}-{stamp}-{bump}.jsonl",
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("trace")
        ));
        bump += 1;
    }
    if fs::rename(path, &rotated).is_ok() {
        let _ = compress_to_gz(&rotated);
    }
    prune_old_files(dir);
}

fn compress_prior_day_files(dir: &Path) {
    let today_name = current_trace_path(dir)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        if !p.is_file() {
            continue;
        }
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with("trace-") && name.ends_with(".jsonl") && name != today_name {
            let _ = compress_to_gz(&p);
        }
    }
}

fn is_trace_file(p: &Path) -> bool {
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name.ends_with(".jsonl")
        || name.ends_with(".jsonl.gz")
        || name.ends_with(".gz.tmp")
        || name.ends_with(".log")
        || name.starts_with("crash-")
}

fn prune_old_files(dir: &Path) {
    compress_prior_day_files(dir);
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let cutoff = SystemTime::now()
        .checked_sub(Duration::from_secs(MAX_TRACE_AGE_DAYS * 86_400))
        .unwrap_or(SystemTime::UNIX_EPOCH);
    let mut files: Vec<(SystemTime, u64, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !p.is_file() || !is_trace_file(&p) {
                return None;
            }
            let meta = e.metadata().ok()?;
            let mtime = meta.modified().ok()?;
            Some((mtime, meta.len(), p))
        })
        .collect();

    // 1. Remove files older than 30 days
    let mut total_bytes = 0u64;
    let mut kept = Vec::with_capacity(files.len());
    for (mtime, sz, p) in files.drain(..) {
        if mtime < cutoff {
            let _ = fs::remove_file(&p);
        } else {
            total_bytes = total_bytes.saturating_add(sz);
            kept.push((mtime, sz, p));
        }
    }
    if total_bytes <= MAX_TRACE_TOTAL_BYTES {
        return;
    }
    // 2. Enforce 250 MiB total disk safety cap (oldest first)
    kept.sort_by_key(|(t, _, _)| *t);
    for (_, sz, p) in kept {
        if total_bytes <= MAX_TRACE_TOTAL_BYTES {
            break;
        }
        if fs::remove_file(&p).is_ok() {
            total_bytes = total_bytes.saturating_sub(sz);
        }
    }
}

impl EventTracer {
    pub fn new(app_data_dir: &Path) -> Arc<Self> {
        let traces_dir = app_data_dir.join("traces");
        let _ = fs::create_dir_all(&traces_dir);
        prune_old_files(&traces_dir);

        let (tx, rx) = sync_channel::<WriterMsg>(WRITER_QUEUE_CAP);
        let dir_bg = traces_dir.clone();
        let _ = std::thread::Builder::new()
            .name("mt5tickdesk-trace-writer".to_string())
            .spawn(move || {
                while let Ok(msg) = rx.recv() {
                    match msg {
                        WriterMsg::WriteLine(line) => {
                            let path = current_trace_path(&dir_bg);
                            rotate_if_needed(&dir_bg, &path);
                            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path)
                            {
                                let _ = f.write_all(line.as_bytes());
                            }
                        }
                        WriterMsg::Clear => {
                            if let Ok(rd) = fs::read_dir(&dir_bg) {
                                for ent in rd.flatten() {
                                    let p = ent.path();
                                    if p.is_file() && is_trace_file(&p) {
                                        let _ = fs::remove_file(&p);
                                    }
                                }
                            }
                        }
                    }
                }
            });

        Arc::new(Self {
            traces_dir,
            ring: Mutex::new(VecDeque::with_capacity(RING_CAPACITY)),
            replay_ctx: Mutex::new(ReplayContextMeta::default()),
            writer_tx: tx,
            next_seq: AtomicU64::new(1),
            record_full_trace: AtomicBool::new(true),
            dropped_disk_spans: AtomicU64::new(0),
        })
    }

    pub fn traces_dir(&self) -> &Path {
        &self.traces_dir
    }

    pub fn set_record_full_trace(&self, enabled: bool) {
        self.record_full_trace.store(enabled, Ordering::Relaxed);
        self.span(
            "INFO",
            "trace",
            None,
            "trace.modeChanged",
            None,
            None,
            None,
            Some(json!({ "recordFullTrace": enabled })),
            None,
        );
    }

    pub fn record_full_trace(&self) -> bool {
        self.record_full_trace.load(Ordering::Relaxed)
    }

    pub fn dropped_disk_spans(&self) -> u64 {
        self.dropped_disk_spans.load(Ordering::Relaxed)
    }

    pub fn update_replay_context(
        &self,
        replay_utc_sec: Option<i64>,
        replay_date: Option<String>,
        symbol: Option<String>,
    ) {
        let mut ctx = self.replay_ctx.lock().unwrap_or_else(|e| e.into_inner());
        ctx.replay_utc_sec = replay_utc_sec;
        ctx.replay_date = replay_date;
        ctx.symbol = symbol;
    }

    pub fn new_trace_id(&self) -> String {
        let seq = self.next_seq.load(Ordering::Relaxed);
        let ts = now_ns() & 0xFFFF_FFFF;
        format!("tr-{ts:08x}-{seq:06x}")
    }

    #[allow(clippy::too_many_arguments)]
    pub fn span(
        &self,
        level: &str,
        source: &str,
        plugin_id: Option<&str>,
        event: &str,
        trace_id: Option<&str>,
        parent_id: Option<&str>,
        duration_us: Option<u64>,
        payload: Option<Value>,
        error: Option<String>,
    ) -> TraceSpan {
        let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        let lvl = level_norm(level);
        let tr_id = trace_id
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("tr-{:08x}-{seq:06x}", now_ns() & 0xFFFF_FFFF));
        let span_id = format!("sp-{seq:08x}");
        let rctx = self.replay_ctx.lock().unwrap_or_else(|e| e.into_inner()).clone();

        let span = TraceSpan {
            seq,
            ts_utc_ns: now_ns(),
            ts_utc: Utc::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string(),
            trace_id: tr_id.clone(),
            span_id,
            parent_id: parent_id.map(str::to_string),
            level: lvl.clone(),
            source: source.trim().to_ascii_lowercase(),
            plugin_id: plugin_id.map(str::to_string),
            event: event.to_string(),
            duration_us,
            replay_utc_sec: rctx.replay_utc_sec,
            replay_date: rctx.replay_date,
            symbol: rctx.symbol,
            payload_redacted: payload.map(redact_json),
            error: error.map(|e| redact_string(&e)),
        };

        let is_warn_or_err = level_rank(&lvl) >= level_rank("WARN");
        let full = self.record_full_trace.load(Ordering::Relaxed);

        let mut to_flush: Vec<TraceSpan> = Vec::new();
        {
            let mut ring = self.ring.lock().unwrap_or_else(|e| e.into_inner());
            if ring.len() >= RING_CAPACITY {
                ring.pop_front();
            }
            if is_warn_or_err && !full {
                // Auto-flush entire correlated trace tree from RAM so warnings/errors keep full root-cause context
                for prev in ring.iter() {
                    if prev.trace_id == tr_id {
                        to_flush.push(prev.clone());
                    }
                }
            }
            ring.push_back(span.clone());
        }

        if full || level_rank(&lvl) >= level_rank("INFO") {
            for prev in to_flush {
                self.enqueue_span(&prev);
            }
            self.enqueue_span(&span);
        }

        span
    }

    /// Back-compatible convenience wrapper that writes a structured span.
    pub fn log(&self, level: &str, source: &str, message: impl Into<String>, meta: Option<Value>) {
        let msg = message.into();
        let payload = match meta {
            Some(Value::Object(mut m)) => {
                m.entry("message".to_string()).or_insert(Value::String(msg.clone()));
                Some(Value::Object(m))
            }
            Some(v) => Some(json!({ "message": msg, "meta": v })),
            None => Some(json!({ "message": msg })),
        };
        let err = if level_norm(level) == "ERROR" {
            Some(msg.clone())
        } else {
            None
        };
        self.span(level, source, None, &format!("{source}.event"), None, None, None, payload, err);
    }

    pub fn info(&self, source: &str, message: impl Into<String>) {
        self.log("INFO", source, message, None);
    }

    pub fn warn(&self, source: &str, message: impl Into<String>) {
        self.log("WARN", source, message, None);
    }

    pub fn error(&self, source: &str, message: impl Into<String>) {
        self.log("ERROR", source, message, None);
    }

    fn enqueue_span(&self, span: &TraceSpan) {
        if let Ok(mut line) = serde_json::to_string(span) {
            line.push('\n');
            if self.writer_tx.try_send(WriterMsg::WriteLine(line)).is_err() {
                self.dropped_disk_spans.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn list(
        &self,
        limit: usize,
        level_filter: Option<&str>,
        source_filter: Option<&str>,
        plugin_filter: Option<&str>,
        replay_date_filter: Option<&str>,
        query: Option<&str>,
        mt5_bridge_log: Option<&Path>,
    ) -> Vec<TraceSpan> {
        let mut items: Vec<TraceSpan> = self.ring.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect();

        if let Some(mp) = mt5_bridge_log {
            items.extend(read_mt5_log_tail(mp, 250));
        }

        let lvl = level_filter
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty() && s != "ALL");
        let src = source_filter
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty() && s != "all");
        let plg = plugin_filter
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty() && s != "all");
        let rdate = replay_date_filter
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let q = query
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());

        items.retain(|s| {
            if let Some(ref l) = lvl {
                if level_rank(&s.level) < level_rank(l) {
                    return false;
                }
            }
            if let Some(ref sf) = src {
                if &s.source != sf {
                    return false;
                }
            }
            if let Some(ref pf) = plg {
                let match_p = s
                    .plugin_id
                    .as_deref()
                    .map(|id| id.to_ascii_lowercase() == *pf)
                    .unwrap_or(false);
                if !match_p {
                    return false;
                }
            }
            if let Some(ref rd) = rdate {
                if s.replay_date.as_deref() != Some(rd.as_str()) {
                    return false;
                }
            }
            if let Some(ref needle) = q {
                let payload_s = s
                    .payload_redacted
                    .as_ref()
                    .map(|p| p.to_string().to_ascii_lowercase())
                    .unwrap_or_default();
                let err_s = s.error.as_deref().unwrap_or("").to_ascii_lowercase();
                let plg_s = s.plugin_id.as_deref().unwrap_or("").to_ascii_lowercase();
                if !s.event.to_ascii_lowercase().contains(needle)
                    && !s.source.to_ascii_lowercase().contains(needle)
                    && !s.trace_id.to_ascii_lowercase().contains(needle)
                    && !plg_s.contains(needle)
                    && !err_s.contains(needle)
                    && !payload_s.contains(needle)
                {
                    return false;
                }
            }
            true
        });

        items.sort_by(|a, b| a.ts_utc.cmp(&b.ts_utc).then_with(|| a.seq.cmp(&b.seq)));
        let cap = limit.clamp(1, 3000);
        if items.len() > cap {
            items.drain(0..(items.len() - cap));
        }
        items
    }

    pub fn export_jsonl(&self, mt5_bridge_log: Option<&Path>) -> String {
        let items = self.list(3000, None, None, None, None, None, mt5_bridge_log);
        let mut out = String::new();
        for s in items {
            if let Ok(line) = serde_json::to_string(&s) {
                out.push_str(&line);
                out.push('\n');
            }
        }
        out
    }

    /// Exports a redacted diagnostic `.zip` containing trace JSONL, system info, bridge status,
    /// plugin RAM breakdown, and — ONLY when `include_trades == true` — user journal trades.
    pub fn export_diagnostic_zip(
        &self,
        out_path: &Path,
        mt5_bridge_log: Option<&Path>,
        meta_json: Value,
        trades_json: Option<Value>,
    ) -> Result<PathBuf, String> {
        let file = fs::File::create(out_path)
            .map_err(|e| format!("create diagnostic zip failed: {e}"))?;
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

        let trace_text = self.export_jsonl(mt5_bridge_log);
        zip.start_file("traces.jsonl", opts)
            .map_err(|e| e.to_string())?;
        zip.write_all(trace_text.as_bytes())
            .map_err(|e| e.to_string())?;

        let meta_clean = redact_json(meta_json);
        let meta_bytes = serde_json::to_vec_pretty(&meta_clean).map_err(|e| e.to_string())?;
        zip.start_file("diagnostics_meta.json", opts)
            .map_err(|e| e.to_string())?;
        zip.write_all(&meta_bytes).map_err(|e| e.to_string())?;

        // Build grouped trace summary by trace_id
        let spans = self.list(3000, None, None, None, None, None, mt5_bridge_log);
        let mut grouped: HashMap<String, usize> = HashMap::new();
        for s in &spans {
            *grouped.entry(s.trace_id.clone()).or_insert(0) += 1;
        }
        let summary_bytes = serde_json::to_vec_pretty(&json!({
            "totalSpans": spans.len(),
            "uniqueTraces": grouped.len(),
            "droppedDiskSpans": self.dropped_disk_spans(),
            "recordFullTrace": self.record_full_trace(),
            "includesTrades": trades_json.is_some(),
        }))
        .map_err(|e| e.to_string())?;
        zip.start_file("summary.json", opts)
            .map_err(|e| e.to_string())?;
        zip.write_all(&summary_bytes).map_err(|e| e.to_string())?;

        if let Some(trades) = trades_json {
            let redacted = redact_json(trades);
            let tb = serde_json::to_vec_pretty(&redacted).map_err(|e| e.to_string())?;
            zip.start_file("trades_opt_in.json", opts)
                .map_err(|e| e.to_string())?;
            zip.write_all(&tb).map_err(|e| e.to_string())?;
        }

        // Attach recent crash reports (up to 10) and compressed archives (up to 10, capped at 16 MiB each)
        if let Ok(rd) = fs::read_dir(&self.traces_dir) {
            let mut crashes: Vec<(SystemTime, PathBuf)> = Vec::new();
            let mut gz_archives: Vec<(SystemTime, PathBuf)> = Vec::new();
            for e in rd.flatten() {
                let p = e.path();
                if !p.is_file() {
                    continue;
                }
                let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let Ok(mt) = e.metadata().and_then(|m| m.modified()) else {
                    continue;
                };
                if name.starts_with("crash-") {
                    crashes.push((mt, p));
                } else if name.ends_with(".jsonl.gz") {
                    gz_archives.push((mt, p));
                }
            }
            crashes.sort_by(|a, b| b.0.cmp(&a.0));
            gz_archives.sort_by(|a, b| b.0.cmp(&a.0));
            for (_, p) in crashes.into_iter().take(10) {
                if let (Some(name), Ok(text)) = (p.file_name().and_then(|n| n.to_str()), fs::read_to_string(&p)) {
                    let clean = redact_string(&text);
                    if zip.start_file(format!("crash/{name}"), opts).is_ok() {
                        let _ = zip.write_all(clean.as_bytes());
                    }
                }
            }
            for (_, p) in gz_archives.into_iter().take(10) {
                if let (Some(name), Ok(f)) = (p.file_name().and_then(|n| n.to_str()), fs::File::open(&p)) {
                    let dec = GzDecoder::new(f);
                    let mut limited = dec.take(16 * 1024 * 1024);
                    let mut text = String::new();
                    if limited.read_to_string(&mut text).is_ok() {
                        let clean = redact_string(&text);
                        let entry = format!("archive/{}", name.trim_end_matches(".gz"));
                        if zip.start_file(entry, opts).is_ok() {
                            let _ = zip.write_all(clean.as_bytes());
                        }
                    }
                }
            }
        }

        zip.finish().map_err(|e| e.to_string())?;
        Ok(out_path.to_path_buf())
    }

    /// Writes a panic/crash report safely: writes minimal crash header BEFORE capturing backtrace.
    pub fn write_crash_report(&self, info: &std::panic::PanicHookInfo<'_>) {
        let _ = fs::create_dir_all(&self.traces_dir);
        let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        let stamp = Utc::now().format("%Y%m%d-%H%M%S_%3f").to_string();
        let path = self
            .traces_dir
            .join(format!("crash-{stamp}-{}-{seq}.log", std::process::id()));
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_string()
        };
        let header = redact_string(&format!(
            "MT5TickDesk Panic Report\nts_utc: {}\nthread: {}\nlocation: {loc}\nmessage: {msg}\n",
            Utc::now().to_rfc3339(),
            std::thread::current().name().unwrap_or("unnamed"),
        ));
        let _ = fs::write(&path, header.as_bytes());
        let bt = std::backtrace::Backtrace::force_capture();
        if let Ok(mut f) = OpenOptions::new().append(true).open(&path) {
            let _ = f.write_all(redact_string(&format!("backtrace:\n{bt}\n")).as_bytes());
        }
    }

    pub fn clear(&self, mt5_bridge_log: Option<&Path>) {
        self.ring.lock().unwrap_or_else(|e| e.into_inner()).clear();
        let _ = self.writer_tx.try_send(WriterMsg::Clear);
        if let Some(mp) = mt5_bridge_log {
            let _ = fs::remove_file(mp);
        }
        self.info("trace", "Event traces cleared by user");
    }
}

fn read_mt5_log_tail(path: &Path, max_lines: usize) -> Vec<TraceSpan> {
    use std::io::{Read, Seek, SeekFrom};
    const MAX_TAIL_BYTES: u64 = 1024 * 1024;
    let Ok(mut f) = fs::File::open(path) else {
        return Vec::new();
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let offset = len.saturating_sub(MAX_TAIL_BYTES);
    let _ = f.seek(SeekFrom::Start(offset));
    let mut bytes = Vec::with_capacity((len - offset) as usize);
    if f.read_to_end(&mut bytes).is_err() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if offset > 0 && !lines.is_empty() {
        // Drop potentially truncated first line
        lines.remove(0);
    }
    let start = lines.len().saturating_sub(max_lines);
    let mut out = Vec::with_capacity(lines.len() - start);
    for (idx, line) in lines[start..].iter().enumerate() {
        let parts: Vec<&str> = line.splitn(3, '|').collect();
        let (ts_utc, level, message) = if parts.len() == 3 {
            (
                parts[0].trim().to_string(),
                level_norm(parts[1]),
                redact_string(parts[2].trim()),
            )
        } else {
            (
                String::new(),
                "INFO".to_string(),
                redact_string(line.trim()),
            )
        };
        let is_err = level == "ERROR";
        out.push(TraceSpan {
            seq: 1_000_000_000 + idx as u64,
            ts_utc_ns: 0,
            ts_utc,
            trace_id: "mt5-bridge".to_string(),
            span_id: format!("mt5-{idx:06}"),
            parent_id: None,
            level,
            source: "mt5".to_string(),
            plugin_id: None,
            event: "mt5.bridge".to_string(),
            duration_us: None,
            replay_utc_sec: None,
            replay_date: None,
            symbol: None,
            payload_redacted: Some(json!({ "message": message })),
            error: if is_err { Some(message) } else { None },
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_redact_string_handles_multiple_tokens_and_paths() {
        let s = "Bearer tok1 and bearer tok2 C:\\Users\\alice\\a C:\\Users\\bob\\b /home/carol/x ghr_abc sk-123 AIza99 AKIA77";
        let r = redact_string(s);
        assert!(!r.contains("tok1"));
        assert!(!r.contains("tok2"));
        assert!(!r.contains("alice"));
        assert!(!r.contains("bob"));
        assert!(!r.contains("carol"));
        assert!(!r.contains("ghr_abc"));
        assert!(!r.contains("sk-123"));
        assert!(!r.contains("AIza99"));
        assert!(!r.contains("AKIA77"));
    }
}
