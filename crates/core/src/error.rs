use std::fmt;
use std::io;

#[derive(Debug)]
pub enum CtfError {
    TruncatedHeader { actual: u64, expected_min: u64 },
    InvalidDayBounds { start_day: u32, end_day: u32, requested: Option<u32> },
    InvalidDigits(u32),
    OffsetOutOfRange { day: u32, offset: u64, file_len: u64 },
    CorruptChunk { day: u32, offset: u64, reason: &'static str },
    NonMonotonicTimestamp { day: u32, prev_ts: u32, ts: u32 },
    Io(io::Error),
}

impl fmt::Display for CtfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CtfError::TruncatedHeader { actual, expected_min } => {
                write!(f, "truncated .ctf file: {actual} bytes (expected at least {expected_min})")
            }
            CtfError::InvalidDayBounds { start_day, end_day, requested } => match requested {
                Some(day) => write!(f, "day {day} outside valid .ctf bounds [{start_day}..={end_day}]"),
                None => write!(f, "invalid .ctf day bounds: start_day={start_day}, end_day={end_day}"),
            },
            CtfError::InvalidDigits(d) => write!(f, "invalid .ctf digits: {d} (expected <= 6)"),
            CtfError::OffsetOutOfRange { day, offset, file_len } => {
                write!(f, "offset {offset} for day {day} out of range (file_len={file_len})")
            }
            CtfError::CorruptChunk { day, offset, reason } => {
                write!(f, "corrupt .ctf chunk at day {day} byte {offset}: {reason}")
            }
            CtfError::NonMonotonicTimestamp { day, prev_ts, ts } => {
                write!(f, "non-monotonic timestamp on day {day}: {ts} < {prev_ts}")
            }
            CtfError::Io(err) => write!(f, "I/O error reading .ctf: {err}"),
        }
    }
}

impl std::error::Error for CtfError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            CtfError::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<io::Error> for CtfError {
    fn from(value: io::Error) -> Self {
        CtfError::Io(value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TzError {
    InvalidOffset(i16),
    InvalidTimeOfDay(String),
    UnknownIanaZone(String),
    InvalidTimestamp(i64),
}

impl fmt::Display for TzError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TzError::InvalidOffset(min) => {
                write!(f, "custom offset {min} min out of valid range [-720..=840]")
            }
            TzError::InvalidTimeOfDay(s) => write!(f, "invalid time of day: {s}"),
            TzError::UnknownIanaZone(z) => write!(f, "unknown IANA timezone: {z}"),
            TzError::InvalidTimestamp(ts) => write!(f, "invalid epoch timestamp: {ts}"),
        }
    }
}

impl std::error::Error for TzError {}

#[derive(Debug)]
pub enum SeamError {
    InvalidToken(String),
    PathTraversal(String),
    NotFound(String),
    InvalidPlan(String),
    BridgeError(String),
    Ctf(CtfError),
    Io(io::Error),
}

impl fmt::Display for SeamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SeamError::InvalidToken(t) => write!(f, "invalid capability token: {t}"),
            SeamError::PathTraversal(p) => write!(f, "rejected unsafe relative path: {p}"),
            SeamError::NotFound(m) => write!(f, "resource not found: {m}"),
            SeamError::InvalidPlan(m) => write!(f, "invalid provider plan: {m}"),
            SeamError::BridgeError(m) => write!(f, "bridge seam error: {m}"),
            SeamError::Ctf(e) => write!(f, "ctf error: {e}"),
            SeamError::Io(e) => write!(f, "I/O error: {e}"),
        }
    }
}

impl std::error::Error for SeamError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SeamError::Ctf(e) => Some(e),
            SeamError::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<CtfError> for SeamError {
    fn from(value: CtfError) -> Self {
        SeamError::Ctf(value)
    }
}

impl From<io::Error> for SeamError {
    fn from(value: io::Error) -> Self {
        SeamError::Io(value)
    }
}

#[derive(Debug)]
pub enum ReplayError {
    NoDataLoaded,
    BridgeDisconnected,
    Halted(String),
    InvalidSpeed(f64),
    InvalidSpeedRange {
        speed: f64,
        min: f64,
        max: f64,
        mode: &'static str,
    },
    InvalidTimeframe(u32),
    InvalidCursor(String),
    SeekOutOfRange(i64),
    Seam(SeamError),
    Tz(TzError),
}

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReplayError::NoDataLoaded => write!(f, "no tick data source loaded"),
            ReplayError::BridgeDisconnected => write!(f, "MT5 bridge disconnected"),
            ReplayError::Halted(reason) => write!(f, "replay halted pending recovery: {reason}"),
            ReplayError::InvalidSpeed(s) => write!(f, "invalid replay speed: {s} (expected 0.25..=500.0)"),
            ReplayError::InvalidSpeedRange { speed, min, max, mode } => {
                write!(f, "invalid replay speed for {mode} mode: {speed} (expected {min}..={max})")
            }
            ReplayError::InvalidTimeframe(tf) => write!(f, "invalid timeframe seconds: {tf}"),
            ReplayError::InvalidCursor(m) => write!(f, "invalid replay cursor: {m}"),
            ReplayError::SeekOutOfRange(ts) => write!(f, "seek timestamp {ts} out of data range"),
            ReplayError::Seam(e) => write!(f, "seam error: {e}"),
            ReplayError::Tz(e) => write!(f, "timezone error: {e}"),
        }
    }
}

impl std::error::Error for ReplayError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ReplayError::Seam(e) => Some(e),
            ReplayError::Tz(e) => Some(e),
            _ => None,
        }
    }
}

impl From<SeamError> for ReplayError {
    fn from(value: SeamError) -> Self {
        ReplayError::Seam(value)
    }
}

impl From<TzError> for ReplayError {
    fn from(value: TzError) -> Self {
        ReplayError::Tz(value)
    }
}

#[derive(Debug)]
pub enum CoreError {
    Ctf(CtfError),
    Tz(TzError),
    Seam(SeamError),
    Replay(ReplayError),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreError::Ctf(e) => write!(f, "{e}"),
            CoreError::Tz(e) => write!(f, "{e}"),
            CoreError::Seam(e) => write!(f, "{e}"),
            CoreError::Replay(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for CoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            CoreError::Ctf(e) => Some(e),
            CoreError::Tz(e) => Some(e),
            CoreError::Seam(e) => Some(e),
            CoreError::Replay(e) => Some(e),
        }
    }
}

impl From<CtfError> for CoreError {
    fn from(value: CtfError) -> Self {
        CoreError::Ctf(value)
    }
}

impl From<TzError> for CoreError {
    fn from(value: TzError) -> Self {
        CoreError::Tz(value)
    }
}

impl From<SeamError> for CoreError {
    fn from(value: SeamError) -> Self {
        CoreError::Seam(value)
    }
}

impl From<ReplayError> for CoreError {
    fn from(value: ReplayError) -> Self {
        CoreError::Replay(value)
    }
}
