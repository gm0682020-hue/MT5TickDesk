//! First-class sibling window manager powering Kernel v3 `ctx.windows` AND the
//! built-in dock-attached click-through notification block (`dock-toast`).
//!
//! Safety:
//! - Enforces max `4` sibling windows per plugin.
//! - Auto-closes ALL sibling windows owned by a plugin on disable, reload, or crash.
//! - Applies Win32 `WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW` on `toast`
//!   and `edge-overlay` windows so they never steal focus from MT5 and stay click-through.
//! - Synchronously tracks main dock drag/resize/collapse/expand/DPI changes with zero drift.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::win32_anchor::{clamp_rect_to_monitors, ScreenRect};

pub const MAX_WINDOWS_PER_PLUGIN: usize = 4;
pub const DOCK_TOAST_LABEL: &str = "dock-toast";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SiblingWindowKind {
    Toast,
    Floating,
    AnchoredPanel,
    EdgeOverlay,
    Modal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedWindowRecord {
    pub label: String,
    pub plugin_id: String,
    pub win_id: String,
    pub kind: SiblingWindowKind,
    pub width: f64,
    pub height: f64,
    pub offset_x: f64,
    pub offset_y: f64,
}

pub struct SiblingWindowManager {
    records: Arc<Mutex<HashMap<String, ManagedWindowRecord>>>,
    toast_seq: Arc<AtomicU64>,
}

impl Default for SiblingWindowManager {
    fn default() -> Self {
        Self {
            records: Arc::new(Mutex::new(HashMap::new())),
            toast_seq: Arc::new(AtomicU64::new(0)),
        }
    }
}

impl SiblingWindowManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn make_label(plugin_id: &str, win_id: &str) -> String {
        let hash = cleanreplay_bridge::tick::crc32_ieee(
            format!("{plugin_id}\0{win_id}").as_bytes(),
        );
        format!("plg_{hash:08x}")
    }

    pub fn create_plugin_window(
        &self,
        app: &AppHandle,
        plugin_id: &str,
        spec: Value,
    ) -> Result<String, String> {
        let win_id = spec
            .get("id")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| "window.create requires non-empty 'id'".to_string())?
            .to_string();
        let entry = spec
            .get("entry")
            .and_then(|v| v.as_str())
            .unwrap_or("widget.html");
        if !cleanreplay_plugins::manifest::is_valid_plugin_id(plugin_id) {
            return Err(format!("invalid plugin id '{plugin_id}'"));
        }
        if entry.is_empty()
            || entry.contains("..")
            || entry.contains(['?', '#', '\\', ':'])
            || entry.starts_with('/')
        {
            return Err(format!("unsafe plugin window entry '{entry}'"));
        }
        let kind: SiblingWindowKind = spec
            .get("kind")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or(SiblingWindowKind::Floating);
        let width = spec.get("width").and_then(|v| v.as_f64()).unwrap_or(280.0).clamp(40.0, 1400.0);
        let height = spec.get("height").and_then(|v| v.as_f64()).unwrap_or(180.0).clamp(16.0, 900.0);
        let offset_x = spec.get("offsetX").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let offset_y = spec.get("offsetY").and_then(|v| v.as_f64()).unwrap_or(6.0);
        let title = spec
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or(plugin_id);

        let label = Self::make_label(plugin_id, &win_id);

        {
            let recs = self.records.lock().unwrap_or_else(|e| e.into_inner());
            if !recs.contains_key(&label) {
                let count_for_plugin = recs.values().filter(|r| r.plugin_id == plugin_id).count();
                if count_for_plugin >= MAX_WINDOWS_PER_PLUGIN {
                    return Err(format!(
                        "plugin '{plugin_id}' reached max sibling window limit ({MAX_WINDOWS_PER_PLUGIN})"
                    ));
                }
            }
        }

        if let Some(existing) = app.get_webview_window(&label) {
            let _ = existing.show();
            return Ok(label);
        }

        let click_through = matches!(kind, SiblingWindowKind::Toast | SiblingWindowKind::EdgeOverlay);
        #[cfg(windows)]
        let url_str = format!("http://crplugin.localhost/{plugin_id}/{entry}");
        #[cfg(not(windows))]
        let url_str = format!("crplugin://localhost/{plugin_id}/{entry}");
        let url = url_str
            .parse::<tauri::Url>()
            .map_err(|e| format!("invalid plugin window url: {e}"))?;

        let win = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
            .title(title)
            .inner_size(width, height)
            .decorations(!matches!(kind, SiblingWindowKind::Toast | SiblingWindowKind::EdgeOverlay | SiblingWindowKind::AnchoredPanel))
            .transparent(matches!(kind, SiblingWindowKind::Toast | SiblingWindowKind::EdgeOverlay))
            .always_on_top(matches!(kind, SiblingWindowKind::Toast | SiblingWindowKind::EdgeOverlay | SiblingWindowKind::Floating))
            .skip_taskbar(true)
            .focused(matches!(kind, SiblingWindowKind::Modal))
            .resizable(matches!(kind, SiblingWindowKind::Floating))
            .build()
            .map_err(|e| format!("failed to build sibling window: {e}"))?;

        if click_through {
            let _ = win.set_ignore_cursor_events(true);
            apply_clickthrough_noactivate(&win);
        }

        // Remove closed sibling windows from quota map so users never permanently exhaust MAX_WINDOWS_PER_PLUGIN
        let recs_clone = self.records.clone();
        let label_clone = label.clone();
        win.on_window_event(move |ev| {
            if matches!(ev, tauri::WindowEvent::Destroyed | tauri::WindowEvent::CloseRequested { .. }) {
                recs_clone.lock().unwrap_or_else(|e| e.into_inner()).remove(&label_clone);
            }
        });

        self.records.lock().unwrap_or_else(|e| e.into_inner()).insert(
            label.clone(),
            ManagedWindowRecord {
                label: label.clone(),
                plugin_id: plugin_id.to_string(),
                win_id,
                kind,
                width,
                height,
                offset_x,
                offset_y,
            },
        );

        if let Some(main_win) = app.get_webview_window("main") {
            self.sync_anchored_to_main(app, &main_win);
        }
        Ok(label)
    }

    pub fn update_plugin_window(
        &self,
        app: &AppHandle,
        plugin_id: &str,
        win_id: &str,
        patch: Value,
    ) -> Result<(), String> {
        let label = Self::make_label(plugin_id, win_id);
        let Some(win) = app.get_webview_window(&label) else {
            return Ok(());
        };
        if let (Some(w), Some(h)) = (
            patch.get("width").and_then(|v| v.as_f64()),
            patch.get("height").and_then(|v| v.as_f64()),
        ) {
            let _ = win.set_size(LogicalSize::new(w.clamp(40.0, 1400.0), h.clamp(16.0, 900.0)));
        }
        if let Some(visible) = patch.get("visible").and_then(|v| v.as_bool()) {
            if visible {
                let _ = win.show();
            } else {
                let _ = win.hide();
            }
        }
        if let Some(rec) = self.records.lock().unwrap_or_else(|e| e.into_inner()).get_mut(&label) {
            if let Some(ox) = patch.get("offsetX").and_then(|v| v.as_f64()) {
                rec.offset_x = ox;
            }
            if let Some(oy) = patch.get("offsetY").and_then(|v| v.as_f64()) {
                rec.offset_y = oy;
            }
        }
        if let Some(main_win) = app.get_webview_window("main") {
            self.sync_anchored_to_main(app, &main_win);
        }
        Ok(())
    }

    pub fn post_to_window(&self, app: &AppHandle, plugin_id: &str, win_id: &str, msg: Value) {
        let label = Self::make_label(plugin_id, win_id);
        let _ = app.emit_to(&label, "plugin:window_message", msg);
    }

    pub fn close_plugin_window(&self, app: &AppHandle, plugin_id: &str, win_id: &str) {
        let label = Self::make_label(plugin_id, win_id);
        self.records.lock().unwrap_or_else(|e| e.into_inner()).remove(&label);
        if let Some(win) = app.get_webview_window(&label) {
            let _ = win.close();
        }
    }

    pub fn close_all_for_plugin(&self, app: &AppHandle, plugin_id: &str) {
        let labels: Vec<String> = {
            let mut recs = self.records.lock().unwrap_or_else(|e| e.into_inner());
            let rm: Vec<String> = recs
                .values()
                .filter(|r| r.plugin_id == plugin_id)
                .map(|r| r.label.clone())
                .collect();
            for l in &rm {
                recs.remove(l);
            }
            rm
        };
        for label in labels {
            if let Some(win) = app.get_webview_window(&label) {
                let _ = win.close();
            }
        }
    }

    /// Ensures the built-in click-through sibling `dock-toast` window exists, is positioned
    /// directly beneath the main dock, and emits pure colored token pills (`Buy · OB · TP`).
    pub fn show_dock_toast(&self, app: &AppHandle, payload: Value) -> Result<(), String> {
        let toast_win = if let Some(w) = app.get_webview_window(DOCK_TOAST_LABEL) {
            w
        } else {
            let w = WebviewWindowBuilder::new(
                app,
                DOCK_TOAST_LABEL,
                WebviewUrl::App("index.html?view=dock-toast".into()),
            )
            .title("MT5TickDesk Toast")
            .inner_size(340.0, 52.0)
            .decorations(false)
            .transparent(true)
            .always_on_top(false)
            .skip_taskbar(true)
            .focused(false)
            .resizable(false)
            .visible(false)
            .build()
            .map_err(|e| format!("failed to build dock-toast window: {e}"))?;
            let _ = w.set_ignore_cursor_events(true);
            apply_clickthrough_noactivate(&w);
            w
        };

        if let Some(main_win) = app.get_webview_window("main") {
            position_toast_beneath_main(&main_win, &toast_win);
        }
        let toast_seq = self.toast_seq.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        let _ = toast_win.show();
        let _ = app.emit_to(DOCK_TOAST_LABEL, "dock:toast_show", payload.clone());
        let _ = app.emit("dock:toast_fallback", payload.clone());
        // Re-emit shortly after mount in case the webview just initialized, guarded by
        // monotonic sequence ID so a stale toast never overwrites a newer one or a hide.
        let app_re = app.clone();
        let seq_ref = self.toast_seq.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(280));
            if seq_ref.load(Ordering::Acquire) == toast_seq {
                let _ = app_re.emit_to(DOCK_TOAST_LABEL, "dock:toast_show", payload);
            }
        });
        Ok(())
    }

    pub fn hide_dock_toast(&self, app: &AppHandle) {
        self.toast_seq.fetch_add(1, Ordering::AcqRel);
        if let Some(w) = app.get_webview_window(DOCK_TOAST_LABEL) {
            let _ = w.hide();
        }
    }

    /// Synchronously repositions `dock-toast` and all plugin `anchored-panel`/`edge-overlay`/`toast`
    /// windows relative to the main dock window (zero drift on drag/resize/DPI/monitor change!).
    pub fn sync_anchored_to_main(&self, app: &AppHandle, main_win: &tauri::WebviewWindow) {
        if let Some(toast_win) = app.get_webview_window(DOCK_TOAST_LABEL) {
            position_toast_beneath_main(main_win, &toast_win);
        }
        let scale = main_win.scale_factor().unwrap_or(1.0);
        let Ok(pos) = main_win.outer_position() else { return };
        let Ok(sz) = main_win.outer_size() else { return };
        let mx = pos.x as f64 / scale;
        let my = pos.y as f64 / scale;
        let mw = sz.width as f64 / scale;
        let mh = sz.height as f64 / scale;

        let recs: Vec<ManagedWindowRecord> = self
            .records
            .lock().unwrap_or_else(|e| e.into_inner())
            .values()
            .filter(|r| {
                matches!(
                    r.kind,
                    SiblingWindowKind::Toast
                        | SiblingWindowKind::AnchoredPanel
                        | SiblingWindowKind::EdgeOverlay
                )
            })
            .cloned()
            .collect();

        for r in recs {
            if let Some(w) = app.get_webview_window(&r.label) {
                let target_x = match r.kind {
                    SiblingWindowKind::EdgeOverlay => mx + mw + r.offset_x,
                    _ => mx + r.offset_x,
                };
                let target_y = match r.kind {
                    SiblingWindowKind::EdgeOverlay => my,
                    _ => my + mh + r.offset_y,
                };
                let _ = w.set_position(LogicalPosition::new(target_x, target_y));
            }
        }
        let _ = app.emit(
            "dock:geometry",
            json!({ "x": mx, "y": my, "width": mw, "height": mh, "scale": scale }),
        );
    }
}

fn position_toast_beneath_main(main_win: &tauri::WebviewWindow, toast_win: &tauri::WebviewWindow) {
    let scale = main_win.scale_factor().unwrap_or(1.0);
    let Ok(mpos) = main_win.outer_position() else { return };
    let Ok(msz) = main_win.outer_size() else { return };
    let mx = mpos.x as f64 / scale;
    let my = mpos.y as f64 / scale;
    let mw = msz.width as f64 / scale;
    let mh = msz.height as f64 / scale;

    let toast_w = mw.clamp(280.0, 420.0);
    let toast_h = 50.0;
    let mut tx = mx + (mw - toast_w) / 2.0;
    let mut ty = my + mh + 2.0;

    if let Ok(mons) = main_win.available_monitors() {
        let rects: Vec<ScreenRect> = mons
            .into_iter()
            .map(|m| {
                let p = m.position();
                let s = m.size();
                let ms = m.scale_factor();
                ScreenRect {
                    x: (p.x as f64 / ms) as i32,
                    y: (p.y as f64 / ms) as i32,
                    width: (s.width as f64 / ms) as i32,
                    height: (s.height as f64 / ms) as i32,
                }
            })
            .collect();
        let (cx, cy) = clamp_rect_to_monitors(tx as i32, ty as i32, toast_w as i32, toast_h as i32, &rects);
        tx = cx as f64;
        ty = cy as f64;
    }

    let _ = toast_win.set_size(LogicalSize::new(toast_w, toast_h));
    let _ = toast_win.set_position(LogicalPosition::new(tx, ty));
}

#[cfg(windows)]
fn apply_clickthrough_noactivate(win: &tauri::WebviewWindow) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TRANSPARENT,
    };
    if let Ok(hwnd) = win.hwnd() {
        unsafe {
            let h = hwnd.0 as HWND;
            let cur = GetWindowLongPtrW(h, GWL_EXSTYLE);
            let next = cur
                | (WS_EX_NOACTIVATE as isize)
                | (WS_EX_TRANSPARENT as isize)
                | (WS_EX_TOOLWINDOW as isize);
            SetWindowLongPtrW(h, GWL_EXSTYLE, next);
        }
    }
}

#[cfg(not(windows))]
fn apply_clickthrough_noactivate(_win: &tauri::WebviewWindow) {}
