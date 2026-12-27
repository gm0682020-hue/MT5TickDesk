use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PluginState {
    Discovered,
    Validated,
    Invalid,
    Registered,
    Activating,
    Active,
    Suspending,
    Faulted,
}

impl PluginState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Discovered => "Discovered",
            Self::Validated => "Validated",
            Self::Invalid => "Invalid",
            Self::Registered => "Registered",
            Self::Activating => "Activating",
            Self::Active => "Active",
            Self::Suspending => "Suspending",
            Self::Faulted => "Faulted",
        }
    }
}

pub enum DisposerAction {
    JsEffect { effect_id: u64 },
    Timer { timer_id: u64 },
    Hook { hook_id: u64 },
    UiWidget { widget_id: String },
    Service { service_name: String },
    Command { command_id: String },
    Custom(Box<dyn FnOnce() + Send + Sync>),
}

/// Per-plugin LIFO stack of cleanup actions executed on unload, reload, or fault teardown.
#[derive(Default)]
pub struct EffectStack {
    entries: Vec<DisposerAction>,
}

impl std::fmt::Debug for EffectStack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EffectStack")
            .field("len", &self.entries.len())
            .finish()
    }
}

impl EffectStack {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, action: DisposerAction) {
        self.entries.push(action);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Removes a completed/cancelled timer entry so EffectStack never grows unboundedly.
    pub fn remove_timer(&mut self, timer_id: u64) {
        self.entries.retain(|a| !matches!(a, DisposerAction::Timer { timer_id: t } if *t == timer_id));
    }

    pub fn remove_hook(&mut self, hook_id: u64) {
        self.entries.retain(|a| !matches!(a, DisposerAction::Hook { hook_id: h } if *h == hook_id));
    }

    pub fn remove_service(&mut self, service_name: &str) {
        self.entries.retain(|a| !matches!(a, DisposerAction::Service { service_name: s } if s == service_name));
    }

    pub fn has_command(&self, command_id: &str) -> bool {
        self.entries.iter().any(|e| matches!(e, DisposerAction::Command { command_id: c } if c == command_id))
    }

    /// Pops all disposers in exact LIFO order (last registered runs first).
    pub fn drain_lifo(&mut self) -> Vec<DisposerAction> {
        let mut out = Vec::with_capacity(self.entries.len());
        while let Some(item) = self.entries.pop() {
            out.push(item);
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct TrackedTimer {
    pub timer_id: u64,
    pub plugin_id: String,
    pub callback_ref: u64,
    pub delay_ms: u64,
    pub interval: bool,
    pub next_fire_ms: u64,
}

#[derive(Debug, Default)]
pub struct TimerRegistry {
    next_id: u64,
    timers: HashMap<u64, TrackedTimer>,
    by_plugin: HashMap<String, Vec<u64>>,
}

impl TimerRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn schedule(
        &mut self,
        plugin_id: &str,
        callback_ref: u64,
        delay_ms: u64,
        interval: bool,
        now_ms: u64,
    ) -> u64 {
        self.next_id += 1;
        let timer_id = self.next_id;
        let timer = TrackedTimer {
            timer_id,
            plugin_id: plugin_id.to_string(),
            callback_ref,
            delay_ms: delay_ms.max(1),
            interval,
            next_fire_ms: now_ms.saturating_add(delay_ms.max(1)),
        };
        self.timers.insert(timer_id, timer);
        self.by_plugin
            .entry(plugin_id.to_string())
            .or_default()
            .push(timer_id);
        timer_id
    }

    pub fn cancel(&mut self, plugin_id: &str, timer_id: u64) -> Option<u64> {
        let remove = self
            .timers
            .get(&timer_id)
            .is_some_and(|t| t.plugin_id == plugin_id);
        if !remove {
            return None;
        }
        let timer = self.timers.remove(&timer_id)?;
        if let Some(ids) = self.by_plugin.get_mut(plugin_id) {
            ids.retain(|&id| id != timer_id);
        }
        Some(timer.callback_ref)
    }

    pub fn remove_plugin_timers(&mut self, plugin_id: &str) -> Vec<u64> {
        let Some(ids) = self.by_plugin.remove(plugin_id) else {
            return Vec::new();
        };
        let mut refs = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(t) = self.timers.remove(&id) {
                refs.push(t.callback_ref);
            }
        }
        refs
    }

    /// Collects all due timers at `now_ms`, rescheduling intervals and removing one-shots.
    pub fn collect_due(&mut self, now_ms: u64) -> Vec<TrackedTimer> {
        let mut due_ids: Vec<u64> = self
            .timers
            .values()
            .filter(|t| t.next_fire_ms <= now_ms)
            .map(|t| t.timer_id)
            .collect();
        due_ids.sort_unstable();

        let mut due = Vec::with_capacity(due_ids.len());
        for id in due_ids {
            if let Some(mut timer) = self.timers.remove(&id) {
                due.push(timer.clone());
                if timer.interval {
                    timer.next_fire_ms = now_ms.saturating_add(timer.delay_ms);
                    self.timers.insert(id, timer);
                } else if let Some(ids) = self.by_plugin.get_mut(&timer.plugin_id) {
                    ids.retain(|&x| x != id);
                }
            }
        }
        due
    }

    pub fn active_count_for(&self, plugin_id: &str) -> usize {
        self.by_plugin.get(plugin_id).map_or(0, Vec::len)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub level: String,
    pub message: String,
    pub ts_ms: u64,
}

#[derive(Debug)]
pub struct PluginLifecycleRecord {
    pub state: PluginState,
    pub effects: EffectStack,
    pub ui_widgets: Vec<String>,
    pub commands: Vec<String>,
    pub last_exec_us: u64,
    pub last_error: Option<String>,
    pub logs: VecDeque<LogEntry>,
    pub state_history: Vec<PluginState>,
}

impl Default for PluginLifecycleRecord {
    fn default() -> Self {
        Self {
            state: PluginState::Registered,
            effects: EffectStack::new(),
            ui_widgets: Vec::new(),
            commands: Vec::new(),
            last_exec_us: 0,
            last_error: None,
            logs: VecDeque::new(),
            state_history: vec![PluginState::Registered],
        }
    }
}

impl PluginLifecycleRecord {
    pub const MAX_LOGS: usize = 200;
    pub const MAX_LOG_ENTRY_BYTES: usize = 2_048;
    pub const MAX_LOG_TOTAL_BYTES: usize = 65_536;

    pub fn transition(&mut self, next: PluginState) {
        self.state = next;
        self.state_history.push(next);
        if self.state_history.len() > 64 {
            self.state_history.remove(0);
        }
    }

    pub fn push_log(&mut self, level: &str, mut message: String, ts_ms: u64) {
        if message.len() > Self::MAX_LOG_ENTRY_BYTES {
            let mut end = Self::MAX_LOG_ENTRY_BYTES;
            while end > 0 && !message.is_char_boundary(end) {
                end -= 1;
            }
            message.truncate(end);
            message.push_str("…");
        }
        while self.logs.len() >= Self::MAX_LOGS {
            self.logs.pop_front();
        }
        let mut total_bytes: usize = self.logs.iter().map(|e| e.message.len() + e.level.len()).sum();
        let entry_bytes = message.len() + level.len();
        while total_bytes + entry_bytes > Self::MAX_LOG_TOTAL_BYTES {
            if let Some(old) = self.logs.pop_front() {
                total_bytes = total_bytes.saturating_sub(old.message.len() + old.level.len());
            } else {
                break;
            }
        }
        self.logs.push_back(LogEntry {
            level: level.to_string(),
            message,
            ts_ms,
        });
    }
}
