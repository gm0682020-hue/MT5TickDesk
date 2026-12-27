//! Opt-in sandboxed indexed table store backing Kernel v3 `ctx.db` (`db:own`).
//! Uses per-`(plugin_id, table)` mutexes and cached `BTreeMap`s so reads and prefix
//! range queries run in `O(log N)` without global lock contention or full-file JSON
//! re-parses, while writes flush atomically and refuse to wipe corrupt tables.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use cleanreplay_core::seams::atomic_write_path;
use cleanreplay_plugins::manifest::is_valid_plugin_id;
use serde_json::Value;

type TableSlot = Arc<Mutex<Option<BTreeMap<String, Value>>>>;

static DB_TABLES: OnceLock<Mutex<HashMap<PathBuf, TableSlot>>> = OnceLock::new();

fn table_handle(path: &Path) -> TableSlot {
    let registry = DB_TABLES.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = registry.lock().unwrap_or_else(|e| e.into_inner());
    map.entry(path.to_path_buf())
        .or_insert_with(|| Arc::new(Mutex::new(None)))
        .clone()
}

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
    if !is_valid_plugin_id(plugin_id) {
        return Err(format!("invalid plugin id '{plugin_id}'"));
    }
    let tbl = sanitize_table(table)?;
    Ok(storage_root.join(plugin_id).join("db").join(format!("{tbl}.json")))
}

fn load_table(path: &Path) -> Result<BTreeMap<String, Value>, String> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(e) => return Err(format!("read db table failed: {e}")),
    };
    serde_json::from_slice(&bytes)
        .map_err(|e| format!("corrupt db table '{}': {e}", path.display()))
}

fn save_table(path: &Path, map: &BTreeMap<String, Value>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let bytes = serde_json::to_vec(map).map_err(|e| e.to_string())?;
    atomic_write_path(path, &bytes).map_err(|e| e.to_string())
}

fn ensure_loaded<'a>(
    slot: &'a mut Option<BTreeMap<String, Value>>,
    path: &Path,
) -> Result<&'a mut BTreeMap<String, Value>, String> {
    if slot.is_none() {
        *slot = Some(load_table(path)?);
    }
    Ok(slot.as_mut().unwrap())
}

#[cfg(test)]
fn invalidate_cache(path: &Path) {
    let registry = DB_TABLES.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = registry.lock().unwrap_or_else(|e| e.into_inner());
    map.remove(path);
}

pub fn db_get(
    storage_root: &Path,
    plugin_id: &str,
    table: &str,
    key: &str,
) -> Result<Option<Value>, String> {
    let path = table_path(storage_root, plugin_id, table)?;
    let handle = table_handle(&path);
    let mut slot = handle.lock().unwrap_or_else(|e| e.into_inner());
    let map = ensure_loaded(&mut slot, &path)?;
    Ok(map.get(key).cloned())
}

pub fn db_set(
    storage_root: &Path,
    plugin_id: &str,
    table: &str,
    key: &str,
    val: Value,
) -> Result<(), String> {
    let path = table_path(storage_root, plugin_id, table)?;
    let handle = table_handle(&path);
    let mut slot = handle.lock().unwrap_or_else(|e| e.into_inner());
    let map = ensure_loaded(&mut slot, &path)?;
    let prev = map.insert(key.to_string(), val);
    if let Err(err) = save_table(&path, map) {
        match prev {
            Some(old) => {
                map.insert(key.to_string(), old);
            }
            None => {
                map.remove(key);
            }
        }
        return Err(err);
    }
    Ok(())
}

pub fn db_delete(
    storage_root: &Path,
    plugin_id: &str,
    table: &str,
    key: &str,
) -> Result<(), String> {
    let path = table_path(storage_root, plugin_id, table)?;
    let handle = table_handle(&path);
    let mut slot = handle.lock().unwrap_or_else(|e| e.into_inner());
    let map = ensure_loaded(&mut slot, &path)?;
    let Some(prev) = map.remove(key) else {
        return Ok(());
    };
    if let Err(err) = save_table(&path, map) {
        map.insert(key.to_string(), prev);
        return Err(err);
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
    let handle = table_handle(&path);
    let mut slot = handle.lock().unwrap_or_else(|e| e.into_inner());
    let map = ensure_loaded(&mut slot, &path)?;
    let start = prefix.to_string();
    let mut out = Vec::new();
    for (k, v) in map.range(start..) {
        if !k.starts_with(prefix) {
            break;
        }
        out.push(serde_json::json!({ "key": k, "value": v }));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn cached_btreemap_crud_prefix_and_reload() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".test-tmp")
            .join(format!("db_store_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        db_set(&root, "plugin-a", "orders", "trade:2", json!({"n": 2})).unwrap();
        db_set(&root, "plugin-a", "orders", "trade:1", json!({"n": 1})).unwrap();
        db_set(&root, "plugin-a", "orders", "meta:ver", json!(3)).unwrap();
        assert_eq!(db_get(&root, "plugin-a", "orders", "trade:1").unwrap(), Some(json!({"n": 1})));
        let rows = db_query_prefix(&root, "plugin-a", "orders", "trade:").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["key"], "trade:1");
        assert_eq!(rows[1]["key"], "trade:2");

        // Ensure reads are served from cache and reload cleanly after cache eviction
        let p = table_path(&root, "plugin-a", "orders").unwrap();
        invalidate_cache(&p);
        assert_eq!(db_get(&root, "plugin-a", "orders", "meta:ver").unwrap(), Some(json!(3)));
        db_delete(&root, "plugin-a", "orders", "trade:1").unwrap();
        invalidate_cache(&p);
        assert_eq!(db_get(&root, "plugin-a", "orders", "trade:1").unwrap(), None);

        // Corrupt table refuses write instead of wiping
        let corrupt_path = table_path(&root, "plugin-b", "bad").unwrap();
        fs::create_dir_all(corrupt_path.parent().unwrap()).unwrap();
        fs::write(&corrupt_path, b"{not valid json").unwrap();
        assert!(db_set(&root, "plugin-b", "bad", "k", json!(1)).is_err());
        assert_eq!(fs::read(&corrupt_path).unwrap(), b"{not valid json");
        invalidate_cache(&corrupt_path);
        invalidate_cache(&p);
        let _ = fs::remove_dir_all(&root);
    }
}
