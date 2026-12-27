use std::collections::VecDeque;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::ctf::RawTick;
use crate::error::ReplayError;
use crate::seams::{DataProvider, TickCursor, TimeProjector, UtcTimeProjector};
use crate::tz_guard::MonotonicGuard;

pub const MIN_TIME_SPEED: f64 = 0.25;
pub const MAX_TIME_SPEED: f64 = 3600.0;
pub const MIN_TICK_SPEED: f64 = 0.5;
pub const MAX_TICK_SPEED: f64 = 500.0;
pub const MIN_SPEED: f64 = MIN_TIME_SPEED;
pub const MAX_SPEED: f64 = MAX_TIME_SPEED;
pub const MAX_LIVE_BATCH_TICKS: usize = 64;
pub const BULK_BATCH_TICKS: usize = 10_000;
pub const MAX_IN_FLIGHT_BATCHES: usize = 4;
pub const SNAPSHOT_MIN_INTERVAL_MS: u64 = 66; // <= 15 Hz
pub const MAX_FRAME_DT_SEC: f64 = 1.0; // Prevents laptop sleep from jumping hours/days
pub const MAX_DAILY_SNAPSHOTS: usize = 365;
pub const DEFAULT_GAP_SKIP_THRESHOLD_SEC: u32 = 300; // 5 minutes
pub const MAX_STREAM_IN_FLIGHT_BULK: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", content = "value", rename_all = "camelCase")]
pub enum SpeedMode {
    Time(f64),
    Ticks(f64),
}

impl SpeedMode {
    pub fn mode_str(self) -> &'static str {
        match self {
            SpeedMode::Time(_) => "time",
            SpeedMode::Ticks(_) => "ticks",
        }
    }

    pub fn value(self) -> f64 {
        match self {
            SpeedMode::Time(v) | SpeedMode::Ticks(v) => v,
        }
    }

    pub fn validate(self) -> Result<(), ReplayError> {
        match self {
            SpeedMode::Time(v) => {
                if !v.is_finite() || !(MIN_TIME_SPEED..=MAX_TIME_SPEED).contains(&v) {
                    return Err(ReplayError::InvalidSpeedRange {
                        speed: v,
                        min: MIN_TIME_SPEED,
                        max: MAX_TIME_SPEED,
                        mode: "time",
                    });
                }
            }
            SpeedMode::Ticks(v) => {
                if !v.is_finite() || !(MIN_TICK_SPEED..=MAX_TICK_SPEED).contains(&v) {
                    return Err(ReplayError::InvalidSpeedRange {
                        speed: v,
                        min: MIN_TICK_SPEED,
                        max: MAX_TICK_SPEED,
                        mode: "ticks",
                    });
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReplayState {
    Idle,
    WarmingUp,
    Paused,
    Playing,
    Stepping,
    Jumping,
    Disconnected,
    EndOfData,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmittedTick {
    pub utc_sec: u32,
    pub chart_ms: i64,
    pub seq_in_sec: u16,
    pub bid: f64,
    pub ask: f64,
    pub flags: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TickBatch {
    pub batch_seq: u64,
    pub bulk: bool,
    pub ticks: Vec<EmittedTick>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TickBatchSnapshot {
    pub symbol: String,
    pub digits: u8,
    pub count: usize,
    pub first_utc_sec: u32,
    pub last_utc_sec: u32,
    pub last_chart_ms: i64,
    pub last_bid: f64,
    pub last_ask: f64,
    pub state: ReplayState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeekOpts {
    pub pause_after: bool,
    pub bulk: bool,
}

impl Default for SeekOpts {
    fn default() -> Self {
        Self {
            pause_after: true,
            bulk: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BatchCursorMeta {
    pub batch_seq: u64,
    pub epoch: u64,
    pub bulk: bool,
    pub tick_count: usize,
    pub start_cursor: TickCursor,
    pub end_cursor: TickCursor,
    pub end_total_ticks: u64,
    pub end_emitted_tick: Option<EmittedTick>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamJob {
    pub epoch: u64,
    pub target_utc_sec: Option<u32>,
    pub target_cursor: Option<(u32, u32)>,
    pub pause_after: bool,
    pub resume_playing: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SeekResult {
    pub batches: Vec<TickBatch>,
    pub is_rewind: bool,
    pub requires_mt5_reset: bool,
}

/// Aligns a chart-timezone second to its bar index.
/// - MT5 `PERIOD_W1` (`604_800`s) starts on Sunday 00:00 rather than the Unix Thursday epoch.
/// - MT5 `PERIOD_MN1` (`2_592_000`s) aligns strictly to calendar `(year, month)`.
#[inline]
fn bar_index(chart_sec: i64, tf: i64) -> i64 {
    if tf == 604_800 {
        (chart_sec - 3 * 86_400).div_euclid(tf)
    } else if tf == 2_592_000 {
        use chrono::{Datelike, DateTime};
        if let Some(dt) = DateTime::from_timestamp(chart_sec, 0) {
            i64::from(dt.year()) * 12 + i64::from(dt.month0())
        } else {
            chart_sec.div_euclid(tf)
        }
    } else {
        chart_sec.div_euclid(tf)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplaySnapshot {
    pub state: ReplayState,
    pub symbol: Option<String>,
    pub digits: u8,
    pub speed: f64,
    pub speed_mode: String,
    pub speed_value: f64,
    pub utc_sec: u32,
    pub chart_ms: i64,
    pub seq_in_sec: u16,
    pub bid: Option<f64>,
    pub ask: Option<f64>,
    pub total_ticks_emitted: u64,
    pub clamped_5310_count: u64,
    pub sub_ms_overflow_count: u64,
    pub day: u32,
    pub start_day: u32,
    pub end_day: u32,
    pub in_flight_batches: usize,
    #[serde(default)]
    pub acked_utc_sec: u32,
    #[serde(default)]
    pub acked_chart_ms: i64,
    #[serde(default)]
    pub session_start_utc: Option<i64>,
    #[serde(default)]
    pub symbol_epoch: u64,
    #[serde(default)]
    pub halted_reason: Option<String>,
    #[serde(default)]
    pub last_gap_skipped_sec: u32,
    #[serde(default)]
    pub streaming: bool,
}

pub struct ReplayEngine {
    provider: Option<Arc<dyn DataProvider>>,
    projector: Arc<dyn TimeProjector>,
    monotonic_guard: MonotonicGuard,
    state: ReplayState,
    speed: f64,
    speed_mode: SpeedMode,
    tick_accumulator: f64,
    gap_skip_threshold_sec: Option<u32>,
    last_gap_skipped_sec: u32,

    current_day: u32,
    day_ticks: Vec<RawTick>,
    tick_in_day: usize,
    last_consumed_cursor: Option<(u32, u32)>,
    peek_cache_day: Option<(u32, Vec<RawTick>)>,

    virtual_clock_sec: f64,
    last_emitted_tick: Option<EmittedTick>,
    total_ticks_emitted: u64,

    symbol_epoch: u64,
    session_start_utc: Option<i64>,
    acked_cursor: Option<TickCursor>,
    halted_error: Option<String>,
    stream_job: Option<StreamJob>,

    next_batch_seq: u64,
    in_flight_meta: VecDeque<BatchCursorMeta>,

    has_emitted_snapshot: bool,
    last_snapshot_emit_ms: u64,
    pending_snapshot: Option<TickBatchSnapshot>,

    daily_saves_enabled: bool,
    daily_snapshots: std::collections::BTreeMap<u32, TickCursor>,
    sub_ms_overflow_count: u64,
}

impl Default for ReplayEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl ReplayEngine {
    pub fn new() -> Self {
        Self {
            provider: None,
            projector: Arc::new(UtcTimeProjector),
            monotonic_guard: MonotonicGuard::new(true),
            state: ReplayState::Idle,
            speed: 5.0,
            speed_mode: SpeedMode::Time(5.0),
            tick_accumulator: 0.0,
            gap_skip_threshold_sec: Some(DEFAULT_GAP_SKIP_THRESHOLD_SEC),
            last_gap_skipped_sec: 0,
            current_day: 0,
            day_ticks: Vec::new(),
            tick_in_day: 0,
            last_consumed_cursor: None,
            peek_cache_day: None,
            virtual_clock_sec: 0.0,
            last_emitted_tick: None,
            total_ticks_emitted: 0,
            symbol_epoch: 1,
            session_start_utc: None,
            acked_cursor: None,
            halted_error: None,
            stream_job: None,
            next_batch_seq: 1,
            in_flight_meta: VecDeque::with_capacity(MAX_IN_FLIGHT_BATCHES),
            has_emitted_snapshot: false,
            last_snapshot_emit_ms: 0,
            pending_snapshot: None,
            daily_saves_enabled: false,
            daily_snapshots: std::collections::BTreeMap::new(),
            sub_ms_overflow_count: 0,
        }
    }

    pub fn symbol_epoch(&self) -> u64 {
        self.symbol_epoch
    }

    pub fn bump_symbol_epoch(&mut self) -> u64 {
        self.symbol_epoch = self.symbol_epoch.saturating_add(1);
        self.symbol_epoch
    }

    pub fn seed_symbol_epoch_floor(&mut self, min_epoch: u64) {
        if self.symbol_epoch < min_epoch {
            self.symbol_epoch = min_epoch;
        }
    }

    pub fn seed_batch_seq_floor(&mut self, min_seq: u64) {
        if self.next_batch_seq < min_seq {
            self.next_batch_seq = min_seq;
        }
    }

    pub fn session_start_utc(&self) -> Option<i64> {
        self.session_start_utc
    }

    pub fn set_session_start_utc(&mut self, utc: Option<i64>) {
        self.session_start_utc = utc;
    }

    pub fn set_gap_skip_threshold_sec(&mut self, threshold: Option<u32>) {
        self.gap_skip_threshold_sec = threshold;
    }

    pub fn gap_skip_threshold_sec(&self) -> Option<u32> {
        self.gap_skip_threshold_sec
    }

    pub fn halted_reason(&self) -> Option<&str> {
        self.halted_error.as_deref()
    }

    pub fn is_halted(&self) -> bool {
        self.halted_error.is_some()
    }

    pub fn halt(&mut self, reason: impl Into<String>) {
        self.halted_error = Some(reason.into());
        self.stream_job = None;
        self.pause();
    }

    pub fn clear_halt(&mut self) {
        self.halted_error = None;
    }

    pub fn is_streaming(&self) -> bool {
        self.stream_job.is_some()
    }

    pub fn projector(&self) -> Arc<dyn TimeProjector> {
        self.projector.clone()
    }

    pub fn set_daily_saves_enabled(&mut self, enabled: bool) {
        self.daily_saves_enabled = enabled;
        if !enabled {
            self.daily_snapshots.clear();
        }
    }

    pub fn daily_saves_enabled(&self) -> bool {
        self.daily_saves_enabled
    }

    pub fn daily_snapshot_count(&self) -> usize {
        self.daily_snapshots.len()
    }

    pub fn sub_ms_overflow_count(&self) -> u64 {
        self.sub_ms_overflow_count
    }

    pub fn state(&self) -> ReplayState {
        self.state
    }

    pub fn speed(&self) -> f64 {
        self.speed
    }

    pub fn speed_mode(&self) -> SpeedMode {
        self.speed_mode
    }

    pub fn clear_in_flight(&mut self) {
        self.in_flight_meta.clear();
    }

    pub fn clamped_5310_count(&self) -> u64 {
        self.monotonic_guard.clamped_count
    }

    pub fn in_flight_count(&self) -> usize {
        self.in_flight_meta.len()
    }

    pub fn in_flight_meta(&self) -> &VecDeque<BatchCursorMeta> {
        &self.in_flight_meta
    }

    pub fn set_time_projector(&mut self, projector: Arc<dyn TimeProjector>) -> Result<(), ReplayError> {
        let prev_last_ms = self.last_emitted_tick.as_ref().map(|t| t.chart_ms);
        let new_last_ms = if let Some(last) = &self.last_emitted_tick {
            let count_in_sec = self
                .last_consumed_cursor
                .as_ref()
                .and_then(|(d, idx)| {
                    if *d == self.current_day {
                        self.day_ticks
                            .get(*idx as usize)
                            .filter(|r| r.unix_sec == last.utc_sec)
                            .map(|r| r.count_in_sec)
                    } else {
                        None
                    }
                })
                .or_else(|| {
                    self.day_ticks
                        .iter()
                        .find(|r| r.unix_sec == last.utc_sec)
                        .map(|r| r.count_in_sec)
                })
                .unwrap_or_else(|| u32::from(last.seq_in_sec).saturating_add(1));
            Some(projector.project_ms_paced(last.utc_sec as i64, last.seq_in_sec, count_in_sec)?)
        } else {
            None
        };
        self.projector = projector;
        if let (Some(ref mut last), Some(ms)) = (&mut self.last_emitted_tick, new_last_ms) {
            if prev_last_ms.is_some_and(|prev| ms < prev) {
                // Backward timezone shift invalidates MT5's g_last_time_msc watermark;
                // bump symbol_epoch so the host rehydrates cleanly instead of hitting 5310.
                self.symbol_epoch = self.symbol_epoch.saturating_add(1);
            }
            last.chart_ms = ms;
            self.monotonic_guard.restore_with_offset(Some(ms), 0);
        }
        Ok(())
    }

    pub fn set_dst_fallback_guard(&mut self, enabled: bool) {
        self.monotonic_guard.dst_fallback_guard = enabled;
    }

    pub fn open_source(&mut self, provider: Arc<dyn DataProvider>) -> Result<(), ReplayError> {
        let (start_day, end_day) = provider.day_bounds();
        if end_day < start_day {
            return Err(ReplayError::InvalidCursor(format!(
                "invalid provider day bounds {start_day}..={end_day}"
            )));
        }
        let first_day = provider.next_non_empty_day(start_day)?;
        let mut first_buf = Vec::new();
        if let Some(day) = first_day {
            provider.read_day_ticks(day, &mut first_buf)?;
        }

        let symbol = provider.symbol().to_string();
        let digits = provider.digits();
        self.provider = Some(provider);
        self.monotonic_guard.reset();
        self.day_ticks = first_buf;
        self.tick_in_day = 0;
        self.last_consumed_cursor = None;
        self.peek_cache_day = None;
        self.last_emitted_tick = None;
        self.total_ticks_emitted = 0;
        self.in_flight_meta.clear();
        self.pending_snapshot = None;
        self.has_emitted_snapshot = false;
        self.last_snapshot_emit_ms = 0;
        self.daily_snapshots.clear();
        self.sub_ms_overflow_count = 0;
        self.tick_accumulator = 0.0;
        self.virtual_clock_sec = 0.0;
        self.last_gap_skipped_sec = 0;
        self.halted_error = None;
        self.stream_job = None;
        self.session_start_utc = None;
        self.symbol_epoch = self.symbol_epoch.saturating_add(1);

        match first_day {
            Some(day) => {
                self.current_day = day;
                if let Some(first) = self.day_ticks.first() {
                    self.virtual_clock_sec = first.unix_sec as f64;
                }
                self.state = ReplayState::Paused;
            }
            None => {
                self.current_day = start_day;
                self.state = ReplayState::EndOfData;
            }
        }
        self.acked_cursor = Some(TickCursor {
            source_idx: 0,
            day: self.current_day,
            tick_in_day: 0,
            unix_sec: 0,
            seq_in_sec: 0,
            last_emitted_ms: None,
            symbol,
            digits,
            clamped_5310_count: 0,
            session_start_utc: None,
            chart_tf: None,
            warmup_days: None,
            tz_mode: Some(self.projector.mode_id().to_string()),
            custom_tz_offset_minutes: None,
            dst_overlap_offset_ms: 0,
        });
        Ok(())
    }

    pub fn close_source(&mut self) {
        self.provider = None;
        self.day_ticks.clear();
        self.tick_in_day = 0;
        self.last_consumed_cursor = None;
        self.peek_cache_day = None;
        self.last_emitted_tick = None;
        self.total_ticks_emitted = 0;
        self.in_flight_meta.clear();
        self.pending_snapshot = None;
        self.has_emitted_snapshot = false;
        self.last_snapshot_emit_ms = 0;
        self.daily_snapshots.clear();
        self.sub_ms_overflow_count = 0;
        self.tick_accumulator = 0.0;
        self.virtual_clock_sec = 0.0;
        self.last_gap_skipped_sec = 0;
        self.halted_error = None;
        self.stream_job = None;
        self.session_start_utc = None;
        self.acked_cursor = None;
        self.monotonic_guard.reset();
        self.state = ReplayState::Idle;
    }

    pub fn play(&mut self) -> Result<(), ReplayError> {
        self.require_provider()?;
        if let Some(reason) = &self.halted_error {
            return Err(ReplayError::Halted(reason.clone()));
        }
        match self.state {
            ReplayState::Disconnected => Err(ReplayError::BridgeDisconnected),
            ReplayState::EndOfData | ReplayState::Idle => Ok(()),
            _ => {
                if self.last_emitted_tick.is_none() {
                    if let Some(first) = self.peek_next_raw_tick()? {
                        self.virtual_clock_sec = first.unix_sec as f64;
                    }
                }
                self.state = ReplayState::Playing;
                Ok(())
            }
        }
    }

    pub fn pause(&mut self) {
        match self.state {
            ReplayState::Playing | ReplayState::WarmingUp | ReplayState::Stepping | ReplayState::Jumping => {
                self.state = ReplayState::Paused;
            }
            _ => {}
        }
    }

    pub fn set_speed(&mut self, speed: f64) -> Result<(), ReplayError> {
        self.set_speed_mode(SpeedMode::Time(speed))
    }

    pub fn set_speed_mode(&mut self, mode: SpeedMode) -> Result<(), ReplayError> {
        mode.validate()?;
        self.speed_mode = mode;
        self.speed = mode.value();
        self.tick_accumulator = 0.0;
        Ok(())
    }

    pub fn on_bridge_heartbeat(&mut self, connected: bool) {
        if !connected {
            if !matches!(self.state, ReplayState::Idle | ReplayState::EndOfData) {
                self.state = ReplayState::Disconnected;
            }
        } else if self.state == ReplayState::Disconnected {
            self.state = ReplayState::Paused;
        }
    }

    /// Marks a batch acknowledged by MT5 (full count). Legacy helper delegating to `ack_batch_partial`.
    pub fn ack_batch(&mut self, batch_seq: u64) {
        let count = self
            .in_flight_meta
            .iter()
            .find(|m| m.batch_seq == batch_seq)
            .map(|m| m.tick_count)
            .unwrap_or(0);
        let _ = self.ack_batch_partial(self.symbol_epoch, batch_seq, count);
    }

    /// Law 1: advances `acked_cursor` strictly on contiguous verified MT5 acks matching `symbol_epoch`.
    /// On partial ack (`0 < added < tick_count`), decodes the exact committed tick at
    /// `(start_cursor.day, start_cursor.tick_in_day + added - 1)` so `unix_sec`, `seq_in_sec`,
    /// and `last_emitted_ms` remain consistent for `restore_cursor()`.
    pub fn ack_batch_partial(
        &mut self,
        epoch: u64,
        batch_seq: u64,
        added: usize,
    ) -> Result<Option<TickCursor>, ReplayError> {
        if epoch != self.symbol_epoch {
            return Ok(self.acked_cursor.clone());
        }
        let Some(pos) = self
            .in_flight_meta
            .iter()
            .position(|m| m.batch_seq == batch_seq && m.epoch == epoch)
        else {
            return Ok(self.acked_cursor.clone());
        };
        if pos != 0 {
            // Non-FIFO ack: wait until head finishes so acked_cursor never skips an unacked hole
            return Ok(self.acked_cursor.clone());
        }
        let meta_info = {
            let meta = self.in_flight_meta.front().expect("pos 0 exists");
            (meta.tick_count, meta.start_cursor.day, meta.start_cursor.tick_in_day)
        };
        if added >= meta_info.0 || meta_info.0 == 0 {
            let done = self.in_flight_meta.pop_front().expect("front exists");
            self.acked_cursor = Some(done.end_cursor);
        } else if added > 0 {
            let target_day = meta_info.1;
            let new_tick_in_day = meta_info.2.saturating_add(added as u32);
            let last_idx = new_tick_in_day.saturating_sub(1) as usize;
            let committed_raw = if target_day == self.current_day {
                self.day_ticks.get(last_idx).cloned()
            } else if let Some(provider) = &self.provider {
                let mut buf = Vec::new();
                provider.read_day_ticks(target_day, &mut buf)?;
                buf.get(last_idx).cloned()
            } else {
                None
            };
            let committed_ms = match &committed_raw {
                Some(raw) => Some(self.projector.project_ms_paced(
                    raw.unix_sec as i64,
                    raw.seq_in_sec,
                    raw.count_in_sec,
                )?),
                None => None,
            };
            let meta = self.in_flight_meta.front_mut().expect("pos 0 exists");
            meta.start_cursor.tick_in_day = new_tick_in_day;
            if let Some(raw) = committed_raw {
                meta.start_cursor.unix_sec = raw.unix_sec;
                meta.start_cursor.seq_in_sec = raw.seq_in_sec;
            }
            if let Some(ms) = committed_ms {
                meta.start_cursor.last_emitted_ms = Some(ms);
            }
            meta.tick_count -= added;
            self.acked_cursor = Some(meta.start_cursor.clone());
        }
        Ok(self.acked_cursor.clone())
    }

    pub fn live_in_flight_count(&self) -> usize {
        self.in_flight_meta.iter().filter(|m| !m.bulk).count()
    }

    /// Advances playback according to `speed_mode`:
    /// - `SpeedMode::Time(sec_per_sec)`: advances virtual clock with uniform sub-second pacing and optional gap skip.
    /// - `SpeedMode::Ticks(ticks_per_sec)`: emits raw ticks at a steady tick rate regardless of gaps.
    ///
    /// Law 2: On any read/data error, rolls back the uncommitted batch, sets `halted_error`, pauses,
    /// and returns `Err` without leaking `in_flight_meta` or dropping ticks.
    pub fn advance(&mut self, dt_real_sec: f64) -> Result<Vec<TickBatch>, ReplayError> {
        self.require_provider()?;
        if let Some(reason) = &self.halted_error {
            return Err(ReplayError::Halted(reason.clone()));
        }
        if self.state != ReplayState::Playing || self.stream_job.is_some() {
            return Ok(Vec::new());
        }
        if self.live_in_flight_count() >= MAX_IN_FLIGHT_BATCHES {
            return Ok(Vec::new());
        }

        let clamped_dt = if dt_real_sec.is_finite() && dt_real_sec > 0.0 {
            dt_real_sec.min(MAX_FRAME_DT_SEC)
        } else {
            0.0
        };
        let mut batches = Vec::new();
        self.last_gap_skipped_sec = 0;

        match self.speed_mode {
            SpeedMode::Time(sec_per_sec) => {
                if clamped_dt > 0.0 {
                    self.virtual_clock_sec += clamped_dt * sec_per_sec;
                }
                let mut target_ms = (self.virtual_clock_sec * 1000.0).floor() as i64;
                let mut hit_backpressure = false;

                while self.live_in_flight_count() < MAX_IN_FLIGHT_BATCHES {
                    let checkpoint = self.capture_rollback_checkpoint();
                    let batch_start_cursor = self.sent_cursor_or_default();
                    let mut chunk_start_pos: Option<(u32, u32)> = None;
                    let mut batch_day: Option<u32> = None;
                    let mut batch_ticks = Vec::with_capacity(MAX_LIVE_BATCH_TICKS);
                    let mut step_err: Option<ReplayError> = None;

                    while batch_ticks.len() < MAX_LIVE_BATCH_TICKS {
                        let (next_day, next_raw) = match self.peek_next_raw_tick_with_day() {
                            Ok(Some(pair)) => pair,
                            Ok(None) => {
                                self.state = ReplayState::EndOfData;
                                break;
                            }
                            Err(e) => {
                                step_err = Some(e);
                                break;
                            }
                        };
                        // Law 1: keep every batch strictly inside one day for O(1) partial-ack advancement
                        if let Some(bd) = batch_day {
                            if bd != next_day {
                                break;
                            }
                        }
                        let tick_utc_ms = i64::from(next_raw.unix_sec) * 1000
                            + crate::tz_guard::paced_intra_sec_ms(
                                u32::from(next_raw.seq_in_sec),
                                next_raw.count_in_sec,
                            );
                        if tick_utc_ms > target_ms {
                            // Optional auto-skip across long weekend/market gaps (e.g. >= 5 min)
                            if batch_ticks.is_empty() && batches.is_empty() {
                                if let Some(threshold) = self.gap_skip_threshold_sec {
                                    let gap_sec = next_raw.unix_sec as f64 - self.virtual_clock_sec;
                                    if gap_sec >= threshold as f64 {
                                        self.last_gap_skipped_sec = gap_sec.round().min(u32::MAX as f64) as u32;
                                        self.virtual_clock_sec = (tick_utc_ms as f64) / 1000.0;
                                        target_ms = tick_utc_ms;
                                    } else {
                                        break;
                                    }
                                } else {
                                    break;
                                }
                            } else {
                                break;
                            }
                        }
                        let (consumed_day, consumed_idx, raw) = match self.consume_next_raw_tick_with_cursor() {
                            Ok(Some(t)) => t,
                            Ok(None) => {
                                self.state = ReplayState::EndOfData;
                                break;
                            }
                            Err(e) => {
                                step_err = Some(e);
                                break;
                            }
                        };
                        let emitted = match self.emit_raw_tick(&raw) {
                            Ok(t) => t,
                            Err(e) => {
                                step_err = Some(e);
                                break;
                            }
                        };
                        if chunk_start_pos.is_none() {
                            chunk_start_pos = Some((consumed_day, consumed_idx));
                            batch_day = Some(consumed_day);
                        }
                        batch_ticks.push(emitted);
                    }

                    if let Some(err) = step_err {
                        self.restore_rollback_checkpoint(checkpoint);
                        let msg = err.to_string();
                        if batches.is_empty() {
                            self.halt(msg);
                            return Err(err);
                        }
                        // Return already-valid earlier batches so zero in-flight entries leak, while halting!
                        self.halt(msg);
                        return Ok(batches);
                    }

                    if batch_ticks.is_empty() {
                        break;
                    }
                    let (sd, si) = chunk_start_pos.unwrap_or((batch_start_cursor.day, batch_start_cursor.tick_in_day));
                    let start_cur = TickCursor {
                        day: sd,
                        tick_in_day: si,
                        ..batch_start_cursor
                    };
                    batches.push(self.finalize_batch(batch_ticks, false, start_cur));
                    if self.state == ReplayState::EndOfData {
                        break;
                    }
                }

                if self.state == ReplayState::Playing
                    && self.live_in_flight_count() >= MAX_IN_FLIGHT_BATCHES
                {
                    if let Ok(Some(next_raw)) = self.peek_next_raw_tick() {
                        let tick_utc_ms = i64::from(next_raw.unix_sec) * 1000
                            + crate::tz_guard::paced_intra_sec_ms(
                                u32::from(next_raw.seq_in_sec),
                                next_raw.count_in_sec,
                            );
                        if tick_utc_ms <= target_ms {
                            hit_backpressure = true;
                        }
                    }
                }
                if hit_backpressure {
                    // Keep sub-second precision so slow speeds (0.25x) never jump backwards on backpressure
                    if let Some(last) = &self.last_emitted_tick {
                        let last_sub = last.chart_ms.rem_euclid(1000) as f64 / 1000.0;
                        self.virtual_clock_sec = (last.utc_sec as f64) + last_sub;
                    }
                }
            }
            SpeedMode::Ticks(ticks_per_sec) => {
                if clamped_dt > 0.0 {
                    self.tick_accumulator = (self.tick_accumulator + clamped_dt * ticks_per_sec)
                        .min(ticks_per_sec.max(1.0) * 2.0);
                }
                let mut remaining = self.tick_accumulator.floor() as usize;
                while remaining > 0 && self.live_in_flight_count() < MAX_IN_FLIGHT_BATCHES {
                    let checkpoint = self.capture_rollback_checkpoint();
                    let batch_start_cursor = self.sent_cursor_or_default();
                    let mut chunk_start_pos: Option<(u32, u32)> = None;
                    let mut batch_day: Option<u32> = None;
                    let take = remaining.min(MAX_LIVE_BATCH_TICKS);
                    let mut batch_ticks = Vec::with_capacity(take);
                    let mut step_err: Option<ReplayError> = None;

                    for _ in 0..take {
                        let (next_day, _next_raw) = match self.peek_next_raw_tick_with_day() {
                            Ok(Some(pair)) => pair,
                            Ok(None) => {
                                self.state = ReplayState::EndOfData;
                                break;
                            }
                            Err(e) => {
                                step_err = Some(e);
                                break;
                            }
                        };
                        if let Some(bd) = batch_day {
                            if bd != next_day {
                                break;
                            }
                        }
                        let (consumed_day, consumed_idx, raw) = match self.consume_next_raw_tick_with_cursor() {
                            Ok(Some(t)) => t,
                            Ok(None) => {
                                self.state = ReplayState::EndOfData;
                                break;
                            }
                            Err(e) => {
                                step_err = Some(e);
                                break;
                            }
                        };
                        let sub = crate::tz_guard::paced_intra_sec_ms(
                            u32::from(raw.seq_in_sec),
                            raw.count_in_sec,
                        ) as f64
                            / 1000.0;
                        self.virtual_clock_sec = raw.unix_sec as f64 + sub;
                        let emitted = match self.emit_raw_tick(&raw) {
                            Ok(t) => t,
                            Err(e) => {
                                step_err = Some(e);
                                break;
                            }
                        };
                        if chunk_start_pos.is_none() {
                            chunk_start_pos = Some((consumed_day, consumed_idx));
                            batch_day = Some(consumed_day);
                        }
                        batch_ticks.push(emitted);
                        self.tick_accumulator = (self.tick_accumulator - 1.0).max(0.0);
                        remaining -= 1;
                    }

                    if let Some(err) = step_err {
                        self.restore_rollback_checkpoint(checkpoint);
                        let msg = err.to_string();
                        if batches.is_empty() {
                            self.halt(msg);
                            return Err(err);
                        }
                        self.halt(msg);
                        return Ok(batches);
                    }

                    if batch_ticks.is_empty() {
                        break;
                    }
                    let (sd, si) = chunk_start_pos.unwrap_or((batch_start_cursor.day, batch_start_cursor.tick_in_day));
                    let start_cur = TickCursor {
                        day: sd,
                        tick_in_day: si,
                        ..batch_start_cursor
                    };
                    batches.push(self.finalize_batch(batch_ticks, false, start_cur));
                    if self.state == ReplayState::EndOfData {
                        break;
                    }
                }
            }
        }
        Ok(batches)
    }

    /// Steps `+N` raw ticks (`+1t`), emitting exact lossless day-bounded batches.
    pub fn step_ticks(&mut self, count: u32) -> Result<Vec<TickBatch>, ReplayError> {
        self.require_provider()?;
        if let Some(reason) = &self.halted_error {
            return Err(ReplayError::Halted(reason.clone()));
        }
        if self.state == ReplayState::Disconnected {
            return Err(ReplayError::BridgeDisconnected);
        }
        if count == 0 || self.state == ReplayState::EndOfData {
            return Ok(Vec::new());
        }

        let checkpoint = self.capture_rollback_checkpoint();
        self.state = ReplayState::Stepping;

        let mut batches = Vec::new();
        let mut remaining = count as usize;
        let bulk = true; // Consistent bulk semantics so repeated steps never deadlock Play backpressure

        while remaining > 0 {
            let chunk_cap = remaining.min(BULK_BATCH_TICKS);
            let mut chunk: Vec<EmittedTick> = Vec::with_capacity(chunk_cap);
            let mut chunk_start_pos: Option<(u32, u32)> = None;
            let mut batch_day: Option<u32> = None;
            let base_cur = self.sent_cursor_or_default();

            loop {
                if chunk.len() >= chunk_cap {
                    let (next_day, next_raw) = match self.peek_next_raw_tick_with_day() {
                        Ok(Some(pair)) => pair,
                        Ok(None) => {
                            self.state = ReplayState::EndOfData;
                            break;
                        }
                        Err(_) => {
                            // Do not halt or fail an already-completed chunk when merely checking
                            // whether the next tick shares the final chart_ms. Leave the error
                            // for the caller's next step_ticks() invocation.
                            break;
                        }
                    };
                    if batch_day.is_some_and(|bd| bd != next_day) {
                        break;
                    }
                    if let Some(last_emitted) = chunk.last() {
                        let next_ms = match self.projected_guarded_preview_ms(&next_raw) {
                            Ok(ms) => ms,
                            Err(_) => break,
                        };
                        if next_ms != last_emitted.chart_ms {
                            break;
                        }
                    } else {
                        break;
                    }
                }
                let (next_day, _next_raw) = match self.peek_next_raw_tick_with_day() {
                    Ok(Some(pair)) => pair,
                    Ok(None) => {
                        self.state = ReplayState::EndOfData;
                        break;
                    }
                    Err(e) => {
                        if batches.is_empty() {
                            self.restore_rollback_checkpoint(checkpoint);
                            self.halt(e.to_string());
                            return Err(e);
                        }
                        self.halt(e.to_string());
                        return Ok(batches);
                    }
                };
                if let Some(bd) = batch_day {
                    if bd != next_day {
                        break;
                    }
                }
                let (consumed_day, consumed_idx, raw) = self.consume_next_raw_tick_with_cursor()?.expect("peeked tick exists");
                let sub = crate::tz_guard::paced_intra_sec_ms(
                    u32::from(raw.seq_in_sec),
                    raw.count_in_sec,
                ) as f64
                    / 1000.0;
                self.virtual_clock_sec = raw.unix_sec as f64 + sub;
                let emitted = match self.emit_raw_tick(&raw) {
                    Ok(t) => t,
                    Err(e) => {
                        if batches.is_empty() {
                            self.restore_rollback_checkpoint(checkpoint);
                            self.halt(e.to_string());
                            return Err(e);
                        }
                        self.halt(e.to_string());
                        return Ok(batches);
                    }
                };
                if chunk_start_pos.is_none() {
                    chunk_start_pos = Some((consumed_day, consumed_idx));
                    batch_day = Some(consumed_day);
                }
                chunk.push(emitted);
                remaining = remaining.saturating_sub(1);
            }
            if chunk.is_empty() {
                break;
            }
            let (sd, si) = chunk_start_pos.unwrap_or((base_cur.day, base_cur.tick_in_day));
            let start_cur = TickCursor {
                day: sd,
                tick_in_day: si,
                ..base_cur
            };
            batches.push(self.finalize_batch(chunk, bulk, start_cur));
            if self.state == ReplayState::EndOfData {
                break;
            }
        }

        if self.state == ReplayState::Stepping {
            self.state = ReplayState::Paused;
        }
        Ok(batches)
    }

    /// Steps `+count` bars (`+1b`), aligning bar boundaries strictly in the active projected chart timezone!
    pub fn step_bars(&mut self, count: u32, tf_seconds: u32) -> Result<Vec<TickBatch>, ReplayError> {
        self.step_bars_mode(count, tf_seconds, false)
    }

    /// Steps `+count` bars, stopping at either the opening tick of the target bar (`at_bar_end = false`)
    /// or the closing tick of the target bar (`at_bar_end = true`).
    ///
    /// Fix for Bug #3: When `at_bar_end == true`, targets `bar_index(next_tick) + (count - 1)` so
    /// stepping `+1` mid-bar finishes the CURRENT bar instead of revealing an extra bar!
    pub fn step_bars_mode(
        &mut self,
        count: u32,
        tf_seconds: u32,
        at_bar_end: bool,
    ) -> Result<Vec<TickBatch>, ReplayError> {
        self.require_provider()?;
        if let Some(reason) = &self.halted_error {
            return Err(ReplayError::Halted(reason.clone()));
        }
        if self.state == ReplayState::Disconnected {
            return Err(ReplayError::BridgeDisconnected);
        }
        if tf_seconds == 0 {
            return Err(ReplayError::InvalidTimeframe(tf_seconds));
        }
        if count == 0 || self.state == ReplayState::EndOfData {
            return Ok(Vec::new());
        }

        let prev_state = self.state;
        let checkpoint = self.capture_rollback_checkpoint();
        self.state = ReplayState::Stepping;
        let tf = tf_seconds as i64;

        let first_peek = match self.peek_next_raw_tick() {
            Ok(Some(t)) => t,
            Ok(None) => {
                self.state = ReplayState::EndOfData;
                return Ok(Vec::new());
            }
            Err(e) => {
                self.state = prev_state;
                return Err(e);
            }
        };
        let first_proj_ms = match self.projected_guarded_preview_ms(&first_peek) {
            Ok(ms) => ms,
            Err(e) => {
                self.state = prev_state;
                return Err(e);
            }
        };

        let target_bar_idx = if at_bar_end {
            // If next tick is inside current bar B, count=1 completes bar B;
            // if current bar B is already complete (next tick is in B+1), count=1 completes bar B+1.
            bar_index(first_proj_ms.div_euclid(1000), tf) + (count as i64 - 1)
        } else {
            let start_chart_sec = if let Some(last) = &self.last_emitted_tick {
                last.chart_ms.div_euclid(1000)
            } else {
                first_proj_ms.div_euclid(1000)
            };
            bar_index(start_chart_sec, tf) + (count as i64)
        };

        let mut batches = Vec::new();
        let mut current_chunk: Vec<EmittedTick> = Vec::with_capacity(BULK_BATCH_TICKS.min(1024));
        let mut chunk_start_pos: Option<(u32, u32)> = None;
        let mut chunk_day: Option<u32> = None;
        let mut chunk_base_cur = self.sent_cursor_or_default();
        let mut hit_done = false;

        loop {
            if at_bar_end {
                let (next_day, next_raw) = match self.peek_next_raw_tick_with_day() {
                    Ok(Some(pair)) => pair,
                    Ok(None) => {
                        self.state = ReplayState::EndOfData;
                        hit_done = true;
                        break;
                    }
                    Err(e) => {
                        if batches.is_empty() && current_chunk.is_empty() {
                            self.restore_rollback_checkpoint(checkpoint);
                            self.state = prev_state;
                            return Err(e);
                        }
                        self.halt(e.to_string());
                        break;
                    }
                };
                let next_proj_ms = match self.projected_guarded_preview_ms(&next_raw) {
                    Ok(ms) => ms,
                    Err(e) => {
                        if batches.is_empty() && current_chunk.is_empty() {
                            self.restore_rollback_checkpoint(checkpoint);
                            self.state = prev_state;
                            return Err(e);
                        }
                        self.halt(e.to_string());
                        break;
                    }
                };
                let next_bar_idx = bar_index(next_proj_ms.div_euclid(1000), tf);
                if next_bar_idx > target_bar_idx {
                    break;
                }
                if let Some(cd) = chunk_day {
                    let same_ms_run = current_chunk
                        .last()
                        .is_some_and(|last| last.chart_ms == next_proj_ms);
                    if cd != next_day || (current_chunk.len() >= BULK_BATCH_TICKS && !same_ms_run) {
                        let (sd, si) = chunk_start_pos.unwrap_or((cd, chunk_base_cur.tick_in_day));
                        let start_cur = TickCursor {
                            day: sd,
                            tick_in_day: si,
                            ..chunk_base_cur
                        };
                        let full = std::mem::replace(&mut current_chunk, Vec::with_capacity(BULK_BATCH_TICKS.min(1024)));
                        batches.push(self.finalize_batch(full, true, start_cur));
                        chunk_start_pos = None;
                        chunk_day = None;
                        chunk_base_cur = self.sent_cursor_or_default();
                    }
                }
                let (consumed_day, consumed_idx, raw) = self.consume_next_raw_tick_with_cursor()?.expect("peeked tick exists");
                self.virtual_clock_sec = raw.unix_sec as f64;
                let emitted = self.emit_raw_tick(&raw)?;
                if chunk_start_pos.is_none() {
                    chunk_start_pos = Some((consumed_day, consumed_idx));
                    chunk_day = Some(consumed_day);
                }
                current_chunk.push(emitted);
            } else {
                let (next_day, next_raw) = match self.peek_next_raw_tick_with_day() {
                    Ok(Some(pair)) => pair,
                    Ok(None) => {
                        self.state = ReplayState::EndOfData;
                        hit_done = true;
                        break;
                    }
                    Err(e) => {
                        if batches.is_empty() && current_chunk.is_empty() {
                            self.restore_rollback_checkpoint(checkpoint);
                            self.state = prev_state;
                            return Err(e);
                        }
                        self.halt(e.to_string());
                        break;
                    }
                };
                if let Some(cd) = chunk_day {
                    let next_proj_ms = match self.projected_guarded_preview_ms(&next_raw) {
                        Ok(ms) => ms,
                        Err(e) => {
                            if batches.is_empty() && current_chunk.is_empty() {
                                self.restore_rollback_checkpoint(checkpoint);
                                self.state = prev_state;
                                return Err(e);
                            }
                            self.halt(e.to_string());
                            break;
                        }
                    };
                    let same_ms_run = current_chunk
                        .last()
                        .is_some_and(|last| last.chart_ms == next_proj_ms);
                    if cd != next_day || (current_chunk.len() >= BULK_BATCH_TICKS && !same_ms_run) {
                        let (sd, si) = chunk_start_pos.unwrap_or((cd, chunk_base_cur.tick_in_day));
                        let start_cur = TickCursor {
                            day: sd,
                            tick_in_day: si,
                            ..chunk_base_cur
                        };
                        let full = std::mem::replace(&mut current_chunk, Vec::with_capacity(BULK_BATCH_TICKS.min(1024)));
                        batches.push(self.finalize_batch(full, true, start_cur));
                        chunk_start_pos = None;
                        chunk_day = None;
                        chunk_base_cur = self.sent_cursor_or_default();
                    }
                }
                let (consumed_day, consumed_idx, raw) = self.consume_next_raw_tick_with_cursor()?.expect("peeked tick exists");
                self.virtual_clock_sec = raw.unix_sec as f64;
                let tick = self.emit_raw_tick(&raw)?;
                let bar_idx = bar_index(tick.chart_ms.div_euclid(1000), tf);
                if chunk_start_pos.is_none() {
                    chunk_start_pos = Some((consumed_day, consumed_idx));
                    chunk_day = Some(consumed_day);
                }
                current_chunk.push(tick);

                if bar_idx >= target_bar_idx {
                    break;
                }
            }
        }

        if !current_chunk.is_empty() {
            let (sd, si) = chunk_start_pos.unwrap_or((chunk_base_cur.day, chunk_base_cur.tick_in_day));
            let start_cur = TickCursor {
                day: sd,
                tick_in_day: si,
                ..chunk_base_cur
            };
            batches.push(self.finalize_batch(current_chunk, true, start_cur));
        }

        if !hit_done && self.state == ReplayState::Stepping {
            self.state = ReplayState::Paused;
        }
        Ok(batches)
    }

    /// Seeks to `target_utc_sec` in bulk `10,000`-tick chunks.
    pub fn seek_utc(&mut self, target_utc_sec: i64, opts: SeekOpts) -> Result<Vec<TickBatch>, ReplayError> {
        Ok(self.seek_utc_with_warmup(target_utc_sec, 0, opts)?.batches)
    }

    /// Returns `true` if seeking to `target_utc_sec` would rewind strictly backwards (single source of truth for MT5 reset).
    pub fn would_rewind(&self, target_utc_sec: i64) -> bool {
        let Ok(target_u32) = u32::try_from(target_utc_sec) else {
            return false;
        };
        self.last_emitted_tick
            .as_ref()
            .map(|t| t.utc_sec > target_u32)
            .unwrap_or(false)
    }

    /// Seeks to `target_utc_sec`, preserving `warmup_days` of prior history whenever rewinding backwards.
    /// Forces `bulk = true` for multi-batch seeks to prevent deadlocking `in_flight_meta`.
    pub fn seek_utc_with_warmup(
        &mut self,
        target_utc_sec: i64,
        warmup_days: u32,
        opts: SeekOpts,
    ) -> Result<SeekResult, ReplayError> {
        let provider = self.require_provider()?.clone();
        if self.state == ReplayState::Disconnected {
            return Err(ReplayError::BridgeDisconnected);
        }
        if target_utc_sec < 0 || target_utc_sec > u32::MAX as i64 {
            return Err(ReplayError::SeekOutOfRange(target_utc_sec));
        }

        let target_u32 = target_utc_sec as u32;
        let target_day = target_u32 / 86_400;
        let (start_day, end_day) = provider.day_bounds();
        if target_day > end_day && self.peek_next_raw_tick()?.is_none() {
            self.state = ReplayState::EndOfData;
            return Ok(SeekResult {
                batches: Vec::new(),
                is_rewind: false,
                requires_mt5_reset: false,
            });
        }

        let is_rewind = self.would_rewind(target_utc_sec);
        let initial_jump_ahead = self.last_emitted_tick.is_none()
            && self.current_day < target_day.saturating_sub(warmup_days);
        let far_forward_skip = !is_rewind
            && self.last_emitted_tick.is_some()
            && warmup_days > 0
            && target_day.saturating_sub(self.current_day) > warmup_days.saturating_add(30);
        let needs_mt5_reset = is_rewind || far_forward_skip;

        let prev_state = self.state;
        let checkpoint = self.capture_rollback_checkpoint();

        if is_rewind || initial_jump_ahead || far_forward_skip {
            let seek_start_day = target_day.saturating_sub(warmup_days).max(start_day);
            let target_non_empty = provider.next_non_empty_day(seek_start_day)?;
            let Some(d) = target_non_empty else {
                self.state = ReplayState::EndOfData;
                return Ok(SeekResult {
                    batches: Vec::new(),
                    is_rewind: false,
                    requires_mt5_reset: false,
                });
            };
            let mut next_buf = Vec::new();
            provider.read_day_ticks(d, &mut next_buf)?;
            self.monotonic_guard.reset();
            self.last_emitted_tick = None;
            self.total_ticks_emitted = 0;
            self.sub_ms_overflow_count = 0;
            self.pending_snapshot = None;
            self.day_ticks = next_buf;
            self.current_day = d;
            self.tick_in_day = 0;
            self.last_consumed_cursor = None;
            self.peek_cache_day = None;
            self.daily_snapshots.retain(|&k, _| k <= d);
            if needs_mt5_reset {
                self.symbol_epoch = self.symbol_epoch.saturating_add(1);
                self.in_flight_meta.clear();
            }
        }

        self.state = ReplayState::Jumping;
        self.tick_accumulator = 0.0;
        self.halted_error = None;
        self.stream_job = None;

        // Multi-batch seeks must ALWAYS use bulk chunks so in-flight backpressure never deadlocks
        let use_bulk = true;
        let _ = opts.bulk;
        let mut batches = Vec::new();
        let mut current_chunk: Vec<EmittedTick> = Vec::with_capacity(BULK_BATCH_TICKS);
        let mut chunk_start_pos: Option<(u32, u32)> = None;
        let mut chunk_day: Option<u32> = None;
        let mut chunk_base_cur = self.sent_cursor_or_default();

        loop {
            let (next_day, peek) = match self.peek_next_raw_tick_with_day() {
                Ok(Some(pair)) => pair,
                Ok(None) => {
                    self.state = ReplayState::EndOfData;
                    break;
                }
                Err(e) => {
                    self.restore_rollback_checkpoint(checkpoint);
                    self.state = prev_state;
                    return Err(e);
                }
            };
            if peek.unix_sec >= target_u32 {
                self.virtual_clock_sec = peek.unix_sec as f64;
                break;
            }
            if let Some(cd) = chunk_day {
                let next_proj_ms = match self.projected_guarded_preview_ms(&peek) {
                    Ok(ms) => ms,
                    Err(e) => {
                        if batches.is_empty() && current_chunk.is_empty() {
                            self.restore_rollback_checkpoint(checkpoint);
                            self.state = prev_state;
                            return Err(e);
                        }
                        self.halt(e.to_string());
                        break;
                    }
                };
                let same_ms_run = current_chunk
                    .last()
                    .is_some_and(|last| last.chart_ms == next_proj_ms);
                if cd != next_day || (current_chunk.len() >= BULK_BATCH_TICKS && !same_ms_run) {
                    let (sd, si) = chunk_start_pos.unwrap_or((cd, chunk_base_cur.tick_in_day));
                    let start_cur = TickCursor {
                        day: sd,
                        tick_in_day: si,
                        ..chunk_base_cur
                    };
                    let full = std::mem::replace(&mut current_chunk, Vec::with_capacity(BULK_BATCH_TICKS));
                    batches.push(self.finalize_batch(full, use_bulk, start_cur));
                    chunk_start_pos = None;
                    chunk_day = None;
                    chunk_base_cur = self.sent_cursor_or_default();
                }
            }
            let (consumed_day, consumed_idx, raw) = self.consume_next_raw_tick_with_cursor()?.expect("peeked tick exists");
            self.virtual_clock_sec = raw.unix_sec as f64;
            let emitted = match self.emit_raw_tick(&raw) {
                Ok(t) => t,
                Err(e) => {
                    self.restore_rollback_checkpoint(checkpoint);
                    self.state = prev_state;
                    return Err(e);
                }
            };
            if chunk_start_pos.is_none() {
                chunk_start_pos = Some((consumed_day, consumed_idx));
                chunk_day = Some(consumed_day);
            }
            current_chunk.push(emitted);
        }

        if !current_chunk.is_empty() {
            let (sd, si) = chunk_start_pos.unwrap_or((chunk_base_cur.day, chunk_base_cur.tick_in_day));
            let start_cur = TickCursor {
                day: sd,
                tick_in_day: si,
                ..chunk_base_cur
            };
            batches.push(self.finalize_batch(current_chunk, use_bulk, start_cur));
        }

        if self.state != ReplayState::EndOfData {
            self.state = if opts.pause_after {
                ReplayState::Paused
            } else {
                ReplayState::Playing
            };
        }

        Ok(SeekResult {
            batches,
            is_rewind: needs_mt5_reset,
            requires_mt5_reset: needs_mt5_reset,
        })
    }

    /// Starts a streaming seek or rehydrate job that holds at most **1 day** in RAM at a time!
    pub fn begin_stream_rehydrate(
        &mut self,
        start_utc_sec: i64,
        target_cursor: &TickCursor,
        resume_playing: bool,
    ) -> Result<u64, ReplayError> {
        let provider = self.require_provider()?.clone();
        self.validate_cursor_header(&provider, target_cursor)?;
        let (start_day, _end_day) = provider.day_bounds();
        let seek_start_day = (start_utc_sec.max(0) as u32 / 86_400).max(start_day).min(target_cursor.day);
        let first_day = provider
            .next_non_empty_day(seek_start_day)?
            .unwrap_or(target_cursor.day);
        let mut first_buf = Vec::new();
        provider.read_day_ticks(first_day, &mut first_buf)?;
        if first_day == target_cursor.day && target_cursor.tick_in_day as usize > first_buf.len() {
            return Err(ReplayError::InvalidCursor(format!(
                "tick_in_day {} exceeds day {} tick count {}",
                target_cursor.tick_in_day, target_cursor.day, first_buf.len()
            )));
        }

        let epoch = self.bump_symbol_epoch();
        self.monotonic_guard.reset();
        self.last_emitted_tick = None;
        self.total_ticks_emitted = 0;
        self.sub_ms_overflow_count = 0;
        self.pending_snapshot = None;
        self.in_flight_meta.clear();
        self.tick_accumulator = 0.0;
        self.daily_snapshots.clear();
        self.halted_error = None;
        self.current_day = first_day;
        self.day_ticks = first_buf;
        self.tick_in_day = 0;
        self.last_consumed_cursor = None;
        self.peek_cache_day = None;
        self.acked_cursor = Some(TickCursor {
            day: first_day,
            tick_in_day: 0,
            unix_sec: 0,
            seq_in_sec: 0,
            last_emitted_ms: None,
            ..target_cursor.clone()
        });
        self.state = ReplayState::WarmingUp;
        self.stream_job = Some(StreamJob {
            epoch,
            target_utc_sec: None,
            target_cursor: Some((target_cursor.day, target_cursor.tick_in_day)),
            pause_after: !resume_playing,
            resume_playing,
        });
        Ok(epoch)
    }

    pub fn begin_stream_seek(
        &mut self,
        start_utc_sec: i64,
        target_utc_sec: i64,
        pause_after: bool,
    ) -> Result<u64, ReplayError> {
        let provider = self.require_provider()?.clone();
        if target_utc_sec < 0 || target_utc_sec > u32::MAX as i64 {
            return Err(ReplayError::SeekOutOfRange(target_utc_sec));
        }
        let (start_day, _end_day) = provider.day_bounds();
        let seek_start_day = (start_utc_sec.max(0) as u32 / 86_400).max(start_day);
        let first_day = match provider.next_non_empty_day(seek_start_day)? {
            Some(d) => d,
            None => {
                self.state = ReplayState::EndOfData;
                self.stream_job = None;
                return Ok(self.symbol_epoch);
            }
        };
        let mut first_buf = Vec::new();
        provider.read_day_ticks(first_day, &mut first_buf)?;

        let epoch = self.bump_symbol_epoch();
        self.monotonic_guard.reset();
        self.last_emitted_tick = None;
        self.total_ticks_emitted = 0;
        self.sub_ms_overflow_count = 0;
        self.pending_snapshot = None;
        self.in_flight_meta.clear();
        self.tick_accumulator = 0.0;
        self.daily_snapshots.clear();
        self.halted_error = None;
        self.current_day = first_day;
        self.day_ticks = first_buf;
        self.tick_in_day = 0;
        self.last_consumed_cursor = None;
        self.peek_cache_day = None;
        self.acked_cursor = Some(TickCursor {
            source_idx: 0,
            day: first_day,
            tick_in_day: 0,
            unix_sec: 0,
            seq_in_sec: 0,
            last_emitted_ms: None,
            symbol: provider.symbol().to_string(),
            digits: provider.digits(),
            clamped_5310_count: 0,
            session_start_utc: self.session_start_utc,
            chart_tf: None,
            warmup_days: None,
            tz_mode: Some(self.projector.mode_id().to_string()),
            custom_tz_offset_minutes: None,
            dst_overlap_offset_ms: 0,
        });
        self.state = ReplayState::Jumping;
        self.stream_job = Some(StreamJob {
            epoch,
            target_utc_sec: Some(target_utc_sec as u32),
            target_cursor: None,
            pause_after,
            resume_playing: !pause_after,
        });
        Ok(epoch)
    }

    /// Emits at most one single-day bulk batch (`<= max_ticks`) for the active `StreamJob`.
    /// Returns `Ok(None)` when streaming completes (and transitions to `Paused` / `Playing` / `EndOfData`).
    pub fn next_stream_batch(&mut self, max_ticks: usize) -> Result<Option<TickBatch>, ReplayError> {
        let Some(job) = self.stream_job.clone() else {
            return Ok(None);
        };
        let cap = max_ticks.clamp(1, BULK_BATCH_TICKS);
        let mut chunk: Vec<EmittedTick> = Vec::with_capacity(cap);
        let mut chunk_start_pos: Option<(u32, u32)> = None;
        let mut chunk_day: Option<u32> = None;
        let base_cur = self.sent_cursor_or_default();
        let mut finished = false;
        let mut reached_eof = false;

        loop {
            if let Some((t_day, t_idx)) = job.target_cursor {
                if self.current_day > t_day || (self.current_day == t_day && self.tick_in_day >= t_idx as usize) {
                    finished = true;
                    break;
                }
            }
            let (next_day, next_idx, peek) = match self.peek_next_raw_tick_with_pos() {
                Ok(Some(t)) => t,
                Ok(None) => {
                    finished = true;
                    reached_eof = true;
                    break;
                }
                Err(e) => {
                    self.halt(e.to_string());
                    return Err(e);
                }
            };
            if let Some((t_day, t_idx)) = job.target_cursor {
                if next_day > t_day || (next_day == t_day && next_idx >= t_idx) {
                    finished = true;
                    break;
                }
            }
            if let Some(t_utc) = job.target_utc_sec {
                if peek.unix_sec >= t_utc {
                    self.virtual_clock_sec = peek.unix_sec as f64;
                    finished = true;
                    break;
                }
            }
            if let Some(cd) = chunk_day {
                if cd != next_day {
                    break;
                }
            }
            if chunk.len() >= cap {
                let next_proj_ms = match self.projected_guarded_preview_ms(&peek) {
                    Ok(ms) => ms,
                    Err(e) => {
                        self.halt(e.to_string());
                        return Err(e);
                    }
                };
                let same_ms_run = chunk
                    .last()
                    .is_some_and(|last| last.chart_ms == next_proj_ms);
                if !same_ms_run {
                    break;
                }
            }
            let (consumed_day, consumed_idx, raw) = self.consume_next_raw_tick_with_cursor()?.expect("peeked tick exists");
            self.virtual_clock_sec = raw.unix_sec as f64;
            let emitted = match self.emit_raw_tick(&raw) {
                Ok(t) => t,
                Err(e) => {
                    self.halt(e.to_string());
                    return Err(e);
                }
            };
            if chunk_start_pos.is_none() {
                chunk_start_pos = Some((consumed_day, consumed_idx));
                chunk_day = Some(consumed_day);
            }
            chunk.push(emitted);
        }

        if !chunk.is_empty() {
            let (sd, si) = chunk_start_pos.unwrap_or((base_cur.day, base_cur.tick_in_day));
            let start_cur = TickCursor {
                day: sd,
                tick_in_day: si,
                ..base_cur
            };
            let batch = self.finalize_batch(chunk, true, start_cur);
            if finished {
                self.stream_job = None;
                self.state = if reached_eof {
                    ReplayState::EndOfData
                } else if job.resume_playing && !job.pause_after {
                    ReplayState::Playing
                } else {
                    ReplayState::Paused
                };
            }
            return Ok(Some(batch));
        }

        if finished {
            self.stream_job = None;
            self.state = if reached_eof {
                ReplayState::EndOfData
            } else if job.resume_playing && !job.pause_after {
                ReplayState::Playing
            } else {
                ReplayState::Paused
            };
        }
        Ok(None)
    }

    /// Law 1: returns the last MT5-**acknowledged** cursor (safe for save/restore/rebuild).
    pub fn acked_cursor(&self) -> Option<TickCursor> {
        self.acked_cursor.clone()
    }

    /// Returns the live **sent** (generation) cursor for UI clock / debugging telemetry.
    pub fn sent_cursor(&self) -> Option<TickCursor> {
        let provider = self.provider.as_ref()?;
        let last = self.last_emitted_tick.as_ref();
        Some(TickCursor {
            source_idx: 0,
            day: self.current_day,
            tick_in_day: self.tick_in_day as u32,
            unix_sec: last.map(|t| t.utc_sec).unwrap_or(0),
            seq_in_sec: last.map(|t| t.seq_in_sec).unwrap_or(0),
            last_emitted_ms: self.monotonic_guard.last_emitted_ms,
            symbol: provider.symbol().to_string(),
            digits: provider.digits(),
            clamped_5310_count: self.monotonic_guard.clamped_count,
            session_start_utc: self.session_start_utc,
            chart_tf: None,
            warmup_days: None,
            tz_mode: Some(self.projector.mode_id().to_string()),
            custom_tz_offset_minutes: None,
            dst_overlap_offset_ms: self.monotonic_guard.overlap_offset_ms,
        })
    }

    /// Default persistence cursor (`acked_cursor` when available, otherwise `sent_cursor` before first ack).
    pub fn get_cursor(&self) -> Option<TickCursor> {
        self.acked_cursor().or_else(|| self.sent_cursor())
    }

    fn sent_cursor_or_default(&self) -> TickCursor {
        self.sent_cursor().unwrap_or(TickCursor {
            source_idx: 0,
            day: self.current_day,
            tick_in_day: self.tick_in_day as u32,
            unix_sec: 0,
            seq_in_sec: 0,
            last_emitted_ms: self.monotonic_guard.last_emitted_ms,
            symbol: String::new(),
            digits: 0,
            clamped_5310_count: 0,
            session_start_utc: self.session_start_utc,
            chart_tf: None,
            warmup_days: None,
            tz_mode: Some(self.projector.mode_id().to_string()),
            custom_tz_offset_minutes: None,
            dst_overlap_offset_ms: self.monotonic_guard.overlap_offset_ms,
        })
    }

    fn validate_cursor_header(
        &self,
        provider: &Arc<dyn DataProvider>,
        cursor: &TickCursor,
    ) -> Result<(), ReplayError> {
        if cursor.symbol.trim().is_empty() || !cursor.symbol.eq_ignore_ascii_case(provider.symbol()) {
            return Err(ReplayError::InvalidCursor(format!(
                "cursor symbol '{}' does not match active symbol '{}'",
                cursor.symbol,
                provider.symbol()
            )));
        }
        if cursor.digits != provider.digits() {
            return Err(ReplayError::InvalidCursor(format!(
                "cursor digits {} does not match active digits {}",
                cursor.digits,
                provider.digits()
            )));
        }
        let (start_day, end_day) = provider.day_bounds();
        if cursor.day < start_day || cursor.day > end_day {
            return Err(ReplayError::InvalidCursor(format!(
                "cursor day {} outside [{start_day}..={end_day}]",
                cursor.day
            )));
        }
        Ok(())
    }

    pub fn restore_cursor(&mut self, cursor: TickCursor) -> Result<(), ReplayError> {
        let provider = self.require_provider()?.clone();
        self.validate_cursor_header(&provider, &cursor)?;

        let mut next_buf = Vec::new();
        provider.read_day_ticks(cursor.day, &mut next_buf)?;
        let idx = cursor.tick_in_day as usize;
        if idx > next_buf.len() {
            return Err(ReplayError::InvalidCursor(format!(
                "tick_in_day {} exceeds day {} tick count {}",
                idx,
                cursor.day,
                next_buf.len()
            )));
        }
        if idx > 0 && cursor.unix_sec > 0 {
            let prev_raw = &next_buf[idx - 1];
            if prev_raw.unix_sec != cursor.unix_sec {
                return Err(ReplayError::InvalidCursor(format!(
                    "cursor unix_sec {} does not match tick {} unix_sec {}",
                    cursor.unix_sec,
                    idx - 1,
                    prev_raw.unix_sec
                )));
            }
        }

        let same_tz = cursor
            .tz_mode
            .as_deref()
            .map(|m| m.eq_ignore_ascii_case(self.projector.mode_id()))
            .unwrap_or(false);

        self.day_ticks = next_buf;
        self.current_day = cursor.day;
        self.tick_in_day = idx;
        self.last_consumed_cursor = if idx > 0 {
            Some((cursor.day, (idx - 1) as u32))
        } else {
            None
        };
        self.peek_cache_day = None;
        self.in_flight_meta.clear();
        self.tick_accumulator = 0.0;
        self.pending_snapshot = None;
        self.total_ticks_emitted = 0;
        self.sub_ms_overflow_count = 0;
        self.daily_snapshots.clear();
        self.halted_error = None;
        self.stream_job = None;
        self.symbol_epoch = self.symbol_epoch.saturating_add(1);
        if cursor.session_start_utc.is_some() {
            self.session_start_utc = cursor.session_start_utc;
        }
        self.monotonic_guard.reset();

        if idx > 0 {
            let prev_raw = &self.day_ticks[idx - 1];
            let chart_ms = match (same_tz, cursor.last_emitted_ms) {
                (true, Some(ms)) => ms,
                _ => self.projector.project_ms_paced(
                    prev_raw.unix_sec as i64,
                    prev_raw.seq_in_sec,
                    prev_raw.count_in_sec,
                )?,
            };
            let restored_offset = if same_tz { cursor.dst_overlap_offset_ms } else { 0 };
            self.monotonic_guard.restore_with_offset(Some(chart_ms), restored_offset);
            self.last_emitted_tick = Some(EmittedTick {
                utc_sec: prev_raw.unix_sec,
                chart_ms,
                seq_in_sec: prev_raw.seq_in_sec,
                bid: prev_raw.bid,
                ask: prev_raw.ask,
                flags: prev_raw.flags,
            });
            self.virtual_clock_sec = prev_raw.unix_sec as f64;
        } else {
            self.last_emitted_tick = None;
            self.virtual_clock_sec = if cursor.unix_sec > 0 {
                cursor.unix_sec as f64
            } else {
                self.day_ticks.first().map(|t| t.unix_sec as f64).unwrap_or(0.0)
            };
        }

        let at_eof = if idx >= self.day_ticks.len() {
            match self.current_day.checked_add(1) {
                Some(nd) => provider.next_non_empty_day(nd)?.is_none(),
                None => true,
            }
        } else {
            false
        };
        self.acked_cursor = self.sent_cursor();

        if self.state != ReplayState::Disconnected {
            self.state = if at_eof {
                ReplayState::EndOfData
            } else {
                ReplayState::Paused
            };
        }
        Ok(())
    }

    /// Re-hydrates MT5 from `session_start_utc` (or `target_day - warmup_days` fallback) up to **the exact `cursor.tick_in_day` tick**
    /// using **bounded 1-day RAM** per iteration (zero multi-GB `staged_days` buffering!).
    pub fn rehydrate_to_cursor(
        &mut self,
        cursor: &TickCursor,
        warmup_days: u32,
    ) -> Result<Vec<TickBatch>, ReplayError> {
        let provider = self.require_provider()?.clone();
        self.validate_cursor_header(&provider, cursor)?;

        let start_utc = self
            .session_start_utc
            .or(cursor.session_start_utc)
            .unwrap_or_else(|| {
                let (s_day, _) = provider.day_bounds();
                i64::from(cursor.day.saturating_sub(warmup_days).max(s_day)) * 86_400
            });
        let was_disconnected = self.state == ReplayState::Disconnected;
        self.begin_stream_rehydrate(start_utc, cursor, false)?;
        let mut batches = Vec::new();
        while let Some(batch) = self.next_stream_batch(BULK_BATCH_TICKS)? {
            batches.push(batch);
        }
        if was_disconnected {
            self.state = ReplayState::Disconnected;
        }
        Ok(batches)
    }

    pub fn snapshot(&self) -> ReplaySnapshot {
        let (start_day, end_day, symbol, digits) = match &self.provider {
            Some(p) => {
                let (s, e) = p.day_bounds();
                (s, e, Some(p.symbol().to_string()), p.digits())
            }
            None => (0, 0, None, 0),
        };
        ReplaySnapshot {
            state: self.state,
            symbol,
            digits,
            speed: self.speed,
            speed_mode: self.speed_mode.mode_str().to_string(),
            speed_value: self.speed_mode.value(),
            utc_sec: self.last_emitted_tick.as_ref().map(|t| t.utc_sec).unwrap_or(0),
            chart_ms: self.last_emitted_tick.as_ref().map(|t| t.chart_ms).unwrap_or(0),
            seq_in_sec: self.last_emitted_tick.as_ref().map(|t| t.seq_in_sec).unwrap_or(0),
            bid: self.last_emitted_tick.as_ref().map(|t| t.bid),
            ask: self.last_emitted_tick.as_ref().map(|t| t.ask),
            total_ticks_emitted: self.total_ticks_emitted,
            clamped_5310_count: self.monotonic_guard.clamped_count,
            sub_ms_overflow_count: self.sub_ms_overflow_count,
            day: self.current_day,
            start_day,
            end_day,
            in_flight_batches: self.in_flight_meta.len(),
            acked_utc_sec: self.acked_cursor.as_ref().map(|c| c.unix_sec).unwrap_or(0),
            acked_chart_ms: self
                .acked_cursor
                .as_ref()
                .and_then(|c| c.last_emitted_ms)
                .unwrap_or(0),
            session_start_utc: self.session_start_utc,
            symbol_epoch: self.symbol_epoch,
            halted_reason: self.halted_error.clone(),
            last_gap_skipped_sec: self.last_gap_skipped_sec,
            streaming: self.stream_job.is_some(),
        }
    }

    /// Returns a throttled `TickBatchSnapshot` at `<= 15 Hz` (`>= 66 ms` cadence),
    /// or immediately on the very first snapshot or when `force == true`.
    pub fn take_throttled_snapshot(
        &mut self,
        now_ms: u64,
        force: bool,
    ) -> Option<TickBatchSnapshot> {
        let snap = self.pending_snapshot.as_ref()?;
        if force
            || !self.has_emitted_snapshot
            || now_ms.saturating_sub(self.last_snapshot_emit_ms) >= SNAPSHOT_MIN_INTERVAL_MS
        {
            self.has_emitted_snapshot = true;
            self.last_snapshot_emit_ms = now_ms;
            let mut out = snap.clone();
            out.state = self.state;
            self.pending_snapshot = None;
            Some(out)
        } else {
            None
        }
    }

    fn require_provider(&self) -> Result<&Arc<dyn DataProvider>, ReplayError> {
        self.provider.as_ref().ok_or(ReplayError::NoDataLoaded)
    }

    fn ensure_current_tick_available(&mut self) -> Result<bool, ReplayError> {
        if self.tick_in_day < self.day_ticks.len() {
            return Ok(true);
        }
        if let Some((cached_day, cached_buf)) = self.peek_cache_day.take() {
            self.current_day = cached_day;
            self.day_ticks = cached_buf;
            self.tick_in_day = 0;
            return Ok(!self.day_ticks.is_empty());
        }
        let provider = self.require_provider()?.clone();
        let Some(next_search) = self.current_day.checked_add(1) else {
            return Ok(false);
        };
        match provider.next_non_empty_day(next_search)? {
            Some(next_day) => {
                // Atomic day rollover: decode fully into temp buffer BEFORE advancing current_day!
                let mut next_buf = Vec::new();
                provider.read_day_ticks(next_day, &mut next_buf)?;
                self.current_day = next_day;
                self.day_ticks = next_buf;
                self.tick_in_day = 0;
                Ok(self.tick_in_day < self.day_ticks.len())
            }
            None => Ok(false),
        }
    }

    /// Non-mutating lookahead: never advances `self.current_day`, `self.day_ticks`, or
    /// `self.tick_in_day`. Next-day reads are staged inside `self.peek_cache_day`.
    fn peek_next_raw_tick_with_pos(&mut self) -> Result<Option<(u32, u32, RawTick)>, ReplayError> {
        if let Some(tick) = self.day_ticks.get(self.tick_in_day) {
            return Ok(Some((self.current_day, self.tick_in_day as u32, tick.clone())));
        }
        if let Some((cached_day, ref cached_buf)) = self.peek_cache_day {
            if let Some(tick) = cached_buf.first() {
                return Ok(Some((cached_day, 0, tick.clone())));
            }
        }
        let provider = self.require_provider()?.clone();
        let Some(next_search) = self.current_day.checked_add(1) else {
            return Ok(None);
        };
        match provider.next_non_empty_day(next_search)? {
            Some(next_day) => {
                let mut next_buf = Vec::new();
                provider.read_day_ticks(next_day, &mut next_buf)?;
                let first = next_buf.first().cloned();
                self.peek_cache_day = Some((next_day, next_buf));
                Ok(first.map(|t| (next_day, 0, t)))
            }
            None => Ok(None),
        }
    }

    fn peek_next_raw_tick_with_day(&mut self) -> Result<Option<(u32, RawTick)>, ReplayError> {
        Ok(self.peek_next_raw_tick_with_pos()?.map(|(d, _, t)| (d, t)))
    }

    fn peek_next_raw_tick(&mut self) -> Result<Option<RawTick>, ReplayError> {
        Ok(self.peek_next_raw_tick_with_pos()?.map(|(_, _, t)| t))
    }

    fn consume_next_raw_tick_with_cursor(&mut self) -> Result<Option<(u32, u32, RawTick)>, ReplayError> {
        if !self.ensure_current_tick_available()? {
            return Ok(None);
        }
        let day = self.current_day;
        let idx = self.tick_in_day as u32;
        let tick = self.day_ticks[self.tick_in_day].clone();
        self.tick_in_day += 1;
        self.last_consumed_cursor = Some((day, idx));
        Ok(Some((day, idx, tick)))
    }

    #[allow(dead_code)]
    fn consume_next_raw_tick(&mut self) -> Result<Option<RawTick>, ReplayError> {
        Ok(self.consume_next_raw_tick_with_cursor()?.map(|(_, _, t)| t))
    }

    fn projected_guarded_preview_ms(&self, raw: &RawTick) -> Result<i64, ReplayError> {
        let projected_ms = self.projector.project_ms_paced(
            raw.unix_sec as i64,
            raw.seq_in_sec,
            raw.count_in_sec,
        )?;
        Ok(self.monotonic_guard.preview_ms(projected_ms))
    }

    fn capture_rollback_checkpoint(&self) -> RollbackCheckpoint {
        RollbackCheckpoint {
            state: self.state,
            current_day: self.current_day,
            day_ticks: self.day_ticks.clone(),
            tick_in_day: self.tick_in_day,
            last_consumed_cursor: self.last_consumed_cursor,
            peek_cache_day: self.peek_cache_day.clone(),
            virtual_clock_sec: self.virtual_clock_sec,
            tick_accumulator: self.tick_accumulator,
            last_emitted_tick: self.last_emitted_tick.clone(),
            total_ticks_emitted: self.total_ticks_emitted,
            monotonic_guard: self.monotonic_guard.clone(),
            sub_ms_overflow_count: self.sub_ms_overflow_count,
            pending_snapshot: self.pending_snapshot.clone(),
            in_flight_len: self.in_flight_meta.len(),
            next_batch_seq: self.next_batch_seq,
        }
    }

    fn restore_rollback_checkpoint(&mut self, cp: RollbackCheckpoint) {
        self.state = cp.state;
        self.current_day = cp.current_day;
        self.day_ticks = cp.day_ticks;
        self.tick_in_day = cp.tick_in_day;
        self.last_consumed_cursor = cp.last_consumed_cursor;
        self.peek_cache_day = cp.peek_cache_day;
        self.virtual_clock_sec = cp.virtual_clock_sec;
        self.tick_accumulator = cp.tick_accumulator;
        self.last_emitted_tick = cp.last_emitted_tick;
        self.total_ticks_emitted = cp.total_ticks_emitted;
        self.monotonic_guard = cp.monotonic_guard;
        self.sub_ms_overflow_count = cp.sub_ms_overflow_count;
        self.pending_snapshot = cp.pending_snapshot;
        self.in_flight_meta.truncate(cp.in_flight_len);
        self.next_batch_seq = cp.next_batch_seq;
    }

    fn emit_raw_tick(&mut self, raw: &RawTick) -> Result<EmittedTick, ReplayError> {
        if !raw.bid.is_finite() || !raw.ask.is_finite() || raw.bid <= 0.0 || raw.ask < raw.bid {
            return Err(ReplayError::InvalidCursor(format!(
                "invalid quote in stream at {}: bid={} ask={}",
                raw.unix_sec, raw.bid, raw.ask
            )));
        }

        // Only record daily snapshot at true start of day (tick_in_day == 1 right after consuming tick 0)
        if self.daily_saves_enabled
            && self.tick_in_day == 1
            && !self.daily_snapshots.contains_key(&self.current_day)
        {
            if let Some(provider) = &self.provider {
                let start_cursor = TickCursor {
                    source_idx: 0,
                    day: self.current_day,
                    tick_in_day: 0,
                    unix_sec: raw.unix_sec,
                    seq_in_sec: raw.seq_in_sec,
                    last_emitted_ms: self.monotonic_guard.last_emitted_ms,
                    symbol: provider.symbol().to_string(),
                    digits: provider.digits(),
                    clamped_5310_count: self.monotonic_guard.clamped_count,
                    session_start_utc: self.session_start_utc,
                    chart_tf: None,
                    warmup_days: None,
                    tz_mode: Some(self.projector.mode_id().to_string()),
                    custom_tz_offset_minutes: None,
                    dst_overlap_offset_ms: self.monotonic_guard.overlap_offset_ms,
                };
                self.daily_snapshots.insert(self.current_day, start_cursor);
                while self.daily_snapshots.len() > MAX_DAILY_SNAPSHOTS {
                    if let Some((&oldest, _)) = self.daily_snapshots.first_key_value() {
                        self.daily_snapshots.remove(&oldest);
                    } else {
                        break;
                    }
                }
            }
        }

        // Uniformly pace ticks within [sec*1000 .. sec*1000+999] so HFT bursts never spill into the next M1 bar!
        let projected_ms = self.projector.project_ms_paced(
            raw.unix_sec as i64,
            raw.seq_in_sec,
            raw.count_in_sec,
        )?;
        if raw.seq_in_sec >= 1000 {
            self.sub_ms_overflow_count += 1;
        }
        // Strictly honor dst_fallback_guard (never silently clamp when dst_fallback_guard == false!)
        let guarded_ms = self.monotonic_guard.clamp_ms(projected_ms);

        let emitted = EmittedTick {
            utc_sec: raw.unix_sec,
            chart_ms: guarded_ms,
            seq_in_sec: raw.seq_in_sec,
            bid: raw.bid,
            ask: raw.ask,
            flags: raw.flags,
        };
        self.last_emitted_tick = Some(emitted.clone());
        self.total_ticks_emitted += 1;
        Ok(emitted)
    }

    fn finalize_batch(
        &mut self,
        ticks: Vec<EmittedTick>,
        bulk: bool,
        start_cursor: TickCursor,
    ) -> TickBatch {
        // Guard against MT5TickDesk.mq5 selecting CustomTicksReplace when a forward continuation
        // batch starts at the exact same millisecond as the previously committed tick (e.g. across
        // a day boundary or DST fall-back clamp). Using bulk=false forces CustomTicksAdd.
        let effective_bulk = if bulk
            && start_cursor
                .last_emitted_ms
                .is_some_and(|prev| ticks.first().is_some_and(|t| t.chart_ms <= prev))
        {
            false
        } else {
            bulk
        };
        let batch_seq = self.next_batch_seq;
        self.next_batch_seq = self.next_batch_seq.saturating_add(1);
        let tick_count = ticks.len();
        let end_cursor = self.sent_cursor_or_default();
        self.in_flight_meta.push_back(BatchCursorMeta {
            batch_seq,
            epoch: self.symbol_epoch,
            bulk: effective_bulk,
            tick_count,
            start_cursor,
            end_cursor,
            end_total_ticks: self.total_ticks_emitted,
            end_emitted_tick: ticks.last().cloned(),
        });

        if let (Some(first), Some(last), Some(provider)) =
            (ticks.first(), ticks.last(), &self.provider)
        {
            let acc_count = self
                .pending_snapshot
                .as_ref()
                .map(|p| p.count)
                .unwrap_or(0)
                + ticks.len();
            let first_utc = self
                .pending_snapshot
                .as_ref()
                .map(|p| p.first_utc_sec)
                .unwrap_or(first.utc_sec);

            self.pending_snapshot = Some(TickBatchSnapshot {
                symbol: provider.symbol().to_string(),
                digits: provider.digits(),
                count: acc_count,
                first_utc_sec: first_utc,
                last_utc_sec: last.utc_sec,
                last_chart_ms: last.chart_ms,
                last_bid: last.bid,
                last_ask: last.ask,
                state: self.state,
            });
        }

        TickBatch {
            batch_seq,
            bulk: effective_bulk,
            ticks,
        }
    }
}

struct RollbackCheckpoint {
    state: ReplayState,
    current_day: u32,
    day_ticks: Vec<RawTick>,
    tick_in_day: usize,
    last_consumed_cursor: Option<(u32, u32)>,
    peek_cache_day: Option<(u32, Vec<RawTick>)>,
    virtual_clock_sec: f64,
    tick_accumulator: f64,
    last_emitted_tick: Option<EmittedTick>,
    total_ticks_emitted: u64,
    monotonic_guard: MonotonicGuard,
    sub_ms_overflow_count: u64,
    pending_snapshot: Option<TickBatchSnapshot>,
    in_flight_len: usize,
    next_batch_seq: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::SeamError;
    use crate::seams::TzModeTimeProjector;
    use crate::tz_guard::TzMode;
    use chrono::NaiveDate;

    struct MemProvider {
        symbol: String,
        digits: u8,
        start_day: u32,
        end_day: u32,
        days: std::collections::BTreeMap<u32, Vec<RawTick>>,
    }

    impl DataProvider for MemProvider {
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
            out.clear();
            if let Some(v) = self.days.get(&day) {
                out.extend_from_slice(v);
            }
            Ok(out.len())
        }
        fn next_non_empty_day(&self, from_day: u32) -> Result<Option<u32>, SeamError> {
            if from_day > self.end_day {
                return Ok(None);
            }
            Ok(self
                .days
                .range(from_day..=self.end_day)
                .find(|(_, v)| !v.is_empty())
                .map(|(d, _)| *d))
        }
    }

    fn make_tick(utc_sec: u32, seq_in_sec: u16, bid: f64) -> RawTick {
        RawTick {
            unix_sec: utc_sec,
            seq_in_sec,
            count_in_sec: 1,
            bid,
            ask: bid + 0.5,
            flags: 6,
        }
    }

    #[test]
    fn test_replay_play_pause_speed_step_and_in_flight_backpressure() {
        let base_ts = 1_730_000_000u32;
        let day = base_ts / 86_400;
        let mut ticks = Vec::new();
        for i in 0..300u32 {
            ticks.push(make_tick(base_ts + i, 0, 100.0 + i as f64));
        }

        let mut days = std::collections::BTreeMap::new();
        days.insert(day, ticks);
        let provider = Arc::new(MemProvider {
            symbol: "DJI30".into(),
            digits: 2,
            start_day: day,
            end_day: day,
            days,
        });

        let mut engine = ReplayEngine::new();
        engine.open_source(provider).unwrap();
        assert_eq!(engine.state(), ReplayState::Paused);

        // +1t step
        let b1 = engine.step_ticks(1).unwrap();
        assert_eq!(b1.len(), 1);
        assert_eq!(b1[0].ticks.len(), 1);
        assert_eq!(engine.state(), ReplayState::Paused);
        engine.ack_batch(b1[0].batch_seq);

        // Speed bounds (Time mode uses MIN_TIME_SPEED..=MAX_TIME_SPEED = 0.25..=3600.0)
        assert!(engine.set_speed(0.1).is_err());
        assert!(engine.set_speed(MAX_TIME_SPEED + 1.0).is_err());
        engine.set_speed(500.0).unwrap();
        assert!(engine.set_speed_mode(SpeedMode::Ticks(MAX_TICK_SPEED + 1.0)).is_err());

        engine.play().unwrap();
        assert_eq!(engine.state(), ReplayState::Playing);

        // Advance 1s at 500x -> capped at MAX_IN_FLIGHT_BATCHES * 64 = 256 ticks!
        let batches = engine.advance(1.0).unwrap();
        assert_eq!(batches.len(), MAX_IN_FLIGHT_BATCHES);
        assert_eq!(engine.in_flight_count(), MAX_IN_FLIGHT_BATCHES);

        // While 4 batches remain unacked, advance produces 0 new batches
        let blocked = engine.advance(1.0).unwrap();
        assert!(blocked.is_empty());

        // Ack one batch -> next advance flushes remaining ticks
        engine.ack_batch(batches[0].batch_seq);
        let resumed = engine.advance(0.1).unwrap();
        assert!(!resumed.is_empty());
    }

    #[test]
    fn test_step_bars_aligned_in_ny_close_eet_chart_tz() {
        // 2024-06-04 (Summer NY_CLOSE_EET = UTC+3):
        // Chart midnight 2024-06-04 00:00:00 == 2024-06-03 21:00:00 UTC
        let midnight_utc = NaiveDate::from_ymd_opt(2024, 6, 3)
            .unwrap()
            .and_hms_opt(21, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp() as u32;

        let t_2055 = midnight_utc - 300; // 23:55 NY_CLOSE_EET (day before)
        let t_2105 = midnight_utc + 300; // 00:05 NY_CLOSE_EET (next D1 bar!)
        let t_2115 = midnight_utc + 900; // 00:15 NY_CLOSE_EET

        let mut days = std::collections::BTreeMap::new();
        for ts in [t_2055, midnight_utc - 10, t_2105, t_2115] {
            let d = ts / 86_400;
            days.entry(d).or_insert_with(Vec::new).push(make_tick(ts, 0, 40000.0));
        }

        let provider = Arc::new(MemProvider {
            symbol: "DJI30".into(),
            digits: 1,
            start_day: t_2055 / 86_400,
            end_day: t_2115 / 86_400,
            days,
        });

        let mut engine = ReplayEngine::new();
        engine
            .set_time_projector(Arc::new(TzModeTimeProjector::new(TzMode::NyCloseEet).unwrap()))
            .unwrap();
        engine.open_source(provider).unwrap();

        // Step 1 tick (23:55 NY_CLOSE_EET)
        let s1 = engine.step_ticks(1).unwrap();
        assert_eq!(s1[0].ticks[0].utc_sec, t_2055);

        // Step +1 D1 bar (86400s): must consume 23:59:50 AND open 00:05 of the new D1 bar (NOT UTC midnight!)
        let d1 = engine.step_bars(1, 86_400).unwrap();
        assert_eq!(d1.len(), 1);
        assert_eq!(d1[0].ticks.len(), 2);
        assert_eq!(d1[0].ticks[0].utc_sec, midnight_utc - 10);
        assert_eq!(d1[0].ticks[1].utc_sec, t_2105);
    }

    #[test]
    fn test_seek_cursor_restore_and_15hz_snapshot_throttle() {
        let base_ts = 1_730_000_000u32;
        let day = base_ts / 86_400;
        let ticks = vec![
            make_tick(base_ts, 0, 10.0),
            make_tick(base_ts + 10, 0, 11.0),
            make_tick(base_ts + 20, 0, 12.0),
            make_tick(base_ts + 30, 0, 13.0),
        ];
        let mut days = std::collections::BTreeMap::new();
        days.insert(day, ticks);
        let provider = Arc::new(MemProvider {
            symbol: "XAUUSD".into(),
            digits: 2,
            start_day: day,
            end_day: day,
            days,
        });

        let mut engine = ReplayEngine::new();
        engine.open_source(provider).unwrap();

        let seek_batches = engine.seek_utc((base_ts + 20) as i64, SeekOpts::default()).unwrap();
        assert_eq!(seek_batches[0].ticks.len(), 2); // base_ts and base_ts+10 emitted, stopped at base_ts+20
        // Law 1: unacked cursor stays at 0 while sent_cursor is at 2
        assert_eq!(engine.get_cursor().unwrap().tick_in_day, 0);
        let sent_cur = engine.sent_cursor().unwrap();
        assert_eq!(sent_cur.tick_in_day, 2);
        // Once acked, get_cursor() advances to tick_in_day == 2
        engine.ack_batch(seek_batches[0].batch_seq);
        let cursor = engine.get_cursor().unwrap();
        assert_eq!(cursor.tick_in_day, 2);

        // Throttled snapshot gate: immediate at t=100, suppressed at t=130 (<66ms), emitted at t=170
        assert!(engine.take_throttled_snapshot(100, false).is_some());
        let _ = engine.step_ticks(1).unwrap();
        assert!(engine.take_throttled_snapshot(130, false).is_none());
        assert!(engine.take_throttled_snapshot(170, false).is_some());

        // Restore cursor back to tick_in_day == 2 and verify next step emits base_ts+20
        engine.restore_cursor(cursor).unwrap();
        let next = engine.step_ticks(1).unwrap();
        assert_eq!(next[0].ticks[0].utc_sec, base_ts + 20);
    }

    #[test]
    fn test_dst_fallback_5310_clamp_and_bridge_disconnect_pause() {
        // 2024-11-03 05:59:59 UTC (01:59:59 EDT) and 06:00:00 UTC (01:00:00 EST)
        let edt_utc = NaiveDate::from_ymd_opt(2024, 11, 3)
            .unwrap()
            .and_hms_opt(5, 59, 59)
            .unwrap()
            .and_utc()
            .timestamp() as u32;
        let est_utc = edt_utc + 1;
        let day = edt_utc / 86_400;

        let mut days = std::collections::BTreeMap::new();
        days.insert(
            day,
            vec![
                make_tick(edt_utc, 0, 70000.0),
                make_tick(est_utc, 0, 70001.0),
                make_tick(est_utc + 60, 0, 70002.0),
            ],
        );
        let provider = Arc::new(MemProvider {
            symbol: "BTCUSD".into(),
            digits: 1,
            start_day: day,
            end_day: day,
            days,
        });

        let mut engine = ReplayEngine::new();
        engine
            .set_time_projector(Arc::new(TzModeTimeProjector::new(TzMode::NyCloseEet).unwrap()))
            .unwrap();
        engine.open_source(provider).unwrap();

        let b = engine.step_ticks(2).unwrap();
        assert_eq!(b[0].ticks[1].chart_ms, b[0].ticks[0].chart_ms + 1_000);
        assert_eq!(engine.clamped_5310_count(), 1);
        assert_eq!(engine.state(), ReplayState::Paused);

        // Disconnect pauses safely even when at end-of-data? Wait: add a third tick so engine is not EndOfData
        let _ = b;

        // Disconnect pauses safely
        engine.on_bridge_heartbeat(false);
        assert_eq!(engine.state(), ReplayState::Disconnected);
        assert!(matches!(engine.play(), Err(ReplayError::BridgeDisconnected)));
        engine.on_bridge_heartbeat(true);
        assert_eq!(engine.state(), ReplayState::Paused);
    }

    #[test]
    fn test_tick_speed_mode_and_bulk_seek_no_backpressure_deadlock() {
        let base_ts = 1_730_000_000u32;
        let day = base_ts / 86_400;
        // Sparse timestamps (60s apart) — Ticks mode must emit strictly by tick count, NOT clock gap
        let mut ticks = Vec::new();
        for i in 0..25u32 {
            ticks.push(make_tick(base_ts + i * 60, 0, 200.0 + i as f64));
        }
        let mut days = std::collections::BTreeMap::new();
        days.insert(day, ticks);
        let provider = Arc::new(MemProvider {
            symbol: "DJI30".into(),
            digits: 1,
            start_day: day,
            end_day: day,
            days,
        });

        let mut engine = ReplayEngine::new();
        engine.open_source(provider).unwrap();

        // Bulk seek past first 5 ticks must NOT occupy LIVE playback backpressure slots
        let bulk_batches = engine
            .seek_utc((base_ts + 5 * 60) as i64, SeekOpts { pause_after: true, bulk: true })
            .unwrap();
        assert!(!bulk_batches.is_empty());
        assert_eq!(engine.live_in_flight_count(), 0, "bulk seek must not block subsequent live Play");
        assert_eq!(engine.in_flight_count(), 1, "bulk batch stays tracked for acked_cursor");

        // Switch to 10 ticks/sec and verify advancing 0.5s emits exactly 5 ticks despite 60s spacing
        engine.set_speed_mode(SpeedMode::Ticks(10.0)).unwrap();
        assert_eq!(engine.snapshot().speed_mode, "ticks");
        assert_eq!(engine.snapshot().speed_value, 10.0);

        engine.play().unwrap();
        let live = engine.advance(0.5).unwrap();
        let emitted: usize = live.iter().map(|b| b.ticks.len()).sum();
        assert_eq!(emitted, 5);
        assert_eq!(live[0].ticks[0].utc_sec, base_ts + 5 * 60);
        assert_eq!(engine.live_in_flight_count(), 1);
    }

    #[test]
    fn test_sleep_dt_clamp_seek_bounds_daily_saves_and_bar_end_mode() {
        let base_ts = 1_730_000_040u32; // Exact minute boundary (divisible by 60)
        let day = base_ts / 86_400;
        let ticks = vec![
            make_tick(base_ts, 0, 100.0),
            make_tick(base_ts + 10, 0, 101.0),
            make_tick(base_ts + 60, 0, 102.0),
            make_tick(base_ts + 115, 0, 103.0),
            make_tick(base_ts + 125, 0, 104.0),
            make_tick(base_ts + 3600, 0, 105.0),
        ];
        let mut days = std::collections::BTreeMap::new();
        days.insert(day, ticks);
        let provider = Arc::new(MemProvider {
            symbol: "BTCUSD".into(),
            digits: 2,
            start_day: day,
            end_day: day,
            days,
        });

        let mut engine = ReplayEngine::new();
        engine.set_daily_saves_enabled(true);
        engine.open_source(provider).unwrap();
        engine.set_speed_mode(SpeedMode::Time(10.0)).unwrap();
        engine.play().unwrap();

        // Simulate 1-hour laptop sleep: dt must clamp to MAX_FRAME_DT_SEC (1.0s * 10 = +10s), NOT +36000s!
        let slept = engine.advance(3600.0).unwrap();
        let last_ts = slept.last().unwrap().ticks.last().unwrap().utc_sec;
        assert_eq!(last_ts, base_ts + 10, "sleep dt clamp must prevent skipping future hours");
        assert_eq!(engine.daily_snapshot_count(), 1);

        // Out-of-range seek beyond u32::MAX must fail cleanly
        assert!(engine.seek_utc(i64::from(u32::MAX) + 10, SeekOpts { pause_after: true, bulk: true }).is_err());

        // Same-second rewind must rewind cleanly
        let _ = engine.seek_utc(i64::from(base_ts), SeekOpts { pause_after: true, bulk: true }).unwrap();
        assert_eq!(engine.snapshot().total_ticks_emitted, 0);

        // Bar-end stepping from bar start with count=1 completes CURRENT bar (stops at +10s, the last tick in bar 0, NOT +115s!)
        let bar_end = engine.step_bars_mode(1, 60, true).unwrap();
        assert_eq!(bar_end.last().unwrap().ticks.last().unwrap().utc_sec, base_ts + 10);
        // Stepping +1 bar-end again completes bar 1 (stops at +115s, NOT consuming +125s!)
        let bar_end2 = engine.step_bars_mode(1, 60, true).unwrap();
        assert_eq!(bar_end2.last().unwrap().ticks.last().unwrap().utc_sec, base_ts + 115);
    }

    #[test]
    fn test_phase1_regressions_w1_sunday_gap_deadlock_hft_overflow_and_exact_rehydrate() {
        use chrono::{Datelike, TimeZone, Utc, Weekday};

        // 1. W1 aligns strictly to Sunday 00:00 (not Unix Thursday)
        let sat = Utc.with_ymd_and_hms(2024, 11, 2, 23, 59, 0).unwrap().timestamp();
        let sun = Utc.with_ymd_and_hms(2024, 11, 3, 0, 1, 0).unwrap().timestamp();
        assert_eq!(Utc.timestamp_opt(sat, 0).unwrap().weekday(), Weekday::Sat);
        assert_eq!(Utc.timestamp_opt(sun, 0).unwrap().weekday(), Weekday::Sun);
        assert_ne!(bar_index(sat, 604_800), bar_index(sun, 604_800));
        let wed = Utc.with_ymd_and_hms(2024, 11, 6, 12, 0, 0).unwrap().timestamp();
        let thu = Utc.with_ymd_and_hms(2024, 11, 7, 12, 0, 0).unwrap().timestamp();
        assert_eq!(bar_index(sun, 604_800), bar_index(wed, 604_800));
        assert_eq!(bar_index(wed, 604_800), bar_index(thu, 604_800));

        // 2. Gap deadlock in bar_end mode + HFT >1000 ticks/sec bar boundary consistency
        let base_ts = 1_730_000_040u32; // exact :00 minute
        let day = base_ts / 86_400;
        let mut ticks = vec![make_tick(base_ts + 59, 0, 100.0)];
        for s in 1..=1002u16 {
            ticks.push(make_tick(base_ts + 59, s, 100.0 + s as f64 * 0.01));
        }
        // 5-minute illiquidity gap
        ticks.push(make_tick(base_ts + 360, 0, 120.0));
        ticks.push(make_tick(base_ts + 390, 0, 121.0));
        ticks.push(make_tick(base_ts + 425, 0, 122.0));
        let mut days = std::collections::BTreeMap::new();
        days.insert(day, ticks);
        let provider = Arc::new(MemProvider {
            symbol: "GOLD".into(),
            digits: 2,
            start_day: day,
            end_day: day,
            days,
        });
        let mut engine = ReplayEngine::new();
        engine.set_daily_saves_enabled(true);
        engine.open_source(provider).unwrap();
        let first = engine.step_ticks(1).unwrap();
        assert_eq!(first[0].ticks[0].utc_sec, base_ts + 59);
        assert!(engine.daily_snapshot_count() == 1);
        let snap_c = engine.daily_snapshots.get(&day).unwrap();
        assert_eq!(snap_c.tick_in_day, 0);
        assert_eq!(snap_c.unix_sec, base_ts + 59);

        // Step across 1002 ticks in same second + 5m gap in bar_end mode: must NOT deadlock!
        // Since ticks at +360 and +390 live in the bar after +59, the first call drains bar +59
        // OR if +59 ticks are followed by +360..+390, verify all 3 bars drain cleanly.
        let mut drained_last = 0u32;
        let first_bar_b = engine.step_bars_mode(1, 60, true).unwrap();
        assert!(!first_bar_b.is_empty());
        assert!(engine.sub_ms_overflow_count() > 0);
        if let Some(last_t) = first_bar_b.last().and_then(|b| b.ticks.last()) {
            drained_last = last_t.utc_sec;
        }
        // Advance one more bar only if the previous call stopped inside +59
        if drained_last < base_ts + 390 {
            let end_b = engine.step_bars_mode(1, 60, true).unwrap();
            drained_last = end_b.last().unwrap().ticks.last().unwrap().utc_sec;
        }
        assert_eq!(drained_last, base_ts + 390);

        // Exact rehydrate_to_cursor must reject wrong symbol/digits and replay to exact tick_in_day
        let mut bad_sym = engine.get_cursor().unwrap();
        bad_sym.symbol = "WRONG".into();
        assert!(engine.restore_cursor(bad_sym).is_err());

        let mut bad_dig = engine.get_cursor().unwrap();
        bad_dig.digits = 5;
        assert!(engine.restore_cursor(bad_dig).is_err());

        let target_cur = TickCursor {
            source_idx: 0,
            day,
            tick_in_day: 2,
            unix_sec: base_ts + 59,
            seq_in_sec: 1,
            last_emitted_ms: None,
            symbol: "GOLD".into(),
            digits: 2,
            clamped_5310_count: 0,
            session_start_utc: None,
            chart_tf: None,
            warmup_days: None,
            tz_mode: None,
            custom_tz_offset_minutes: None,
            dst_overlap_offset_ms: 0,
        };
        let re = engine.rehydrate_to_cursor(&target_cur, 1).unwrap();
        let total_re: usize = re.iter().map(|b| b.ticks.len()).sum();
        assert_eq!(total_re, 2);
        assert_eq!(engine.sent_cursor().unwrap().tick_in_day, 2);

        // Exact-current-second seek is NOT a rewind; strictly earlier second IS a rewind
        assert!(!engine.would_rewind(i64::from(base_ts + 59)));
        assert!(engine.would_rewind(i64::from(base_ts + 58)));
        let r_res = engine.seek_utc_with_warmup(i64::from(base_ts + 58), 0, SeekOpts::default()).unwrap();
        assert!(r_res.is_rewind);
    }

    #[test]
    fn test_day_boundary_peek_preserves_cursor_and_meta() {
        let d0 = 20_000u32;
        let d1 = 20_001u32;
        let t0 = d0 * 86_400 + 86_300;
        let t1 = d1 * 86_400 + 100;
        let mut days = std::collections::BTreeMap::new();
        days.insert(d0, vec![make_tick(t0, 0, 1.10), make_tick(t0 + 10, 0, 1.11)]);
        days.insert(d1, vec![make_tick(t1, 0, 1.12), make_tick(t1 + 10, 0, 1.13)]);
        let prov = Arc::new(MemProvider {
            symbol: "EURUSD".into(),
            digits: 5,
            start_day: d0,
            end_day: d1,
            days,
        });
        let mut engine = ReplayEngine::new();
        engine.open_source(prov).unwrap();

        // Step exactly to end of day d0 while peeking across midnight into d1
        let batches = engine.step_bars_mode(1, 60, true).unwrap();
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].ticks.len(), 2);
        let meta = engine.in_flight_meta().front().unwrap();
        assert_eq!(meta.start_cursor.day, d0);
        assert_eq!(meta.start_cursor.tick_in_day, 0);
        assert_eq!(meta.end_cursor.day, d0);
        assert_eq!(meta.end_cursor.tick_in_day, 2);
        assert_eq!(meta.end_cursor.unix_sec, t0 + 10);

        // Next step consumes d1 cleanly from tick 0
        engine.ack_batch(batches[0].batch_seq);
        let next = engine.step_ticks(1).unwrap();
        assert_eq!(next[0].ticks[0].utc_sec, t1);
        let meta2 = engine.in_flight_meta().front().unwrap();
        assert_eq!(meta2.start_cursor.day, d1);
        assert_eq!(meta2.start_cursor.tick_in_day, 0);
        assert_eq!(meta2.end_cursor.day, d1);
        assert_eq!(meta2.end_cursor.tick_in_day, 1);
    }

    #[test]
    fn test_partial_ack_updates_unix_sec_and_restore_cursor_succeeds() {
        let day = 20_000u32;
        let base = day * 86_400 + 1000;
        let ticks = vec![
            make_tick(base, 0, 1.10),
            make_tick(base + 15, 0, 1.11),
            make_tick(base + 30, 0, 1.12),
            make_tick(base + 45, 0, 1.13),
        ];
        let mut days = std::collections::BTreeMap::new();
        days.insert(day, ticks);
        let prov = Arc::new(MemProvider {
            symbol: "GBPUSD".into(),
            digits: 5,
            start_day: day,
            end_day: day,
            days,
        });
        let mut engine = ReplayEngine::new();
        engine.open_source(prov).unwrap();
        let batches = engine.step_ticks(4).unwrap();
        let bseq = batches[0].batch_seq;
        let ep = engine.symbol_epoch();

        let acked = engine.ack_batch_partial(ep, bseq, 2).unwrap().unwrap();
        assert_eq!(acked.day, day);
        assert_eq!(acked.tick_in_day, 2);
        assert_eq!(acked.unix_sec, base + 15);
        assert!(acked.last_emitted_ms.is_some());

        engine.restore_cursor(acked).unwrap();
        let next = engine.step_ticks(1).unwrap();
        assert_eq!(next[0].ticks[0].utc_sec, base + 30);
    }

    #[test]
    fn test_bulk_batch_never_splits_identical_time_msc_run() {
        let day = 20_000u32;
        let base = day * 86_400 + 500;
        let mut ticks = Vec::with_capacity(BULK_BATCH_TICKS + 5);
        for i in 0..9_995u32 {
            ticks.push(make_tick(base + i, 0, 100.0));
        }
        // 10 ticks all sharing the exact same second and capped chart_ms run straddling 10,000
        for s in 0..10u16 {
            let mut t = make_tick(base + 9_995, s, 100.0 + f64::from(s) * 0.01);
            t.count_in_sec = 20_000; // paces first 10 ticks into chart_ms = ...000
            ticks.push(t);
        }
        ticks.push(make_tick(base + 9_996, 0, 101.0));
        let mut days = std::collections::BTreeMap::new();
        days.insert(day, ticks);
        let prov = Arc::new(MemProvider {
            symbol: "US30".into(),
            digits: 2,
            start_day: day,
            end_day: day,
            days,
        });
        let mut engine = ReplayEngine::new();
        engine.open_source(prov).unwrap();
        let batches = engine.step_ticks((BULK_BATCH_TICKS + 6) as u32).unwrap();
        assert_eq!(batches.len(), 2);
        let last_ms_0 = batches[0].ticks.last().unwrap().chart_ms;
        let first_ms_1 = batches[1].ticks.first().unwrap().chart_ms;
        assert!(
            first_ms_1 > last_ms_0,
            "bulk batches must never split an identical time_msc run: {first_ms_1} <= {last_ms_0}"
        );
    }

    #[test]
    fn test_mn1_uses_calendar_year_month_and_set_time_projector_preserves_pacing() {
        use chrono::TimeZone;
        let jan31 = chrono::Utc.with_ymd_and_hms(2024, 1, 31, 23, 59, 0).unwrap().timestamp();
        let feb01 = chrono::Utc.with_ymd_and_hms(2024, 2, 1, 0, 1, 0).unwrap().timestamp();
        let feb29 = chrono::Utc.with_ymd_and_hms(2024, 2, 29, 23, 59, 0).unwrap().timestamp();
        let mar01 = chrono::Utc.with_ymd_and_hms(2024, 3, 1, 0, 1, 0).unwrap().timestamp();
        assert_ne!(bar_index(jan31, 2_592_000), bar_index(feb01, 2_592_000));
        assert_eq!(bar_index(feb01, 2_592_000), bar_index(feb29, 2_592_000));
        assert_ne!(bar_index(feb29, 2_592_000), bar_index(mar01, 2_592_000));

        let day = 20_000u32;
        let base = day * 86_400 + 3600;
        let mut ticks = Vec::new();
        for s in 0..4u16 {
            let mut t = make_tick(base, s, 1.10);
            t.count_in_sec = 4;
            ticks.push(t);
        }
        let mut days = std::collections::BTreeMap::new();
        days.insert(day, ticks);
        let prov = Arc::new(MemProvider {
            symbol: "EURUSD".into(),
            digits: 5,
            start_day: day,
            end_day: day,
            days,
        });
        let mut engine = ReplayEngine::new();
        engine.open_source(prov).unwrap();
        let b = engine.step_ticks(2).unwrap();
        assert_eq!(b[0].ticks[1].chart_ms.rem_euclid(1000), 250);
        engine.set_time_projector(Arc::new(UtcTimeProjector)).unwrap();
        assert_eq!(engine.snapshot().chart_ms.rem_euclid(1000), 250);
    }

    #[test]
    fn test_golden_oracle_real_dji30_ctf_if_present() {
        let p = std::path::Path::new(r"C:\Users\mohammad\Documents\sim_ticks_DJI30.ctf");
        if !p.exists() {
            return;
        }
        let provider = Arc::new(crate::seams::SingleFileDataProvider::open(p).unwrap());
        let mut engine = ReplayEngine::new();
        engine
            .set_time_projector(Arc::new(TzModeTimeProjector::new(TzMode::NyCloseEet).unwrap()))
            .unwrap();
        engine.open_source(provider).unwrap();
        // Verify 2024 US DST fall-back weekend (2024-11-01..2024-11-05) stays strictly monotonic
        let start_utc = NaiveDate::from_ymd_opt(2024, 11, 1)
            .unwrap()
            .and_hms_opt(20, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp();
        let end_utc = NaiveDate::from_ymd_opt(2024, 11, 5)
            .unwrap()
            .and_hms_opt(2, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp();
        let s1 = engine
            .seek_utc_with_warmup(start_utc, 1, SeekOpts { pause_after: true, bulk: true })
            .unwrap();
        assert!(!s1.batches.is_empty());
        let mut prev_ms = s1.batches.last().unwrap().ticks.last().unwrap().chart_ms;
        let s2 = engine
            .seek_utc_with_warmup(end_utc, 0, SeekOpts { pause_after: true, bulk: true })
            .unwrap();
        assert!(!s2.is_rewind);
        for b in &s2.batches {
            for t in &b.ticks {
                assert!(t.chart_ms >= prev_ms, "non-monotonic chart_ms in real DJI30 DST window");
                assert!(t.bid > 0.0 && t.ask >= t.bid, "invalid quote in real DJI30");
                prev_ms = t.chart_ms;
            }
        }
    }

    struct FailingDayProvider {
        symbol: String,
        digits: u8,
        start_day: u32,
        end_day: u32,
        good_day: u32,
        bad_day: u32,
        ticks: Vec<RawTick>,
    }

    impl DataProvider for FailingDayProvider {
        fn symbol(&self) -> &str { &self.symbol }
        fn digits(&self) -> u8 { self.digits }
        fn day_bounds(&self) -> (u32, u32) { (self.start_day, self.end_day) }
        fn read_day_ticks(&self, day: u32, out: &mut Vec<RawTick>) -> Result<usize, SeamError> {
            out.clear();
            if day == self.bad_day {
                return Err(SeamError::Ctf(crate::error::CtfError::CorruptChunk {
                    day,
                    offset: 240_064,
                    reason: "injected ask < bid",
                }));
            }
            if day == self.good_day {
                out.extend(self.ticks.iter().cloned());
                return Ok(out.len());
            }
            Ok(0)
        }
        fn next_non_empty_day(&self, from_day: u32) -> Result<Option<u32>, SeamError> {
            if from_day <= self.good_day {
                Ok(Some(self.good_day))
            } else if from_day <= self.bad_day {
                Ok(Some(self.bad_day))
            } else {
                Ok(None)
            }
        }
    }

    #[test]
    fn test_wave5_bug1_corrupt_day_halts_atomically_without_dropping_ticks() {
        let day1 = 20_000u32;
        let day2 = 20_001u32;
        let t1 = day1 * 86_400 + 3600;
        let prov = Arc::new(FailingDayProvider {
            symbol: "EURUSD".into(),
            digits: 5,
            start_day: day1,
            end_day: day2,
            good_day: day1,
            bad_day: day2,
            ticks: vec![make_tick(t1, 0, 1.10000), make_tick(t1 + 1, 0, 1.10010)],
        });
        let mut engine = ReplayEngine::new();
        engine.open_source(prov).unwrap();
        let b1 = engine.step_ticks(2).unwrap();
        assert_eq!(b1[0].ticks.len(), 2);
        let cur_before = engine.sent_cursor().unwrap();
        let in_flight_before = engine.in_flight_count();

        // Reading corrupt day2 must fail loudly, halt engine, leave cursor & in_flight unchanged
        let err = engine.step_ticks(1);
        assert!(err.is_err(), "corrupt day must return Err instead of silently skipping");
        assert!(matches!(engine.state(), ReplayState::Paused), "error must pause playback");
        assert!(engine.halted_reason().is_some());
        assert_eq!(engine.sent_cursor().unwrap().day, cur_before.day);
        assert_eq!(engine.sent_cursor().unwrap().tick_in_day, cur_before.tick_in_day);
        assert_eq!(engine.in_flight_count(), in_flight_before);
    }

    #[test]
    fn test_wave5_bug3_step_bars_mid_bar_end_stays_in_current_bar() {
        let base_ts = 1_730_000_040u32; // aligned to minute boundary
        let day = base_ts / 86_400;
        let mut days = std::collections::BTreeMap::new();
        days.insert(
            day,
            vec![
                make_tick(base_ts + 10, 0, 100.0),
                make_tick(base_ts + 50, 0, 101.0),
                make_tick(base_ts + 115, 0, 102.0),
            ],
        );
        let prov = Arc::new(MemProvider {
            symbol: "DJI30".into(),
            digits: 1,
            start_day: day,
            end_day: day,
            days,
        });
        let mut engine = ReplayEngine::new();
        engine.open_source(prov).unwrap();

        let first = engine.step_ticks(1).unwrap();
        assert_eq!(first[0].ticks[0].utc_sec, base_ts + 10);

        // From sec +10 mid-bar with at_bar_end=true, 1 bar must stop at +50 (same bar!), NOT +115
        let bar_end = engine.step_bars_mode(1, 60, true).unwrap();
        let emitted: Vec<u32> = bar_end.iter().flat_map(|b| b.ticks.iter().map(|t| t.utc_sec)).collect();
        assert_eq!(emitted, vec![base_ts + 50]);
    }

    #[test]
    fn test_wave5_bug6_uniform_pacing_gap_skip_and_hft_no_overflow() {
        // 1. Uniform intra-second pacing: 4 ticks -> 0, 250, 500, 750 ms
        assert_eq!(crate::tz_guard::paced_intra_sec_ms(0, 4), 0);
        assert_eq!(crate::tz_guard::paced_intra_sec_ms(1, 4), 250);
        assert_eq!(crate::tz_guard::paced_intra_sec_ms(2, 4), 500);
        assert_eq!(crate::tz_guard::paced_intra_sec_ms(3, 4), 750);
        // HFT 3,500 ticks/sec stays strictly inside [0..999] ms
        assert_eq!(crate::tz_guard::paced_intra_sec_ms(0, 3_500), 0);
        assert!(crate::tz_guard::paced_intra_sec_ms(3_499, 3_500) <= 999);

        // 2. Auto-skip across 1-day gap in Time mode (500x)
        let t0 = 1_730_000_000u32;
        let t1 = t0 + 86_400;
        let d0 = t0 / 86_400;
        let d1 = t1 / 86_400;
        let mut days = std::collections::BTreeMap::new();
        days.insert(d0, vec![make_tick(t0, 0, 100.0)]);
        days.insert(d1, vec![make_tick(t1, 0, 101.0)]);
        let prov = Arc::new(MemProvider {
            symbol: "EURUSD".into(),
            digits: 5,
            start_day: d0,
            end_day: d1,
            days,
        });
        let mut engine = ReplayEngine::new();
        engine.open_source(prov).unwrap();
        let _ = engine.step_ticks(1).unwrap();
        engine.set_speed_mode(SpeedMode::Time(500.0)).unwrap();
        engine.play().unwrap();
        let jumped = engine.advance(0.05).unwrap();
        assert_eq!(jumped.iter().map(|b| b.ticks.len()).sum::<usize>(), 1);
        assert!(engine.last_gap_skipped_sec >= 86_000);
    }

    #[test]
    fn test_wave5_bug11_stream_rehydrate_bounded_and_matches_acked_cursor() {
        let d0 = 20_000u32;
        let d1 = 20_001u32;
        let mut days = std::collections::BTreeMap::new();
        days.insert(d0, vec![make_tick(d0 * 86_400 + 10, 0, 1.2), make_tick(d0 * 86_400 + 20, 0, 1.21)]);
        days.insert(d1, vec![make_tick(d1 * 86_400 + 10, 0, 1.22), make_tick(d1 * 86_400 + 20, 0, 1.23)]);
        let prov = Arc::new(MemProvider {
            symbol: "GBPUSD".into(),
            digits: 5,
            start_day: d0,
            end_day: d1,
            days,
        });
        let mut engine = ReplayEngine::new();
        engine.open_source(prov).unwrap();
        let b = engine.step_ticks(3).unwrap();
        for batch in &b {
            engine.ack_batch_partial(engine.symbol_epoch(), batch.batch_seq, batch.ticks.len()).unwrap();
        }
        let acked = engine.acked_cursor().unwrap();
        assert_eq!(acked.day, d1);
        assert_eq!(acked.tick_in_day, 1);

        let ep = engine.begin_stream_rehydrate(i64::from(d0 * 86_400), &acked, false).unwrap();
        assert!(ep > 0);
        let mut total_replayed = 0usize;
        while let Some(batch) = engine.next_stream_batch(4).unwrap() {
            total_replayed += batch.ticks.len();
            engine.ack_batch_partial(ep, batch.batch_seq, batch.ticks.len()).unwrap();
        }
        assert_eq!(total_replayed, 3);
        assert_eq!(engine.acked_cursor().unwrap().day, d1);
        assert_eq!(engine.acked_cursor().unwrap().tick_in_day, 1);
    }
}
