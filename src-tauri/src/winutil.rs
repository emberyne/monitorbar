use tauri::{Manager, WebviewWindow};

use crate::{log, monitor::BattM, Settings};

pub type RawHwnd = *mut core::ffi::c_void;

/// Bottom edge (physical px) the docked strip must keep while it is registered
/// as an AppBar. Windows sometimes shifts the window one strip height up right
/// after the work area shrinks; the window subclass vetoes any move that would
/// break this edge, so the drift is never painted at all.
static BOTTOM_EDGE: std::sync::Mutex<Option<i32>> = std::sync::Mutex::new(None);
static BOTTOM_GUARD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_bottom_guard(bottom: i32) {
    *BOTTOM_EDGE.lock().unwrap_or_else(|e| e.into_inner()) = Some(bottom);
    BOTTOM_GUARD.store(true, std::sync::atomic::Ordering::Relaxed);
}

pub fn clear_bottom_guard() {
    BOTTOM_GUARD.store(false, std::sync::atomic::Ordering::Relaxed);
}

unsafe extern "system" fn bottom_guard_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
    _id: usize,
    _data: usize,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::UI::Shell::DefSubclassProc;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SWP_NOMOVE, WINDOWPOS, WM_WINDOWPOSCHANGING,
    };
    if msg == WM_WINDOWPOSCHANGING && BOTTOM_GUARD.load(std::sync::atomic::Ordering::Relaxed) {
        let wp = &mut *(lparam as *mut WINDOWPOS);
        if wp.flags & SWP_NOMOVE == 0 {
            let edge = *BOTTOM_EDGE.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(edge) = edge {
                // allow the panel to grow/shrink upward, but never let the
                // bottom edge leave the taskbar top
                if (wp.y + wp.cy - edge).abs() > 1 {
                    wp.flags |= SWP_NOMOVE;
                }
            }
        }
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

/// Actual window rectangle in physical pixels (Tauri's outer_size can be a
/// few px off on high-DPI screens, which matters for edge alignment).
pub fn outer_rect(win: &WebviewWindow) -> Option<windows_sys::Win32::Foundation::RECT> {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let h = win.hwnd().ok()?;
    let mut r = windows_sys::Win32::Foundation::RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if unsafe { GetWindowRect(h.0, &mut r) } == 0 {
        return None;
    }
    Some(r)
}

/// Move and resize in one atomic `SetWindowPos`. Tauri's `set_size` and
/// `set_position` each round-trip through the event loop, so doing them
/// separately shows an intermediate frame (new size at the old position) and
/// lets the AppBar thread race with the layout. One call keeps geometry
/// consistent and avoids the visible "resize, then jump" on mode switches.
pub fn set_rect(win: &WebviewWindow, x: i32, y: i32, w: i32, h: i32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};
    let Ok(hwnd) = win.hwnd() else { return };
    unsafe {
        SetWindowPos(
            hwnd.0,
            std::ptr::null_mut(),
            x,
            y,
            w.max(1),
            h.max(1),
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }
}

/// Record that the next window move is programmatic (not a user drag).
pub fn mark_program_move(win: &WebviewWindow) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    win.app_handle()
        .state::<crate::AppState>()
        .program_pos
        .store(now, std::sync::atomic::Ordering::Relaxed);
}

/// Primary monitor work area (physical px), i.e. screen minus taskbar.
pub fn work_area() -> windows_sys::Win32::Foundation::RECT {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWORKAREA};
    let mut rect = windows_sys::Win32::Foundation::RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut rect as *mut _ as *mut core::ffi::c_void,
            0,
        );
    }
    rect
}

/// True when the foreground window covers its whole monitor without a caption
/// (fullscreen game / video). Shell windows are excluded to avoid false positives.
pub fn is_fullscreen_foreground(my_hwnd: Option<RawHwnd>) -> bool {
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GWL_STYLE,
        WS_CAPTION, WS_CHILD,
    };
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return false;
        }
        if let Some(me) = my_hwnd {
            if hwnd == me {
                return false;
            }
        }
        let mut cls = [0u16; 64];
        let n = GetClassNameW(hwnd, cls.as_mut_ptr(), 64).max(0) as usize;
        let cls = String::from_utf16_lossy(&cls[..n.min(64)]);
        if matches!(
            cls.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "SysListView32"
        ) {
            return false;
        }
        let mut r = windows_sys::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(hwnd, &mut r) == 0 {
            return false;
        }
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
            return false;
        }
        let m = mi.rcMonitor;
        let tol = 2i32;
        let covers = r.left <= m.left + tol
            && r.top <= m.top + tol
            && r.right >= m.right - tol
            && r.bottom >= m.bottom - tol;
        if !covers {
            return false;
        }
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        style & WS_CAPTION == 0 && style & WS_CHILD == 0
    }
}

pub fn battery() -> Option<BattM> {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut st: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    unsafe {
        if GetSystemPowerStatus(&mut st) == 0 {
            return None;
        }
    }
    // BatteryFlag 128 = no system battery; 255 = unknown. BatteryLifePercent 255 = unknown.
    if st.BatteryFlag & 128 != 0 || st.BatteryLifePercent > 100 {
        return None;
    }
    Some(BattM {
        percent: st.BatteryLifePercent as f32,
        charging: st.ACLineStatus == 1,
    })
}

/// True when the current foreground window is the taskbar itself or one of its
/// flyouts (tray overflow, start menu, search...). Clicking those must NOT be
/// treated as "the user left the app" — popup panels should stay open, exactly
/// like other tray utilities behave.
pub fn foreground_is_taskbar_like() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetAncestor, GetClassNameW, GetForegroundWindow, GA_ROOT,
    };
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return false;
        }
        let root = GetAncestor(hwnd, GA_ROOT);
        let h = if root.is_null() { hwnd } else { root };
        let mut buf = [0u16; 128];
        let n = GetClassNameW(h, buf.as_mut_ptr(), 128).max(0) as usize;
        let cls = String::from_utf16_lossy(&buf[..n.min(128)]);
        cls.contains("Shell_TrayWnd")
            || cls.contains("Shell_SecondaryTrayWnd")
            || cls.contains("Xaml")
            || cls.contains("CoreWindow")
            || cls.contains("Flyout")
            || cls.contains("Overflow")
            || cls.contains("Start")
            || cls.contains("SearchHost")
            || cls.contains("TaskListThumbnailWnd")
    }
}

/// Monitors ordered deterministically: index 0 = the monitor containing the
/// virtual-screen origin (0,0) — i.e. the real primary — rest left-to-right.
/// Pure geometry: no dependence on API enumeration order or primary queries.
pub fn monitor_by_index(win: &WebviewWindow, idx: u32) -> Option<(i32, i32, i32, i32, f64)> {
    let mut ms = win.available_monitors().ok()?;
    if ms.is_empty() {
        return None;
    }
    let primary_pos = ms.iter().position(|m| {
        let p = m.position();
        let s = m.size();
        p.x <= 0 && p.y <= 0 && p.x + s.width as i32 > 0 && p.y + s.height as i32 > 0
    });
    let primary = primary_pos.map(|i| ms.remove(i));
    ms.sort_by_key(|m| (m.position().x, m.position().y));
    let target = if idx == 0 {
        primary.or_else(|| ms.first().cloned())?
    } else {
        ms.get((idx - 1) as usize)
            .cloned()
            .or_else(|| primary.clone())?
    };
    let p = target.position();
    let sz = target.size();
    Some((
        p.x,
        p.y,
        p.x + sz.width as i32,
        p.y + sz.height as i32,
        target.scale_factor(),
    ))
}

/// DWM window configuration: no system corner rounding, no system backdrop
/// material (its top-down gradient shows through the transparent window as a
/// faint translucent block), and no 1px system border (visible as a rectangular
/// outline behind our rounded corners).
pub fn configure_window(win: &WebviewWindow) {
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_SYSTEMBACKDROP_TYPE,
        DWMWA_WINDOW_CORNER_PREFERENCE,
    };
    if let Ok(h) = win.hwnd() {
        unsafe {
            // chain a tiny guard proc: it vetoes the shell's late drift of the
            // docked strip (see bottom_guard_proc)
            windows_sys::Win32::UI::Shell::SetWindowSubclass(h.0, Some(bottom_guard_proc), 1, 0);
            let round: u32 = 1; // DWMWCP_DONOTROUND
            DwmSetWindowAttribute(
                h.0,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                &round as *const u32 as *const core::ffi::c_void,
                4,
            );
            let backdrop: u32 = 1; // DWMSBT_NONE
            DwmSetWindowAttribute(
                h.0,
                DWMWA_SYSTEMBACKDROP_TYPE as u32,
                &backdrop as *const u32 as *const core::ffi::c_void,
                4,
            );
            let border: u32 = 0xFFFF_FFFE; // DWMWA_COLOR_NONE
            DwmSetWindowAttribute(
                h.0,
                DWMWA_BORDER_COLOR as u32,
                &border as *const u32 as *const core::ffi::c_void,
                4,
            );
        }
    }
}

/// Whole-window translucency. WebView2's surfaces must stay opaque (its
/// premultiplied alpha turns CSS translucency grey), so the alpha is applied
/// at the window level: DWM composites the finished window over the desktop.
pub fn set_window_alpha(win: &WebviewWindow, alpha: f64) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetLayeredWindowAttributes, SetWindowLongPtrW, GWL_EXSTYLE, LWA_ALPHA,
        WS_EX_LAYERED,
    };
    let Ok(h) = win.hwnd() else { return };
    let a = (alpha.clamp(0.6, 1.0) * 255.0).round() as u8;
    unsafe {
        let ex = GetWindowLongPtrW(h.0, GWL_EXSTYLE);
        if a == 255 {
            // fully opaque: keep the style, just restore full alpha
            if (ex as u32) & WS_EX_LAYERED != 0 {
                SetLayeredWindowAttributes(h.0, 0, 255, LWA_ALPHA);
            }
            return;
        }
        if (ex as u32) & WS_EX_LAYERED == 0 {
            SetWindowLongPtrW(h.0, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
        }
        SetLayeredWindowAttributes(h.0, 0, a, LWA_ALPHA);
    }
}

/// Acrylic (fallback Mica) backdrop for the transparent window.
pub fn apply_glass(win: &WebviewWindow, on: bool) {
    if on {
        match window_vibrancy::apply_acrylic(win, Some((14, 16, 24, 90))) {
            Ok(()) => log("acrylic enabled"),
            Err(e) => {
                log(&format!("acrylic failed ({e}), trying mica"));
                let _ = window_vibrancy::apply_mica(win, None);
            }
        }
    } else {
        let _ = window_vibrancy::clear_acrylic(win);
        let _ = window_vibrancy::clear_mica(win);
    }
}

/// Resize the window to `lw x lh` logical px and anchor it: bottom of the work
/// area in align mode, in place (growing upward) when a panel is open.
/// Returns the actually applied logical size (after clamping).
/// Top edge of a bottom-docked strip: just above a bottom taskbar, otherwise
/// the work-area bottom. This deliberately ignores AppBar reservations (the
/// work area is already shrunk when the AppBar is registered), so the strip
/// does not end up one strip-height too high after a resize.
fn dock_base(wa: windows_sys::Win32::Foundation::RECT, primary_bottom: i32) -> i32 {
    if let Some(tr) = crate::taskbar::tray_rect() {
        let horizontal = (tr.right - tr.left) > (tr.bottom - tr.top);
        if horizontal && tr.bottom >= primary_bottom - 4 {
            return tr.top;
        }
    }
    wa.bottom
}

pub fn apply_bounds(
    win: &WebviewWindow,
    lw: f64,
    lh: f64,
    panel_open: bool,
    s: &Settings,
) -> (f64, f64) {
    let scale = win.scale_factor().unwrap_or(1.0).max(0.5);
    let pw = ((lw * scale).round() as i32).max(40);
    let ph = ((lh * scale).round() as i32).max(20);

    // a side-drawer clip must never survive into taskbar/bottom/free layouts
    if s.mode() != "side" {
        crate::side::clear_region(win);
    }
    // leaving the docked strip: its bottom-edge guard must not veto the new
    // mode's placement (the side drawer is moved before appbar::remove())
    if s.mode() != "bottom" {
        clear_bottom_guard();
    }

    // taskbar & side own their placement; only the size is set here
    match s.mode().as_str() {
        "taskbar" => {
            // never let the window (open panel) grow past the screen top
            let mut lh2 = lh;
            if let Some(tr) = crate::taskbar::taskbar_rect_for(s.taskbar_monitor) {
                let max_ph = tr.top - 8;
                let want_ph = (lh * scale).round() as i32;
                if max_ph > 120 && want_ph > max_ph {
                    lh2 = (max_ph as f64 / scale) - 0.5;
                }
            }
            crate::appbar::remove();
            let ph2 = ((lh2 * scale).round() as i32).max(20);
            crate::taskbar::layout_sized(win, s, pw, ph2);
            return (lw, lh2);
        }
        "side" => {
            // size for the *target* monitor's DPI, so mixed-DPI setups stay correct
            let target = monitor_by_index(win, s.side_monitor);
            let target_scale = target.map(|m| m.4).unwrap_or(scale).max(0.5);
            // never let the drawer (open panel) grow past the monitor's height;
            // the panel body scrolls instead
            let mut lh2 = lh;
            if let Some((_, top, _, bottom, _)) = target {
                let max_lh = (((bottom - top) as f64 / target_scale) - 24.0).max(120.0);
                if lh2 > max_lh {
                    lh2 = max_lh;
                }
            }
            let psw = ((lw * target_scale).round() as i32).max(40);
            let psh = ((lh2 * target_scale).round() as i32).max(20);
            // size and edge position in one call; the side loop keeps it there,
            // but without this the window lingers at the old mode's position
            // for a frame or two after a mode switch
            if let Some((left, top, right, bottom, _)) = target {
                let y = top + ((bottom - top) - psh) / 2;
                let x = if s.side_dir == "left" {
                    left
                } else {
                    right - psw
                };
                set_rect(win, x, y, psw, psh);
            } else {
                let p = win
                    .outer_position()
                    .unwrap_or(tauri::PhysicalPosition::new(0, 0));
                set_rect(win, p.x, p.y, psw, psh);
            }
            crate::appbar::remove();
            return (lw, lh2);
        }
        _ => {}
    }

    let wa = work_area();
    // docked mode sits flush on the taskbar's top edge (no gap, looks built-in)
    let margin = if s.docked {
        0
    } else {
        (8.0 * scale).round() as i32
    };

    let (mut min_x, mut min_y, mut max_x, mut max_y) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    if let Ok(mons) = win.available_monitors() {
        for m in mons {
            let p = m.position();
            let sz = m.size();
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x + sz.width as i32);
            max_y = max_y.max(p.y + sz.height as i32);
        }
    }
    if min_x >= max_x || min_y >= max_y {
        min_x = wa.left;
        max_x = wa.right;
        min_y = wa.top;
        max_y = wa.bottom;
    }

    let cur = win
        .outer_position()
        .unwrap_or(tauri::PhysicalPosition::new(0, 0));
    let cur_h = win.outer_size().map(|sz| sz.height as i32).unwrap_or(ph);

    // primary monitor bottom (origin (0,0) always belongs to the primary screen)
    let primary_bottom = win
        .available_monitors()
        .ok()
        .and_then(|ms| {
            ms.iter()
                .find(|m| m.position().x == 0 && m.position().y == 0)
                .map(|m| m.position().y + m.size().height as i32)
        })
        .unwrap_or(wa.bottom);

    let base = if s.docked {
        dock_base(wa, primary_bottom)
    } else {
        wa.bottom
    };
    let mut lh2 = lh;
    if s.docked {
        // panel + bar must fit between the strip's bottom and the top of the
        // screens; otherwise the panel body scrolls
        let max_lh = (((base - min_y - 8).max(80) as f64) / scale) - 0.5;
        if lh2 > max_lh {
            lh2 = max_lh;
        }
    }
    let ph2 = ((lh2 * scale).round() as i32).max(20);

    let (mut x, mut y);
    if panel_open {
        if s.docked {
            // keep the strip's bottom edge; re-anchor the wider panel
            x = match s.align.as_str() {
                "left" => wa.left + margin,
                "right" => wa.right - margin - pw,
                _ => wa.left + (wa.right - wa.left - pw) / 2,
            };
            y = base - ph2;
        } else {
            // grow upward, keep bottom edge fixed
            x = cur.x;
            y = cur.y + cur_h - ph2;
        }
    } else if s.docked {
        // AppBar mode: propose the strip just above the taskbar; the system
        // reserves that band and the appbar thread places the window there.
        x = match s.align.as_str() {
            "left" => wa.left + margin,
            "right" => wa.right - margin - pw,
            _ => wa.left + (wa.right - wa.left - pw) / 2,
        };
        y = base - ph2;
        crate::appbar::update([x, y, x + pw, y + ph2]);
    } else if let Some([sx, sy]) = s.pos {
        // free mode: user dragged the bar somewhere
        x = sx;
        y = sy;
        crate::appbar::remove();
    } else {
        y = wa.bottom - margin - ph2;
        x = match s.align.as_str() {
            "left" => wa.left + margin,
            "right" => wa.right - margin - pw,
            _ => wa.left + (wa.right - wa.left - pw) / 2,
        };
        crate::appbar::remove();
    }

    x = x.clamp(min_x + 4, (max_x - 4 - pw).max(min_x + 4));
    y = y.clamp(min_y + 4, (max_y - 4 - ph2).max(min_y + 4));

    // keep the guard in sync with this placement (e.g. the taskbar moved):
    // otherwise the previous edge could veto our own set_rect
    if s.mode() == "bottom" && s.docked {
        set_bottom_guard(y + ph2);
    }
    set_rect(win, x, y, pw, ph2);
    crate::log(&format!(
        "apply_bounds: lw={lw} lh={lh2} scale={scale} wa=({},{})-({},{}) docked={} panel={panel_open} align={} pos={:?} base={base} -> x={x} y={y}",
        wa.left, wa.top, wa.right, wa.bottom, s.docked, s.align, s.pos
    ));
    (lw, lh2)
}
