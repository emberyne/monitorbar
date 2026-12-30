# Changelog

[English](CHANGELOG.md) | [简体中文](CHANGELOG.zh-CN.md)

Notable changes in each release. Versions follow [Semantic Versioning](https://semver.org/).

## v1.7.0 (2026-12-30)
- Initial public open-source release (MIT OR Apache-2.0)
- Moved the application identifier to an owner-controlled namespace; on first launch, settings and 24-hour history are migrated from the legacy `%APPDATA%\com.monitorbar.app` folder (the old folder is kept as a backup)
- New icons: 16/24/32 px ICO frames drop the glow, thicken the line and simplify the pulse; dedicated transparent tray icons (light and dark variants) follow the Windows taskbar theme automatically
- Community and release readiness: CODE_OF_CONDUCT, README badges and clean screenshots, SHA-256 checksums in releases

## v1.6.1 (2026-12-11)
- Smoother display-mode switching: window size and position are applied in a single atomic `SetWindowPos`, removing the intermediate frame where the window resized at the old position and then jumped
- Fixed a bounce after registering the bottom strip as an AppBar: Windows shifted the window up by one strip height about 0.5 s after the work area shrank, and it was only corrected about 1 s later. A window subclass now vetoes that move in `WM_WINDOWPOSCHANGING`
- The AppBar thread now wakes on a 50 ms timeout instead of polling every 400 ms; switching to taskbar/side no longer pre-lays out with the old size; the side drawer moves to the screen edge immediately
- Fixed panel width slack for the bottom strip; auto-grow now applies only in taskbar mode and no longer fights the AppBar for width

## v1.6.0 (2026-12-11)
- UI localization: Simplified Chinese / English, follows the Windows display language by default and can be switched under Settings → Language; the tray menu, process manager, alert bubble and installer follow the same setting
- Tray menu gained “Settings…” to open the settings page directly
- Layout polish: the bottom-strip panel is now a full-width dashboard (no large empty transparent area); the side drawer adapts to the actual window width; network rates show ↓/↑ directions
- Open-source preparation: MIT OR Apache-2.0 dual license, English README, CONTRIBUTING/SECURITY, Issue/PR templates, CI/Release workflows, signing notes, architecture docs

## v1.5.0 (2026-12-09)
- Disk I/O monitoring: the panel disk card shows system read/write throughput (per-volume cumulative counter deltas); new “Disk I/O” pill item (read↓/write↑)
- Per-process disk read/write in the process manager remains available (Ctrl+Alt+P → sort by Disk) to locate I/O-heavy processes such as AI IDEs

## v1.4.3 (2026-12-09)
- The taskbar pill can be dragged left/right in taskbar mode: it moves along the selected taskbar, clamps to the taskbar and persists its position; dragging and click-to-open no longer conflict; the pill stays in place while the panel is open; the left/center/right buttons in Settings restore automatic placement

## v1.4.2 (2026-11-20)
- Formal installer: NSIS wizard (Simplified Chinese, per-user install, Start Menu / desktop shortcuts, Apps & Features uninstall entry) replacing zip + install.cmd; upgrades close the old process automatically
- Main binary renamed to MonitorBar.exe; portable zip naming updated; install/uninstall scripts hardened (wait for process exit, retry cleanup on uninstall)
- New “transparent taskbar support” toggle (taskbar mode): fully rounded pill corners for TranslucentTB / Windhawk and similar transparent taskbars

## v1.4.1 (2026-11-12)
- Fixed closing the process manager marking the main pill as user-hidden (broke tray show/hide and fullscreen restore): close behavior is now per-window; the process window really closes and remembers its position
- Fixed the pill disappearing when the selected secondary taskbar is gone (monitor unplugged, taskbar only on the primary display): it falls back to the primary taskbar and returns when the secondary one comes back
- Update check moved to a background thread so network timeouts never freeze the UI
- Saving settings preserves the process-window position maintained by the backend instead of overwriting it with a stale frontend copy
- The panel no longer hides with an auto-hiding taskbar while it is open
- Process window: resets CPU/disk smoothing on PID reuse, no more absurd uptime for unknown start times, truncation notice when the process list is capped; main panel TOP6 removes colored load bars for a restrained table style
- Flush the current history minute and window position on exit; the install script validates writes and reports missing exe / unwritable directory clearly

## v1.4.0 (2026-11-11)
- 24-hour history: one sample per minute written to `history.json` (kept for 24 h, survives restarts); trend view adds 1 h / 24 h ranges; gaps from sleep/shutdown are shown as breaks; works even on the first day with partial data
- Process manager enhancements: end process tree (children first, system-critical processes protected), priority adjustment, per-process disk read/write, GPU engine usage (PDH), start time / uptime / publisher / file version / full path
- Process manager visual redesign: removed inline colored load bars, zebra stripes and permanently visible buttons; restrained table layout, hover actions and detail panel

## v1.3.0 (2026-11-11)
- Taskbar pill supports primary/secondary taskbars: Settings → Taskbar monitor; secondary taskbars anchor via `Shell_SecondaryTrayWnd`; panel, position self-heal, auto-hide and fullscreen handling adapt accordingly (requires “Show my taskbar on all displays” in Windows)

## v1.2.1 (2026-11-11)
- Fixed the pill window getting stuck at a narrow width and clipping its left content: `fit()` measures the natural content width and grows back when content widens
- Install: an existing “start with Windows” entry migrates to the installed copy; uninstall removes the shortcut and the autostart entry (configuration is kept)
- Install/uninstall launch lines use `pushd` + relative paths to avoid `start` failing with 0x80070057 in some environments
- Uninstall directory cleanup uses a temporary cmd script (no hidden PowerShell) to avoid security tools blocking hidden PowerShell

## v1.2.0 (2026-11-11)
- Custom accent color: a color picker derives CPU / memory / GPU and chart colors; synced to the process window
- History trends: smoothed curves, hover crosshair with value/time tooltip and alert threshold dashed lines
- Alert history: recent alerts card (persisted, up to 50 entries) with a clear button; 1-hour mute and fullscreen mute
- Global hotkeys: Ctrl+Alt+B toggles the panel, Ctrl+Alt+P opens the process manager
- The installer registers an Apps & Features uninstall entry

## v1.1.6 (2026-11-10)
- Side drawer hot zone limited to the target screen; 600 ms collapse delay; pre-release documentation cleanup

## v1.1.5 (2026-11-10)
- Side drawer collapse now uses window region clipping (SetWindowRgn): no stutter and no more occasional failure to collapse
- Multi-monitor: the window never slides onto the neighboring screen

## v1.1.4 (2026-11-10)
- Side drawer same-width detail view, height limit and scrolling; instant snap when changing edge or monitor

## v1.1.3 (2026-11-10)
- Bottom strip AppBar anchor and panel-close jump fixes; side drawer detail view uses the same width; the mode was renamed to “Taskbar dock”
- The main window keeps fixed anchors in all three modes; only the process manager window can be dragged

## v1.1.2 (2026-11-10)
- Temperature card bar and even layout; disk free-space units

## v1.1.1 (2026-11-10)
- Alert bubble redesign: neutral background, thin outline, current value/threshold and no decorative strip

## v1.1.0 (2026-11-10)
- Threshold alerts, history trends, update check; uninstall entry and version 1.1.0

## v1.0.0
- First release: taskbar dock pill, detail panel, process manager, themes and opacity
