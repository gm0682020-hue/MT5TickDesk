use std::collections::VecDeque;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::ctf::RawTick;
use crate::error::ReplayError;
use crate::seams::{DataProvider, TickCursor, TimeProjector, UtcTimeProjector};
use crate::tz_guard::MonotonicGuard;

pub const MIN_SPEED: f64 = 0.25;
pub const MAX_SPEED: f64 = 500.0;
pub const MIN_TIME_SPEED: f64 = 0.25;
pub const MAX_TIME_SPEED: f64 = 3600.0;
pub const MIN_TICK_SPEED: f64 = 0.5;
pub const MAX_TICK_SPEED: f64 = 500.0;
pub const MAX_LIVE_BATCH_TICKS: usize = 64;
pub const BULK_BATCH_TICKS: usize = 10_000;
pub const MAX_IN_FLIGHT_BATCHES: usize = 4;
pub const SNAPSHOT_MIN_INTERVAL_MS: u64 = 66; // <= 15 Hz
pub const MAX_FRAME_DT_SEC: f64 = 1.0; // Prevents laptop sleep from jumping hours/days
pub const MAX_DAILY_SNAPSHOTS: usize = 365;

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
                    return Err(ReplayError::InvalidSpeed(v));
                }
            }
            SpeedMode::Ticks(v) => {
                if !v.is_finite() || !(MIN_TICK_SPEED..=MAX_TICK_SPEED).contains(&v) {
                    return Err(ReplayError::InvalidSpeed(v));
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
pub struct SeekResult {
    pub batches: Vec<TickBatch>,
    pub is_rewind: bool,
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
    pub day: u32,
    pub start_day: u32,
    pub end_day: u32,
    pub in_flight_batches: usize,
}

pub struct ReplayEngine {
    provider: Option<Arc<dyn DataProvider>>,
    projector: Arc<dyn TimeProjector>,
    monotonic_guard: MonotonicGuard,
    state: ReplayState,
    speed: f64,
    speed_mode: SpeedMode,
    tick_accumulator: f64,

    current_day: u32,
    day_ticks: Vec<RawTick>,
    tick_in_day: usize,

    virtual_clock_sec: f64,
    last_emitted_tick: Option<EmittedTick>,
    total_ticks_emitted: u64,

    next_batch_seq: u64,
    in_flight_batches: VecDeque<u64>,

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
            current_day: 0,
            day_ticks: Vec::new(),
            tick_in_day: 0,
            virtual_clock_sec: 0.0,
            last_emitted_tick: None,
            total_ticks_emitted: 0,
            next_batch_seq: 1,
            in_flight_batches: VecDeque::with_capacity(MAX_IN_FLIGHT_BATCHES),
            last_snapshot_emit_ms: 0,
            pending_snapshot: None,
            daily_saves_enabled: false,
            daily_snapshots: std::collections::BTreeMap::new(),
            sub_ms_overflow_count: 0,
        }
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
        self.in_flight_batches.clear();
    }

    pub fn clamped_5310_count(&self) -> u64 {
        self.monotonic_guard.clamped_count
    }

    pub fn in_flight_count(&self) -> usize {
        self.in_flight_batches.len()
    }

    pub fn set_time_projector(&mut self, projector: Arc<dyn TimeProjector>) {
        self.projector = projector;
        if let Some(ref mut last) = self.last_emitted_tick {
            if let Ok(reproj_ms) = self.projector.project_ms(last.utc_sec as i64, last.seq_in_sec) {
                last.chart_ms = reproj_ms;
                self.monotonic_guard.restore(Some(reproj_ms));
            }
        }
    }

    pub fn set_dst_fallback_guard(&mut self, enabled: bool) {
        self.monotonic_guard.dst_fallback_guard = enabled;
    }

    pub fn open_source(&mut self, provider: Arc<dyn DataProvider>) -> Result<(), ReplayError> {
        let (start_day, _end_day) = provider.day_bounds();
        let first_day = provider.next_non_empty_day(start_day)?;

        self.provider = Some(provider);
        self.monotonic_guard.reset();
        self.day_ticks.clear();
        self.tick_in_day = 0;
        self.last_emitted_tick = None;
        self.total_ticks_emitted = 0;
        self.in_flight_batches.clear();
        self.pending_snapshot = None;
        self.daily_snapshots.clear();
        self.sub_ms_overflow_count = 0;

        match first_day {
            Some(day) => {
                self.current_day = day;
                self.load_day_buffer(day)?;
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
        Ok(())
    }

    pub fn close_source(&mut self) {
        self.provider = None;
        self.day_ticks.clear();
        self.tick_in_day = 0;
        self.last_emitted_tick = None;
        self.total_ticks_emitted = 0;
        self.in_flight_batches.clear();
        self.pending_snapshot = None;
        self.daily_snapshots.clear();
        self.sub_ms_overflow_count = 0;
        self.monotonic_guard.reset();
        self.state = ReplayState::Idle;
    }

    pub fn play(&mut self) -> Result<(), ReplayError> {
        self.require_provider()?;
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
        if !speed.is_finite() || !(MIN_SPEED..=MAX_SPEED).contains(&speed) {
            return Err(ReplayError::InvalidSpeed(speed));
        }
        self.speed = speed;
        self.speed_mode = SpeedMode::Time(speed);
        self.tick_accumulator = 0.0;
        Ok(())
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

    pub fn ack_batch(&mut self, batch_seq: u64) {
        if let Some(pos) = self.in_flight_batches.iter().position(|&s| s == batch_seq) {
            self.in_flight_batches.remove(pos);
        }
    }

    /// Advances playback according to `speed_mode`:
    /// - `SpeedMode::Time(sec_per_sec)`: advances virtual clock by `dt_real_sec * sec_per_sec`.
    /// - `SpeedMode::Ticks(ticks_per_sec)`: emits raw ticks at a steady tick rate regardless of gaps.
    pub fn advance(&mut self, dt_real_sec: f64) -> Result<Vec<TickBatch>, ReplayError> {
        self.require_provider()?;
        if self.state != ReplayState::Playing {
            return Ok(Vec::new());
        }
        if self.in_flight_batches.len() >= MAX_IN_FLIGHT_BATCHES {
            // Backpressure: pause accumulation rather than flooding batches/
            return Ok(Vec::new());
        }

        let clamped_dt = if dt_real_sec.is_finite() && dt_real_sec > 0.0 {
            dt_real_sec.min(MAX_FRAME_DT_SEC)
        } else {
            0.0
        };
        let mut batches = Vec::new();
        match self.speed_mode {
            SpeedMode::Time(sec_per_sec) => {
                if clamped_dt > 0.0 {
                    self.virtual_clock_sec += clamped_dt * sec_per_sec;
                }
                let target_sec = self.virtual_clock_sec.floor() as u32;
                let mut hit_backpressure = false;

                while self.in_flight_batches.len() < MAX_IN_FLIGHT_BATCHES {
                    let mut batch_ticks = Vec::with_capacity(MAX_LIVE_BATCH_TICKS);
                    while batch_ticks.len() < MAX_LIVE_BATCH_TICKS {
                        let Some(next_raw) = self.peek_next_raw_tick()? else {
                            self.state = ReplayState::EndOfData;
                            break;
                        };
                        if next_raw.unix_sec > target_sec {
                            break;
                        }
                        let raw = self.consume_next_raw_tick()?.expect("peeked tick exists");
                        batch_ticks.push(self.emit_raw_tick(&raw)?);
                    }
                    if batch_ticks.is_empty() {
                        break;
                    }
                    batches.push(self.finalize_batch(batch_ticks, false));
                    if self.state == ReplayState::EndOfData {
                        break;
                    }
                }
                if self.state == ReplayState::Playing
                    && self.in_flight_batches.len() >= MAX_IN_FLIGHT_BATCHES
                {
                    if let Some(next_raw) = self.peek_next_raw_tick()? {
                        if next_raw.unix_sec <= target_sec {
                            hit_backpressure = true;
                        }
                    }
                }
                if hit_backpressure {
                    if let Some(last) = &self.last_emitted_tick {
                        self.virtual_clock_sec = last.utc_sec as f64;
                    }
                }
            }
            SpeedMode::Ticks(ticks_per_sec) => {
                if clamped_dt > 0.0 {
                    self.tick_accumulator =
                        (self.tick_accumulator + clamped_dt * ticks_per_sec).min(ticks_per_sec.max(1.0) * 2.0);
                }
                let mut remaining = self.tick_accumulator.floor() as usize;
                while remaining > 0 && self.in_flight_batches.len() < MAX_IN_FLIGHT_BATCHES {
                    let take = remaining.min(MAX_LIVE_BATCH_TICKS);
                    let mut batch_ticks = Vec::with_capacity(take);
                    for _ in 0..take {
                        let Some(raw) = self.consume_next_raw_tick()? else {
                            self.state = ReplayState::EndOfData;
                            break;
                        };
                        self.virtual_clock_sec = raw.unix_sec as f64;
                        batch_ticks.push(self.emit_raw_tick(&raw)?);
                        self.tick_accumulator = (self.tick_accumulator - 1.0).max(0.0);
                        remaining -= 1;
                    }
                    if batch_ticks.is_empty() {
                        break;
                    }
                    batches.push(self.finalize_batch(batch_ticks, false));
                    if self.state == ReplayState::EndOfData {
                        break;
                    }
                }
            }
        }
        Ok(batches)
    }

    /// Steps `+N` raw ticks (`+1t`), emitting exact lossless ticks and returning to `Paused` (or `EndOfData`).
    pub fn step_ticks(&mut self, count: u32) -> Result<Vec<TickBatch>, ReplayError> {
        self.require_provider()?;
        if self.state == ReplayState::Disconnected {
            return Err(ReplayError::BridgeDisconnected);
        }
        if count == 0 || self.state == ReplayState::EndOfData {
            return Ok(Vec::new());
        }

        self.state = ReplayState::Stepping;
        let mut emitted = Vec::with_capacity((count as usize).min(BULK_BATCH_TICKS));
        for _ in 0..count {
            let Some(raw) = self.consume_next_raw_tick()? else {
                self.state = ReplayState::EndOfData;
                break;
            };
            self.virtual_clock_sec = raw.unix_sec as f64;
            emitted.push(self.emit_raw_tick(&raw)?);
        }

        let mut batches = Vec::new();
        if !emitted.is_empty() {
            for chunk in emitted.chunks(BULK_BATCH_TICKS) {
                batches.push(self.finalize_batch(chunk.to_vec(), chunk.len() > MAX_LIVE_BATCH_TICKS));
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
    pub fn step_bars_mode(
        &mut self,
        count: u32,
        tf_seconds: u32,
        at_bar_end: bool,
    ) -> Result<Vec<TickBatch>, ReplayError> {
        self.require_provider()?;
        if self.state == ReplayState::Disconnected {
            return Err(ReplayError::BridgeDisconnected);
        }
        if tf_seconds == 0 {
            return Err(ReplayError::InvalidTimeframe(tf_seconds));
        }
        if count == 0 || self.state == ReplayState::EndOfData {
            return Ok(Vec::new());
        }

        self.state = ReplayState::Stepping;
        let tf = tf_seconds as i64;

        let start_chart_sec = if let Some(last) = &self.last_emitted_tick {
            last.chart_ms.div_euclid(1000)
        } else if let Some(first) = self.peek_next_raw_tick()? {
            self.projector.project_ms(first.unix_sec as i64, first.seq_in_sec)?.div_euclid(1000)
        } else {
            self.state = ReplayState::EndOfData;
            return Ok(Vec::new());
        };

        let mut target_bar_idx = bar_index(start_chart_sec, tf) + (count as i64);

        let mut emitted = Vec::new();
        loop {
            if at_bar_end {
                let Some(next_raw) = self.peek_next_raw_tick()? else {
                    self.state = ReplayState::EndOfData;
                    break;
                };
                let next_proj_ms = self.projected_guarded_preview_ms(&next_raw)?;
                let next_bar_idx = bar_index(next_proj_ms.div_euclid(1000), tf);
                if next_bar_idx > target_bar_idx {
                    // Across an illiquidity/weekend gap, anchor to the next active bar instead of stalling forever.
                    if emitted.is_empty() {
                        target_bar_idx = next_bar_idx + (count as i64 - 1);
                    } else {
                        break;
                    }
                }
                let raw = self.consume_next_raw_tick()?.expect("peeked tick exists");
                self.virtual_clock_sec = raw.unix_sec as f64;
                emitted.push(self.emit_raw_tick(&raw)?);
            } else {
                let Some(raw) = self.consume_next_raw_tick()? else {
                    self.state = ReplayState::EndOfData;
                    break;
                };
                self.virtual_clock_sec = raw.unix_sec as f64;
                let tick = self.emit_raw_tick(&raw)?;
                let bar_idx = bar_index(tick.chart_ms.div_euclid(1000), tf);
                emitted.push(tick);

                if bar_idx >= target_bar_idx {
                    break;
                }
            }
        }

        let mut batches = Vec::new();
        for chunk in emitted.chunks(BULK_BATCH_TICKS) {
            batches.push(self.finalize_batch(chunk.to_vec(), chunk.len() > MAX_LIVE_BATCH_TICKS));
        }
        if self.state == ReplayState::Stepping {
            self.state = ReplayState::Paused;
        }
        Ok(batches)
    }

    /// Seeks to `target_utc_sec` in bulk `10,000`-tick chunks.
    /// Returns only emitted batches; callers needing MT5 `ResetSymbol` coordination should call `seek_utc_with_warmup`.
    pub fn seek_utc(&mut self, target_utc_sec: i64, opts: SeekOpts) -> Result<Vec<TickBatch>, ReplayError> {
        Ok(self.seek_utc_with_warmup(target_utc_sec, 0, opts)?.batches)
    }

    /// Returns `true` if seeking to `target_utc_sec` would rewind backwards (single source of truth for MT5 reset).
    pub fn would_rewind(&self, target_utc_sec: i64) -> bool {
        let Ok(target_u32) = u32::try_from(target_utc_sec) else {
            return false;
        };
        self.last_emitted_tick
            .as_ref()
            .map(|t| t.utc_sec >= target_u32)
            .unwrap_or(false)
    }

    /// Seeks to `target_utc_sec`, preserving `warmup_days` of prior history whenever rewinding backwards.
    /// On error before state replacement, leaves the previous cursor intact.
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

        if is_rewind || initial_jump_ahead || far_forward_skip {
            let seek_start_day = target_day.saturating_sub(warmup_days).max(start_day);
            // Fast path: reuse nearest dailySave snapshot at or before seek_start_day if enabled
            let cached_cursor = if self.daily_saves_enabled && warmup_days == 0 {
                self.daily_snapshots
                    .range(..=seek_start_day)
                    .next_back()
                    .map(|(_, c)| c.clone())
            } else {
                None
            };
            let target_non_empty = match cached_cursor {
                Some(ref c) if c.day == seek_start_day => Some(c.day),
                _ => provider.next_non_empty_day(seek_start_day)?,
            };
            let Some(d) = target_non_empty else {
                self.state = ReplayState::EndOfData;
                return Ok(SeekResult {
                    batches: Vec::new(),
                    is_rewind: false,
                });
            };
            // Load before mutating cursor state so I/O failures leave previous cursor intact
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
            self.daily_snapshots.retain(|&k, _| k <= d);
        }

        self.state = ReplayState::Jumping;
        self.tick_accumulator = 0.0;
        self.in_flight_batches.clear();
        let mut batches = Vec::new();
        let chunk_limit = if opts.bulk { BULK_BATCH_TICKS } else { MAX_LIVE_BATCH_TICKS };
        let mut current_chunk = Vec::with_capacity(chunk_limit);

        loop {
            let Some(peek) = self.peek_next_raw_tick()? else {
                self.state = ReplayState::EndOfData;
                break;
            };
            if peek.unix_sec >= target_u32 {
                self.virtual_clock_sec = peek.unix_sec as f64;
                break;
            }
            let raw = self.consume_next_raw_tick()?.expect("peeked tick exists");
            self.virtual_clock_sec = raw.unix_sec as f64;
            current_chunk.push(self.emit_raw_tick(&raw)?);
            if current_chunk.len() >= chunk_limit {
                batches.push(self.finalize_batch(std::mem::take(&mut current_chunk), opts.bulk));
            }
        }

        if !current_chunk.is_empty() {
            batches.push(self.finalize_batch(current_chunk, opts.bulk));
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
        })
    }

    pub fn get_cursor(&self) -> Option<TickCursor> {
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
        })
    }

    pub fn restore_cursor(&mut self, cursor: TickCursor) -> Result<(), ReplayError> {
        let provider = self.require_provider()?.clone();
        if !cursor.symbol.is_empty() && !cursor.symbol.eq_ignore_ascii_case(provider.symbol()) {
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

        // Load day buffer before mutating engine state so I/O failures remain atomic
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
        self.day_ticks = next_buf;
        self.current_day = cursor.day;
        self.tick_in_day = idx;
        self.in_flight_batches.clear();
        self.tick_accumulator = 0.0;
        self.pending_snapshot = None;
        self.total_ticks_emitted = 0;
        self.sub_ms_overflow_count = 0;
        self.daily_snapshots.clear();
        self.monotonic_guard.reset();
        self.monotonic_guard.restore(cursor.last_emitted_ms);

        if idx > 0 {
            let prev_raw = &self.day_ticks[idx - 1];
            let chart_ms = match cursor.last_emitted_ms {
                Some(ms) => ms,
                None => self.projector.project_ms(prev_raw.unix_sec as i64, prev_raw.seq_in_sec)?,
            };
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
            self.virtual_clock_sec = cursor.unix_sec as f64;
        }

        if self.state != ReplayState::Disconnected {
            self.state = ReplayState::Paused;
        }
        Ok(())
    }

    /// Re-hydrates MT5 from `target_day.saturating_sub(warmup_days)` up to **the exact `cursor.tick_in_day` tick**
    /// (zero mid-second shift), returning bulk warmup batches.
    pub fn rehydrate_to_cursor(
        &mut self,
        cursor: &TickCursor,
        warmup_days: u32,
    ) -> Result<Vec<TickBatch>, ReplayError> {
        let provider = self.require_provider()?.clone();
        if !cursor.symbol.is_empty() && !cursor.symbol.eq_ignore_ascii_case(provider.symbol()) {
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

        let target_day = cursor.day;
        let warmup_start = target_day.saturating_sub(warmup_days).max(start_day);
        let first_day = provider
            .next_non_empty_day(warmup_start)?
            .unwrap_or(target_day);

        // Read all warmup days into memory before mutating engine state so I/O failures remain atomic.
        let mut staged_days: Vec<(u32, Vec<RawTick>)> = Vec::new();
        let mut scan_day = first_day;
        while scan_day <= target_day {
            let mut buf = Vec::new();
            provider.read_day_ticks(scan_day, &mut buf)?;
            staged_days.push((scan_day, buf));
            if scan_day >= target_day {
                break;
            }
            match provider.next_non_empty_day(scan_day.saturating_add(1))? {
                Some(nd) if nd <= target_day => scan_day = nd,
                _ => break,
            }
        }
        if staged_days.last().map(|(d, _)| *d) != Some(target_day) {
            let mut tbuf = Vec::new();
            provider.read_day_ticks(target_day, &mut tbuf)?;
            staged_days.push((target_day, tbuf));
        }
        let target_len = staged_days.last().map(|(_, v)| v.len()).unwrap_or(0);
        if cursor.tick_in_day as usize > target_len {
            return Err(ReplayError::InvalidCursor(format!(
                "tick_in_day {} exceeds day {} tick count {}",
                cursor.tick_in_day, target_day, target_len
            )));
        }

        let prev_disconnected = self.state == ReplayState::Disconnected;
        self.monotonic_guard.reset();
        self.last_emitted_tick = None;
        self.total_ticks_emitted = 0;
        self.sub_ms_overflow_count = 0;
        self.pending_snapshot = None;
        self.in_flight_batches.clear();
        self.tick_accumulator = 0.0;
        self.daily_snapshots.clear();

        let mut batches = Vec::new();
        let mut chunk = Vec::with_capacity(BULK_BATCH_TICKS);
        let day_count = staged_days.len();
        for (i, (day_num, buf)) in staged_days.into_iter().enumerate() {
            let is_target = i + 1 == day_count && day_num == target_day;
            let limit = if is_target {
                (cursor.tick_in_day as usize).min(buf.len())
            } else {
                buf.len()
            };
            self.current_day = day_num;
            self.day_ticks = buf;
            self.tick_in_day = 0;
            for _ in 0..limit {
                let raw = self.day_ticks[self.tick_in_day].clone();
                self.tick_in_day += 1;
                self.virtual_clock_sec = raw.unix_sec as f64;
                chunk.push(self.emit_raw_tick(&raw)?);
                if chunk.len() >= BULK_BATCH_TICKS {
                    batches.push(self.finalize_batch(std::mem::take(&mut chunk), true));
                }
            }
        }
        if !chunk.is_empty() {
            batches.push(self.finalize_batch(chunk, true));
        }

        self.state = if prev_disconnected {
            ReplayState::Disconnected
        } else {
            ReplayState::Paused
        };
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
            day: self.current_day,
            start_day,
            end_day,
            in_flight_batches: self.in_flight_batches.len(),
        }
    }

    /// Returns a throttled `TickBatchSnapshot` at `<= 15 Hz` (`>= 66 ms` cadence),
    /// or immediately when `force == true` (e.g. state boundary).
    pub fn take_throttled_snapshot(
        &mut self,
        now_ms: u64,
        force: bool,
    ) -> Option<TickBatchSnapshot> {
        let snap = self.pending_snapshot.as_ref()?;
        if force || now_ms.saturating_sub(self.last_snapshot_emit_ms) >= SNAPSHOT_MIN_INTERVAL_MS {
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

    fn load_day_buffer(&mut self, day: u32) -> Result<(), ReplayError> {
        let provider = self.require_provider()?.clone();
        provider.read_day_ticks(day, &mut self.day_ticks)?;
        self.tick_in_day = 0;
        Ok(())
    }

    fn ensure_current_tick_available(&mut self) -> Result<bool, ReplayError> {
        if self.tick_in_day < self.day_ticks.len() {
            return Ok(true);
        }
        let provider = self.require_provider()?.clone();
        let next_search = self.current_day.saturating_add(1);
        match provider.next_non_empty_day(next_search)? {
            Some(next_day) => {
                self.current_day = next_day;
                self.load_day_buffer(next_day)?;
                Ok(self.tick_in_day < self.day_ticks.len())
            }
            None => Ok(false),
        }
    }

    fn peek_next_raw_tick(&mut self) -> Result<Option<RawTick>, ReplayError> {
        if !self.ensure_current_tick_available()? {
            return Ok(None);
        }
        Ok(self.day_ticks.get(self.tick_in_day).cloned())
    }

    fn consume_next_raw_tick(&mut self) -> Result<Option<RawTick>, ReplayError> {
        if !self.ensure_current_tick_available()? {
            return Ok(None);
        }
        let tick = self.day_ticks[self.tick_in_day].clone();
        self.tick_in_day += 1;
        Ok(Some(tick))
    }

    fn projected_guarded_preview_ms(&self, raw: &RawTick) -> Result<i64, ReplayError> {
        let mut projected_ms = self
            .projector
            .project_ms(raw.unix_sec as i64, raw.seq_in_sec)?;
        if raw.seq_in_sec >= 1000 {
            if let Some(prev) = self.monotonic_guard.last_emitted_ms {
                if projected_ms <= prev {
                    projected_ms = prev.saturating_add(1);
                }
            }
        }
        if self.monotonic_guard.dst_fallback_guard {
            if let Some(prev) = self.monotonic_guard.last_emitted_ms {
                if projected_ms < prev {
                    return Ok(prev);
                }
            }
        }
        Ok(projected_ms)
    }

    fn emit_raw_tick(&mut self, raw: &RawTick) -> Result<EmittedTick, ReplayError> {
        if self.daily_saves_enabled && !self.daily_snapshots.contains_key(&self.current_day) {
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
        let mut projected_ms = self
            .projector
            .project_ms(raw.unix_sec as i64, raw.seq_in_sec)?;
        // Never allow HFT >1000 ticks/sec clamping to create backward/equal ms order
        let mut is_sub_ms_bump = false;
        if raw.seq_in_sec >= 1000 {
            if let Some(prev) = self.monotonic_guard.last_emitted_ms {
                if projected_ms <= prev {
                    projected_ms = prev.saturating_add(1);
                    self.sub_ms_overflow_count += 1;
                    is_sub_ms_bump = true;
                }
            }
        }
        // Only increment clamped_5310_count for genuine backward jumps (DST fall-back),
        // not carryover spillover from a previous second's >1000 ticks/sec burst.
        let guarded_ms = if let Some(prev) = self.monotonic_guard.last_emitted_ms {
            if !is_sub_ms_bump && projected_ms < prev && prev - projected_ms <= 2_000 {
                self.monotonic_guard.restore(Some(prev));
                prev
            } else {
                self.monotonic_guard.clamp_ms(projected_ms)
            }
        } else {
            self.monotonic_guard.clamp_ms(projected_ms)
        };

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

    fn finalize_batch(&mut self, ticks: Vec<EmittedTick>, bulk: bool) -> TickBatch {
        let batch_seq = self.next_batch_seq;
        self.next_batch_seq += 1;
        // Only live micro-batches participate in playback backpressure; bulk seek/warm-up
        // batches must never leave playback permanently stalled.
        if !bulk {
            self.in_flight_batches.push_back(batch_seq);
        }

        if let (Some(first), Some(last), Some(provider)) = (ticks.first(), ticks.last(), &self.provider) {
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
            bulk,
            ticks,
        }
    }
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

        // Speed bounds
        assert!(engine.set_speed(0.1).is_err());
        assert!(engine.set_speed(501.0).is_err());
        engine.set_speed(500.0).unwrap();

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
        engine.set_time_projector(Arc::new(TzModeTimeProjector::new(TzMode::NyCloseEet).unwrap()));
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
        days.insert(day, vec![make_tick(edt_utc, 0, 70000.0), make_tick(est_utc, 0, 70001.0)]);
        let provider = Arc::new(MemProvider {
            symbol: "BTCUSD".into(),
            digits: 1,
            start_day: day,
            end_day: day,
            days,
        });

        let mut engine = ReplayEngine::new();
        engine.set_time_projector(Arc::new(TzModeTimeProjector::new(TzMode::NyCloseEet).unwrap()));
        engine.open_source(provider).unwrap();

        let b = engine.step_ticks(2).unwrap();
        assert_eq!(b[0].ticks[1].chart_ms, b[0].ticks[0].chart_ms);
        assert_eq!(engine.clamped_5310_count(), 1);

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

        // Bulk seek past first 5 ticks must NOT occupy playback in_flight_batches
        let bulk_batches = engine
            .seek_utc((base_ts + 5 * 60) as i64, SeekOpts { pause_after: true, bulk: true })
            .unwrap();
        assert!(!bulk_batches.is_empty());
        assert_eq!(engine.in_flight_count(), 0, "bulk seek must not block subsequent live Play");

        // Switch to 10 ticks/sec and verify advancing 0.5s emits exactly 5 ticks despite 60s spacing
        engine.set_speed_mode(SpeedMode::Ticks(10.0)).unwrap();
        assert_eq!(engine.snapshot().speed_mode, "ticks");
        assert_eq!(engine.snapshot().speed_value, 10.0);

        engine.play().unwrap();
        let live = engine.advance(0.5).unwrap();
        let emitted: usize = live.iter().map(|b| b.ticks.len()).sum();
        assert_eq!(emitted, 5);
        assert_eq!(live[0].ticks[0].utc_sec, base_ts + 5 * 60);
        assert_eq!(engine.in_flight_count(), 1);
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

        // Bar-end stepping should stop at 115s (last tick of bar +1), NOT consume 125s!
        let bar_end = engine.step_bars_mode(1, 60, true).unwrap();
        assert_eq!(bar_end.last().unwrap().ticks.last().unwrap().utc_sec, base_ts + 115);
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
        let next_b = engine.step_bars_mode(1, 60, true).unwrap();
        assert!(!next_b.is_empty());
        assert!(engine.sub_ms_overflow_count() > 0);
        let end_b = engine.step_bars_mode(1, 60, true).unwrap();
        assert_eq!(end_b.last().unwrap().ticks.last().unwrap().utc_sec, base_ts + 390);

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
        };
        let re = engine.rehydrate_to_cursor(&target_cur, 1).unwrap();
        let total_re: usize = re.iter().map(|b| b.ticks.len()).sum();
        assert_eq!(total_re, 2);
        assert_eq!(engine.get_cursor().unwrap().tick_in_day, 2);

        // 3. Same-second rewind uses unified `would_rewind`
        assert!(engine.would_rewind(i64::from(base_ts + 59)));
        let r_res = engine.seek_utc_with_warmup(i64::from(base_ts + 59), 0, SeekOpts::default()).unwrap();
        assert!(r_res.is_rewind);
    }

    #[test]
    fn test_golden_oracle_real_dji30_ctf_if_present() {
        let p = std::path::Path::new(r"C:\Users\mohammad\Documents\sim_ticks_DJI30.ctf");
        if !p.exists() {
            return;
        }
        let provider = Arc::new(crate::seams::SingleFileDataProvider::open(p).unwrap());
        let mut engine = ReplayEngine::new();
        engine.set_time_projector(Arc::new(TzModeTimeProjector::new(TzMode::NyCloseEet).unwrap()));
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
}
