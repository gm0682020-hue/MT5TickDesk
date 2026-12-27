use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub mod canonical {
    pub const TICK_BATCH: &str = "tick.batch";
    pub const REPLAY_STATE: &str = "replay.state";
    pub const SESSION_RESTORE: &str = "session.restore";
    pub const HOTKEY_PRESSED: &str = "hotkey.pressed";
    pub const ON_BEFORE_CLOSE: &str = "onBeforeClose";
    pub const SESSION_COLLECT: &str = "session.collect";
    pub const EXPORT_COLLECT: &str = "export.collect";
    pub const BEFORE_SEEK: &str = "beforeSeek";
    pub const AFTER_SEEK: &str = "after.seek";
    pub const TIMEZONE_CHANGED: &str = "timezone.changed";
    pub const BEFORE_JUMP: &str = "before.jump";
    pub const AFTER_JUMP: &str = "after.jump";
    pub const HOTKEYS_CHANGED: &str = "hotkeys.changed";
    pub const WORKSPACE_SAVE_CHANGED: &str = "workspace.saveChanged";
    pub const DOCK_GEOMETRY_CHANGED: &str = "dock.geometryChanged";
    pub const JOURNAL_STATE_CHANGED: &str = "journal.stateChanged";
    // Chart & MT5 telemetry sockets
    pub const CHART_VIEWPORT_CHANGED: &str = "chart.viewportChanged";
    pub const CHART_POINTER_CLICK: &str = "chart.pointerClick";
    pub const CHART_POINTER_HOVER: &str = "chart.pointerHover";
    pub const CHART_OBJECT_DRAGGED: &str = "chart.objectDragged";
    pub const CHART_OBJECT_DELETED: &str = "chart.objectDeleted";
    pub const CHART_CLOSED: &str = "chart.closed";
    pub const CHART_TEMPLATE_APPLIED: &str = "chart.templateApplied";
    pub const SYMBOL_SPEC_UPDATED: &str = "symbol.specUpdated";
    pub const ACCOUNT_INFO_UPDATED: &str = "account.infoUpdated";
    pub const SCENE_ACTION: &str = "scene.action";
    pub const SCENE_TRANSFORM: &str = "scene.transform";
    // Simulated trading sockets (OrderSend = 0 in MT5 EA)
    pub const TRADE_BEFORE_OPEN: &str = "trade.beforeOpen";
    pub const TRADE_BEFORE_MODIFY: &str = "trade.beforeModify";
    pub const TRADE_BEFORE_CLOSE: &str = "trade.beforeClose";
    pub const TRADE_RISK_CALC: &str = "trade.riskCalc";
    pub const TRADE_OPENED: &str = "trade.opened";
    pub const TRADE_MODIFIED: &str = "trade.modified";
    pub const TRADE_CLOSED: &str = "trade.closed";
    // Snapshot contributor socket
    pub const SNAP_CAPTURE_META: &str = "snap.captureMeta";
    // Lifecycle, i18n, DI, and UI/session events
    pub const LANGUAGE_CHANGED: &str = "language.changed";
    pub const SESSION_DIRTY: &str = "session.dirty";
    pub const JOURNAL_CHANGED: &str = "journal.changed";
    pub const JOURNAL_COMMIT_TOAST: &str = "journal.commitToast";
    pub const SERVICE_REGISTERED: &str = "service.registered";
    pub const SERVICE_REMOVED: &str = "service.removed";
    pub const CHART_OPENED: &str = "chart.opened";
    pub const CHART_TF_CHANGED: &str = "chart.tfChanged";
    pub const SCENE_RESET: &str = "scene.reset";
    pub const PLUGIN_FAULTED: &str = "plugin.faulted";
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HookKind {
    Action,
    Filter,
    Intercept,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum InterceptOutcome {
    Continue,
    Cancel(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookEntry {
    pub hook_id: u64,
    pub plugin_id: String,
    pub kind: HookKind,
    pub name: String,
    pub priority: i32,
    pub callback_ref: u64,
}

#[derive(Debug, Default)]
pub struct HookRegistry {
    next_id: u64,
    entries: Vec<HookEntry>,
    by_plugin: HashMap<String, Vec<u64>>,
}

impl HookRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_action(
        &mut self,
        plugin_id: &str,
        event: &str,
        callback_ref: u64,
    ) -> u64 {
        self.insert(plugin_id, HookKind::Action, event, 10, callback_ref)
    }

    pub fn register_filter(
        &mut self,
        plugin_id: &str,
        hook: &str,
        priority: i32,
        callback_ref: u64,
    ) -> u64 {
        self.insert(plugin_id, HookKind::Filter, hook, priority, callback_ref)
    }

    pub fn register_intercept(
        &mut self,
        plugin_id: &str,
        guard: &str,
        callback_ref: u64,
    ) -> u64 {
        self.insert(plugin_id, HookKind::Intercept, guard, 10, callback_ref)
    }

    fn insert(
        &mut self,
        plugin_id: &str,
        kind: HookKind,
        name: &str,
        priority: i32,
        callback_ref: u64,
    ) -> u64 {
        self.next_id += 1;
        let hook_id = self.next_id;
        self.entries.push(HookEntry {
            hook_id,
            plugin_id: plugin_id.to_string(),
            kind,
            name: name.to_string(),
            priority,
            callback_ref,
        });
        self.by_plugin
            .entry(plugin_id.to_string())
            .or_default()
            .push(hook_id);
        hook_id
    }

    pub fn remove_hook(&mut self, hook_id: u64) -> bool {
        let prev_len = self.entries.len();
        self.entries.retain(|e| e.hook_id != hook_id);
        if self.entries.len() == prev_len {
            return false;
        }
        for ids in self.by_plugin.values_mut() {
            ids.retain(|&id| id != hook_id);
        }
        true
    }

    pub fn remove_plugin_hooks(&mut self, plugin_id: &str) -> usize {
        let Some(ids) = self.by_plugin.remove(plugin_id) else {
            return 0;
        };
        let count = ids.len();
        self.entries.retain(|e| e.plugin_id != plugin_id);
        count
    }

    pub fn actions_for(&self, event: &str) -> Vec<HookEntry> {
        let mut matched: Vec<HookEntry> = self
            .entries
            .iter()
            .filter(|e| e.kind == HookKind::Action && e.name == event)
            .cloned()
            .collect();
        matched.sort_by_key(|e| (e.priority, e.hook_id));
        matched
    }

    /// Returns filter handlers sorted by ascending priority, then registration order (`hook_id`).
    pub fn filters_for(&self, hook: &str) -> Vec<HookEntry> {
        let mut matched: Vec<HookEntry> = self
            .entries
            .iter()
            .filter(|e| e.kind == HookKind::Filter && e.name == hook)
            .cloned()
            .collect();
        matched.sort_by_key(|e| (e.priority, e.hook_id));
        matched
    }

    pub fn intercepts_for(&self, guard: &str) -> Vec<HookEntry> {
        let mut matched: Vec<HookEntry> = self
            .entries
            .iter()
            .filter(|e| e.kind == HookKind::Intercept && e.name == guard)
            .cloned()
            .collect();
        matched.sort_by_key(|e| (e.priority, e.hook_id));
        matched
    }

    pub fn active_count_for(&self, plugin_id: &str) -> usize {
        self.by_plugin.get(plugin_id).map_or(0, Vec::len)
    }

    pub fn total_hooks(&self) -> usize {
        self.entries.len()
    }
}
