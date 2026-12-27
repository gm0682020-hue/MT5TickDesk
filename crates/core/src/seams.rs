use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, RwLock};
use std::thread;
use std::time::Duration;

use chrono::{DateTime, NaiveDate, NaiveTime, Offset};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use crate::ctf::{derive_symbol_from_path, CtfReader, RawTick};
use crate::error::{SeamError, TzError};
use crate::tz_guard::{
    chart_day_utc_bounds, chart_day_utc_bounds_iana, paced_intra_sec_ms, parse_iana,
    utc_to_chart_ms, utc_to_chart_ms_paced, TzMode,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TickCursor {
    pub source_idx: usize,
    pub day: u32,
    pub tick_in_day: u32,
    pub unix_sec: u32,
    pub seq_in_sec: u16,
    pub last_emitted_ms: Option<i64>,
    pub symbol: String,
    pub digits: u8,
    #[serde(default)]
    pub clamped_5310_count: u64,
    #[serde(default)]
    pub session_start_utc: Option<i64>,
    #[serde(default)]
    pub chart_tf: Option<String>,
    #[serde(default)]
    pub warmup_days: Option<u32>,
    #[serde(default)]
    pub tz_mode: Option<String>,
    #[serde(default)]
    pub custom_tz_offset_minutes: Option<i16>,
    #[serde(default)]
    pub dst_overlap_offset_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogGap {
    pub from_day: u32,
    pub to_day: u32,
    pub gap_days: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StitchSegment {
    pub file_path: PathBuf,
    pub from_day: u32,
    pub to_day: u32,
    pub digits: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StitchPlan {
    pub symbol: String,
    pub digits: u8,
    pub segments: Vec<StitchSegment>,
    pub gaps: Vec<CatalogGap>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StitchSegmentDescriptor {
    pub file_token: String,
    pub from_day: u32,
    pub to_day: u32,
    pub digits: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StitchPlanDescriptor {
    pub symbol: String,
    pub digits: u8,
    pub segments: Vec<StitchSegmentDescriptor>,
}

/// Pure dumb data-source seam. Core uses `SingleFileDataProvider` by default;
/// plugins may swap in `StitchedDataProvider` via `StitchPlanDescriptor`.
pub trait DataProvider: Send + Sync {
    fn symbol(&self) -> &str;
    fn digits(&self) -> u8;
    fn day_bounds(&self) -> (u32, u32);
    fn read_day_ticks(&self, day: u32, out: &mut Vec<RawTick>) -> Result<usize, SeamError>;
    fn next_non_empty_day(&self, from_day: u32) -> Result<Option<u32>, SeamError>;
    fn gaps(&self) -> &[CatalogGap] {
        &[]
    }
    fn warnings(&self) -> Vec<String> {
        Vec::new()
    }
}

/// Pure dumb time-projection seam. Core runs `MonotonicGuard` AFTER `project_ms`.
pub trait TimeProjector: Send + Sync {
    fn mode_id(&self) -> &str;
    fn project_ms(&self, utc_sec: i64, seq_in_sec: u16) -> Result<i64, TzError>;

    /// Uniformly spaces ticks inside the same UTC second (`ms = i * 1000 / n`, clamped to `0..=999`).
    fn project_ms_paced(
        &self,
        utc_sec: i64,
        seq_in_sec: u16,
        count_in_sec: u32,
    ) -> Result<i64, TzError> {
        let base_sec = self.project_sec(utc_sec)?;
        Ok(base_sec * 1000 + paced_intra_sec_ms(u32::from(seq_in_sec), count_in_sec))
    }

    fn project_sec(&self, utc_sec: i64) -> Result<i64, TzError> {
        Ok(self.project_ms(utc_sec, 0)?.div_euclid(1000))
    }

    /// Returns `(start_utc_sec, end_utc_sec)` for chart-timezone calendar date `date`.
    fn day_utc_bounds(&self, date: NaiveDate) -> Result<(i64, i64), TzError> {
        let midnight = NaiveTime::from_hms_opt(0, 0, 0).expect("valid midnight");
        let start = chrono::NaiveDateTime::new(date, midnight).and_utc().timestamp();
        Ok((start, start + 86_399))
    }
}

#[derive(Debug, Clone, Default)]
pub struct UtcTimeProjector;

impl TimeProjector for UtcTimeProjector {
    fn mode_id(&self) -> &str {
        "UTC"
    }

    fn project_ms(&self, utc_sec: i64, seq_in_sec: u16) -> Result<i64, TzError> {
        Ok(utc_sec * 1000 + (seq_in_sec.min(999) as i64))
    }

    fn project_ms_paced(
        &self,
        utc_sec: i64,
        seq_in_sec: u16,
        count_in_sec: u32,
    ) -> Result<i64, TzError> {
        Ok(utc_sec * 1000 + paced_intra_sec_ms(u32::from(seq_in_sec), count_in_sec))
    }

    fn day_utc_bounds(&self, date: NaiveDate) -> Result<(i64, i64), TzError> {
        chart_day_utc_bounds(date, TzMode::Utc)
    }
}

#[derive(Debug, Clone)]
pub struct TzModeTimeProjector {
    pub mode: TzMode,
}

impl TzModeTimeProjector {
    pub fn new(mode: TzMode) -> Result<Self, TzError> {
        mode.validate()?;
        Ok(Self { mode })
    }
}

impl TimeProjector for TzModeTimeProjector {
    fn mode_id(&self) -> &str {
        self.mode.mode_id()
    }

    fn project_ms(&self, utc_sec: i64, seq_in_sec: u16) -> Result<i64, TzError> {
        utc_to_chart_ms(utc_sec, seq_in_sec, self.mode)
    }

    fn project_ms_paced(
        &self,
        utc_sec: i64,
        seq_in_sec: u16,
        count_in_sec: u32,
    ) -> Result<i64, TzError> {
        utc_to_chart_ms_paced(utc_sec, seq_in_sec, count_in_sec, self.mode)
    }

    fn day_utc_bounds(&self, date: NaiveDate) -> Result<(i64, i64), TzError> {
        chart_day_utc_bounds(date, self.mode)
    }
}

#[derive(Debug, Clone)]
pub struct IanaTimeProjector {
    mode_id: String,
    zone: Option<Tz>,
    extra_offset_minutes: i32,
}

impl IanaTimeProjector {
    pub fn new(
        mode_id: impl Into<String>,
        iana_zone: Option<&str>,
        extra_offset_minutes: i32,
    ) -> Result<Self, TzError> {
        if !(-720..=840).contains(&extra_offset_minutes) {
            return Err(TzError::InvalidOffset(
                extra_offset_minutes.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
            ));
        }
        let zone = match iana_zone {
            Some(z) => {
                if z.trim().is_empty() {
                    return Err(TzError::UnknownIanaZone(z.to_string()));
                }
                Some(parse_iana(z)?)
            }
            None => None,
        };
        Ok(Self {
            mode_id: mode_id.into(),
            zone,
            extra_offset_minutes,
        })
    }
}

impl TimeProjector for IanaTimeProjector {
    fn mode_id(&self) -> &str {
        &self.mode_id
    }

    fn project_ms(&self, utc_sec: i64, seq_in_sec: u16) -> Result<i64, TzError> {
        let base_offset_sec = if let Some(tz) = &self.zone {
            let dt = DateTime::from_timestamp(utc_sec, 0)
                .ok_or(TzError::InvalidTimestamp(utc_sec))?;
            dt.with_timezone(tz).offset().fix().local_minus_utc() as i64
        } else {
            0
        };
        let chart_sec = utc_sec + base_offset_sec + (self.extra_offset_minutes as i64) * 60;
        Ok(chart_sec * 1000 + (seq_in_sec.min(999) as i64))
    }

    fn day_utc_bounds(&self, date: NaiveDate) -> Result<(i64, i64), TzError> {
        chart_day_utc_bounds_iana(date, self.zone.as_ref(), self.extra_offset_minutes)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartObjectCmd {
    pub namespace: String,
    pub id: String,
    #[serde(rename = "type")]
    pub object_type: String,
    pub chart_tf: Option<String>,
    pub time_chart_sec: i64,
    pub price: Option<f64>,
    pub time2_chart_sec: Option<i64>,
    pub price2: Option<f64>,
    pub color: String,
    pub style: Option<String>,
    pub width: Option<u8>,
    pub hidden: Option<bool>,
    pub selectable: Option<bool>,
    pub back: Option<bool>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenshotOpts {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub align: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyBinding {
    pub key: String,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub command_id: String,
}

/// Pure dumb chart/hotkey primitive seam implemented by the bridge host.
pub trait ChartPrimitives: Send + Sync {
    fn set_object(&self, obj: &ChartObjectCmd) -> Result<(), SeamError>;
    fn delete_object(&self, namespace: &str, id: &str) -> Result<(), SeamError>;
    fn clear_namespace(&self, namespace: &str) -> Result<(), SeamError>;
    fn export_drawings(&self) -> Result<Vec<serde_json::Value>, SeamError>;
    fn import_drawings(
        &self,
        drawings: &[serde_json::Value],
        replace_all: bool,
    ) -> Result<(), SeamError>;
    fn save_template(&self, chart_tf: &str) -> Result<Vec<u8>, SeamError>;
    fn apply_template(&self, chart_tf: &str, bytes: &[u8]) -> Result<(), SeamError>;
    fn screenshot(&self, chart_tf: &str, opts: &ScreenshotOpts) -> Result<String, SeamError>;
    fn set_hotkeys(&self, bindings: &[HotkeyBinding]) -> Result<(), SeamError>;
}

/// Default single-`.ctf` `DataProvider`.
pub struct SingleFileDataProvider {
    symbol: String,
    digits: u8,
    start_day: u32,
    end_day: u32,
    reader: Mutex<CtfReader>,
}

impl SingleFileDataProvider {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, SeamError> {
        let path_ref = path.as_ref();
        let reader = CtfReader::open(path_ref)?;
        let hdr = reader.header().clone();
        let symbol = derive_symbol_from_path(path_ref);
        Ok(Self {
            symbol,
            digits: hdr.digits,
            start_day: hdr.start_day,
            end_day: hdr.end_day,
            reader: Mutex::new(reader),
        })
    }

    pub fn with_symbol(mut self, symbol: impl Into<String>) -> Self {
        self.symbol = symbol.into();
        self
    }
}

impl DataProvider for SingleFileDataProvider {
    fn symbol(&self) -> &str {
        &self.symbol
    }

    fn digits(&self) -> u8 {
        self.digits
    }

    fn day_bounds(&self) -> (u32, u32) {
        (self.start_day, self.end_day)
    }

    fn read_day_ticks(&self, day: u32, out: &mut Vec<RawTick>) -> Result<usize, SeamError> {
        let mut guard = self
            .reader
            .lock()
            .map_err(|_| SeamError::BridgeError("reader mutex poisoned".into()))?;
        Ok(guard.read_day_ticks(day, out)?)
    }

    fn next_non_empty_day(&self, from_day: u32) -> Result<Option<u32>, SeamError> {
        let guard = self
            .reader
            .lock()
            .map_err(|_| SeamError::BridgeError("reader mutex poisoned".into()))?;
        Ok(guard.next_non_empty_day(from_day)?)
    }
}

struct OpenedSegment {
    from_day: u32,
    to_day: u32,
    digits: u8,
    reader: Mutex<CtfReader>,
}

/// Native Rust stitched multi-file `.ctf` provider constructed from a plugin's declarative `StitchPlan`.
pub struct StitchedDataProvider {
    symbol: String,
    digits: u8,
    first_day: u32,
    last_day: u32,
    segments: Vec<OpenedSegment>,
    has_overlaps: bool,
    gaps: Vec<CatalogGap>,
    spread_collapse_warnings: AtomicU64,
}

impl StitchedDataProvider {
    pub fn from_plan(plan: StitchPlan) -> Result<Self, SeamError> {
        if plan.segments.is_empty() {
            return Err(SeamError::InvalidPlan("StitchPlan has no segments".into()));
        }

        if plan.digits > 6 {
            return Err(SeamError::InvalidPlan(format!(
                "StitchPlan digits {} exceeds maximum 6",
                plan.digits
            )));
        }

        let mut sorted = plan.segments;
        sorted.sort_by_key(|s| (s.from_day, std::cmp::Reverse(s.to_day)));

        let mut opened = Vec::with_capacity(sorted.len());
        let mut gaps = Vec::new();
        let mut max_end: Option<u32> = None;
        let mut has_overlaps = false;

        for seg in sorted {
            if seg.from_day > seg.to_day {
                return Err(SeamError::InvalidPlan(format!(
                    "segment from_day {} > to_day {}",
                    seg.from_day, seg.to_day
                )));
            }
            let reader = CtfReader::open(&seg.file_path)?;
            let hdr = reader.header().clone();

            let mut eff_from = seg.from_day.max(hdr.start_day);
            let mut eff_to = seg.to_day.min(hdr.end_day);

            // Narrow to actual active tick range inside this segment so empty trailing days
            // do not create false overlaps or gaps.
            if eff_from <= eff_to {
                if let Some(first_active) = reader.next_non_empty_day(eff_from)? {
                    if first_active > eff_to {
                        continue;
                    }
                    eff_from = first_active;
                    let mut last_active = first_active;
                    for d in (first_active + 1..=eff_to).rev() {
                        if reader.has_ticks_on_day(d)? {
                            last_active = d;
                            break;
                        }
                    }
                    eff_to = last_active;
                } else {
                    continue;
                }
            }

            if eff_from > eff_to {
                continue;
            }

            if let Some(me) = max_end {
                if eff_from <= me {
                    // Retain overlapping boundary day(s) so read_day_ticks merges/deduplicates
                    // by (unix_sec, seq_in_sec) instead of discarding segment 2's partial day.
                    has_overlaps = true;
                } else if eff_from > me + 1 {
                    let gap_from = me + 1;
                    let gap_to = eff_from - 1;
                    gaps.push(CatalogGap {
                        from_day: gap_from,
                        to_day: gap_to,
                        gap_days: gap_to - gap_from + 1,
                    });
                }
            }

            max_end = Some(max_end.map_or(eff_to, |me| me.max(eff_to)));
            opened.push(OpenedSegment {
                from_day: eff_from,
                to_day: eff_to,
                digits: hdr.digits.min(6),
                reader: Mutex::new(reader),
            });
        }

        if opened.is_empty() {
            return Err(SeamError::InvalidPlan(
                "all StitchPlan segments became empty after bounds/overlap trimming".into(),
            ));
        }

        let first_day = opened.iter().map(|s| s.from_day).min().unwrap_or(0);
        let last_day = opened.iter().map(|s| s.to_day).max().unwrap_or(0);
        let final_gaps = if plan.gaps.is_empty() {
            gaps
        } else {
            for g in &plan.gaps {
                if g.from_day > g.to_day {
                    return Err(SeamError::InvalidPlan(format!(
                        "gap from_day {} > to_day {}",
                        g.from_day, g.to_day
                    )));
                }
                if g.from_day < first_day || g.to_day > last_day {
                    return Err(SeamError::InvalidPlan(format!(
                        "gap [{}..={}] outside stitched segment bounds [{}..={}]",
                        g.from_day, g.to_day, first_day, last_day
                    )));
                }
                if g.gap_days != g.to_day - g.from_day + 1 {
                    return Err(SeamError::InvalidPlan(format!(
                        "gap_days {} does not match range [{}..={}]",
                        g.gap_days, g.from_day, g.to_day
                    )));
                }
            }
            plan.gaps
        };

        Ok(Self {
            symbol: plan.symbol,
            digits: plan.digits.min(6),
            first_day,
            last_day,
            segments: opened,
            has_overlaps,
            gaps: final_gaps,
            spread_collapse_warnings: AtomicU64::new(0),
        })
    }

    pub fn spread_collapse_warnings(&self) -> u64 {
        self.spread_collapse_warnings.load(Ordering::Relaxed)
    }

    pub fn from_descriptor(
        desc: &StitchPlanDescriptor,
        fs_tokens: &FsAskTokenRegistry,
    ) -> Result<Self, SeamError> {
        let mut segments = Vec::with_capacity(desc.segments.len());
        for seg in &desc.segments {
            let path = fs_tokens.resolve_read_file_path(&seg.file_token)?;
            segments.push(StitchSegment {
                file_path: path,
                from_day: seg.from_day,
                to_day: seg.to_day,
                digits: seg.digits,
            });
        }
        Self::from_plan(StitchPlan {
            symbol: desc.symbol.clone(),
            digits: desc.digits,
            segments,
            gaps: Vec::new(),
        })
    }

    fn find_segment_index(&self, day: u32) -> Option<usize> {
        self.segments
            .binary_search_by(|seg| {
                if day < seg.from_day {
                    std::cmp::Ordering::Greater
                } else if day > seg.to_day {
                    std::cmp::Ordering::Less
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .ok()
    }

    fn round_ticks_in_place(&self, ticks: &mut [RawTick]) {
        let scale = 10f64.powi(self.digits as i32);
        let min_tick = 1.0 / scale;
        let mut collapsed = 0u64;
        for t in ticks.iter_mut() {
            let had_positive_spread = t.ask > t.bid;
            t.bid = ((t.bid * scale).round() / scale).max(min_tick);
            t.ask = ((t.ask * scale).round() / scale).max(t.bid);
            if had_positive_spread && t.ask <= t.bid {
                collapsed += 1;
            }
        }
        if collapsed > 0 {
            self.spread_collapse_warnings
                .fetch_add(collapsed, Ordering::Relaxed);
        }
    }
}

impl DataProvider for StitchedDataProvider {
    fn symbol(&self) -> &str {
        &self.symbol
    }

    fn digits(&self) -> u8 {
        self.digits
    }

    fn day_bounds(&self) -> (u32, u32) {
        (self.first_day, self.last_day)
    }

    fn gaps(&self) -> &[CatalogGap] {
        &self.gaps
    }

    fn warnings(&self) -> Vec<String> {
        let collapsed = self.spread_collapse_warnings.load(Ordering::Relaxed);
        if collapsed > 0 {
            vec![format!(
                "digit rounding to {} digits collapsed {collapsed} positive-spread tick(s) to zero spread",
                self.digits
            )]
        } else {
            Vec::new()
        }
    }

    fn read_day_ticks(&self, day: u32, out: &mut Vec<RawTick>) -> Result<usize, SeamError> {
        out.clear();
        if !self.has_overlaps {
            let Some(seg_idx) = self.find_segment_index(day) else {
                return Ok(0);
            };
            let seg = &self.segments[seg_idx];
            let count = {
                let mut guard = seg
                    .reader
                    .lock()
                    .map_err(|_| SeamError::BridgeError("segment reader mutex poisoned".into()))?;
                guard.read_day_ticks(day, out)?
            };
            if seg.digits != self.digits {
                self.round_ticks_in_place(out);
            }
            return Ok(count);
        }

        let matching: Vec<&OpenedSegment> = self
            .segments
            .iter()
            .filter(|seg| seg.from_day <= day && day <= seg.to_day)
            .collect();
        if matching.is_empty() {
            return Ok(0);
        }
        if matching.len() == 1 {
            let seg = matching[0];
            let count = {
                let mut guard = seg
                    .reader
                    .lock()
                    .map_err(|_| SeamError::BridgeError("segment reader mutex poisoned".into()))?;
                guard.read_day_ticks(day, out)?
            };
            if seg.digits != self.digits {
                self.round_ticks_in_place(out);
            }
            return Ok(count);
        }

        // Deduplicate overlapping boundary segments by full tick identity
        // (unix_sec, bid_bits, ask_bits, flags) rather than (unix_sec, seq_in_sec),
        // preventing silent tick loss or franken-spliced sequences on partial overlaps.
        let mut seen = std::collections::HashSet::<(u32, u64, u64, u8)>::new();
        let mut tmp = Vec::new();
        for seg in matching {
            {
                let mut guard = seg
                    .reader
                    .lock()
                    .map_err(|_| SeamError::BridgeError("segment reader mutex poisoned".into()))?;
                guard.read_day_ticks(day, &mut tmp)?;
            }
            if seg.digits != self.digits {
                self.round_ticks_in_place(&mut tmp);
            }
            for t in tmp.drain(..) {
                if seen.insert((t.unix_sec, t.bid.to_bits(), t.ask.to_bits(), t.flags)) {
                    out.push(t);
                }
            }
        }
        out.sort_by_key(|t| (t.unix_sec, t.seq_in_sec));

        // Recompute sequential seq_in_sec and count_in_sec after merging overlapping segments
        let mut run_start = 0usize;
        while run_start < out.len() {
            let sec = out[run_start].unix_sec;
            let mut run_end = run_start + 1;
            while run_end < out.len() && out[run_end].unix_sec == sec {
                run_end += 1;
            }
            let cnt = (run_end - run_start) as u32;
            for (offset, item) in out[run_start..run_end].iter_mut().enumerate() {
                item.seq_in_sec = offset.min(u16::MAX as usize) as u16;
                item.count_in_sec = cnt;
            }
            run_start = run_end;
        }
        Ok(out.len())
    }

    fn next_non_empty_day(&self, from_day: u32) -> Result<Option<u32>, SeamError> {
        if from_day > self.last_day {
            return Ok(None);
        }
        let mut best: Option<u32> = None;
        for seg in &self.segments {
            if seg.to_day < from_day {
                continue;
            }
            let search_start = from_day.max(seg.from_day);
            if best.is_some_and(|b| search_start >= b) {
                continue;
            }
            let guard = seg
                .reader
                .lock()
                .map_err(|_| SeamError::BridgeError("segment reader mutex poisoned".into()))?;
            if let Some(day) = guard.next_non_empty_day(search_start)? {
                if day <= seg.to_day {
                    best = Some(best.map_or(day, |b| b.min(day)));
                }
            }
        }
        Ok(best)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsAskTokenKind {
    ReadFile(PathBuf),
    WriteFile(PathBuf),
    Directory(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirEntryInfo {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FsStat {
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FsGrantEntry {
    pub token: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub next_seq: u64,
}

/// Capability-token registry backing `ctx.fs.*` (`fs:ask` permission).
/// Enforces path-traversal protection and atomic writes inside consented files/directories.
pub struct FsAskTokenRegistry {
    next_id: AtomicU64,
    tokens: RwLock<HashMap<String, FsAskTokenKind>>,
}

impl Default for FsAskTokenRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl FsAskTokenRegistry {
    pub fn new() -> Self {
        Self {
            next_id: AtomicU64::new(1),
            tokens: RwLock::new(HashMap::new()),
        }
    }

    pub fn register_read_file(&self, path: impl Into<PathBuf>) -> String {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let token = format!("ftok_r_{id}");
        if let Ok(mut map) = self.tokens.write() {
            map.insert(token.clone(), FsAskTokenKind::ReadFile(path.into()));
        }
        token
    }

    pub fn register_write_file(&self, path: impl Into<PathBuf>) -> String {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let token = format!("ftok_w_{id}");
        self.tokens
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(token.clone(), FsAskTokenKind::WriteFile(path.into()));
        token
    }

    pub fn register_dir(&self, path: impl Into<PathBuf>) -> String {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let token = format!("dtok_{id}");
        self.tokens
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(token.clone(), FsAskTokenKind::Directory(path.into()));
        token
    }

    pub fn resolve_read_file_path(&self, file_token: &str) -> Result<PathBuf, SeamError> {
        let map = self
            .tokens
            .read()
            .map_err(|_| SeamError::BridgeError("fs token lock poisoned".into()))?;
        match map.get(file_token) {
            Some(FsAskTokenKind::ReadFile(p)) => Ok(p.clone()),
            _ => Err(SeamError::InvalidToken(file_token.to_string())),
        }
    }

    fn resolve_write_file_path(&self, file_token: &str) -> Result<PathBuf, SeamError> {
        let map = self
            .tokens
            .read()
            .map_err(|_| SeamError::BridgeError("fs token lock poisoned".into()))?;
        match map.get(file_token) {
            Some(FsAskTokenKind::WriteFile(p)) => Ok(p.clone()),
            _ => Err(SeamError::InvalidToken(file_token.to_string())),
        }
    }

    fn resolve_dir_path(&self, dir_token: &str) -> Result<PathBuf, SeamError> {
        let map = self
            .tokens
            .read()
            .map_err(|_| SeamError::BridgeError("fs token lock poisoned".into()))?;
        match map.get(dir_token) {
            Some(FsAskTokenKind::Directory(p)) => Ok(p.clone()),
            _ => Err(SeamError::InvalidToken(dir_token.to_string())),
        }
    }

    pub fn read_picked(&self, file_token: &str) -> Result<Vec<u8>, SeamError> {
        let path = self.resolve_read_file_path(file_token)?;
        Ok(fs::read(path)?)
    }

    pub fn read_slice(&self, file_token: &str, offset: u64, len: usize) -> Result<Vec<u8>, SeamError> {
        const MAX_SLICE_BYTES: usize = 32 * 1024 * 1024;
        let path = self.resolve_read_file_path(file_token)?;
        let mut f = File::open(path)?;
        let file_len = f.metadata()?.len();
        if offset >= file_len || len == 0 {
            return Ok(Vec::new());
        }
        let avail = (file_len - offset).min(MAX_SLICE_BYTES as u64) as usize;
        let to_read = usize::min(len.min(MAX_SLICE_BYTES), avail);
        f.seek(SeekFrom::Start(offset))?;
        let mut buf = vec![0u8; to_read];
        f.read_exact(&mut buf)?;
        Ok(buf)
    }

    pub fn write_atomic(&self, file_token: &str, bytes: &[u8]) -> Result<(), SeamError> {
        let path = self.resolve_write_file_path(file_token)?;
        atomic_write_path(&path, bytes)
    }

    pub fn list_dir(
        &self,
        dir_token: &str,
        recursive: bool,
        extension_filter: Option<&str>,
    ) -> Result<Vec<DirEntryInfo>, SeamError> {
        let root = self.resolve_dir_path(dir_token)?;
        if !root.is_dir() {
            return Err(SeamError::NotFound(root.display().to_string()));
        }
        let ext_norm = extension_filter.map(|e| e.trim_start_matches('.').to_ascii_lowercase());
        let mut entries = Vec::new();
        collect_dir_entries(&root, &root, recursive, ext_norm.as_deref(), &mut entries)?;
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(entries)
    }

    pub fn write_atomic_in_dir(
        &self,
        dir_token: &str,
        rel_path: &str,
        bytes: &[u8],
    ) -> Result<(), SeamError> {
        let root = self.resolve_dir_path(dir_token)?;
        let target = safe_join_relative(&root, rel_path)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        atomic_write_path(&target, bytes)
    }

    pub fn read_in_dir(&self, dir_token: &str, rel_path: &str) -> Result<Vec<u8>, SeamError> {
        let root = self.resolve_dir_path(dir_token)?;
        let target = safe_join_relative(&root, rel_path)?;
        Ok(fs::read(target)?)
    }

    pub fn copy_in_dir(
        &self,
        dir_token: &str,
        src_rel: &str,
        dst_rel: &str,
    ) -> Result<(), SeamError> {
        let root = self.resolve_dir_path(dir_token)?;
        let src = safe_join_relative(&root, src_rel)?;
        let dst = safe_join_relative(&root, dst_rel)?;
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = fs::read(&src)?;
        atomic_write_path(&dst, &bytes)
    }

    pub fn remove_in_dir(&self, dir_token: &str, rel_path: &str) -> Result<(), SeamError> {
        let root = self.resolve_dir_path(dir_token)?;
        let target = safe_join_relative(&root, rel_path)?;
        let meta = match fs::symlink_metadata(&target) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(SeamError::Io(e)),
        };
        if meta.file_type().is_symlink() {
            fs::remove_file(target)?;
        } else if meta.is_dir() {
            fs::remove_dir_all(target)?;
        } else {
            fs::remove_file(target)?;
        }
        Ok(())
    }

    /// Registers a relative file inside a consented directory as a read-only `fileToken`
    /// (used by `multi-file-catalog` to inspect headers and pass `StitchPlanDescriptor`s).
    pub fn open_read_token_in_dir(&self, dir_token: &str, rel_path: &str) -> Result<String, SeamError> {
        let root = self.resolve_dir_path(dir_token)?;
        let target = safe_join_relative(&root, rel_path)?;
        if !target.is_file() {
            return Err(SeamError::NotFound(target.display().to_string()));
        }
        Ok(self.register_read_file(target))
    }

    pub fn stat(&self, token: &str) -> Result<FsStat, SeamError> {
        let path = if let Some((dir_token, rel_path)) = token.split_once("::") {
            let root = self.resolve_dir_path(dir_token)?;
            safe_join_relative(&root, rel_path)?
        } else {
            let map = self
                .tokens
                .read()
                .map_err(|_| SeamError::BridgeError("fs token lock poisoned".into()))?;
            match map.get(token) {
                Some(FsAskTokenKind::ReadFile(p))
                | Some(FsAskTokenKind::WriteFile(p))
                | Some(FsAskTokenKind::Directory(p)) => p.clone(),
                None => return Err(SeamError::InvalidToken(token.to_string())),
            }
        };

        let meta = match fs::metadata(&path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(SeamError::NotFound(path.display().to_string()));
            }
            Err(e) => return Err(SeamError::Io(e)),
        };
        let is_dir = meta.is_dir();
        let size = if is_dir { 0 } else { meta.len() };
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_string)
            .unwrap_or_else(|| path.to_string_lossy().into_owned());

        Ok(FsStat { name, size, is_dir })
    }

    pub fn export_grants(&self) -> Vec<FsGrantEntry> {
        let next_seq = self.next_id.load(Ordering::Relaxed);
        let Ok(map) = self.tokens.read() else {
            return Vec::new();
        };
        let mut out: Vec<FsGrantEntry> = map
            .iter()
            .map(|(token, kind)| {
                let (path, is_dir) = match kind {
                    FsAskTokenKind::ReadFile(p) | FsAskTokenKind::WriteFile(p) => (p.clone(), false),
                    FsAskTokenKind::Directory(p) => (p.clone(), true),
                };
                FsGrantEntry {
                    token: token.clone(),
                    path,
                    is_dir,
                    next_seq,
                }
            })
            .collect();
        out.sort_by(|a, b| a.token.cmp(&b.token));
        out
    }

    pub fn import_grants(&self, grants: &[FsGrantEntry]) {
        let Ok(mut map) = self.tokens.write() else {
            return;
        };
        let mut max_next_id = self.next_id.load(Ordering::Relaxed);
        for entry in grants {
            if entry.next_seq > max_next_id {
                max_next_id = entry.next_seq;
            }
            if let Some(seq) = parse_token_seq(&entry.token) {
                if seq >= max_next_id {
                    max_next_id = seq + 1;
                }
            }
            if !entry.path.exists() {
                continue;
            }
            let kind = if entry.is_dir || entry.token.starts_with("dtok_") {
                if !entry.path.is_dir() {
                    continue;
                }
                FsAskTokenKind::Directory(entry.path.clone())
            } else if entry.token.starts_with("ftok_w_") {
                FsAskTokenKind::WriteFile(entry.path.clone())
            } else {
                FsAskTokenKind::ReadFile(entry.path.clone())
            };
            map.insert(entry.token.clone(), kind);
        }
        self.next_id.store(max_next_id, Ordering::Relaxed);
    }
}

fn parse_token_seq(token: &str) -> Option<u64> {
    token.rsplit('_').next()?.parse::<u64>().ok()
}

fn is_windows_reserved_name(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part).trim_end_matches(' ');
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL"
            | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9"
            | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
    )
}

pub fn safe_join_relative(root: &Path, rel_path: &str) -> Result<PathBuf, SeamError> {
    if rel_path.is_empty() || rel_path.contains('\0') || rel_path.contains(':') {
        return Err(SeamError::PathTraversal(rel_path.to_string()));
    }
    // Reject absolute/UNC/drive-prefixed paths identically on Windows and POSIX
    // (std::path::Path on Linux does not classify `C:/...` or `C:\...` as absolute).
    let bytes = rel_path.as_bytes();
    if bytes[0] == b'/' || bytes[0] == b'\\' {
        return Err(SeamError::PathTraversal(rel_path.to_string()));
    }
    let normalized = rel_path.replace('\\', "/");
    let candidate = Path::new(&normalized);
    if candidate.is_absolute() {
        return Err(SeamError::PathTraversal(rel_path.to_string()));
    }

    let mut joined = root.to_path_buf();
    let mut depth: usize = 0;
    for comp in candidate.components() {
        match comp {
            Component::Normal(part) => {
                let s = part.to_string_lossy();
                if s.ends_with('.') || s.ends_with(' ') || is_windows_reserved_name(&s) {
                    return Err(SeamError::PathTraversal(rel_path.to_string()));
                }
                joined.push(part);
                depth += 1;
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(SeamError::PathTraversal(rel_path.to_string()));
            }
        }
    }

    if depth == 0 {
        return Err(SeamError::PathTraversal(rel_path.to_string()));
    }
    verify_no_symlink_escape(root, &joined, rel_path)?;
    Ok(joined)
}

/// Ensures neither an existing target nor any existing ancestor resolves via symlink/junction
/// outside `root`.
fn verify_no_symlink_escape(root: &Path, target: &Path, raw: &str) -> Result<(), SeamError> {
    let canon_root = fs::canonicalize(root)
        .map_err(|_| SeamError::PathTraversal(raw.to_string()))?;
    let mut probe = target.to_path_buf();
    while !probe.exists() && fs::symlink_metadata(&probe).is_err() {
        if !probe.pop() {
            break;
        }
    }
    if probe.starts_with(root) || probe == root {
        if let Ok(meta) = fs::symlink_metadata(&probe) {
            if meta.file_type().is_symlink() {
                let resolved = fs::canonicalize(&probe)
                    .map_err(|_| SeamError::PathTraversal(raw.to_string()))?;
                if !resolved.starts_with(&canon_root) {
                    return Err(SeamError::PathTraversal(raw.to_string()));
                }
            }
        }
        if let Ok(canon_probe) = fs::canonicalize(&probe) {
            if !canon_probe.starts_with(&canon_root) {
                return Err(SeamError::PathTraversal(raw.to_string()));
            }
        }
    }
    Ok(())
}

static ATOMIC_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn atomic_write_path(target: &Path, bytes: &[u8]) -> Result<(), SeamError> {
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    if let Ok(meta) = fs::symlink_metadata(target) {
        if meta.file_type().is_symlink() {
            return Err(SeamError::PathTraversal(target.display().to_string()));
        }
    }
    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let seq = ATOMIC_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = target.with_file_name(format!(
        ".{}.{}.{}.tmp",
        file_name,
        std::process::id(),
        seq
    ));

    let write_res = (|| -> Result<(), std::io::Error> {
        let mut f = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&tmp_path)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(SeamError::Io(e));
    }

    // Windows AV/indexer transient lock retry: 5x over 2, 4, 6, 8, 10 ms
    let mut last_err = None;
    for attempt in 0..5 {
        match fs::rename(&tmp_path, target) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                thread::sleep(Duration::from_millis((attempt as u64 + 1) * 2));
            }
        }
    }

    let _ = fs::remove_file(&tmp_path);
    Err(SeamError::Io(last_err.expect("at least one rename error")))
}

fn collect_dir_entries(
    root: &Path,
    cur: &Path,
    recursive: bool,
    ext_filter: Option<&str>,
    out: &mut Vec<DirEntryInfo>,
) -> Result<(), SeamError> {
    let mut visited = std::collections::HashSet::new();
    let canon_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    visited.insert(canon_root.clone());
    collect_dir_entries_inner(&canon_root, root, cur, recursive, ext_filter, 0, &mut visited, out)
}

fn collect_dir_entries_inner(
    canon_root: &Path,
    root: &Path,
    cur: &Path,
    recursive: bool,
    ext_filter: Option<&str>,
    depth: usize,
    visited: &mut std::collections::HashSet<PathBuf>,
    out: &mut Vec<DirEntryInfo>,
) -> Result<(), SeamError> {
    if depth > 32 {
        return Ok(());
    }
    for entry_res in fs::read_dir(cur)? {
        let entry = entry_res?;
        let path = entry.path();
        let sym_meta = fs::symlink_metadata(&path)?;
        if sym_meta.file_type().is_symlink() {
            // Never traverse symlinks/junctions during directory listing
            continue;
        }
        let is_dir = sym_meta.is_dir();

        if is_dir {
            if recursive {
                let canon = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                if !canon.starts_with(canon_root) || !visited.insert(canon) {
                    continue;
                }
                collect_dir_entries_inner(canon_root, root, &path, true, ext_filter, depth + 1, visited, out)?;
            } else {
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push(DirEntryInfo {
                    name: rel,
                    is_dir: true,
                    size: 0,
                });
            }
        } else {
            if let Some(ext) = ext_filter {
                let matches = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case(ext))
                    .unwrap_or(false);
                if !matches {
                    continue;
                }
            }
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push(DirEntryInfo {
                name: rel,
                is_dir: false,
                size: sym_meta.len(),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ctf::{CTF_DATA_START, CTF_HEADER_SIZE, CTF_OFFSET_ENTRIES};

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let unique = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let mut p = std::env::temp_dir();
            p.push(format!("cleanreplay_seam_test_{}_{}_{}", label, std::process::id(), unique));
            fs::create_dir_all(&p).unwrap();
            Self { path: p }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn make_single_day_ctf(path: &Path, day: u32, digits: u32, ts: u32, bid: u32, ask: u32) {
        let mut buf = vec![0u8; CTF_DATA_START as usize];
        buf[0..4].copy_from_slice(&day.to_le_bytes());
        buf[4..8].copy_from_slice(&day.to_le_bytes());
        buf[8..12].copy_from_slice(&digits.to_le_bytes());

        let off = buf.len() as u64;
        let off_pos = CTF_HEADER_SIZE + (day as usize) * 8;
        buf[off_pos..off_pos + 8].copy_from_slice(&off.to_le_bytes());

        let fl: u8 = (3 << 6) | (7 << 3) | 7;
        buf.push(fl);
        buf.extend_from_slice(&ts.to_le_bytes());
        buf.extend_from_slice(&bid.to_le_bytes());
        buf.extend_from_slice(&ask.to_le_bytes());

        let _ = CTF_OFFSET_ENTRIES;
        fs::write(path, &buf).unwrap();
    }

    #[test]
    fn test_fs_ask_token_traversal_and_atomic_dir_ops() {
        let td = TempDir::new("fs_tokens");
        let reg = FsAskTokenRegistry::new();
        let dtok = reg.register_dir(&td.path);

        // Traversal rejections
        assert!(matches!(
            reg.write_atomic_in_dir(&dtok, "../escape.txt", b"bad"),
            Err(SeamError::PathTraversal(_))
        ));
        assert!(matches!(
            reg.write_atomic_in_dir(&dtok, "sub/../../escape.txt", b"bad"),
            Err(SeamError::PathTraversal(_))
        ));
        assert!(matches!(
            reg.read_in_dir(&dtok, "C:\\Windows\\win.ini"),
            Err(SeamError::PathTraversal(_))
        ));
        assert!(matches!(
            reg.read_in_dir(&dtok, "C:/Windows/win.ini"),
            Err(SeamError::PathTraversal(_))
        ));
        assert!(matches!(
            reg.read_in_dir(&dtok, "c:relative.txt"),
            Err(SeamError::PathTraversal(_))
        ));
        assert!(matches!(
            reg.read_in_dir(&dtok, "\\\\server\\share\\file.txt"),
            Err(SeamError::PathTraversal(_))
        ));
        assert!(matches!(
            reg.read_in_dir(&dtok, "//server/share/file.txt"),
            Err(SeamError::PathTraversal(_))
        ));
        assert!(matches!(
            reg.read_in_dir(&dtok, "/etc/passwd"),
            Err(SeamError::PathTraversal(_))
        ));
        assert!(matches!(
            reg.read_in_dir(&dtok, "sub\\..\\..\\escape.txt"),
            Err(SeamError::PathTraversal(_))
        ));
        assert!(matches!(
            reg.write_atomic_in_dir(&dtok, "CON", b"bad"),
            Err(SeamError::PathTraversal(_))
        ));
        assert!(matches!(
            reg.write_atomic_in_dir(&dtok, "sub/NUL.txt", b"bad"),
            Err(SeamError::PathTraversal(_))
        ));
        assert!(matches!(
            reg.write_atomic_in_dir(&dtok, "foo:stream", b"bad"),
            Err(SeamError::PathTraversal(_))
        ));
        assert!(matches!(
            reg.write_atomic_in_dir(&dtok, "foo::$DATA", b"bad"),
            Err(SeamError::PathTraversal(_))
        ));
        assert!(matches!(
            reg.write_atomic_in_dir(&dtok, "trailing.", b"bad"),
            Err(SeamError::PathTraversal(_))
        ));
        assert!(matches!(
            reg.write_atomic_in_dir(&dtok, "trailing ", b"bad"),
            Err(SeamError::PathTraversal(_))
        ));
        assert!(matches!(
            reg.read_in_dir("invalid_token", "a.txt"),
            Err(SeamError::InvalidToken(_))
        ));

        // Valid atomic write, read, copy, list, remove
        reg.write_atomic_in_dir(&dtok, "backups/snap_1/session.json", br#"{"ok":true}"#)
            .unwrap();
        let bytes = reg.read_in_dir(&dtok, "backups/snap_1/session.json").unwrap();
        assert_eq!(bytes, br#"{"ok":true}"#);

        reg.copy_in_dir(&dtok, "backups/snap_1/session.json", "session.json")
            .unwrap();
        let listed = reg.list_dir(&dtok, true, Some("json")).unwrap();
        assert_eq!(listed.len(), 2);

        let rtok = reg.open_read_token_in_dir(&dtok, "session.json").unwrap();
        assert_eq!(reg.read_slice(&rtok, 2, 4).unwrap(), b"ok\":");

        reg.remove_in_dir(&dtok, "backups").unwrap();
        let listed_after = reg.list_dir(&dtok, true, Some("json")).unwrap();
        assert_eq!(listed_after.len(), 1);
    }

    #[test]
    fn test_stitched_data_provider_gap_and_overlap_trim() {
        let td = TempDir::new("stitch");
        let f1 = td.path.join("part1.ctf");
        let f2 = td.path.join("part2.ctf");
        make_single_day_ctf(&f1, 100, 2, 1_700_000_000, 10_000, 10_010);
        make_single_day_ctf(&f2, 103, 2, 1_700_259_200, 10_200, 10_210);

        let reg = FsAskTokenRegistry::new();
        let t1 = reg.register_read_file(&f1);
        let t2 = reg.register_read_file(&f2);

        let desc = StitchPlanDescriptor {
            symbol: "TEST".into(),
            digits: 2,
            segments: vec![
                StitchSegmentDescriptor {
                    file_token: t1,
                    from_day: 100,
                    to_day: 100,
                    digits: 2,
                },
                StitchSegmentDescriptor {
                    file_token: t2,
                    from_day: 103,
                    to_day: 103,
                    digits: 2,
                },
            ],
        };

        let provider = StitchedDataProvider::from_descriptor(&desc, &reg).unwrap();
        assert_eq!(provider.day_bounds(), (100, 103));
        assert_eq!(provider.gaps().len(), 1);
        assert_eq!(provider.gaps()[0].from_day, 101);
        assert_eq!(provider.gaps()[0].to_day, 102);

        let mut ticks = Vec::new();
        assert_eq!(provider.read_day_ticks(100, &mut ticks).unwrap(), 1);
        assert_eq!(provider.read_day_ticks(101, &mut ticks).unwrap(), 0); // gap returns 0 ticks
        assert_eq!(provider.next_non_empty_day(101).unwrap(), Some(103));
        assert_eq!(provider.read_day_ticks(103, &mut ticks).unwrap(), 1);
        assert!((ticks[0].bid - 102.0).abs() < 1e-9);
    }

    #[test]
    fn test_stitched_provider_merges_overlapping_day_validates_gaps_and_warns_spread_collapse() {
        let td = TempDir::new("stitch_overlap");
        let f1 = td.path.join("seg1.ctf");
        let f2 = td.path.join("seg2.ctf");

        let make_multi_tick_day_ctf = |path: &Path, day: u32, digits: u32, rows: &[(u32, u32, u32)]| {
            let mut buf = vec![0u8; CTF_DATA_START as usize];
            buf[0..4].copy_from_slice(&day.to_le_bytes());
            buf[4..8].copy_from_slice(&day.to_le_bytes());
            buf[8..12].copy_from_slice(&digits.to_le_bytes());
            let off = buf.len() as u64;
            let off_pos = CTF_HEADER_SIZE + (day as usize) * 8;
            buf[off_pos..off_pos + 8].copy_from_slice(&off.to_le_bytes());
            for &(ts, bid, ask) in rows {
                let fl: u8 = (3 << 6) | (7 << 3) | 7;
                buf.push(fl);
                buf.extend_from_slice(&ts.to_le_bytes());
                buf.extend_from_slice(&bid.to_le_bytes());
                buf.extend_from_slice(&ask.to_le_bytes());
            }
            fs::write(path, &buf).unwrap();
        };

        // Day 100 overlaps: seg1 has 00:00 and 12:00; seg2 has duplicate 12:00 and new 18:00.
        // Rounding from 5 digits to 2 digits also collapses 1.10001/1.10002 -> 1.10/1.10.
        make_multi_tick_day_ctf(
            &f1,
            100,
            5,
            &[
                (100 * 86_400 + 100, 110_001, 110_002),
                (100 * 86_400 + 43_200, 110_100, 110_120),
            ],
        );
        make_multi_tick_day_ctf(
            &f2,
            100,
            5,
            &[
                (100 * 86_400 + 43_200, 110_100, 110_120),
                (100 * 86_400 + 64_800, 110_200, 110_220),
            ],
        );

        let provider = StitchedDataProvider::from_plan(StitchPlan {
            symbol: "EURUSD".into(),
            digits: 2,
            segments: vec![
                StitchSegment {
                    file_path: f1.clone(),
                    from_day: 100,
                    to_day: 100,
                    digits: 5,
                },
                StitchSegment {
                    file_path: f2.clone(),
                    from_day: 100,
                    to_day: 100,
                    digits: 5,
                },
            ],
            gaps: Vec::new(),
        })
        .unwrap();

        let mut ticks = Vec::new();
        assert_eq!(provider.read_day_ticks(100, &mut ticks).unwrap(), 3);
        let ts_list: Vec<u32> = ticks.iter().map(|t| t.unix_sec).collect();
        assert_eq!(
            ts_list,
            vec![100 * 86_400 + 100, 100 * 86_400 + 43_200, 100 * 86_400 + 64_800]
        );
        assert!(provider.spread_collapse_warnings() >= 1);
        assert!(!provider.warnings().is_empty());

        // Caller-provided invalid gap outside bounds must be rejected
        assert!(StitchedDataProvider::from_plan(StitchPlan {
            symbol: "EURUSD".into(),
            digits: 5,
            segments: vec![StitchSegment {
                file_path: f1,
                from_day: 100,
                to_day: 100,
                digits: 5,
            }],
            gaps: vec![CatalogGap {
                from_day: 90,
                to_day: 95,
                gap_days: 6,
            }],
        })
        .is_err());
    }

    #[test]
    fn test_fs_ask_stat_and_grant_export_import() {
        let td = TempDir::new("fs_stat_grants");
        let file_a = td.path.join("EURUSD_2024.ctf");
        let file_b = td.path.join("deleted.ctf");
        let sub_dir = td.path.join("sub");
        let sub_file = sub_dir.join("XAUUSD_part1.ctf");
        fs::create_dir_all(&sub_dir).unwrap();
        fs::write(&file_a, b"abcdef").unwrap();
        fs::write(&file_b, b"123").unwrap();
        fs::write(&sub_file, b"0123456789").unwrap();

        let reg = FsAskTokenRegistry::new();
        let ftok_a = reg.register_read_file(&file_a);
        let ftok_b = reg.register_read_file(&file_b);
        let dtok = reg.register_dir(&td.path);

        // Stat file token
        let st_file = reg.stat(&ftok_a).unwrap();
        assert_eq!(
            st_file,
            FsStat {
                name: "EURUSD_2024.ctf".into(),
                size: 6,
                is_dir: false
            }
        );

        // Stat dir token
        let st_dir = reg.stat(&dtok).unwrap();
        assert!(st_dir.is_dir);
        assert_eq!(st_dir.size, 0);

        // Stat dirToken::relPath
        let st_rel = reg.stat(&format!("{dtok}::sub/XAUUSD_part1.ctf")).unwrap();
        assert_eq!(
            st_rel,
            FsStat {
                name: "XAUUSD_part1.ctf".into(),
                size: 10,
                is_dir: false
            }
        );

        // Traversal rejected via dirToken::relPath
        assert!(matches!(
            reg.stat(&format!("{dtok}::../escape.ctf")),
            Err(SeamError::PathTraversal(_))
        ));

        // Export, delete file_b on disk, import into a fresh registry
        let exported = reg.export_grants();
        assert_eq!(exported.len(), 3);
        fs::remove_file(&file_b).unwrap();

        let reg2 = FsAskTokenRegistry::new();
        reg2.import_grants(&exported);

        // file_a and dir survive with identical tokens; deleted file_b was skipped
        assert_eq!(reg2.read_picked(&ftok_a).unwrap(), b"abcdef");
        assert!(matches!(reg2.read_picked(&ftok_b), Err(SeamError::InvalidToken(_))));
        assert_eq!(
            reg2.stat(&format!("{dtok}::sub/XAUUSD_part1.ctf")).unwrap().size,
            10
        );

        // Newly issued token must not collide with any previously issued ID
        let ftok_new = reg2.register_read_file(&sub_file);
        assert_ne!(ftok_new, ftok_a);
        assert_ne!(ftok_new, ftok_b);
        assert_eq!(ftok_new, "ftok_r_4");
    }
}
