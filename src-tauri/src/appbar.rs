//! Registers the bar as a Windows AppBar (SHAppBarMessage) when docked.
//! The system then shrinks the work area so maximized windows never cover the
//! bar, and the bar follows taskbar geometry changes via ABN_POSCHANGED.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering as AtomicOrdering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use tauri::Manager;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    SHAppBarMessage, ABE_BOTTOM, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABN_POSCHANGED,
    APPBARDATA,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, PeekMessageW, PostMessageW, RegisterClassW,
    RegisterWindowMessageW, TranslateMessage, MSG, PM_REMOVE, WNDCLASSW, WS_POPUP,
};

use crate::{log, AppState, WINDOW_LABEL};

const CALLBACK_MSG: u32 = 0x8001; // WM_APP + 1: AppBar notifications land here
const REAPPLY_MSG: u32 = 0x8002; // WM_APP + 2: self-posted re-submit

enum Msg {
    Update([i32; 4]),
    Remove,
}

static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static TX: OnceLock<Sender<Msg>> = OnceLock::new();
static LAST: Mutex<Option<[i32; 4]>> = Mutex::new(None);
/// Set by update(), cleared synchronously by remove(): a queued update must not
/// place the window after the app switched to another mode.
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Propose an appbar rectangle (physical px, primary monitor).
pub fn update(rect: [i32; 4]) {
    ACTIVE.store(true, AtomicOrdering::Relaxed);
    if let Some(tx) = TX.get() {
        let _ = tx.send(Msg::Update(rect));
    }
}

pub fn remove() {
    ACTIVE.store(false, AtomicOrdering::Relaxed);
    // release synchronously: the next mode's placement must not be vetoed
    crate::winutil::clear_bottom_guard();
    if let Some(tx) = TX.get() {
        let _ = tx.send(Msg::Remove);
    }
}

pub fn spawn(app: tauri::AppHandle) {
    let _ = APP.set(app);
    let (tx, rx) = channel();
    if TX.set(tx).is_err() {
        return;
    }
    std::thread::spawn(move || run(rx));
}

unsafe fn abm(hwnd: HWND, msg: u32, rc: RECT) -> RECT {
    let mut abd: APPBARDATA = std::mem::zeroed();
    abd.cbSize = std::mem::size_of::<APPBARDATA>() as u32;
    abd.hWnd = hwnd;
    abd.uCallbackMessage = CALLBACK_MSG;
    abd.rc = rc;
    SHAppBarMessage(msg, &mut abd);
    abd.rc
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let tcm = TASKBAR_CREATED.load(AtomicOrdering::Relaxed);
    if tcm != 0 && msg == tcm {
        // explorer restarted: force the taskbar state machine to re-mount
        if let Some(app) = APP.get() {
            app.state::<AppState>()
                .taskbar_reload
                .store(true, AtomicOrdering::Relaxed);
        }
        return 0;
    }
    if msg == CALLBACK_MSG && wparam as u32 == ABN_POSCHANGED {
        // taskbar/appbar geometry changed: re-submit the last rectangle
        let _ = PostMessageW(hwnd, REAPPLY_MSG, 0, 0);
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn run(rx: Receiver<Msg>) {
    unsafe {
        let tcm = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        TASKBAR_CREATED.store(tcm, AtomicOrdering::Relaxed);

        let class_name: Vec<u16> = "MonitorBarAppBar\0".encode_utf16().collect();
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
            log("appbar: hidden window create failed");
            return;
        }
        abm(
            hwnd,
            ABM_NEW,
            RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
        );
        log("appbar helper registered (ABM_NEW + TaskbarCreated listener)");

        let app = APP.get().cloned();
        let Some(app) = app else { return };

        let mut registered = true; // ABM_NEW was issued above
                                   // React to placement requests within ~50 ms instead of polling every
                                   // 400 ms: mode switches and taskbar geometry changes now land promptly.
        loop {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(m) => handle_msg(&app, hwnd, m, &mut registered),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            while let Ok(m) = rx.try_recv() {
                handle_msg(&app, hwnd, m, &mut registered);
            }
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == REAPPLY_MSG {
                    if !ACTIVE.load(AtomicOrdering::Relaxed) {
                        continue;
                    }
                    let rect = *LAST.lock().unwrap();
                    if let Some(r) = rect {
                        let rc = apply_pos(hwnd, r);
                        arm_guard(rc);
                        place_bar(&app, rc);
                    }
                } else {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn handle_msg(app: &tauri::AppHandle, hwnd: HWND, m: Msg, registered: &mut bool) {
    match m {
        Msg::Update(rect) => {
            if !ACTIVE.load(AtomicOrdering::Relaxed) {
                return;
            }
            // QUERYPOS/SETPOS only work while the window is registered
            if !*registered {
                abm(
                    hwnd,
                    ABM_NEW,
                    RECT {
                        left: 0,
                        top: 0,
                        right: 0,
                        bottom: 0,
                    },
                );
                *registered = true;
                log("appbar re-registered (ABM_NEW)");
            }
            *LAST.lock().unwrap() = Some(rect);
            let rc = apply_pos(hwnd, rect);
            arm_guard(rc);
            place_bar(app, rc);
        }
        Msg::Remove => {
            *LAST.lock().unwrap() = None;
            if *registered {
                abm(
                    hwnd,
                    ABM_REMOVE,
                    RECT {
                        left: 0,
                        top: 0,
                        right: 0,
                        bottom: 0,
                    },
                );
                *registered = false;
                log("appbar removed");
            }
        }
    }
}

unsafe fn apply_pos(hwnd: HWND, rect: [i32; 4]) -> RECT {
    let mut abd: APPBARDATA = std::mem::zeroed();
    abd.cbSize = std::mem::size_of::<APPBARDATA>() as u32;
    abd.hWnd = hwnd;
    abd.uCallbackMessage = CALLBACK_MSG;
    abd.uEdge = ABE_BOTTOM;
    abd.rc = RECT {
        left: rect[0],
        top: rect[1],
        right: rect[2],
        bottom: rect[3],
    };
    let height = rect[3] - rect[1];
    // QUERYPOS: the system shifts the rect away from other appbars/taskbar
    // (for the bottom edge it moves `bottom`), keeping neither size nor our
    // intended placement — so we re-pin the height afterwards, per the
    // standard AppBar sample.
    SHAppBarMessage(ABM_QUERYPOS, &mut abd);
    abd.rc.top = (abd.rc.bottom - height).max(0);
    SHAppBarMessage(ABM_SETPOS, &mut abd);
    crate::log(&format!(
        "appbar: proposed ({},{})-({},{}) -> reserved ({},{})-({},{})",
        rect[0], rect[1], rect[2], rect[3], abd.rc.left, abd.rc.top, abd.rc.right, abd.rc.bottom
    ));
    abd.rc
}

fn place_bar(app: &tauri::AppHandle, rc: RECT) {
    let st = app.state::<AppState>();
    // a delayed placement must never fire after switching to taskbar/side mode
    let mode = {
        let guard = st.settings.lock().unwrap_or_else(|e| e.into_inner());
        guard.mode()
    };
    if !ACTIVE.load(AtomicOrdering::Relaxed) || mode != "bottom" {
        return;
    }
    let Some(win) = app.get_webview_window(WINDOW_LABEL) else {
        return;
    };
    if st.panel_open.load(std::sync::atomic::Ordering::Relaxed) {
        // panel is expanded: the window is taller than the appbar rect. Keep the
        // horizontal anchor chosen by the layout (align left/center/right) and
        // only align the bottom edge to the reserved strip.
        if let (Ok(p), Ok(sz)) = (win.outer_position(), win.outer_size()) {
            let want_top = rc.bottom - sz.height as i32;
            if p.y != want_top {
                crate::log(&format!(
                    "place_bar(panel): rc.bottom={} size={}x{} pos=({},{}) -> y={want_top}",
                    rc.bottom, sz.width, sz.height, p.x, p.y
                ));
                crate::winutil::set_rect(&win, p.x, want_top, sz.width as i32, sz.height as i32);
            }
        }
        return;
    }
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    // apply_bounds already placed the window atomically at this rect; only
    // reposition when the shell's reserved rect differs (QUERYPOS shift).
    if let Some(r) = crate::winutil::outer_rect(&win) {
        if (r.left - rc.left).abs() <= 1
            && (r.top - rc.top).abs() <= 1
            && (r.right - r.left - w).abs() <= 1
            && (r.bottom - r.top - h).abs() <= 1
        {
            return;
        }
        crate::log(&format!(
            "place_bar: ({},{}) {}x{} (was ({},{}) {}x{})",
            rc.left,
            rc.top,
            w,
            h,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top
        ));
    }
    crate::winutil::set_rect(&win, rc.left, rc.top, w, h);
    crate::log(&format!(
        "appbar placed: ({},{})-({},{})",
        rc.left, rc.top, rc.right, rc.bottom
    ));
}

/// Arm the bottom-edge guard for the docked strip. Windows sometimes shifts the
/// window one strip height up right after the work area shrinks; the window
/// subclass then vetoes that move, so it is never painted (see
/// `winutil::bottom_guard_proc`).
fn arm_guard(rc: RECT) {
    crate::winutil::set_bottom_guard(rc.bottom);
}
