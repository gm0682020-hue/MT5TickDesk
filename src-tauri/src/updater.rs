//! Automated update manager for MT5TickDesk:
//! - App self-update via `tauri-plugin-updater` (Ed25519 minisign, `latest.json`)
//! - Official plugin pack auto-update via `registry.json` (Ed25519 `.sig` + SHA-256)
//! - Pre-update atomic backup (settings, plugins, bundled `.ex5`, active workspace checkpoint)
//! - Pending update health-check flag + Retry / Rollback support
//! - MT5 Expert Advisor `.ex5` version mismatch detection & auto-copy

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use cleanreplay_core::ReplayState;
use cleanreplay_plugins::manifest::is_valid_plugin_id;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::UpdaterExt;

use crate::plugin_pkg::{
    commit_update, download_https_to_file, inspect_mtdplug_manifest,
    rollback_update, stage_and_swap_mtdplug_ex, verify_minisign_signature,
    OFFICIAL_PLUGIN_PUBKEY_B64,
};
use crate::state::AppState;

pub const OFFICIAL_REGISTRY_URL: &str =
    "https://github.com/gm0682020-hue/MT5TickDesk/releases/latest/download/registry.json";
pub const OFFICIAL_REGISTRY_SIG_URL: &str =
    "https://github.com/gm0682020-hue/MT5TickDesk/releases/latest/download/registry.json.sig";
pub const OFFICIAL_RELEASE_PREFIX: &str =
    "https://github.com/gm0682020-hue/MT5TickDesk/releases/download/";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfficialRegistryPlugin {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub api_version: Option<String>,
    #[serde(default)]
    pub min_app_version: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub repository: Option<String>,
    pub package_url: String,
    pub signature_url: String,
    pub sha256: String,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub changelog: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfficialPluginRegistry {
    #[serde(default)]
    pub schema_version: u32,
    pub app_version: String,
    pub release_tag: String,
    #[serde(default)]
    pub generated_at: Option<String>,
    #[serde(default)]
    pub plugins: Vec<OfficialRegistryPlugin>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfficialPluginUpdateItem {
    pub id: String,
    pub name: String,
    pub installed_version: Option<String>,
    pub available_version: String,
    pub package_url: String,
    pub signature_url: String,
    pub sha256: String,
    pub pinned: bool,
    pub requires_approval: bool,
    pub new_permissions: Vec<String>,
    pub changelog: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub available: bool,
    pub version: Option<String>,
    pub body: Option<String>,
    pub date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingUpdateState {
    pub from_version: String,
    pub to_version: String,
    pub backup_dir: String,
    pub created_at_utc_ms: i64,
    #[serde(default)]
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSummary {
    pub backup_dir: String,
    pub version: String,
    pub created_at_utc_ms: i64,
    pub plugins_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EaSyncStatus {
    pub app_version: String,
    pub ea_version: Option<String>,
    pub outdated: bool,
    pub updated_terminals: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatusDto {
    pub current_version: String,
    pub has_backup: bool,
    pub latest_backup_version: Option<String>,
    pub pending_update: Option<PendingUpdateState>,
    pub ea_outdated: bool,
    pub ea_version: Option<String>,
}

fn now_utc_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Strict semver comparison (`remote > local`), honoring prerelease ordering (e.g. `3.0.0-rc.1 < 3.0.0`).
/// Fails closed (`false`) if either string is not valid semver.
pub fn is_newer_version(remote: &str, local: &str) -> bool {
    fn norm(s: &str) -> &str {
        s.trim().trim_start_matches(['v', 'V'])
    }
    let (Ok(r), Ok(l)) = (
        semver::Version::parse(norm(remote)),
        semver::Version::parse(norm(local)),
    ) else {
        return false;
    };
    r > l
}

fn backups_root(config_dir: &Path) -> PathBuf {
    config_dir.join("backups")
}

fn pending_update_path(config_dir: &Path) -> PathBuf {
    config_dir.join("pending_update.json")
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<usize, String> {
    if !src.is_dir() {
        return Ok(0);
    }
    fs::create_dir_all(dst).map_err(|e| format!("create dir {}: {e}", dst.display()))?;
    let mut count = 0usize;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') {
            continue;
        }
        let sp = entry.path();
        let dp = dst.join(&name);
        if sp.is_dir() {
            count += copy_dir_recursive(&sp, &dp)?;
        } else if sp.is_file() {
            fs::copy(&sp, &dp).map_err(|e| format!("copy {}: {e}", sp.display()))?;
            count += 1;
        }
    }
    Ok(count)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OfficialPluginUpdateResult {
    pub updated: Vec<String>,
    pub skipped_pinned: Vec<String>,
}

/// Discovers local MetaTrader 5 terminal roots on Windows (`%APPDATA%\MetaQuotes\Terminal\<32-hex>`)
/// and Unix (Wine / Bottles / CrossOver prefixes mirroring `packaging/linux/install-mt5.sh`).
pub fn discover_mt5_terminal_roots() -> Vec<PathBuf> {
    #[allow(unused_mut)]
    let mut roots = Vec::new();
    #[cfg(target_os = "windows")]
    if let Ok(appdata) = std::env::var("APPDATA") {
        let term_root = PathBuf::from(appdata).join("MetaQuotes").join("Terminal");
        collect_hex32_terminal_roots(&term_root, &mut roots);
    }
    #[cfg(unix)]
    if let Some(home) = std::env::var_os("HOME") {
        roots.extend(discover_unix_mt5_roots_under(Path::new(&home)));
    }
    roots
}

fn collect_hex32_terminal_roots(term_root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(term_root) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_string();
        if name == "Common" || name == "Community" {
            continue;
        }
        let is_hex32 = name.len() == 32 && name.bytes().all(|b| b.is_ascii_hexdigit());
        if is_hex32 && p.join("MQL5").join("Experts").is_dir() && !out.contains(&p) {
            out.push(p);
        }
    }
}

#[allow(dead_code)]
fn discover_unix_mt5_roots_under(home: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let user_roots = [
        home.join(".wine").join("drive_c").join("users"),
        home.join(".mt5").join("drive_c").join("users"),
    ];
    for users_dir in user_roots {
        if let Ok(users) = fs::read_dir(users_dir) {
            for u in users.flatten() {
                let term_root = u
                    .path()
                    .join("AppData")
                    .join("Roaming")
                    .join("MetaQuotes")
                    .join("Terminal");
                collect_hex32_terminal_roots(&term_root, &mut roots);
            }
        }
    }
    let bottle_roots = [
        home.join(".var/app/com.usebottles.bottles/data/bottles/bottles"),
        home.join(".local/share/bottles/bottles"),
        home.join("CrossOver/Bottles"),
        home.join(".cxoffice"),
    ];
    for b_root in bottle_roots {
        if let Ok(bottles) = fs::read_dir(b_root) {
            for bottle in bottles.flatten() {
                let users_dir = bottle.path().join("drive_c").join("users");
                if let Ok(users) = fs::read_dir(users_dir) {
                    for u in users.flatten() {
                        let term_root = u
                            .path()
                            .join("AppData")
                            .join("Roaming")
                            .join("MetaQuotes")
                            .join("Terminal");
                        collect_hex32_terminal_roots(&term_root, &mut roots);
                    }
                }
            }
        }
    }
    roots
}

fn find_bundled_mt5_dir() -> Option<PathBuf> {
    let mut cands = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            cands.push(dir.join("resources").join("mt5"));
            cands.push(dir.join("..").join("lib").join("MT5TickDesk").join("resources").join("mt5"));
        }
    }
    #[cfg(target_os = "linux")]
    {
        cands.push(PathBuf::from("/usr/share/cleanreplay/mt5"));
        cands.push(PathBuf::from("/usr/lib/MT5TickDesk/resources/mt5"));
    }
    #[cfg(debug_assertions)]
    if let Some(repo_root) = Path::new(env!("CARGO_MANIFEST_DIR")).parent() {
        cands.push(repo_root.join("src-tauri").join("resources").join("mt5"));
    }
    cands
        .into_iter()
        .find(|p| p.join("MT5TickDesk.ex5").is_file())
}

/// Copies bundled `MT5TickDesk.ex5` and `CleanReplayHelper.ex5` into all detected MT5 terminals.
pub fn sync_bundled_mt5_ex5(source_dir: Option<&Path>) -> Result<Vec<String>, String> {
    let src = source_dir
        .map(PathBuf::from)
        .or_else(find_bundled_mt5_dir)
        .ok_or_else(|| "bundled MT5 .ex5 resources not found".to_string())?;
    let ea_src = src.join("MT5TickDesk.ex5");
    let helper_src = src.join("CleanReplayHelper.ex5");
    if !ea_src.is_file() {
        return Err("bundled MT5TickDesk.ex5 missing".to_string());
    }

    let mut updated = Vec::new();
    for root in discover_mt5_terminal_roots() {
        let experts_dir = root.join("MQL5").join("Experts");
        let helpers_dir = root.join("MQL5").join("Indicators").join("CleanReplay");
        fs::create_dir_all(&experts_dir).map_err(|e| e.to_string())?;
        fs::create_dir_all(&helpers_dir).map_err(|e| e.to_string())?;
        fs::copy(&ea_src, experts_dir.join("MT5TickDesk.ex5"))
            .map_err(|e| format!("failed copying MT5TickDesk.ex5: {e}"))?;
        if helper_src.is_file() {
            fs::copy(&helper_src, helpers_dir.join("CleanReplayHelper.ex5"))
                .map_err(|e| format!("failed copying CleanReplayHelper.ex5: {e}"))?;
        }
        updated.push(root.display().to_string());
    }
    Ok(updated)
}

/// Creates a pre-update backup snapshot of settings, installed plugins, bundled `.ex5`s,
/// and triggers a workspace checkpoint if a save is active.
pub fn create_pre_update_backup(state: &AppState) -> Result<BackupSummary, String> {
    let cur_ver = env!("CARGO_PKG_VERSION").to_string();
    let ts = now_utc_ms();
    let root = backups_root(&state.shared.config_dir);
    // Timestamp-first directory name ensures lexicographic sort == chronological order (fixes 2.1.10 < 2.1.4)
    let bdir = root.join(format!("pre-update-{ts}-{cur_ver}"));
    fs::create_dir_all(&bdir).map_err(|e| e.to_string())?;

    for file_name in ["settings.json", "disabled-plugins.json", "fs-grants.json"] {
        let sp = state.shared.config_dir.join(file_name);
        if sp.is_file() {
            let bytes = fs::read(&sp).map_err(|e| format!("backup read {file_name} failed: {e}"))?;
            cleanreplay_core::seams::atomic_write_path(&bdir.join(file_name), &bytes)
                .map_err(|e| format!("backup write {file_name} failed: {e}"))?;
        }
    }

    let plugins_bak = bdir.join("plugins");
    let _ = copy_dir_recursive(&state.shared.plugins_dir, &plugins_bak)?;
    let plugins_count = fs::read_dir(&plugins_bak)
        .map(|it| it.flatten().filter(|e| e.path().is_dir()).count())
        .unwrap_or(0);

    if let Some(mt5_src) = find_bundled_mt5_dir() {
        let mt5_bak = bdir.join("mt5");
        let _ = fs::create_dir_all(&mt5_bak);
        for f in ["MT5TickDesk.ex5", "CleanReplayHelper.ex5"] {
            let sp = mt5_src.join(f);
            if sp.is_file() {
                let _ = fs::copy(&sp, mt5_bak.join(f));
            }
        }
    }

    // Also flush a quick workspace checkpoint (non-fatal if no save active)
    if let Ok(mut ws) = state.shared.workspace.lock() {
        if ws.active_save.is_some() {
            let _ = ws.create_checkpoint(true);
        }
    }

    let summary = BackupSummary {
        backup_dir: bdir.display().to_string(),
        version: cur_ver,
        created_at_utc_ms: ts,
        plugins_count,
    };
    let meta_bytes = serde_json::to_vec_pretty(&summary).map_err(|e| e.to_string())?;
    cleanreplay_core::seams::atomic_write_path(&bdir.join("meta.json"), &meta_bytes)
        .map_err(|e| e.to_string())?;

    // Keep only latest 5 pre-update backups so disk stays clean
    let mut all_dirs: Vec<PathBuf> = fs::read_dir(&root)
        .map(|it| {
            it.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir() && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("pre-update-")))
                .collect()
        })
        .unwrap_or_default();
    all_dirs.sort();
    while all_dirs.len() > 5 {
        let oldest = all_dirs.remove(0);
        let _ = fs::remove_dir_all(oldest);
    }

    Ok(summary)
}

pub fn latest_pre_update_backup(config_dir: &Path) -> Option<BackupSummary> {
    let root = backups_root(config_dir);
    let mut dirs: Vec<PathBuf> = fs::read_dir(&root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("pre-update-")))
        .collect();
    dirs.sort();
    let newest = dirs.pop()?;
    let meta_raw = fs::read_to_string(newest.join("meta.json")).ok()?;
    serde_json::from_str(&meta_raw).ok()
}

pub fn read_pending_update(config_dir: &Path) -> Option<PendingUpdateState> {
    let raw = fs::read_to_string(pending_update_path(config_dir)).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn write_pending_update(config_dir: &Path, pending: &PendingUpdateState) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(pending).map_err(|e| e.to_string())?;
    cleanreplay_core::seams::atomic_write_path(&pending_update_path(config_dir), &bytes)
        .map_err(|e| e.to_string())
}

pub fn clear_pending_update(config_dir: &Path) {
    let _ = fs::remove_file(pending_update_path(config_dir));
}

/// Restores settings, disabled list, plugins, and previous `.ex5` files from the latest backup.
pub fn rollback_last_update(state: &AppState) -> Result<BackupSummary, String> {
    let backup = latest_pre_update_backup(&state.shared.config_dir)
        .ok_or_else(|| "no pre-update backup found".to_string())?;
    let bdir = PathBuf::from(&backup.backup_dir);

    // Restore plugins first so a failed plugin swap never leaves config files half-rolled-back.
    let plugins_bak = bdir.join("plugins");
    if plugins_bak.is_dir() {
        let tmp_prev = state.shared.plugins_dir.with_extension("rollback-prev");
        let _ = fs::remove_dir_all(&tmp_prev);
        if state.shared.plugins_dir.is_dir() {
            fs::rename(&state.shared.plugins_dir, &tmp_prev).map_err(|e| e.to_string())?;
        }
        if let Err(e) = copy_dir_recursive(&plugins_bak, &state.shared.plugins_dir) {
            let _ = fs::remove_dir_all(&state.shared.plugins_dir);
            if tmp_prev.is_dir() {
                let _ = fs::rename(&tmp_prev, &state.shared.plugins_dir);
            }
            return Err(format!("rollback plugin restore failed: {e}"));
        }
        let _ = fs::remove_dir_all(&tmp_prev);
    }

    for file_name in ["settings.json", "disabled-plugins.json", "fs-grants.json"] {
        let sp = bdir.join(file_name);
        if sp.is_file() {
            let bytes = fs::read(&sp).map_err(|e| format!("rollback read {file_name} failed: {e}"))?;
            cleanreplay_core::seams::atomic_write_path(&state.shared.config_dir.join(file_name), &bytes)
                .map_err(|e| format!("rollback write {file_name} failed: {e}"))?;
        }
    }

    // Reload rolled-back settings and disabled-plugins into in-memory state so subsequent saves don't clobber them.
    if let Ok(raw) = fs::read_to_string(state.shared.config_dir.join("settings.json")) {
        if let Ok(parsed) = serde_json::from_str(&raw) {
            *state.shared.settings.lock().unwrap_or_else(|e| e.into_inner()) = parsed;
        }
    }
    if let Ok(raw) = fs::read_to_string(state.shared.config_dir.join("disabled-plugins.json")) {
        if let Ok(parsed) = serde_json::from_str(&raw) {
            *state.shared.disabled_plugins.lock().unwrap_or_else(|e| e.into_inner()) = parsed;
        }
    }

    let mt5_bak = bdir.join("mt5");
    if mt5_bak.is_dir() {
        let _ = sync_bundled_mt5_ex5(Some(&mt5_bak));
    }

    clear_pending_update(&state.shared.config_dir);
    let _ = state.initialize_plugins();
    state.shared.emit_json(
        "toast:notice",
        serde_json::json!({
            "pluginId": null,
            "text": format!("Rolled back settings, plugins & MT5 bridge to v{}. Restart MT5 if open.", backup.version)
        }),
    );
    Ok(backup)
}

pub fn update_status(state: &AppState) -> UpdateStatusDto {
    let cur_ver = env!("CARGO_PKG_VERSION").to_string();
    let latest_bak = latest_pre_update_backup(&state.shared.config_dir);
    let pending = read_pending_update(&state.shared.config_dir);
    let ea_ver = state
        .shared
        .mailbox
        .lock().unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|mb| mb.last_heartbeat())
        .and_then(|hb| hb.ea_version.clone());
    let ea_outdated = ea_ver
        .as_deref()
        .is_some_and(|v| is_newer_version(&cur_ver, v));
    UpdateStatusDto {
        current_version: cur_ver,
        has_backup: latest_bak.is_some(),
        latest_backup_version: latest_bak.map(|b| b.version),
        pending_update: pending,
        ea_outdated,
        ea_version: ea_ver,
    }
}

pub fn fetch_official_registry(config_dir: &Path) -> Result<OfficialPluginRegistry, String> {
    let ts = now_utc_ms();
    let tmp_json = config_dir.join(".staging").join(format!("registry-{ts}.json"));
    let tmp_sig = config_dir.join(".staging").join(format!("registry-{ts}.json.sig"));
    let res = (|| -> Result<(Vec<u8>, String), String> {
        download_https_to_file(OFFICIAL_REGISTRY_URL, &tmp_json, 1024 * 1024, None)?;
        download_https_to_file(OFFICIAL_REGISTRY_SIG_URL, &tmp_sig, 16 * 1024, None)?;
        let raw_bytes = fs::read(&tmp_json).map_err(|e| e.to_string())?;
        let sig_text = fs::read_to_string(&tmp_sig).map_err(|e| e.to_string())?;
        Ok((raw_bytes, sig_text))
    })();
    let _ = fs::remove_file(&tmp_json);
    let _ = fs::remove_file(&tmp_sig);
    let (raw_bytes, sig_text) = res?;
    let _ = fs::remove_file(&tmp_json);
    let _ = fs::remove_file(&tmp_sig);

    // Mandatory Ed25519 signature verification on registry.json itself before parsing!
    verify_minisign_signature(&raw_bytes, &sig_text, OFFICIAL_PLUGIN_PUBKEY_B64)?;

    let reg: OfficialPluginRegistry =
        serde_json::from_slice(&raw_bytes).map_err(|e| format!("invalid official registry JSON: {e}"))?;
    let mut seen = HashSet::new();
    for p in &reg.plugins {
        if !is_valid_plugin_id(&p.id) {
            return Err(format!("registry contains invalid plugin id '{}'", p.id));
        }
        if !seen.insert(&p.id) {
            return Err(format!("registry contains duplicate plugin id '{}'", p.id));
        }
        if !p.package_url.starts_with(OFFICIAL_RELEASE_PREFIX)
            || !p.signature_url.starts_with(OFFICIAL_RELEASE_PREFIX)
        {
            return Err(format!(
                "registry entry '{}' points outside official release host prefix",
                p.id
            ));
        }
    }
    Ok(reg)
}

pub fn check_official_plugin_updates(state: &AppState) -> Result<Vec<OfficialPluginUpdateItem>, String> {
    let reg = fetch_official_registry(&state.shared.config_dir)?;
    let manifests = state.shared.manifests.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let pinned: HashSet<String> = state
        .shared
        .settings
        .lock().unwrap_or_else(|e| e.into_inner())
        .pinned_plugins
        .iter()
        .cloned()
        .collect();

    let cur_app_ver = env!("CARGO_PKG_VERSION");
    let mut out = Vec::new();
    for item in reg.plugins {
        let Some(installed) = manifests.get(&item.id) else {
            continue;
        };
        if !is_newer_version(&item.version, &installed.version) {
            continue;
        }
        // Enforce minAppVersion so newer plugin APIs never auto-install onto an older host
        if let Some(ref min_app) = item.min_app_version {
            if is_newer_version(min_app, cur_app_ver) {
                continue;
            }
        }
        let existing_perms: HashSet<String> = installed
            .permissions
            .iter()
            .map(|p| p.as_str().to_string())
            .collect();
        let new_perms: Vec<String> = item
            .permissions
            .iter()
            .filter(|perm| !existing_perms.contains(*perm))
            .cloned()
            .collect();
        let requires_approval = !new_perms.is_empty();
        out.push(OfficialPluginUpdateItem {
            id: item.id.clone(),
            name: item.name,
            installed_version: Some(installed.version.clone()),
            available_version: item.version,
            package_url: item.package_url,
            signature_url: item.signature_url,
            sha256: item.sha256,
            pinned: pinned.contains(&item.id),
            requires_approval,
            new_permissions: new_perms,
            changelog: item.changelog,
        });
    }
    Ok(out)
}

/// Downloads, verifies **both SHA-256 and Ed25519 minisign signature**, stages, and swaps
/// official plugin updates. Never swaps while replay is `Playing`!
/// Emits explicit `skipped_pinned` info via `plugins:update_summary` and returns updated IDs.
pub fn update_official_plugins(
    state: &AppState,
    plugin_ids: Option<Vec<String>>,
    approved_new_perms_ids: Option<Vec<String>>,
) -> Result<Vec<String>, String> {
    let res = update_official_plugins_detailed(state, plugin_ids, approved_new_perms_ids)?;
    Ok(res.updated)
}

pub fn update_official_plugins_detailed(
    state: &AppState,
    plugin_ids: Option<Vec<String>>,
    approved_new_perms_ids: Option<Vec<String>>,
) -> Result<OfficialPluginUpdateResult, String> {
    if state.shared.replay.lock().unwrap_or_else(|e| e.into_inner()).state() == ReplayState::Playing {
        return Err("Pause replay before updating plugins.".to_string());
    }

    let updates = check_official_plugin_updates(state)?;
    let filter_set: Option<HashSet<String>> = plugin_ids.map(|v| v.into_iter().collect());
    let approved_set: HashSet<String> = approved_new_perms_ids
        .unwrap_or_default()
        .into_iter()
        .collect();

    let mut skipped_pinned = Vec::new();
    let mut targets = Vec::new();
    for u in updates {
        if filter_set.as_ref().is_some_and(|f| !f.contains(&u.id)) {
            continue;
        }
        if u.pinned {
            skipped_pinned.push(u.id);
            continue;
        }
        if !u.requires_approval || approved_set.contains(&u.id) {
            targets.push(u);
        }
    }

    if !skipped_pinned.is_empty() {
        let msg = format!(
            "Skipped pinned plugin update(s) (skipped_pinned): {}",
            skipped_pinned.join(", ")
        );
        state.shared.logger.info("updater", &msg);
        state.shared.emit_json(
            "toast:notice",
            serde_json::json!({ "pluginId": null, "text": msg }),
        );
    }

    if targets.is_empty() {
        state.shared.emit_json(
            "plugins:update_summary",
            serde_json::json!({
                "updated": Vec::<String>::new(),
                "skipped_pinned": skipped_pinned,
            }),
        );
        return Ok(OfficialPluginUpdateResult {
            updated: Vec::new(),
            skipped_pinned,
        });
    }

    let _ = create_pre_update_backup(state)?;
    let staging = state.shared.plugins_dir.join(".staging");
    fs::create_dir_all(&staging).map_err(|e| e.to_string())?;

    let mut updated_ids = Vec::new();
    let mut errors = Vec::new();
    let manifests_before: HashMap<String, String> = state
        .shared
        .manifests
        .lock().unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|(k, v)| (k.clone(), v.version.clone()))
        .collect();

    for u in targets {
        let pkg_part = staging.join(format!("{}.mtdplug.part", u.id));
        let sig_part = staging.join(format!("{}.mtdplug.sig.part", u.id));
        let res = (|| -> Result<(), String> {
            download_https_to_file(&u.package_url, &pkg_part, 20 * 1024 * 1024, None)?;
            download_https_to_file(&u.signature_url, &sig_part, 16 * 1024, None)?;

            let pkg_bytes = fs::read(&pkg_part).map_err(|e| e.to_string())?;
            let sig_text = fs::read_to_string(&sig_part).map_err(|e| e.to_string())?;
            // Mandatory Ed25519 signature verification for ALL official plugin updates!
            verify_minisign_signature(&pkg_bytes, &sig_text, OFFICIAL_PLUGIN_PUBKEY_B64)?;

            let real_manifest = inspect_mtdplug_manifest(
                &pkg_part,
                Some(&u.sha256),
                true,
                Some(&u.id),
                &staging,
            )?;
            // Reject downgrade/version-spoof replay attacks against registry metadata
            if real_manifest.version != u.available_version {
                return Err(format!(
                    "archive version '{}' != registry version '{}'",
                    real_manifest.version, u.available_version
                ));
            }
            if let Some(prev_v) = manifests_before.get(&u.id) {
                if !is_newer_version(&real_manifest.version, prev_v) {
                    return Err(format!(
                        "refusing downgrade/replay '{}' -> '{}'",
                        prev_v, real_manifest.version
                    ));
                }
            }
            // Re-verify REAL archive permissions against approval set before swapping
            let existing_perms: HashSet<String> = state
                .shared
                .manifests
                .lock().unwrap_or_else(|e| e.into_inner())
                .get(&u.id)
                .map(|m| m.permissions.iter().map(|p| p.as_str().to_string()).collect())
                .unwrap_or_default();
            let unapproved: Vec<String> = real_manifest
                .permissions
                .iter()
                .map(|p| p.as_str().to_string())
                .filter(|p| !existing_perms.contains(p))
                .collect();
            if !unapproved.is_empty() && !approved_set.contains(&u.id) {
                return Err(format!(
                    "real archive requests unapproved permissions: {}",
                    unapproved.join(", ")
                ));
            }
            // Re-check replay state right before swap to eliminate TOCTOU mid-playback swap
            if state.shared.replay.lock().unwrap_or_else(|e| e.into_inner()).state() == ReplayState::Playing {
                return Err("Replay resumed during download; retry update after pausing.".to_string());
            }
            let (new_manifest, tx) = stage_and_swap_mtdplug_ex(
                &state.shared.plugins_dir,
                &pkg_part,
                Some(&u.sha256),
                true,
                Some(&u.id),
            )?;
            let _ = state.scan_and_load_manifests(&state.shared.plugins_dir);
            if let Err(act_err) = state.kernel.reload_plugin(&new_manifest.id) {
                let _ = rollback_update(&state.shared.plugins_dir, &tx);
                let _ = state.scan_and_load_manifests(&state.shared.plugins_dir);
                // Reactivate the restored previous version and its cascaded dependents
                if let Err(restore_err) = state.kernel.reload_plugin(&new_manifest.id) {
                    state.shared.logger.warn(
                        "updater",
                        format!("failed to reactivate rolled-back plugin '{}': {restore_err}", new_manifest.id),
                    );
                }
                return Err(format!(
                    "activation failed after update (rolled back to {}): {act_err}",
                    manifests_before.get(&u.id).map(|s| s.as_str()).unwrap_or("prev")
                ));
            }
            commit_update(&state.shared.plugins_dir, &tx);
            Ok(())
        })();
        let _ = fs::remove_file(&pkg_part);
        let _ = fs::remove_file(&sig_part);

        match res {
            Ok(()) => updated_ids.push(u.id),
            Err(e) => errors.push(format!("{}: {e}", u.id)),
        }
    }

    state.shared.emit_json(
        "plugins:update_summary",
        serde_json::json!({
            "updated": updated_ids,
            "skipped_pinned": skipped_pinned,
        }),
    );
    if !updated_ids.is_empty() {
        let _ = state.sync_hotkeys();
        state.emit_plugins_changed();
    }
    if !errors.is_empty() {
        return Err(errors.join(" | "));
    }
    Ok(OfficialPluginUpdateResult {
        updated: updated_ids,
        skipped_pinned,
    })
}

pub async fn check_app_update(app: AppHandle) -> Result<AppUpdateInfo, String> {
    let cur_ver = env!("CARGO_PKG_VERSION").to_string();
    let updater = app.updater().map_err(|e| format!("updater init failed: {e}"))?;
    match updater.check().await.map_err(|e| format!("update check failed: {e}"))? {
        Some(update) => Ok(AppUpdateInfo {
            current_version: cur_ver,
            available: true,
            version: Some(update.version),
            body: update.body,
            date: update.date.map(|d| d.to_string()),
        }),
        None => Ok(AppUpdateInfo {
            current_version: cur_ver,
            available: false,
            version: None,
            body: None,
            date: None,
        }),
    }
}

pub async fn install_app_update(app: AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    if state.shared.replay.lock().unwrap_or_else(|e| e.into_inner()).state() == ReplayState::Playing {
        return Err("Pause replay before updating MT5TickDesk.".to_string());
    }

    let updater = app.updater().map_err(|e| format!("updater init failed: {e}"))?;
    let Some(update) = updater.check().await.map_err(|e| format!("update check failed: {e}"))? else {
        return Err("Already on the latest version.".to_string());
    };
    // Re-check replay state after the network await to prevent TOCTOU mid-playback install.
    if state.shared.replay.lock().unwrap_or_else(|e| e.into_inner()).state() == ReplayState::Playing {
        return Err("Pause replay before updating MT5TickDesk.".to_string());
    }
    let backup = create_pre_update_backup(&state)?;

    let target_ver = update.version.clone();
    write_pending_update(
        &state.shared.config_dir,
        &PendingUpdateState {
            from_version: backup.version.clone(),
            to_version: target_ver.clone(),
            backup_dir: backup.backup_dir.clone(),
            created_at_utc_ms: now_utc_ms(),
            last_error: None,
        },
    )?;

    if let Err(err) = update.download_and_install(|_, _| {}, || {}).await {
        let msg = format!("Update to v{target_ver} failed: {err}");
        let _ = write_pending_update(
            &state.shared.config_dir,
            &PendingUpdateState {
                from_version: backup.version,
                to_version: target_ver,
                backup_dir: backup.backup_dir,
                created_at_utc_ms: now_utc_ms(),
                last_error: Some(msg.clone()),
            },
        );
        return Err(msg);
    }

    // On Windows passive NSIS mode, the installer handles relaunching the app itself.
    #[cfg(not(target_os = "windows"))]
    app.restart();
    #[cfg(target_os = "windows")]
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_newer_version() {
        assert!(is_newer_version("3.0.0", "2.1.4"));
        assert!(is_newer_version("3.0.0", "3.0.0-rc.1"));
        assert!(is_newer_version("v2.2.0", "2.1.9"));
        assert!(!is_newer_version("2.1.3", "2.1.3"));
        assert!(!is_newer_version("2.1.2", "2.1.3"));
        assert!(!is_newer_version("not-a-semver", "2.1.3"));
    }

    #[test]
    fn test_verify_minisign_rejects_bad_sig() {
        let err = verify_minisign_signature(b"hello", "not-a-valid-sig", OFFICIAL_PLUGIN_PUBKEY_B64);
        assert!(err.is_err());
    }

    #[test]
    fn test_discover_unix_mt5_roots_under_wine_and_bottles() {
        let home = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".test-tmp")
            .join(format!("unix_mt5_disc_{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let hex_a = "0123456789ABCDEF0123456789ABCDEF";
        let hex_b = "fedcba9876543210fedcba9876543210";
        let wine_root = home
            .join(".wine/drive_c/users/alice/AppData/Roaming/MetaQuotes/Terminal")
            .join(hex_a);
        let bottle_root = home
            .join(".local/share/bottles/bottles/mt5/drive_c/users/steamuser/AppData/Roaming/MetaQuotes/Terminal")
            .join(hex_b);
        let bad_common = home.join(".wine/drive_c/users/alice/AppData/Roaming/MetaQuotes/Terminal/Common");
        fs::create_dir_all(wine_root.join("MQL5/Experts")).unwrap();
        fs::create_dir_all(bottle_root.join("MQL5/Experts")).unwrap();
        fs::create_dir_all(bad_common.join("MQL5/Experts")).unwrap();

        let found = discover_unix_mt5_roots_under(&home);
        assert!(found.contains(&wine_root));
        assert!(found.contains(&bottle_root));
        assert!(!found.contains(&bad_common));
        let _ = fs::remove_dir_all(&home);
    }
}
