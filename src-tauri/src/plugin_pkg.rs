//! `.mtdplug` package installer, GitHub URL (`mt5tickdesk-plugin.json`) descriptor resolver,
//! remote/local icon cache, and **transactional self-cleaning atomic updater**.
//!
//! Security & Reliability Guarantees:
//! - HTTPS-only downloads (`--proto =https`) with `20 MB` max package size cap.
//! - Strict `zip-slip` validation on every ZIP entry before writing to disk.
//! - `SHA-256` verification when descriptor supplies a digest.
//! - Atomic self-cleaning update flow:
//!   1. Download into `plugins/.staging/<id>-<ver>.part` (if offline -> remove `.part`, old plugin untouched!).
//!   2. Extract & validate ZIP + `manifest.json` + matching `id` + JS present.
//!   3. Move `plugins/<id>` -> `plugins/.rollback/<id>-<old>` (never touches `plugin-storage/<id>`!).
//!   4. Swap staging dir -> `plugins/<id>`.
//!   5. Caller runs health-probe activation:
//!      - On success -> call `commit_update()` to **DELETE** `.rollback/<id>-<old>`.
//!      - On failure -> call `rollback_update()` to restore `.rollback/<id>-<old>` -> `plugins/<id>`.
//! - Startup `recover_interrupted_transactions()` cleans stale `.staging` & restores orphaned `.rollback` dirs.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use cleanreplay_plugins::manifest::PluginManifest;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::ZipArchive;

pub const MAX_PACKAGE_BYTES: u64 = 20 * 1024 * 1024; // 20 MiB
pub const MAX_ICON_BYTES: u64 = 1 * 1024 * 1024; // 1 MiB

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginPackageDescriptor {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default = "default_api_version")]
    pub api_version: String,
    #[serde(default)]
    pub min_app_version: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub repository: Option<String>,
    #[serde(default)]
    pub readme: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub plugin_path: Option<String>,
    #[serde(default)]
    pub package_url: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub changelog: Option<String>,
}

fn default_schema_version() -> u32 {
    1
}
fn default_api_version() -> String {
    "2.1".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingUpdateTx {
    pub plugin_id: String,
    pub old_version: Option<String>,
    pub new_version: String,
    pub rollback_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteInstallPreview {
    pub descriptor: PluginPackageDescriptor,
    pub source_url: String,
    pub package_url: String,
    pub new_permissions: Vec<String>,
    pub is_update: bool,
    pub installed_version: Option<String>,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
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

/// Validates that a ZIP entry name is strictly relative with zero `..`, drive letters, or absolute roots.
fn validate_zip_entry_path(name: &str) -> Result<PathBuf, String> {
    if name.contains(':') || name.starts_with('/') || name.starts_with('\\') {
        return Err(format!("unsafe zip entry rejected (zip-slip): {name}"));
    }
    let normalized = name.replace('\\', "/");
    let mut rel = PathBuf::new();
    for comp in Path::new(&normalized).components() {
        match comp {
            Component::Normal(seg) => rel.push(seg),
            Component::CurDir => {}
            _ => return Err(format!("unsafe zip entry component rejected: {name}")),
        }
    }
    if rel.as_os_str().is_empty() {
        return Err(format!("empty zip entry rejected: {name}"));
    }
    Ok(rel)
}

/// Extracts a `.mtdplug` ZIP safely into `dest_dir` with zip-slip protection & `20 MiB` uncompressed cap.
pub fn extract_mtdplug_zip(zip_path: &Path, dest_dir: &Path) -> Result<PluginManifest, String> {
    let file = File::open(zip_path).map_err(|e| format!("open package failed: {e}"))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("invalid .mtdplug ZIP: {e}"))?;

    if dest_dir.exists() {
        fs::remove_dir_all(dest_dir).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;

    let mut total_uncompressed: u64 = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let raw_name = entry.name().to_string();
        if raw_name.ends_with('/') || raw_name.ends_with('\\') {
            let safe = validate_zip_entry_path(raw_name.trim_end_matches(['/', '\\']))?;
            fs::create_dir_all(dest_dir.join(safe)).map_err(|e| e.to_string())?;
            continue;
        }
        let safe_rel = validate_zip_entry_path(&raw_name)?;
        total_uncompressed = total_uncompressed.saturating_add(entry.size());
        if total_uncompressed > MAX_PACKAGE_BYTES {
            let _ = fs::remove_dir_all(dest_dir);
            return Err(format!(
                "package exceeds max uncompressed size ({MAX_PACKAGE_BYTES} bytes)"
            ));
        }

        let target = dest_dir.join(safe_rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = File::create(&target).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
    }

    // Handle optional single wrapping top-level folder inside ZIP
    if !dest_dir.join("manifest.json").is_file() {
        let subdirs: Vec<PathBuf> = fs::read_dir(dest_dir)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        if subdirs.len() == 1 && subdirs[0].join("manifest.json").is_file() {
            let inner = subdirs[0].clone();
            let tmp_up = dest_dir.with_extension("unwrap");
            if tmp_up.exists() {
                let _ = fs::remove_dir_all(&tmp_up);
            }
            fs::rename(&inner, &tmp_up).map_err(|e| e.to_string())?;
            let _ = fs::remove_dir_all(dest_dir);
            fs::rename(&tmp_up, dest_dir).map_err(|e| e.to_string())?;
        }
    }

    let manifest_path = dest_dir.join("manifest.json");
    if !manifest_path.is_file() {
        let _ = fs::remove_dir_all(dest_dir);
        return Err("package missing manifest.json".to_string());
    }
    let raw_manifest = fs::read_to_string(&manifest_path).map_err(|e| e.to_string())?;
    let manifest = PluginManifest::from_json_str(&raw_manifest).map_err(|e| e.to_string())?;

    if let Some(ref main_rel) = manifest.main {
        let main_path = dest_dir.join(main_rel);
        if !main_path.is_file() {
            let _ = fs::remove_dir_all(dest_dir);
            return Err(format!("package missing main script '{main_rel}'"));
        }
    }
    if let Some(ref theme_rel) = manifest.theme {
        let theme_path = dest_dir.join(theme_rel);
        if !theme_path.is_file() {
            let _ = fs::remove_dir_all(dest_dir);
            return Err(format!("package missing theme CSS '{theme_rel}'"));
        }
    }

    Ok(manifest)
}

/// Converts a GitHub repo URL, `/tree/<branch>/<subdir>` URL, or direct descriptor URL
/// into candidate raw `mt5tickdesk-plugin.json` descriptor URL(s).
pub fn resolve_descriptor_urls(input: &str) -> Result<Vec<String>, String> {
    let trimmed = input.trim().trim_end_matches('/');
    if !trimmed.starts_with("https://") {
        return Err("plugin URL must use HTTPS (https://...)".to_string());
    }
    if trimmed.ends_with(".mtdplug") || trimmed.ends_with(".zip") {
        return Ok(vec![trimmed.to_string()]);
    }
    if trimmed.ends_with("mt5tickdesk-plugin.json") {
        return Ok(vec![trimmed.to_string()]);
    }
    if let Some(rest) = trimmed.strip_prefix("https://github.com/") {
        let parts: Vec<&str> = rest.split('/').collect();
        if parts.len() >= 4 && parts[2] == "tree" {
            let owner = parts[0];
            let repo = parts[1].trim_end_matches(".git");
            let branch = parts[3];
            let sub = if parts.len() > 4 {
                format!("{}/", parts[4..].join("/"))
            } else {
                String::new()
            };
            return Ok(vec![format!(
                "https://raw.githubusercontent.com/{owner}/{repo}/{branch}/{sub}mt5tickdesk-plugin.json"
            )]);
        }
        if parts.len() == 2 {
            let owner = parts[0];
            let repo = parts[1].trim_end_matches(".git");
            return Ok(vec![
                format!("https://raw.githubusercontent.com/{owner}/{repo}/main/mt5tickdesk-plugin.json"),
                format!("https://raw.githubusercontent.com/{owner}/{repo}/master/mt5tickdesk-plugin.json"),
            ]);
        }
    }
    Err("unsupported URL: provide a GitHub repo URL, /tree/<branch>/<subdir>, mt5tickdesk-plugin.json, or .mtdplug URL".to_string())
}

/// Downloads an HTTPS URL securely to `dest_part_path` using OS `curl` (no shell, token via stdin config).
/// Guarantees `dest_part_path` is deleted if download fails (offline-proof!).
pub fn download_https_to_file(
    url: &str,
    dest_part_path: &Path,
    max_bytes: u64,
    pat_token: Option<&str>,
) -> Result<u64, String> {
    if !url.starts_with("https://") {
        return Err("refusing non-HTTPS URL".to_string());
    }
    if let Some(parent) = dest_part_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let _ = fs::remove_file(dest_part_path);

    let mut cmd = Command::new("curl");
    cmd.args([
        "--silent",
        "--show-error",
        "--fail",
        "--location",
        "--proto",
        "=https",
        "--tlsv1.2",
        "--max-time",
        "45",
        "--max-filesize",
        &max_bytes.to_string(),
        "--output",
    ])
    .arg(dest_part_path)
    .arg(url);

    let mut cfg_stdin = None;
    if let Some(tok) = pat_token.filter(|t| !t.trim().is_empty()) {
        cmd.args(["--config", "-"]);
        cfg_stdin = Some(format!("header = \"Authorization: Bearer {tok}\"\n"));
        cmd.stdin(Stdio::piped());
    }
    cmd.stdout(Stdio::null());
    cmd.stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to invoke curl for HTTPS download: {e}"))?;
    if let (Some(cfg), Some(mut stdin)) = (cfg_stdin, child.stdin.take()) {
        let _ = stdin.write_all(cfg.as_bytes());
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        let _ = fs::remove_file(dest_part_path);
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("download failed (offline or rejected): {}", stderr.trim()));
    }

    let len = fs::metadata(dest_part_path)
        .map_err(|e| e.to_string())?
        .len();
    if len == 0 || len > max_bytes {
        let _ = fs::remove_file(dest_part_path);
        return Err(format!("downloaded file size invalid ({len} bytes)"));
    }
    Ok(len)
}

pub fn fetch_descriptor(
    url_input: &str,
    staging_dir: &Path,
    pat_token: Option<&str>,
) -> Result<(PluginPackageDescriptor, String), String> {
    let candidates = resolve_descriptor_urls(url_input)?;
    let tmp_file = staging_dir.join("descriptor.part");
    let mut last_err = String::from("no candidate descriptor URL");
    for cand in candidates {
        if cand.ends_with(".mtdplug") || cand.ends_with(".zip") {
            return Err("direct .mtdplug URL requires local/preview install flow".to_string());
        }
        match download_https_to_file(&cand, &tmp_file, 256 * 1024, pat_token) {
            Ok(_) => {
                let text = fs::read_to_string(&tmp_file).map_err(|e| e.to_string())?;
                let _ = fs::remove_file(&tmp_file);
                let desc: PluginPackageDescriptor =
                    serde_json::from_str(&text).map_err(|e| format!("invalid descriptor JSON: {e}"))?;
                return Ok((desc, cand));
            }
            Err(e) => {
                last_err = e;
            }
        }
    }
    Err(last_err)
}

/// Begins a transactional atomic install/update from a local `.mtdplug` archive.
/// Caller MUST invoke `commit_update(&plugins_dir, &tx)` on health-probe success,
/// or `rollback_update(&plugins_dir, &tx)` on activation failure!
pub fn stage_and_swap_mtdplug(
    plugins_dir: &Path,
    zip_path: &Path,
    expected_sha256: Option<&str>,
    expected_id: Option<&str>,
) -> Result<(PluginManifest, PendingUpdateTx), String> {
    let mut raw_bytes = Vec::new();
    File::open(zip_path)
        .map_err(|e| format!("open .mtdplug failed: {e}"))?
        .read_to_end(&mut raw_bytes)
        .map_err(|e| e.to_string())?;
    if raw_bytes.len() as u64 > MAX_PACKAGE_BYTES {
        return Err("package exceeds 20 MiB limit".to_string());
    }

    if let Some(exp) = expected_sha256.filter(|s| !s.trim().is_empty()) {
        let actual = sha256_hex(&raw_bytes);
        if !actual.eq_ignore_ascii_case(exp.trim()) {
            return Err(format!("SHA-256 mismatch: expected {exp}, got {actual}"));
        }
    }

    let staging_root = plugins_dir.join(".staging");
    let rollback_root = plugins_dir.join(".rollback");
    fs::create_dir_all(&staging_root).map_err(|e| e.to_string())?;
    fs::create_dir_all(&rollback_root).map_err(|e| e.to_string())?;

    let stage_dir = staging_root.join(format!("extract-{}", std::process::id()));
    let manifest = extract_mtdplug_zip(zip_path, &stage_dir)?;
    if let Some(exp_id) = expected_id {
        if manifest.id != exp_id {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(format!(
                "package id '{}' does not match expected '{exp_id}'",
                manifest.id
            ));
        }
    }

    let target_dir = plugins_dir.join(&manifest.id);
    let mut old_version = None;
    let mut rollback_dir = None;

    if target_dir.exists() {
        if let Ok(old_raw) = fs::read_to_string(target_dir.join("manifest.json")) {
            if let Ok(old_m) = PluginManifest::from_json_str(&old_raw) {
                old_version = Some(old_m.version);
            }
        }
        let rb = rollback_root.join(format!(
            "{}-{}",
            manifest.id,
            old_version.as_deref().unwrap_or("prev")
        ));
        if rb.exists() {
            let _ = fs::remove_dir_all(&rb);
        }
        fs::rename(&target_dir, &rb).map_err(|e| format!("failed to move old plugin to rollback: {e}"))?;
        rollback_dir = Some(rb.to_string_lossy().to_string());
    }

    if let Err(e) = fs::rename(&stage_dir, &target_dir) {
        // Restore immediately if swap itself failed
        if let Some(ref rb) = rollback_dir {
            let _ = fs::rename(rb, &target_dir);
        }
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(format!("failed to swap staged plugin into place: {e}"));
    }

    let tx = PendingUpdateTx {
        plugin_id: manifest.id.clone(),
        old_version,
        new_version: manifest.version.clone(),
        rollback_dir,
    };
    Ok((manifest, tx))
}

/// Self-cleans the old rollback folder after health-probe activation succeeds!
pub fn commit_update(plugins_dir: &Path, tx: &PendingUpdateTx) {
    if let Some(ref rb) = tx.rollback_dir {
        let p = Path::new(rb);
        if p.exists() {
            let _ = fs::remove_dir_all(p);
        }
    }
    let rb_root = plugins_dir.join(".rollback");
    if rb_root.is_dir() && fs::read_dir(&rb_root).map(|mut r| r.next().is_none()).unwrap_or(false) {
        let _ = fs::remove_dir(&rb_root);
    }
}

/// Restores the previous plugin version from `.rollback/` when health-probe activation fails.
pub fn rollback_update(plugins_dir: &Path, tx: &PendingUpdateTx) -> Result<(), String> {
    let target_dir = plugins_dir.join(&tx.plugin_id);
    if let Some(ref rb_str) = tx.rollback_dir {
        let rb = Path::new(rb_str);
        if rb.is_dir() {
            if target_dir.exists() {
                let _ = fs::remove_dir_all(&target_dir);
            }
            fs::rename(rb, &target_dir).map_err(|e| format!("rollback restore failed: {e}"))?;
        }
    } else if target_dir.exists() {
        let _ = fs::remove_dir_all(&target_dir);
    }
    Ok(())
}

/// Cleans interrupted `.staging` leftovers and restores orphaned `.rollback` plugins on startup.
pub fn recover_interrupted_transactions(plugins_dir: &Path) -> Vec<String> {
    let mut notes = Vec::new();
    let staging = plugins_dir.join(".staging");
    if staging.is_dir() {
        let _ = fs::remove_dir_all(&staging);
        notes.push("cleaned stale plugin .staging directory".to_string());
    }
    let rollback = plugins_dir.join(".rollback");
    if rollback.is_dir() {
        if let Ok(rd) = fs::read_dir(&rollback) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_dir() {
                    let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    if let Some((pid, _ver)) = fname.rsplit_once('-') {
                        let target = plugins_dir.join(pid);
                        if !target.exists() {
                            if fs::rename(&p, &target).is_ok() {
                                notes.push(format!("recovered interrupted plugin '{pid}' from rollback"));
                            }
                        } else {
                            let _ = fs::remove_dir_all(&p);
                            notes.push(format!("removed stale rollback directory for '{pid}'"));
                        }
                    }
                }
            }
        }
        let _ = fs::remove_dir(&rollback);
    }
    notes
}

/// Caches a local or remote HTTPS plugin icon into `<app_data>/icon-cache/<plugin_id>.<ext>`.
pub fn cache_plugin_icon(
    icon_cache_dir: &Path,
    plugin_dir: &Path,
    plugin_id: &str,
    icon_ref: &str,
) -> Option<PathBuf> {
    if icon_ref.trim().is_empty() {
        return None;
    }
    let _ = fs::create_dir_all(icon_cache_dir);
    if !icon_ref.starts_with("https://") {
        let local = plugin_dir.join(icon_ref);
        if local.is_file() {
            return Some(local);
        }
        return None;
    }
    let ext = if icon_ref.to_ascii_lowercase().ends_with(".png") {
        "png"
    } else {
        "svg"
    };
    let dst = icon_cache_dir.join(format!("{plugin_id}.{ext}"));
    if dst.is_file() {
        return Some(dst);
    }
    let part = icon_cache_dir.join(format!("{plugin_id}.{ext}.part"));
    if download_https_to_file(icon_ref, &part, MAX_ICON_BYTES, None).is_ok() {
        let _ = fs::rename(&part, &dst);
        if dst.is_file() {
            return Some(dst);
        }
    }
    None
}
