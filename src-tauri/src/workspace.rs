//! Save-centric `MT5TickDesk_Workspace/` manager with templates, rolling `10`-checkpoint
//! verified backup history, configurable auto-save, per-save plugin visibility matrix,
//! real `.tpl` / `.png` file storage, and multi-style mini-dock presets.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use cleanreplay_core::seams::{atomic_write_path, safe_join_relative};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const DEFAULT_KEEP_BACKUPS: usize = 10;
pub const MAX_KEEP_BACKUPS: usize = 50;

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    let d = h.finalize();
    let mut s = String::with_capacity(64);
    for b in d {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

fn sanitize_slug(name: &str) -> Result<String, String> {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else if c.is_whitespace() {
                '-'
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(['-', '_', '.']).to_string();
    if trimmed.is_empty() || trimmed.contains("..") {
        return Err("invalid save/template name".to_string());
    }
    let stem = trimmed.split('.').next().unwrap_or(&trimmed).to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL"
            | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9"
            | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
    ) {
        return Err("reserved Windows device name not allowed".to_string());
    }
    let truncated: String = trimmed.chars().take(64).collect();
    let final_slug = truncated.trim_end_matches(['-', '_', '.']).to_string();
    if final_slug.is_empty() || final_slug.contains("..") {
        return Err("invalid save/template name".to_string());
    }
    Ok(final_slug)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for ent in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let p = ent.path();
        let target = dst.join(ent.file_name());
        if p.is_dir() {
            copy_dir_recursive(&p, &target)?;
        } else if p.is_file() {
            fs::copy(&p, &target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginSurfacePolicy {
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub mini: bool,
    #[serde(default = "default_true")]
    pub compact: bool,
    #[serde(default = "default_true")]
    pub expanded: bool,
    #[serde(default = "default_true")]
    pub drawer: bool,
    #[serde(default = "default_true")]
    pub settings: bool,
    #[serde(default = "default_true")]
    pub floating: bool,
    #[serde(default)]
    pub style_variant: Option<String>,
}

fn default_true() -> bool {
    true
}

impl Default for PluginSurfacePolicy {
    fn default() -> Self {
        Self {
            enabled: true,
            mini: true,
            compact: true,
            expanded: true,
            drawer: true,
            settings: true,
            floating: true,
            style_variant: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MiniDockStylePreset {
    pub id: String,
    pub name: String,
    pub height_px: u32,
    pub font_scale: f32,
    pub icon_size_px: u32,
    pub padding_x: u32,
    pub radius_px: u32,
    pub opacity: f32,
    pub rail_thickness_px: u32,
    pub accent_hex: String,
}

impl Default for MiniDockStylePreset {
    fn default() -> Self {
        Self {
            id: "swiss-crisp".to_string(),
            name: "Swiss Crisp".to_string(),
            height_px: 48,
            font_scale: 1.05,
            icon_size_px: 17,
            padding_x: 12,
            radius_px: 12,
            opacity: 0.98,
            rail_thickness_px: 4,
            accent_hex: "#171717".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavePluginsConfig {
    pub dock_style_id: String,
    pub dock_presets: Vec<MiniDockStylePreset>,
    pub plugins: HashMap<String, PluginSurfacePolicy>,
}

impl Default for SavePluginsConfig {
    fn default() -> Self {
        let mut presets = vec![
            MiniDockStylePreset::default(),
            MiniDockStylePreset {
                id: "large-readable".to_string(),
                name: "Large Readable".to_string(),
                height_px: 54,
                font_scale: 1.15,
                icon_size_px: 19,
                padding_x: 14,
                radius_px: 14,
                opacity: 1.0,
                rail_thickness_px: 5,
                accent_hex: "#111827".to_string(),
            },
            MiniDockStylePreset {
                id: "sleek-compact".to_string(),
                name: "Sleek Glass".to_string(),
                height_px: 44,
                font_scale: 1.0,
                icon_size_px: 16,
                padding_x: 10,
                radius_px: 10,
                opacity: 0.92,
                rail_thickness_px: 4,
                accent_hex: "#262626".to_string(),
            },
        ];
        // Ensure deterministic order
        presets.sort_by(|a, b| a.id.cmp(&b.id));
        Self {
            dock_style_id: "swiss-crisp".to_string(),
            dock_presets: presets,
            plugins: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSaveSummary {
    pub name: String,
    pub path: String,
    pub updated_utc: Option<String>,
    pub backup_count: usize,
    pub snapshot_count: usize,
    pub has_session: bool,
    pub has_journal: bool,
    pub has_drawings: bool,
    pub checksum_ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceBackupEntry {
    pub id: String,
    pub path: String,
    pub created_utc: String,
    pub file_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceStatusDto {
    pub root: String,
    pub active_save: Option<String>,
    pub auto_save_interval_sec: u64,
    pub keep_backups: usize,
    pub last_auto_save_utc: Option<String>,
    pub saves: Vec<WorkspaceSaveSummary>,
    pub templates: Vec<String>,
}

pub fn default_workspace_root() -> PathBuf {
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        return PathBuf::from(home)
            .join("Documents")
            .join("MT5TickDesk_Workspace");
    }
    std::env::temp_dir().join("MT5TickDesk_Workspace")
}

pub struct WorkspaceManager {
    pub root: PathBuf,
    pub active_save: Option<String>,
    pub auto_save_interval_sec: u64,
    pub keep_backups: usize,
    pub last_auto_save_utc: Option<String>,
}

impl WorkspaceManager {
    pub fn new(root: PathBuf) -> Self {
        let mgr = Self {
            root,
            active_save: None,
            auto_save_interval_sec: 60,
            keep_backups: DEFAULT_KEEP_BACKUPS,
            last_auto_save_utc: None,
        };
        mgr.ensure_dirs();
        mgr
    }

    pub fn ensure_dirs(&self) {
        let _ = fs::create_dir_all(self.root.join("templates"));
        let _ = fs::create_dir_all(self.root.join("saves"));
    }

    pub fn set_root(&mut self, new_root: PathBuf) {
        self.root = new_root;
        self.ensure_dirs();
        self.active_save = None;
    }

    pub fn set_auto_save(&mut self, interval_sec: u64, keep_backups: usize) {
        self.auto_save_interval_sec = interval_sec.min(3600);
        self.keep_backups = keep_backups.clamp(1, MAX_KEEP_BACKUPS);
    }

    pub fn save_dir(&self, name: &str) -> Result<PathBuf, String> {
        let slug = sanitize_slug(name)?;
        Ok(self.root.join("saves").join(slug))
    }

    pub fn active_save_dir(&self) -> Result<PathBuf, String> {
        let name = self
            .active_save
            .as_deref()
            .ok_or_else(|| "no active save selected".to_string())?;
        self.save_dir(name)
    }

    /// Ensures an active save directory exists and returns its path.
    /// Reuses existing `"default"` save if present, otherwise creates one without overwriting.
    pub fn ensure_active_save(&mut self) -> Result<PathBuf, String> {
        if let Some(ref active) = self.active_save {
            let dir = self.save_dir(active)?;
            if dir.is_dir() {
                return Ok(dir);
            }
        }
        let default_dir = self.save_dir("default")?;
        if default_dir.is_dir() {
            self.active_save = Some("default".to_string());
            return Ok(default_dir);
        }
        let summary = self.create_save("default", None)?;
        Ok(PathBuf::from(summary.path))
    }

    pub fn create_save(
        &mut self,
        raw_name: &str,
        template_name: Option<&str>,
    ) -> Result<WorkspaceSaveSummary, String> {
        let slug = sanitize_slug(raw_name)?;
        let dir = self.root.join("saves").join(&slug);
        fs::create_dir_all(dir.join("templates")).map_err(|e| e.to_string())?;
        fs::create_dir_all(dir.join("snapshots")).map_err(|e| e.to_string())?;
        fs::create_dir_all(dir.join("backups")).map_err(|e| e.to_string())?;

        // Initialize plugins.json (optionally seeded from reusable settings template)
        let mut plugins_cfg = SavePluginsConfig::default();
        let mut template_settings = json!({});
        if let Some(tpl) = template_name.filter(|s| !s.trim().is_empty()) {
            let tpl_slug = sanitize_slug(tpl)?;
            let tpl_path = self.root.join("templates").join(format!("{tpl_slug}.json"));
            if tpl_path.is_file() {
                let raw = fs::read(&tpl_path).map_err(|e| e.to_string())?;
                let val: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
                if let Some(pc) = val.get("pluginsConfig") {
                    if let Ok(parsed) = serde_json::from_value::<SavePluginsConfig>(pc.clone()) {
                        plugins_cfg = parsed;
                    }
                }
                template_settings = val;
            }
        }

        if !dir.join("plugins.json").is_file() {
            let bytes = serde_json::to_vec_pretty(&plugins_cfg).map_err(|e| e.to_string())?;
            atomic_write_path(&dir.join("plugins.json"), &bytes).map_err(|e| e.to_string())?;
        }
        if !dir.join("session.json").is_file() {
            let initial_session = json!({
                "schemaVersion": 2,
                "name": slug,
                "createdUtc": Utc::now().to_rfc3339(),
                "updatedUtc": Utc::now().to_rfc3339(),
                "templateSettings": template_settings,
            });
            let bytes = serde_json::to_vec_pretty(&initial_session).map_err(|e| e.to_string())?;
            atomic_write_path(&dir.join("session.json"), &bytes).map_err(|e| e.to_string())?;
        }
        if !dir.join("journal.json").is_file() {
            let bytes = serde_json::to_vec_pretty(&json!({ "trades": [] })).map_err(|e| e.to_string())?;
            atomic_write_path(&dir.join("journal.json"), &bytes).map_err(|e| e.to_string())?;
        }
        if !dir.join("drawings.json").is_file() {
            let bytes = serde_json::to_vec_pretty(&json!({ "drawings": [] })).map_err(|e| e.to_string())?;
            atomic_write_path(&dir.join("drawings.json"), &bytes).map_err(|e| e.to_string())?;
        }
        self.write_checksums(&dir)?;
        self.active_save = Some(slug.clone());
        self.summarize_save(&slug)
    }

    pub fn switch_save(&mut self, name: &str) -> Result<WorkspaceSaveSummary, String> {
        let slug = sanitize_slug(name)?;
        let dir = self.root.join("saves").join(&slug);
        if !dir.is_dir() {
            return Err(format!("save '{slug}' does not exist"));
        }
        self.active_save = Some(slug.clone());
        self.summarize_save(&slug)
    }

    pub fn rename_save(&mut self, old_name: &str, new_name: &str) -> Result<WorkspaceSaveSummary, String> {
        let old_slug = sanitize_slug(old_name)?;
        let new_slug = sanitize_slug(new_name)?;
        let old_dir = self.root.join("saves").join(&old_slug);
        let new_dir = self.root.join("saves").join(&new_slug);
        if !old_dir.is_dir() {
            return Err(format!("save '{old_slug}' does not exist"));
        }
        if new_dir.exists() {
            return Err(format!("save '{new_slug}' already exists"));
        }
        fs::rename(&old_dir, &new_dir).map_err(|e| e.to_string())?;
        if self.active_save.as_deref() == Some(old_slug.as_str()) {
            self.active_save = Some(new_slug.clone());
        }
        self.summarize_save(&new_slug)
    }

    /// Deletes a session folder. When `delete_snapshots == false` and screenshots exist,
    /// safely moves `<save>/snapshots/` to `<root>/archived_snapshots/<slug>_<timestamp>/`
    /// before removing the session folder so no chart images are ever lost.
    pub fn delete_save(
        &mut self,
        name: &str,
        delete_snapshots: bool,
    ) -> Result<Option<PathBuf>, String> {
        let slug = sanitize_slug(name)?;
        let dir = self.root.join("saves").join(&slug);
        if !dir.is_dir() {
            return Err(format!("save '{slug}' does not exist"));
        }
        let mut archived_dir: Option<PathBuf> = None;
        let snaps_dir = dir.join("snapshots");
        if !delete_snapshots && snaps_dir.is_dir() {
            let has_files = fs::read_dir(&snaps_dir)
                .map(|mut rd| rd.next().is_some())
                .unwrap_or(false);
            if has_files {
                let archive_root = self.root.join("archived_snapshots");
                fs::create_dir_all(&archive_root).map_err(|e| e.to_string())?;
                let stamp = Utc::now().format("%Y%m%d_%H%M%S_%3f").to_string();
                let mut dst = archive_root.join(format!("{slug}_{stamp}"));
                let mut bump = 2u32;
                while dst.exists() {
                    dst = archive_root.join(format!("{slug}_{stamp}_{bump}"));
                    bump += 1;
                }
                if fs::rename(&snaps_dir, &dst).is_err() {
                    copy_dir_recursive(&snaps_dir, &dst)?;
                }
                archived_dir = Some(dst);
            }
        }
        let rm_res = fs::remove_dir_all(&dir);
        if self.active_save.as_deref() == Some(slug.as_str()) {
            self.active_save = None;
        }
        rm_res.map_err(|e| e.to_string())?;
        Ok(archived_dir)
    }

    /// Generates a unique standalone session slug (`<symbol>_<start_date>_<HHMMSS>`) for a new session.
    /// Falls back cleanly to `<symbol>_<date>_<HHMMSS>` if a non-ASCII preferred name sanitizes to empty.
    pub fn create_unique_session(
        &mut self,
        preferred_name: Option<&str>,
        symbol: &str,
        start_date: Option<&str>,
    ) -> Result<WorkspaceSaveSummary, String> {
        let fallback_name = {
            let date_part = start_date
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|| Utc::now().format("%Y-%m-%d").to_string());
            let time_part = Utc::now().format("%H%M%S").to_string();
            format!("{symbol}_{date_part}_{time_part}")
        };
        let base_slug = match preferred_name.filter(|s| !s.trim().is_empty()) {
            Some(n) => sanitize_slug(n).or_else(|_| sanitize_slug(&fallback_name))?,
            None => sanitize_slug(&fallback_name)?,
        };
        let mut candidate = base_slug.clone();
        let mut suffix = 2u32;
        while self.root.join("saves").join(&candidate).exists() {
            let trimmed_base: String = base_slug.chars().take(58).collect();
            candidate = format!("{trimmed_base}_{suffix}");
            suffix += 1;
        }
        self.create_save(&candidate, None)
    }

    pub fn save_template(&self, name: &str, settings_payload: Value) -> Result<PathBuf, String> {
        let slug = sanitize_slug(name)?;
        let path = self.root.join("templates").join(format!("{slug}.json"));
        let bytes = serde_json::to_vec_pretty(&settings_payload).map_err(|e| e.to_string())?;
        atomic_write_path(&path, &bytes).map_err(|e| e.to_string())?;
        Ok(path)
    }

    pub fn load_template(&self, name: &str) -> Result<Value, String> {
        let slug = sanitize_slug(name)?;
        let path = self.root.join("templates").join(format!("{slug}.json"));
        let bytes = fs::read(&path).map_err(|e| e.to_string())?;
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())
    }

    pub fn list_templates(&self) -> Vec<String> {
        let Ok(rd) = fs::read_dir(self.root.join("templates")) else {
            return Vec::new();
        };
        let mut out: Vec<String> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.extension().and_then(|x| x.to_str()) == Some("json") {
                    p.file_stem().and_then(|s| s.to_str()).map(str::to_string)
                } else {
                    None
                }
            })
            .collect();
        out.sort();
        out
    }

    pub fn write_save_file(&self, rel_path: &str, bytes: &[u8]) -> Result<PathBuf, String> {
        let dir = self.active_save_dir()?;
        let target = safe_join_relative(&dir, rel_path).map_err(|e| e.to_string())?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let tx_marker = dir.join(".checksum.pending");
        let _ = atomic_write_path(&tx_marker, rel_path.as_bytes());
        atomic_write_path(&target, bytes).map_err(|e| e.to_string())?;
        self.write_checksums(&dir)?;
        let _ = fs::remove_file(&tx_marker);
        Ok(target)
    }

    pub fn read_save_file(&self, rel_path: &str) -> Result<Option<Vec<u8>>, String> {
        let dir = self.active_save_dir()?;
        let target = safe_join_relative(&dir, rel_path).map_err(|e| e.to_string())?;
        if !target.is_file() {
            return Ok(None);
        }
        let bytes = fs::read(&target).map_err(|e| e.to_string())?;
        Ok(Some(bytes))
    }

    pub fn save_snapshot_png(&mut self, raw_name: &str, bytes: &[u8]) -> Result<String, String> {
        if !bytes.starts_with(b"\x89PNG") {
            return Err("snapshot data is not a valid PNG".to_string());
        }
        let dir = self.ensure_active_save()?;
        let snaps_dir = dir.join("snapshots");
        fs::create_dir_all(&snaps_dir).map_err(|e| e.to_string())?;
        let base = raw_name.trim_end_matches(".png").trim_end_matches(".PNG");
        let slug = sanitize_slug(base)?;
        let fname = format!("{slug}.png");
        let target = safe_join_relative(&snaps_dir, &fname).map_err(|e| e.to_string())?;
        atomic_write_path(&target, bytes).map_err(|e| e.to_string())?;
        Ok(target.to_string_lossy().to_string())
    }

    /// Writes immutable `ReplayMoment` sidecar JSON (`viewport_calibration`, `blind_ctx`, `contributions`)
    /// alongside `<active_save>/snapshots/<snap_id>.png`.
    pub fn save_snapshot_meta(&mut self, raw_id: &str, meta: &Value) -> Result<PathBuf, String> {
        let dir = self.ensure_active_save()?;
        let snaps_dir = dir.join("snapshots");
        fs::create_dir_all(&snaps_dir).map_err(|e| e.to_string())?;
        let base = raw_id
            .trim_end_matches(".json")
            .trim_end_matches(".png")
            .trim_end_matches(".PNG");
        let slug = sanitize_slug(base)?;
        let target = safe_join_relative(&snaps_dir, &format!("{slug}.json"))
            .map_err(|e| e.to_string())?;
        let bytes = serde_json::to_vec_pretty(meta).map_err(|e| e.to_string())?;
        atomic_write_path(&target, &bytes).map_err(|e| e.to_string())?;
        Ok(target)
    }

    pub fn read_snapshot_meta(&self, raw_id: &str) -> Result<Option<Value>, String> {
        let dir = self.active_save_dir()?;
        let base = raw_id
            .trim_end_matches(".json")
            .trim_end_matches(".png")
            .trim_end_matches(".PNG");
        let slug = sanitize_slug(base)?;
        let target = safe_join_relative(&dir.join("snapshots"), &format!("{slug}.json"))
            .map_err(|e| e.to_string())?;
        if !target.is_file() {
            return Ok(None);
        }
        let bytes = fs::read(&target).map_err(|e| e.to_string())?;
        let val = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        Ok(Some(val))
    }

    pub fn list_snapshots(&self, save_name: Option<&str>) -> Result<Vec<String>, String> {
        let dir = match save_name {
            Some(n) => self.save_dir(n)?,
            None => self.active_save_dir()?,
        };
        let snaps_dir = dir.join("snapshots");
        let Ok(rd) = fs::read_dir(&snaps_dir) else {
            return Ok(Vec::new());
        };
        let mut out: Vec<String> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.is_file()
                    && p.extension()
                        .and_then(|x| x.to_str())
                        .is_some_and(|x| x.eq_ignore_ascii_case("png"))
                {
                    Some(p.to_string_lossy().to_string())
                } else {
                    None
                }
            })
            .collect();
        out.sort();
        Ok(out)
    }

    pub fn read_save_plugins_config(&self, save_name: Option<&str>) -> Result<SavePluginsConfig, String> {
        let dir = match save_name {
            Some(n) => self.save_dir(n)?,
            None => self.active_save_dir()?,
        };
        let p = dir.join("plugins.json");
        if !p.is_file() {
            return Ok(SavePluginsConfig::default());
        }
        let bytes = fs::read(&p).map_err(|e| e.to_string())?;
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())
    }

    pub fn write_save_plugins_config(&self, cfg: &SavePluginsConfig, save_name: Option<&str>) -> Result<(), String> {
        let dir = match save_name {
            Some(n) => self.save_dir(n)?,
            None => self.active_save_dir()?,
        };
        if !dir.is_dir() {
            return Err("target save directory does not exist".to_string());
        }
        let target = safe_join_relative(&dir, "plugins.json").map_err(|e| e.to_string())?;
        let bytes = serde_json::to_vec_pretty(cfg).map_err(|e| e.to_string())?;
        let tx_marker = dir.join(".checksum.pending");
        let _ = atomic_write_path(&tx_marker, b"plugins.json");
        atomic_write_path(&target, &bytes).map_err(|e| e.to_string())?;
        self.write_checksums(&dir)?;
        let _ = fs::remove_file(&tx_marker);
        Ok(())
    }

    /// Recovers a save directory whose `checksums.sha256` disagrees with its primary files:
    /// 1. If `.checksum.pending` exists (crash right between atomic file write and checksum update)
    ///    and all core JSON files parse cleanly, rebuilds `checksums.sha256` preserving the newer write.
    /// 2. Otherwise quarantines the corrupt primary files under `corrupt_<timestamp>/` and restores
    ///    from the latest backup that passes SHA-256 verification.
    pub fn recover_save_if_needed(&self, dir: &Path) -> Result<Option<String>, String> {
        if self.verify_checksums(dir) {
            let _ = fs::remove_file(dir.join(".checksum.pending"));
            return Ok(None);
        }

        let tx_marker = dir.join(".checksum.pending");
        if tx_marker.is_file() {
            let all_valid_json = ["session.json", "journal.json", "drawings.json", "plugins.json"]
                .iter()
                .all(|f| {
                    let p = dir.join(f);
                    !p.is_file()
                        || fs::read(&p)
                            .ok()
                            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                            .is_some()
                });
            if all_valid_json {
                self.write_checksums(dir)?;
                let _ = fs::remove_file(&tx_marker);
                return Ok(Some("checksum-rebuilt".to_string()));
            }
        }

        let bdir = dir.join("backups");
        let Ok(rd) = fs::read_dir(&bdir) else {
            return Err("primary save checksum mismatch and no backups available".to_string());
        };
        let mut candidates: Vec<(String, PathBuf)> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.is_dir() {
                    let id = p.file_name().and_then(|s| s.to_str())?.to_string();
                    Some((id, p))
                } else {
                    None
                }
            })
            .collect();
        candidates.sort_by(|a, b| b.0.cmp(&a.0)); // newest first

        let Some((backup_id, snap_dir)) = candidates
            .into_iter()
            .find(|(_, p)| self.verify_checksums(p))
        else {
            return Err("primary save checksum mismatch and no valid backup found".to_string());
        };

        let qdir = dir.join(format!("corrupt_{}", Utc::now().format("%Y%m%d_%H%M%S_%3f")));
        let _ = fs::create_dir_all(&qdir);
        for f in ["session.json", "journal.json", "drawings.json", "plugins.json", "checksums.sha256"] {
            let p = dir.join(f);
            if p.is_file() {
                let _ = fs::copy(&p, qdir.join(f));
            }
        }
        for f in ["session.json", "journal.json", "drawings.json", "plugins.json"] {
            let src = snap_dir.join(f);
            if src.is_file() {
                let bytes = fs::read(&src).map_err(|e| e.to_string())?;
                atomic_write_path(&dir.join(f), &bytes).map_err(|e| e.to_string())?;
            }
        }
        let tpl_src = snap_dir.join("templates");
        if tpl_src.is_dir() {
            let tpl_dst = dir.join("templates");
            let _ = fs::create_dir_all(&tpl_dst);
            if let Ok(rd) = fs::read_dir(&tpl_src) {
                for ent in rd.flatten() {
                    let p = ent.path();
                    if p.is_file() {
                        if let Some(name) = p.file_name() {
                            if let Ok(bytes) = fs::read(&p) {
                                let _ = atomic_write_path(&tpl_dst.join(name), &bytes);
                            }
                        }
                    }
                }
            }
        }
        self.write_checksums(dir)?;
        let _ = fs::remove_file(&tx_marker);
        Ok(Some(backup_id))
    }

    /// Creates a verified checkpoint in `<save>/backups/snap_<timestamp>/` and prunes
    /// oldest entries beyond `self.keep_backups` (default `10`).
    /// Auto-recovers from `.checksum.pending` or latest valid backup if primary checksum fails!
    pub fn create_checkpoint(&mut self, is_auto: bool) -> Result<WorkspaceBackupEntry, String> {
        let dir = self.active_save_dir()?;
        if !self.verify_checksums(&dir) {
            self.recover_save_if_needed(&dir)?;
        }
        let backups_dir = dir.join("backups");
        fs::create_dir_all(&backups_dir).map_err(|e| e.to_string())?;

        let now = Utc::now();
        let prefix = if is_auto { "auto" } else { "manual" };
        let id = format!("snap_{}_{}", now.format("%Y%m%d_%H%M%S_%3f"), prefix);
        let snap_dir = backups_dir.join(&id);
        fs::create_dir_all(&snap_dir).map_err(|e| e.to_string())?;

        let tracked_files = ["session.json", "journal.json", "drawings.json", "plugins.json", "checksums.sha256"];
        let mut count = 0usize;
        for f in tracked_files {
            let src = dir.join(f);
            if src.is_file() {
                fs::copy(&src, snap_dir.join(f)).map_err(|e| e.to_string())?;
                count += 1;
            }
        }
        let tpl_src = dir.join("templates");
        if tpl_src.is_dir() {
            let tpl_dst = snap_dir.join("templates");
            let _ = fs::create_dir_all(&tpl_dst);
            if let Ok(rd) = fs::read_dir(&tpl_src) {
                for ent in rd.flatten() {
                    let p = ent.path();
                    if p.is_file() {
                        if let Some(name) = p.file_name() {
                            let _ = fs::copy(&p, tpl_dst.join(name));
                            count += 1;
                        }
                    }
                }
            }
        }

        // Rotate: keep latest `self.keep_backups` checkpoints
        let mut entries = self.list_backups(None)?;
        if entries.len() > self.keep_backups {
            entries.sort_by(|a, b| a.id.cmp(&b.id));
            let drop_n = entries.len() - self.keep_backups;
            for old in entries.into_iter().take(drop_n) {
                let _ = fs::remove_dir_all(&old.path);
            }
        }

        let created_utc = now.to_rfc3339();
        if is_auto {
            self.last_auto_save_utc = Some(created_utc.clone());
        }
        Ok(WorkspaceBackupEntry {
            id,
            path: snap_dir.to_string_lossy().to_string(),
            created_utc,
            file_count: count,
        })
    }

    pub fn list_backups(&self, save_name: Option<&str>) -> Result<Vec<WorkspaceBackupEntry>, String> {
        let dir = match save_name {
            Some(n) => self.save_dir(n)?,
            None => self.active_save_dir()?,
        };
        let bdir = dir.join("backups");
        let Ok(rd) = fs::read_dir(&bdir) else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_dir() {
                let id = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
                let count = fs::read_dir(&p).map(|r| r.count()).unwrap_or(0);
                let created_utc = ent
                    .metadata()
                    .and_then(|m| m.modified())
                    .map(|st| {
                        let dt: chrono::DateTime<Utc> = st.into();
                        dt.to_rfc3339()
                    })
                    .unwrap_or_default();
                out.push(WorkspaceBackupEntry {
                    id,
                    path: p.to_string_lossy().to_string(),
                    created_utc,
                    file_count: count,
                });
            }
        }
        out.sort_by(|a, b| b.id.cmp(&a.id)); // newest first
        Ok(out)
    }

    pub fn restore_backup(&self, backup_id: &str) -> Result<(), String> {
        let slug = sanitize_slug(backup_id)?;
        let dir = self.active_save_dir()?;
        let snap_dir = dir.join("backups").join(&slug);
        if !snap_dir.is_dir() {
            return Err(format!("backup '{slug}' not found"));
        }
        if !self.verify_checksums(&snap_dir) {
            return Err(format!("backup '{slug}' failed SHA-256 verification — refusing to restore"));
        }
        let pending_marker = dir.join(".checksum.pending");
        let _ = atomic_write_path(&pending_marker, b"restore_backup");
        for f in ["session.json", "journal.json", "drawings.json", "plugins.json"] {
            let src = snap_dir.join(f);
            if src.is_file() {
                let bytes = fs::read(&src).map_err(|e| e.to_string())?;
                atomic_write_path(&dir.join(f), &bytes).map_err(|e| e.to_string())?;
            }
        }
        let tpl_src = snap_dir.join("templates");
        if tpl_src.is_dir() {
            let tpl_dst = dir.join("templates");
            let _ = fs::create_dir_all(&tpl_dst);
            if let Ok(rd) = fs::read_dir(&tpl_src) {
                for ent in rd.flatten() {
                    let p = ent.path();
                    if p.is_file() {
                        if let Some(name) = p.file_name() {
                            let bytes = fs::read(&p).map_err(|e| e.to_string())?;
                            let _ = atomic_write_path(&tpl_dst.join(name), &bytes);
                        }
                    }
                }
            }
        }
        self.write_checksums(&dir)?;
        let _ = fs::remove_file(&pending_marker);
        Ok(())
    }

    pub fn write_checksums(&self, dir: &Path) -> Result<(), String> {
        let mut lines = Vec::new();
        for f in ["session.json", "journal.json", "drawings.json", "plugins.json"] {
            let p = dir.join(f);
            if p.is_file() {
                let bytes = fs::read(&p).map_err(|e| e.to_string())?;
                lines.push(format!("{}  {f}", sha256_hex(&bytes)));
            }
        }
        let content = lines.join("\n") + "\n";
        atomic_write_path(&dir.join("checksums.sha256"), content.as_bytes())
            .map_err(|e| e.to_string())
    }

    pub fn verify_checksums(&self, dir: &Path) -> bool {
        let ck_path = dir.join("checksums.sha256");
        if !ck_path.is_file() {
            // Fail closed if core save files exist without a checksum manifest
            return !["session.json", "journal.json", "drawings.json", "plugins.json"]
                .iter()
                .any(|f| dir.join(f).is_file());
        }
        let Ok(content) = fs::read_to_string(&ck_path) else {
            return false;
        };
        let mut verified = std::collections::HashSet::<String>::new();
        for line in content.lines().filter(|l| !l.trim().is_empty()) {
            let Some((expected, name)) = line.split_once("  ") else {
                return false;
            };
            let trimmed_name = name.trim();
            let Ok(target) = safe_join_relative(dir, trimmed_name) else {
                return false;
            };
            let Ok(bytes) = fs::read(&target) else {
                return false;
            };
            if sha256_hex(&bytes) != expected.trim() {
                return false;
            }
            verified.insert(trimmed_name.to_string());
        }
        // Reject empty/partial manifests whenever core save files exist on disk.
        for core_file in ["session.json", "journal.json", "drawings.json", "plugins.json"] {
            if dir.join(core_file).is_file() && !verified.contains(core_file) {
                return false;
            }
        }
        true
    }

    pub fn summarize_save(&self, slug: &str) -> Result<WorkspaceSaveSummary, String> {
        let dir = self.root.join("saves").join(slug);
        if !dir.is_dir() {
            return Err(format!("save '{slug}' not found"));
        }
        let updated_utc = fs::metadata(dir.join("session.json"))
            .or_else(|_| fs::metadata(&dir))
            .and_then(|m| m.modified())
            .map(|st| {
                let dt: chrono::DateTime<Utc> = st.into();
                dt.to_rfc3339()
            })
            .ok();
        let backup_count = self.list_backups(Some(slug)).map(|v| v.len()).unwrap_or(0);
        let snapshot_count = self.list_snapshots(Some(slug)).map(|v| v.len()).unwrap_or(0);
        Ok(WorkspaceSaveSummary {
            name: slug.to_string(),
            path: dir.to_string_lossy().to_string(),
            updated_utc,
            backup_count,
            snapshot_count,
            has_session: dir.join("session.json").is_file(),
            has_journal: dir.join("journal.json").is_file(),
            has_drawings: dir.join("drawings.json").is_file(),
            checksum_ok: self.verify_checksums(&dir),
        })
    }

    pub fn status(&self) -> WorkspaceStatusDto {
        let mut saves = Vec::new();
        if let Ok(rd) = fs::read_dir(self.root.join("saves")) {
            let mut names: Vec<String> = rd
                .flatten()
                .filter_map(|e| {
                    let p = e.path();
                    if p.is_dir() {
                        p.file_name().and_then(|s| s.to_str()).map(str::to_string)
                    } else {
                        None
                    }
                })
                .collect();
            names.sort();
            for n in names {
                if let Ok(s) = self.summarize_save(&n) {
                    saves.push(s);
                }
            }
        }
        WorkspaceStatusDto {
            root: self.root.to_string_lossy().to_string(),
            active_save: self.active_save.clone(),
            auto_save_interval_sec: self.auto_save_interval_sec,
            keep_backups: self.keep_backups,
            last_auto_save_utc: self.last_auto_save_utc.clone(),
            saves,
            templates: self.list_templates(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_session_creation_and_delete_archive_option() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".test-tmp")
            .join(format!(
                "mt5td_ws_test_{}_{}",
                std::process::id(),
                Utc::now().timestamp_nanos_opt().unwrap_or(0)
            ));
        let mut ws = WorkspaceManager::new(base.clone());
        let s1 = ws.create_unique_session(Some("Gold-NY"), "XAUUSD", Some("2024-06-01")).unwrap();
        let s2 = ws.create_unique_session(Some("Gold-NY"), "XAUUSD", Some("2024-06-01")).unwrap();
        assert_ne!(s1.name, s2.name);

        let png = b"\x89PNG\r\n\x1a\nfake";
        ws.save_snapshot_png("entry_1", png).unwrap();
        ws.save_snapshot_meta("entry_1", &json!({ "snapId": "entry_1", "blindMode": true })).unwrap();
        assert!(ws.read_snapshot_meta("entry_1").unwrap().is_some());

        // Delete keeping screenshots -> moves snapshots/ to archived_snapshots/
        let archived = ws.delete_save(&s2.name, false).unwrap();
        let arch_dir = archived.expect("archived_snapshots dir expected");
        assert!(arch_dir.join("entry_1.png").is_file());
        assert!(arch_dir.join("entry_1.json").is_file());
        assert!(!PathBuf::from(&s2.path).exists());

        // Delete WITH screenshots -> removes folder entirely
        let none_arch = ws.delete_save(&s1.name, true).unwrap();
        assert!(none_arch.is_none());
        assert!(!PathBuf::from(&s1.path).exists());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn checksum_crash_pending_and_backup_auto_recovery() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".test-tmp")
            .join(format!(
                "mt5td_ws_rec_{}_{}",
                std::process::id(),
                Utc::now().timestamp_nanos_opt().unwrap_or(0)
            ));
        let mut ws = WorkspaceManager::new(base.clone());
        let saved = ws.create_save("rec-save", None).unwrap();
        let save_dir = PathBuf::from(&saved.path);
        ws.create_checkpoint(false).unwrap();

        // Case A: crash between atomic journal write and checksum update (.checksum.pending present)
        let pending_body = br#"{"trades":[{"id":"new1"}]}"#;
        atomic_write_path(&save_dir.join(".checksum.pending"), b"journal.json").unwrap();
        atomic_write_path(&save_dir.join("journal.json"), pending_body).unwrap();
        assert!(!ws.verify_checksums(&save_dir));
        let rec_a = ws.recover_save_if_needed(&save_dir).unwrap();
        assert_eq!(rec_a.as_deref(), Some("checksum-rebuilt"));
        assert!(ws.verify_checksums(&save_dir));
        assert_eq!(fs::read(save_dir.join("journal.json")).unwrap(), pending_body);

        // Save healthy checkpoint with new1
        ws.create_checkpoint(false).unwrap();

        // Case B: corrupt primary journal.json without pending marker -> auto-recovers from valid backup
        fs::write(save_dir.join("journal.json"), b"{corrupt").unwrap();
        assert!(!ws.verify_checksums(&save_dir));
        ws.create_checkpoint(true).expect("checkpoint must auto-recover instead of staying locked out");
        assert!(ws.verify_checksums(&save_dir));
        assert_eq!(fs::read(save_dir.join("journal.json")).unwrap(), pending_body);
        let has_quarantine = fs::read_dir(&save_dir)
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with("corrupt_"));
        assert!(has_quarantine, "corrupt primary snapshot must be quarantined");

        let _ = fs::remove_dir_all(&base);
    }
}
