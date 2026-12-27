use std::str::FromStr;

use chrono::{DateTime, Duration, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, Offset, TimeZone, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use crate::error::TzError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", content = "customOffsetMinutes")]
pub enum TzMode {
    #[serde(rename = "NY_CLOSE_EET")]
    NyCloseEet,
    #[serde(rename = "AMERICA_NEW_YORK")]
    AmericaNewYork,
    #[serde(rename = "EUROPE_LONDON")]
    EuropeLondon,
    #[serde(rename = "ASIA_TOKYO")]
    AsiaTokyo,
    #[serde(rename = "UTC")]
    Utc,
    #[serde(rename = "CUSTOM_OFFSET")]
    CustomOffset(i16),
}

impl Default for TzMode {
    fn default() -> Self {
        TzMode::NyCloseEet
    }
}

impl TzMode {
    pub fn mode_id(&self) -> &'static str {
        match self {
            TzMode::NyCloseEet => "NY_CLOSE_EET",
            TzMode::AmericaNewYork => "AMERICA_NEW_YORK",
            TzMode::EuropeLondon => "EUROPE_LONDON",
            TzMode::AsiaTokyo => "ASIA_TOKYO",
            TzMode::Utc => "UTC",
            TzMode::CustomOffset(_) => "CUSTOM_OFFSET",
        }
    }

    pub fn validate(&self) -> Result<(), TzError> {
        if let TzMode::CustomOffset(mins) = self {
            if !(-720..=840).contains(mins) {
                return Err(TzError::InvalidOffset(*mins));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TzConversionResult {
    pub utc_sec: i64,
    pub chart_sec: i64,
    pub chart_ms: i64,
    pub offset_minutes: i32,
    pub date_iso: String,
    pub time_hms: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonotonicGuard {
    pub dst_fallback_guard: bool,
    pub last_emitted_ms: Option<i64>,
    pub clamped_count: u64,
}

impl Default for MonotonicGuard {
    fn default() -> Self {
        Self::new(true)
    }
}

impl MonotonicGuard {
    pub fn new(dst_fallback_guard: bool) -> Self {
        Self {
            dst_fallback_guard,
            last_emitted_ms: None,
            clamped_count: 0,
        }
    }

    pub fn clamp_ms(&mut self, projected_ms: i64) -> i64 {
        let emitted_ms = match (self.dst_fallback_guard, self.last_emitted_ms) {
            (true, Some(prev)) if projected_ms < prev => {
                self.clamped_count += 1;
                prev
            }
            _ => projected_ms,
        };
        self.last_emitted_ms = Some(emitted_ms);
        emitted_ms
    }

    pub fn reset(&mut self) {
        self.last_emitted_ms = None;
        self.clamped_count = 0;
    }

    pub fn restore(&mut self, last_emitted_ms: Option<i64>) {
        self.last_emitted_ms = last_emitted_ms;
    }
}

pub fn parse_iana(zone_name: &str) -> Result<Tz, TzError> {
    Tz::from_str(zone_name.trim()).map_err(|_| TzError::UnknownIanaZone(zone_name.to_string()))
}

pub fn offset_seconds_at(utc_sec: i64, mode: TzMode) -> Result<i64, TzError> {
    mode.validate()?;
    let dt_utc = DateTime::from_timestamp(utc_sec, 0).ok_or(TzError::InvalidTimestamp(utc_sec))?;

    let offset_sec = match mode {
        TzMode::NyCloseEet => {
            let ny = dt_utc.with_timezone(&chrono_tz::America::New_York);
            ny.offset().fix().local_minus_utc() as i64 + 7 * 3600
        }
        TzMode::AmericaNewYork => {
            let ny = dt_utc.with_timezone(&chrono_tz::America::New_York);
            ny.offset().fix().local_minus_utc() as i64
        }
        TzMode::EuropeLondon => {
            let lon = dt_utc.with_timezone(&chrono_tz::Europe::London);
            lon.offset().fix().local_minus_utc() as i64
        }
        TzMode::AsiaTokyo => {
            let tyo = dt_utc.with_timezone(&chrono_tz::Asia::Tokyo);
            tyo.offset().fix().local_minus_utc() as i64
        }
        TzMode::Utc => 0,
        TzMode::CustomOffset(mins) => (mins as i64) * 60,
    };

    Ok(offset_sec)
}

pub fn utc_to_chart_sec(utc_sec: i64, mode: TzMode) -> Result<i64, TzError> {
    let off = offset_seconds_at(utc_sec, mode)?;
    Ok(utc_sec + off)
}

pub fn utc_to_chart_ms(utc_sec: i64, seq_in_sec: u16, mode: TzMode) -> Result<i64, TzError> {
    let chart_sec = utc_to_chart_sec(utc_sec, mode)?;
    Ok(chart_sec * 1000 + (seq_in_sec.min(999) as i64))
}

/// Uniform intra-second pacing: distributes `count_in_sec` ticks evenly across `[0..999]` ms
/// so candles progress smoothly instead of clumping at `0, 1, 2, 3 ms` or spilling into next second.
pub fn paced_intra_sec_ms(seq_in_sec: u32, count_in_sec: u32) -> i64 {
    let n = count_in_sec.max(1) as u64;
    let i = (seq_in_sec as u64).min(n.saturating_sub(1));
    if n <= 1 {
        return 0;
    }
    if n <= 1000 {
        ((i * 1000) / n).min(999) as i64
    } else {
        ((i * 999) / (n - 1)).min(999) as i64
    }
}

pub fn utc_to_chart_ms_paced(
    utc_sec: i64,
    seq_in_sec: u16,
    count_in_sec: u32,
    mode: TzMode,
) -> Result<i64, TzError> {
    let chart_sec = utc_to_chart_sec(utc_sec, mode)?;
    Ok(chart_sec * 1000 + paced_intra_sec_ms(u32::from(seq_in_sec), count_in_sec))
}

pub fn chart_sec_to_naive(chart_sec: i64) -> Result<NaiveDateTime, TzError> {
    DateTime::from_timestamp(chart_sec, 0)
        .map(|dt| dt.naive_utc())
        .ok_or(TzError::InvalidTimestamp(chart_sec))
}

pub fn convert_iana(
    utc_sec: i64,
    iana_zone: &str,
    extra_offset_minutes: i32,
) -> Result<TzConversionResult, TzError> {
    if !(-720..=840).contains(&extra_offset_minutes) {
        return Err(TzError::InvalidOffset(extra_offset_minutes.clamp(i16::MIN as i32, i16::MAX as i32) as i16));
    }
    let tz = parse_iana(iana_zone)?;
    let dt_utc = DateTime::from_timestamp(utc_sec, 0).ok_or(TzError::InvalidTimestamp(utc_sec))?;
    let local = dt_utc.with_timezone(&tz);
    let offset_sec = local.offset().fix().local_minus_utc() as i64 + (extra_offset_minutes as i64) * 60;
    let chart_sec = utc_sec + offset_sec;
    let naive = chart_sec_to_naive(chart_sec)?;

    Ok(TzConversionResult {
        utc_sec,
        chart_sec,
        chart_ms: chart_sec * 1000,
        offset_minutes: (offset_sec / 60) as i32,
        date_iso: naive.date().format("%Y-%m-%d").to_string(),
        time_hms: naive.time().format("%H:%M:%S").to_string(),
    })
}

/// Resolves a chart-timezone `(chart_date, tod)` to an inclusive UTC second range `(earliest_utc, latest_utc)`.
/// During DST fall-back overlap, `earliest_utc < latest_utc` (e.g. EDT vs EST).
/// During DST spring-forward gap, both bounds snap cleanly to the transition UTC instant.
pub fn chart_tod_to_utc_range(
    chart_date: NaiveDate,
    tod: NaiveTime,
    mode: TzMode,
) -> Result<(i64, i64), TzError> {
    mode.validate()?;
    let chart_naive = NaiveDateTime::new(chart_date, tod);

    match mode {
        TzMode::Utc => {
            let utc = chart_naive.and_utc().timestamp();
            Ok((utc, utc))
        }
        TzMode::CustomOffset(mins) => {
            let utc = chart_naive.and_utc().timestamp() - (mins as i64) * 60;
            Ok((utc, utc))
        }
        TzMode::NyCloseEet => {
            let ny_naive = chart_naive - Duration::hours(7);
            resolve_tz_local(&chrono_tz::America::New_York, ny_naive)
        }
        TzMode::AmericaNewYork => resolve_tz_local(&chrono_tz::America::New_York, chart_naive),
        TzMode::EuropeLondon => resolve_tz_local(&chrono_tz::Europe::London, chart_naive),
        TzMode::AsiaTokyo => resolve_tz_local(&chrono_tz::Asia::Tokyo, chart_naive),
    }
}

/// Returns `(start_utc_sec, end_utc_sec)` covering the full chart-timezone calendar date.
pub fn chart_day_utc_bounds(chart_date: NaiveDate, mode: TzMode) -> Result<(i64, i64), TzError> {
    let midnight = NaiveTime::from_hms_opt(0, 0, 0).expect("valid midnight");
    let (start_utc, _) = chart_tod_to_utc_range(chart_date, midnight, mode)?;
    let next_date = chart_date
        .succ_opt()
        .ok_or_else(|| TzError::InvalidTimeOfDay(chart_date.to_string()))?;
    let (next_start_utc, _) = chart_tod_to_utc_range(next_date, midnight, mode)?;
    if next_start_utc <= start_utc {
        return Err(TzError::InvalidTimeOfDay(format!(
            "calendar date {chart_date} does not exist in zone {}",
            mode.mode_id()
        )));
    }
    Ok((start_utc, next_start_utc - 1))
}

/// Resolves a full calendar date `(00:00:00 .. next 00:00:00 - 1)` for an arbitrary IANA zone + extra offset.
pub fn chart_day_utc_bounds_iana(
    chart_date: NaiveDate,
    tz: Option<&Tz>,
    extra_offset_minutes: i32,
) -> Result<(i64, i64), TzError> {
    if !(-720..=840).contains(&extra_offset_minutes) {
        return Err(TzError::InvalidOffset(
            extra_offset_minutes.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
        ));
    }
    let midnight = NaiveTime::from_hms_opt(0, 0, 0).expect("valid midnight");
    let next_date = chart_date
        .succ_opt()
        .ok_or_else(|| TzError::InvalidTimeOfDay(chart_date.to_string()))?;
    let start_naive = NaiveDateTime::new(chart_date, midnight)
        - Duration::minutes(i64::from(extra_offset_minutes));
    let next_naive = NaiveDateTime::new(next_date, midnight)
        - Duration::minutes(i64::from(extra_offset_minutes));
    let start_utc = match tz {
        Some(z) => resolve_tz_local(z, start_naive)?.0,
        None => start_naive.and_utc().timestamp(),
    };
    let next_start_utc = match tz {
        Some(z) => resolve_tz_local(z, next_naive)?.0,
        None => next_naive.and_utc().timestamp(),
    };
    if next_start_utc <= start_utc {
        return Err(TzError::InvalidTimeOfDay(format!(
            "calendar date {chart_date} skipped or inverted in zone"
        )));
    }
    Ok((start_utc, next_start_utc - 1))
}

pub fn parse_hms(s: &str) -> Result<NaiveTime, TzError> {
    let trimmed = s.trim();
    if let Ok(t) = NaiveTime::parse_from_str(trimmed, "%H:%M:%S") {
        return Ok(t);
    }
    if let Ok(t) = NaiveTime::parse_from_str(trimmed, "%H:%M") {
        return Ok(t);
    }
    Err(TzError::InvalidTimeOfDay(s.to_string()))
}

fn resolve_tz_local(tz: &Tz, local_naive: NaiveDateTime) -> Result<(i64, i64), TzError> {
    match tz.from_local_datetime(&local_naive) {
        LocalResult::Single(dt) => {
            let ts = dt.with_timezone(&Utc).timestamp();
            Ok((ts, ts))
        }
        LocalResult::Ambiguous(earliest, latest) => Ok((
            earliest.with_timezone(&Utc).timestamp(),
            latest.with_timezone(&Utc).timestamp(),
        )),
        LocalResult::None => {
            // Spring-forward nonexistent local wall time: binary-search the exact transition second
            let approx_utc = local_naive.and_utc().timestamp();
            let mut lo = approx_utc - 18 * 3600;
            let mut hi = approx_utc + 18 * 3600;
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                let dt = DateTime::from_timestamp(mid, 0)
                    .ok_or(TzError::InvalidTimestamp(mid))?
                    .with_timezone(tz)
                    .naive_local();
                if dt < local_naive {
                    lo = mid + 1;
                } else {
                    hi = mid;
                }
            }
            Ok((lo, lo))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pre_2007_dst_usa_april_2005() {
        // Before Energy Policy Act of 2005 took effect in 2007, US DST started first Sunday of April:
        // 2005-04-03 01:59:59 EST (UTC-5 = 06:59:59 UTC) -> 03:00:00 EDT (UTC-4 = 07:00:00 UTC)
        let before_utc = NaiveDate::from_ymd_opt(2005, 4, 3)
            .unwrap()
            .and_hms_opt(6, 59, 59)
            .unwrap()
            .and_utc()
            .timestamp();
        let after_utc = before_utc + 1;

        let chart_before = utc_to_chart_sec(before_utc, TzMode::AmericaNewYork).unwrap();
        let chart_after = utc_to_chart_sec(after_utc, TzMode::AmericaNewYork).unwrap();
        assert_eq!(chart_sec_to_naive(chart_before).unwrap().to_string(), "2005-04-03 01:59:59");
        assert_eq!(chart_sec_to_naive(chart_after).unwrap().to_string(), "2005-04-03 03:00:00");

        // NY_CLOSE_EET = America/New_York + 7h => UTC+2 before transition, UTC+3 after transition
        assert_eq!(offset_seconds_at(before_utc, TzMode::NyCloseEet).unwrap(), 2 * 3600);
        assert_eq!(offset_seconds_at(after_utc, TzMode::NyCloseEet).unwrap(), 3 * 3600);
    }

    #[test]
    fn test_2024_dst_fallback_and_monotonic_guard_5310() {
        // 2024-11-03 01:59:59 EDT (UTC-4 = 05:59:59 UTC) -> 01:00:00 EST (UTC-5 = 06:00:00 UTC)
        let edt_last_utc = NaiveDate::from_ymd_opt(2024, 11, 3)
            .unwrap()
            .and_hms_opt(5, 59, 59)
            .unwrap()
            .and_utc()
            .timestamp();
        let est_first_utc = edt_last_utc + 1;

        let ms1 = utc_to_chart_ms(edt_last_utc, 0, TzMode::NyCloseEet).unwrap();
        let ms2 = utc_to_chart_ms(est_first_utc, 0, TzMode::NyCloseEet).unwrap();
        assert!(ms2 < ms1, "projected chart_ms must move backward 1 hour on DST fall-back");
        assert_eq!(ms1 - ms2, 3_599_000);

        let mut guard = MonotonicGuard::new(true);
        let out1 = guard.clamp_ms(ms1);
        let out2 = guard.clamp_ms(ms2);
        assert_eq!(out1, ms1);
        assert_eq!(out2, ms1, "error 5310 guard must clamp backward tick to previous emitted_ms");
        assert_eq!(guard.clamped_count, 1);

        // Next tick 1 hour + 1 sec later resumes natural monotonic progression
        let est_later_utc = est_first_utc + 3600;
        let ms3 = utc_to_chart_ms(est_later_utc, 0, TzMode::NyCloseEet).unwrap();
        let out3 = guard.clamp_ms(ms3);
        assert!(out3 > out2);
        assert_eq!(guard.clamped_count, 1);
    }

    #[test]
    fn test_ny_close_eet_summer_and_winter_midnight_alignment() {
        // Winter: 2025-01-15 22:00:00 UTC == 2025-01-15 17:00:00 EST == 2025-01-16 00:00:00 NY_CLOSE_EET (UTC+2)
        let winter_utc = NaiveDate::from_ymd_opt(2025, 1, 15)
            .unwrap()
            .and_hms_opt(22, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp();
        let winter_chart = utc_to_chart_sec(winter_utc, TzMode::NyCloseEet).unwrap();
        assert_eq!(
            chart_sec_to_naive(winter_chart).unwrap().to_string(),
            "2025-01-16 00:00:00"
        );

        // Summer: 2024-06-03 21:00:00 UTC == 2024-06-03 17:00:00 EDT == 2024-06-04 00:00:00 NY_CLOSE_EET (UTC+3)
        let summer_utc = NaiveDate::from_ymd_opt(2024, 6, 3)
            .unwrap()
            .and_hms_opt(21, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp();
        let summer_chart = utc_to_chart_sec(summer_utc, TzMode::NyCloseEet).unwrap();
        assert_eq!(
            chart_sec_to_naive(summer_chart).unwrap().to_string(),
            "2024-06-04 00:00:00"
        );

        // Reverse conversion matches
        let (r0, r1) = chart_tod_to_utc_range(
            NaiveDate::from_ymd_opt(2024, 6, 4).unwrap(),
            NaiveTime::from_hms_opt(0, 0, 0).unwrap(),
            TzMode::NyCloseEet,
        )
        .unwrap();
        assert_eq!(r0, summer_utc);
        assert_eq!(r1, summer_utc);
    }

    #[test]
    fn test_chart_tod_to_utc_range_fallback_overlap_and_custom_offset() {
        // 2024-11-03 01:30 America/New_York happens twice (05:30 UTC and 06:30 UTC)
        let (early, late) = chart_tod_to_utc_range(
            NaiveDate::from_ymd_opt(2024, 11, 3).unwrap(),
            NaiveTime::from_hms_opt(1, 30, 0).unwrap(),
            TzMode::AmericaNewYork,
        )
        .unwrap();
        assert_eq!(late - early, 3600);

        // CustomOffset bounds
        assert!(TzMode::CustomOffset(-720).validate().is_ok());
        assert!(TzMode::CustomOffset(840).validate().is_ok());
        assert!(matches!(
            TzMode::CustomOffset(900).validate(),
            Err(TzError::InvalidOffset(900))
        ));

        let res = convert_iana(1_730_000_000, "America/New_York", 420).unwrap();
        assert_eq!(res.offset_minutes, 180); // October 2024 EDT (-4h + 7h = +3h)
    }
}
