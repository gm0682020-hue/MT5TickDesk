//! `.mtdplug` package installer, GitHub URL (`mt5tickdesk-plugin.json`) descriptor resolver,
//! remote/local icon cache, and transactional atomic updater.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use cleanreplay_plugins::manifest::{is_valid_plugin_id, PluginManifest};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;
use zip::ZipArchive;

pub const MAX_PACKAGE_BYTES: u64 = 20 * 1024 * 1024; // 20 MiB
pub const MAX_ICON_BYTES: u64 = 1 * 1024 * 1024; // 1 MiB
pub const MAX_ZIP_ENTRIES: usize = 1024;
/// Ed25519 minisign public key shared by the main app updater and official `.mtdplug` bundles.
pub const OFFICIAL_PLUGIN_PUBKEY_B64: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDc4MjU5QzJBMjMwMjJCNUMKUldSY0t3SWpLcHdsZUNQS1daVUw1aUNvYlRuMGt4QW1ONWZkL2JLVXAzWUlLWThqN0dEVlM0eFcK";
const GITHUB_PAT_HOSTS: &[&str] = &["github.com", "api.github.com", "raw.githubusercontent.com"];

fn decode_base64_str(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u32;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => (b - b'A') as u32,
            b'a'..=b'z' => (b - b'a' + 26) as u32,
            b'0'..=b'9' => (b - b'0' + 52) as u32,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b' ' | b'\r' | b'\n' | b'\t' => continue,
            _ => return Err("invalid base64 character in signature".to_string()),
        };
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

/// Verifies a minisign Ed25519 signature (raw text OR Tauri base64 `.sig`) against `data`.
pub fn verify_minisign_signature(data: &[u8], sig_raw: &str, pubkey_b64: &str) -> Result<(), String> {
    let pub_text = String::from_utf8(decode_base64_str(pubkey_b64.trim())?)
        .map_err(|_| "invalid UTF-8 in public key".to_string())?;
    let pk = minisign_verify::PublicKey::decode(&pub_text)
        .map_err(|e| format!("invalid minisign public key: {e}"))?;
    let sig_trimmed = sig_raw.trim();
    let sig_decoded = if sig_trimmed.starts_with("untrusted comment:") {
        sig_trimmed.to_string()
    } else {
        String::from_utf8(decode_base64_str(sig_trimmed)?)
            .map_err(|_| "invalid UTF-8 in decoded signature".to_string())?
    };
    let sig = minisign_verify::Signature::decode(&sig_decoded)
        .map_err(|e| format!("invalid minisign signature: {e}"))?;
    pk.verify(data, &sig, false)
        .map_err(|e| format!("Ed25519 signature verification failed: {e}"))
}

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
    pub sha256: String,
    pub integrity_note: String,
    pub new_permissions: Vec<String>,
    pub high_risk_permissions: Vec<String>,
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

pub fn parse_strict_https_url(raw: &str) -> Result<Url, String> {
    let parsed = Url::parse(raw.trim()).map_err(|e| format!("invalid URL: {e}"))?;
    if parsed.scheme() != "https" {
        return Err("plugin URL must use HTTPS (https://...)".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("URL must not embed credentials".to_string());
    }
    if parsed.host_str().is_none() {
        return Err("URL is missing a host".to_string());
    }
    Ok(parsed)
}

pub fn should_send_pat(url: &Url) -> bool {
    if url.scheme() != "https" {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let host_lc = host.to_ascii_lowercase();
    GITHUB_PAT_HOSTS.iter().any(|&allowed| host_lc == allowed)
}

pub fn validate_pat_token(token: &str) -> Result<&str, String> {
    if token.is_empty() {
        return Err("empty token".to_string());
    }
    if token
        .bytes()
        .any(|b| b <= 0x20 || b == 0x7f || b == b'"' || b == b'\\')
    {
        return Err("PAT token contains invalid control, quote, whitespace, or backslash characters".to_string());
    }
    Ok(token)
}

pub fn validate_sha256_hex(raw: &str) -> Result<String, String> {
    let s = raw.trim().to_ascii_lowercase();
    if s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("SHA-256 digest must be exactly 64 hexadecimal characters".to_string());
    }
    Ok(s)
}

pub fn is_high_risk_permission(perm: &str) -> bool {
    matches!(
        perm,
        "fs:ask"
            | "net:fetch"
            | "window:create"
            | "replay:control"
            | "chart:drawings"
            | "kernel:data-provider"
            | "kernel:time-projector"
            | "theme:override"
            | "chart:template"
            | "chart:snap"
            | "journal:write"
    )
}

/// Validates that a ZIP entry name is strictly relative with zero `..`, drive letters, or absolute roots.
fn validate_zip_entry_path(name: &str) -> Result<PathBuf, String> {
    if name.is_empty()
        || name.contains('\0')
        || name.contains(':')
        || name.starts_with('/')
        || name.starts_with('\\')
    {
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

/// Extracts a `.mtdplug` ZIP safely into `dest_dir` with zip-slip protection, entry-count cap,
/// and real copied-byte accounting capped at `MAX_PACKAGE_BYTES`.
pub fn extract_mtdplug_zip(zip_path: &Path, dest_dir: &Path) -> Result<PluginManifest, String> {
    let result = extract_mtdplug_zip_inner(zip_path, dest_dir);
    if result.is_err() && dest_dir.exists() {
        let _ = fs::remove_dir_all(dest_dir);
    }
    result
}

fn extract_mtdplug_zip_inner(zip_path: &Path, dest_dir: &Path) -> Result<PluginManifest, String> {
    let file = File::open(zip_path).map_err(|e| format!("open package failed: {e}"))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("invalid .mtdplug ZIP: {e}"))?;
    if archive.len() > MAX_ZIP_ENTRIES {
        return Err(format!(
            "package contains too many entries ({} > max {MAX_ZIP_ENTRIES})",
            archive.len()
        ));
    }

    if dest_dir.exists() {
        fs::remove_dir_all(dest_dir).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;

    let mut total_written: u64 = 0;
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(|e| e.to_string())?;
        // Reject POSIX symlinks encoded in ZIP external attributes
        if let Some(mode) = entry.unix_mode() {
            if (mode & 0o170000) == 0o120000 {
                return Err(format!("symlink entry rejected in .mtdplug: {}", entry.name()));
            }
        }
        let raw_name = entry.name().to_string();
        if raw_name.ends_with('/') || raw_name.ends_with('\\') {
            let safe = validate_zip_entry_path(raw_name.trim_end_matches(['/', '\\']))?;
            fs::create_dir_all(dest_dir.join(safe)).map_err(|e| e.to_string())?;
            continue;
        }
        let safe_rel = validate_zip_entry_path(&raw_name)?;
        let remaining = MAX_PACKAGE_BYTES.saturating_sub(total_written);
        if remaining == 0 {
            return Err(format!(
                "package exceeds max uncompressed size ({MAX_PACKAGE_BYTES} bytes)"
            ));
        }

        let target = dest_dir.join(safe_rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = File::create(&target).map_err(|e| e.to_string())?;
        let copied = std::io::copy(&mut entry.take(remaining.saturating_add(1)), &mut out)
            .map_err(|e| e.to_string())?;
        total_written = total_written.saturating_add(copied);
        if total_written > MAX_PACKAGE_BYTES {
            return Err(format!(
                "package exceeds max uncompressed size ({MAX_PACKAGE_BYTES} bytes)"
            ));
        }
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
        return Err("package missing manifest.json".to_string());
    }
    let raw_manifest = fs::read_to_string(&manifest_path).map_err(|e| e.to_string())?;
    let manifest = PluginManifest::from_json_str(&raw_manifest).map_err(|e| e.to_string())?;

    if let Some(ref main_rel) = manifest.main {
        if !dest_dir.join(main_rel).is_file() {
            return Err(format!("package missing main script '{main_rel}'"));
        }
    }
    if let Some(ref theme_rel) = manifest.theme {
        if !dest_dir.join(theme_rel).is_file() {
            return Err(format!("package missing theme CSS '{theme_rel}'"));
        }
    }
    for loc in &manifest.contributes.locales {
        if !dest_dir.join(&loc.file).is_file() {
            return Err(format!("package missing locale file '{}'", loc.file));
        }
    }

    Ok(manifest)
}

/// Converts a GitHub repo URL, `/tree/<branch>/<subdir>` URL, or direct descriptor URL
/// into candidate raw `mt5tickdesk-plugin.json` descriptor URL(s).
pub fn resolve_descriptor_urls(input: &str) -> Result<Vec<String>, String> {
    let parsed = parse_strict_https_url(input)?;
    let trimmed = parsed.as_str().trim_end_matches('/');
    let path = parsed.path().trim_end_matches('/');

    if path.ends_with(".mtdplug") || path.ends_with(".zip") || path.ends_with("mt5tickdesk-plugin.json") {
        return Ok(vec![trimmed.to_string()]);
    }
    if parsed
        .host_str()
        .map(|h| h.eq_ignore_ascii_case("github.com"))
        .unwrap_or(false)
    {
        let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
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
        if parts.len() == 2 && !parts[0].is_empty() && !parts[1].is_empty() {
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

fn build_curl_pat_config(url: &Url, pat_token: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw_tok) = pat_token.filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    let tok = validate_pat_token(raw_tok)?;
    if !should_send_pat(url) {
        return Ok(None);
    }
    Ok(Some(format!("header = \"Authorization: Bearer {tok}\"\n")))
}

/// Downloads an HTTPS URL securely to `dest_part_path` using OS `curl`.
/// Authorization header is sent ONLY to exact GitHub allowlisted hosts, never interpolated unsafely.
pub fn download_https_to_file(
    url: &str,
    dest_part_path: &Path,
    max_bytes: u64,
    pat_token: Option<&str>,
) -> Result<u64, String> {
    let parsed = parse_strict_https_url(url)?;
    let cfg_stdin = build_curl_pat_config(&parsed, pat_token)?;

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
        "--proto-redir",
        "=https",
        "--tlsv1.2",
        "--max-redirs",
        "5",
        "--max-time",
        "45",
        "--max-filesize",
        &max_bytes.to_string(),
        "--output",
    ])
    .arg(dest_part_path)
    .arg("--")
    .arg(parsed.as_str());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    if cfg_stdin.is_some() {
        cmd.args(["--config", "-"]);
        cmd.stdin(Stdio::piped());
    }
    cmd.stdout(Stdio::null());
    cmd.stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to invoke curl for HTTPS download: {e}"))?;
    if let (Some(cfg), Some(mut stdin)) = (cfg_stdin, child.stdin.take()) {
        stdin
            .write_all(cfg.as_bytes())
            .map_err(|e| format!("failed to pass curl auth config: {e}"))?;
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
    let uniq = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_file = staging_dir.join(format!("descriptor-{}-{uniq}.part", std::process::id()));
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
                if !is_valid_plugin_id(&desc.id) {
                    return Err(format!("descriptor contains invalid plugin id '{}'", desc.id));
                }
                return Ok((desc, cand));
            }
            Err(e) => {
                last_err = e;
            }
        }
    }
    Err(last_err)
}

fn read_package_bytes_capped(zip_path: &Path) -> Result<Vec<u8>, String> {
    let mut raw_bytes = Vec::new();
    File::open(zip_path)
        .map_err(|e| format!("open .mtdplug failed: {e}"))?
        .take(MAX_PACKAGE_BYTES.saturating_add(1))
        .read_to_end(&mut raw_bytes)
        .map_err(|e| e.to_string())?;
    if raw_bytes.len() as u64 > MAX_PACKAGE_BYTES {
        return Err("package exceeds 20 MiB limit".to_string());
    }
    Ok(raw_bytes)
}

/// Inspects a downloaded `.mtdplug` archive's real `manifest.json` after verifying SHA-256
/// without modifying `plugins/`.
pub fn inspect_mtdplug_manifest(
    zip_path: &Path,
    expected_sha256: Option<&str>,
    require_sha256: bool,
    expected_id: Option<&str>,
    staging_dir: &Path,
) -> Result<PluginManifest, String> {
    if let Some(exp_id) = expected_id {
        if !is_valid_plugin_id(exp_id) {
            return Err(format!("invalid plugin id '{exp_id}'"));
        }
    }
    let raw_bytes = read_package_bytes_capped(zip_path)?;
    let exp_opt = expected_sha256.filter(|s| !s.trim().is_empty());
    if require_sha256 && exp_opt.is_none() {
        return Err("remote plugin install requires a 64-hex SHA-256 digest".to_string());
    }
    if let Some(exp) = exp_opt {
        let exp_norm = validate_sha256_hex(exp)?;
        let actual = sha256_hex(&raw_bytes);
        if actual != exp_norm {
            return Err(format!("SHA-256 mismatch: expected {exp_norm}, got {actual}"));
        }
    }

    let probe_dir = staging_dir.join(format!(
        "inspect-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let manifest = extract_mtdplug_zip(zip_path, &probe_dir)?;
    let _ = fs::remove_dir_all(&probe_dir);
    if let Some(exp_id) = expected_id {
        if manifest.id != exp_id {
            return Err(format!(
                "package id '{}' does not match expected '{exp_id}'",
                manifest.id
            ));
        }
    }
    Ok(manifest)
}

/// Begins a transactional atomic install/update from a local `.mtdplug` archive.
pub fn stage_and_swap_mtdplug(
    plugins_dir: &Path,
    zip_path: &Path,
    expected_sha256: Option<&str>,
    expected_id: Option<&str>,
) -> Result<(PluginManifest, PendingUpdateTx), String> {
    stage_and_swap_mtdplug_ex(plugins_dir, zip_path, expected_sha256, false, expected_id)
}

pub fn stage_and_swap_mtdplug_ex(
    plugins_dir: &Path,
    zip_path: &Path,
    expected_sha256: Option<&str>,
    require_sha256: bool,
    expected_id: Option<&str>,
) -> Result<(PluginManifest, PendingUpdateTx), String> {
    if let Some(exp_id) = expected_id {
        if !is_valid_plugin_id(exp_id) {
            return Err(format!("invalid plugin id '{exp_id}'"));
        }
    }
    let raw_bytes = read_package_bytes_capped(zip_path)?;

    let exp_opt = expected_sha256.filter(|s| !s.trim().is_empty());
    if require_sha256 && exp_opt.is_none() {
        return Err("remote plugin install requires a 64-hex SHA-256 digest".to_string());
    }
    if let Some(exp) = exp_opt {
        let exp_norm = validate_sha256_hex(exp)?;
        let actual = sha256_hex(&raw_bytes);
        if actual != exp_norm {
            return Err(format!("SHA-256 mismatch: expected {exp_norm}, got {actual}"));
        }
    }

    let staging_root = plugins_dir.join(".staging");
    let rollback_root = plugins_dir.join(".rollback");
    fs::create_dir_all(&staging_root).map_err(|e| e.to_string())?;
    fs::create_dir_all(&rollback_root).map_err(|e| e.to_string())?;

    let uniq = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let stage_dir = staging_root.join(format!("extract-{}-{uniq}", std::process::id()));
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
            "{}__{}",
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
                    let pid = if let Some((id, _ver)) = fname.split_once("__") {
                        id
                    } else {
                        continue;
                    };
                    if !is_valid_plugin_id(pid) {
                        continue;
                    }
                    let target = plugins_dir.join(pid);
                    if !target.exists() {
                        if fs::rename(&p, &target).is_ok() {
                            notes.push(format!("recovered interrupted plugin '{pid}' from rollback"));
                        }
                    } else if target.join("manifest.json").is_file() {
                        let _ = fs::remove_dir_all(&p);
                        notes.push(format!("removed stale rollback directory for '{pid}'"));
                    } else {
                        let broken = plugins_dir.join(format!(".broken-{pid}"));
                        let _ = fs::remove_dir_all(&broken);
                        if fs::rename(&target, &broken).is_ok() {
                            if fs::rename(&p, &target).is_ok() {
                                let _ = fs::remove_dir_all(&broken);
                                notes.push(format!("replaced incomplete plugin '{pid}' with rollback backup"));
                            } else {
                                let _ = fs::rename(&broken, &target);
                            }
                        }
                    }
                }
            }
        }
        let _ = fs::remove_dir(&rollback);
    }
    notes
}

/// Detects safe raster image formats (`png`, `jpg`, `webp`) for remote icons.
/// Remote SVG icons are intentionally rejected to avoid active-content / script / foreignObject payloads.
fn detect_valid_remote_image_ext(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("png");
    }
    if bytes.starts_with(b"\xFF\xD8\xFF") {
        return Some("jpg");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    None
}

pub fn cache_plugin_icon(
    icon_cache_dir: &Path,
    plugin_dir: &Path,
    plugin_id: &str,
    icon_ref: &str,
) -> Option<PathBuf> {
    if icon_ref.trim().is_empty() || !is_valid_plugin_id(plugin_id) {
        return None;
    }
    let _ = fs::create_dir_all(icon_cache_dir);
    if !icon_ref.starts_with("https://") {
        let local = cleanreplay_core::seams::safe_join_relative(plugin_dir, icon_ref).ok()?;
        if local.is_file() {
            return Some(local);
        }
        return None;
    }
    let parsed = parse_strict_https_url(icon_ref).ok()?;
    let sidecar = icon_cache_dir.join(format!("{plugin_id}.url"));
    let cached_url = fs::read_to_string(&sidecar).ok();
    if cached_url.as_deref() == Some(parsed.as_str()) {
        for ext in ["png", "jpg", "webp"] {
            let dst = icon_cache_dir.join(format!("{plugin_id}.{ext}"));
            if dst.is_file() {
                return Some(dst);
            }
        }
    }
    let part = icon_cache_dir.join(format!("{plugin_id}.icon.part"));
    if download_https_to_file(parsed.as_str(), &part, MAX_ICON_BYTES, None).is_ok() {
        let valid_ext = fs::read(&part)
            .ok()
            .and_then(|b| detect_valid_remote_image_ext(&b));
        let Some(ext) = valid_ext else {
            let _ = fs::remove_file(&part);
            return None;
        };
        for old_ext in ["svg", "png", "jpg", "webp"] {
            let _ = fs::remove_file(icon_cache_dir.join(format!("{plugin_id}.{old_ext}")));
        }
        let dst = icon_cache_dir.join(format!("{plugin_id}.{ext}"));
        if fs::rename(&part, &dst).is_ok() && dst.is_file() {
            let _ = fs::write(&sidecar, parsed.as_str());
            return Some(dst);
        }
        let _ = fs::remove_file(&part);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use zip::write::SimpleFileOptions;

    #[test]
    fn test_pat_host_allowlist_and_injection_rejection() {
        let gh = parse_strict_https_url("https://github.com/org/repo").unwrap();
        let api = parse_strict_https_url("https://api.github.com/repos/org/repo").unwrap();
        let raw = parse_strict_https_url("https://raw.githubusercontent.com/org/repo/main/a.json").unwrap();
        let evil1 = parse_strict_https_url("https://evil.example/a.mtdplug").unwrap();
        let evil2 = parse_strict_https_url("https://github.com.evil.example/a.mtdplug").unwrap();
        let evil3 = parse_strict_https_url("https://raw.githubusercontent.com.evil/x").unwrap();

        assert!(should_send_pat(&gh));
        assert!(should_send_pat(&api));
        assert!(should_send_pat(&raw));
        assert!(!should_send_pat(&evil1));
        assert!(!should_send_pat(&evil2));
        assert!(!should_send_pat(&evil3));

        assert!(build_curl_pat_config(&evil1, Some("ghp_valid123")).unwrap().is_none());
        assert!(build_curl_pat_config(&evil2, Some("ghp_valid123")).unwrap().is_none());
        assert!(build_curl_pat_config(&gh, Some("ghp_valid123")).unwrap().is_some());

        // Curl config injection payloads
        assert!(validate_pat_token("tok\noutput = /tmp/pwn").is_err());
        assert!(validate_pat_token("tok\r\nheader = x").is_err());
        assert!(validate_pat_token("tok\" quote").is_err());
        assert!(validate_pat_token("tok\\slash").is_err());
        assert!(parse_strict_https_url("http://github.com/org/repo").is_err());
        assert!(parse_strict_https_url("https://user:pass@github.com/org/repo").is_err());
    }

    #[test]
    fn test_invalid_expected_id_and_sha256_rejected() {
        let tmp = std::env::temp_dir().join(format!("cr_pkg_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let dummy = tmp.join("dummy.mtdplug");
        fs::write(&dummy, b"not-a-zip").unwrap();

        for bad in ["../x", "C:\\Windows\\x", "a\\b", "a/b", "", "BadID"] {
            assert!(stage_and_swap_mtdplug_ex(&tmp, &dummy, None, false, Some(bad)).is_err());
        }
        assert!(stage_and_swap_mtdplug_ex(&tmp, &dummy, None, true, Some("valid-id")).is_err());
        assert!(validate_sha256_hex("deadbeef").is_err());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_extract_zip_entry_count_cap() {
        let tmp = std::env::temp_dir().join(format!("cr_zip_cap_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let zip_path = tmp.join("many.mtdplug");
        let dest = tmp.join("out");

        let mut buf = Cursor::new(Vec::<u8>::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            let opts = SimpleFileOptions::default();
            for i in 0..(MAX_ZIP_ENTRIES + 5) {
                zw.start_file(format!("f{i}.txt"), opts).unwrap();
                zw.write_all(b"x").unwrap();
            }
            zw.finish().unwrap();
        }
        fs::write(&zip_path, buf.into_inner()).unwrap();
        assert!(extract_mtdplug_zip(&zip_path, &dest).is_err());
        assert!(!dest.exists(), "staging dest must be removed on extraction error");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_remote_icon_rejects_svg_and_allows_raster() {
        assert_eq!(detect_valid_remote_image_ext(b"<svg onload=alert(1)></svg>"), None);
        assert_eq!(
            detect_valid_remote_image_ext(b"<?xml version=\"1.0\"?><svg><script/></svg>"),
            None
        );
        assert_eq!(detect_valid_remote_image_ext(b"\x89PNG\r\n\x1a\nrest"), Some("png"));
        assert_eq!(detect_valid_remote_image_ext(b"\xFF\xD8\xFFrest"), Some("jpg"));
        assert_eq!(detect_valid_remote_image_ext(b"RIFF\x00\x00\x00\x00WEBP"), Some("webp"));
    }

    #[test]
    fn test_read_package_bytes_capped_rejects_oversized_file() {
        let tmp = std::env::temp_dir().join(format!("cr_pkg_cap_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let big = tmp.join("big.mtdplug");
        let f = File::create(&big).unwrap();
        f.set_len(MAX_PACKAGE_BYTES + 64).unwrap();
        assert!(read_package_bytes_capped(&big).is_err());
        let _ = fs::remove_dir_all(&tmp);
    }
}
