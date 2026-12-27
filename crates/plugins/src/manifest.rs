use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

use crate::PluginError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Permission {
    #[serde(rename = "data:read")]
    DataRead,
    #[serde(rename = "time:read")]
    TimeRead,
    #[serde(rename = "journal:read")]
    JournalRead,
    #[serde(rename = "journal:write")]
    JournalWrite,
    #[serde(rename = "replay:control")]
    ReplayControl,
    #[serde(rename = "chart:draw")]
    ChartDraw,
    #[serde(rename = "chart:drawings")]
    ChartDrawings,
    #[serde(rename = "chart:template")]
    ChartTemplate,
    #[serde(rename = "chart:snap")]
    ChartSnap,
    #[serde(rename = "kernel:data-provider")]
    KernelDataProvider,
    #[serde(rename = "kernel:time-projector")]
    KernelTimeProjector,
    #[serde(rename = "ui:slots")]
    UiSlots,
    #[serde(rename = "theme:override")]
    ThemeOverride,
    #[serde(rename = "export:register")]
    ExportRegister,
    #[serde(rename = "hotkey:register")]
    HotkeyRegister,
    #[serde(rename = "storage:own")]
    StorageOwn,
    #[serde(rename = "fs:ask")]
    FsAsk,
    #[serde(rename = "window:create")]
    WindowCreate,
    #[serde(rename = "db:own")]
    DbOwn,
    #[serde(rename = "net:fetch")]
    NetFetch,
    #[serde(rename = "trace:write")]
    TraceWrite,
    #[serde(rename = "chart:telemetry")]
    ChartTelemetry,
    #[serde(rename = "scene:render")]
    SceneRender,
    #[serde(rename = "trade:sim")]
    TradeSim,
    #[serde(rename = "symbol:spec")]
    SymbolSpec,
    #[serde(rename = "account:read")]
    AccountRead,
    #[serde(rename = "service:provide")]
    ServiceProvide,
}

impl Permission {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::DataRead => "data:read",
            Self::TimeRead => "time:read",
            Self::JournalRead => "journal:read",
            Self::JournalWrite => "journal:write",
            Self::ReplayControl => "replay:control",
            Self::ChartDraw => "chart:draw",
            Self::ChartDrawings => "chart:drawings",
            Self::ChartTemplate => "chart:template",
            Self::ChartSnap => "chart:snap",
            Self::KernelDataProvider => "kernel:data-provider",
            Self::KernelTimeProjector => "kernel:time-projector",
            Self::UiSlots => "ui:slots",
            Self::ThemeOverride => "theme:override",
            Self::ExportRegister => "export:register",
            Self::HotkeyRegister => "hotkey:register",
            Self::StorageOwn => "storage:own",
            Self::FsAsk => "fs:ask",
            Self::WindowCreate => "window:create",
            Self::DbOwn => "db:own",
            Self::NetFetch => "net:fetch",
            Self::TraceWrite => "trace:write",
            Self::ChartTelemetry => "chart:telemetry",
            Self::SceneRender => "scene:render",
            Self::TradeSim => "trade:sim",
            Self::SymbolSpec => "symbol:spec",
            Self::AccountRead => "account:read",
            Self::ServiceProvide => "service:provide",
        }
    }
}

impl fmt::Display for Permission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UiSlot {
    #[serde(rename = "bar.left")]
    BarLeft,
    #[serde(rename = "bar.center")]
    BarCenter,
    #[serde(rename = "bar.right")]
    BarRight,
    #[serde(rename = "drawer.tabs")]
    DrawerTabs,
    #[serde(rename = "journal.fields")]
    JournalFields,
    #[serde(rename = "journal.actions")]
    JournalActions,
    #[serde(rename = "settings.tabs")]
    SettingsTabs,
    #[serde(rename = "status.pills")]
    StatusPills,
    #[serde(rename = "export.sections")]
    ExportSections,
    #[serde(rename = "dock.edge.right")]
    DockEdgeRight,
    #[serde(rename = "dock.rail")]
    DockRail,
    #[serde(rename = "dock.tooltip")]
    DockTooltip,
    #[serde(rename = "dock.mini")]
    DockMini,
}

impl UiSlot {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::BarLeft => "bar.left",
            Self::BarCenter => "bar.center",
            Self::BarRight => "bar.right",
            Self::DrawerTabs => "drawer.tabs",
            Self::JournalFields => "journal.fields",
            Self::JournalActions => "journal.actions",
            Self::SettingsTabs => "settings.tabs",
            Self::StatusPills => "status.pills",
            Self::ExportSections => "export.sections",
            Self::DockEdgeRight => "dock.edge.right",
            Self::DockRail => "dock.rail",
            Self::DockTooltip => "dock.tooltip",
            Self::DockMini => "dock.mini",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiMode {
    Declarative,
    Iframe,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ActivationTrigger {
    OnStartup,
    OnSessionOpen,
    OnCommand(String),
    OnSlot(UiSlot),
    OnEvent(String),
}

impl ActivationTrigger {
    pub fn parse(raw: &str) -> Result<Self, PluginError> {
        match raw {
            "onStartup" => Ok(Self::OnStartup),
            "onSessionOpen" => Ok(Self::OnSessionOpen),
            _ if raw.starts_with("onCommand:") => {
                let cmd = &raw["onCommand:".len()..];
                if cmd.is_empty() {
                    return Err(PluginError::ManifestInvalid(
                        "activation trigger 'onCommand:' requires a command id".into(),
                    ));
                }
                Ok(Self::OnCommand(cmd.to_string()))
            }
            _ if raw.starts_with("onSlot:") => {
                let slot_str = &raw["onSlot:".len()..];
                let slot: UiSlot = serde_json::from_value(serde_json::Value::String(
                    slot_str.to_string(),
                ))
                .map_err(|_| {
                    PluginError::ManifestInvalid(format!("unknown UI slot in activation: {slot_str}"))
                })?;
                Ok(Self::OnSlot(slot))
            }
            _ if raw.starts_with("onEvent:") => {
                let evt = &raw["onEvent:".len()..];
                if evt.is_empty() {
                    return Err(PluginError::ManifestInvalid(
                        "activation trigger 'onEvent:' requires an event name".into(),
                    ));
                }
                Ok(Self::OnEvent(evt.to_string()))
            }
            _ => Err(PluginError::ManifestInvalid(format!(
                "invalid activation trigger: '{raw}'"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    #[serde(rename = "maxMemoryMb", default = "default_max_memory_mb")]
    pub max_memory_mb: u32,
    #[serde(rename = "maxExecMs", default = "default_max_exec_ms")]
    pub max_exec_ms: u64,
}

fn default_max_memory_mb() -> u32 {
    32
}

fn default_max_exec_ms() -> u64 {
    250
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_memory_mb: default_max_memory_mb(),
            max_exec_ms: default_max_exec_ms(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandContribution {
    pub id: String,
    pub title: String,
    #[serde(rename = "defaultHotkey", default)]
    pub default_hotkey: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiContribution {
    pub id: String,
    pub slot: UiSlot,
    pub mode: UiMode,
    #[serde(default)]
    pub entry: Option<String>,
    pub title: String,
}

fn default_locale_dir() -> String {
    "ltr".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocaleContribution {
    pub code: String,
    pub name: String,
    #[serde(rename = "nativeName")]
    pub native_name: String,
    #[serde(default = "default_locale_dir")]
    pub dir: String,
    pub file: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contributes {
    #[serde(default)]
    pub commands: Vec<CommandContribution>,
    #[serde(default)]
    pub ui: Vec<UiContribution>,
    #[serde(default)]
    pub locales: Vec<LocaleContribution>,
    #[serde(rename = "settingsSchema", default)]
    pub settings_schema: Option<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(rename = "apiVersion")]
    pub api_version: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(rename = "usageGuide", default)]
    pub usage_guide: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub repository: Option<String>,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(rename = "minAppVersion", default)]
    pub min_app_version: Option<String>,
    #[serde(default)]
    pub variants: Option<HashMap<String, Vec<String>>>,
    #[serde(rename = "allowDomains", default)]
    pub allow_domains: Vec<String>,
    pub permissions: Vec<Permission>,
    #[serde(default)]
    pub activation: Vec<String>,
    #[serde(default)]
    pub provides: Vec<String>,
    #[serde(default)]
    pub inject: Vec<String>,
    /// Optional parent plugin IDs this add-on extends (ordered after parent when present; never patches parent code).
    #[serde(default)]
    pub extends: Vec<String>,
    #[serde(default)]
    pub main: Option<String>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub limits: Limits,
    #[serde(default)]
    pub contributes: Contributes,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceToken {
    pub name: String,
    pub major: u32,
}

impl ServiceToken {
    pub fn parse(raw: &str) -> Result<Self, PluginError> {
        let Some((name, ver_str)) = raw.split_once('@') else {
            return Err(PluginError::ManifestInvalid(format!(
                "provided service '{raw}' must include '@<major>' version"
            )));
        };
        if !is_valid_service_name(name) || ver_str.is_empty() || !ver_str.bytes().all(|b| b.is_ascii_digit()) {
            return Err(PluginError::ManifestInvalid(format!(
                "invalid provided service token: '{raw}'"
            )));
        }
        let major: u32 = ver_str.parse().map_err(|_| {
            PluginError::ManifestInvalid(format!("service version overflow: '{raw}'"))
        })?;
        Ok(Self {
            name: name.to_string(),
            major,
        })
    }

    pub fn canonical(&self) -> String {
        format!("{}@{}", self.name, self.major)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InjectSpec {
    pub name: String,
    pub major: Option<u32>,
    pub optional: bool,
    pub raw: String,
}

impl InjectSpec {
    pub fn parse(raw: &str) -> Result<Self, PluginError> {
        let (base, optional) = match raw.strip_suffix('?') {
            Some(b) => (b, true),
            None => (raw, false),
        };
        let (name, major) = if let Some((n, ver_str)) = base.split_once('@') {
            if ver_str.is_empty() || !ver_str.bytes().all(|b| b.is_ascii_digit()) {
                return Err(PluginError::ManifestInvalid(format!(
                    "invalid inject version in '{raw}'"
                )));
            }
            let v: u32 = ver_str.parse().map_err(|_| {
                PluginError::ManifestInvalid(format!("inject version overflow in '{raw}'"))
            })?;
            (n, Some(v))
        } else {
            (base, None)
        };
        if !is_valid_service_name(name) {
            return Err(PluginError::ManifestInvalid(format!(
                "invalid inject service name: '{raw}'"
            )));
        }
        Ok(Self {
            name: name.to_string(),
            major,
            optional,
            raw: raw.to_string(),
        })
    }

    /// Matches against available versioned service tokens (`"time.projector@1"`).
    /// Exact `@major` matches that version; unversioned prefix picks the highest major version deterministically.
    pub fn match_best<'a, I>(&self, available: I) -> Option<&'a str>
    where
        I: IntoIterator<Item = &'a str>,
    {
        let mut best: Option<(u32, &'a str)> = None;
        for cand in available {
            let Ok(tok) = ServiceToken::parse(cand) else {
                continue;
            };
            if tok.name != self.name {
                continue;
            }
            match self.major {
                Some(req) if tok.major == req => return Some(cand),
                Some(_) => continue,
                None => {
                    if best.map_or(true, |(m, _)| tok.major > m) {
                        best = Some((tok.major, cand));
                    }
                }
            }
        }
        best.map(|(_, s)| s)
    }
}

impl PluginManifest {
    /// Parses and validates a manifest.json v2 statically (0 JS executed).
    pub fn from_json_str(json: &str) -> Result<Self, PluginError> {
        let manifest: Self = serde_json::from_str(json)
            .map_err(|e| PluginError::ManifestInvalid(format!("JSON parse error: {e}")))?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<(), PluginError> {
        // Accepted manifest schema versions (Kernel v4 runtime supports "2.0" and "2.1";
        // keep mt5tickdesk-sdk.d.ts and docs/SOCKETS.md aligned with this exact check).
        if self.api_version != "2.0" && self.api_version != "2.1" {
            return Err(PluginError::ManifestInvalid(format!(
                "unsupported apiVersion '{}': expected '2.0' or '2.1'",
                self.api_version
            )));
        }
        if !is_valid_plugin_id(&self.id) {
            return Err(PluginError::ManifestInvalid(format!(
                "invalid plugin id '{}'",
                self.id
            )));
        }
        let name_len = self.name.chars().count();
        if name_len == 0 || name_len > 64 {
            return Err(PluginError::ManifestInvalid(
                "plugin name must be 1..=64 characters".into(),
            ));
        }
        if !is_valid_semver(&self.version) {
            return Err(PluginError::ManifestInvalid(format!(
                "invalid semver '{}'",
                self.version
            )));
        }
        if let Some(desc) = &self.description {
            if desc.chars().count() > 480 {
                return Err(PluginError::ManifestInvalid(
                    "description exceeds 480 characters".into(),
                ));
            }
        }
        if let Some(repo) = &self.repository {
            if !repo.is_empty() && !repo.starts_with("https://") {
                return Err(PluginError::ManifestInvalid(
                    "repository URL must use https://".into(),
                ));
            }
        }
        if let Some(home) = &self.homepage {
            if !home.is_empty() && !home.starts_with("https://") {
                return Err(PluginError::ManifestInvalid(
                    "homepage URL must use https://".into(),
                ));
            }
        }
        if let Some(icon) = &self.icon {
            if !icon.is_empty() && !icon.starts_with("https://") {
                validate_relative_path(icon, "icon")?;
            }
        }
        if let Some(cover) = &self.cover {
            if !cover.is_empty() && !cover.starts_with("https://") {
                validate_relative_path(cover, "cover")?;
            }
        }
        if let Some(author) = &self.author {
            if author.chars().count() > 64 {
                return Err(PluginError::ManifestInvalid(
                    "author exceeds 64 characters".into(),
                ));
            }
        }

        // Unique permissions
        let mut perm_set = HashSet::new();
        for p in &self.permissions {
            if !perm_set.insert(*p) {
                return Err(PluginError::ManifestInvalid(format!(
                    "duplicate permission '{}'",
                    p.as_str()
                )));
            }
        }

        // Activation triggers
        for trig in &self.activation {
            ActivationTrigger::parse(trig)?;
        }

        // Provides & inject syntax
        for prov in &self.provides {
            ServiceToken::parse(prov)?;
        }
        for inj in &self.inject {
            InjectSpec::parse(inj)?;
        }

        // Main / Theme / Locales rule: main optional for CSS-only themes and locale-only language packs
        match (&self.main, &self.theme) {
            (None, None) if self.contributes.locales.is_empty() => {
                return Err(PluginError::ManifestInvalid(
                    "manifest must specify 'main' (only CSS-only theme or locale-pack plugins may omit 'main')"
                        .into(),
                ));
            }
            (Some(main), _) => validate_relative_path(main, "main")?,
            _ => {}
        }
        if let Some(theme) = &self.theme {
            validate_relative_path(theme, "theme")?;
        }

        // Limits (adaptive budget up to 512 MB per heavy plugin; governor manages <= 1 GB total)
        if !(1..=512).contains(&self.limits.max_memory_mb) {
            return Err(PluginError::ManifestInvalid(format!(
                "limits.maxMemoryMb {} out of bounds (1..=512)",
                self.limits.max_memory_mb
            )));
        }
        if !(10..=10000).contains(&self.limits.max_exec_ms) {
            return Err(PluginError::ManifestInvalid(format!(
                "limits.maxExecMs {} out of bounds (10..=10000)",
                self.limits.max_exec_ms
            )));
        }

        // Contributes UI & commands
        let mut cmd_ids = HashSet::new();
        for cmd in &self.contributes.commands {
            if cmd.id.is_empty() || cmd.title.is_empty() {
                return Err(PluginError::ManifestInvalid(
                    "command contribution requires non-empty id and title".into(),
                ));
            }
            if !cmd_ids.insert(&cmd.id) {
                return Err(PluginError::ManifestInvalid(format!(
                    "duplicate command id '{}'",
                    cmd.id
                )));
            }
        }

        let mut ui_ids = HashSet::new();
        for ui in &self.contributes.ui {
            if ui.id.is_empty() || ui.title.is_empty() {
                return Err(PluginError::ManifestInvalid(
                    "UI contribution requires non-empty id and title".into(),
                ));
            }
            if !ui_ids.insert(&ui.id) {
                return Err(PluginError::ManifestInvalid(format!(
                    "duplicate UI contribution id '{}'",
                    ui.id
                )));
            }
            match ui.mode {
                UiMode::Declarative => {
                    if let Some(entry) = &ui.entry {
                        validate_relative_path(entry, "contributes.ui[].entry")?;
                    }
                }
                UiMode::Iframe => {
                    let entry = ui.entry.as_deref().ok_or_else(|| {
                        PluginError::ManifestInvalid(format!(
                            "UI contribution '{}' with mode 'iframe' requires 'entry'",
                            ui.id
                        ))
                    })?;
                    validate_relative_path(entry, "contributes.ui[].entry")?;
                }
            }
        }

        let mut locale_codes = HashSet::new();
        for loc in &self.contributes.locales {
            if !is_valid_locale_code(&loc.code) {
                return Err(PluginError::ManifestInvalid(format!(
                    "invalid locale code '{}' in contributes.locales",
                    loc.code
                )));
            }
            if loc.name.trim().is_empty() || loc.native_name.trim().is_empty() {
                return Err(PluginError::ManifestInvalid(format!(
                    "locale '{}' requires non-empty name and nativeName",
                    loc.code
                )));
            }
            if loc.dir != "ltr" && loc.dir != "rtl" {
                return Err(PluginError::ManifestInvalid(format!(
                    "locale '{}' dir must be 'ltr' or 'rtl'",
                    loc.code
                )));
            }
            validate_relative_path(&loc.file, "contributes.locales[].file")?;
            if !loc.file.to_ascii_lowercase().ends_with(".json") {
                return Err(PluginError::ManifestInvalid(format!(
                    "locale '{}' file must be a .json file",
                    loc.code
                )));
            }
            if !locale_codes.insert(loc.code.to_ascii_lowercase()) {
                return Err(PluginError::ManifestInvalid(format!(
                    "duplicate locale code '{}'",
                    loc.code
                )));
            }
        }

        if let Some(schema) = &self.contributes.settings_schema {
            if !schema.is_object() {
                return Err(PluginError::ManifestInvalid(
                    "contributes.settingsSchema must be a JSON object".into(),
                ));
            }
        }

        for parent in &self.extends {
            if !is_valid_plugin_id(parent) {
                return Err(PluginError::ManifestInvalid(format!(
                    "invalid extends plugin id '{parent}'"
                )));
            }
            if parent == &self.id {
                return Err(PluginError::ManifestInvalid(format!(
                    "plugin '{}' cannot extend itself",
                    self.id
                )));
            }
        }

        Ok(())
    }

    pub fn is_css_only_theme(&self) -> bool {
        self.main.is_none() && self.theme.is_some()
    }

    pub fn is_zero_js_plugin(&self) -> bool {
        self.main.is_none() && (self.theme.is_some() || !self.contributes.locales.is_empty())
    }

    pub fn has_permission(&self, perm: Permission) -> bool {
        self.permissions.contains(&perm)
    }

    pub fn parsed_activations(&self) -> Result<Vec<ActivationTrigger>, PluginError> {
        self.activation
            .iter()
            .map(|s| ActivationTrigger::parse(s))
            .collect()
    }
}

/// Resolves deterministic topological load order across manifests using Kahn's algorithm.
/// Rejects duplicate plugin IDs, missing required services, and dependency cycles.
pub fn resolve_load_order(manifests: &[PluginManifest]) -> Result<Vec<String>, PluginError> {
    let mut by_id: BTreeMap<&str, &PluginManifest> = BTreeMap::new();
    let mut service_providers: HashMap<&str, &str> = HashMap::new();

    for m in manifests {
        if by_id.insert(&m.id, m).is_some() {
            return Err(PluginError::ManifestInvalid(format!(
                "duplicate plugin id '{}'",
                m.id
            )));
        }
        for svc in &m.provides {
            if let Some(existing) = service_providers.insert(svc.as_str(), m.id.as_str()) {
                return Err(PluginError::ManifestInvalid(format!(
                    "service '{svc}' provided by both '{existing}' and '{}'",
                    m.id
                )));
            }
        }
    }

    let available_services: Vec<&str> = service_providers.keys().copied().collect();
    let mut in_degree: BTreeMap<&str, usize> =
        by_id.keys().map(|id| (*id, 0usize)).collect();
    let mut dependents: BTreeMap<&str, BTreeSet<&str>> =
        by_id.keys().map(|id| (*id, BTreeSet::new())).collect();

    for (&plugin_id, manifest) in &by_id {
        for raw_inj in &manifest.inject {
            let spec = InjectSpec::parse(raw_inj)?;
            match spec.match_best(available_services.iter().copied()) {
                Some(matched_service) => {
                    let provider_id = service_providers[matched_service];
                    if provider_id == plugin_id {
                        return Err(PluginError::CyclicDependency(vec![plugin_id.to_string()]));
                    }
                    if dependents
                        .get_mut(provider_id)
                        .expect("provider exists")
                        .insert(plugin_id)
                    {
                        *in_degree.get_mut(plugin_id).expect("plugin exists") += 1;
                    }
                }
                None if !spec.optional => {
                    return Err(PluginError::MissingRequiredService {
                        plugin_id: plugin_id.to_string(),
                        service: raw_inj.clone(),
                    });
                }
                None => {}
            }
        }
        // Order `extends` parent before child whenever both are installed
        for parent_id in &manifest.extends {
            if by_id.contains_key(parent_id.as_str()) {
                if dependents
                    .get_mut(parent_id.as_str())
                    .expect("parent exists")
                    .insert(plugin_id)
                {
                    *in_degree.get_mut(plugin_id).expect("plugin exists") += 1;
                }
            }
        }
    }

    let mut ready: BTreeSet<&str> = in_degree
        .iter()
        .filter_map(|(&id, &deg)| if deg == 0 { Some(id) } else { None })
        .collect();

    let mut order = Vec::with_capacity(by_id.len());
    while let Some(next) = ready.pop_first() {
        order.push(next.to_string());
        if let Some(deps) = dependents.get(next) {
            for &dep in deps {
                let deg = in_degree.get_mut(dep).expect("dep exists");
                *deg -= 1;
                if *deg == 0 {
                    ready.insert(dep);
                }
            }
        }
    }

    if order.len() != by_id.len() {
        let cycle: Vec<String> = in_degree
            .into_iter()
            .filter_map(|(id, deg)| if deg > 0 { Some(id.to_string()) } else { None })
            .collect();
        return Err(PluginError::CyclicDependency(cycle));
    }

    Ok(order)
}

pub fn is_valid_locale_code(code: &str) -> bool {
    let trimmed = code.trim();
    if !(2..=16).contains(&trimmed.len()) {
        return false;
    }
    let mut parts = trimmed.split('-');
    let Some(primary) = parts.next() else {
        return false;
    };
    if !(2..=3).contains(&primary.len()) || !primary.bytes().all(|b| b.is_ascii_alphabetic()) {
        return false;
    }
    for sub in parts {
        if sub.is_empty() || sub.len() > 8 || !sub.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return false;
        }
    }
    true
}

pub fn is_valid_plugin_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    if bytes.len() < 2 || bytes.len() > 63 {
        return false;
    }
    let first = bytes[0];
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    bytes[1..]
        .iter()
        .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn is_valid_service_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let first = bytes[0];
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    bytes[1..]
        .iter()
        .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')
}

fn is_valid_semver(v: &str) -> bool {
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (v, None),
    };
    let mut parts = core.split('.');
    let Some(maj) = parts.next() else { return false };
    let Some(min) = parts.next() else { return false };
    let Some(pat) = parts.next() else { return false };
    if parts.next().is_some() {
        return false;
    }
    for part in [maj, min, pat] {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
    }
    if let Some(p) = pre {
        if p.is_empty()
            || !p
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        {
            return false;
        }
    }
    true
}

fn validate_relative_path(path: &str, field: &str) -> Result<(), PluginError> {
    if path.is_empty() {
        return Err(PluginError::ManifestInvalid(format!(
            "{field} path cannot be empty"
        )));
    }
    if path.starts_with('/') || path.starts_with('\\') || path.contains(':') {
        return Err(PluginError::ManifestInvalid(format!(
            "{field} path '{path}' must be relative"
        )));
    }
    for seg in path.split(['/', '\\']) {
        if seg == ".." {
            return Err(PluginError::ManifestInvalid(format!(
                "{field} path '{path}' must not contain '..'"
            )));
        }
    }
    Ok(())
}
