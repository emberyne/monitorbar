# MonitorBar

[![CI](https://github.com/emberyne/monitorbar/actions/workflows/ci.yml/badge.svg)](https://github.com/emberyne/monitorbar/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)
[![GitHub release](https://img.shields.io/github/v/release/emberyne/monitorbar?display_name=tag)](https://github.com/emberyne/monitorbar/releases)

**Your system, at a glance.** A lightweight Windows 10/11 taskbar system monitor
— CPU, memory, GPU, network, temperature, disk and processes, with 24-hour
history, alerts and a process manager.

Built with **Rust + Tauri v2 + WebView2**. Single executable, no telemetry.

[简体中文](README.zh-CN.md) · [Install](#install) · [Screenshots](#screenshots) · [Changelog](CHANGELOG.md) · [Contributing](#contributing)

![MonitorBar — taskbar dock, bottom dashboard, process manager and side drawer](docs/assets/showcase-en.png)

## Highlights

- **Three placements**
  - Taskbar pill: flush on the taskbar top edge, multi-monitor aware, draggable.
  - Bottom strip: registers as a Windows AppBar, maximized windows never cover it.
  - Side drawer: 12 px edge grip, expands on hover, same-width detail view.
- **Metrics**
  - CPU usage, per-core load, frequency; memory + swap; GPU usage/memory/temp (NVML).
  - Network up/down + session totals; CPU temperature (LHM → ACPI → hidden) and GPU temperature.
  - Disk capacity/free space plus system read/write throughput; battery; clock.
- **24-hour history**: one sample per minute, persisted across restarts;
  1 min / 10 min / 1 h / 24 h trend views with hover readouts and peak markers.
- **Process manager** (`Ctrl+Alt+P`): per-process CPU/memory/disk/GPU, end
  process tree, priority, publisher, start time. Sort by disk to find heavy
  I/O applications such as AI IDEs.
- **Alerts**: CPU / memory / CPU temp / GPU temp / disk free thresholds with
  cooldown, history, one-hour mute and fullscreen quiet mode.
- **Appearance**: dark / light / auto, five accent presets, custom accent,
  whole-window opacity, and a fully-rounded mode for transparent taskbars
  (TranslucentTB, Windhawk). The tray icon follows the light/dark taskbar, and
  the multi-size ICO frames are tuned separately for 16/24/32 px.
- **Localization**: English and Simplified Chinese; follows the Windows display
  language and can be switched in Settings → Language. Tray menus, the process
  manager and the alert bubble follow the same setting.
- **Tray + hotkeys**: show/hide, mode switching, settings, autostart, reset
  position; `Ctrl+Alt+B` toggles the panel.
- **Portable settings**: config, 24-hour history and logs live in
  `%APPDATA%\io.github.emberyne.monitorbar`; single-instance protection.

## Screenshots

<p align="center">
  <img src="docs/assets/panel-en.png" width="720" alt="MonitorBar dashboard with CPU, memory, GPU, network, temperature, disk, top processes and the bottom strip">
</p>

<sub>Screenshots use illustrative sample data.</sub>

## Install

Requirements: **Windows 10/11 x64** and the **WebView2 runtime** (bundled with
Windows 11; Windows 10 may need
[the runtime](https://developer.microsoft.com/microsoft-edge/webview2/)).

- **Installer** (recommended): download `MonitorBar_<version>_x64-setup.exe`
  from [Releases](https://github.com/emberyne/monitorbar/releases). Installs
  per-user, creates Start Menu / desktop shortcuts and an uninstall entry;
  upgrades close the old process automatically.
- **Portable**: run `MonitorBar.exe` (or the `MonitorBar-v<version>-portable.exe`
  release asset) directly. Keep it in a stable folder if you enable autostart.

The executables are currently unsigned, so Windows SmartScreen may warn on
first run: choose **More info → Run anyway**.

## Usage

- Click the pill to open the panel; click elsewhere to close it.
- Drag the pill horizontally to move it along the selected taskbar. The
  alignment buttons in Settings snap it back to left/center/right.
- Right-click the pill or the tray icon for modes, settings and autostart.
- `Ctrl+Alt+B` toggles the panel, `Ctrl+Alt+P` opens the process manager.

## Build

Prerequisites: Rust (MSVC toolchain), WebView2, and `tauri-cli` 2.

```bash
cd src-tauri
cargo tauri build
# NSIS installer: src-tauri/target/release/bundle/nsis/MonitorBar_<ver>_x64-setup.exe
# Portable exe:   src-tauri/target/release/MonitorBar.exe
```

Optional green zip (portable exe + install/uninstall scripts + docs):

```powershell
powershell -ExecutionPolicy Bypass -File tools/package.ps1
# dist/MonitorBar-v<version>-Setup.zip
```

Useful checks:

```bash
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cd src-tauri && cargo check
node --check ui/app.js && node --check ui/procs.js && node --check ui/alert.js
```

Developer checks (formatting, accuracy calibration, CDP helpers) are described
in [CONTRIBUTING.md](CONTRIBUTING.md).

## Architecture

```
src-tauri/src/
  lib.rs        window/tray/commands/settings persistence
  monitor.rs    sampling: sysinfo, NVML, temperature chain, disk I/O, processes
  history.rs    24 h history: one sample per minute, persisted and pruned
  taskbar.rs    taskbar anchoring (topmost, self-heal, secondary taskbar fallback)
  appbar.rs     bottom AppBar registration + TaskbarCreated listener
  side.rs       side drawer: hover zone + region-clipping animation
  hotkey.rs     global hotkeys (Ctrl+Alt+B / Ctrl+Alt+P)
  netcheck.rs   update manifest fetch via WinHTTP
  winutil.rs    work area / fullscreen / battery / window layout
ui/             vanilla HTML/CSS/JS, no frontend build step
packaging/      installer/uninstaller scripts and install notes
tools/          icon generation, packaging, CDP test helpers
```

The UI and metric/history/alert logic are platform-neutral; the window
integration (`taskbar.rs`, `appbar.rs`, `side.rs`, `hotkey.rs`, `winutil.rs`)
is Windows-specific. MonitorBar currently targets Windows only.

## Performance

Measured on a 16-thread laptop at a 1 s refresh interval (release build):

- Average CPU: **0.01%–0.27%**
- Main process: ~66 MB; the WebView2 runtime processes add ~300–400 MB
  (normal for WebView2 apps; shared renderer caches).
- Rendering a frame: < 2 ms; process enumeration runs only while the panel or
  process manager is open.
- History writes ~100 KB once per minute.

## Privacy

MonitorBar has **no telemetry and no analytics**. It accesses the network only
when you configure and trigger an update check; optional temperature readings
may query a local LibreHardwareMonitor web server on `127.0.0.1:8085`.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. Unless you explicitly state otherwise, any contribution
intentionally submitted for inclusion in this project shall be dual-licensed
as above, without any additional terms or conditions.

## Changelog

Release notes live in [CHANGELOG.md](CHANGELOG.md)
([简体中文](CHANGELOG.zh-CN.md)).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) and
[CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md). Bug reports and feature requests are
welcome via GitHub Issues.
