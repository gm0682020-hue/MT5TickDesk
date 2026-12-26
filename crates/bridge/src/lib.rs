//! CleanReplay Cross-Platform MT5 Wire Codec & Numbered Atomic Mailbox.
//!
//! Implements:
//! - Exact `60`-byte packed `MqlTick` wire serialization (`tick`) verified against MT5 build 6410
//! - `CRTB` v1 binary tick-batch framing with IEEE CRC-32 integrity checks (`tick`)
//! - Typed JSON command/event envelopes matching `ipc-message` & `ipc-event` schemas (`protocol`)
//! - Race-free numbered `cmds/` & `evts/` file mailbox with atomic UTF-8 writes and 2s heartbeat watchdog (`mailbox`)

use std::fmt;
use std::io;

pub mod mailbox;
pub mod protocol;
pub mod tick;

pub use mailbox::{
    discover_common_files_candidates, discover_common_files_path, BridgeStatus, Mailbox,
    DEFAULT_WATCHDOG_DISCONNECT_MS, DEFAULT_WATCHDOG_STALE_MS,
};
pub use protocol::{
    mt5_plugin_namespace_prefix, mt5_plugin_object_name, AccountInfoPayload, ApplyTemplatePayload,
    BridgeHeartbeat, CaptureScreenshotPayload, ChartLifecyclePayload, ChartViewportPayload,
    ClearNamespacePayload, DeleteObjectPayload, ErrorEventPayload, ExportDrawingsPayload,
    HotkeyBinding, HotkeyEventPayload, HotkeysConfig, ImportDrawingsPayload, InitSymbolPayload,
    IpcAction, IpcCommand, IpcEvent, IpcEventKind, LoadBatchPayload, ObjectChangedPayload,
    ObjectStyle, ObjectType, OpenChartPayload, PointerEventPayload, ResetSymbolPayload,
    SaveTemplatePayload, SetHotkeysPayload, SetObjectPayload, SetScenePayload, ShutdownPayload,
    SymbolSpecPayload, UploadSpritePayload, IPC_PROTOCOL_VERSION, MT5_MAX_OBJECT_NAME_LEN,
};
pub use tick::{
    crc32_ieee, decode_batch, encode_batch, RawMqlTickWire, CRTB_HEADER_SIZE, CRTB_MAGIC,
    CRTB_VERSION, TICK_FLAG_ASK, TICK_FLAG_BID, TICK_FLAG_BUY, TICK_FLAG_LAST, TICK_FLAG_SELL,
    TICK_FLAG_VOLUME, TICK_WIRE_SIZE,
};

/// Result alias for `cleanreplay-bridge`.
pub type Result<T> = std::result::Result<T, BridgeError>;

/// Errors returned by `cleanreplay-bridge` wire codec and mailbox operations.
#[derive(Debug)]
pub enum BridgeError {
    Io(io::Error),
    Json(serde_json::Error),
    InvalidBatchHeader(&'static str),
    BatchVersionMismatch { expected: u32, actual: u32 },
    BatchSizeMismatch { expected: usize, actual: usize },
    BatchCrcMismatch { expected: u32, actual: u32 },
    BatchTooLarge(usize),
    InvalidProtocolVersion { expected: u32, actual: u32 },
    InvalidPayload(String),
    InvalidSeq(u64),
    InvalidPath(String),
    CommonFilesNotFound,
}

impl fmt::Display for BridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "mailbox I/O error: {err}"),
            Self::Json(err) => write!(f, "IPC JSON error: {err}"),
            Self::InvalidBatchHeader(msg) => write!(f, "invalid CRTB batch header: {msg}"),
            Self::BatchVersionMismatch { expected, actual } => {
                write!(f, "CRTB version mismatch: expected {expected}, got {actual}")
            }
            Self::BatchSizeMismatch { expected, actual } => {
                write!(
                    f,
                    "CRTB payload size mismatch: expected {expected} bytes, got {actual} bytes"
                )
            }
            Self::BatchCrcMismatch { expected, actual } => {
                write!(
                    f,
                    "CRTB CRC-32 mismatch: expected 0x{expected:08X}, got 0x{actual:08X}"
                )
            }
            Self::BatchTooLarge(count) => write!(f, "tick batch count exceeds u32::MAX: {count}"),
            Self::InvalidProtocolVersion { expected, actual } => {
                write!(
                    f,
                    "IPC protocol version mismatch: expected {expected}, got {actual}"
                )
            }
            Self::InvalidPayload(msg) => write!(f, "invalid IPC payload: {msg}"),
            Self::InvalidSeq(seq) => write!(f, "invalid IPC sequence number: {seq}"),
            Self::InvalidPath(msg) => write!(f, "invalid mailbox path: {msg}"),
            Self::CommonFilesNotFound => {
                write!(f, "MT5 Common/Files directory could not be discovered")
            }
        }
    }
}

impl std::error::Error for BridgeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Json(err) => Some(err),
            _ => None,
        }
    }
}

impl From<io::Error> for BridgeError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<serde_json::Error> for BridgeError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}
