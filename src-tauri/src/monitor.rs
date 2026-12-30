use std::{
    collections::HashMap,
    io::{Read, Write},
    net::TcpStream,
    sync::{Arc, Condvar, Mutex, RwLock},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use sysinfo::{DiskRefreshKind, Disks, Networks, ProcessesToUpdate, System};
use tauri::{Emitter, Manager};

use crate::{log, taskbar, winutil, AppState, WINDOW_LABEL};

// ---------- payload types (camelCase for the frontend) ----------

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct CpuM {
    pub usage: f32,
    pub cores: Vec<f32>,
    pub freq_mhz: u64,
    pub name: String,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct MemM {
    pub used: u64,
    pub total: u64,
    pub usage: f32,
    pub swap_used: u64,
    pub swap_total: u64,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct GpuM {
    pub name: String,
    pub usage: u32,
    pub mem_used: u64,
    pub mem_total: u64,
    pub temp: Option<u32>,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct TempsM {
    pub cpu: Option<f32>,
    pub gpu: Option<f32>,
    pub source: String,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct NetM {
    pub down_bps: f64,
    pub up_bps: f64,
    pub total_down: u64,
    pub total_up: u64,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct DiskM {
    pub mount: String,
    pub used: u64,
    pub total: u64,
    pub usage: f32,
    /// bytes per second read/written (delta of the volume's cumulative counters)
    pub read_bps: f64,
    pub write_bps: f64,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct BattM {
    pub percent: f32,
    pub charging: bool,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Metrics {
    pub cpu: CpuM,
    pub memory: MemM,
    pub gpu: Option<GpuM>,
    pub temps: Option<TempsM>,
    pub net: NetM,
    pub disks: Vec<DiskM>,
    pub battery: Option<BattM>,
    pub uptime_secs: u64,
    /// a fullscreen app currently owns the foreground monitor
    pub fullscreen: bool,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Proc {
    pub name: String,
    pub cpu: f32,
    pub mem: u64,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProcFull {
    pub pid: u32,
    pub ppid: u32,
    pub name: String,
    pub cpu: f32,
    pub mem: u64,
    /// epoch seconds
    pub start_time: u64,
    pub exe: String,
    /// cumulative bytes read since process start
    pub disk_read: u64,
    /// cumulative bytes written since process start
    pub disk_written: u64,
    /// GPU engine utilisation in percent (sum over engines, capped at 100)
    pub gpu: f32,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Procs {
    pub by_cpu: Vec<Proc>,
    pub by_mem: Vec<Proc>,
}

// ---------- kick-able ticker ----------

pub struct Shared {
    pub gpu: RwLock<Option<GpuM>>,
    pub temps: RwLock<TempsM>,
    kick: (Mutex<bool>, Condvar),
}

impl Shared {
    pub fn new() -> Self {
        Self {
            gpu: RwLock::new(None),
            temps: RwLock::new(TempsM::default()),
            kick: (Mutex::new(false), Condvar::new()),
        }
    }

    /// Sleep up to `max`; returns early when kicked.
    pub fn wait(&self, max: Duration) {
        let (m, cv) = &self.kick;
        let g = m.lock().unwrap();
        if *g {
            let mut g = g;
            *g = false;
            return;
        }
        let (mut g2, t) = cv.wait_timeout(g, max).unwrap();
        if !t.timed_out() {
            *g2 = false;
        }
    }

    pub fn kick(&self) {
        let (m, cv) = &self.kick;
        let mut g = m.lock().unwrap();
        *g = true;
        cv.notify_all();
    }
}

pub fn start_all(app: tauri::AppHandle, shared: Arc<Shared>) {
    spawn_tick(app, shared.clone());
    spawn_gpu(shared.clone());
    spawn_temp(shared);
}

// ---------- main sampling thread ----------

struct Collector {
    sys: System,
    nets: Networks,
    disks: Disks,
    disks_at: Instant,
    /// cumulative volume I/O totals from the previous sample, keyed by mount
    prev_disk_io: HashMap<String, (u64, u64)>,
    disk_io_at: Instant,
    prev_net: Option<(Instant, u64, u64)>,
    tooltip_n: u32,
}

fn net_totals(nets: &Networks, preferred: Option<&str>) -> (u64, u64) {
    if let Some(want) = preferred {
        for (name, data) in nets {
            if name == want {
                return (data.total_received(), data.total_transmitted());
            }
        }
        let wl = want.to_lowercase();
        for (name, data) in nets {
            if name.to_lowercase() == wl {
                return (data.total_received(), data.total_transmitted());
            }
        }
    }
    // Only count physical adapters: virtual ones (WSL/Hyper-V/VMware/VPN tunnels)
    // are bridged through the physical NIC, so summing both double-counts.
    let mut tr = 0u64;
    let mut tt = 0u64;
    let mut physical = 0u32;
    let mut all = 0u64;
    let mut all_t = 0u64;
    for (name, data) in nets {
        let ln = name.to_lowercase();
        if ln.contains("loopback") || ln.contains("isatap") || ln.contains("teredo") {
            continue;
        }
        all += data.total_received();
        all_t += data.total_transmitted();
        let virtual_like = ln.contains("vethernet")
            || ln.contains("wsl")
            || ln.contains("hyper-v")
            || ln.contains("vmware")
            || ln.contains("virtualbox")
            || ln.contains("vbox")
            || ln.contains("tap-")
            || ln.contains("wintun")
            || ln.contains("wireguard")
            || ln.contains("tailscale")
            || ln.contains("zerotier")
            || ln.contains("bluetooth")
            || ln.contains("ndis")
            || ln.contains("npcap")
            || ln.contains("filter driver")
            || ln.contains("lightweight filter");
        if !virtual_like {
            physical += 1;
            tr += data.total_received();
            tt += data.total_transmitted();
        }
    }
    if physical == 0 {
        (all, all_t) // fallback: no physical adapter found -> count everything
    } else {
        (tr, tt)
    }
}

fn tick_once(col: &mut Collector, app: &tauri::AppHandle, shared: &Shared) {
    let now = Instant::now();
    let s = {
        let st = app.state::<AppState>();
        let guard = st.settings.lock().unwrap_or_else(|e| e.into_inner());
        guard.clone()
    };

    col.sys.refresh_cpu_all();
    col.sys.refresh_memory();
    col.nets.refresh(true);

    let (tr, tt) = net_totals(&col.nets, s.net_iface.as_deref());
    let (down, up) = match col.prev_net {
        None => (0.0, 0.0),
        Some((t, pr, pt)) => {
            let dt = now.duration_since(t).as_secs_f64().max(0.05);
            (
                tr.saturating_sub(pr) as f64 / dt,
                tt.saturating_sub(pt) as f64 / dt,
            )
        }
    };
    col.prev_net = Some((now, tr, tt));

    if col.disks_at.elapsed() >= Duration::from_secs(5) {
        // full re-enumeration (hotplug, sizes, I/O baseline) every 5 s
        col.disks = Disks::new_with_refreshed_list();
        col.disks_at = now;
    } else {
        // cheap I/O-only refresh on the existing volume objects every tick
        for d in col.disks.list_mut() {
            d.refresh_specifics(DiskRefreshKind::nothing().with_io_usage());
        }
    }
    let io_now = Instant::now();
    let io_dt = io_now.duration_since(col.disk_io_at).as_secs_f64().max(0.2);
    col.disk_io_at = io_now;
    let mut disks = Vec::new();
    let mut seen_mounts: Vec<String> = Vec::new();
    for d in col.disks.list() {
        let mp = d.mount_point().to_string_lossy().to_string();
        let b = mp.as_bytes();
        if b.len() < 2 || b[1] != b':' || d.is_removable() || d.total_space() == 0 {
            continue;
        }
        let total = d.total_space();
        let free = d.available_space();
        let mount: String = mp.chars().take(2).collect();
        let u = d.usage();
        let (read_bps, write_bps) = match col.prev_disk_io.get(&mount) {
            Some((pr, pw)) => (
                u.total_read_bytes.saturating_sub(*pr) as f64 / io_dt,
                u.total_written_bytes.saturating_sub(*pw) as f64 / io_dt,
            ),
            None => (0.0, 0.0), // first sample: no baseline yet
        };
        col.prev_disk_io
            .insert(mount.clone(), (u.total_read_bytes, u.total_written_bytes));
        seen_mounts.push(mount.clone());
        disks.push(DiskM {
            mount,
            used: total - free,
            total,
            usage: if total > 0 {
                (total - free) as f32 / total as f32 * 100.0
            } else {
                0.0
            },
            read_bps,
            write_bps,
        });
        if disks.len() >= 8 {
            break;
        }
    }
    col.prev_disk_io.retain(|k, _| seen_mounts.contains(k));

    let cpus = col.sys.cpus();
    let cpu = CpuM {
        usage: col.sys.global_cpu_usage(),
        cores: cpus.iter().map(|c| c.cpu_usage()).collect(),
        freq_mhz: cpus.first().map(|c| c.frequency()).unwrap_or(0),
        name: cpus
            .first()
            .map(|c| c.brand().trim().to_string())
            .unwrap_or_default(),
    };
    let total_mem = col.sys.total_memory();
    let used_mem = col.sys.used_memory();
    let memory = MemM {
        used: used_mem,
        total: total_mem,
        usage: if total_mem > 0 {
            used_mem as f32 / total_mem as f32 * 100.0
        } else {
            0.0
        },
        swap_used: col.sys.used_swap(),
        swap_total: col.sys.total_swap(),
    };
    let gpu = shared.gpu.read().ok().and_then(|g| g.clone());
    let mut temps = shared
        .temps
        .read()
        .ok()
        .map(|t| t.clone())
        .unwrap_or_default();
    temps.gpu = gpu.as_ref().and_then(|g| g.temp.map(|v| v as f32));

    let mut metrics = Metrics {
        cpu,
        memory,
        gpu,
        temps: Some(temps),
        net: NetM {
            down_bps: down,
            up_bps: up,
            total_down: tr,
            total_up: tt,
        },
        disks,
        battery: winutil::battery(),
        uptime_secs: System::uptime(),
        fullscreen: false,
    };

    // one row per minute for the persisted 24 h view; the current minute row is
    // overwritten on every tick, so it always holds the freshest reading
    {
        let st = app.state::<AppState>();
        let (tc, tg) = metrics
            .temps
            .as_ref()
            .map(|t| (t.cpu, t.gpu))
            .unwrap_or((None, None));
        let mut h = st.history.lock().unwrap_or_else(|e| e.into_inner());
        let new_minute = h.record(
            Some(metrics.cpu.usage),
            Some(metrics.memory.usage),
            metrics.gpu.as_ref().map(|g| g.usage as f32),
            tc,
            tg,
        );
        if new_minute {
            h.save();
        }
    }

    if let Some(win) = app.get_webview_window(WINDOW_LABEL) {
        let st = app.state::<AppState>();
        let my_hwnd = win.hwnd().ok().map(|h| h.0 as winutil::RawHwnd);
        let fullscreen = winutil::is_fullscreen_foreground(my_hwnd);
        metrics.fullscreen = fullscreen;
        let fs = s.hide_fullscreen && fullscreen;
        let vis = win.is_visible().unwrap_or(true);
        let user_hidden = st.user_hidden.load(std::sync::atomic::Ordering::Relaxed);
        let panel_open = st.panel_open.load(std::sync::atomic::Ordering::Relaxed);
        let taskbar_mode = s.mode() == "taskbar";
        // follow taskbar auto-hide: when the shell hides the taskbar, hide too —
        // but never yank the panel away while the user is interacting with it
        let tray_gone =
            taskbar_mode && !panel_open && !taskbar::taskbar_visible_for(s.taskbar_monitor);
        if (fs || tray_gone) && vis {
            let _ = win.hide();
        } else if !fs && !tray_gone && !vis && !user_hidden {
            let _ = win.show();
            crate::apply_saved_alpha(app);
        }

        // placement self-heal: after resolution / taskbar / DPI changes (or an
        // explorer restart signalled via taskbar_reload) glue the pill back
        let reload = st
            .taskbar_reload
            .swap(false, std::sync::atomic::Ordering::Relaxed);
        if taskbar_mode && (reload || !taskbar::in_taskbar_area(&win, &s)) {
            let _ = taskbar::mount(&win, &s);
        }

        if win.is_visible().unwrap_or(false) && st.ready.load(std::sync::atomic::Ordering::Relaxed)
        {
            let _ = app.emit("metrics", &metrics);
        }
        col.tooltip_n += 1;
        if col.tooltip_n.is_multiple_of(5) {
            if let Some(tray) = app.tray_by_id("tray") {
                let _ = tray.set_tooltip(Some(format!(
                    "MonitorBar  CPU {:.0}%  内存 {:.0}%",
                    metrics.cpu.usage, metrics.memory.usage
                )));
            }
        }
    }
}

fn spawn_tick(app: tauri::AppHandle, shared: Arc<Shared>) {
    std::thread::spawn(move || {
        let mut col = Collector {
            sys: System::new(),
            nets: Networks::new_with_refreshed_list(),
            disks: Disks::new_with_refreshed_list(),
            disks_at: Instant::now(),
            prev_disk_io: HashMap::new(),
            disk_io_at: Instant::now(),
            prev_net: None,
            tooltip_n: 0,
        };
        log("tick thread started");
        loop {
            let interval = {
                let st = app.state::<AppState>();
                let guard = st.settings.lock().unwrap_or_else(|e| e.into_inner());
                guard.interval_ms
            };
            shared.wait(Duration::from_millis(interval.clamp(500, 10000)));
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                tick_once(&mut col, &app, &shared);
            }));
            if let Err(e) = r {
                log(&format!("tick panic: {e:?}"));
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    });
}

// ---------- GPU thread (NVML) ----------

fn spawn_gpu(shared: Arc<Shared>) {
    std::thread::spawn(move || {
        use nvml_wrapper::enum_wrappers::device::TemperatureSensor;
        let nvml = match nvml_wrapper::Nvml::init() {
            Ok(n) => n,
            Err(e) => {
                log(&format!("NVML unavailable (no NVIDIA driver?): {e}"));
                return;
            }
        };
        let dev = match nvml.device_by_index(0) {
            Ok(d) => d,
            Err(e) => {
                log(&format!("NVML device 0 error: {e}"));
                return;
            }
        };
        let name = dev.name().unwrap_or_default();
        log("NVML ready");
        loop {
            let usage = dev.utilization_rates().ok().map(|u| u.gpu).unwrap_or(0);
            let mem = dev.memory_info().ok();
            let temp = dev.temperature(TemperatureSensor::Gpu).ok();
            if let Ok(mut g) = shared.gpu.write() {
                *g = Some(GpuM {
                    name: name.clone(),
                    usage,
                    mem_used: mem.as_ref().map(|m| m.used).unwrap_or(0),
                    mem_total: mem.as_ref().map(|m| m.total).unwrap_or(0),
                    temp,
                });
            }
            std::thread::sleep(Duration::from_millis(1000));
        }
    });
}

// ---------- temperature thread (LibreHardwareMonitor -> WMI thermal zone) ----------

pub fn spawn_temp(shared: Arc<Shared>) {
    std::thread::spawn(move || {
        let mut wmi_conn: Option<wmi::WMIConnection> = None;
        let mut wmi_dead = false;
        let mut lhm_dead_until: Option<Instant> = None;
        loop {
            let mut cpu: Option<f32> = None;
            let mut source = String::new();

            // 1) LibreHardwareMonitor web server, if the user happens to run it
            if lhm_dead_until.is_none_or(|t| Instant::now() >= t) {
                match lhm_cpu_temp() {
                    Some(v) => {
                        cpu = Some(v);
                        source = "LibreHardwareMonitor".into();
                        lhm_dead_until = None;
                    }
                    None => {
                        if lhm_dead_until.is_none() {
                            lhm_dead_until = Some(Instant::now() + Duration::from_secs(60));
                        }
                    }
                }
            }
            // 2) WMI thermal zone performance counters (readable without admin on most systems)
            if cpu.is_none() && !wmi_dead {
                if wmi_conn.is_none() {
                    match init_wmi() {
                        Ok(c) => wmi_conn = Some(c),
                        Err(e) => {
                            log(&format!("WMI unavailable: {e}"));
                            wmi_dead = true;
                        }
                    }
                }
                if let Some(conn) = &wmi_conn {
                    match query_thermal(conn) {
                        Ok(Some(v)) => {
                            cpu = Some(v);
                            source = "ACPI 热区".into();
                        }
                        Ok(None) => {}
                        Err(e) => {
                            log(&format!("WMI thermal query failed: {e}"));
                            wmi_dead = true;
                        }
                    }
                }
            }
            if let Ok(mut t) = shared.temps.write() {
                t.cpu = cpu;
                t.source = source;
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

#[derive(Deserialize)]
struct TzRow {
    #[serde(rename = "HighPrecisionTemperature")]
    hpt: Option<u64>,
    #[serde(rename = "Temperature")]
    temp: Option<u32>,
}

fn init_wmi() -> Result<wmi::WMIConnection, String> {
    let com = wmi::COMLibrary::new().map_err(|e| e.to_string())?;
    wmi::WMIConnection::new(com).map_err(|e| e.to_string())
}

fn query_thermal(conn: &wmi::WMIConnection) -> Result<Option<f32>, String> {
    let rows: Vec<TzRow> = conn
        .raw_query(
            "SELECT Temperature, HighPrecisionTemperature FROM Win32_PerfFormattedData_Counters_ThermalZoneInformation",
        )
        .map_err(|e| e.to_string())?;
    let mut best: Option<f32> = None;
    for r in rows {
        let raw = r.hpt.or(r.temp.map(|t| t as u64));
        if let Some(raw) = raw {
            // value is tenths of Kelvin (some builds report plain Kelvin)
            let c = if raw > 1000 {
                raw as f64 / 10.0 - 273.15
            } else {
                raw as f64 - 273.15
            };
            if (0.0..=110.0).contains(&c) {
                best = Some(match best {
                    Some(b) => b.max(c as f32),
                    None => c as f32,
                });
            }
        }
    }
    Ok(best)
}

fn lhm_cpu_temp() -> Option<f32> {
    let addr = "127.0.0.1:8085".parse().ok()?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(250)).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_millis(600)))
        .ok()?;
    stream
        .write_all(
            b"GET /data.json HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nAccept: application/json\r\n\r\n",
        )
        .ok()?;
    let mut buf = Vec::new();
    let mut limited = stream.take(4_000_000);
    limited.read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);
    let chunked = text
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked");
    let body = text.split("\r\n\r\n").nth(1)?;
    let body = if chunked {
        dechunk(body)?
    } else {
        body.to_string()
    };
    let v: serde_json::Value = serde_json::from_str(&body).ok()?;
    let mut best: Option<(u8, f32)> = None;
    walk_temp(&v, &mut best);
    best.map(|(_, v)| v)
}

fn dechunk(body: &str) -> Option<String> {
    let mut out = String::new();
    let mut rest = body;
    loop {
        let line_end = rest.find("\r\n")?;
        let size =
            usize::from_str_radix(rest[..line_end].trim().split(';').next()?.trim(), 16).ok()?;
        if size == 0 {
            return Some(out);
        }
        rest = &rest[line_end + 2..];
        if rest.len() < size {
            return None;
        }
        out.push_str(&rest[..size]);
        rest = &rest[size..];
        if rest.starts_with("\r\n") {
            rest = &rest[2..];
        }
    }
}

fn walk_temp(node: &serde_json::Value, best: &mut Option<(u8, f32)>) {
    if node.get("SensorType").and_then(|x| x.as_str()) == Some("Temperature") {
        if let Some(val) = node.get("Value").and_then(|x| x.as_f64()) {
            let name = node
                .get("Text")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_lowercase();
            let prio: u8 =
                if name.contains("package") || name.contains("tctl") || name.contains("tdie") {
                    3
                } else if name.starts_with("cpu") {
                    2
                } else if name.contains("core") {
                    1
                } else {
                    0
                };
            if prio > 0 && best.is_none_or(|(p, _)| prio >= p) {
                *best = Some((prio, val as f32));
            }
        }
    }
    if let Some(children) = node.get("Children").and_then(|x| x.as_array()) {
        for c in children {
            walk_temp(c, best);
        }
    }
}

// ---------- per-process GPU (PDH "GPU Engine") ----------

/// One PDH query for `\GPU Engine(*)\Utilization Percentage`. The first sample
/// after opening the query only primes the rate counter, the next one carries
/// real values, so this object is kept alive across process-manager refreshes.
pub struct GpuEngineQuery {
    query: isize,
    counter: isize,
    primed: bool,
}

impl GpuEngineQuery {
    fn new() -> Option<Self> {
        use windows_sys::Win32::System::Performance::{
            PdhAddEnglishCounterW, PdhCloseQuery, PdhOpenQueryW,
        };
        let path: Vec<u16> = "\\GPU Engine(*)\\Utilization Percentage\0"
            .encode_utf16()
            .collect();
        let mut query: isize = 0;
        let mut counter: isize = 0;
        unsafe {
            if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
                log("PDH: open query failed, per-process GPU disabled");
                return None;
            }
            if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) != 0 {
                log("PDH: GPU engine counter unavailable, per-process GPU disabled");
                PdhCloseQuery(query);
                return None;
            }
        }
        Some(Self {
            query,
            counter,
            primed: false,
        })
    }

    fn sample(&mut self) -> HashMap<u32, f32> {
        use windows_sys::Win32::System::Performance::{
            PdhCollectQueryData, PdhGetFormattedCounterArrayW, PDH_CSTATUS_VALID_DATA,
            PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_MORE_DATA,
        };
        let mut out: HashMap<u32, f32> = HashMap::new();
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return out;
            }
            if !self.primed {
                self.primed = true;
                return out;
            }
            let mut size: u32 = 0;
            let mut count: u32 = 0;
            let rc = PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                std::ptr::null_mut(),
            );
            if rc != PDH_MORE_DATA || size == 0 {
                return out;
            }
            // keep the item buffer 8-byte aligned
            let words =
                (size as usize + std::mem::size_of::<u64>() - 1) / std::mem::size_of::<u64>();
            let mut buf = vec![0u64; words];
            let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            let rc = PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                items,
            );
            if rc != 0 {
                return out;
            }
            for i in 0..count as usize {
                let item = &*items.add(i);
                if item.FmtValue.CStatus != PDH_CSTATUS_VALID_DATA {
                    continue;
                }
                let value = item.FmtValue.Anonymous.doubleValue;
                if !value.is_finite() || value <= 0.0 {
                    continue;
                }
                let Some(name) = wide_str(item.szName) else {
                    continue;
                };
                // instance names look like pid_1234_luid_0x..._eng_0_engtype_3D
                let Some(pid) = name.split('_').nth(1).and_then(|s| s.parse::<u32>().ok()) else {
                    continue;
                };
                if pid == 0 {
                    continue;
                }
                let slot = out.entry(pid).or_insert(0.0f32);
                *slot = (*slot + value as f32).min(100.0);
            }
        }
        out
    }
}

impl Drop for GpuEngineQuery {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::System::Performance::PdhCloseQuery(self.query);
        }
    }
}

fn wide_str(p: *const u16) -> Option<String> {
    if p.is_null() {
        return None;
    }
    let mut len = 0usize;
    unsafe {
        while len < 512 && *p.add(len) != 0 {
            len += 1;
        }
        if len == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, len)))
    }
}

/// Lazily-initialised holder for the PDH query. A failed init is not retried
/// on every refresh (the counters can be unavailable on some systems).
#[derive(Default)]
pub struct GpuProbe {
    query: Option<GpuEngineQuery>,
    tried: bool,
}

impl GpuProbe {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn sample(&mut self) -> HashMap<u32, f32> {
        if !self.tried {
            self.tried = true;
            self.query = GpuEngineQuery::new();
        }
        match self.query.as_mut() {
            Some(q) => q.sample(),
            None => HashMap::new(),
        }
    }
}

// ---------- top processes (on demand, only while the panel is open) ----------

/// Full process list for the process manager view.
pub fn list_all_processes(procs: &Arc<Mutex<System>>, gpu: &Mutex<GpuProbe>) -> Vec<ProcFull> {
    let gpu_map = gpu.lock().unwrap_or_else(|e| e.into_inner()).sample();
    let mut sys = procs.lock().unwrap_or_else(|e| e.into_inner());
    sys.refresh_processes(ProcessesToUpdate::All, true);
    let mut list: Vec<ProcFull> = sys
        .processes()
        .iter()
        .map(|(pid, p)| {
            let n = p.name().to_string_lossy().to_string();
            let du = p.disk_usage();
            ProcFull {
                pid: pid.as_u32(),
                ppid: p.parent().map(|x| x.as_u32()).unwrap_or(0),
                name: n.strip_suffix(".exe").unwrap_or(&n).to_string(),
                cpu: p.cpu_usage(),
                mem: p.memory(),
                start_time: p.start_time(),
                exe: p
                    .exe()
                    .map(|x| x.to_string_lossy().to_string())
                    .unwrap_or_default(),
                disk_read: du.total_read_bytes,
                disk_written: du.total_written_bytes,
                gpu: gpu_map.get(&pid.as_u32()).copied().unwrap_or(0.0),
            }
        })
        .filter(|p| !p.name.is_empty() && p.pid != 0)
        .collect();
    list.sort_by(|a, b| {
        b.cpu
            .partial_cmp(&a.cpu)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    list
}

pub fn collect_processes(procs: &Arc<Mutex<System>>) -> Procs {
    let mut sys = procs.lock().unwrap_or_else(|e| e.into_inner());
    sys.refresh_processes(ProcessesToUpdate::All, true);
    let mut list: Vec<Proc> = sys
        .processes()
        .values()
        .map(|p| {
            let n = p.name().to_string_lossy().to_string();
            Proc {
                name: n.strip_suffix(".exe").unwrap_or(&n).to_string(),
                cpu: p.cpu_usage(),
                mem: p.memory(),
            }
        })
        .filter(|p| !p.name.is_empty())
        .collect();
    list.sort_by(|a, b| {
        b.cpu
            .partial_cmp(&a.cpu)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let by_cpu: Vec<Proc> = list.iter().take(6).cloned().collect();
    list.sort_by_key(|p| std::cmp::Reverse(p.mem));
    let by_mem: Vec<Proc> = list.iter().take(6).cloned().collect();
    Procs { by_cpu, by_mem }
}
