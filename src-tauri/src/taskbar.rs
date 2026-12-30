//! Bar placement: flush on the taskbar's top edge (bottom of the work area).
//!
//! Why not *inside* the taskbar strip: on Win11 the taskbar runs in a
//! privileged window band. Once explorer raises it — which happens as soon as
//! the tray overflow (`^`) is used — no normal application window can be
//! painted above it again, so a pill drawn inside the strip gets permanently
//! covered. Mature tools anchor just above the taskbar instead; done that way
//! there is no z-order competition at all: no flicker, no disappearance.
//!
//! Secondary taskbars (Windows "show my taskbar on all displays") are separate
//! top-level `Shell_SecondaryTrayWnd` windows; the pill can be anchored to the
//! one selected in settings.

use std::sync::Mutex;
use std::time::Instant;

use tauri::Manager;
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GetClassNameW, GetWindowLongPtrW, GetWindowRect, IsWindowVisible,
    SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, WS_EX_TOPMOST,
};

use crate::{AppState, Settings};

static LAST_RAISE: Mutex<Option<Instant>> = Mutex::new(None);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn primary_taskbar() -> HWND {
    unsafe {
        let cls = wide("Shell_TrayWnd");
        FindWindowW(cls.as_ptr(), std::ptr::null())
    }
}

/// The taskbar window for a monitor index (0 = primary, then secondaries sorted
/// by x/y — the same order as `winutil::monitor_by_index`).
fn taskbar_hwnd_for(idx: u32) -> HWND {
    if idx == 0 {
        return primary_taskbar();
    }
    unsafe {
        let mut hwnds: Vec<HWND> = Vec::new();
        unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> i32 {
            let list = &mut *(lparam as *mut Vec<HWND>);
            let mut cls = [0u16; 64];
            let n = GetClassNameW(hwnd, cls.as_mut_ptr(), 64);
            if n > 0 && String::from_utf16_lossy(&cls[..n as usize]) == "Shell_SecondaryTrayWnd" {
                list.push(hwnd);
            }
            1
        }
        EnumWindows(Some(cb), &mut hwnds as *mut _ as LPARAM);
        hwnds.sort_by_key(|h| {
            let mut r = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            GetWindowRect(*h, &mut r);
            (r.left, r.top)
        });
        hwnds
            .get((idx - 1) as usize)
            .copied()
            .unwrap_or(std::ptr::null_mut())
    }
}

/// If the requested secondary taskbar is gone (monitor unplugged, taskbars
/// disabled on other displays, explorer restarting), fall back to the primary
/// one instead of leaving the pill unanchored or hiding it.
fn effective_idx(idx: u32) -> u32 {
    if idx == 0 || !taskbar_hwnd_for(idx).is_null() {
        idx
    } else {
        0
    }
}

/// Taskbar geometry for the selected monitor (screen coordinates, physical px).
pub fn taskbar_rect_for(idx: u32) -> Option<RECT> {
    let h = taskbar_hwnd_for(effective_idx(idx));
    if h.is_null() {
        return None;
    }
    unsafe {
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(h, &mut rc) == 0 || rc.right <= rc.left || rc.bottom <= rc.top {
            return None;
        }
        Some(rc)
    }
}

pub fn tray_rect() -> Option<RECT> {
    taskbar_rect_for(0)
}

pub fn taskbar_visible_for(idx: u32) -> bool {
    let h = taskbar_hwnd_for(effective_idx(idx));
    !h.is_null() && unsafe { IsWindowVisible(h) != 0 }
}

/// Screen y of the anchor line the pill's BOTTOM sits on: the taskbar's top
/// edge (= bottom of the work area, robust to taskbar position changes).
fn anchor_base_for(idx: u32) -> Option<i32> {
    let idx = effective_idx(idx);
    let tr = taskbar_rect_for(idx)?;
    // Always anchor on the taskbar's own top edge. Using work_area().bottom
    // here looked equivalent, but when the bottom AppBar strip is registered
    // the work area shrinks above it — switching from bottom back to taskbar
    // then anchored the pill one strip-height too high until the next tick.
    Some(tr.top)
}

/// Is the bar currently anchored correctly (flush on the taskbar edge, topmost)?
pub fn in_taskbar_area(win: &tauri::WebviewWindow, s: &Settings) -> bool {
    let Some(base) = anchor_base_for(s.taskbar_monitor) else {
        return false;
    };
    let Ok(h) = win.hwnd() else { return false };
    unsafe {
        let mut wr = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(h.0, &mut wr) == 0 {
            return false;
        }
        let ex = GetWindowLongPtrW(h.0, GWL_EXSTYLE);
        let topmost = ex & WS_EX_TOPMOST as isize != 0;
        let at_base = (wr.bottom - base).abs() <= 4;
        topmost && at_base
    }
}

pub fn mount(win: &tauri::WebviewWindow, s: &Settings) -> bool {
    let Ok(h) = win.hwnd() else { return false };
    unsafe {
        let ex = GetWindowLongPtrW(h.0, GWL_EXSTYLE);
        if ex & WS_EX_TOPMOST as isize == 0 {
            SetWindowLongPtrW(h.0, GWL_EXSTYLE, ex | WS_EX_TOPMOST as isize);
        }
    }
    layout(win, s);
    true
}

/// Position: pill bottom flush on the selected taskbar's top edge, horizontally
/// next to the tray (or align left/center). An open panel grows upward.
pub fn layout(win: &tauri::WebviewWindow, s: &Settings) {
    let Ok(h) = win.hwnd() else { return };
    unsafe {
        let mut wr = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(h.0, &mut wr) == 0 {
            return;
        }
        let bw = wr.right - wr.left;
        let bh = wr.bottom - wr.top;
        if bw <= 0 || bh <= 0 {
            return;
        }
        place(win, h.0, s, bw, bh, false);
    }
}

/// Set the window size and position in one operation. `apply_bounds` uses
/// this after a mode change: Tauri's `set_size` is asynchronous, so a plain
/// `layout()` right after it would still read the old mode's width and place
/// the pill at the old right-aligned x until the next self-heal tick.
pub fn layout_sized(win: &tauri::WebviewWindow, s: &Settings, bw: i32, bh: i32) {
    let Ok(h) = win.hwnd() else { return };
    place(win, h.0, s, bw.max(1), bh.max(1), true);
}

fn place(win: &tauri::WebviewWindow, h: HWND, s: &Settings, bw: i32, bh: i32, resize: bool) {
    let idx = s.taskbar_monitor;
    let (Some(tr), Some(base)) = (taskbar_rect_for(idx), anchor_base_for(idx)) else {
        return;
    };
    unsafe {
        let mut wr = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(h, &mut wr) == 0 {
            return;
        }

        let tray_w = tr.right - tr.left;

        let x = match s.bar_x {
            // manually dragged: s.bar_x is the pill's left edge. While the panel
            // is open the window is wider than the pill, so shift the window so
            // the pill keeps its screen position (the wrap alignment decides
            // which edge of the window the pill hugs).
            Some(bx) => {
                // Anchor in *client* coordinates: the pill is laid out inside
                // the webview's content area, while GetWindowRect includes the
                // window frame. Mixing them shifted the pill a few px on every
                // panel toggle (and drifted).
                let st = win.app_handle().state::<AppState>();
                let bar_w = st.last_bar_w.load(std::sync::atomic::Ordering::Relaxed) as i32;
                let win_w = st.last_win_w.load(std::sync::atomic::Ordering::Relaxed) as i32;
                let bw_c = if win_w > 0 { win_w } else { bw };
                let anchor = bar_w.clamp(1, bw_c);
                let x = match s.align.as_str() {
                    "left" => bx,
                    "right" => bx + anchor - bw_c,
                    _ => bx - (bw_c - anchor) / 2,
                };
                x.clamp(tr.left, (tr.right - bw_c).max(tr.left))
            }
            None => match s.align.as_str() {
                "left" => tr.left + 8,
                // flush with the screen's right edge (least intrusive spot)
                "right" => tr.right - bw,
                _ => tr.left + (tray_w - bw) / 2,
            },
        };
        let y = base - bh;

        let moved = wr.left != x || wr.top != y;
        let stale = {
            let mut lr = LAST_RAISE.lock().unwrap();
            match *lr {
                Some(t) if t.elapsed() < std::time::Duration::from_secs(5) => false,
                _ => {
                    *lr = Some(Instant::now());
                    true
                }
            }
        };
        if resize || moved {
            crate::winutil::mark_program_move(win);
        }
        if resize {
            SetWindowPos(h, HWND_TOPMOST, x, y, bw, bh, SWP_NOACTIVATE);
        } else if moved || stale {
            let (px, py) = if moved { (x, y) } else { (0, 0) };
            let flags = if moved {
                SWP_NOSIZE | SWP_NOACTIVATE
            } else {
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE
            };
            SetWindowPos(h, HWND_TOPMOST, px, py, 0, 0, flags);
        }
    }
}
