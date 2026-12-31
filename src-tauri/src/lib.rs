#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod appbar;
mod history;
mod hotkey;
mod monitor;
mod side;
mod taskbar;
mod winutil;

use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use sysinfo::{ProcessesToUpdate, System};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager, WindowEvent,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_updater::{Update, UpdaterExt};

pub const WINDOW_LABEL: &str = "bar";
const APP_ID: &str = "io.github.emberyne.monitorbar";
/// Identifier used up to v1.6.x; its config and history are migrated once.
const LEGACY_APP_ID: &str = "com.monitorbar.app";

// ---------- settings ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AlertSettings {
    pub enabled: bool,
    /// CPU usage percent
    pub cpu: f64,
    /// memory usage percent
    pub mem: f64,
    /// CPU temperature (°C)
    pub temp: f64,
    /// GPU temperature (°C)
    pub gtemp: f64,
    /// minimum free disk percentage (alert when free falls below it)
    pub disk: f64,
    /// keep the pill silent while a fullscreen app is in the foreground
    pub quiet_fullscreen: bool,
}

impl Default for AlertSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            cpu: 90.0,
            mem: 90.0,
            temp: 90.0,
            gtemp: 85.0,
            disk: 10.0,
            quiet_fullscreen: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct AlertLogEntry {
    pub label: String,
    pub value: f64,
    pub limit: f64,
    pub unit: String,
    pub above: bool,
    pub level: String,
    /// epoch milliseconds
    pub at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub interval_ms: u64,
    pub show_cpu: bool,
    pub show_mem: bool,
    pub show_gpu: bool,
    pub show_net: bool,
    pub show_temp: bool,
    pub show_disk: bool,
    pub show_clock: bool,
    pub theme: String,
    /// UI language: auto (system) | zh | en
    pub language: String,
    /// colour preset: classic | midnight | aurora | violet | sunset
    pub accent: String,
    /// user-picked accent colour (#RRGGBB); overrides the preset's metric colours
    pub custom_accent: Option<String>,
    /// whole-window alpha (0.55..=1.0); 1.0 = fully opaque
    pub win_alpha: f64,
    /// threshold alerts
    pub alerts: AlertSettings,
    /// recent threshold crossings (newest last, capped at 50)
    pub alert_log: Vec<AlertLogEntry>,
    /// check GitHub Releases for updates on startup (at most once per 24 h)
    pub auto_check_update: bool,
    /// epoch-ms of the last update check attempt (owned by the backend)
    pub last_update_check: u64,
    /// legacy opacity value kept for config compatibility
    pub opacity: f64,
    pub glass: bool,
    pub click_through: bool,
    pub hide_fullscreen: bool,
    pub align: String,
    /// modules shown inside the compact taskbar pill
    pub compact_items: Vec<String>,
    /// preferred network interface for speed stats (None = auto)
    pub net_iface: Option<String>,
    /// last position of the process manager window (physical px)
    pub procs_pos: Option<[i32; 2]>,
    /// "taskbar" (embedded into the taskbar) | "bottom" (AppBar strip) | "side" (drawer)
    pub mode: Option<String>,
    /// drawer side for mode == "side"
    pub side_dir: String,
    /// which monitor the side drawer sticks to (0 = primary)
    pub side_monitor: u32,
    /// which monitor's taskbar the pill docks to (0 = primary)
    pub taskbar_monitor: u32,
    /// taskbar mode: full-round pill for transparent taskbars (TranslucentTB etc.)
    pub glass_taskbar: bool,
    /// taskbar mode: manual horizontal anchor (physical px, pill left edge);
    /// None = use `align`. Set by dragging the pill.
    pub bar_x: Option<i32>,
    /// legacy flag kept for config compatibility; derived from mode on save
    pub docked: bool,
    pub pos: Option<[i32; 2]>,
}

/// Resolve the UI language. "auto" follows the Windows display language;
/// any Chinese variant uses the Chinese strings.
pub fn zh_ui(s: &Settings) -> bool {
    match s.language.as_str() {
        "zh" => true,
        "en" => false,
        _ => unsafe {
            windows_sys::Win32::Globalization::GetUserDefaultUILanguage() & 0x3ff == 0x04
        },
    }
}

impl Settings {
    pub fn mode(&self) -> String {
        match self.mode.as_deref() {
            Some("taskbar") | Some("bottom") | Some("side") => self.mode.clone().unwrap(),
            _ => {
                if self.docked {
                    "bottom".to_string()
                } else {
                    "taskbar".to_string()
                }
            }
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            interval_ms: 1000,
            show_cpu: true,
            show_mem: true,
            show_gpu: true,
            show_net: true,
            show_temp: true,
            show_disk: false,
            show_clock: true,
            theme: "auto".to_string(),
            language: "auto".to_string(),
            accent: "classic".to_string(),
            custom_accent: None,
            win_alpha: 1.0,
            alerts: AlertSettings::default(),
            alert_log: Vec::new(),
            auto_check_update: true,
            last_update_check: 0,
            opacity: 0.95,
            glass: true,
            click_through: false,
            hide_fullscreen: false,
            align: "right".to_string(),
            compact_items: vec!["cpu".to_string(), "mem".to_string()],
            net_iface: None,
            procs_pos: None,
            mode: None,
            side_dir: "right".to_string(),
            side_monitor: 0,
            taskbar_monitor: 0,
            glass_taskbar: false,
            bar_x: None,
            docked: false,
            pos: None,
        }
    }
}

// ---------- app state ----------

/// Content shown by the floating alert bubble.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertPayload {
    pub title: String,
    pub body: String,
    /// "warn" | "crit"
    pub level: String,
    /// formatted reading shown on the right (e.g. "95%")
    pub value: String,
    /// small label under the reading (e.g. "当前" / "余量")
    pub note: String,
}

/// Update check/install state. A found update is kept here between the check
/// command and the install command so the package URL/signature pair cannot be
/// swapped by the frontend.
pub struct UpdateState {
    pending: Mutex<Option<Update>>,
    checking: AtomicBool,
    installing: AtomicBool,
}

impl Default for UpdateState {
    fn default() -> Self {
        Self {
            pending: Mutex::new(None),
            checking: AtomicBool::new(false),
            installing: AtomicBool::new(false),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateInfo {
    version: String,
    current_version: String,
    notes: Option<String>,
    /// portable builds cannot safely replace their own executable
    portable: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateProgress {
    /// "downloading" | "installing"
    phase: &'static str,
    downloaded: u64,
    total: Option<u64>,
    percent: Option<u8>,
}

pub struct TrayItems {
    pub click_through: CheckMenuItem<tauri::Wry>,
    pub hide_fullscreen: CheckMenuItem<tauri::Wry>,
    pub autostart: CheckMenuItem<tauri::Wry>,
    pub mode_taskbar: CheckMenuItem<tauri::Wry>,
    pub mode_bottom: CheckMenuItem<tauri::Wry>,
    pub mode_side: CheckMenuItem<tauri::Wry>,
}

pub struct AppState {
    pub settings: Mutex<Settings>,
    pub shared: Arc<monitor::Shared>,
    pub procs: Arc<Mutex<System>>,
    /// per-process GPU utilisation queried through PDH (lazily primed)
    pub proc_gpu: Arc<Mutex<monitor::GpuProbe>>,
    /// 24 h history at one sample per minute
    pub history: Mutex<history::History>,
    /// payload for the floating alert bubble (survives window recreation)
    pub alert: Mutex<Option<AlertPayload>>,
    pub ready: AtomicBool,
    pub user_hidden: AtomicBool,
    pub panel_open: AtomicBool,
    pub glass_on: AtomicBool,
    pub taskbar_reload: AtomicBool,
    /// pill height in physical px, reported by fit(); used to center the pill
    /// in the taskbar while the panel is open
    pub last_bar_h: AtomicU32,
    /// pill width in physical px, reported by fit(); keeps a dragged pill at
    /// the same screen position when the wider panel opens
    pub last_bar_w: AtomicU32,
    /// content width in physical px, reported by fit(); the bar is laid out in
    /// the client area, so anchoring must not use the outer window width
    pub last_win_w: AtomicU32,
    /// epoch-ms of the last programmatic window move (layout/anchoring); the
    /// position saver ignores moves this close to one
    pub program_pos: AtomicU64,
    pub dirty: AtomicU64,
    pub tray: Mutex<Option<TrayItems>>,
}

// ---------- logging / persistence ----------

pub(crate) fn cfg_dir() -> Option<PathBuf> {
    std::env::var("APPDATA")
        .ok()
        .map(|d| PathBuf::from(d).join(APP_ID))
}

/// Copy config + 24 h history from the pre-1.7 app-data folder once. Never
/// overwrites files that already exist in the new folder and leaves the old
/// folder in place as a backup.
fn migrate_legacy_appdata() {
    let Ok(base) = std::env::var("APPDATA") else {
        return;
    };
    let base = PathBuf::from(base);
    let old_dir = base.join(LEGACY_APP_ID);
    if !old_dir.exists() {
        return;
    }
    let new_dir = base.join(APP_ID);
    if fs::create_dir_all(&new_dir).is_err() {
        return;
    }
    for name in ["config.json", "history.json"] {
        let src = old_dir.join(name);
        let dst = new_dir.join(name);
        if src.exists() && !dst.exists() {
            let _ = fs::copy(&src, &dst);
        }
    }
}

/// The taskbar follows the system (Windows) light/dark setting.
fn system_uses_light_theme() -> bool {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let sub: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
        .encode_utf16()
        .collect();
    let val: Vec<u16> = "SystemUsesLightTheme\0".encode_utf16().collect();
    let mut data: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut data as *mut u32 as *mut core::ffi::c_void,
            &mut size,
        )
    };
    rc == 0 && data != 0
}

pub fn log(msg: &str) {
    static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    let path = PATH.get_or_init(|| {
        cfg_dir().map(|d| {
            let _ = fs::create_dir_all(&d);
            d.join("monitorbar.log")
        })
    });
    let Some(path) = path else { return };
    use std::io::Write as _;
    let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let _ = writeln!(f, "[{ts}] {msg}");
    if let Ok(meta) = f.metadata() {
        if meta.len() > 512 * 1024 {
            let _ = fs::write(path, b"");
        }
    }
}

fn load_settings() -> Settings {
    let Some(dir) = cfg_dir() else {
        return Settings::default();
    };
    let path = dir.join("config.json");
    match fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<Settings>(&text) {
            Ok(s) => {
                log("settings loaded");
                s
            }
            Err(e) => {
                log(&format!("config corrupt ({e}), using defaults"));
                let _ = fs::rename(&path, dir.join("config.bad.json"));
                Settings::default()
            }
        },
        Err(_) => Settings::default(),
    }
}

fn save_settings(s: &Settings) {
    let Some(dir) = cfg_dir() else { return };
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("config.json");
    let tmp = dir.join("config.json.tmp");
    if let Ok(text) = serde_json::to_string_pretty(s) {
        if fs::write(&tmp, &text).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }
}

/// Flush in-memory state that is not saved on every change (history's current
/// minute, the process-window position) before the process goes away.
fn flush_state(app: &tauri::AppHandle) {
    let st = app.state::<AppState>();
    {
        let h = st.history.lock().unwrap_or_else(|e| e.into_inner());
        h.save();
    }
    let s = st
        .settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    save_settings(&s);
}

// ---------- helpers ----------

fn autostart_enabled(app: &tauri::AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

fn sync_tray(app: &tauri::AppHandle, s: &Settings) {
    let st = app.state::<AppState>();
    let tray = st.tray.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = tray.as_ref() {
        let _ = t.click_through.set_checked(s.click_through);
        let _ = t.hide_fullscreen.set_checked(s.hide_fullscreen);
        let _ = t.autostart.set_checked(autostart_enabled(app));
        let mode = s.mode();
        let _ = t.mode_taskbar.set_checked(mode == "taskbar");
        let _ = t.mode_bottom.set_checked(mode == "bottom");
        let _ = t.mode_side.set_checked(mode == "side");
    }
}

fn apply_and_save(app: &tauri::AppHandle, s: Settings) {
    let st = app.state::<AppState>();
    let prev = st
        .settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let mode_changed = s.mode() != prev.mode();
    let lang_changed = zh_ui(&s) != zh_ui(&prev);
    let side_layout_changed =
        s.mode() == "side" && (s.side_dir != prev.side_dir || s.side_monitor != prev.side_monitor);
    let bar_layout_changed = s.mode() == "taskbar" && s.taskbar_monitor != prev.taskbar_monitor;
    let reposition = mode_changed
        || s.align != prev.align
        || s.bar_x != prev.bar_x
        || s.pos.is_some() != prev.pos.is_some()
        || side_layout_changed
        || bar_layout_changed;
    save_settings(&s);
    *st.settings.lock().unwrap_or_else(|e| e.into_inner()) = s.clone();
    if s.click_through {
        st.panel_open.store(false, Ordering::Relaxed);
    }
    if let Some(win) = app.get_webview_window(WINDOW_LABEL) {
        let _ = win.set_ignore_cursor_events(s.click_through);
        winutil::set_window_alpha(&win, s.win_alpha);
        // window-level acrylic is never used: its tinted rectangle shows through
        // the transparent window around the pill/panel (dark blocks, dirty
        // corners in every mode). The CSS glass look is fully self-contained.
        let st2 = app.state::<AppState>();
        if st2.glass_on.load(Ordering::Relaxed) {
            st2.glass_on.store(false, Ordering::Relaxed);
            winutil::apply_glass(&win, false);
        }
        // On a mode change the current window size belongs to the old mode
        // (a 900px drawer, a wide strip, ...). Repositioning with it would
        // place the new mode at the wrong size and then the frontend's fit()
        // would move it again — the visible double jump. The frontend applies
        // the new mode classes and calls fit() from the settings event, so let
        // it own the geometry transition.
        if reposition && !mode_changed {
            let scale = win.scale_factor().unwrap_or(1.0);
            let sz = win
                .outer_size()
                .unwrap_or(tauri::PhysicalSize::new(660, 56));
            let st2 = app.state::<AppState>();
            winutil::apply_bounds(
                &win,
                sz.width as f64 / scale,
                sz.height as f64 / scale,
                st2.panel_open.load(Ordering::Relaxed),
                &s,
            );
        }
    }
    if lang_changed {
        rebuild_tray_menu(app, &s);
    }
    sync_tray(app, &s);
    let _ = app.emit("settings", &s);
}

fn toggle_visible(app: &tauri::AppHandle) {
    let Some(win) = app.get_webview_window(WINDOW_LABEL) else {
        return;
    };
    // Base the toggle on what is actually on screen: the window can also be
    // hidden by fullscreen/taskbar auto-hide, where the user_hidden flag alone
    // would make the first click a no-op.
    let visible = win.is_visible().unwrap_or(false);
    let st = app.state::<AppState>();
    st.user_hidden.store(visible, Ordering::Relaxed);
    if visible {
        let _ = win.hide();
    } else {
        let _ = win.show();
        apply_saved_alpha(app);
    }
}

/// Re-apply the saved translucency. The very first `show()` of a freshly
/// created WebView2 window drops WS_EX_LAYERED, so the alpha has to be set
/// again once the window is actually on screen.
pub fn apply_saved_alpha(app: &tauri::AppHandle) {
    let st = app.state::<AppState>();
    let alpha = st
        .settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .win_alpha;
    if let Some(win) = app.get_webview_window(WINDOW_LABEL) {
        winutil::set_window_alpha(&win, alpha);
    }
}

fn reset_position(app: &tauri::AppHandle) {
    let st = app.state::<AppState>();
    let mut s = st
        .settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    s.pos = None;
    s.bar_x = None;
    s.align = "center".to_string();
    apply_and_save(app, s);
}

struct TrayLabels {
    show: &'static str,
    mode_taskbar: &'static str,
    mode_bottom: &'static str,
    mode_side: &'static str,
    click_through: &'static str,
    hide_fullscreen: &'static str,
    autostart: &'static str,
    procs: &'static str,
    settings: &'static str,
    reset: &'static str,
    quit: &'static str,
}

fn tray_labels(zh: bool) -> TrayLabels {
    if zh {
        TrayLabels {
            show: "显示 / 隐藏",
            mode_taskbar: "任务栏停靠",
            mode_bottom: "底部贴条",
            mode_side: "侧边抽屉",
            click_through: "点击穿透",
            hide_fullscreen: "全屏时自动隐藏",
            autostart: "开机自启",
            procs: "进程管理…",
            settings: "设置…",
            reset: "重置位置",
            quit: "退出 MonitorBar",
        }
    } else {
        TrayLabels {
            show: "Show / Hide",
            mode_taskbar: "Dock to taskbar",
            mode_bottom: "Bottom strip",
            mode_side: "Side drawer",
            click_through: "Click-through",
            hide_fullscreen: "Hide in fullscreen",
            autostart: "Start with Windows",
            procs: "Process manager…",
            settings: "Settings…",
            reset: "Reset position",
            quit: "Quit MonitorBar",
        }
    }
}

/// Build the tray/popup menu and keep the check-item handles.
fn make_tray_menu(
    app: &tauri::AppHandle,
    s: &Settings,
) -> tauri::Result<(Menu<tauri::Wry>, TrayItems)> {
    let l = tray_labels(zh_ui(s));
    let mode = s.mode();
    let show_i = MenuItem::with_id(app, "m_show", l.show, true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let mt = CheckMenuItem::with_id(
        app,
        "m_mode_taskbar",
        l.mode_taskbar,
        true,
        mode == "taskbar",
        None::<&str>,
    )?;
    let mb = CheckMenuItem::with_id(
        app,
        "m_mode_bottom",
        l.mode_bottom,
        true,
        mode == "bottom",
        None::<&str>,
    )?;
    let ms = CheckMenuItem::with_id(
        app,
        "m_mode_side",
        l.mode_side,
        true,
        mode == "side",
        None::<&str>,
    )?;
    let sep_mode = PredefinedMenuItem::separator(app)?;
    let ct = CheckMenuItem::with_id(
        app,
        "m_click_through",
        l.click_through,
        true,
        s.click_through,
        None::<&str>,
    )?;
    let fs_i = CheckMenuItem::with_id(
        app,
        "m_hide_fullscreen",
        l.hide_fullscreen,
        true,
        s.hide_fullscreen,
        None::<&str>,
    )?;
    let au = CheckMenuItem::with_id(
        app,
        "m_autostart",
        l.autostart,
        true,
        autostart_enabled(app),
        None::<&str>,
    )?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let pm = MenuItem::with_id(app, "m_procs", l.procs, true, None::<&str>)?;
    let st = MenuItem::with_id(app, "m_settings", l.settings, true, None::<&str>)?;
    let rs = MenuItem::with_id(app, "m_reset", l.reset, true, None::<&str>)?;
    let sep3 = PredefinedMenuItem::separator(app)?;
    let qt = MenuItem::with_id(app, "m_quit", l.quit, true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &show_i, &sep1, &mt, &mb, &ms, &sep_mode, &ct, &fs_i, &au, &sep2, &pm, &st, &rs, &sep3,
            &qt,
        ],
    )?;
    Ok((
        menu,
        TrayItems {
            click_through: ct,
            hide_fullscreen: fs_i,
            autostart: au,
            mode_taskbar: mt,
            mode_bottom: mb,
            mode_side: ms,
        },
    ))
}

fn tray_menu(app: &tauri::AppHandle, s: &Settings) -> tauri::Result<Menu<tauri::Wry>> {
    Ok(make_tray_menu(app, s)?.0)
}

/// Rebuild the tray menu after a language change, keeping check states live.
fn rebuild_tray_menu(app: &tauri::AppHandle, s: &Settings) {
    let Ok((menu, items)) = make_tray_menu(app, s) else {
        return;
    };
    if let Some(tray) = app.tray_by_id("tray") {
        let _ = tray.set_menu(Some(menu));
    }
    let st = app.state::<AppState>();
    *st.tray.lock().unwrap_or_else(|e| e.into_inner()) = Some(items);
}

fn set_tray_theme_icon(app: &tauri::AppHandle, light_taskbar: bool) {
    if let Some(tray) = app.tray_by_id("tray") {
        let bytes: &[u8] = if light_taskbar {
            include_bytes!("../icons/tray-light-bg.png")
        } else {
            include_bytes!("../icons/tray-dark-bg.png")
        };
        if let Ok(img) = tauri::image::Image::from_bytes(bytes) {
            let _ = tray.set_icon(Some(img));
        }
    }
}

fn build_tray(app: &tauri::AppHandle, s: &Settings) -> Result<(), Box<dyn std::error::Error>> {
    let (menu, items) = make_tray_menu(app, s)?;
    let light = system_uses_light_theme();
    let bytes: &[u8] = if light {
        include_bytes!("../icons/tray-light-bg.png")
    } else {
        include_bytes!("../icons/tray-dark-bg.png")
    };
    let _tray = TrayIconBuilder::with_id("tray")
        .icon(tauri::image::Image::from_bytes(bytes)?)
        .tooltip("MonitorBar")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_visible(tray.app_handle());
            }
        })
        .build(app)?;
    let st = app.state::<AppState>();
    *st.tray.lock().unwrap_or_else(|e| e.into_inner()) = Some(items);

    // The taskbar light/dark setting can change while the app is running.
    let theme_app = app.clone();
    std::thread::spawn(move || {
        let mut light = system_uses_light_theme();
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let now = system_uses_light_theme();
            if now != light {
                light = now;
                set_tray_theme_icon(&theme_app, light);
            }
        }
    });
    Ok(())
}

fn handle_menu(app: &tauri::AppHandle, id: &str) {
    match id {
        "m_show" => toggle_visible(app),
        "m_quit" => {
            flush_state(app);
            app.exit(0);
        }
        "m_reset" => reset_position(app),
        "m_procs" => {
            let a = app.clone();
            tauri::async_runtime::spawn(async move {
                let _ = open_procs_window(a).await;
            });
        }
        "m_settings" => {
            if let Some(win) = app.get_webview_window(WINDOW_LABEL) {
                app.state::<AppState>()
                    .user_hidden
                    .store(false, Ordering::Relaxed);
                let _ = win.show();
                apply_saved_alpha(app);
            }
            let _ = app.emit_to(WINDOW_LABEL, "open-settings", ());
        }
        "m_click_through" | "m_hide_fullscreen" => {
            let st = app.state::<AppState>();
            let mut s = st
                .settings
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            match id {
                "m_click_through" => s.click_through = !s.click_through,
                _ => s.hide_fullscreen = !s.hide_fullscreen,
            }
            apply_and_save(app, s);
        }
        "m_autostart" => {
            let al = app.autolaunch();
            let cur = al.is_enabled().unwrap_or(false);
            let r = if cur { al.disable() } else { al.enable() };
            if r.is_ok() {
                let st = app.state::<AppState>();
                let tray = st.tray.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(t) = tray.as_ref() {
                    let _ = t.autostart.set_checked(!cur);
                }
            }
        }
        "m_mode_taskbar" | "m_mode_bottom" | "m_mode_side" => {
            let m = match id {
                "m_mode_taskbar" => "taskbar",
                "m_mode_bottom" => "bottom",
                _ => "side",
            };
            let st = app.state::<AppState>();
            let mut s = st
                .settings
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            s.mode = Some(m.to_string());
            s.docked = m == "bottom";
            if m != "bottom" {
                s.pos = None;
            }
            apply_and_save(app, s);
        }
        _ => {}
    }
}

// ---------- commands ----------

#[tauri::command]
fn ready(app: tauri::AppHandle, state: tauri::State<'_, AppState>) {
    state.ready.store(true, Ordering::Relaxed);
    state.shared.kick();
    if let Some(win) = app.get_webview_window(WINDOW_LABEL) {
        if !win.is_visible().unwrap_or(false) {
            let _ = win.show();
        }
    }
    apply_saved_alpha(&app);
    log("frontend ready");
}

#[tauri::command]
fn get_settings(state: tauri::State<'_, AppState>) -> Settings {
    state
        .settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Live preview for the opacity slider; persisted later via set_settings.
#[tauri::command]
fn set_win_alpha(app: tauri::AppHandle, alpha: f64) {
    if let Some(win) = app.get_webview_window(WINDOW_LABEL) {
        winutil::set_window_alpha(&win, alpha);
    }
}

#[tauri::command]
fn set_settings(app: tauri::AppHandle, settings: Settings) -> Result<(), String> {
    let mut s = settings;
    s.interval_ms = s.interval_ms.clamp(500, 10000);
    s.opacity = s.opacity.clamp(0.3, 1.0);
    if !matches!(s.align.as_str(), "left" | "center" | "right") {
        s.align = "center".into();
    }
    if !matches!(s.theme.as_str(), "auto" | "dark" | "light") {
        s.theme = "auto".into();
    }
    if !matches!(s.language.as_str(), "auto" | "zh" | "en") {
        s.language = "auto".into();
    }
    if !matches!(
        s.accent.as_str(),
        "classic" | "midnight" | "aurora" | "violet" | "sunset"
    ) {
        s.accent = "classic".into();
    }
    s.custom_accent = s.custom_accent.and_then(|c| {
        let t = c.trim().to_string();
        if t.len() == 7 && t.starts_with('#') && t[1..].chars().all(|ch| ch.is_ascii_hexdigit()) {
            Some(t.to_uppercase())
        } else {
            None
        }
    });
    s.win_alpha = s.win_alpha.clamp(0.6, 1.0);
    {
        let a = &mut s.alerts;
        a.cpu = a.cpu.clamp(1.0, 100.0);
        a.mem = a.mem.clamp(1.0, 100.0);
        a.temp = a.temp.clamp(30.0, 110.0);
        a.gtemp = a.gtemp.clamp(30.0, 110.0);
        a.disk = a.disk.clamp(1.0, 50.0);
    }
    s.alert_log.truncate(50);
    for e in &mut s.alert_log {
        e.label = e.label.chars().take(40).collect();
        e.unit = e.unit.chars().take(4).collect();
        e.level = if e.level == "crit" {
            "crit".into()
        } else {
            "warn".into()
        };
        if !e.value.is_finite() {
            e.value = 0.0;
        }
        if !e.limit.is_finite() {
            e.limit = 0.0;
        }
    }
    let mut mode = s.mode();
    if !matches!(mode.as_str(), "taskbar" | "bottom" | "side") {
        mode = "taskbar".to_string();
    }
    s.mode = Some(mode.clone());
    s.docked = mode == "bottom";
    if !matches!(s.side_dir.as_str(), "left" | "right") {
        s.side_dir = "right".into();
    }
    s.side_monitor = s.side_monitor.min(7);
    s.taskbar_monitor = s.taskbar_monitor.min(7);
    if let Some(i) = &s.net_iface {
        let t = i.trim();
        s.net_iface = if t.is_empty() {
            None
        } else {
            Some(t.to_string())
        };
    }
    {
        const VALID: [&str; 9] = [
            "cpu", "mem", "gpu", "net", "temp", "gtemp", "disk", "diskio", "clock",
        ];
        s.compact_items.retain(|m| VALID.contains(&m.as_str()));
        if s.compact_items.is_empty() {
            s.compact_items = vec!["cpu".to_string()];
        }
    }
    if mode != "bottom" {
        s.pos = None;
    }
    // procs_pos / bar_x are owned by the backend (the process manager and the
    // pill dragging update them). The main UI only reads them, so keep the live
    // values instead of its stale copies — except when the user re-anchors the
    // pill via an alignment or a different taskbar, which resets the drag.
    let current = {
        let st = app.state::<AppState>();
        let cur = st.settings.lock().unwrap_or_else(|e| e.into_inner());
        cur.clone()
    };
    s.procs_pos = current.procs_pos;
    s.bar_x = current.bar_x;
    s.last_update_check = current.last_update_check;
    if s.align != current.align || s.taskbar_monitor != current.taskbar_monitor {
        s.bar_x = None;
    }
    apply_and_save(&app, s);
    Ok(())
}

/// Move the pill while dragging. `x` is the desired pill-left in CSS px (screen
/// coordinates); the backend converts to physical px and clamps it to the
/// selected taskbar. The position is only committed by `end_bar_drag`.
#[tauri::command]
fn drag_bar_to(app: tauri::AppHandle, x: f64) -> Result<(), String> {
    let Some(win) = app.get_webview_window(WINDOW_LABEL) else {
        return Ok(());
    };
    let st = app.state::<AppState>();
    let mut guard = st.settings.lock().unwrap_or_else(|e| e.into_inner());
    if guard.mode() != "taskbar" {
        return Ok(());
    }
    let scale = win.scale_factor().unwrap_or(1.0).max(0.5);
    let bw = win.outer_size().map(|s| s.width as i32).unwrap_or(300);
    let Some(tr) = crate::taskbar::taskbar_rect_for(guard.taskbar_monitor) else {
        return Ok(());
    };
    let px = (x * scale).round() as i32;
    let min = tr.left;
    let max = (tr.right - bw).max(min);
    let mut s = guard.clone();
    s.bar_x = Some(px.clamp(min, max));
    *guard = s.clone();
    drop(guard);
    crate::taskbar::layout(&win, &s);
    Ok(())
}

/// Commit the dragged position and tell the UI (so the align buttons can show
/// the "manual position" state).
#[tauri::command]
fn end_bar_drag(app: tauri::AppHandle) {
    let st = app.state::<AppState>();
    let s = st
        .settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    save_settings(&s);
    let _ = app.emit("settings", &s);
}

/// Snap the pill back to left/center/right, clearing a manual drag position.
#[tauri::command]
fn set_bar_align(app: tauri::AppHandle, align: String) -> Result<(), String> {
    if !matches!(align.as_str(), "left" | "center" | "right") {
        return Err("未知的贴靠位置".into());
    }
    let st = app.state::<AppState>();
    let mut s = st
        .settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    s.align = align;
    s.bar_x = None;
    s.pos = None;
    apply_and_save(&app, s);
    Ok(())
}

#[tauri::command]
fn fit(
    app: tauri::AppHandle,
    w: f64,
    h: f64,
    panel: bool,
    bar_h: f64,
    bar_w: f64,
) -> Result<(f64, f64), String> {
    let st = app.state::<AppState>();
    st.panel_open.store(panel, Ordering::Relaxed);
    let scale = app
        .get_webview_window(WINDOW_LABEL)
        .and_then(|win| win.scale_factor().ok())
        .unwrap_or(1.0);
    if bar_h > 4.0 {
        st.last_bar_h
            .store((bar_h * scale).round() as u32, Ordering::Relaxed);
    }
    if bar_w > 4.0 {
        st.last_bar_w
            .store((bar_w * scale).round() as u32, Ordering::Relaxed);
    }
    st.last_win_w
        .store((w.max(40.0) * scale).round() as u32, Ordering::Relaxed);
    let s = st
        .settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let win = app
        .get_webview_window(WINDOW_LABEL)
        .ok_or("window missing")?;
    Ok(winutil::apply_bounds(
        &win,
        w.max(60.0),
        h.max(28.0),
        panel,
        &s,
    ))
}

/// Open (or focus) the standalone process manager window.
/// Must be async: creating a webview from a sync command blocks the event loop
/// (window would be created but its page never loads and IPC never returns).
#[tauri::command]
async fn open_procs_window(app: tauri::AppHandle) -> Result<(), String> {
    let zh = {
        let st = app.state::<AppState>();
        let s = st.settings.lock().unwrap_or_else(|e| e.into_inner());
        zh_ui(&s)
    };
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        if let Some(w) = app.get_webview_window("procs") {
            let _ = w.show();
            let _ = w.unminimize();
            let _ = w.set_focus();
            return Ok(());
        }
        let w = tauri::WebviewWindowBuilder::new(
            &app,
            "procs",
            tauri::WebviewUrl::App("procs.html".into()),
        )
        .title(if zh {
            "进程管理 - MonitorBar"
        } else {
            "Process Manager - MonitorBar"
        })
        .inner_size(760.0, 560.0)
        .min_inner_size(560.0, 360.0)
        .decorations(false)
        .transparent(false)
        .resizable(true)
        .build()
        .map_err(|e| e.to_string())?;
        let pos = app
            .state::<AppState>()
            .settings
            .lock()
            .ok()
            .and_then(|s| s.procs_pos);
        let mut placed = false;
        if let Some([x, y]) = pos {
            if let Ok(ms) = w.available_monitors() {
                let on_screen = ms.iter().any(|m| {
                    let p = m.position();
                    let sz = m.size();
                    x >= p.x - 40
                        && y >= p.y - 40
                        && x < p.x + sz.width as i32 - 120
                        && y < p.y + sz.height as i32 - 120
                });
                if on_screen {
                    let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
                    placed = true;
                }
            }
        }
        if !placed {
            let _ = w.center();
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---------- threshold alerts ----------

/// Place the alert bubble above the pill, right-aligned with it.
fn position_alert(app: &tauri::AppHandle, w: &tauri::WebviewWindow) {
    let Some(main) = app.get_webview_window(WINDOW_LABEL) else {
        return;
    };
    let Some(mr) = winutil::outer_rect(&main) else {
        return;
    };
    let scale = w.scale_factor().unwrap_or(1.0);
    let aw = (330.0 * scale).round() as i32;
    let ah = (82.0 * scale).round() as i32;
    let gap = (8.0 * scale).round() as i32;
    let mut x = mr.right - aw;
    let mut y = mr.top - ah - gap;
    if let Ok(Some(mon)) = main.current_monitor() {
        let sp = mon.position();
        let ss = mon.size();
        let pad = (8.0 * scale).round() as i32;
        let lo = sp.x + pad;
        // right edge may sit flush with the screen, exactly like the pill
        let hi = sp.x + ss.width as i32 - aw;
        x = x.clamp(lo.min(hi), lo.max(hi));
        y = y.max(sp.y + pad);
    }
    let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
}

#[tauri::command]
fn get_alert(state: tauri::State<'_, AppState>) -> Option<AlertPayload> {
    state
        .alert
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Show the in-app alert bubble (created lazily; creation must stay async).
#[tauri::command]
async fn show_alert(
    app: tauri::AppHandle,
    title: String,
    body: String,
    level: String,
    value: Option<String>,
    note: Option<String>,
) -> Result<(), String> {
    let payload = AlertPayload {
        title: title.chars().take(120).collect(),
        body: body.chars().take(240).collect(),
        level: if level == "crit" {
            "crit".into()
        } else {
            "warn".into()
        },
        value: value.unwrap_or_default().chars().take(24).collect(),
        note: note.unwrap_or_default().chars().take(24).collect(),
    };
    let zh = {
        let st = app.state::<AppState>();
        let s = st.settings.lock().unwrap_or_else(|e| e.into_inner());
        zh_ui(&s)
    };
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        {
            let st = app.state::<AppState>();
            *st.alert.lock().unwrap_or_else(|e| e.into_inner()) = Some(payload.clone());
        }
        if let Some(w) = app.get_webview_window("alert") {
            position_alert(&app, &w);
            let _ = w.show();
            let _ = app.emit_to("alert", "alert", &payload);
            return Ok(());
        }
        let w = tauri::WebviewWindowBuilder::new(
            &app,
            "alert",
            tauri::WebviewUrl::App("alert.html".into()),
        )
        .title(if zh {
            "MonitorBar 提醒"
        } else {
            "MonitorBar Alert"
        })
        .inner_size(330.0, 82.0)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .focused(false)
        .visible(false)
        .maximizable(false)
        .minimizable(false)
        .build()
        .map_err(|e| e.to_string())?;
        winutil::configure_window(&w);
        position_alert(&app, &w);
        // give the webview one beat before the first show: showing immediately
        // after build can be swallowed on some systems
        std::thread::sleep(std::time::Duration::from_millis(120));
        let _ = w.show();
        position_alert(&app, &w);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn close_alert_window(app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("alert") {
        let _ = w.hide();
    }
}

#[tauri::command]
fn open_panel_from_alert(app: tauri::AppHandle) {
    {
        let st = app.state::<AppState>();
        st.user_hidden.store(false, Ordering::Relaxed);
    }
    if let Some(w) = app.get_webview_window(WINDOW_LABEL) {
        let _ = w.show();
        apply_saved_alpha(&app);
    }
    let _ = app.emit_to(WINDOW_LABEL, "open-panel", ());
    if let Some(w) = app.get_webview_window("alert") {
        let _ = w.hide();
    }
}

/// Open an http(s) URL in the default browser (used by the update notice).
#[tauri::command]
fn open_external(url: String) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let u = url.trim();
    if !(u.starts_with("https://") || u.starts_with("http://")) || u.len() > 2048 {
        return Err("url not allowed".into());
    }
    let op: Vec<u16> = "open\0".encode_utf16().collect();
    let file: Vec<u16> = u.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
    Ok(())
}

#[tauri::command]
fn app_version(app: tauri::AppHandle) -> String {
    app.package_info().version.to_string()
}

// ---------- updates ----------

const UPDATE_CHECK_INTERVAL_MS: u64 = 24 * 60 * 60 * 1000;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// An NSIS install keeps `uninstall.exe` next to the app; a portable copy does
/// not. Used to keep automatic installation away from portable builds.
fn is_portable() -> bool {
    static PORTABLE: OnceLock<bool> = OnceLock::new();
    *PORTABLE.get_or_init(|| {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("uninstall.exe").is_file()))
            .map(|installed| !installed)
            .unwrap_or(false)
    })
}

fn update_error_text(e: &tauri_plugin_updater::Error) -> String {
    use tauri_plugin_updater::Error as E;
    match e {
        E::Reqwest(err) if err.is_timeout() => "更新检查超时".into(),
        E::Reqwest(err) if err.is_connect() => "无法连接更新服务器".into(),
        E::EmptyEndpoints => "未配置更新地址".into(),
        E::InsecureTransportProtocol => "更新地址必须使用 HTTPS".into(),
        E::ReleaseNotFound => "更新服务器返回的内容无效".into(),
        E::TargetNotFound(_) | E::TargetsNotFound(_) => "当前平台没有可用的更新包".into(),
        E::Minisign(_) | E::Base64(_) | E::SignatureUtf8(_) | E::SignedVersionMismatch { .. } => {
            "更新包签名校验失败".into()
        }
        _ => e.to_string(),
    }
}

fn record_update_attempt(app: &tauri::AppHandle) {
    let st = app.state::<AppState>();
    let snapshot = {
        let mut s = st.settings.lock().unwrap_or_else(|e| e.into_inner());
        s.last_update_check = now_ms();
        s.clone()
    };
    save_settings(&snapshot);
}

/// Check the configured updater endpoint, keep a found update pending and
/// return its user-facing metadata. Records the attempt time for throttling.
async fn fetch_update(
    app: &tauri::AppHandle,
    updates: &UpdateState,
) -> Result<Option<UpdateInfo>, String> {
    if updates.checking.swap(true, Ordering::SeqCst) {
        return Err("正在检查更新，请稍候".into());
    }
    let handle = app.clone();
    let updater = app
        .updater_builder()
        .on_before_exit(move || flush_state(&handle))
        .build()
        .map_err(|e| update_error_text(&e));
    let result = match updater {
        Ok(updater) => updater.check().await.map_err(|e| update_error_text(&e)),
        Err(e) => Err(e),
    };
    updates.checking.store(false, Ordering::SeqCst);
    record_update_attempt(app);
    match result {
        Ok(Some(update)) => {
            let info = UpdateInfo {
                version: update.version.clone(),
                current_version: update.current_version.clone(),
                notes: update
                    .body
                    .as_ref()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty()),
                portable: is_portable(),
            };
            *updates.pending.lock().unwrap_or_else(|e| e.into_inner()) = Some(update);
            Ok(Some(info))
        }
        Ok(None) => {
            *updates.pending.lock().unwrap_or_else(|e| e.into_inner()) = None;
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

/// Manual update check (Settings → Check for updates).
#[tauri::command]
async fn check_update(
    app: tauri::AppHandle,
    updates: tauri::State<'_, UpdateState>,
) -> Result<Option<UpdateInfo>, String> {
    fetch_update(&app, &updates).await
}

/// Silent startup/periodic check. Throttled to once per 24 h and skipped when
/// the user turned automatic checks off. Returns an update when one is found.
#[tauri::command]
async fn auto_check_update(
    app: tauri::AppHandle,
    updates: tauri::State<'_, UpdateState>,
) -> Result<Option<UpdateInfo>, String> {
    let (enabled, last) = {
        let st = app.state::<AppState>();
        let s = st.settings.lock().unwrap_or_else(|e| e.into_inner());
        (s.auto_check_update, s.last_update_check)
    };
    if !enabled {
        return Ok(None);
    }
    let now = now_ms();
    let due = last == 0 || last > now || now.saturating_sub(last) >= UPDATE_CHECK_INTERVAL_MS;
    if !due {
        return Ok(None);
    }
    fetch_update(&app, &updates).await
}

#[tauri::command]
fn is_portable_build() -> bool {
    is_portable()
}

/// Download, verify and install the pending update. On Windows the installer
/// runs in passive mode and restarts MonitorBar after replacing it; the plugin
/// exits this process before the command returns.
#[tauri::command]
async fn install_update(
    app: tauri::AppHandle,
    updates: tauri::State<'_, UpdateState>,
) -> Result<(), String> {
    if is_portable() {
        return Err("绿色版请手动下载新版本".into());
    }
    if updates.installing.swap(true, Ordering::SeqCst) {
        return Err("正在安装更新".into());
    }
    let pending = updates
        .pending
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    let update = match pending {
        Some(update) => update,
        None => match fetch_update(&app, &updates).await {
            Ok(Some(_)) => {
                let again = updates
                    .pending
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .take();
                match again {
                    Some(update) => update,
                    None => {
                        updates.installing.store(false, Ordering::SeqCst);
                        return Err("当前已是最新版本".into());
                    }
                }
            }
            Ok(None) => {
                updates.installing.store(false, Ordering::SeqCst);
                return Err("当前已是最新版本".into());
            }
            Err(e) => {
                updates.installing.store(false, Ordering::SeqCst);
                return Err(e);
            }
        },
    };

    let _ = app.emit_to(
        WINDOW_LABEL,
        "update-progress",
        UpdateProgress {
            phase: "downloading",
            downloaded: 0,
            total: None,
            percent: Some(0),
        },
    );
    let progress_app = app.clone();
    let install_app = app.clone();
    let mut downloaded: u64 = 0;
    let result = update
        .download_and_install(
            move |chunk_len, content_len| {
                downloaded = downloaded.saturating_add(chunk_len as u64);
                let percent = content_len
                    .filter(|t| *t > 0)
                    .map(|t| (downloaded.min(t).saturating_mul(100) / t).min(100) as u8);
                let _ = progress_app.emit_to(
                    WINDOW_LABEL,
                    "update-progress",
                    UpdateProgress {
                        phase: "downloading",
                        downloaded,
                        total: content_len,
                        percent,
                    },
                );
            },
            move || {
                let _ = install_app.emit_to(
                    WINDOW_LABEL,
                    "update-progress",
                    UpdateProgress {
                        phase: "installing",
                        downloaded: 0,
                        total: None,
                        percent: Some(100),
                    },
                );
            },
        )
        .await;
    match result {
        Ok(()) => {
            flush_state(&app);
            app.restart();
        }
        Err(e) => {
            updates.installing.store(false, Ordering::SeqCst);
            Err(update_error_text(&e))
        }
    }
}

#[tauri::command]
fn copy_text(text: String) -> Result<(), String> {
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
    };
    const CF_UNICODETEXT: u32 = 13;
    if text.len() > 4096 {
        return Err("too long".into());
    }
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err("打开剪贴板失败".into());
        }
        EmptyClipboard();
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = wide.len() * 2;
        let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if hmem.is_null() {
            CloseClipboard();
            return Err("内存分配失败".into());
        }
        let ptr = GlobalLock(hmem) as *mut u16;
        if ptr.is_null() {
            CloseClipboard();
            return Err("锁定内存失败".into());
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        GlobalUnlock(hmem);
        SetClipboardData(CF_UNICODETEXT, hmem as HANDLE);
        CloseClipboard();
    }
    Ok(())
}

#[tauri::command]
async fn close_procs_window(app: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(w) = app.get_webview_window("procs") {
            if let Ok(p) = w.outer_position() {
                let st = app.state::<AppState>();
                let mut s = st.settings.lock().unwrap_or_else(|e| e.into_inner());
                s.procs_pos = Some([p.x, p.y]);
                let snapshot = s.clone();
                drop(s);
                save_settings(&snapshot);
            }
            let _ = w.close();
        }
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn list_processes(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<monitor::ProcFull>, String> {
    let procs = state.procs.clone();
    let gpu = state.proc_gpu.clone();
    match tauri::async_runtime::spawn_blocking(move || monitor::list_all_processes(&procs, &gpu))
        .await
    {
        Ok(list) => Ok(list),
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command]
fn get_history(state: tauri::State<'_, AppState>) -> Vec<history::HistSample> {
    state
        .history
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .samples
        .clone()
}

fn is_protected_name(name: &str) -> bool {
    const PROTECTED: [&str; 11] = [
        "system",
        "registry",
        "smss",
        "csrss",
        "wininit",
        "services",
        "lsass",
        "winlogon",
        "explorer",
        "dwm",
        "fontdrvhost",
    ];
    let lower = name.to_lowercase();
    PROTECTED.contains(&lower.trim_end_matches(".exe"))
}

fn terminate_pid(pid: u32) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ACCESS_DENIED};
    use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if handle.is_null() {
            let code = GetLastError();
            return if code == ERROR_ACCESS_DENIED {
                Err("拒绝访问：该进程需要管理员权限才能结束".into())
            } else {
                Err(format!("无法打开进程（错误码 {code}）"))
            };
        }
        let ok = TerminateProcess(handle, 1);
        CloseHandle(handle);
        if ok == 0 {
            Err("结束进程失败（可能权限不足）".into())
        } else {
            Ok(())
        }
    }
}

/// Terminate a process. Refuses to kill our own process and critical system
/// processes; reports access-denied (needs admin) as a readable error.
#[tauri::command]
fn kill_process(state: tauri::State<'_, AppState>, pid: u32) -> Result<(), String> {
    if pid == std::process::id() {
        return Err("不能结束 MonitorBar 自身".into());
    }
    let name = {
        let sys = state.procs.lock().unwrap_or_else(|e| e.into_inner());
        sys.processes()
            .get(&sysinfo::Pid::from_u32(pid))
            .map(|p| p.name().to_string_lossy().to_string())
            .unwrap_or_default()
    };
    if name.is_empty() {
        return Err("进程不存在或已退出".into());
    }
    if is_protected_name(&name) {
        return Err(format!(
            "{} 是系统关键进程，已阻止",
            name.trim_end_matches(".exe")
        ));
    }
    terminate_pid(pid)
}

/// PID -> direct children, from a ToolHelp snapshot.
fn children_map() -> std::collections::HashMap<u32, Vec<u32>> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    let mut map = std::collections::HashMap::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap == INVALID_HANDLE_VALUE {
            return map;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut e) != 0 {
            loop {
                map.entry(e.th32ParentProcessID)
                    .or_insert_with(Vec::new)
                    .push(e.th32ProcessID);
                if Process32NextW(snap, &mut e) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    map
}

/// End a process together with every descendant (children first).
#[tauri::command]
fn kill_process_tree(state: tauri::State<'_, AppState>, pid: u32) -> Result<u32, String> {
    if pid == 0 || pid == std::process::id() {
        return Err("不能结束 MonitorBar 自身".into());
    }
    let map = children_map();
    let mut order = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut stack = vec![pid];
    while let Some(p) = stack.pop() {
        if !seen.insert(p) {
            continue;
        }
        order.push(p);
        if let Some(cs) = map.get(&p) {
            stack.extend(cs.iter().copied());
        }
    }
    if order.contains(&std::process::id()) {
        return Err("进程树包含 MonitorBar 自身，已阻止".into());
    }
    // refresh names once for the protection check
    let names: Vec<(u32, String)> = {
        let mut sys = state.procs.lock().unwrap_or_else(|e| e.into_inner());
        sys.refresh_processes(ProcessesToUpdate::All, true);
        order
            .iter()
            .filter_map(|p| {
                sys.processes()
                    .get(&sysinfo::Pid::from_u32(*p))
                    .map(|x| (*p, x.name().to_string_lossy().to_string()))
            })
            .collect()
    };
    for (p, n) in &names {
        if is_protected_name(n) {
            return Err(format!(
                "{}（PID {}）是系统关键进程，已取消整组操作",
                n.trim_end_matches(".exe"),
                p
            ));
        }
    }
    let mut killed = 0u32;
    let mut failed = 0u32;
    for p in order.iter().rev() {
        if *p == std::process::id() {
            continue;
        }
        match terminate_pid(*p) {
            Ok(()) => killed += 1,
            Err(_) => failed += 1,
        }
    }
    if killed == 0 {
        return Err("未能结束任何进程（可能需要管理员权限）".into());
    }
    if failed > 0 {
        log(&format!(
            "kill tree {pid}: {killed} killed, {failed} failed"
        ));
    }
    Ok(killed)
}

fn priority_name(pid: u32) -> String {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        GetPriorityClass, OpenProcess, ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS,
        HIGH_PRIORITY_CLASS, IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS,
        PROCESS_QUERY_LIMITED_INFORMATION, REALTIME_PRIORITY_CLASS,
    };
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return String::new();
        }
        let class = GetPriorityClass(h);
        CloseHandle(h);
        match class {
            IDLE_PRIORITY_CLASS => "idle",
            BELOW_NORMAL_PRIORITY_CLASS => "below",
            NORMAL_PRIORITY_CLASS => "normal",
            ABOVE_NORMAL_PRIORITY_CLASS => "above",
            HIGH_PRIORITY_CLASS => "high",
            REALTIME_PRIORITY_CLASS => "realtime",
            _ => "",
        }
        .to_string()
    }
}

#[tauri::command]
fn set_process_priority(pid: u32, level: String) -> Result<(), String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, SetPriorityClass, ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS,
        HIGH_PRIORITY_CLASS, IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, PROCESS_SET_INFORMATION,
    };
    if pid == 0 || pid == std::process::id() {
        return Err("不能修改 MonitorBar 自身的优先级".into());
    }
    let class = match level.as_str() {
        "idle" => IDLE_PRIORITY_CLASS,
        "below" => BELOW_NORMAL_PRIORITY_CLASS,
        "normal" => NORMAL_PRIORITY_CLASS,
        "above" => ABOVE_NORMAL_PRIORITY_CLASS,
        "high" => HIGH_PRIORITY_CLASS,
        _ => return Err("未知的优先级".into()),
    };
    unsafe {
        let h = OpenProcess(PROCESS_SET_INFORMATION, 0, pid);
        if h.is_null() {
            return Err("无法打开进程（可能需要管理员权限）".into());
        }
        let ok = SetPriorityClass(h, class);
        CloseHandle(h);
        if ok == 0 {
            Err("设置优先级失败（可能权限不足）".into())
        } else {
            Ok(())
        }
    }
}

unsafe fn ver_query(buf: *const u8, sub: &str) -> Option<(*const u16, u32)> {
    use windows_sys::Win32::Storage::FileSystem::VerQueryValueW;
    let subw: Vec<u16> = sub.encode_utf16().chain(std::iter::once(0)).collect();
    let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    let mut len: u32 = 0;
    if VerQueryValueW(buf as *const _, subw.as_ptr(), &mut ptr, &mut len) == 0 || ptr.is_null() {
        return None;
    }
    Some((ptr as *const u16, len))
}

unsafe fn ver_string(buf: *const u8, sub: &str) -> String {
    let Some((p, _)) = ver_query(buf, sub) else {
        return String::new();
    };
    let mut n = 0usize;
    while n < 256 && *p.add(n) != 0 {
        n += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
        .trim()
        .chars()
        .take(160)
        .collect()
}

/// Company name and file version from the executable's version resource.
fn version_info(exe: &str) -> (String, String) {
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW};
    if exe.is_empty() {
        return (String::new(), String::new());
    }
    let path: Vec<u16> = exe.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let size = GetFileVersionInfoSizeW(path.as_ptr(), std::ptr::null_mut());
        if size == 0 || size > 4 * 1024 * 1024 {
            return (String::new(), String::new());
        }
        let mut buf = vec![0u8; size as usize];
        if GetFileVersionInfoW(path.as_ptr(), 0, size, buf.as_mut_ptr() as *mut _) == 0 {
            return (String::new(), String::new());
        }
        let mut lang = 0x0409u16;
        let mut cp = 0x04b0u16;
        if let Some((p, len)) = ver_query(buf.as_ptr(), "\\VarFileInfo\\Translation") {
            if len >= 4 {
                lang = *p;
                cp = *p.add(1);
            }
        }
        let mut publisher = String::new();
        let mut version = String::new();
        for (l, c) in [(lang, cp), (0x0409, 0x04b0), (0x0804, 0x04b0)] {
            let base = format!("\\StringFileInfo\\{l:04x}{c:04x}");
            if publisher.is_empty() {
                publisher = ver_string(buf.as_ptr(), &format!("{base}\\CompanyName"));
            }
            if version.is_empty() {
                version = ver_string(buf.as_ptr(), &format!("{base}\\FileVersion"));
                if version.is_empty() {
                    version = ver_string(buf.as_ptr(), &format!("{base}\\ProductVersion"));
                }
            }
            if !publisher.is_empty() && !version.is_empty() {
                break;
            }
        }
        (publisher, version)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProcDetail {
    priority: String,
    publisher: String,
    version: String,
}

#[tauri::command]
fn get_process_detail(state: tauri::State<'_, AppState>, pid: u32) -> ProcDetail {
    let exe = {
        let sys = state.procs.lock().unwrap_or_else(|e| e.into_inner());
        sys.processes()
            .get(&sysinfo::Pid::from_u32(pid))
            .and_then(|p| p.exe().map(|x| x.to_string_lossy().to_string()))
            .unwrap_or_default()
    };
    let (publisher, version) = version_info(&exe);
    ProcDetail {
        priority: priority_name(pid),
        publisher,
        version,
    }
}

#[tauri::command]
async fn get_processes(state: tauri::State<'_, AppState>) -> Result<monitor::Procs, String> {
    let procs = state.procs.clone();
    match tauri::async_runtime::spawn_blocking(move || monitor::collect_processes(&procs)).await {
        Ok(p) => Ok(p),
        Err(e) => Err(e.to_string()),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HostInfo {
    hostname: String,
    os: String,
}

#[tauri::command]
fn get_host() -> HostInfo {
    HostInfo {
        hostname: std::env::var("COMPUTERNAME").unwrap_or_default(),
        os: format!(
            "{} {}",
            System::name().unwrap_or_default(),
            System::os_version().unwrap_or_default()
        )
        .trim()
        .to_string(),
    }
}

#[tauri::command]
fn get_autostart(app: tauri::AppHandle) -> bool {
    autostart_enabled(&app)
}

#[tauri::command]
fn set_autostart(app: tauri::AppHandle, enable: bool) -> Result<(), String> {
    let al = app.autolaunch();
    if enable {
        al.enable().map_err(|e| e.to_string())
    } else {
        al.disable().map_err(|e| e.to_string())
    }
}

#[tauri::command]
fn popup_menu(app: tauri::AppHandle) -> Result<(), String> {
    let s = {
        let st = app.state::<AppState>();
        let guard = st.settings.lock().unwrap_or_else(|e| e.into_inner());
        guard.clone()
    };
    let win = app
        .get_webview_window(WINDOW_LABEL)
        .ok_or("window missing")?;
    let menu = tray_menu(&app, &s).map_err(|e| e.to_string())?;
    win.popup_menu(&menu).map_err(|e| e.to_string())
}

#[tauri::command]
fn is_focused(app: tauri::AppHandle) -> bool {
    app.get_webview_window(WINDOW_LABEL)
        .and_then(|w| w.is_focused().ok())
        .unwrap_or(false)
}

/// Restrict the window's input region to the panel strip (top, full width up to
/// `top_h`) plus the pill rectangle. Transparent areas become click-through to
/// the taskbar underneath. Safe now that backgrounds are fully opaque (with
/// semi-transparent pixels the region used to break WebView2 composition).
#[tauri::command]
fn set_hit_region(app: tauri::AppHandle, top_h: f64, bar: [f64; 4]) {
    use windows_sys::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, DeleteObject, SetWindowRgn, RGN_OR,
    };
    let Some(win) = app.get_webview_window(WINDOW_LABEL) else {
        return;
    };
    let Ok(h) = win.hwnd() else { return };
    let Ok(sz) = win.outer_size() else { return };
    let scale = win.scale_factor().unwrap_or(1.0);
    let th = (top_h * scale).round() as i32;
    let bx1 = (bar[0] * scale).round() as i32;
    let by1 = (bar[1] * scale).round() as i32;
    let bx2 = (bar[2] * scale).round() as i32;
    let by2 = (bar[3] * scale).round() as i32;
    if top_h < 0.0 {
        unsafe {
            windows_sys::Win32::Graphics::Gdi::SetWindowRgn(h.0, std::ptr::null_mut(), 1);
        }
        return;
    }
    unsafe {
        let region = if th > 1 {
            CreateRectRgn(0, 0, sz.width as i32, th)
        } else {
            CreateRectRgn(0, 0, 1, 1)
        };
        if region.is_null() {
            return;
        }
        if bx2 > bx1 && by2 > by1 {
            let br = CreateRectRgn(bx1, by1, bx2, by2);
            if !br.is_null() {
                CombineRgn(region, region, br, RGN_OR);
                DeleteObject(br as _);
            }
        }
        SetWindowRgn(h.0, region as _, 1);
        // ownership of the region is transferred to the window
    }
}

#[tauri::command]
fn fg_is_taskbar_like() -> bool {
    winutil::foreground_is_taskbar_like()
}

/// Open the LibreHardwareMonitor releases page (only this URL is allowed).
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://github.com/LibreHardwareMonitor/") {
        return Err("url not allowed".into());
    }
    std::process::Command::new("cmd")
        .args(["/c", "start", "", &url])
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Non-loopback interface names, for the network source picker.
#[tauri::command]
fn get_net_interfaces() -> Vec<String> {
    let nets = sysinfo::Networks::new_with_refreshed_list();
    let mut names: Vec<String> = nets
        .keys()
        .filter(|n| {
            let ln = n.to_lowercase();
            !(ln.contains("loopback")
                || ln.contains("isatap")
                || ln.contains("vethernet")
                || ln.contains("wsl")
                || ln.contains("hyper-v")
                || ln.contains("vmware")
                || ln.contains("virtualbox")
                || ln.contains("vbox")
                || ln.contains("tap-")
                || ln.contains("wintun")
                || ln.contains("ndis")
                || ln.contains("npcap")
                || ln.contains("filter driver")
                || ln.contains("bluetooth"))
        })
        .cloned()
        .collect();
    names.sort();
    names
}

#[tauri::command]
fn reset_position_cmd(app: tauri::AppHandle) {
    reset_position(&app);
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    flush_state(&app);
    app.exit(0);
}

// ---------- entry ----------

pub fn run() {
    migrate_legacy_appdata();
    log("=== MonitorBar starting ===");
    let settings = load_settings();
    let shared = Arc::new(monitor::Shared::new());
    let state = AppState {
        settings: Mutex::new(settings.clone()),
        shared: shared.clone(),
        procs: Arc::new(Mutex::new(System::new())),
        proc_gpu: Arc::new(Mutex::new(monitor::GpuProbe::new())),
        history: Mutex::new(history::History::load()),
        alert: Mutex::new(None),
        ready: AtomicBool::new(false),
        user_hidden: AtomicBool::new(false),
        panel_open: AtomicBool::new(false),
        glass_on: AtomicBool::new(false),
        taskbar_reload: AtomicBool::new(false),
        last_bar_h: AtomicU32::new(56),
        last_bar_w: AtomicU32::new(300),
        last_win_w: AtomicU32::new(300),
        program_pos: AtomicU64::new(0),
        dirty: AtomicU64::new(0),
        tray: Mutex::new(None),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(win) = app.get_webview_window(WINDOW_LABEL) {
                // an explicit second launch means the user wants to see the bar
                app.state::<AppState>()
                    .user_hidden
                    .store(false, Ordering::Relaxed);
                let _ = win.show();
                apply_saved_alpha(app);
            }
            log("second instance blocked");
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(state)
        .manage(UpdateState::default())
        .invoke_handler(tauri::generate_handler![
            ready,
            get_settings,
            set_settings,
            set_win_alpha,
            app_version,
            check_update,
            auto_check_update,
            install_update,
            is_portable_build,
            get_alert,
            show_alert,
            close_alert_window,
            open_panel_from_alert,
            open_external,
            fit,
            get_processes,
            list_processes,
            kill_process,
            kill_process_tree,
            set_process_priority,
            get_process_detail,
            get_history,
            drag_bar_to,
            end_bar_drag,
            set_bar_align,
            open_procs_window,
            close_procs_window,
            copy_text,
            get_host,
            get_autostart,
            set_autostart,
            popup_menu,
            is_focused,
            fg_is_taskbar_like,
            open_url,
            get_net_interfaces,
            set_hit_region,
            reset_position_cmd,
            quit_app
        ])
        .on_menu_event(|app, event| handle_menu(app, event.id().as_ref()))
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                if window.label() == WINDOW_LABEL {
                    // the pill is a tray-style window: closing it hides it
                    api.prevent_close();
                    let _ = window.hide();
                    window
                        .app_handle()
                        .state::<AppState>()
                        .user_hidden
                        .store(true, Ordering::Relaxed);
                } else if window.label() == "procs" {
                    // the process manager is a real window; let it close, but
                    // persist its last position first
                    if let Some(app) = window.app_handle().try_state::<AppState>() {
                        let snapshot = {
                            let mut s = app.settings.lock().unwrap_or_else(|e| e.into_inner());
                            if let Ok(p) = window.outer_position() {
                                s.procs_pos = Some([p.x, p.y]);
                            }
                            s.clone()
                        };
                        save_settings(&snapshot);
                    }
                    // no prevent_close: Tauri destroys the webview and the next
                    // open_procs_window builds a fresh one
                }
                // alert window: allow the close as well
            }
            WindowEvent::Moved(pos) => {
                if let Some(app) = window
                    .app_handle()
                    .try_state::<AppState>()
                    .filter(|_| window.label() == "procs")
                {
                    if let Ok(mut s) = app.settings.lock() {
                        s.procs_pos = Some([pos.x, pos.y]);
                    }
                }
            }
            _ => {}
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            let win =
                tauri::WebviewWindowBuilder::new(app, WINDOW_LABEL, tauri::WebviewUrl::default())
                    .title("MonitorBar")
                    .decorations(false)
                    .transparent(true)
                    .always_on_top(true)
                    .skip_taskbar(true)
                    .resizable(false)
                    .shadow(false)
                    .visible(false)
                    .focused(false)
                    .maximizable(false)
                    .minimizable(false)
                    .inner_size(660.0, 56.0)
                    .build()?;
            log("window created");
            winutil::configure_window(&win);

            // appbar thread must exist before the first layout so the registration
            // message is queued ahead of the position update
            appbar::spawn(handle.clone());

            {
                let st = app.state::<AppState>();
                let s = st
                    .settings
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone();
                let _ = win.set_ignore_cursor_events(s.click_through);
                winutil::apply_glass(&win, false);
                winutil::set_window_alpha(&win, s.win_alpha);
                winutil::apply_bounds(&win, 660.0, 56.0, false, &s);
            }

            build_tray(&handle, &settings)?;
            hotkey::spawn(handle.clone());
            monitor::start_all(handle.clone(), shared);
            side::spawn(handle.clone());

            // safety: if the frontend never becomes ready, show the window anyway
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(2500));
                let st = handle.state::<AppState>();
                if !st.ready.load(Ordering::Relaxed) {
                    if let Some(w) = handle.get_webview_window(WINDOW_LABEL) {
                        let _ = w.show();
                        log("safety show after timeout");
                        apply_saved_alpha(&handle);
                    }
                }
            });

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("MonitorBar failed to run");
}
