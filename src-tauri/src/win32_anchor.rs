use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnchorResult {
    pub anchored: bool,
    pub mt5_found: bool,
    pub reason: Option<String>,
}

/// Clamps a window rectangle `(x, y, width, height)` cleanly into the nearest visible
/// monitor bounds so disconnecting an external monitor never strands the Focus Bar off-screen.
pub fn clamp_rect_to_monitors(
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    monitors: &[ScreenRect],
) -> (i32, i32) {
    if monitors.is_empty() {
        return (x.max(0), y.max(0));
    }

    let cx = x as i64 + (width.max(1) as i64) / 2;
    let cy = y as i64 + (height.max(1) as i64) / 2;

    let mut best = monitors[0];
    let mut best_dist = i128::MAX;

    for &mon in monitors {
        if mon.width <= 0 || mon.height <= 0 {
            continue;
        }
        let min_x = mon.x as i64;
        let max_x = mon.x as i64 + mon.width as i64;
        let min_y = mon.y as i64;
        let max_y = mon.y as i64 + mon.height as i64;

        let clamped_cx = cx.clamp(min_x, max_x);
        let clamped_cy = cy.clamp(min_y, max_y);
        let dx = (cx - clamped_cx) as i128;
        let dy = (cy - clamped_cy) as i128;
        let dist_sq = dx * dx + dy * dy;

        if dist_sq < best_dist {
            best_dist = dist_sq;
            best = mon;
            if dist_sq == 0 {
                break;
            }
        }
    }

    let max_x = best.x + (best.width - width).max(0);
    let max_y = best.y + (best.height - height).max(0);
    (x.clamp(best.x, max_x), y.clamp(best.y, max_y))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mt5MinAction {
    None,
    Hide { mask_to_hide: u8 },
    Restore { mask_to_restore: u8 },
}

/// Pure decision helper for hiding/restoring companion windows across MT5 minimize/restore cycles.
/// Must run BEFORE filtering `target_hwnds` by `is_visible()` so hidden windows actually restore.
pub fn decide_mt5_min_action(
    mt5_minimized: bool,
    hidden_for_mt5_min: bool,
    hidden_vis_mask: u8,
    current_vis_mask: u8,
) -> Mt5MinAction {
    if mt5_minimized {
        if !hidden_for_mt5_min && current_vis_mask != 0 {
            Mt5MinAction::Hide {
                mask_to_hide: current_vis_mask,
            }
        } else {
            Mt5MinAction::None
        }
    } else if hidden_for_mt5_min {
        Mt5MinAction::Restore {
            mask_to_restore: if hidden_vis_mask != 0 {
                hidden_vis_mask
            } else {
                1
            },
        }
    } else {
        Mt5MinAction::None
    }
}

#[cfg(windows)]
mod win32_impl {
    use super::AnchorResult;
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindow, GetWindowThreadProcessId, IsIconic, IsWindow,
        IsWindowVisible, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_HWNDPARENT, GW_OWNER,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE,
    };

    struct EnumSearch {
        found_hwnd: isize,
        found_pid: u32,
    }

    unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        if !GetWindow(hwnd, GW_OWNER).is_null() {
            return 1;
        }

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);

        let mut class_buf = [0u16; 128];
        let class_len = GetClassNameW(hwnd, class_buf.as_mut_ptr(), class_buf.len() as i32);
        if class_len > 0 {
            let class_name =
                OsString::from_wide(&class_buf[..class_len as usize]).to_string_lossy().into_owned();
            if class_name.starts_with("MetaQuotes::MetaTrader::5") {
                let state = &mut *(lparam as *mut EnumSearch);
                state.found_hwnd = hwnd as isize;
                state.found_pid = pid;
                return 0;
            }
        }

        if pid != 0 {
            let proc_handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if !proc_handle.is_null() {
                let mut path_buf = [0u16; 512];
                let mut len = path_buf.len() as u32;
                let ok = QueryFullProcessImageNameW(proc_handle, 0, path_buf.as_mut_ptr(), &mut len);
                CloseHandle(proc_handle);
                if ok != 0 && len > 0 {
                    let exe_path =
                        OsString::from_wide(&path_buf[..len as usize]).to_string_lossy().into_owned();
                    let lower = exe_path.to_ascii_lowercase();
                    if lower.ends_with("\\terminal64.exe") || lower == "terminal64.exe" {
                        let state = &mut *(lparam as *mut EnumSearch);
                        state.found_hwnd = hwnd as isize;
                        state.found_pid = pid;
                        return 0;
                    }
                }
            }
        }

        1
    }

    pub fn find_mt5_main_window() -> Option<(isize, u32)> {
        let mut search = EnumSearch {
            found_hwnd: 0,
            found_pid: 0,
        };
        unsafe {
            EnumWindows(
                Some(enum_windows_proc),
                (&mut search as *mut EnumSearch) as LPARAM,
            );
        }
        if search.found_hwnd != 0 {
            Some((search.found_hwnd, search.found_pid))
        } else {
            None
        }
    }

    pub fn find_mt5_main_hwnd() -> Option<isize> {
        find_mt5_main_window().map(|(h, _)| h)
    }

    pub fn is_window_alive(hwnd: isize) -> bool {
        if hwnd == 0 {
            return false;
        }
        unsafe { IsWindow(hwnd as HWND) != 0 && IsWindowVisible(hwnd as HWND) != 0 }
    }

    /// Never attaches `GWLP_HWNDPARENT` to MT5 so minimizing MT5 keeps MT5TickDesk visible!
    /// Z-order relative to MT5 vs other apps is managed by `spawn_smart_z_order_watcher`.
    pub fn apply_win32_owner_anchor(window_hwnd: isize, enable: bool) -> AnchorResult {
        let mt5 = find_mt5_main_hwnd();
        if window_hwnd == 0 {
            return AnchorResult {
                anchored: false,
                mt5_found: mt5.is_some(),
                reason: Some("invalid window handle".to_string()),
            };
        }

        unsafe {
            SetWindowLongPtrW(window_hwnd as HWND, GWLP_HWNDPARENT, 0);
            SetWindowPos(
                window_hwnd as HWND,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        AnchorResult {
            anchored: enable && mt5.is_some(),
            mt5_found: mt5.is_some(),
            reason: if enable && mt5.is_none() {
                Some("MetaTrader 5 main window not found".to_string())
            } else {
                None
            },
        }
    }

    pub fn apply_smart_z_order(
        z_state: &super::SmartZOrderState,
        app: &tauri::AppHandle,
    ) {
        use std::sync::atomic::Ordering;
        use tauri::Manager;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, HWND_NOTOPMOST, HWND_TOPMOST,
        };

        if !z_state.active.load(Ordering::Acquire) {
            return;
        }

        let mut all_hwnds: [Option<HWND>; 3] = [None, None, None];
        let mut cur_vis_mask: u8 = 0;
        for (bit, lbl) in ["main", "journal", "dock-toast"].iter().enumerate() {
            if let Some(w) = app.get_webview_window(lbl) {
                if let Ok(h) = w.hwnd() {
                    all_hwnds[bit] = Some(h.0 as HWND);
                    if w.is_visible().unwrap_or(false) {
                        cur_vis_mask |= 1u8 << bit;
                    }
                }
            }
        }

        let mt5_hwnd = z_state.mt5_hwnd.load(Ordering::Relaxed);
        let mt5_pid = z_state.mt5_pid.load(Ordering::Relaxed);
        let mt5_minimized = unsafe {
            mt5_hwnd != 0 && IsWindow(mt5_hwnd as HWND) != 0 && IsIconic(mt5_hwnd as HWND) != 0
        };

        // Handle MT5 minimize/restore BEFORE filtering targets by is_visible(),
        // otherwise hidden Focus Bar / Journal / Toast return early and stay hidden forever.
        match super::decide_mt5_min_action(
            mt5_minimized,
            z_state.hidden_for_mt5_min.load(Ordering::Acquire),
            z_state.hidden_vis_mask.load(Ordering::Acquire),
            cur_vis_mask,
        ) {
            super::Mt5MinAction::Hide { mask_to_hide } => {
                unsafe {
                    for (bit, h_opt) in all_hwnds.iter().enumerate() {
                        if (mask_to_hide & (1u8 << bit)) != 0 {
                            if let Some(h) = h_opt {
                                ShowWindow(*h, SW_HIDE);
                            }
                        }
                    }
                }
                z_state.last_z_mode.store(4, Ordering::Relaxed);
                z_state.hidden_vis_mask.store(mask_to_hide, Ordering::Release);
                z_state.hidden_for_mt5_min.store(true, Ordering::Release);
                return;
            }
            super::Mt5MinAction::Restore { mask_to_restore } => {
                unsafe {
                    for (bit, h_opt) in all_hwnds.iter().enumerate() {
                        if (mask_to_restore & (1u8 << bit)) != 0 {
                            if let Some(h) = h_opt {
                                ShowWindow(*h, SW_SHOWNOACTIVATE);
                                cur_vis_mask |= 1u8 << bit;
                            }
                        }
                    }
                }
                z_state.hidden_for_mt5_min.store(false, Ordering::Release);
                z_state.hidden_vis_mask.store(0, Ordering::Release);
                z_state.reset_cache();
            }
            super::Mt5MinAction::None => {
                if mt5_minimized {
                    return;
                }
            }
        }

        let journal_pinned = z_state.journal_topmost.load(Ordering::Acquire);
        let manual_topmost = z_state.manual_override_topmost.load(Ordering::Acquire);
        let mut target_hwnds: Vec<(usize, HWND)> = Vec::with_capacity(3);
        for (bit, h_opt) in all_hwnds.iter().enumerate() {
            if (cur_vis_mask & (1u8 << bit)) != 0 {
                if let Some(h) = h_opt {
                    target_hwnds.push((bit, *h));
                }
            }
        }
        if target_hwnds.is_empty() {
            return;
        }
        let vis_mask = cur_vis_mask;

        // Manual Always-on-Top override (Focus Bar manual pin keeps companions above MT5;
        // journal_topmost pins ONLY the journal window without leaking into Focus Bar state).
        if manual_topmost {
            unsafe {
                for &(_, h) in &target_hwnds {
                    SetWindowPos(
                        h,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
            return;
        }

        unsafe {
            let fg = GetForegroundWindow();
            if fg.is_null() {
                // Keep current visible state (e.g., transient focus gap during MT5 minimize)
                return;
            }
            let mut fg_pid: u32 = 0;
            GetWindowThreadProcessId(fg, &mut fg_pid);

            let is_app = fg_pid == z_state.app_pid;
            let is_mt5 = (mt5_hwnd != 0 && (fg as isize) == mt5_hwnd)
                || (mt5_pid != 0 && fg_pid == mt5_pid);

            // Check for desktop / taskbar / Alt+Tab / Start shell windows
            let mut class_buf = [0u16; 128];
            let class_len = GetClassNameW(fg, class_buf.as_mut_ptr(), class_buf.len() as i32);
            let is_shell = if class_len > 0 {
                let cn = OsString::from_wide(&class_buf[..class_len as usize]).to_string_lossy().into_owned();
                matches!(
                    cn.as_str(),
                    "Shell_TrayWnd"
                        | "Shell_SecondaryTrayWnd"
                        | "Progman"
                        | "WorkerW"
                        | "XamlExplorerHostIslandWindow"
                        | "MultitaskingViewFrame"
                        | "Windows.UI.Core.CoreWindow"
                )
            } else {
                false
            };

            let fg_key = fg as isize;
            let desired_mode: u8 = if is_app || is_mt5 {
                1 // Topmost above MT5
            } else if is_shell {
                // Minimized MT5 shifted focus to taskbar/desktop: stay visible!
                2
            } else {
                // User switched to another app (e.g., Brave, Explorer): drop cleanly behind it!
                3
            };

            let prev_mode = z_state.last_z_mode.load(Ordering::Relaxed);
            let prev_fg = z_state.last_fg_hwnd.load(Ordering::Relaxed);
            let prev_vis = z_state.last_vis_mask.load(Ordering::Relaxed);
            if prev_mode == desired_mode && prev_fg == fg_key && prev_vis == vis_mask {
                return;
            }
            z_state.last_z_mode.store(desired_mode, Ordering::Relaxed);
            z_state.last_fg_hwnd.store(fg_key, Ordering::Relaxed);
            z_state.last_vis_mask.store(vis_mask, Ordering::Relaxed);

            match desired_mode {
                1 | 2 => {
                    for &(_, h) in &target_hwnds {
                        SetWindowPos(
                            h,
                            HWND_TOPMOST,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                        );
                    }
                }
                _ => {
                    for &(bit, h) in &target_hwnds {
                        if bit == 1 && journal_pinned {
                            SetWindowPos(
                                h,
                                HWND_TOPMOST,
                                0,
                                0,
                                0,
                                0,
                                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                            );
                            continue;
                        }
                        SetWindowPos(
                            h,
                            HWND_NOTOPMOST,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                        );
                        SetWindowPos(
                            h,
                            fg,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                        );
                    }
                }
            }
        }
    }

    pub fn set_webview2_memory_level(window: &tauri::WebviewWindow, low: bool) {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        };
        use windows_core::Interface;

        let _ = window.with_webview(move |webview| {
            let controller = webview.controller();
            unsafe {
                if let Ok(core) = controller.CoreWebView2() {
                    if let Ok(wv19) = core.cast::<ICoreWebView2_19>() {
                        let level = if low {
                            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                        } else {
                            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                        };
                        let _ = wv19.SetMemoryUsageTargetLevel(level);
                    }
                }
            }
        });
    }
}

#[cfg(not(windows))]
mod non_win32_impl {
    use super::AnchorResult;

    pub fn find_mt5_main_window() -> Option<(isize, u32)> {
        None
    }

    pub fn find_mt5_main_hwnd() -> Option<isize> {
        None
    }

    pub fn is_window_alive(_hwnd: isize) -> bool {
        false
    }

    pub fn apply_win32_owner_anchor(_window_hwnd: isize, enable: bool) -> AnchorResult {
        AnchorResult {
            anchored: false,
            mt5_found: false,
            reason: if enable {
                Some("Win32 owner anchor is only supported on Windows".to_string())
            } else {
                None
            },
        }
    }

    pub fn apply_smart_z_order(_z_state: &super::SmartZOrderState, _app: &tauri::AppHandle) {}

    pub fn set_webview2_memory_level(_window: &tauri::WebviewWindow, _low: bool) {}
}

#[derive(Debug, Clone)]
pub struct SmartZOrderState {
    pub active: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub manual_override_topmost: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub journal_topmost: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub mt5_hwnd: std::sync::Arc<std::sync::atomic::AtomicIsize>,
    pub mt5_pid: std::sync::Arc<std::sync::atomic::AtomicU32>,
    pub last_z_mode: std::sync::Arc<std::sync::atomic::AtomicU8>,
    pub last_fg_hwnd: std::sync::Arc<std::sync::atomic::AtomicIsize>,
    pub last_vis_mask: std::sync::Arc<std::sync::atomic::AtomicU8>,
    pub hidden_for_mt5_min: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub hidden_vis_mask: std::sync::Arc<std::sync::atomic::AtomicU8>,
    pub app_pid: u32,
}

impl Default for SmartZOrderState {
    fn default() -> Self {
        Self {
            active: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            manual_override_topmost: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            journal_topmost: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            mt5_hwnd: std::sync::Arc::new(std::sync::atomic::AtomicIsize::new(0)),
            mt5_pid: std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0)),
            last_z_mode: std::sync::Arc::new(std::sync::atomic::AtomicU8::new(0)),
            last_fg_hwnd: std::sync::Arc::new(std::sync::atomic::AtomicIsize::new(0)),
            last_vis_mask: std::sync::Arc::new(std::sync::atomic::AtomicU8::new(0)),
            hidden_for_mt5_min: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            hidden_vis_mask: std::sync::Arc::new(std::sync::atomic::AtomicU8::new(0)),
            app_pid: std::process::id(),
        }
    }
}

impl SmartZOrderState {
    pub fn reset_cache(&self) {
        self.last_z_mode.store(0, std::sync::atomic::Ordering::Relaxed);
        self.last_fg_hwnd.store(0, std::sync::atomic::Ordering::Relaxed);
        self.last_vis_mask.store(0, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(windows)]
pub use win32_impl::{
    apply_smart_z_order, apply_win32_owner_anchor, find_mt5_main_hwnd, find_mt5_main_window,
    is_window_alive, set_webview2_memory_level,
};

#[cfg(not(windows))]
pub use non_win32_impl::{
    apply_smart_z_order, apply_win32_owner_anchor, find_mt5_main_hwnd, find_mt5_main_window,
    is_window_alive, set_webview2_memory_level,
};

pub fn spawn_smart_z_order_watcher(
    z_state: SmartZOrderState,
    app: tauri::AppHandle,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    std::thread::Builder::new()
        .name("mt5tickdesk-zorder-watcher".to_string())
        .spawn(move || {
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(100));
                apply_smart_z_order(&z_state, &app);
            }
        })
        .ok();
}

pub fn apply_window_anchor(window: &tauri::WebviewWindow, enable: bool) -> AnchorResult {
    #[cfg(windows)]
    {
        match window.hwnd() {
            Ok(hwnd) => apply_win32_owner_anchor(hwnd.0 as isize, enable),
            Err(e) => AnchorResult {
                anchored: false,
                mt5_found: find_mt5_main_hwnd().is_some(),
                reason: Some(format!("failed to obtain HWND: {e}")),
            },
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        apply_win32_owner_anchor(0, enable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mt5_minimize_hidden_restore_cycle_preserves_visibility_mask() {
        // Initial: main (bit 0) and dock-toast (bit 2) visible; journal (bit 1) hidden
        assert_eq!(
            decide_mt5_min_action(true, false, 0, 0b101),
            Mt5MinAction::Hide { mask_to_hide: 0b101 }
        );
        // While minimized and all windows are now invisible (vis_mask == 0), stay idle
        assert_eq!(decide_mt5_min_action(true, true, 0b101, 0), Mt5MinAction::None);
        // MT5 restores while all windows are still hidden (vis_mask == 0): MUST restore saved mask!
        assert_eq!(
            decide_mt5_min_action(false, true, 0b101, 0),
            Mt5MinAction::Restore {
                mask_to_restore: 0b101
            }
        );
        // After restore, normal tick does nothing
        assert_eq!(
            decide_mt5_min_action(false, false, 0, 0b101),
            Mt5MinAction::None
        );
    }
}
