//! Global hotkeys on a dedicated hidden message window:
//!   Ctrl+Alt+B  expand / collapse the detail panel
//!   Ctrl+Alt+P  open the process manager
//! No extra dependency: the shell routes RegisterHotKey presses to WM_HOTKEY.

use std::sync::atomic::Ordering;
use std::sync::OnceLock;

use tauri::{Emitter, Manager};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW,
    TranslateMessage, MSG, WM_HOTKEY, WNDCLASSW, WS_POPUP,
};

use crate::{log, AppState, WINDOW_LABEL};

const HK_PANEL: i32 = 1;
const HK_PROCS: i32 = 2;
static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_HOTKEY {
        if let Some(app) = APP.get() {
            match wparam as i32 {
                HK_PANEL => {
                    let was_hidden = {
                        let st = app.state::<AppState>();
                        st.user_hidden.swap(false, Ordering::Relaxed)
                    };
                    if let Some(win) = app.get_webview_window(WINDOW_LABEL) {
                        let _ = win.show();
                        crate::apply_saved_alpha(app);
                    }
                    let _ = app.emit_to(WINDOW_LABEL, "hotkey-panel", was_hidden);
                }
                HK_PROCS => {
                    let _ = app.emit_to(WINDOW_LABEL, "hotkey-procs", ());
                }
                _ => {}
            }
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn spawn(app: tauri::AppHandle) {
    let _ = APP.set(app);
    std::thread::spawn(move || unsafe {
        let class_name = wide("MonitorBarHotkey");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(wndproc);
        wc.lpszClassName = class_name.as_ptr();
        wc.hInstance = GetModuleHandleW(std::ptr::null());
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            wc.hInstance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            log("hotkey: hidden window create failed");
            return;
        }
        let mods = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
        let ok_m = RegisterHotKey(hwnd, HK_PANEL, mods, 0x42); // B
        let ok_p = RegisterHotKey(hwnd, HK_PROCS, mods, 0x50); // P
        log(&format!("hotkeys: Ctrl+Alt+B={ok_m} Ctrl+Alt+P={ok_p}"));
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        UnregisterHotKey(hwnd, HK_PANEL);
        UnregisterHotKey(hwnd, HK_PROCS);
    });
}
