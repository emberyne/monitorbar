## Summary

<!-- What problem does this change solve? Link related issues. -->

## Changes

<!-- Bullet points; call out platform-specific code and settings changes. -->

## Testing

- [ ] `cargo check --manifest-path src-tauri/Cargo.toml`
- [ ] `node --check ui/app.js && node --check ui/procs.js && node --check ui/alert.js`
- [ ] Manually tested the affected display mode(s): taskbar / bottom / side
- [ ] Settings changes remain backward compatible (old `config.json` loads)

## Screenshots / recordings

<!-- For UI changes, include before/after images. Remove personal information. -->

## Checklist

- [ ] No build artifacts, local config/history, API keys or personal paths
- [ ] No telemetry or unrequested network access added
- [ ] Strings are ready for localization (short, no hard-coded prose where avoidable)
