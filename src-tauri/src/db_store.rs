//! Opt-in sandboxed indexed table store backing Kernel v3 `ctx.db` (`db:own`).
//!
//! Uses atomic per-table JSON index files inside `<AppData>/plugin-storage/<plugin_id>/db/`
//! with zero heavy C dependencies and clean prefix queries.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use cleanreplay_core::seams::atomic_write_path;
use serde_json::Value;

fn sanitize_table(name: &str) -> Result<String, String> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if !ok {
        return Err(format!("invalid db table name '{name}'"));
    }
    Ok(name.to_string())
}

fn table_path(storage_root: &Path, plugin_id: &str, table: &str) -> Result<PathBuf, String> {
    let tbl = sanitize_table(table)?;
    Ok(storage_root.join(plugin_id).join("db").join(format!("{tbl}.json")))
}

fn load_table(path: &Path) -> BTreeMap<String, Value> {
    let Ok(bytes) = fs::read(path) else {
        return BTreeMap::new();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

fn save_table(path: &Path, map: &BTreeMap<String, Value>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let bytes = serde_json::to_vec(map).map_err(|e| e.to_string())?;
    atomic_write_path(path, &bytes).map_err(|e| e.to_string())
}

pub fn db_get(storage_root: &Path, plugin_id: &str, table: &str, key: &str) -> Result<Option<Value>, String> {
    let path = table_path(storage_root, plugin_id, table)?;
    Ok(load_table(&path).remove(key))
}

pub fn db_set(
    storage_root: &Path,
    plugin_id: &str,
    table: &str,
    key: &str,
    val: Value,
) -> Result<(), String> {
    let path = table_path(storage_root, plugin_id, table)?;
    let mut map = load_table(&path);
    map.insert(key.to_string(), val);
    save_table(&path, &map)
}

pub fn db_delete(storage_root: &Path, plugin_id: &str, table: &str, key: &str) -> Result<(), String> {
    let path = table_path(storage_root, plugin_id, table)?;
    let mut map = load_table(&path);
    if map.remove(key).is_some() {
        save_table(&path, &map)?;
    }
    Ok(())
}

pub fn db_query_prefix(
    storage_root: &Path,
    plugin_id: &str,
    table: &str,
    prefix: &str,
) -> Result<Vec<Value>, String> {
    let path = table_path(storage_root, plugin_id, table)?;
    let map = load_table(&path);
    Ok(map
        .into_iter()
        .filter(|(k, _)| k.starts_with(prefix))
        .map(|(k, v)| serde_json::json!({ "key": k, "value": v }))
        .collect())
}
