# Contributing to MonitorBar

Thanks for helping improve MonitorBar. This project is a Windows-only Tauri v2
application with a vanilla HTML/CSS/JS frontend (no frontend build step).

## Prerequisites

- Windows 10/11 x64
- Rust (MSVC toolchain)
- WebView2 runtime (bundled with Windows 11)
- `tauri-cli` 2 (`cargo install tauri-cli --version "^2"`)
- Node.js 18+ only for syntax checks / CDP helper scripts

## Development

Run these commands from the repository root (after
`git clone https://github.com/emberyne/monitorbar.git`):

```bash
# check Rust formatting
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check

# type-check and lint the backend
cd src-tauri && cargo check && cargo clippy --all-targets && cd ..

# build an optimized app + NSIS installer
cd src-tauri && cargo tauri build && cd ..

# syntax-check the frontend
node --check ui/app.js
node --check ui/procs.js
node --check ui/alert.js
node --check ui/i18n.js
node --check ui/theme.js

# package the portable zip (optional)
powershell -ExecutionPolicy Bypass -File tools/package.ps1
```

For UI work, run a debug build with CDP and use the helper scripts:

```bash
cd src-tauri && cargo build
WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9223 ./target/debug/monitor-bar.exe
node tools/cdp.mjs panel
node tools/verify-accuracy.mjs 9223
```

Other helpers: `tools/modecheck.mjs` (mode-switch timing), `tools/panelcheck.mjs`
(bottom panel geometry), `tools/dragcheck.mjs` (taskbar pill drag), and
`tools/gen-icon.ps1` (regenerates the ICO and theme-aware tray PNGs).

Accuracy calibration: `node tools/verify-accuracy.mjs 9223` compares
MonitorBar's live CPU (5 s average) and memory readings against the Windows
performance counters and exits non-zero when the difference exceeds the
script's tolerance. Run it under steady load; CPU is a sliding average, so
differences during rapid load changes are expected.

## Code guidelines

- Keep the frontend dependency-free: plain HTML/CSS/JS, no framework, no bundler.
- The Rust backend owns window placement, settings persistence and sampling;
  the frontend should not move windows directly.
- Platform-specific code lives in `taskbar.rs`, `appbar.rs`, `side.rs`,
  `hotkey.rs`, `winutil.rs`. Keep cross-platform logic in
  `monitor.rs`, `history.rs` and the UI. Update checks and installation live
  behind the backend commands in `lib.rs`; see [docs/UPDATING.md](docs/UPDATING.md).
- Match the existing style: small focused functions, comments only where the
  reason is not obvious, no dead code.
- Do not add telemetry, analytics, ads or network calls that are not
  user-initiated. The only optional network access is the update check
  (automatic checks can be disabled in Settings).
- Settings must remain backward compatible: new fields need serde defaults so
  old `config.json` files keep loading.

## Localization

The UI ships in English and Simplified Chinese (`ui/i18n.js`). Static text is
translated by the DOM walker from Chinese source strings; dynamic text uses
`tr(key, vars)`. When adding user-visible strings, add the English entry to the
dictionary and keep sentences short enough to translate.

## Pull requests

1. Describe the problem and the approach; link related issues.
2. Include screenshots or a short recording for UI changes.
3. Run `cargo check`, the JS syntax checks, and a quick manual pass on the
   affected display mode (taskbar / bottom / side).
4. Keep commits focused; Chinese or English commit messages are both fine.
5. Do not commit build artifacts, local config/history, API keys or personal
   paths.

## Code of Conduct

This project follows the [Contributor Covenant Code of Conduct](CODE_OF_CONDUCT.md).
By participating you agree to uphold it.

## License

By contributing, you agree that your contribution is dual-licensed under
MIT OR Apache-2.0, matching the project license.
