# MonitorBar

[![CI](https://github.com/emberyne/monitorbar/actions/workflows/ci.yml/badge.svg)](https://github.com/emberyne/monitorbar/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)
[![GitHub release](https://img.shields.io/github/v/release/emberyne/monitorbar?display_name=tag)](https://github.com/emberyne/monitorbar/releases)
![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D4)

**Your system, at a glance.** MonitorBar is a lightweight Windows 10/11 taskbar
system monitor: CPU, memory, GPU, network, temperature, disk and processes,
with 24-hour history and alerts. Built with **Rust + Tauri v2 + WebView2** as a
single executable, with no telemetry.

[简体中文](README.zh-CN.md) · [Install](#installation) · [Screenshots](#screenshots) · [Usage](#usage) · [Changelog](CHANGELOG.md) · [Contributing](#contributing)

![MonitorBar — taskbar dock, bottom dashboard, process manager and side drawer](docs/assets/showcase-en.png)

## Table of Contents

- [Features](#features)
- [Screenshots](#screenshots)
- [Installation](#installation)
- [Usage](#usage)
- [Data and privacy](#data-and-privacy)
- [Building from source](#building-from-source)
- [Architecture](#architecture)
- [Performance](#performance)
- [Notes](#notes)
- [Contributing](#contributing)
- [License](#license)

## Features

- **Three dock modes**
  - **Taskbar dock** — a compact pill flush on the selected taskbar; draggable and multi-monitor aware.
  - **Bottom dashboard** — registers as a Windows AppBar, so maximized windows never cover it.
  - **Side drawer** — a 12 px edge grip that expands on hover and swaps to a same-width detail view.
- **Live metrics** — CPU usage, per-core load and frequency; memory + swap; GPU usage, VRAM and temperature (NVML); network throughput and session totals; CPU/GPU temperature; disk capacity and read/write throughput; battery and clock.
- **24-hour history** — one sample per minute, persisted across restarts; 1 min / 10 min / 1 h / 24 h charts with hover readouts and peak markers.
- **Process manager** (`Ctrl+Alt+P`) — per-process CPU, memory, disk and GPU; end a process or its tree; adjust priority; inspect publisher, version, start time and path.
- **Alerts** — CPU, memory, CPU/GPU temperature and free-disk thresholds with cooldown, alert log, one-hour mute and fullscreen quiet mode.
- **Appearance and localization** — dark / light / auto themes, five accent presets plus custom accent, window opacity, transparent-taskbar mode; English and Simplified Chinese; theme-aware tray icon.
- **Lightweight and private** — native executable, no telemetry or analytics, configuration and history stored locally.

## Screenshots

![MonitorBar live dashboard](docs/assets/dashboard-en.png)

<sub>Captured with illustrative sample data. The collage above shows the taskbar pill, bottom dashboard, process manager and side drawer.</sub>

## Installation

**Requirements:** Windows 10 or 11 (64-bit) and the WebView2 runtime (included
with Windows 11; [download for Windows 10](https://developer.microsoft.com/microsoft-edge/webview2/)).

### Installer (recommended)

Download `MonitorBar_<version>_x64-setup.exe` from
[Releases](https://github.com/emberyne/monitorbar/releases). The installer is
per-user, creates Start Menu and desktop shortcuts, registers an uninstall
entry, and closes a running older version during upgrades.

### Portable

Run `MonitorBar.exe` directly, or use the `MonitorBar-v<version>-portable.exe`
release asset. Keep it in a stable folder if you enable autostart.

> Release builds are currently unsigned, so Windows SmartScreen may warn on
> first run: choose **More info → Run anyway**. SHA-256 checksums are published
> with each release in `SHA256SUMS.txt`.

## Usage

- **Open the panel:** click the pill or strip; click elsewhere to close it.
- **Move the pill:** drag it horizontally in taskbar mode; Settings → Alignment
  snaps it back to left / center / right.
- **Switch modes:** Settings → Display mode, or right-click the pill or tray
  icon.
- **Tray menu:** show/hide, display modes, click-through, hide in fullscreen,
  autostart, process manager, settings, reset position, quit.
- **Hotkeys:** `Ctrl+Alt+B` toggles the panel; `Ctrl+Alt+P` opens the process
  manager.
- **Settings:** language, theme and accent, opacity, visible pill items,
  refresh interval (1 / 2 / 3 s), alert thresholds, network interface and an
  optional update manifest URL.

## Data and privacy

MonitorBar has **no telemetry and no analytics**. It accesses the network only
when you configure and trigger an update check (the manifest is fetched for
display; MonitorBar never downloads or executes an update). Optional CPU
temperature readings may query a local LibreHardwareMonitor server on
`127.0.0.1:8085`.

Settings, history and logs live in:

```text
%APPDATA%\io.github.emberyne.monitorbar\
  config.json     settings
  history.json    24-hour history
  monitorbar.log  diagnostic log
```

Builds up to 1.6.x used `%APPDATA%\com.monitorbar.app`; settings and history
are migrated automatically on first launch and the old folder is kept as a
backup.

## Building from source

Prerequisites: Rust (MSVC toolchain), the WebView2 runtime, and `tauri-cli` 2
(`cargo install tauri-cli --version "^2"`).

```bash
cd src-tauri
cargo tauri build
# NSIS installer: src-tauri/target/release/bundle/nsis/MonitorBar_<version>_x64-setup.exe
# Portable exe:   src-tauri/target/release/MonitorBar.exe
```

Optional portable zip (exe + install/uninstall scripts + docs):

```powershell
powershell -ExecutionPolicy Bypass -File tools/package.ps1
```

Checks:

```bash
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cd src-tauri && cargo check && cargo clippy --all-targets && cd ..
node --check ui/app.js && node --check ui/procs.js && node --check ui/alert.js
```

Development helpers (CDP scripts, accuracy calibration, mode/drag checks) are
documented in [CONTRIBUTING.md](CONTRIBUTING.md).

## Architecture

| Layer | Files | Responsibility |
|---|---|---|
| App shell | `src-tauri/src/lib.rs` | windows, tray, settings, commands, lifecycle |
| Sampling | `monitor.rs` | sysinfo / NVML / WMI / LHM / disk I/O; pushes `Metrics` |
| History | `history.rs` | one sample per minute, 24 h retention, JSON persistence |
| Window placement | `taskbar.rs`, `appbar.rs`, `side.rs`, `winutil.rs` | taskbar anchoring, AppBar strip, side drawer |
| Platform helpers | `hotkey.rs`, `netcheck.rs` | global hotkeys, update-manifest HTTP |
| Frontend | `ui/` | pill/panel/trends, process manager, alerts, settings, i18n |
| Packaging | `packaging/`, `tools/package.ps1` | portable zip; NSIS configured in `tauri.conf.json` |

The sampling and history layers are platform-neutral; window integration is
Windows-specific. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the data
flow and extension points.

## Performance

Measured on a 16-thread laptop at a 1 s refresh interval (release build):

- Average CPU: **0.01%–0.27%**
- Main process: ~66 MB; WebView2 runtime processes add ~300–400 MB (normal for
  WebView2 apps, with shared renderer caches).
- Frame rendering: < 2 ms; process enumeration runs only while the panel or
  process manager is open.
- History writes: ~100 KB once per minute.

## Notes

- CPU temperature prefers LibreHardwareMonitor (when its local web server is
  enabled), then falls back to the ACPI thermal zone, and is hidden if neither
  is available. GPU temperature comes from NVML.
- Taskbar docking uses topmost positioning rather than embedding into the
  taskbar, because the Windows 11 taskbar runs in a privileged window band. It
  is the same approach used by TrafficMonitor and avoids z-order flicker.
- GPU metrics require an NVIDIA GPU; all other metrics are vendor-neutral.

## Contributing

Contributions are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for the
development setup and pull-request guidelines, and
[CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) for community expectations. Please
report security issues privately as described in [SECURITY.md](SECURITY.md).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. Unless you explicitly state otherwise, any contribution
intentionally submitted for inclusion in this project shall be dual-licensed
as above, without any additional terms or conditions.
