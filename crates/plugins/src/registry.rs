use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use crate::manifest::{resolve_load_order, ActivationTrigger, InjectSpec, PluginManifest, UiSlot};
use crate::PluginError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProvidedService {
    pub plugin_id: String,
    pub service_name: String,
    pub data: serde_json::Value,
    pub methods: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InjectResolution {
    pub spec: String,
    pub optional: bool,
    pub resolved_service: Option<String>,
    pub provider_id: Option<String>,
    pub satisfied: bool,
}

#[derive(Debug, Default)]
pub struct ServiceRegistry {
    /// Registered manifests keyed by plugin id.
    manifests: BTreeMap<String, PluginManifest>,
    /// Topological load order of all registered manifests.
    load_order: Vec<String>,
    /// Active provided services keyed by canonical service token (`"journal@1"`).
    services: BTreeMap<String, ProvidedService>,
    /// Mapping from plugin_id -> set of service tokens it currently provides.
    plugin_services: HashMap<String, HashSet<String>>,
    /// Plugins currently marked enabled (may be Registered/lazy or Active).
    enabled: HashSet<String>,
    /// Plugins currently Active (QuickJS VM initialized for JS plugins).
    active: HashSet<String>,
}

impl ServiceRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a set of manifests statically (0 JS executed), validating DAG & dependencies.
    pub fn register_manifests(&mut self, manifests: Vec<PluginManifest>) -> Result<Vec<String>, PluginError> {
        let order = resolve_load_order(&manifests)?;
        self.manifests.clear();
        self.enabled.clear();
        for m in manifests {
            self.enabled.insert(m.id.clone());
            self.manifests.insert(m.id.clone(), m);
        }
        self.load_order = order.clone();
        Ok(order)
    }

    /// Validates replacing `manifest.id` with `manifest` against the current DAG without mutating state.
    pub fn validate_upsert_manifest(&self, manifest: &PluginManifest) -> Result<Vec<String>, PluginError> {
        manifest.validate()?;
        let mut next: Vec<PluginManifest> = self
            .manifests
            .values()
            .filter(|m| m.id != manifest.id)
            .cloned()
            .collect();
        next.push(manifest.clone());
        resolve_load_order(&next)
    }

    /// Adds/updates a single manifest and re-validates the dependency DAG.
    pub fn upsert_manifest(&mut self, manifest: PluginManifest) -> Result<Vec<String>, PluginError> {
        let order = self.validate_upsert_manifest(&manifest)?;
        let was_enabled = self.enabled.contains(&manifest.id);
        let is_new = !self.manifests.contains_key(&manifest.id);
        if is_new || was_enabled {
            self.enabled.insert(manifest.id.clone());
        }
        self.manifests.insert(manifest.id.clone(), manifest);
        self.load_order = order.clone();
        Ok(order)
    }

    pub fn remove_manifest(&mut self, plugin_id: &str) {
        self.remove_services_for_plugin(plugin_id);
        self.active.remove(plugin_id);
        self.enabled.remove(plugin_id);
        self.manifests.remove(plugin_id);
        self.load_order.retain(|id| id != plugin_id);
    }

    pub fn manifest(&self, plugin_id: &str) -> Option<&PluginManifest> {
        self.manifests.get(plugin_id)
    }

    pub fn manifests(&self) -> impl Iterator<Item = &PluginManifest> {
        self.manifests.values()
    }

    pub fn load_order(&self) -> &[String] {
        &self.load_order
    }

    pub fn set_enabled(&mut self, plugin_id: &str, is_enabled: bool) {
        if is_enabled {
            if self.manifests.contains_key(plugin_id) {
                self.enabled.insert(plugin_id.to_string());
            }
        } else {
            self.enabled.remove(plugin_id);
        }
    }

    pub fn is_enabled(&self, plugin_id: &str) -> bool {
        self.enabled.contains(plugin_id)
    }

    pub fn mark_active(&mut self, plugin_id: &str) {
        self.active.insert(plugin_id.to_string());
    }

    pub fn mark_inactive(&mut self, plugin_id: &str) {
        self.active.remove(plugin_id);
        self.remove_services_for_plugin(plugin_id);
    }

    pub fn is_active(&self, plugin_id: &str) -> bool {
        self.active.contains(plugin_id)
    }

    /// Cordis `ctx.provide(name, api)`
    pub fn provide(
        &mut self,
        plugin_id: &str,
        service_name: &str,
        data: serde_json::Value,
        methods: Vec<String>,
    ) -> Result<(), PluginError> {
        crate::manifest::ServiceToken::parse(service_name)?;
        if let Some(existing) = self.services.get(service_name) {
            if existing.plugin_id != plugin_id {
                return Err(PluginError::ManifestInvalid(format!(
                    "service '{service_name}' already provided by '{}'",
                    existing.plugin_id
                )));
            }
        }
        self.services.insert(
            service_name.to_string(),
            ProvidedService {
                plugin_id: plugin_id.to_string(),
                service_name: service_name.to_string(),
                data,
                methods,
            },
        );
        self.plugin_services
            .entry(plugin_id.to_string())
            .or_default()
            .insert(service_name.to_string());
        Ok(())
    }

    /// Cordis `ctx.has(name)` supporting exact `"time.projector@1"` and prefix `"time.projector"` / `"time.projector?"`.
    pub fn has(&self, query: &str) -> bool {
        self.resolve_service(query).is_some()
    }

    /// Cordis `ctx.inject(name)` returning matching ProvidedService if active.
    pub fn inject(&self, query: &str) -> Result<Option<&ProvidedService>, PluginError> {
        let spec = InjectSpec::parse(query)?;
        let available = self.services.keys().map(String::as_str);
        match spec.match_best(available) {
            Some(matched) => Ok(self.services.get(matched)),
            None if spec.optional => Ok(None),
            None => Err(PluginError::ServiceNotFound(query.to_string())),
        }
    }

    pub fn resolve_service(&self, query: &str) -> Option<&ProvidedService> {
        let spec = InjectSpec::parse(query).ok()?;
        let available = self.services.keys().map(String::as_str);
        let matched = spec.match_best(available)?;
        self.services.get(matched)
    }

    pub fn remove_service_for_plugin(&mut self, plugin_id: &str, service_name: &str) -> bool {
        let owns = self
            .services
            .get(service_name)
            .is_some_and(|s| s.plugin_id == plugin_id);
        if !owns {
            return false;
        }
        self.services.remove(service_name);
        if let Some(names) = self.plugin_services.get_mut(plugin_id) {
            names.retain(|n| n != service_name);
        }
        true
    }

    pub fn remove_services_for_plugin(&mut self, plugin_id: &str) -> Vec<String> {
        let Some(names) = self.plugin_services.remove(plugin_id) else {
            return Vec::new();
        };
        let mut removed = Vec::with_capacity(names.len());
        for name in names {
            if self
                .services
                .get(&name)
                .is_some_and(|s| s.plugin_id == plugin_id)
            {
                self.services.remove(&name);
                removed.push(name);
            }
        }
        removed.sort();
        removed
    }

    pub fn services_for_plugin(&self, plugin_id: &str) -> Vec<String> {
        let mut list: Vec<String> = self
            .plugin_services
            .get(plugin_id)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default();
        list.sort();
        list
    }

    /// Inspects `inject` resolution status for a plugin (used by Inspector UI).
    pub fn inject_status(&self, plugin_id: &str) -> Vec<InjectResolution> {
        let Some(manifest) = self.manifests.get(plugin_id) else {
            return Vec::new();
        };
        manifest
            .inject
            .iter()
            .map(|raw| {
                let Ok(spec) = InjectSpec::parse(raw) else {
                    return InjectResolution {
                        spec: raw.clone(),
                        optional: false,
                        resolved_service: None,
                        provider_id: None,
                        satisfied: false,
                    };
                };
                if let Some(svc) = self.resolve_service(raw) {
                    InjectResolution {
                        spec: raw.clone(),
                        optional: spec.optional,
                        resolved_service: Some(svc.service_name.clone()),
                        provider_id: Some(svc.plugin_id.clone()),
                        satisfied: true,
                    }
                } else {
                    InjectResolution {
                        spec: raw.clone(),
                        optional: spec.optional,
                        resolved_service: None,
                        provider_id: None,
                        satisfied: spec.optional,
                    }
                }
            })
            .collect()
    }

    /// Returns enabled, inactive plugins matching an activation trigger, preceded by any
    /// inactive required dependency providers in topological order.
    pub fn activation_plan_for_trigger(&self, trigger: &ActivationTrigger) -> Vec<String> {
        let mut seeds: Vec<String> = Vec::new();
        for id in &self.load_order {
            if !self.enabled.contains(id) || self.active.contains(id) {
                continue;
            }
            let Some(m) = self.manifests.get(id) else {
                continue;
            };
            let matches = m.activation.iter().any(|raw| {
                ActivationTrigger::parse(raw).is_ok_and(|parsed| &parsed == trigger)
            });
            if matches {
                seeds.push(id.clone());
            }
        }
        self.expand_required_providers(&seeds)
    }

    /// Expands a set of target plugins to include any inactive enabled providers for their required `inject` specs.
    pub fn expand_required_providers(&self, targets: &[String]) -> Vec<String> {
        let mut needed: HashSet<String> = targets.iter().cloned().collect();
        let mut queue: VecDeque<String> = targets.iter().cloned().collect();

        // Build map from provided token (declared in manifest) -> plugin_id
        let mut declared_provider: HashMap<&str, &str> = HashMap::new();
        for (pid, m) in &self.manifests {
            if !self.enabled.contains(pid) {
                continue;
            }
            for svc in &m.provides {
                declared_provider.insert(svc.as_str(), pid.as_str());
            }
        }
        let all_declared: Vec<&str> = declared_provider.keys().copied().collect();

        // Expand both required `inject` providers AND declared `extends` parent plugins
        while let Some(pid) = queue.pop_front() {
            let Some(m) = self.manifests.get(&pid) else {
                continue;
            };
            for parent_id in &m.extends {
                if self.enabled.contains(parent_id)
                    && self.manifests.contains_key(parent_id)
                    && !self.active.contains(parent_id)
                    && needed.insert(parent_id.clone())
                {
                    queue.push_back(parent_id.clone());
                }
            }
            for raw in &m.inject {
                let Ok(spec) = InjectSpec::parse(raw) else {
                    continue;
                };
                if spec.optional {
                    continue;
                }
                if let Some(matched) = spec.match_best(all_declared.iter().copied()) {
                    if let Some(&prov_id) = declared_provider.get(matched) {
                        if !self.active.contains(prov_id) && needed.insert(prov_id.to_string()) {
                            queue.push_back(prov_id.to_string());
                        }
                    }
                }
            }
        }

        self.load_order
            .iter()
            .filter(|id| needed.contains(*id) && !self.active.contains(*id))
            .cloned()
            .collect()
    }

    /// Computes reactive cascade suspension order when `provider_id` unloads/disables/faults.
    /// Returns active dependents requiring `provider_id`'s services in reverse topological order
    /// (deepest dependents first, `provider_id` itself NOT included in the returned vec).
    pub fn cascade_dependents(&self, provider_id: &str) -> Vec<String> {
        let mut unloading: HashSet<String> = HashSet::new();
        unloading.insert(provider_id.to_string());

        let mut changed = true;
        while changed {
            changed = false;
            for pid in &self.load_order {
                if !self.active.contains(pid) || unloading.contains(pid) {
                    continue;
                }
                let Some(m) = self.manifests.get(pid) else {
                    continue;
                };
                // Determine services that remain actually provided if `unloading` plugins are gone
                // (do NOT pretend manifest-declared services exist when never provided!)
                let remaining_services: Vec<&str> = self
                    .services
                    .iter()
                    .filter(|(_, svc)| !unloading.contains(&svc.plugin_id))
                    .map(|(name, _)| name.as_str())
                    .collect();

                let broken = m.inject.iter().any(|raw| {
                    let Ok(spec) = InjectSpec::parse(raw) else {
                        return false;
                    };
                    if spec.optional {
                        return false;
                    }
                    spec.match_best(remaining_services.iter().copied()).is_none()
                });

                if broken {
                    unloading.insert(pid.clone());
                    changed = true;
                }
            }
        }

        // Return dependents in reverse load_order so leaves tear down before mid-tier providers
        self.load_order
            .iter()
            .rev()
            .filter(|id| *id != provider_id && unloading.contains(*id))
            .cloned()
            .collect()
    }

    /// Static contributes query (0 JS executed): returns UI items for a given slot.
    pub fn static_ui_for_slot(&self, slot: UiSlot) -> Vec<(&PluginManifest, &crate::manifest::UiContribution)> {
        let mut out = Vec::new();
        for id in &self.load_order {
            if !self.enabled.contains(id) {
                continue;
            }
            if let Some(m) = self.manifests.get(id) {
                for ui in &m.contributes.ui {
                    if ui.slot == slot {
                        out.push((m, ui));
                    }
                }
            }
        }
        out
    }
}
