use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::lifecycle::{LogEntry, PluginState};
use crate::registry::InjectResolution;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginInspectorSnapshot {
    pub id: String,
    pub name: String,
    pub version: String,
    pub state: PluginState,
    pub css_only: bool,
    pub summary: Option<String>,
    pub usage_guide: Option<String>,
    pub license: Option<String>,
    pub repository: Option<String>,
    pub homepage: Option<String>,
    pub icon: Option<String>,
    pub cover: Option<String>,
    pub variants: Option<HashMap<String, Vec<String>>>,
    pub provides: Vec<String>,
    pub inject_status: Vec<InjectResolution>,
    pub permissions: Vec<String>,
    pub activation: Vec<String>,
    pub heap_bytes: u64,
    pub max_memory_bytes: u64,
    pub active_hooks: usize,
    pub active_effects: usize,
    pub last_exec_us: u64,
    pub last_error: Option<String>,
    pub logs: Vec<LogEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryGovernorSnapshot {
    pub total_plugin_heap_bytes: u64,
    pub budget_bytes: u64,
    pub pressure: String, // "Normal" | "TrimCaches" | "Throttle"
    pub per_plugin: Vec<PluginMemoryEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginMemoryEntry {
    pub id: String,
    pub heap_bytes: u64,
    pub limit_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReloadReport {
    pub plugin_id: String,
    pub duration_us: u64,
    pub state: PluginState,
}
