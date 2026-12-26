//! Focus-scoped `CapsLock` hotkey intercept (Windows `WH_KEYBOARD_LL`).
//!
//! Safety guarantees:
//! - Swallows `CapsLock` (zero LED toggle!) **ONLY** when ALL 4 hold:
//!   1. `CapsLock` is actively bound in the dynamic hotkey registry.
//!   2. Foreground window belongs to `MT5TickDesk` (not minimized) OR attached `terminal64.exe`.
//!   3. No text `<input>` / `<textarea>` / `[contenteditable]` element is focused.
//!   4. Cleanly releases state on focus change, unbind, disable, or exit.
//! - On non-Windows hosts (Linux/Wayland), reports graceful fallback (`F9` / `PrintScreen`).

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct CapsLockGuardState {
    pub capslock_bound: Arc<AtomicBool>,
    pub text_input_focused: Arc<AtomicBool>,
    pub app_minimized: Arc<AtomicBool>,
    pub mt5_hwnd: Arc<AtomicIsize>,
    pub mt5_pid: Arc<AtomicU32>,
    pub app_pid: u32,
}

impl Default for CapsLockGuardState {
    fn default() -> Self {
        Self {
            capslock_bound: Arc::new(AtomicBool::new(false)),
            text_input_focused: Arc::new(AtomicBool::new(false)),
            app_minimized: Arc::new(AtomicBool::new(false)),
            mt5_hwnd: Arc::new(AtomicIsize::new(0)),
            mt5_pid: Arc::new(AtomicU32::new(0)),
            app_pid: std::process::id(),
        }
    }
}

#[cfg(windows)]
mod win_impl {
    use super::CapsLockGuardState;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, OnceLock};
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_CAPITAL;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId,
        IsIconic, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
        MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    struct HookCtx {
        state: CapsLockGuardState,
        tx: Sender<()>,
        swallowed_down: AtomicBool,
    }

    static HOOK_CTX: OnceLock<Arc<HookCtx>> = OnceLock::new();

    fn should_intercept(ctx: &HookCtx) -> bool {
        if !ctx.state.capslock_bound.load(Ordering::Acquire) {
            return false;
        }
        if ctx.state.text_input_focused.load(Ordering::Acquire) {
            return false;
        }
        unsafe {
            let fg = GetForegroundWindow();
            if fg.is_null() {
                return false;
            }
            if IsIconic(fg) != 0 {
                return false;
            }
            let mut fg_pid: u32 = 0;
            GetWindowThreadProcessId(fg, &mut fg_pid);

            let is_app = fg_pid == ctx.state.app_pid
                && !ctx.state.app_minimized.load(Ordering::Acquire);
            if is_app {
                return true;
            }
            let target_hwnd = ctx.state.mt5_hwnd.load(Ordering::Relaxed);
            if target_hwnd != 0 && (fg as isize) == target_hwnd {
                return true;
            }
            let target_pid = ctx.state.mt5_pid.load(Ordering::Relaxed);
            if target_pid != 0 && fg_pid == target_pid {
                return true;
            }
            false
        }
    }

    unsafe extern "system" fn ll_keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && lparam != 0 {
            let kbd = &*(lparam as *const KBDLLHOOKSTRUCT);
            if kbd.vkCode == u32::from(VK_CAPITAL) {
                if let Some(ctx) = HOOK_CTX.get() {
                    let msg = wparam as u32;
                    if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
                        if should_intercept(ctx) {
                            if !ctx.swallowed_down.swap(true, Ordering::AcqRel) {
                                let _ = ctx.tx.send(());
                            }
                            return 1; // swallow — LED never toggles!
                        }
                        ctx.swallowed_down.store(false, Ordering::Release);
                    } else if msg == WM_KEYUP || msg == WM_SYSKEYUP {
                        if ctx.swallowed_down.swap(false, Ordering::AcqRel) && should_intercept(ctx) {
                            return 1;
                        }
                    }
                }
            }
        }
        CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
    }

    pub fn spawn_hook(state: CapsLockGuardState, tx: Sender<()>) -> bool {
        let _ = HOOK_CTX.set(Arc::new(HookCtx {
            state,
            tx,
            swallowed_down: AtomicBool::new(false),
        }));
        std::thread::Builder::new()
            .name("mt5tickdesk-capslock-hook".to_string())
            .spawn(|| unsafe {
                let hmod = GetModuleHandleW(std::ptr::null());
                let hook: HHOOK = SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_keyboard_proc), hmod, 0);
                if hook.is_null() {
                    return;
                }
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let _ = UnhookWindowsHookEx(hook);
            })
            .is_ok()
    }
}

#[cfg(not(windows))]
mod win_impl {
    use super::CapsLockGuardState;
    use std::sync::mpsc::Sender;
    pub fn spawn_hook(_state: CapsLockGuardState, _tx: Sender<()>) -> bool {
        false
    }
}

pub fn spawn_capslock_hook(state: CapsLockGuardState, on_press: std::sync::mpsc::Sender<()>) -> bool {
    win_impl::spawn_hook(state, on_press)
}
