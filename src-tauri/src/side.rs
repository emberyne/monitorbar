//! Side drawer mode: the bar hugs a screen edge and collapses by clipping the
//! window to a thin outer-edge strip. The window keeps its full size (so the
//! WebView never re-layouts during the animation and multi-monitor setups never
//! see the window slide onto the neighbouring screen); only a window region is
//! animated. A 16ms loop drives hit-testing and the region ease-out.

use std::time::{Duration, Instant};

use tauri::{Emitter, Manager};

use crate::AppState;

/// Clip the window to a rectangle (window coordinates). The system owns the
/// region after SetWindowRgn, so the previous one is freed automatically.
fn set_region(win: &tauri::WebviewWindow, x: i32, y: i32, w: i32, h: i32) {
    use windows_sys::Win32::Graphics::Gdi::CreateRectRgn;
    use windows_sys::Win32::Graphics::Gdi::SetWindowRgn;
    let Ok(hwnd) = win.hwnd() else { return };
    unsafe {
        let rgn = CreateRectRgn(x, y, x + w.max(1), y + h.max(1));
        if !rgn.is_null() {
            SetWindowRgn(hwnd.0, rgn, 1);
        }
    }
}

/// Restore the full window shape when leaving the side mode.
pub fn clear_region(win: &tauri::WebviewWindow) {
    use windows_sys::Win32::Graphics::Gdi::SetWindowRgn;
    let Ok(hwnd) = win.hwnd() else { return };
    unsafe {
        SetWindowRgn(hwnd.0, std::ptr::null_mut(), 1);
    }
}

pub fn spawn(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let mut last_scale: f64 = 0.0;
        let mut extended = false;
        let mut last_hover: Option<Instant> = None;
        let mut mon = (0i32, 0i32, 2560i32, 1600i32); // left, top, right, bottom
        let mut mon_scale = 1.0;
        let mut mon_pending: Option<(i32, i32, i32, i32, f64)> = None;
        let mut mon_at = Instant::now() - Duration::from_secs(60);
        // entering the mode, changing the edge or the monitor must snap, not
        // animate across the whole desktop
        let mut snap = true;
        let mut last_dir: Option<bool> = None;
        let mut last_side_mon: Option<u32> = None;
        // currently visible width (physical px); the window itself stays full
        let mut visible_w: f64 = 0.0;
        let mut last_region: (i32, i32, i32) = (0, 0, 0);

        loop {
            std::thread::sleep(Duration::from_millis(16));

            let s = {
                let st = app.state::<AppState>();
                let guard = st.settings.lock().unwrap_or_else(|e| e.into_inner());
                guard.clone()
            };
            if let Some(win) = app.get_webview_window(crate::WINDOW_LABEL) {
                let scale = win.scale_factor().unwrap_or(1.0);
                if last_scale.abs() > 0.001 && (scale - last_scale).abs() > 0.01 {
                    last_scale = scale;
                    let _ = win.emit("refit", ());
                    crate::log(&format!("side dpi changed -> refit (scale {scale:.3})"));
                } else if last_scale.abs() <= 0.001 {
                    last_scale = scale;
                }
            }
            if s.mode() != "side" {
                snap = true;
                last_dir = None;
                last_side_mon = None;
                extended = false;
                last_hover = None;
                visible_w = 0.0;
                last_region = (0, 0, 0);
                std::thread::sleep(Duration::from_millis(60));
                continue;
            }
            let panel_open = app
                .state::<AppState>()
                .panel_open
                .load(std::sync::atomic::Ordering::Relaxed);
            let win = match app.get_webview_window(crate::WINDOW_LABEL) {
                Some(w) => w,
                None => continue,
            };
            if !win.is_visible().unwrap_or(false) {
                continue; // hidden (fullscreen etc.) — freeze animation
            }

            // refresh target monitor bounds; require two consecutive agreeing
            // samples before switching, so the bar never flip-flops between
            // screens when enumeration order is unstable
            if mon_at.elapsed() > Duration::from_secs(5) {
                mon_at = Instant::now();
                if let Some((l, t, r, b, sc)) =
                    crate::winutil::monitor_by_index(&win, s.side_monitor)
                {
                    let new_mon = (l, t, r, b);
                    if new_mon == mon {
                        mon_scale = sc;
                        mon_pending = None;
                    } else if mon_pending.map(|p| (p.0, p.1, p.2, p.3)) == Some(new_mon) {
                        mon = new_mon;
                        mon_scale = sc;
                        mon_pending = None;
                        snap = true; // never slide across screens
                        crate::log(&format!("side monitor updated: {mon:?}"));
                    } else {
                        mon_pending = Some((l, t, r, b, sc));
                    }
                }
            }

            let dir_right = s.side_dir != "left";
            if last_dir != Some(dir_right) {
                last_dir = Some(dir_right);
                snap = true;
            }
            if last_side_mon != Some(s.side_monitor) {
                last_side_mon = Some(s.side_monitor);
                if let Some((l, t, r, b, sc)) =
                    crate::winutil::monitor_by_index(&win, s.side_monitor)
                {
                    mon = (l, t, r, b);
                    mon_scale = sc;
                }
                mon_pending = None;
                mon_at = Instant::now();
                snap = true;
            }

            let (Ok(sz), Ok(pos)) = (win.outer_size(), win.outer_position()) else {
                continue;
            };
            let (w, h) = (sz.width as f64, sz.height as f64);
            let target_y = mon.1 as f64 + ((mon.3 - mon.1) as f64 - h) / 2.0;
            let handle = (12.0 * mon_scale).max(10.0).min(w);
            let edge = if dir_right { mon.2 } else { mon.0 };

            // window position is fixed at the chosen edge; only the visible
            // region changes
            let wx = if dir_right {
                mon.2 as f64 - w
            } else {
                mon.0 as f64
            };
            if (pos.x as f64 - wx).abs() > 1.0 || (pos.y as f64 - target_y).abs() > 1.0 {
                crate::log(&format!(
                    "side: move ({},{}) -> ({},{}) size={}x{}",
                    pos.x, pos.y, wx, target_y, w, h
                ));
                crate::winutil::set_rect(&win, wx as i32, target_y as i32, w as i32, h as i32);
            }

            let vis_now = visible_w.max(1.0);
            let x0 = if dir_right {
                edge as f64 - vis_now
            } else {
                edge as f64
            };

            // mouse hit-testing against the *visible* strip/drawer, not the
            // full window rectangle (the hidden part must be click-through)
            unsafe {
                use windows_sys::Win32::Foundation::POINT;
                use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
                let mut pt = POINT { x: 0, y: 0 };
                let has_cursor = GetCursorPos(&mut pt) != 0;
                let in_window = has_cursor
                    && pt.x >= x0 as i32
                    && pt.x < (x0 + vis_now) as i32
                    && pt.y >= target_y as i32
                    && pt.y < (target_y + h) as i32;
                // hot zone spans the whole drawer width; a pointer near the edge
                // opens it, a pointer over the drawer keeps it open
                let full = w.max(handle);
                let panel_px = full as i32 + 20;
                let near_edge = has_cursor
                    && pt.y >= target_y as i32 - 70
                    && pt.y <= (target_y + h) as i32 + 70
                    && if dir_right {
                        // a band inside this monitor only; the neighbouring
                        // screen must never keep the drawer open
                        pt.x >= edge - panel_px && pt.x <= mon.2
                    } else {
                        pt.x <= edge + panel_px && pt.x >= mon.0
                    };

                if in_window || panel_open || near_edge {
                    last_hover = Some(Instant::now());
                    extended = true;
                } else if extended
                    && last_hover.map_or(true, |t| t.elapsed() > Duration::from_millis(600))
                {
                    extended = false;
                }
            }

            let target_w = if extended || panel_open {
                w.max(handle)
            } else {
                handle
            };
            if snap {
                snap = false;
                visible_w = target_w;
            } else {
                let diff = target_w - visible_w;
                if diff.abs() > 0.5 {
                    visible_w += diff * 0.32;
                    if (target_w - visible_w).abs() <= 0.5 {
                        visible_w = target_w;
                    }
                }
            }

            let vw = visible_w.round().clamp(1.0, w.max(1.0)) as i32;
            let hh = h.max(1.0) as i32;
            // include x in the key: a window resize changes the outer-edge x
            // even when the visible width stays the same
            let rx = if dir_right { w as i32 - vw } else { 0 };
            if last_region != (rx, vw, hh) {
                last_region = (rx, vw, hh);
                set_region(&win, rx, 0, vw, hh);
            }
        }
    });
}
