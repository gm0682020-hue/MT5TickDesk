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
        EnumWindows, GetClassNameW, GetWindow, GetWindowThreadProcessId, IsWindowVisible,
        SetWindowLongPtrW, SetWindowPos, GWLP_HWNDPARENT, GW_OWNER, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SWP_NOZORDER,
    };

    struct EnumSearch {
        found_hwnd: isize,
    }

    unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        if !GetWindow(hwnd, GW_OWNER).is_null() {
            return 1;
        }

        let mut class_buf = [0u16; 128];
        let class_len = GetClassNameW(hwnd, class_buf.as_mut_ptr(), class_buf.len() as i32);
        if class_len > 0 {
            let class_name =
                OsString::from_wide(&class_buf[..class_len as usize]).to_string_lossy().into_owned();
            if class_name.starts_with("MetaQuotes::MetaTrader::5") {
                let state = &mut *(lparam as *mut EnumSearch);
                state.found_hwnd = hwnd as isize;
                return 0;
            }
        }

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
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
                        return 0;
                    }
                }
            }
        }

        1
    }

    pub fn find_mt5_main_hwnd() -> Option<isize> {
        let mut search = EnumSearch { found_hwnd: 0 };
        unsafe {
            EnumWindows(
                Some(enum_windows_proc),
                (&mut search as *mut EnumSearch) as LPARAM,
            );
        }
        if search.found_hwnd != 0 {
            Some(search.found_hwnd)
        } else {
            None
        }
    }

    pub fn apply_win32_owner_anchor(window_hwnd: isize, enable: bool) -> AnchorResult {
        let mt5 = find_mt5_main_hwnd();
        if window_hwnd == 0 {
            return AnchorResult {
                anchored: false,
                mt5_found: mt5.is_some(),
                reason: Some("invalid window handle".to_string()),
            };
        }

        if enable {
            let Some(mt5_hwnd) = mt5 else {
                unsafe {
                    SetWindowLongPtrW(window_hwnd as HWND, GWLP_HWNDPARENT, 0);
                }
                return AnchorResult {
                    anchored: false,
                    mt5_found: false,
                    reason: Some("MetaTrader 5 main window not found".to_string()),
                };
            };
            unsafe {
                SetWindowLongPtrW(window_hwnd as HWND, GWLP_HWNDPARENT, mt5_hwnd);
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
                anchored: true,
                mt5_found: true,
                reason: None,
            }
        } else {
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
                anchored: false,
                mt5_found: mt5.is_some(),
                reason: None,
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

    pub fn find_mt5_main_hwnd() -> Option<isize> {
        None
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

    pub fn set_webview2_memory_level(_window: &tauri::WebviewWindow, _low: bool) {}
}

#[cfg(windows)]
pub use win32_impl::{apply_win32_owner_anchor, find_mt5_main_hwnd, set_webview2_memory_level};

#[cfg(not(windows))]
pub use non_win32_impl::{apply_win32_owner_anchor, find_mt5_main_hwnd, set_webview2_memory_level};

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
