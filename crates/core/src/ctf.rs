use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::CtfError;

pub const CTF_HEADER_SIZE: usize = 64;
pub const CTF_OFFSET_ENTRIES: usize = 30_000;
pub const CTF_OFFSET_TABLE_BYTES: usize = CTF_OFFSET_ENTRIES * 8;
pub const CTF_DATA_START: u64 = (CTF_HEADER_SIZE + CTF_OFFSET_TABLE_BYTES) as u64; // 240_064
pub const CTF_STREAM_BUF_SIZE: usize = 256 * 1024;
pub const CTF_MAX_RECORD_BYTES: usize = 13;
pub const CTF_MAX_DIGITS: u32 = 6;
pub const CTF_MAX_DAY_CHUNK_BYTES: u64 = 32 * 1024 * 1024;
pub const CTF_MAX_DAY_TICKS: usize = 4_000_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CtfProfile {
    pub path: PathBuf,
    pub symbol: String,
    pub file_len: u64,
    pub digits: u8,
    pub point_size: f64,
    pub example_price: String,
    pub start_day: u32,
    pub end_day: u32,
    pub active_days: u32,
    pub first_utc_sec: u32,
    pub last_utc_sec: u32,
    pub first_date_iso: String,
    pub last_date_iso: String,
    /// `"utc"`, `"possible_broker_shifted"`, or `"unknown"`.
    pub clock_guess: String,
    pub is_24_7: bool,
    pub recommended_tz: String,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RawTick {
    pub unix_sec: u32,
    pub seq_in_sec: u16,
    #[serde(default = "default_count_in_sec")]
    pub count_in_sec: u32,
    pub bid: f64,
    pub ask: f64,
    pub flags: u8,
}

fn default_count_in_sec() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CtfHeader {
    pub path: PathBuf,
    pub file_len: u64,
    pub start_day: u32,
    pub end_day: u32,
    pub digits: u8,
    pub header_sha256: String,
}

pub struct CtfReader {
    file: File,
    header: CtfHeader,
    offsets: Vec<u64>,
}

impl CtfReader {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, CtfError> {
        let path_ref = path.as_ref();
        let mut file = File::open(path_ref)?;
        let file_len = file.metadata()?.len();
        if file_len < CTF_DATA_START {
            return Err(CtfError::TruncatedHeader {
                actual: file_len,
                expected_min: CTF_DATA_START,
            });
        }

        let mut hdr_buf = [0u8; CTF_HEADER_SIZE];
        file.read_exact(&mut hdr_buf)?;
        let header = parse_header_bytes(path_ref, file_len, &hdr_buf)?;

        let mut table_bytes = vec![0u8; CTF_OFFSET_TABLE_BYTES];
        file.read_exact(&mut table_bytes)?;
        let mut offsets = Vec::with_capacity(CTF_OFFSET_ENTRIES);
        for chunk in table_bytes.chunks_exact(8) {
            let off = u64::from_le_bytes([
                chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6], chunk[7],
            ]);
            offsets.push(off);
        }

        // Validate monotonic non-decreasing non-zero offsets within [start_day..=end_day]
        let mut prev_nonzero: Option<(u32, u64)> = None;
        for d in header.start_day..=header.end_day {
            let off = offsets[d as usize];
            if off == 0 {
                continue;
            }
            if off < CTF_DATA_START || off > file_len {
                return Err(CtfError::OffsetOutOfRange {
                    day: d,
                    offset: off,
                    file_len,
                });
            }
            if let Some((_pd, po)) = prev_nonzero {
                if off < po {
                    return Err(CtfError::CorruptChunk {
                        day: d,
                        offset: off,
                        reason: "day offset table is non-monotonic",
                    });
                }
            }
            prev_nonzero = Some((d, off));
        }

        Ok(Self {
            file,
            header,
            offsets,
        })
    }

    pub fn read_header_only(path: impl AsRef<Path>) -> Result<CtfHeader, CtfError> {
        let path_ref = path.as_ref();
        let mut file = File::open(path_ref)?;
        let file_len = file.metadata()?.len();
        if file_len < CTF_DATA_START {
            return Err(CtfError::TruncatedHeader {
                actual: file_len,
                expected_min: CTF_DATA_START,
            });
        }
        let mut hdr_buf = [0u8; CTF_HEADER_SIZE];
        file.read_exact(&mut hdr_buf)?;
        parse_header_bytes(path_ref, file_len, &hdr_buf)
    }

    pub fn header(&self) -> &CtfHeader {
        &self.header
    }

    pub fn day_byte_range(&self, day: u32) -> Result<Option<(u64, u64)>, CtfError> {
        if day < self.header.start_day || day > self.header.end_day {
            return Err(CtfError::InvalidDayBounds {
                start_day: self.header.start_day,
                end_day: self.header.end_day,
                requested: Some(day),
            });
        }

        let day_idx = day as usize;
        let off0 = self.offsets[day_idx];
        if off0 == 0 {
            return Ok(None);
        }
        if off0 < CTF_DATA_START || off0 > self.header.file_len {
            return Err(CtfError::OffsetOutOfRange {
                day,
                offset: off0,
                file_len: self.header.file_len,
            });
        }

        let scan_end = usize::min(CTF_OFFSET_ENTRIES, self.header.end_day as usize + 2);
        let mut off1 = self.header.file_len;
        for next_day in (day_idx + 1)..scan_end {
            let candidate = self.offsets[next_day];
            if candidate != 0 {
                if candidate < off0 || candidate > self.header.file_len {
                    return Err(CtfError::OffsetOutOfRange {
                        day: next_day as u32,
                        offset: candidate,
                        file_len: self.header.file_len,
                    });
                }
                off1 = candidate;
                break;
            }
        }

        if off1 <= off0 {
            return Ok(None);
        }

        Ok(Some((off0, off1)))
    }

    pub fn has_ticks_on_day(&self, day: u32) -> Result<bool, CtfError> {
        Ok(self.day_byte_range(day)?.is_some())
    }

    pub fn next_non_empty_day(&self, from_day: u32) -> Result<Option<u32>, CtfError> {
        if from_day > self.header.end_day {
            return Ok(None);
        }
        let start = from_day.max(self.header.start_day);
        for day in start..=self.header.end_day {
            if self.has_ticks_on_day(day)? {
                return Ok(Some(day));
            }
        }
        Ok(None)
    }

    pub fn read_day_ticks(&mut self, day: u32, out: &mut Vec<RawTick>) -> Result<usize, CtfError> {
        out.clear();
        let res = self.read_day_ticks_inner(day, out);
        if res.is_err() {
            // Never leave partial corrupt day ticks visible in caller's buffer
            out.clear();
        }
        res
    }

    fn read_day_ticks_inner(&mut self, day: u32, out: &mut Vec<RawTick>) -> Result<usize, CtfError> {
        let Some((off0, off1)) = self.day_byte_range(day)? else {
            return Ok(0);
        };

        let chunk_len = off1 - off0;
        if chunk_len > CTF_MAX_DAY_CHUNK_BYTES {
            return Err(CtfError::CorruptChunk {
                day,
                offset: off0,
                reason: "day chunk exceeds 32 MiB safety limit",
            });
        }
        self.file.seek(SeekFrom::Start(off0))?;

        let scale = 10f64.powi(self.header.digits as i32);
        let mut reader = BufReader::with_capacity(CTF_STREAM_BUF_SIZE, &mut self.file);
        let mut buf = vec![0u8; CTF_STREAM_BUF_SIZE];
        let mut valid_len: usize = 0;
        let mut pos: usize = 0;
        let mut remaining_file_bytes = chunk_len;
        let mut bytes_consumed: u64 = 0;

        let mut first_tick = true;
        let mut ts: u32 = 0;
        let mut prev_ts: u32 = 0;
        let mut bid_raw: u32 = 0;
        let mut ask_raw: u32 = 0;
        let mut seq_in_sec: u16 = 0;

        loop {
            if valid_len - pos < CTF_MAX_RECORD_BYTES && remaining_file_bytes > 0 {
                let unread = valid_len - pos;
                if unread > 0 && pos > 0 {
                    buf.copy_within(pos..valid_len, 0);
                }
                valid_len = unread;
                pos = 0;

                let to_read = usize::min(buf.len() - valid_len, remaining_file_bytes as usize);
                if to_read > 0 {
                    let n = read_exact_up_to(&mut reader, &mut buf[valid_len..valid_len + to_read])?;
                    if n == 0 {
                        return Err(CtfError::CorruptChunk {
                            day,
                            offset: off0 + bytes_consumed,
                            reason: "unexpected EOF before day chunk end",
                        });
                    }
                    valid_len += n;
                    remaining_file_bytes -= n as u64;
                }
            }

            if pos >= valid_len {
                if remaining_file_bytes == 0 {
                    break;
                }
                continue;
            }

            let record_offset = off0 + bytes_consumed;
            let fl = buf[pos];
            pos += 1;

            let tb = (fl >> 6) & 0x03;
            let bb = (fl >> 3) & 0x07;
            let ab = fl & 0x07;

            if first_tick && (tb != 3 || bb != 7 || ab != 7) {
                return Err(CtfError::CorruptChunk {
                    day,
                    offset: record_offset,
                    reason: "first tick in day chunk must encode full u32 timestamp, bid, and ask (tb==3, bb==7, ab==7)",
                });
            }

            let extra_bytes = (if tb == 3 { 4 } else { 0 })
                + (if bb == 7 { 4 } else { 0 })
                + (if ab == 7 { 4 } else { 0 });

            if valid_len - pos < extra_bytes {
                return Err(CtfError::CorruptChunk {
                    day,
                    offset: record_offset,
                    reason: "truncated tick record at chunk boundary",
                });
            }

            if tb == 3 {
                ts = u32::from_le_bytes([buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]]);
                pos += 4;
            } else {
                ts = ts.checked_add(tb as u32).ok_or(CtfError::CorruptChunk {
                    day,
                    offset: record_offset,
                    reason: "timestamp overflow",
                })?;
            }

            if bb == 7 {
                bid_raw = u32::from_le_bytes([buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]]);
                pos += 4;
            } else {
                let next_bid = (bid_raw as i64) + (bb as i64 - 3);
                bid_raw = u32::try_from(next_bid).map_err(|_| CtfError::CorruptChunk {
                    day,
                    offset: record_offset,
                    reason: "bid delta underflow/overflow",
                })?;
            }

            if ab == 7 {
                ask_raw = u32::from_le_bytes([buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]]);
                pos += 4;
            } else {
                let next_ask = (ask_raw as i64) + (ab as i64 - 3);
                ask_raw = u32::try_from(next_ask).map_err(|_| CtfError::CorruptChunk {
                    day,
                    offset: record_offset,
                    reason: "ask delta underflow/overflow",
                })?;
            }

            bytes_consumed += 1 + extra_bytes as u64;

            if !first_tick && ts < prev_ts {
                return Err(CtfError::NonMonotonicTimestamp { day, prev_ts, ts });
            }
            if bid_raw == 0 || bid_raw > ask_raw {
                return Err(CtfError::CorruptChunk {
                    day,
                    offset: record_offset,
                    reason: "invalid quote: expected 0 < bid <= ask",
                });
            }

            if !first_tick && ts == prev_ts {
                seq_in_sec = seq_in_sec.saturating_add(1);
            } else {
                seq_in_sec = 0;
            }
            prev_ts = ts;
            first_tick = false;

            out.push(RawTick {
                unix_sec: ts,
                seq_in_sec,
                count_in_sec: 1,
                bid: (bid_raw as f64) / scale,
                ask: (ask_raw as f64) / scale,
                flags: 0x06, // TICK_FLAG_BID | TICK_FLAG_ASK
            });
            if out.len() > CTF_MAX_DAY_TICKS {
                return Err(CtfError::CorruptChunk {
                    day,
                    offset: record_offset,
                    reason: "day tick count exceeds safety limit",
                });
            }
        }

        if bytes_consumed != chunk_len {
            return Err(CtfError::CorruptChunk {
                day,
                offset: off0 + bytes_consumed,
                reason: "consumed byte count does not match day chunk length",
            });
        }

        // Populate exact per-second tick counts for smooth uniform intra-second pacing
        let mut run_start = 0usize;
        while run_start < out.len() {
            let sec = out[run_start].unix_sec;
            let mut run_end = run_start + 1;
            while run_end < out.len() && out[run_end].unix_sec == sec {
                run_end += 1;
            }
            let cnt = (run_end - run_start) as u32;
            for item in &mut out[run_start..run_end] {
                item.count_in_sec = cnt;
            }
            run_start = run_end;
        }

        Ok(out.len())
    }

    /// Reads the first tick (`unix_sec`, `bid`, `ask`) of `day` in a single tiny seek without decoding the whole day.
    fn peek_first_tick_of_day(&mut self, day: u32) -> Result<Option<RawTick>, CtfError> {
        let Some((off0, off1)) = self.day_byte_range(day)? else {
            return Ok(None);
        };
        let to_read = usize::min(CTF_MAX_RECORD_BYTES, (off1 - off0) as usize);
        if to_read < 13 {
            return Ok(None);
        }
        let mut buf = [0u8; 13];
        self.file.seek(SeekFrom::Start(off0))?;
        let n = read_exact_up_to(&mut self.file, &mut buf[..to_read])?;
        if n < 13 {
            return Ok(None);
        }
        let fl = buf[0];
        if (fl >> 6) != 3 || ((fl >> 3) & 7) != 7 || (fl & 7) != 7 {
            return Ok(None);
        }
        let ts = u32::from_le_bytes([buf[1], buf[2], buf[3], buf[4]]);
        let bid_raw = u32::from_le_bytes([buf[5], buf[6], buf[7], buf[8]]);
        let ask_raw = u32::from_le_bytes([buf[9], buf[10], buf[11], buf[12]]);
        if bid_raw == 0 || bid_raw > ask_raw {
            return Ok(None);
        }
        let scale = 10f64.powi(self.header.digits as i32);
        Ok(Some(RawTick {
            unix_sec: ts,
            seq_in_sec: 0,
            count_in_sec: 1,
            bid: (bid_raw as f64) / scale,
            ask: (ask_raw as f64) / scale,
            flags: 0x06,
        }))
    }

    /// Fast (<5 ms) profile for Telegram/unknown `.ctf` files:
    /// detects date range, digits, example price, whether raw timestamps look UTC or broker-shifted,
    /// and whether the instrument trades 24/7 (so MT5 chart axis should default to fixed UTC).
    pub fn inspect_profile(&mut self) -> Result<CtfProfile, CtfError> {
        use chrono::{Datelike, NaiveDate, Weekday};

        let mut active_days = 0u32;
        let mut first_active = None;
        let mut last_active = None;
        let mut saturday_days = 0u32;
        let mut winter_sun_hours: Vec<u32> = Vec::new();
        let mut summer_sun_hours: Vec<u32> = Vec::new();

        let mut counts_sat_non_rollover = 0u32;
        for d in self.header.start_day..=self.header.end_day {
            if !self.has_ticks_on_day(d)? {
                continue;
            }
            active_days += 1;
            if first_active.is_none() {
                first_active = Some(d);
            }
            last_active = Some(d);

            if let Some(date) = NaiveDate::from_num_days_from_ce_opt(719_163 + d as i32) {
                match date.weekday() {
                    Weekday::Sat => {
                        saturday_days += 1;
                        if let Ok(Some(t)) = self.peek_first_tick_of_day(d) {
                            let hr = (t.unix_sec % 86_400) / 3600;
                            // Crypto trades across the full Saturday; broker-shifted FX only spills into Sat 00:00..01:59
                            if hr >= 3 {
                                counts_sat_non_rollover += 1;
                            }
                        }
                        if saturday_days == 1 && counts_sat_non_rollover == 0 {
                            if let Some((off0, off1)) = self.day_byte_range(d).ok().flatten() {
                                if off1 - off0 > 2000 {
                                    counts_sat_non_rollover += 1;
                                }
                            }
                        }
                    }
                    Weekday::Sun => {
                        let m = date.month();
                        if matches!(m, 1 | 2 | 12) && winter_sun_hours.len() < 12 {
                            if let Ok(Some(t)) = self.peek_first_tick_of_day(d) {
                                winter_sun_hours.push((t.unix_sec % 86_400) / 3600);
                            }
                        } else if matches!(m, 6 | 7 | 8) && summer_sun_hours.len() < 12 {
                            if let Ok(Some(t)) = self.peek_first_tick_of_day(d) {
                                summer_sun_hours.push((t.unix_sec % 86_400) / 3600);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        let (first_utc_sec, example_bid) = match first_active {
            Some(d) => match self.peek_first_tick_of_day(d)? {
                Some(t) => (t.unix_sec, t.bid),
                None => (d * 86_400, 0.0),
            },
            None => (0, 0.0),
        };
        let mut last_decode_warning: Option<String> = None;
        let last_utc_sec = match last_active {
            Some(d) => {
                let mut last_day_ticks = Vec::new();
                match self.read_day_ticks(d, &mut last_day_ticks) {
                    Ok(_) => last_day_ticks
                        .last()
                        .map(|t| t.unix_sec)
                        .unwrap_or_else(|| d.saturating_mul(86_400)),
                    Err(e) => {
                        last_decode_warning = Some(format!(
                            "Could not decode final active day {d} to determine exact last tick timestamp: {e}"
                        ));
                        d.saturating_mul(86_400).saturating_add(86_399)
                    }
                }
            }
            None => 0,
        };

        let first_date_iso = first_active
            .and_then(|d| NaiveDate::from_num_days_from_ce_opt(719_163 + d as i32))
            .map(|dt| dt.format("%Y-%m-%d").to_string())
            .unwrap_or_default();
        let last_date_iso = last_active
            .and_then(|d| NaiveDate::from_num_days_from_ce_opt(719_163 + d as i32))
            .map(|dt| dt.format("%Y-%m-%d").to_string())
            .unwrap_or_default();

        let mode_hour = |hrs: &[u32]| -> Option<u32> {
            if hrs.is_empty() {
                return None;
            }
            let mut counts = std::collections::BTreeMap::<u32, usize>::new();
            for &h in hrs {
                *counts.entry(h).or_insert(0) += 1;
            }
            counts
                .into_iter()
                .max_by(|(ha, ca), (hb, cb)| ca.cmp(cb).then_with(|| hb.cmp(ha)))
                .map(|(h, _)| h)
        };

        let is_24_7 = saturday_days >= 2 || counts_sat_non_rollover >= 1;
        let w_hr = mode_hour(&winter_sun_hours);
        let s_hr = mode_hour(&summer_sun_hours);

        let (clock_guess, mut warning) = if is_24_7 {
            (
                "utc".to_string(),
                Some("24/7 market detected (e.g. crypto). Use fixed UTC on the chart axis so DST fall-back does not crush candles.".to_string()),
            )
        } else {
            match (w_hr, s_hr) {
                (Some(w), Some(s)) if w == s.saturating_add(1) => ("utc".to_string(), None),
                (Some(w), Some(s)) if w == s && w <= 2 => (
                    "possible_broker_shifted".to_string(),
                    Some("Timestamps may already be shifted to broker time (EET). Consider selecting UTC to avoid shifting twice.".to_string()),
                ),
                _ => ("unknown".to_string(), None),
            }
        };

        if active_days == 0 {
            warning = Some("This .ctf file contains zero active tick days.".to_string());
        } else if let Some(dw) = last_decode_warning {
            warning = Some(match warning {
                Some(existing) => format!("{existing} {dw}"),
                None => dw,
            });
        }

        let digits = self.header.digits;
        let point_size = 10f64.powi(-(digits as i32));
        let example_price = format!("{:.*}", digits as usize, example_bid);
        let recommended_tz = if is_24_7 || clock_guess == "possible_broker_shifted" {
            "UTC".to_string()
        } else {
            "NY_CLOSE_EET".to_string()
        };

        Ok(CtfProfile {
            path: self.header.path.clone(),
            symbol: derive_symbol_from_path(&self.header.path),
            file_len: self.header.file_len,
            digits,
            point_size,
            example_price,
            start_day: self.header.start_day,
            end_day: self.header.end_day,
            active_days,
            first_utc_sec,
            last_utc_sec,
            first_date_iso,
            last_date_iso,
            clock_guess,
            is_24_7,
            recommended_tz,
            warning,
        })
    }
}

fn parse_header_bytes(path: &Path, file_len: u64, hdr: &[u8; CTF_HEADER_SIZE]) -> Result<CtfHeader, CtfError> {
    let start_day = u32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
    let end_day = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]);
    let digits = u32::from_le_bytes([hdr[8], hdr[9], hdr[10], hdr[11]]);

    if end_day < start_day || end_day as usize >= CTF_OFFSET_ENTRIES {
        return Err(CtfError::InvalidDayBounds {
            start_day,
            end_day,
            requested: None,
        });
    }
    if digits > CTF_MAX_DIGITS {
        return Err(CtfError::InvalidDigits(digits));
    }

    let mut hasher = Sha256::new();
    hasher.update(hdr);
    let digest = hasher.finalize();
    let header_sha256 = format!("{:x}", digest);

    Ok(CtfHeader {
        path: path.to_path_buf(),
        file_len,
        start_day,
        end_day,
        digits: digits as u8,
        header_sha256,
    })
}

fn read_exact_up_to<R: Read>(reader: &mut R, dst: &mut [u8]) -> Result<usize, std::io::Error> {
    let mut read_total = 0;
    while read_total < dst.len() {
        match reader.read(&mut dst[read_total..]) {
            Ok(0) => break,
            Ok(n) => read_total += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(read_total)
}

/// Derives a clean symbol name from a `.ctf` filename (e.g. `sim_ticks_DJI30_2.ctf` -> `DJI30`).
pub fn derive_symbol_from_path(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("SYMBOL");
    let stripped = stem
        .strip_prefix("sim_ticks_")
        .or_else(|| stem.strip_prefix("ticks_"))
        .unwrap_or(stem);

    // Strip common split suffixes like _2, _3, _part1 while preserving index symbols (US_30, NAS_100, SPX_500)
    if let Some((base, suffix)) = stripped.rsplit_once('_') {
        let is_index_base = matches!(
            base.to_ascii_uppercase().as_str(),
            "US" | "NAS" | "SPX" | "UK" | "DE" | "FR" | "EU" | "JP" | "HK" | "AU" | "NL" | "ES" | "CH"
        );
        if !base.is_empty()
            && (suffix.to_ascii_lowercase().starts_with("part")
                || (!is_index_base && !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit())))
        {
            return base.to_string();
        }
    }
    stripped.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempFile {
        path: PathBuf,
    }

    impl TempFile {
        fn new(name: &str, bytes: &[u8]) -> Self {
            let unique = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let mut dir = std::env::temp_dir();
            dir.push(format!("cleanreplay_ctf_test_{}_{}_{}.ctf", name, std::process::id(), unique));
            let mut f = File::create(&dir).expect("create temp ctf");
            f.write_all(bytes).expect("write temp ctf");
            f.sync_all().expect("sync temp ctf");
            Self { path: dir }
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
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

    fn encode_delta_tick(dt: u8, dbid: i8, dask: i8) -> [u8; 1] {
        debug_assert!(dt <= 2);
        debug_assert!((-3..=3).contains(&dbid));
        debug_assert!((-3..=3).contains(&dask));
        let bb = (dbid + 3) as u8;
        let ab = (dask + 3) as u8;
        [(dt << 6) | (bb << 3) | ab]
    }

    fn build_ctf_bytes(
        start_day: u32,
        end_day: u32,
        digits: u32,
        table_overrides: &[(usize, u64)],
        day_chunks: &[(u32, Vec<u8>)],
        eof_sentinel_at_end_plus_one: bool,
    ) -> Vec<u8> {
        let mut buf = vec![0u8; CTF_DATA_START as usize];
        buf[0..4].copy_from_slice(&start_day.to_le_bytes());
        buf[4..8].copy_from_slice(&end_day.to_le_bytes());
        buf[8..12].copy_from_slice(&digits.to_le_bytes());

        let mut offsets = vec![0u64; CTF_OFFSET_ENTRIES];
        for (day, chunk) in day_chunks {
            let off = buf.len() as u64;
            offsets[*day as usize] = off;
            buf.extend_from_slice(chunk);
        }

        if eof_sentinel_at_end_plus_one && (end_day as usize + 1) < CTF_OFFSET_ENTRIES {
            offsets[end_day as usize + 1] = buf.len() as u64;
        }

        for &(day_idx, off) in table_overrides {
            offsets[day_idx] = off;
        }

        for (idx, off) in offsets.iter().enumerate() {
            let pos = CTF_HEADER_SIZE + idx * 8;
            buf[pos..pos + 8].copy_from_slice(&off.to_le_bytes());
        }
        buf
    }

    #[test]
    fn test_ctf_stale_offsets_empty_days_and_eof_sentinel() {
        let start_day = 20_000;
        let end_day = 20_004;

        let mut day0_chunk = Vec::new();
        day0_chunk.extend_from_slice(&encode_full_tick(1_728_000_000, 44600125, 44601375));
        // Flat quote delta (dt=0, dbid=0, dask=0) -> duplicate time_msc!
        day0_chunk.extend_from_slice(&encode_delta_tick(0, 0, 0));
        // dt=1, dbid=+2, dask=-1
        day0_chunk.extend_from_slice(&encode_delta_tick(1, 2, -1));

        let day3_chunk = encode_full_tick(1_728_259_200, 44700000, 44701000).to_vec();

        // Day 20001 has explicit zero-byte empty chunk (same offset as day 20003)
        // Day 20002 has offset 0 (no data)
        // Day 19999 (before start_day) and 20010 (after end_day) hold stale out-of-range offsets > file_len!
        let mut raw = build_ctf_bytes(
            start_day,
            end_day,
            3,
            &[(19_999, 9_999_999_999), (20_010, 8_888_888_888)],
            &[(20_000, day0_chunk), (20_003, day3_chunk)],
            true,
        );
        // Set day 20001 offset equal to day 20003 offset -> off1 == off0 (empty day)
        let day3_off_pos = CTF_HEADER_SIZE + 20_003 * 8;
        let day1_off_pos = CTF_HEADER_SIZE + 20_001 * 8;
        let day3_off_bytes = raw[day3_off_pos..day3_off_pos + 8].to_vec();
        raw[day1_off_pos..day1_off_pos + 8].copy_from_slice(&day3_off_bytes);

        let tf = TempFile::new("stale_empty", &raw);
        let mut reader = CtfReader::open(&tf.path).expect("open valid ctf despite stale outside offsets");

        assert!(reader.read_day_ticks(19_999, &mut Vec::new()).is_err());
        assert!(reader.read_day_ticks(20_005, &mut Vec::new()).is_err());

        let mut ticks = Vec::new();
        assert_eq!(reader.read_day_ticks(20_000, &mut ticks).unwrap(), 3);
        assert_eq!(ticks[0].unix_sec, 1_728_000_000);
        assert_eq!(ticks[0].seq_in_sec, 0);
        assert!((ticks[0].bid - 44600.125).abs() < 1e-9);
        assert!((ticks[0].ask - 44601.375).abs() < 1e-9);

        // Flat quote preserved with incremented seq_in_sec
        assert_eq!(ticks[1].unix_sec, 1_728_000_000);
        assert_eq!(ticks[1].seq_in_sec, 1);
        assert!((ticks[1].bid - 44600.125).abs() < 1e-9);
        assert!((ticks[1].ask - 44601.375).abs() < 1e-9);

        assert_eq!(ticks[2].unix_sec, 1_728_000_001);
        assert_eq!(ticks[2].seq_in_sec, 0);
        assert!((ticks[2].bid - 44600.127).abs() < 1e-9);
        assert!((ticks[2].ask - 44601.374).abs() < 1e-9);

        // Empty day off1 == off0
        assert_eq!(reader.read_day_ticks(20_001, &mut ticks).unwrap(), 0);
        // Empty day off0 == 0
        assert_eq!(reader.read_day_ticks(20_002, &mut ticks).unwrap(), 0);
        // Day before EOF sentinel
        assert_eq!(reader.read_day_ticks(20_003, &mut ticks).unwrap(), 1);
        assert!((ticks[0].bid - 44700.0).abs() < 1e-9);
        // Empty trailing day before EOF sentinel
        assert_eq!(reader.read_day_ticks(20_004, &mut ticks).unwrap(), 0);
    }

    #[test]
    fn test_ctf_256kb_boundary_straddling_13b_record_and_high_density() {
        // Place a 13B full tick record straddling the 256 KB (262_144) boundary:
        // First record = 13B, then 262_127 delta records (1B each) -> total 262_140 bytes,
        // so the next 13B full tick starts at byte 262_140 and ends at 262_153 (straddling 262_144)!
        let mut chunk = Vec::with_capacity(CTF_STREAM_BUF_SIZE + 64);
        let base_ts = 1_730_000_000u32;
        chunk.extend_from_slice(&encode_full_tick(base_ts, 110_000, 110_020));

        // Add 262_127 1B ticks (each with dt=0 -> tests >1000 duplicate timestamps/sec too!)
        for _ in 0..262_127 {
            chunk.extend_from_slice(&encode_delta_tick(0, 0, 0));
        }
        assert_eq!(chunk.len(), 262_140);

        // Straddling 13-byte record across 262_144
        chunk.extend_from_slice(&encode_full_tick(base_ts + 5, 110_500, 110_525));
        chunk.extend_from_slice(&encode_delta_tick(1, 1, 2));

        let raw = build_ctf_bytes(19_900, 19_900, 5, &[], &[(19_900, chunk)], false);
        let tf = TempFile::new("straddle_256k", &raw);
        let mut reader = CtfReader::open(&tf.path).unwrap();

        let mut ticks = Vec::new();
        let count = reader.read_day_ticks(19_900, &mut ticks).unwrap();
        assert_eq!(count, 1 + 262_127 + 2);
        assert_eq!(ticks[0].seq_in_sec, 0);
        assert_eq!(ticks[1500].seq_in_sec, 1500);
        assert_eq!(ticks[1500].seq_in_sec.min(999), 999);

        let straddled = &ticks[1 + 262_127];
        assert_eq!(straddled.unix_sec, base_ts + 5);
        assert_eq!(straddled.seq_in_sec, 0);
        assert!((straddled.bid - 1.10500).abs() < 1e-12);
        assert!((straddled.ask - 1.10525).abs() < 1e-12);

        let last = ticks.last().unwrap();
        assert_eq!(last.unix_sec, base_ts + 6);
        assert!((last.bid - 1.10501).abs() < 1e-12);
        assert!((last.ask - 1.10527).abs() < 1e-12);
    }

    #[test]
    fn test_ctf_rejects_corrupt_files() {
        let tf_trunc = TempFile::new("trunc", &[0u8; 100]);
        assert!(matches!(
            CtfReader::open(&tf_trunc.path),
            Err(CtfError::TruncatedHeader { .. })
        ));

        let bad_digits = build_ctf_bytes(100, 100, 7, &[], &[], false);
        let tf_digits = TempFile::new("digits", &bad_digits);
        assert!(matches!(
            CtfReader::open(&tf_digits.path),
            Err(CtfError::InvalidDigits(7))
        ));

        // Non-monotonic timestamp inside day
        let mut bad_ts_chunk = Vec::new();
        bad_ts_chunk.extend_from_slice(&encode_full_tick(1_700_000_100, 1000, 1010));
        bad_ts_chunk.extend_from_slice(&encode_full_tick(1_700_000_050, 1000, 1010));
        let bad_ts_raw = build_ctf_bytes(100, 100, 1, &[], &[(100, bad_ts_chunk)], false);
        let tf_ts = TempFile::new("nonmono", &bad_ts_raw);
        let mut reader = CtfReader::open(&tf_ts.path).unwrap();
        assert!(matches!(
            reader.read_day_ticks(100, &mut Vec::new()),
            Err(CtfError::NonMonotonicTimestamp { .. })
        ));
    }

    #[test]
    fn test_derive_symbol_from_path() {
        assert_eq!(derive_symbol_from_path(Path::new("sim_ticks_DJI30_2.ctf")), "DJI30");
        assert_eq!(derive_symbol_from_path(Path::new("sim_ticks_XAUUSD.ctf")), "XAUUSD");
        assert_eq!(derive_symbol_from_path(Path::new("sim_ticks_BTCUSD_part1.ctf")), "BTCUSD");
    }

    #[test]
    fn test_inspect_profile_exact_last_utc_sec() {
        let day = 20_000u32;
        let first_ts = day * 86_400 + 3_600; // 01:00:00
        let last_ts = day * 86_400 + 7_255; // 02:00:55 (far from 23:59:59)
        let mut chunk = Vec::new();
        chunk.extend_from_slice(&encode_full_tick(first_ts, 110_000, 110_020));
        chunk.extend_from_slice(&encode_full_tick(last_ts, 110_100, 110_120));
        let raw = build_ctf_bytes(day, day, 5, &[], &[(day, chunk)], false);
        let tf = TempFile::new("profile_last_ts", &raw);
        let mut reader = CtfReader::open(&tf.path).unwrap();
        let profile = reader.inspect_profile().unwrap();
        assert_eq!(profile.first_utc_sec, first_ts);
        assert_eq!(profile.last_utc_sec, last_ts);
    }

    #[test]
    #[ignore]
    fn test_real_ctf_archives_in_sample_folder() {
        let dir_str = std::env::var("MT5TD_SAMPLE_CTF_DIR")
            .expect("set MT5TD_SAMPLE_CTF_DIR to a directory containing sample .ctf files");
        let dir = Path::new(&dir_str);
        assert!(dir.exists(), "sample .ctf directory missing: {}", dir.display());

        let mut ctf_paths: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok().map(|de| de.path()))
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("ctf"))
            .collect();
        ctf_paths.sort();
        assert!(!ctf_paths.is_empty(), "expected sample .ctf files in {}", dir.display());

        let mut ticks = Vec::new();
        let mut total_files = 0usize;
        let mut total_days_checked = 0usize;
        let mut total_ticks_checked = 0usize;

        for path in ctf_paths {
            total_files += 1;
            let mut reader = CtfReader::open(&path)
                .unwrap_or_else(|e| panic!("failed to open {}: {}", path.display(), e));
            let hdr = reader.header().clone();
            assert!(hdr.start_day <= hdr.end_day);
            assert!(hdr.digits <= 6);

            // Sample first 15 days, middle 15 days, and last 15 days in [start_day..=end_day]
            let span = hdr.end_day - hdr.start_day + 1;
            let mut sample_days = Vec::new();
            for d in hdr.start_day..=(hdr.start_day + 14).min(hdr.end_day) {
                sample_days.push(d);
            }
            if span > 30 {
                let mid = hdr.start_day + span / 2;
                for d in mid.saturating_sub(7)..=(mid + 7).min(hdr.end_day) {
                    sample_days.push(d);
                }
            }
            for d in hdr.end_day.saturating_sub(14).max(hdr.start_day)..=hdr.end_day {
                sample_days.push(d);
            }
            sample_days.sort_unstable();
            sample_days.dedup();

            for d in sample_days {
                let n = reader.read_day_ticks(d, &mut ticks).unwrap_or_else(|e| {
                    panic!("failed reading {} day {}: {}", path.display(), d, e)
                });
                total_days_checked += 1;
                total_ticks_checked += n;
            }
        }

        assert!(total_files >= 1);
        assert!(total_days_checked > 0);
        assert!(total_ticks_checked > 0);
        println!(
            "Verified {} real .ctf files, {} sampled days, {} ticks decoded cleanly",
            total_files, total_days_checked, total_ticks_checked
        );
    }
}
