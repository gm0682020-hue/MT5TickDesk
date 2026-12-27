//! Focus-scoped `CapsLock` and Journal `Enter` hotkey intercept (Windows `WH_KEYBOARD_LL`).
//!
//! Safety guarantees:
//! - Swallows `CapsLock` (zero LED toggle!) **ONLY** when ALL 4 hold:
//!   1. `CapsLock` is actively bound in the dynamic hotkey registry.
//!   2. Foreground window belongs to `MT5TickDesk` (not minimized) OR attached `terminal64.exe`.
//!   3. No text `<input>` / `<textarea>` / `[contenteditable]` element is focused.
//!   4. Cleanly releases state on focus change, unbind, disable, or exit.
//! - Swallows `Enter` (`VK_RETURN`) **ONLY** when `journal_ready_for_enter` is `true`
//!   (i.e. `quick-journal` draft is at level 3 ready to commit), foreground is MT5/MT5TickDesk,
//!   and no text input is focused — so MT5 never opens its fast-navigation bar on commit.
//! - On non-Windows hosts (Linux/Wayland), reports graceful fallback (`F9` / `PrintScreen`).

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookKeyEvent {
    CapsLock,
    Enter,
}

#[derive(Debug, Clone)]
pub struct CapsLockGuardState {
    pub capslock_bound: Arc<AtomicBool>,
    pub journal_ready_for_enter: Arc<AtomicBool>,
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
            journal_ready_for_enter: Arc::new(AtomicBool::new(false)),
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
    use super::{CapsLockGuardState, HookKeyEvent};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, OnceLock};
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CAPITAL, VK_RETURN,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId,
        IsIconic, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
        MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    struct HookCtx {
        state: CapsLockGuardState,
        tx: Sender<HookKeyEvent>,
        swallowed_caps_down: AtomicBool,
        swallowed_enter_down: AtomicBool,
    }

    static HOOK_CTX: OnceLock<Arc<HookCtx>> = OnceLock::new();

    fn is_target_window_focused(ctx: &HookCtx) -> bool {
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
            let msg = wparam as u32;
            let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;

            if let Some(ctx) = HOOK_CTX.get() {
                if kbd.vkCode == u32::from(VK_CAPITAL) {
                    if is_down {
                        if ctx.state.capslock_bound.load(Ordering::Acquire)
                            && is_target_window_focused(ctx)
                        {
                            if !ctx.swallowed_caps_down.swap(true, Ordering::AcqRel) {
                                let _ = ctx.tx.send(HookKeyEvent::CapsLock);
                            }
                            return 1; // swallow — LED never toggles!
                        }
                        ctx.swallowed_caps_down.store(false, Ordering::Release);
                    } else if is_up
                        && ctx.swallowed_caps_down.swap(false, Ordering::AcqRel)
                    {
                        return 1;
                    }
                } else if kbd.vkCode == u32::from(VK_RETURN) {
                    let mod_down = (GetAsyncKeyState(0x11) as u16 & 0x8000) != 0 // VK_CONTROL
                        || (GetAsyncKeyState(0x10) as u16 & 0x8000) != 0         // VK_SHIFT
                        || (GetAsyncKeyState(0x12) as u16 & 0x8000) != 0;        // VK_MENU
                    if is_down {
                        if !mod_down
                            && ctx.state.journal_ready_for_enter.load(Ordering::Acquire)
                            && is_target_window_focused(ctx)
                        {
                            if !ctx.swallowed_enter_down.swap(true, Ordering::AcqRel) {
                                let _ = ctx.tx.send(HookKeyEvent::Enter);
                            }
                            return 1; // swallow — MT5 fast-nav bar never opens!
                        }
                        ctx.swallowed_enter_down.store(false, Ordering::Release);
                    } else if is_up
                        && ctx.swallowed_enter_down.swap(false, Ordering::AcqRel)
                    {
                        return 1;
                    }
                }
            }
        }
        CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
    }

    pub fn spawn_hook(state: CapsLockGuardState, tx: Sender<HookKeyEvent>) -> bool {
        let _ = HOOK_CTX.set(Arc::new(HookCtx {
            state,
            tx,
            swallowed_caps_down: AtomicBool::new(false),
            swallowed_enter_down: AtomicBool::new(false),
        }));
        std::thread::Builder::new()
            .name("mt5tickdesk-keyboard-hook".to_string())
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
    use super::{CapsLockGuardState, HookKeyEvent};
    use std::sync::mpsc::Sender;
    pub fn spawn_hook(_state: CapsLockGuardState, _tx: Sender<HookKeyEvent>) -> bool {
        false
    }
}

pub fn spawn_capslock_hook(
    state: CapsLockGuardState,
    on_event: std::sync::mpsc::Sender<HookKeyEvent>,
) -> bool {
    win_impl::spawn_hook(state, on_event)
}
