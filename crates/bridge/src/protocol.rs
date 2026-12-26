//! Typed IPC command, event, and heartbeat envelopes matching `schema/ipc-*.schema.json`.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{BridgeError, Result};

/// Current IPC JSON envelope protocol version.
pub const IPC_PROTOCOL_VERSION: u32 = 1;

fn default_protocol() -> u32 {
    IPC_PROTOCOL_VERSION
}

fn empty_json_object() -> Value {
    json!({})
}

/// Supported actions sent from Rust Core/Shell to `CleanReplayBridge.mq5`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IpcAction {
    Ping,
    InitSymbol,
    ResetSymbol,
    LoadBatch,
    OpenChart,
    SetObject,
    DeleteObject,
    ClearNamespace,
    SetHotkeys,
    ExportDrawings,
    ImportDrawings,
    SaveTemplate,
    ApplyTemplate,
    CaptureScreenshot,
    Shutdown,
}

/// Command envelope written atomically to `Common/Files/CleanReplay/cmds/cmd_<seq>.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IpcCommand {
    #[serde(default = "default_protocol")]
    pub protocol: u32,
    pub seq: u64,
    pub ts_utc_ms: i64,
    pub action: IpcAction,
    #[serde(default = "empty_json_object")]
    pub payload: Value,
}

impl IpcCommand {
    /// Creates a new `IpcCommand` envelope with a raw JSON `Value` payload.
    pub fn new(seq: u64, ts_utc_ms: i64, action: IpcAction, payload: Value) -> Self {
        Self {
            protocol: IPC_PROTOCOL_VERSION,
            seq,
            ts_utc_ms,
            action,
            payload,
        }
    }

    /// Creates a new `IpcCommand` by serializing a typed payload struct.
    pub fn with_typed_payload<T: Serialize>(
        seq: u64,
        ts_utc_ms: i64,
        action: IpcAction,
        payload: &T,
    ) -> Result<Self> {
        Ok(Self {
            protocol: IPC_PROTOCOL_VERSION,
            seq,
            ts_utc_ms,
            action,
            payload: serde_json::to_value(payload)?,
        })
    }

    /// Validates envelope invariants before writing to the mailbox.
    pub fn validate(&self) -> Result<()> {
        if self.protocol != IPC_PROTOCOL_VERSION {
            return Err(BridgeError::InvalidProtocolVersion {
                expected: IPC_PROTOCOL_VERSION,
                actual: self.protocol,
            });
        }
        if self.seq == 0 {
            return Err(BridgeError::InvalidSeq(self.seq));
        }
        if !self.payload.is_object() {
            return Err(BridgeError::InvalidPayload(
                "command payload must be a JSON object".to_string(),
            ));
        }
        Ok(())
    }
}

/// Payload for `IpcAction::InitSymbol`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InitSymbolPayload {
    pub symbol: String,
    pub digits: u32,
    pub point: f64,
    pub tick_size: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spread_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

/// Payload for `IpcAction::ResetSymbol`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResetSymbolPayload {
    pub symbol: String,
}

/// Payload for `IpcAction::LoadBatch`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadBatchPayload {
    pub symbol: String,
    /// Path relative to `Common/Files/CleanReplay/`, e.g. `batches/batch_1.bin`.
    pub batch_file: String,
    pub seq: u64,
    pub bulk: bool,
}

/// Payload for `IpcAction::OpenChart`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenChartPayload {
    pub symbol: String,
    pub timeframe: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_opt: Option<String>,
}

/// Supported MT5 chart object types for `SetObjectPayload`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectType {
    Vline,
    Hline,
    Trend,
    Rect,
    Text,
    Label,
}

/// Line styles supported by `SetObjectPayload`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectStyle {
    Solid,
    Dash,
    Dot,
    Dashdot,
}

/// Payload for `IpcAction::SetObject` (`CR_PLG_<namespace>_<id>`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetObjectPayload {
    pub namespace: String,
    pub id: String,
    #[serde(rename = "type")]
    pub object_type: ObjectType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart_tf: Option<String>,
    pub time_chart_sec: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time2_chart_sec: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price2: Option<f64>,
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<ObjectStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selectable: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

impl SetObjectPayload {
    /// Returns the canonical namespaced MT5 object name (`CR_PLG_<namespace>_<id>`).
    pub fn mt5_object_name(&self) -> String {
        format!("CR_PLG_{}_{}", self.namespace, self.id)
    }

    /// Validates `namespace`, `id`, and `#RRGGBB` color string.
    pub fn validate(&self) -> Result<()> {
        validate_ident("namespace", &self.namespace)?;
        validate_ident("id", &self.id)?;
        if !is_hex_rgb(&self.color) {
            return Err(BridgeError::InvalidPayload(format!(
                "color '{}' must be #RRGGBB",
                self.color
            )));
        }
        Ok(())
    }
}

/// Payload for `IpcAction::DeleteObject`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteObjectPayload {
    pub namespace: String,
    pub id: String,
}

impl DeleteObjectPayload {
    /// Returns the canonical namespaced MT5 object name (`CR_PLG_<namespace>_<id>`).
    pub fn mt5_object_name(&self) -> String {
        format!("CR_PLG_{}_{}", self.namespace, self.id)
    }
}

/// Payload for `IpcAction::ClearNamespace`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClearNamespacePayload {
    pub namespace: String,
}

impl ClearNamespacePayload {
    /// Returns the canonical namespaced MT5 object prefix (`CR_PLG_<namespace>_`).
    pub fn mt5_prefix(&self) -> String {
        format!("CR_PLG_{}_", self.namespace)
    }
}

/// Single hotkey binding forwarded by `CleanReplayHelper.mq5` (`hotkeys.json` & `set_hotkeys`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyBinding {
    pub key: String,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(rename = "commandId")]
    pub command_id: String,
}

/// Payload for `IpcAction::SetHotkeys`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetHotkeysPayload {
    pub bindings: Vec<HotkeyBinding>,
}

/// Contents of `Common/Files/CleanReplay/hotkeys.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeysConfig {
    #[serde(default = "default_protocol")]
    pub protocol: u32,
    #[serde(default)]
    pub ts_utc_ms: i64,
    #[serde(default)]
    pub bindings: Vec<HotkeyBinding>,
}

impl HotkeysConfig {
    pub fn new(ts_utc_ms: i64, bindings: Vec<HotkeyBinding>) -> Self {
        Self {
            protocol: IPC_PROTOCOL_VERSION,
            ts_utc_ms,
            bindings,
        }
    }
}

/// Payload for `IpcAction::ExportDrawings`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportDrawingsPayload {
    pub dump_file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<u64>,
}

/// Payload for `IpcAction::ImportDrawings`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportDrawingsPayload {
    pub dump_file: String,
    #[serde(default)]
    pub replace_all: bool,
}

/// Payload for `IpcAction::SaveTemplate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveTemplatePayload {
    pub chart_id: i64,
    pub tpl_file: String,
}

/// Payload for `IpcAction::ApplyTemplate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyTemplatePayload {
    pub chart_id: i64,
    pub tpl_file: String,
}

/// Payload for `IpcAction::CaptureScreenshot`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureScreenshotPayload {
    pub chart_id: i64,
    pub out_file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}

/// Payload for `IpcAction::Shutdown`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ShutdownPayload {
    #[serde(default)]
    pub close_charts: bool,
}

/// Event kinds emitted by `CleanReplayBridge.mq5` (`evts/evt_<seq>.json`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IpcEventKind {
    Ack,
    Hotkey,
    Heartbeat,
    DrawingsReady,
    TemplateReady,
    ScreenshotReady,
    Error,
}

/// Event envelope written by MT5 to `Common/Files/CleanReplay/evts/evt_<seq>.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IpcEvent {
    #[serde(default = "default_protocol")]
    pub protocol: u32,
    pub seq: u64,
    #[serde(default)]
    pub ack_cmd_seq: u64,
    pub ts_utc_ms: i64,
    pub event: IpcEventKind,
    #[serde(default = "empty_json_object")]
    pub payload: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ea_instance_id: Option<i64>,
}

impl IpcEvent {
    /// Validates incoming event envelope invariants.
    pub fn validate(&self) -> Result<()> {
        if self.protocol != IPC_PROTOCOL_VERSION {
            return Err(BridgeError::InvalidProtocolVersion {
                expected: IPC_PROTOCOL_VERSION,
                actual: self.protocol,
            });
        }
        if self.seq == 0 {
            return Err(BridgeError::InvalidSeq(self.seq));
        }
        if !self.payload.is_object() {
            return Err(BridgeError::InvalidPayload(
                "event payload must be a JSON object".to_string(),
            ));
        }
        Ok(())
    }

    /// Attempts to decode `payload` as a [`HotkeyEventPayload`] when `event == IpcEventKind::Hotkey`.
    pub fn as_hotkey(&self) -> Result<Option<HotkeyEventPayload>> {
        if self.event != IpcEventKind::Hotkey {
            return Ok(None);
        }
        Ok(Some(serde_json::from_value(self.payload.clone())?))
    }

    /// Attempts to decode `payload` as an [`ErrorEventPayload`] when `event == IpcEventKind::Error`.
    pub fn as_error(&self) -> Result<Option<ErrorEventPayload>> {
        if self.event != IpcEventKind::Error {
            return Ok(None);
        }
        Ok(Some(serde_json::from_value(self.payload.clone())?))
    }
}

/// Typed payload for `IpcEventKind::Hotkey`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyEventPayload {
    pub key: String,
    #[serde(default)]
    pub vk: u32,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub chart_id: i64,
    #[serde(default, rename = "commandId")]
    pub command_id: String,
}

/// Typed payload for `IpcEventKind::Error`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorEventPayload {
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub err_code: i32,
    #[serde(default)]
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch_seq: Option<u64>,
}

/// Heartbeat snapshot written periodically by `CleanReplayBridge.mq5` to `state.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeHeartbeat {
    #[serde(default = "default_protocol")]
    pub protocol: u32,
    pub ts_utc_ms: i64,
    #[serde(default)]
    pub symbol: Option<String>,
    #[serde(default)]
    pub chart_ids: Vec<i64>,
    #[serde(default)]
    pub last_time_msc: i64,
    #[serde(default)]
    pub m1_bars: u64,
    #[serde(default)]
    pub active_timer_ms: u32,
    #[serde(default)]
    pub active_mode: Option<String>,
    #[serde(default)]
    pub build: Option<u32>,
    #[serde(default)]
    pub ea_instance_id: Option<i64>,
    #[serde(default)]
    pub last_cmd_seq: Option<u64>,
    #[serde(default)]
    pub last_evt_seq: Option<u64>,
}

fn validate_ident(field: &str, value: &str) -> Result<()> {
    if value.is_empty() || value.len() > 64 {
        return Err(BridgeError::InvalidPayload(format!(
            "{field} length must be 1..=64"
        )));
    }
    if !value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
    {
        return Err(BridgeError::InvalidPayload(format!(
            "{field} contains unsupported characters: {value}"
        )));
    }
    Ok(())
}

fn is_hex_rgb(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_object_and_hotkeys_match_spec_json_contract() {
        let obj = SetObjectPayload {
            namespace: "target-markers".to_string(),
            id: "1430".to_string(),
            object_type: ObjectType::Vline,
            chart_tf: Some("M5".to_string()),
            time_chart_sec: 1_739_543_400,
            price: None,
            time2_chart_sec: None,
            price2: None,
            color: "#B45309".to_string(),
            style: Some(ObjectStyle::Dash),
            width: Some(1),
            hidden: Some(true),
            selectable: Some(false),
            back: Some(true),
            text: Some("Target 14:30".to_string()),
        };
        obj.validate().expect("valid SetObjectPayload");
        assert_eq!(obj.mt5_object_name(), "CR_PLG_target-markers_1430");

        let cmd = IpcCommand::with_typed_payload(7, 1_739_541_600_000, IpcAction::SetObject, &obj)
            .expect("serialize SetObject");
        cmd.validate().expect("valid command");

        let json_str = serde_json::to_string(&cmd).expect("to_string");
        let parsed: Value = serde_json::from_str(&json_str).expect("parse back");
        assert_eq!(parsed["protocol"], 1);
        assert_eq!(parsed["seq"], 7);
        assert_eq!(parsed["action"], "set_object");
        assert_eq!(parsed["payload"]["type"], "vline");
        assert_eq!(parsed["payload"]["namespace"], "target-markers");
        assert_eq!(parsed["payload"]["color"], "#B45309");

        let hotkeys = HotkeysConfig::new(
            1_739_541_600_000,
            vec![HotkeyBinding {
                key: "Space".to_string(),
                ctrl: false,
                shift: false,
                alt: false,
                command_id: "replay.toggle".to_string(),
            }],
        );
        let hk_val = serde_json::to_value(&hotkeys).expect("hotkeys to_value");
        assert_eq!(hk_val["bindings"][0]["commandId"], "replay.toggle");
        assert_eq!(hk_val["bindings"][0]["key"], "Space");
    }

    #[test]
    fn ipc_event_and_heartbeat_roundtrip() {
        let raw_evt = r#"{
            "protocol": 1,
            "seq": 42,
            "ack_cmd_seq": 41,
            "ts_utc_ms": 1739541600123,
            "event": "hotkey",
            "payload": {
                "key": "Space",
                "vk": 32,
                "ctrl": false,
                "shift": false,
                "alt": false,
                "chart_id": 123456789,
                "commandId": "replay.toggle"
            }
        }"#;
        let evt: IpcEvent = serde_json::from_str(raw_evt).expect("parse IpcEvent");
        evt.validate().expect("valid event");
        assert_eq!(evt.event, IpcEventKind::Hotkey);
        let hk = evt.as_hotkey().expect("decode hotkey").expect("some");
        assert_eq!(hk.command_id, "replay.toggle");
        assert_eq!(hk.vk, 32);

        let raw_hb = r#"{
            "protocol": 1,
            "ts_utc_ms": 1739541600500,
            "symbol": "RPL_XAUUSD",
            "chart_ids": [1001, 1002],
            "last_time_msc": 1739541600250,
            "m1_bars": 20,
            "active_timer_ms": 16,
            "active_mode": "playing",
            "build": 6410
        }"#;
        let hb: BridgeHeartbeat = serde_json::from_str(raw_hb).expect("parse heartbeat");
        assert_eq!(hb.symbol.as_deref(), Some("RPL_XAUUSD"));
        assert_eq!(hb.chart_ids, vec![1001, 1002]);
        assert_eq!(hb.active_timer_ms, 16);
        assert_eq!(hb.build, Some(6410));
    }

    #[test]
    fn rejects_invalid_color_and_zero_seq() {
        let bad_obj = SetObjectPayload {
            namespace: "target-markers".to_string(),
            id: "bad".to_string(),
            object_type: ObjectType::Hline,
            chart_tf: None,
            time_chart_sec: 0,
            price: Some(2000.0),
            time2_chart_sec: None,
            price2: None,
            color: "red".to_string(),
            style: None,
            width: None,
            hidden: None,
            selectable: None,
            back: None,
            text: None,
        };
        assert!(bad_obj.validate().is_err());

        let bad_cmd = IpcCommand::new(0, 1000, IpcAction::Ping, json!({}));
        assert!(matches!(bad_cmd.validate(), Err(BridgeError::InvalidSeq(0))));
    }

    #[test]
    fn all_ipc_actions_and_event_kinds_serialize_consistently() {
        let actions = [
            (IpcAction::Ping, "\"ping\""),
            (IpcAction::InitSymbol, "\"init_symbol\""),
            (IpcAction::ResetSymbol, "\"reset_symbol\""),
            (IpcAction::LoadBatch, "\"load_batch\""),
            (IpcAction::OpenChart, "\"open_chart\""),
            (IpcAction::SetObject, "\"set_object\""),
            (IpcAction::DeleteObject, "\"delete_object\""),
            (IpcAction::ClearNamespace, "\"clear_namespace\""),
            (IpcAction::SetHotkeys, "\"set_hotkeys\""),
            (IpcAction::ExportDrawings, "\"export_drawings\""),
            (IpcAction::ImportDrawings, "\"import_drawings\""),
            (IpcAction::SaveTemplate, "\"save_template\""),
            (IpcAction::ApplyTemplate, "\"apply_template\""),
            (IpcAction::CaptureScreenshot, "\"capture_screenshot\""),
            (IpcAction::Shutdown, "\"shutdown\""),
        ];
        for (action, expected) in actions {
            assert_eq!(serde_json::to_string(&action).unwrap(), expected);
        }

        let kinds = [
            (IpcEventKind::Ack, "\"ack\""),
            (IpcEventKind::Hotkey, "\"hotkey\""),
            (IpcEventKind::Heartbeat, "\"heartbeat\""),
            (IpcEventKind::DrawingsReady, "\"drawings_ready\""),
            (IpcEventKind::TemplateReady, "\"template_ready\""),
            (IpcEventKind::ScreenshotReady, "\"screenshot_ready\""),
            (IpcEventKind::Error, "\"error\""),
        ];
        for (kind, expected) in kinds {
            assert_eq!(serde_json::to_string(&kind).unwrap(), expected);
        }
    }
}
