//! Race-free numbered file mailbox under `<CommonFiles>/CleanReplay/`.
//!
//! Layout:
//! - `cmds/cmd_<seq>.json`   (Rust -> MT5, atomic `*.tmp -> sync_all -> rename` with 5x Windows retry)
//! - `evts/evt_<seq>.json`   (MT5 -> Rust, polled in ascending numeric `<seq>` order and deleted)
//! - `state.json`            (MT5 -> Rust heartbeat, checked against `2,000 ms` staleness)
//! - `hotkeys.json`          (Rust -> MT5 synced hotkey binding map)
//! - `batches/batch_<seq>.bin` (`CRTB` v1 binary tick batches)
//! - `drawings/`             (drawing dump snapshots)
//! - `templates/`            (chart `.tpl` snapshots)

use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

static MAILBOX_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

use crate::protocol::{BridgeHeartbeat, HotkeysConfig, IpcCommand, IpcEvent};
use crate::tick::{encode_batch, RawMqlTickWire};
use crate::{BridgeError, Result};

pub const CLEANREPLAY_DIR_NAME: &str = "CleanReplay";
pub const CMDS_DIR: &str = "cmds";
pub const EVTS_DIR: &str = "evts";
pub const BATCHES_DIR: &str = "batches";
pub const DRAWINGS_DIR: &str = "drawings";
pub const TEMPLATES_DIR: &str = "templates";
pub const STATE_FILE: &str = "state.json";
pub const HOTKEYS_FILE: &str = "hotkeys.json";

/// Heartbeat age threshold (`2,000 ms`) beyond which the bridge is considered stale.
pub const DEFAULT_WATCHDOG_STALE_MS: i64 = 2_000;

/// Heartbeat age threshold (`10,000 ms`) beyond which `Reconnecting` transitions to `Disconnected`.
pub const DEFAULT_WATCHDOG_DISCONNECT_MS: i64 = 10_000;

/// Retry delays (~110 ms total) for transient Windows AV/indexer/Wine file locks.
const WINDOWS_RETRY_DELAYS_MS: [u64; 6] = [2, 5, 10, 18, 30, 45];

/// Connection health derived from `state.json` heartbeat age.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BridgeStatus {
    Connected,
    Reconnecting,
    Disconnected,
}

impl BridgeStatus {
    /// Returns `true` only when `Connected`.
    pub const fn is_connected(self) -> bool {
        matches!(self, Self::Connected)
    }

    /// Returns `true` when heartbeat is stale or absent (`Reconnecting` or `Disconnected`).
    pub const fn is_stale(self) -> bool {
        !self.is_connected()
    }
}

/// Cross-platform MT5 `Common/Files` directory candidates in priority order.
pub fn discover_common_files_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    // Windows native `%APPDATA%\MetaQuotes\Terminal\Common\Files`
    if let Some(appdata) = std::env::var_os("APPDATA") {
        if !appdata.is_empty() {
            candidates.push(
                PathBuf::from(appdata)
                    .join("MetaQuotes")
                    .join("Terminal")
                    .join("Common")
                    .join("Files"),
            );
        }
    }

    // Linux / macOS Wine, MT5 Linux installer, Bottles, CrossOver
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        // Direct prefixes (~/.mt5, ~/.wine)
        for prefix in [".mt5", ".wine"] {
            collect_drive_c_common_files(&home.join(prefix), &mut candidates);
        }

        // Bottles native and Flatpak
        for bottles_root in [
            home.join(".local/share/bottles/bottles"),
            home.join(".var/app/com.usebottles.bottles/data/bottles/bottles"),
        ] {
            collect_prefix_children_common_files(&bottles_root, &mut candidates);
        }

        // CrossOver (Linux & macOS)
        for cx_root in [
            home.join(".cxoffice"),
            home.join("Library/Application Support/CrossOver/Bottles"),
        ] {
            collect_prefix_children_common_files(&cx_root, &mut candidates);
        }
    }

    // Custom XDG_DATA_HOME Bottles on Linux
    if let Some(xdg_data) = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from) {
        collect_prefix_children_common_files(&xdg_data.join("bottles/bottles"), &mut candidates);
    }

    candidates
}

fn collect_prefix_children_common_files(parent: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    for prefix in dirs {
        collect_drive_c_common_files(&prefix, out);
    }
}

fn collect_drive_c_common_files(prefix: &Path, out: &mut Vec<PathBuf>) {
    let users_dir = prefix.join("drive_c").join("users");
    let Ok(users) = fs::read_dir(users_dir) else {
        return;
    };
    let mut user_dirs: Vec<PathBuf> = users
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    user_dirs.sort();
    for user in user_dirs {
        let candidate = user
            .join("AppData")
            .join("Roaming")
            .join("MetaQuotes")
            .join("Terminal")
            .join("Common")
            .join("Files");
        out.push(candidate);
    }
}

/// Discovers the MT5 `Common/Files` directory, honoring an explicit user override first.
///
/// If `override_path` points directly to a `.../CleanReplay` folder, the parent `Common/Files`
/// path is normalized automatically when possible; otherwise the explicit directory is accepted
/// directly if it exists.
pub fn discover_common_files_path(override_path: Option<&Path>) -> Option<PathBuf> {
    if let Some(explicit) = override_path {
        if !explicit.as_os_str().is_empty() {
            if explicit.exists() {
                if explicit
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(CLEANREPLAY_DIR_NAME))
                {
                    if let Some(parent) = explicit.parent() {
                        return Some(parent.to_path_buf());
                    }
                }
                return Some(explicit.to_path_buf());
            }
            return None;
        }
    }

    let candidates = discover_common_files_candidates();
    candidates.into_iter().find(|p| p.is_dir())
}

/// Numbered atomic file mailbox anchored at `<CommonFiles>/CleanReplay/`.
#[derive(Debug, Clone)]
pub struct Mailbox {
    root: PathBuf,
    next_cmd_seq: u64,
    last_evt_seq: u64,
    ea_instance_id: Option<i64>,
    retired_ea_instance_ids: VecDeque<i64>,
    ea_restarted: bool,
    last_heartbeat: Option<BridgeHeartbeat>,
    last_hb_bytes: Option<Vec<u8>>,
    last_hb_mtime: Option<SystemTime>,
    last_hb_observed_at: Option<Instant>,
    stale_after_ms: i64,
    disconnect_after_ms: i64,
    quarantined_errors: Vec<String>,
}

impl Mailbox {
    /// Opens (and initializes if needed) `<common_files_dir>/CleanReplay/`.
    pub fn open(common_files_dir: impl AsRef<Path>) -> Result<Self> {
        let common = common_files_dir.as_ref();
        let root = if common
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(CLEANREPLAY_DIR_NAME))
        {
            common.to_path_buf()
        } else {
            common.join(CLEANREPLAY_DIR_NAME)
        };
        Self::from_root(root)
    }

    /// Opens (and initializes if needed) an explicit `CleanReplay` mailbox root directory.
    pub fn from_root(cleanreplay_root: impl AsRef<Path>) -> Result<Self> {
        let root = cleanreplay_root.as_ref().to_path_buf();
        if root.as_os_str().is_empty() {
            return Err(BridgeError::InvalidPath(
                "mailbox root cannot be empty".to_string(),
            ));
        }

        fs::create_dir_all(&root)?;
        for sub in [CMDS_DIR, EVTS_DIR, BATCHES_DIR, DRAWINGS_DIR, TEMPLATES_DIR] {
            fs::create_dir_all(root.join(sub))?;
        }

        Ok(Self {
            root,
            next_cmd_seq: 1,
            last_evt_seq: 0,
            ea_instance_id: None,
            retired_ea_instance_ids: VecDeque::with_capacity(32),
            ea_restarted: false,
            last_heartbeat: None,
            last_hb_bytes: None,
            last_hb_mtime: None,
            last_hb_observed_at: None,
            stale_after_ms: DEFAULT_WATCHDOG_STALE_MS,
            disconnect_after_ms: DEFAULT_WATCHDOG_DISCONNECT_MS,
            quarantined_errors: Vec::new(),
        })
    }

    /// Discovers MT5 `Common/Files` (or uses `override_path`) and opens `<CommonFiles>/CleanReplay/`.
    pub fn discover_and_open(override_path: Option<&Path>) -> Result<Self> {
        let common =
            discover_common_files_path(override_path).ok_or(BridgeError::CommonFilesNotFound)?;
        Self::open(common)
    }

    /// Overrides the heartbeat watchdog thresholds (`stale_after_ms`, `disconnect_after_ms`).
    pub fn with_watchdog_thresholds(mut self, stale_after_ms: i64, disconnect_after_ms: i64) -> Self {
        self.stale_after_ms = stale_after_ms.max(0);
        self.disconnect_after_ms = disconnect_after_ms.max(self.stale_after_ms);
        self
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn cmds_dir(&self) -> PathBuf {
        self.root.join(CMDS_DIR)
    }

    pub fn evts_dir(&self) -> PathBuf {
        self.root.join(EVTS_DIR)
    }

    pub fn batches_dir(&self) -> PathBuf {
        self.root.join(BATCHES_DIR)
    }

    pub fn drawings_dir(&self) -> PathBuf {
        self.root.join(DRAWINGS_DIR)
    }

    pub fn templates_dir(&self) -> PathBuf {
        self.root.join(TEMPLATES_DIR)
    }

    pub fn state_path(&self) -> PathBuf {
        self.root.join(STATE_FILE)
    }

    pub fn hotkeys_path(&self) -> PathBuf {
        self.root.join(HOTKEYS_FILE)
    }

    pub fn next_cmd_seq(&self) -> u64 {
        self.next_cmd_seq
    }

    pub fn last_evt_seq(&self) -> u64 {
        self.last_evt_seq
    }

    pub fn take_quarantined_errors(&mut self) -> Vec<String> {
        std::mem::take(&mut self.quarantined_errors)
    }

    fn quarantine_event_file(&mut self, path: &Path, reason: String) {
        let bad_dir = self.evts_dir().join("bad");
        let _ = fs::create_dir_all(&bad_dir);
        if let Some(name) = path.file_name() {
            let dst = bad_dir.join(name);
            if fs::rename(path, &dst).is_err() {
                let _ = remove_file_with_retry(path);
            }
        } else {
            let _ = remove_file_with_retry(path);
        }
        self.quarantined_errors.push(reason);
    }

    /// Synchronizes sequence numbers with an already-running MT5 EA instance on desktop startup.
    ///
    /// Prevents the desktop restart deadlock where `cmd_1..cmd_N` would be silently deleted by an
    /// EA whose `g_last_cmd_seq` is already `N`, and clears stale leftover commands/batches from a
    /// previous crashed desktop process.
    pub fn sync_for_new_desktop_session(&mut self) {
        let mut max_cmd = 0u64;
        let mut has_ea_cmd_seq = false;
        if let Ok(Some(hb)) = self.read_heartbeat() {
            self.ea_instance_id = hb.ea_instance_id;
            if let Some(c) = hb.last_cmd_seq {
                max_cmd = max_cmd.max(c);
                has_ea_cmd_seq = true;
            }
            if let Some(e) = hb.last_evt_seq {
                self.last_evt_seq = self.last_evt_seq.max(e);
            }
        }

        if let Ok(entries) = fs::read_dir(self.cmds_dir()) {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Some(seq) = parse_numbered_json_name(&p, "cmd_") {
                    max_cmd = max_cmd.max(seq);
                }
                if p.is_file() {
                    let _ = remove_file_with_retry(&p);
                }
            }
        }
        let _ = self.cleanup_batches();

        if let Ok(entries) = fs::read_dir(self.evts_dir()) {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Some(seq) = parse_numbered_json_name(&p, "evt_") {
                    self.last_evt_seq = self.last_evt_seq.max(seq);
                    if let Ok(Some(bytes)) = read_bytes_if_present_with_retry(&p) {
                        if let Ok(evt) = serde_json::from_slice::<IpcEvent>(&bytes) {
                            max_cmd = max_cmd.max(evt.ack_cmd_seq);
                        }
                    }
                    let _ = remove_file_with_retry(&p);
                }
            }
        }

        self.next_cmd_seq = if has_ea_cmd_seq {
            max_cmd.saturating_add(1).max(1)
        } else {
            // Legacy EA heartbeat without last_cmd_seq: jump to a fresh monotonic UTC-ms epoch
            // so stale g_last_cmd_seq in a running EA can never silently delete new commands.
            let epoch_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(1_000_000);
            epoch_ms.max(max_cmd.saturating_add(1))
        };
        self.ea_restarted = false;
        self.retired_ea_instance_ids.clear();
    }

    fn observe_ea_instance(&mut self, inst: i64, reset_evt_seq_to: Option<u64>) -> bool {
        match self.ea_instance_id {
            None => {
                self.ea_instance_id = Some(inst);
                true
            }
            Some(cur) if cur == inst => true,
            Some(cur) => {
                // Never flip back to an already-retired EA instance (prevents stale evt_*.json storms)
                if self.retired_ea_instance_ids.contains(&inst) {
                    return false;
                }
                if self.retired_ea_instance_ids.len() >= 32 {
                    self.retired_ea_instance_ids.pop_front();
                }
                self.retired_ea_instance_ids.push_back(cur);
                self.ea_instance_id = Some(inst);
                if let Some(seq) = reset_evt_seq_to {
                    self.last_evt_seq = seq;
                }
                self.ea_restarted = true;
                true
            }
        }
    }

    /// Returns `true` once if the MT5 EA restarted (new `ea_instance_id` observed).
    pub fn take_ea_restarted(&mut self) -> bool {
        std::mem::replace(&mut self.ea_restarted, false)
    }

    pub fn last_heartbeat(&self) -> Option<&BridgeHeartbeat> {
        self.last_heartbeat.as_ref()
    }

    /// Writes `ticks` as a `CRTB` v1 binary batch to `batches/batch_<seq>.bin` atomically.
    ///
    /// Returns the relative mailbox path `"batches/batch_<seq>.bin"`.
    pub fn write_batch(&self, seq: u64, ticks: &[RawMqlTickWire]) -> Result<String> {
        if seq == 0 {
            return Err(BridgeError::InvalidSeq(seq));
        }
        let rel = format!("{BATCHES_DIR}/batch_{seq}.bin");
        let dst = self.root.join(&rel);
        let bytes = encode_batch(ticks)?;
        atomic_write_bytes(&dst, &bytes)?;
        Ok(rel)
    }

    /// Law 3: writes an immutable epoch-and-attempt-scoped batch file so retries/partial resends
    /// NEVER overwrite a file MT5 may still be reading (`batches/batch_<epoch>_<seq>_a<attempt>.bin`).
    pub fn write_batch_attempt(
        &self,
        epoch: u64,
        seq: u64,
        attempt: u32,
        ticks: &[RawMqlTickWire],
    ) -> Result<String> {
        if seq == 0 {
            return Err(BridgeError::InvalidSeq(seq));
        }
        let rel = format!("{BATCHES_DIR}/batch_{epoch}_{seq}_a{attempt}.bin");
        let dst = self.root.join(&rel);
        let bytes = encode_batch(ticks)?;
        atomic_write_bytes(&dst, &bytes)?;
        Ok(rel)
    }

    /// Writes `cmd` atomically as UTF-8 JSON to `cmds/cmd_<seq>.json`.
    ///
    /// If `cmd.seq == 0`, the next monotonic sequence number is assigned automatically.
    /// Returns the written command sequence number.
    pub fn write_command(&mut self, mut cmd: IpcCommand) -> Result<u64> {
        if cmd.seq == 0 {
            cmd.seq = self.next_cmd_seq;
        }
        cmd.validate()?;
        self.next_cmd_seq = self.next_cmd_seq.max(cmd.seq.saturating_add(1));

        let dst = self.cmds_dir().join(format!("cmd_{}.json", cmd.seq));
        let json_bytes = serde_json::to_vec(&cmd)?;
        atomic_write_bytes(&dst, &json_bytes)?;
        Ok(cmd.seq)
    }

    /// Scans `evts/evt_*.json` in ascending numeric `<seq>` order, ingests events with
    /// `seq > last_evt_seq`, and deletes ingested `evt_<seq>.json` files.
    pub fn poll_events(&mut self) -> Result<Vec<IpcEvent>> {
        let evts_dir = self.evts_dir();
        let mut numbered: Vec<(u64, PathBuf)> = Vec::new();

        for entry in fs::read_dir(&evts_dir)? {
            let entry = entry?;
            let path = entry.path();
            if let Some(seq) = parse_numbered_json_name(&path, "evt_") {
                numbered.push((seq, path));
            }
        }

        numbered.sort_unstable_by_key(|(seq, _)| *seq);

        let mut events = Vec::new();
        for (seq, path) in numbered {
            let bytes = match read_bytes_if_present_with_retry(&path) {
                Ok(Some(b)) => b,
                Ok(None) => continue,
                // Stop advancing last_evt_seq if a file is transiently locked so it is NEVER skipped!
                Err(_) => break,
            };
            let mut event_opt: Option<IpcEvent> = None;
            let mut parse_err: Option<serde_json::Error> = None;
            let mut vanished = false;
            for retry in 0..3 {
                let raw = if retry == 0 {
                    bytes.clone()
                } else {
                    thread::sleep(Duration::from_millis(5 * retry as u64));
                    match read_bytes_if_present_with_retry(&path) {
                        Ok(Some(b)) => b,
                        Ok(None) => {
                            vanished = true;
                            break;
                        }
                        Err(_) => break,
                    }
                };
                match serde_json::from_slice::<IpcEvent>(&raw) {
                    Ok(ev) => {
                        event_opt = Some(ev);
                        break;
                    }
                    Err(e) => parse_err = Some(e),
                }
            }
            if vanished {
                continue;
            }
            let event: IpcEvent = match event_opt {
                Some(ev) => ev,
                None => {
                    let e = parse_err.expect("parse error recorded");
                    let msg = format!(
                        "quarantined unreadable event {}: {e}",
                        path.file_name().and_then(|s| s.to_str()).unwrap_or("evt")
                    );
                    self.quarantine_event_file(&path, msg);
                    continue;
                }
            };
            if let Err(e) = event.validate() {
                let msg = format!(
                    "quarantined invalid event {}: {e}",
                    path.file_name().and_then(|s| s.to_str()).unwrap_or("evt")
                );
                self.quarantine_event_file(&path, msg);
                continue;
            }

            // If MT5 EA restarted (new non-retired ea_instance_id), accept its fresh sequence;
            // discard lingering events from an already-retired EA instance.
            if let Some(inst) = event.ea_instance_id {
                if !self.observe_ea_instance(inst, Some(0)) {
                    let _ = remove_file_with_retry(&path);
                    continue;
                }
            }

            if seq <= self.last_evt_seq {
                let _ = remove_file_with_retry(&path);
                continue;
            }

            self.last_evt_seq = seq;
            events.push(event);
            // Best-effort cleanup: if Windows AV temporarily locks the file, next poll deduplicates via seq <= last_evt_seq
            let _ = remove_file_with_retry(&path);
        }

        Ok(events)
    }

    /// Atomically writes `hotkeys.json` as UTF-8 JSON.
    pub fn write_hotkeys(&self, config: &HotkeysConfig) -> Result<()> {
        if config.protocol != crate::IPC_PROTOCOL_VERSION {
            return Err(BridgeError::InvalidProtocolVersion {
                expected: crate::IPC_PROTOCOL_VERSION,
                actual: config.protocol,
            });
        }
        let json_bytes = serde_json::to_vec(config)?;
        atomic_write_bytes(&self.hotkeys_path(), &json_bytes)
    }

    /// Reads and caches `state.json` if present. Returns `Ok(None)` when `state.json` does not exist.
    pub fn read_heartbeat(&mut self) -> Result<Option<BridgeHeartbeat>> {
        let state_path = self.state_path();
        let mtime = fs::metadata(&state_path).ok().and_then(|m| m.modified().ok());
        let mut hb_opt: Option<(BridgeHeartbeat, Vec<u8>)> = None;
        let mut last_err: Option<serde_json::Error> = None;
        for retry in 0..3 {
            if retry > 0 {
                thread::sleep(Duration::from_millis(5 * retry as u64));
            }
            let Some(bytes) = read_bytes_if_present_with_retry(&state_path)? else {
                return Ok(None);
            };
            match serde_json::from_slice::<BridgeHeartbeat>(&bytes) {
                Ok(parsed) => {
                    hb_opt = Some((parsed, bytes));
                    break;
                }
                Err(e) => last_err = Some(e),
            }
        }
        let (hb, bytes): (BridgeHeartbeat, Vec<u8>) = match hb_opt {
            Some(pair) => pair,
            None => return Err(last_err.expect("heartbeat parse error recorded").into()),
        };
        if hb.protocol != crate::IPC_PROTOCOL_VERSION {
            return Err(BridgeError::InvalidProtocolVersion {
                expected: crate::IPC_PROTOCOL_VERSION,
                actual: hb.protocol,
            });
        }
        if let Some(inst) = hb.ea_instance_id {
            // ALWAYS reset last_evt_seq to 0 when observing a brand-new non-retired EA instance!
            // Using hb.last_evt_seq (highest written, not consumed) silently drops evt_1..evt_N!
            if !self.observe_ea_instance(inst, Some(0)) {
                return Ok(self.last_heartbeat.clone());
            }
        }
        if let Some(last_cmd) = hb.last_cmd_seq {
            if self.next_cmd_seq <= last_cmd {
                self.next_cmd_seq = last_cmd.saturating_add(1);
            }
        }
        let first_observation = self.last_hb_observed_at.is_none();
        let changed = first_observation
            || self.last_hb_bytes.as_deref() != Some(bytes.as_slice())
            || (mtime.is_some() && mtime != self.last_hb_mtime)
            || self.last_heartbeat.as_ref().is_some_and(|prev| {
                hb.ts_utc_ms != prev.ts_utc_ms
                    || hb.last_evt_seq != prev.last_evt_seq
                    || hb.last_cmd_seq != prev.last_cmd_seq
                    || hb.ea_instance_id != prev.ea_instance_id
            });
        if changed {
            let now = Instant::now();
            self.last_hb_observed_at = if first_observation {
                // On first observation, seed age from host-OS file mtime (never MT5 wall clock)
                // so a stale state.json left over from a closed terminal starts Disconnected.
                match mtime.and_then(|mt| SystemTime::now().duration_since(mt).ok()) {
                    Some(age) if age.as_millis() > self.disconnect_after_ms as u128 => None,
                    Some(age) => now.checked_sub(age).or(Some(now)),
                    None => Some(now),
                }
            } else {
                Some(now)
            };
            self.last_hb_bytes = Some(bytes);
            self.last_hb_mtime = mtime;
        }
        self.last_heartbeat = Some(hb.clone());
        Ok(Some(hb))
    }

    /// Evaluates heartbeat freshness using host-side monotonic `Instant` of the last observed
    /// heartbeat change (content / mtime / sequence), immune to MT5/Wine wall-clock skew.
    /// `_now_ms` is retained for signature compatibility.
    pub fn watchdog_status(&self, _now_ms: i64) -> BridgeStatus {
        let Some(observed_at) = self.last_hb_observed_at else {
            return BridgeStatus::Disconnected;
        };
        let age_ms = observed_at.elapsed().as_millis().min(i64::MAX as u128) as i64;
        if age_ms <= self.stale_after_ms {
            BridgeStatus::Connected
        } else if age_ms <= self.disconnect_after_ms {
            BridgeStatus::Reconnecting
        } else {
            BridgeStatus::Disconnected
        }
    }

    /// Deletes leftover `batches/batch_*.bin` files, returning the count removed.
    pub fn cleanup_batches(&self) -> Result<usize> {
        let mut removed = 0usize;
        for entry in fs::read_dir(self.batches_dir())? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() {
                remove_file_with_retry(&path)?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Purges queued `load_batch` command files (and their referenced `.bin` payloads).
    /// When `min_epoch` is `None`, all pending `load_batch` commands and leftover batch files are removed;
    /// when `Some(epoch)`, only commands carrying an older `epoch < min_epoch` are purged.
    pub fn purge_pending_load_batches(&self, min_epoch: Option<u64>) -> Result<usize> {
        let mut removed = 0usize;
        if let Ok(entries) = fs::read_dir(self.cmds_dir()) {
            for entry in entries.flatten() {
                let path = entry.path();
                if parse_numbered_json_name(&path, "cmd_").is_none() {
                    continue;
                }
                let Ok(Some(bytes)) = read_bytes_if_present_with_retry(&path) else {
                    continue;
                };
                let Ok(cmd) = serde_json::from_slice::<IpcCommand>(&bytes) else {
                    continue;
                };
                if cmd.action != crate::protocol::IpcAction::LoadBatch {
                    continue;
                }
                let cmd_epoch = cmd
                    .payload
                    .get("epoch")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let should_purge = match min_epoch {
                    None => true,
                    Some(min_ep) => cmd_epoch > 0 && cmd_epoch < min_ep,
                };
                if !should_purge {
                    continue;
                }
                if let Some(rel) = cmd.payload.get("batch_file").and_then(|v| v.as_str()) {
                    if !rel.contains("..") && rel.starts_with("batches/") {
                        let _ = remove_file_with_retry(&self.root.join(rel));
                    }
                }
                let _ = remove_file_with_retry(&path);
                removed += 1;
            }
        }
        if min_epoch.is_none() {
            let _ = self.cleanup_batches();
        }
        Ok(removed)
    }
}

fn parse_numbered_json_name(path: &Path, prefix: &str) -> Option<u64> {
    let name = path.file_name()?.to_str()?;
    let rest = name.strip_prefix(prefix)?.strip_suffix(".json")?;
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    rest.parse::<u64>().ok()
}

/// Atomically writes `bytes` to `target` via `<target>.tmp -> sync_all() -> rename` with `5x` retry.
pub fn atomic_write_bytes(target: &Path, bytes: &[u8]) -> Result<()> {
    let parent = target.parent().ok_or_else(|| {
        BridgeError::InvalidPath(format!("target path has no parent: {}", target.display()))
    })?;
    fs::create_dir_all(parent)?;

    let file_name = target.file_name().and_then(|n| n.to_str()).ok_or_else(|| {
        BridgeError::InvalidPath(format!("invalid UTF-8 file name: {}", target.display()))
    })?;
    let seq = MAILBOX_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(
        ".{file_name}.{}.{seq}.tmp",
        std::process::id()
    ));

    let write_res = (|| -> io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err.into());
    }

    if let Err(err) = rename_with_retry(&tmp_path, target) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err.into());
    }
    Ok(())
}

fn is_retryable_windows_lock(err: &io::Error) -> bool {
    if err.kind() == io::ErrorKind::PermissionDenied {
        return true;
    }
    // ERROR_ACCESS_DENIED (5), ERROR_SHARING_VIOLATION (32), ERROR_LOCK_VIOLATION (33), ERROR_USER_MAPPED_FILE (1224)
    matches!(err.raw_os_error(), Some(5 | 32 | 33 | 1224))
}

fn rename_with_retry(src: &Path, dst: &Path) -> io::Result<()> {
    for (attempt, &delay_ms) in WINDOWS_RETRY_DELAYS_MS.iter().enumerate() {
        match fs::rename(src, dst) {
            Ok(()) => return Ok(()),
            Err(err) if is_retryable_windows_lock(&err) && attempt < WINDOWS_RETRY_DELAYS_MS.len() - 1 => {
                thread::sleep(Duration::from_millis(delay_ms));
            }
            Err(err) if is_retryable_windows_lock(&err) => {
                thread::sleep(Duration::from_millis(delay_ms));
                return fs::rename(src, dst);
            }
            Err(err) => return Err(err),
        }
    }
    fs::rename(src, dst)
}

fn read_bytes_if_present_with_retry(path: &Path) -> io::Result<Option<Vec<u8>>> {
    for (attempt, &delay_ms) in WINDOWS_RETRY_DELAYS_MS.iter().enumerate() {
        match fs::read(path) {
            Ok(bytes) => return Ok(Some(bytes)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(err) if is_retryable_windows_lock(&err) => {
                let _ = attempt;
                thread::sleep(Duration::from_millis(delay_ms));
            }
            Err(err) => return Err(err),
        }
    }
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

fn remove_file_with_retry(path: &Path) -> io::Result<()> {
    for &delay_ms in &WINDOWS_RETRY_DELAYS_MS {
        match fs::remove_file(path) {
            Ok(()) => return Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(err) if is_retryable_windows_lock(&err) => {
                thread::sleep(Duration::from_millis(delay_ms));
            }
            Err(err) => return Err(err),
        }
    }
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

#[allow(dead_code)]
fn _ensure_file_handle_sync(_f: &File) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{HotkeyBinding, IpcAction, IpcEventKind};
    use crate::tick::decode_batch;
    use serde_json::json;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let n = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "cleanreplay_bridge_test_{label}_{}_{n}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("create temp dir");
            Self { path: dir }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn mailbox_writes_numbered_commands_and_utf8_hotkeys_atomically() {
        let tmp = TempDir::new("cmds");
        let mut mbox = Mailbox::open(&tmp.path).expect("open mailbox");

        assert!(mbox.cmds_dir().is_dir());
        assert!(mbox.evts_dir().is_dir());
        assert!(mbox.batches_dir().is_dir());
        assert!(mbox.drawings_dir().is_dir());
        assert!(mbox.templates_dir().is_dir());

        let seq1 = mbox
            .write_command(IpcCommand::new(0, 1_000, IpcAction::Ping, json!({})))
            .expect("write cmd 1");
        let seq2 = mbox
            .write_command(IpcCommand::new(
                0,
                1_010,
                IpcAction::SetObject,
                json!({"namespace": "target-markers", "id": "1", "text": "EUR/USD € — ✓"}),
            ))
            .expect("write cmd 2");
        assert_eq!(seq1, 1);
        assert_eq!(seq2, 2);
        assert!(mbox.cmds_dir().join("cmd_1.json").is_file());
        assert!(mbox.cmds_dir().join("cmd_2.json").is_file());
        assert!(!mbox.cmds_dir().join("cmd_1.json.tmp").exists());

        let cmd2_str =
            fs::read_to_string(mbox.cmds_dir().join("cmd_2.json")).expect("read UTF-8 cmd_2");
        assert!(cmd2_str.contains("EUR/USD € — ✓"));

        let hk = HotkeysConfig::new(
            2_000,
            vec![HotkeyBinding {
                key: "Space".to_string(),
                ctrl: false,
                shift: false,
                alt: false,
                command_id: "replay.toggle".to_string(),
            }],
        );
        mbox.write_hotkeys(&hk).expect("write hotkeys");
        let hk_back: HotkeysConfig =
            serde_json::from_slice(&fs::read(mbox.hotkeys_path()).expect("read hotkeys"))
                .expect("parse hotkeys");
        assert_eq!(hk_back, hk);
    }

    #[test]
    fn poll_events_sorts_numerically_deduplicates_and_deletes_ingested() {
        let tmp = TempDir::new("evts");
        let mut mbox = Mailbox::open(&tmp.path).expect("open mailbox");

        // Write seq 2, 10, and 1 out-of-order + a .tmp file that must be ignored.
        for (seq, kind) in [(10u64, "hotkey"), (2u64, "ack"), (1u64, "ack")] {
            let evt = json!({
                "protocol": 1,
                "seq": seq,
                "ack_cmd_seq": seq,
                "ts_utc_ms": 1_739_541_600_000i64 + (seq as i64),
                "event": kind,
                "payload": {}
            });
            fs::write(
                mbox.evts_dir().join(format!("evt_{seq}.json")),
                serde_json::to_vec(&evt).unwrap(),
            )
            .unwrap();
        }
        fs::write(mbox.evts_dir().join("evt_11.json.tmp"), b"{partial").unwrap();

        let first_poll = mbox.poll_events().expect("poll events");
        let seqs: Vec<u64> = first_poll.iter().map(|e| e.seq).collect();
        assert_eq!(seqs, vec![1, 2, 10]);
        assert_eq!(first_poll[2].event, IpcEventKind::Hotkey);
        assert_eq!(mbox.last_evt_seq(), 10);

        // Consumed evt files deleted; .tmp untouched
        assert!(!mbox.evts_dir().join("evt_1.json").exists());
        assert!(!mbox.evts_dir().join("evt_2.json").exists());
        assert!(!mbox.evts_dir().join("evt_10.json").exists());
        assert!(mbox.evts_dir().join("evt_11.json.tmp").is_file());

        // Stale seq <= 10 re-appearing is ignored and cleaned up
        let stale = json!({
            "protocol": 1,
            "seq": 10,
            "ack_cmd_seq": 10,
            "ts_utc_ms": 1_739_541_600_010i64,
            "event": "ack",
            "payload": {}
        });
        fs::write(
            mbox.evts_dir().join("evt_10.json"),
            serde_json::to_vec(&stale).unwrap(),
        )
        .unwrap();
        let second_poll = mbox.poll_events().expect("second poll");
        assert!(second_poll.is_empty());
        assert!(!mbox.evts_dir().join("evt_10.json").exists());
    }

    #[test]
    fn heartbeat_and_2000ms_watchdog_transitions() {
        let tmp = TempDir::new("hb");
        let mut mbox = Mailbox::open(&tmp.path)
            .expect("open mailbox")
            .with_watchdog_thresholds(400, 1200);

        // Missing state.json -> None & Disconnected
        assert!(mbox.read_heartbeat().expect("read missing").is_none());
        assert_eq!(mbox.watchdog_status(10_000), BridgeStatus::Disconnected);

        // Wildly skewed MT5 wall clock (ts_utc_ms=10_000) must still read Connected when freshly written
        let hb = json!({
            "protocol": 1,
            "ts_utc_ms": 10_000,
            "symbol": "RPL_DJI30",
            "chart_ids": [42],
            "last_time_msc": 1_739_541_600_250i64,
            "m1_bars": 20,
            "active_timer_ms": 16
        });
        atomic_write_bytes(&mbox.state_path(), &serde_json::to_vec(&hb).unwrap())
            .expect("write state.json");

        let parsed = mbox
            .read_heartbeat()
            .expect("read heartbeat")
            .expect("present");
        assert_eq!(parsed.ts_utc_ms, 10_000);
        assert_eq!(mbox.watchdog_status(9_999_999_999_999), BridgeStatus::Connected);

        // No heartbeat change past stale_after_ms (400ms) -> Reconnecting
        thread::sleep(Duration::from_millis(500));
        assert_eq!(mbox.read_heartbeat().expect("re-read unchanged").is_some(), true);
        assert_eq!(mbox.watchdog_status(10_000), BridgeStatus::Reconnecting);
        assert!(mbox.watchdog_status(10_000).is_stale());

        // Past disconnect_after_ms (1200ms) -> Disconnected
        thread::sleep(Duration::from_millis(800));
        assert_eq!(mbox.watchdog_status(10_000), BridgeStatus::Disconnected);

        // Heartbeat content change (even with still-skewed ts_utc_ms) -> Connected again
        let hb2 = json!({
            "protocol": 1,
            "ts_utc_ms": 10_001,
            "symbol": "RPL_DJI30",
            "chart_ids": [42],
            "last_time_msc": 1_739_541_600_250i64,
            "m1_bars": 21,
            "active_timer_ms": 16
        });
        atomic_write_bytes(&mbox.state_path(), &serde_json::to_vec(&hb2).unwrap())
            .expect("write updated state.json");
        assert!(mbox.read_heartbeat().expect("read updated").is_some());
        assert_eq!(mbox.watchdog_status(0), BridgeStatus::Connected);
    }

    #[test]
    fn batch_write_and_explicit_common_files_discovery() {
        let tmp = TempDir::new("batch_disc");
        let discovered = discover_common_files_path(Some(&tmp.path)).expect("explicit override");
        assert_eq!(discovered, tmp.path);

        let mbox = Mailbox::open(&discovered).expect("open");
        let ticks = vec![RawMqlTickWire::quote(
            1_739_541_600,
            1_739_541_600_250,
            44_600.125,
            44_601.375,
        )];
        let rel = mbox.write_batch(5, &ticks).expect("write batch");
        assert_eq!(rel, "batches/batch_5.bin");

        let raw = fs::read(mbox.root().join(&rel)).expect("read batch");
        assert_eq!(decode_batch(&raw).expect("decode"), ticks);

        assert_eq!(mbox.cleanup_batches().expect("cleanup"), 1);
        assert!(!mbox.root().join(&rel).exists());
    }

    #[test]
    fn concurrent_commands_and_mixed_events_never_overwrite() {
        let tmp = TempDir::new("concurrent");
        let mut mbox = Mailbox::open(&tmp.path).expect("open");

        for i in 1..=5 {
            let seq = mbox
                .write_command(IpcCommand::new(
                    0,
                    1_739_541_600_000 + i,
                    IpcAction::LoadBatch,
                    json!({"symbol": "RPL_DJI30", "batch_file": format!("batches/batch_{i}.bin"), "seq": i, "bulk": false}),
                ))
                .expect("write cmd");
            assert_eq!(seq, i as u64);
        }
        for i in 1..=5 {
            assert!(mbox.cmds_dir().join(format!("cmd_{i}.json")).is_file());
        }

        // Simulate MT5 writing concurrent ack, hotkey, and error events in evts/
        let evt_specs = [
            (1u64, "ack", json!({"added": 50})),
            (2u64, "hotkey", json!({"key": "Space", "vk": 32, "ctrl": false, "shift": false, "alt": false, "chart_id": 99, "commandId": "replay.toggle"})),
            (3u64, "error", json!({"action": "load_batch", "err_code": 5310, "message": "ERR_CUSTOM_TICKS_WRONG_ORDER", "batch_seq": 2})),
        ];
        for (seq, kind, payload) in evt_specs {
            let raw = json!({
                "protocol": 1,
                "seq": seq,
                "ack_cmd_seq": seq,
                "ts_utc_ms": 1_739_541_600_000i64 + (seq as i64),
                "event": kind,
                "payload": payload
            });
            atomic_write_bytes(
                &mbox.evts_dir().join(format!("evt_{seq}.json")),
                &serde_json::to_vec(&raw).unwrap(),
            )
            .unwrap();
        }

        let events = mbox.poll_events().expect("poll concurrent events");
        assert_eq!(events.len(), 3);
        assert_eq!(events[0].event, IpcEventKind::Ack);
        assert_eq!(events[1].as_hotkey().unwrap().unwrap().command_id, "replay.toggle");
        assert_eq!(events[2].as_error().unwrap().unwrap().err_code, 5310);
    }

    #[test]
    fn poll_events_quarantines_invalid_event_and_keeps_valid_neighbors() {
        let tmp = TempDir::new("quarantine_bad_evt");
        let mut mbox = Mailbox::open(&tmp.path).expect("open");

        let valid1 = json!({
            "protocol": 1,
            "seq": 1,
            "ts_utc_ms": 1000,
            "event": "ack",
            "payload": { "batch_seq": 1, "added": 10 }
        });
        let bad_proto = json!({
            "protocol": 999,
            "seq": 2,
            "ts_utc_ms": 1001,
            "event": "ack",
            "payload": { "batch_seq": 2 }
        });
        let valid3 = json!({
            "protocol": 1,
            "seq": 3,
            "ts_utc_ms": 1002,
            "event": "ack",
            "payload": { "batch_seq": 3, "added": 10 }
        });

        fs::write(mbox.evts_dir().join("evt_1.json"), serde_json::to_vec(&valid1).unwrap()).unwrap();
        fs::write(mbox.evts_dir().join("evt_2.json"), serde_json::to_vec(&bad_proto).unwrap()).unwrap();
        fs::write(mbox.evts_dir().join("evt_3.json"), serde_json::to_vec(&valid3).unwrap()).unwrap();

        let events = mbox.poll_events().expect("poll must not abort on poisoned file");
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].seq, 1);
        assert_eq!(events[1].seq, 3);
        assert!(mbox.evts_dir().join("bad").join("evt_2.json").is_file());
        assert!(!mbox.evts_dir().join("evt_2.json").exists());
        let q = mbox.take_quarantined_errors();
        assert_eq!(q.len(), 1);
        assert!(q[0].contains("evt_2.json"));
    }

    #[test]
    fn wine_and_bottles_common_files_collection_finds_nested_prefixes() {
        let tmp = TempDir::new("wine_discovery");
        let bottles_root = tmp.path.join("bottles");
        let target_common = bottles_root
            .join("MT5Bottle")
            .join("drive_c")
            .join("users")
            .join("trader")
            .join("AppData")
            .join("Roaming")
            .join("MetaQuotes")
            .join("Terminal")
            .join("Common")
            .join("Files");
        fs::create_dir_all(&target_common).unwrap();

        let mut found = Vec::new();
        collect_prefix_children_common_files(&bottles_root, &mut found);
        assert_eq!(found, vec![target_common]);
        assert!(!discover_common_files_candidates().is_empty() || std::env::var_os("APPDATA").is_none());
    }

    #[test]
    fn desktop_restart_sync_and_ea_instance_restart_never_deadlock() {
        let tmp = TempDir::new("restart_sync");
        let mut mbox = Mailbox::open(&tmp.path).expect("open");

        // Simulate running EA at last_cmd_seq=108, last_evt_seq=108, ea_instance_id=5000
        let hb = json!({
            "protocol": 1,
            "ts_utc_ms": 10_000,
            "symbol": "RPL_DJI30",
            "chart_ids": [123],
            "last_time_msc": 1_645_703_999_008i64,
            "m1_bars": 124,
            "active_timer_ms": 200,
            "ea_instance_id": 5000,
            "last_cmd_seq": 108,
            "last_evt_seq": 108
        });
        atomic_write_bytes(&mbox.state_path(), &serde_json::to_vec(&hb).unwrap()).unwrap();
        // Leave stale cmd_100 and evt_108 on disk
        fs::write(mbox.cmds_dir().join("cmd_100.json"), b"{}").unwrap();
        fs::write(
            mbox.evts_dir().join("evt_108.json"),
            br#"{"protocol":1,"seq":108,"ack_cmd_seq":108,"ts_utc_ms":1,"event":"ack","payload":{}}"#,
        )
        .unwrap();

        mbox.sync_for_new_desktop_session();
        assert_eq!(mbox.next_cmd_seq(), 109, "desktop must continue past EA last_cmd_seq=108");
        assert!(!mbox.cmds_dir().join("cmd_100.json").exists());
        assert!(!mbox.evts_dir().join("evt_108.json").exists());

        // Now simulate EA restarting with new ea_instance_id=9000 and fresh evt_1.json!
        let evt1 = json!({
            "protocol": 1,
            "seq": 1,
            "ack_cmd_seq": 109,
            "ea_instance_id": 9000,
            "ts_utc_ms": 11_000,
            "event": "ack",
            "payload": {"batch_seq": 1}
        });
        atomic_write_bytes(
            &mbox.evts_dir().join("evt_1.json"),
            &serde_json::to_vec(&evt1).unwrap(),
        )
        .unwrap();

        let polled = mbox.poll_events().expect("poll after EA restart");
        assert_eq!(polled.len(), 1, "evt_1 from restarted EA must NOT be dropped");
        assert_eq!(polled[0].seq, 1);
        assert!(mbox.take_ea_restarted());
        assert!(!mbox.take_ea_restarted());
    }

    #[test]
    fn test_wave5_heartbeat_new_ea_keeps_evt1_and_batch_attempt_filename() {
        let tmp = TempDir::new("wave5_hb_evt1");
        let mut mbox = Mailbox::open(&tmp.path).expect("open mailbox");

        let hb1 = json!({
            "protocol": 1,
            "ts_utc_ms": 10_000,
            "symbol": "RPL_EURUSD",
            "ea_instance_id": 1001,
            "last_cmd_seq": 10,
            "last_evt_seq": 50
        });
        atomic_write_bytes(&mbox.state_path(), &serde_json::to_vec(&hb1).unwrap()).unwrap();
        mbox.read_heartbeat().unwrap();
        // Simulate polling evt_50 on old EA
        atomic_write_bytes(
            &mbox.evts_dir().join("evt_50.json"),
            br#"{"protocol":1,"seq":50,"ea_instance_id":1001,"ts_utc_ms":10001,"event":"ack","payload":{}}"#,
        )
        .unwrap();
        assert_eq!(mbox.poll_events().unwrap().len(), 1);

        // Now heartbeat reports new EA instance (2002) with fresh evt_1 already written
        let hb2 = json!({
            "protocol": 1,
            "ts_utc_ms": 11_000,
            "symbol": "RPL_EURUSD",
            "ea_instance_id": 2002,
            "last_cmd_seq": 0,
            "last_evt_seq": 1
        });
        atomic_write_bytes(&mbox.state_path(), &serde_json::to_vec(&hb2).unwrap()).unwrap();
        atomic_write_bytes(
            &mbox.evts_dir().join("evt_1.json"),
            br#"{"protocol":1,"seq":1,"ea_instance_id":2002,"ts_utc_ms":11001,"event":"ack","payload":{"batch_seq":1}}"#,
        )
        .unwrap();
        mbox.read_heartbeat().unwrap();
        assert!(mbox.take_ea_restarted());
        let polled = mbox.poll_events().unwrap();
        assert_eq!(polled.len(), 1, "evt_1 after heartbeat EA restart must NOT be dropped");
        assert_eq!(polled[0].seq, 1);

        // Law 3 batch attempt naming & CRC integrity
        let ticks = vec![RawMqlTickWire::quote(1_730_000_000, 1_730_000_000_000, 1.10, 1.11)];
        let rel = mbox.write_batch_attempt(7, 42, 3, &ticks).unwrap();
        assert_eq!(rel, "batches/batch_7_42_a3.bin");
        let raw = fs::read(mbox.root().join(&rel)).unwrap();
        assert_eq!(decode_batch(&raw).unwrap(), ticks);
    }

    #[test]
    fn test_wave5_strict_protocol_and_mailbox_traversal_reject() {
        // Missing protocol field on incoming event/heartbeat must fail deserialization
        let missing_evt = br#"{"seq":1,"ts_utc_ms":100,"event":"ack","payload":{}}"#;
        assert!(serde_json::from_slice::<IpcEvent>(missing_evt).is_err());
        let missing_hb = br#"{"ts_utc_ms":100}"#;
        assert!(serde_json::from_slice::<BridgeHeartbeat>(missing_hb).is_err());

        // Path traversal and bare filenames without required subdir prefix must fail validate()
        for bad in ["../secret.bin", "batches/../../evil.bin", "C:\\abs.bin", "other/file.bin", "bare_batch.bin"] {
            let cmd = IpcCommand::new(
                1,
                1000,
                IpcAction::LoadBatch,
                json!({ "symbol": "RPL_EURUSD", "batch_file": bad, "seq": 1, "bulk": false }),
            );
            assert!(cmd.validate().is_err(), "expected traversal rejection for {bad}");
        }
    }

    #[test]
    fn purge_pending_load_batches_removes_only_stale_or_all() {
        let tmp = TempDir::new("purge_stale_batches");
        let mut mbox = Mailbox::open(&tmp.path).expect("open mailbox");
        let ticks = vec![RawMqlTickWire::quote(1_730_000_000, 1_730_000_000_000, 1.10, 1.11)];
        let rel_old = mbox.write_batch_attempt(2, 1, 1, &ticks).unwrap();
        let rel_new = mbox.write_batch_attempt(5, 2, 1, &ticks).unwrap();
        mbox.write_command(IpcCommand::new(
            0, 1000, IpcAction::LoadBatch,
            json!({ "symbol": "RPL_DJI30", "batch_file": rel_old, "seq": 1, "epoch": 2, "bulk": true }),
        )).unwrap();
        mbox.write_command(IpcCommand::new(
            0, 1001, IpcAction::LoadBatch,
            json!({ "symbol": "RPL_DJI30", "batch_file": rel_new, "seq": 2, "epoch": 5, "bulk": true }),
        )).unwrap();
        mbox.write_command(IpcCommand::new(
            0, 1002, IpcAction::Ping, json!({}),
        )).unwrap();

        assert_eq!(mbox.purge_pending_load_batches(Some(5)).unwrap(), 1);
        assert!(!mbox.root().join(&rel_old).exists());
        assert!(mbox.root().join(&rel_new).exists());
        assert!(mbox.cmds_dir().join("cmd_2.json").exists());
        assert!(mbox.cmds_dir().join("cmd_3.json").exists());

        assert_eq!(mbox.purge_pending_load_batches(None).unwrap(), 1);
        assert!(!mbox.root().join(&rel_new).exists());
        assert!(!mbox.cmds_dir().join("cmd_2.json").exists());
        assert!(mbox.cmds_dir().join("cmd_3.json").exists(), "non-batch commands must stay");
    }
}
