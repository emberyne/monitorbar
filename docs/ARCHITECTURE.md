# Architecture

MonitorBar is a Windows-only Tauri v2 app: a Rust backend samples system
metrics and owns window placement, while a vanilla HTML/CSS/JS frontend renders
the pill, panel, process manager and alert bubble.

## Layers

| Layer | Files | Responsibility |
|---|---|---|
| App shell | `src-tauri/src/lib.rs` | windows, tray, global state, settings persistence, commands, window lifecycle |
| Sampling | `monitor.rs` | sysinfo / NVML / WMI / LHM / disk I/O; pushes `Metrics` events |
| History | `history.rs` | one sample per minute, 24 h retention, JSON persistence |
| Window placement | `taskbar.rs`, `appbar.rs`, `side.rs`, `winutil.rs` | taskbar anchoring, AppBar strip, side drawer, work area/fullscreen |
| Platform helpers | `hotkey.rs` | global hotkeys |
| Updates | `lib.rs`, `tauri-plugin-updater` | signed GitHub Release checks, download/install (installer builds); see [UPDATING.md](UPDATING.md) |
| Frontend | `ui/` | pill/panel/trends, process manager, alert bubble, settings |
| i18n | `ui/i18n.js` | Chinese-source → English dictionary; static DOM walk + `t()` |
| Packaging | `packaging/`, `tools/package.ps1` | green zip scripts; NSIS is configured in `tauri.conf.json` |

## Data flow

1. `monitor::spawn_tick` samples every `interval_ms` and emits a `metrics` event
   (only while the window is visible); `history` is recorded every tick
   regardless of visibility.
2. The frontend (`onMetrics`) updates the pill, panel cards, trends, alerts and
   the 24 h live buffer.
3. Settings are owned by the backend (`AppState.settings`) and persisted to
   `%APPDATA%\io.github.emberyne.monitorbar\config.json`. Every change goes through
   `set_settings` → `apply_and_save`, which validates, repositions if needed,
   rebuilds localized tray menus, and emits a `settings` event. Builds up to
   1.6.x used `%APPDATA%\com.monitorbar.app`; `migrate_legacy_appdata` copies
   `config.json` and `history.json` once on first launch and leaves the old
   folder as a backup.
4. Windows that need live metrics (process manager) call commands on demand;
   they do not share the sampling thread.
5. Updates: the frontend asks `auto_check_update` shortly after startup and
   every six hours; the backend throttles actual GitHub `latest.json` requests
   to 24 hours, keeps a found `Update` in `UpdateState`, emits
   `update-progress` events during download, and installs only that pending
   update via `install_update`. Installer builds run the NSIS installer in
   passive mode and restart; portable builds (no `uninstall.exe` beside the
   binary) only link to Releases. Signing and release steps are in
   [UPDATING.md](UPDATING.md).

## Extension points

- **New metric**: add fields to the payload structs in `monitor.rs`, fill them in
  `tick_once`, then add a UI card/section and (optionally) a `history` field.
  Keep new history fields `Option<T>` with serde defaults so old files load.
- **New settings**: add a field with `#[serde(default)]`, sanitize it in
  `set_settings`, and add the UI control. Never break old `config.json` files.
- **New display mode**: add a module for placement (like `appbar.rs`), branch in
  `winutil::apply_bounds`, and add the mode name to validation and the tray
  menu. Keep the mode guard pattern (ignore stale AppBar updates).
- **New language**: extend `ui/i18n.js` with a dictionary keyed by the Chinese
  source strings; static text is translated by the DOM walker, dynamic strings
  by `t()`. Also add the language to `Settings.language` validation and the
  tray labels in `lib.rs`.
- **New platform**: the sampling and history layers are mostly portable; the
  window integration is Windows-specific and would need a separate placement
  backend.

## Stability / accuracy notes

- `tools/verify-accuracy.mjs` compares CPU/memory with Windows counters on a
  debug build (CDP).
- Process disk I/O is a delta of per-process cumulative counters; rates are
  smoothed in the UI. Volume I/O uses cumulative volume counters sampled every
  tick with a private baseline (sysinfo's own delta resets when the disk list is
  rebuilt).
- Disk reads may be served from the Windows page cache and appear low; writes
  may be delayed by write-back caching. These are device-level counters.
- GPU metrics come from NVML (NVIDIA); per-process GPU usage comes from PDH
  `GPU Engine` counters (first sample primes the rate).
- Window placement is self-healing: taskbar anchoring is re-checked every tick;
  the taskbar monitor falls back to the primary taskbar if the selected
  secondary disappears.
- Mode switches are one atomic `SetWindowPos` (size + position) through
  `winutil::set_rect`; the frontend's `fit()` owns the geometry after the mode
  classes change. The docked strip registers an AppBar, and Windows may shift
  the window one strip height up about 0.5 s after the work area shrinks; a
  window subclass (`winutil::bottom_guard_proc`) vetoes any move that breaks the
  reserved bottom edge. AppBar messages are handled on a 50 ms timeout.
- The tray icon is theme-aware: `tray-dark-bg.png` (light glyph) is used on a
  dark taskbar and `tray-light-bg.png` (dark glyph) on a light taskbar, swapped
  when `HKCU\...\Themes\Personalize\SystemUsesLightTheme` changes. The ICO
  frames for 16/24/32 px are simplified separately from the 48 px+ artwork
  (`tools/gen-icon.ps1`).
