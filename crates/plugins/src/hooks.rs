use crate::manifest::{Permission, PluginManifest, ServiceToken};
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

/// Single source of truth listing every `canonical::*` event constant.
/// Automated tests verify this list stays synchronized with `emit_policy`.
pub const ALL_CANONICAL_EVENTS: &[&str] = &[
    canonical::TICK_BATCH,
    canonical::REPLAY_STATE,
    canonical::SESSION_RESTORE,
    canonical::HOTKEY_PRESSED,
    canonical::ON_BEFORE_CLOSE,
    canonical::SESSION_COLLECT,
    canonical::EXPORT_COLLECT,
    canonical::BEFORE_SEEK,
    canonical::AFTER_SEEK,
    canonical::TIMEZONE_CHANGED,
    canonical::BEFORE_JUMP,
    canonical::AFTER_JUMP,
    canonical::HOTKEYS_CHANGED,
    canonical::WORKSPACE_SAVE_CHANGED,
    canonical::DOCK_GEOMETRY_CHANGED,
    canonical::JOURNAL_STATE_CHANGED,
    canonical::CHART_VIEWPORT_CHANGED,
    canonical::CHART_POINTER_CLICK,
    canonical::CHART_POINTER_HOVER,
    canonical::CHART_OBJECT_DRAGGED,
    canonical::CHART_OBJECT_DELETED,
    canonical::CHART_CLOSED,
    canonical::CHART_TEMPLATE_APPLIED,
    canonical::SYMBOL_SPEC_UPDATED,
    canonical::ACCOUNT_INFO_UPDATED,
    canonical::SCENE_ACTION,
    canonical::SCENE_TRANSFORM,
    canonical::TRADE_BEFORE_OPEN,
    canonical::TRADE_BEFORE_MODIFY,
    canonical::TRADE_BEFORE_CLOSE,
    canonical::TRADE_RISK_CALC,
    canonical::TRADE_OPENED,
    canonical::TRADE_MODIFIED,
    canonical::TRADE_CLOSED,
    canonical::SNAP_CAPTURE_META,
    canonical::LANGUAGE_CHANGED,
    canonical::SESSION_DIRTY,
    canonical::JOURNAL_CHANGED,
    canonical::JOURNAL_COMMIT_TOAST,
    canonical::SERVICE_REGISTERED,
    canonical::SERVICE_REMOVED,
    canonical::CHART_OPENED,
    canonical::CHART_TF_CHANGED,
    canonical::SCENE_RESET,
    canonical::PLUGIN_FAULTED,
];

/// Authorization policy governing JS `ctx.emit(event, payload)` for canonical events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmitPolicy {
    /// Strictly reserved for the Rust host kernel (or filter/intercept APIs).
    HostOnly,
    /// Only the plugin providing the named exact versioned service (`manifest.provides`).
    RequiresService(&'static str),
    /// Only a plugin holding the specified permission.
    RequiresPermission(Permission),
    /// Only the plugin providing the exact versioned service AND holding the permission.
    RequiresServiceAndPermission(&'static str, Permission),
    /// Only a plugin providing one of the listed exact services OR holding the permission.
    RequiresAnyServiceOrPermission(&'static [&'static str], Permission),
}

const SESSION_DIRTY_SERVICES: &[&str] = &["session.manager@1", "journal@1", "trader@1"];

/// Returns the `ctx.emit` authorization policy for a canonical event, or `None` for
/// plugin-defined custom events.
pub fn emit_policy(event: &str) -> Option<EmitPolicy> {
    match event {
        // Host-only replay, lifecycle, filter, intercept, chart, telemetry, and kernel events
        canonical::TICK_BATCH
        | canonical::REPLAY_STATE
        | canonical::HOTKEY_PRESSED
        | canonical::ON_BEFORE_CLOSE
        | canonical::SESSION_COLLECT
        | canonical::EXPORT_COLLECT
        | canonical::BEFORE_SEEK
        | canonical::AFTER_SEEK
        | canonical::WORKSPACE_SAVE_CHANGED
        | canonical::DOCK_GEOMETRY_CHANGED
        | canonical::CHART_VIEWPORT_CHANGED
        | canonical::CHART_POINTER_CLICK
        | canonical::CHART_POINTER_HOVER
        | canonical::CHART_OBJECT_DRAGGED
        | canonical::CHART_OBJECT_DELETED
        | canonical::CHART_OPENED
        | canonical::CHART_CLOSED
        | canonical::CHART_TF_CHANGED
        | canonical::CHART_TEMPLATE_APPLIED
        | canonical::SYMBOL_SPEC_UPDATED
        | canonical::ACCOUNT_INFO_UPDATED
        | canonical::SCENE_ACTION
        | canonical::SCENE_TRANSFORM
        | canonical::SCENE_RESET
        | canonical::TRADE_RISK_CALC
        | canonical::LANGUAGE_CHANGED
        | canonical::SERVICE_REGISTERED
        | canonical::SERVICE_REMOVED
        | canonical::PLUGIN_FAULTED => Some(EmitPolicy::HostOnly),

        // Domain events owned by official/versioned service providers (exact token prevents @99 spoofing)
        canonical::SESSION_RESTORE => Some(EmitPolicy::RequiresService("session.manager@1")),
        canonical::TIMEZONE_CHANGED => Some(EmitPolicy::RequiresService("time.projector@1")),
        canonical::JOURNAL_STATE_CHANGED
        | canonical::JOURNAL_CHANGED
        | canonical::JOURNAL_COMMIT_TOAST => Some(EmitPolicy::RequiresService("journal@1")),
        canonical::TRADE_BEFORE_OPEN
        | canonical::TRADE_BEFORE_MODIFY
        | canonical::TRADE_BEFORE_CLOSE
        | canonical::TRADE_OPENED
        | canonical::TRADE_MODIFIED
        | canonical::TRADE_CLOSED => {
            Some(EmitPolicy::RequiresServiceAndPermission("trader@1", Permission::TradeSim))
        }
        canonical::SNAP_CAPTURE_META => {
            Some(EmitPolicy::RequiresServiceAndPermission("snap@1", Permission::ChartSnap))
        }
        canonical::SESSION_DIRTY => Some(EmitPolicy::RequiresAnyServiceOrPermission(
            SESSION_DIRTY_SERVICES,
            Permission::JournalWrite,
        )),

        // Permission-gated domain events (no dedicated service token)
        canonical::BEFORE_JUMP | canonical::AFTER_JUMP => {
            Some(EmitPolicy::RequiresPermission(Permission::ReplayControl))
        }
        canonical::HOTKEYS_CHANGED => {
            Some(EmitPolicy::RequiresPermission(Permission::HotkeyRegister))
        }

        _ => None,
    }
}

fn manifest_provides_exact(manifest: &PluginManifest, token: &str) -> bool {
    manifest
        .provides
        .iter()
        .any(|p| ServiceToken::parse(p).is_ok_and(|t| t.canonical() == token))
}

/// Validates whether a plugin with `manifest` may call `ctx.emit(event, ...)`.
pub fn check_plugin_emit_allowed(event: &str, manifest: &PluginManifest) -> Result<(), String> {
    let Some(policy) = emit_policy(event) else {
        return Ok(());
    };
    match policy {
        EmitPolicy::HostOnly => Err(format!("emit reserved host event '{event}'")),
        EmitPolicy::RequiresService(svc) => {
            if manifest_provides_exact(manifest, svc) {
                Ok(())
            } else {
                Err(format!(
                    "emit reserved event '{event}' (requires provides '{svc}')"
                ))
            }
        }
        EmitPolicy::RequiresPermission(perm) => {
            if manifest.has_permission(perm) {
                Ok(())
            } else {
                Err(format!(
                    "emit reserved event '{event}' (requires permission '{}')",
                    perm.as_str()
                ))
            }
        }
        EmitPolicy::RequiresServiceAndPermission(svc, perm) => {
            if manifest_provides_exact(manifest, svc) && manifest.has_permission(perm) {
                Ok(())
            } else {
                Err(format!(
                    "emit reserved event '{event}' (requires provides '{svc}' and permission '{}')",
                    perm.as_str()
                ))
            }
        }
        EmitPolicy::RequiresAnyServiceOrPermission(svcs, perm) => {
            if manifest.has_permission(perm)
                || svcs.iter().any(|svc| manifest_provides_exact(manifest, svc))
            {
                Ok(())
            } else {
                Err(format!(
                    "emit reserved event '{event}' (requires one of {:?} or permission '{}')",
                    svcs,
                    perm.as_str()
                ))
            }
        }
    }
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
