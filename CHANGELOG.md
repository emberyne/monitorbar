# Changelog

[English](CHANGELOG.md) | [简体中文](CHANGELOG.zh-CN.md)

Notable changes in each release. Versions follow [Semantic Versioning](https://semver.org/).

> Versions v1.0–v1.6 were internal development builds before the public release and were not published separately.

## v1.8.0 (2026-12-31)
- Automatic updates for installer builds: MonitorBar checks GitHub Releases shortly after startup (at most once every 24 hours, can be disabled in Settings), shows an update banner/indicator, downloads the signed NSIS package, verifies its minisign signature, then installs in passive mode and restarts with a download progress bar
- Portable builds check for updates too, but never replace themselves in place; the action opens the Releases page
- New Settings → Version & updates panel: current version and edition, automatic-check toggle, manual check, release notes, progress and error states; the old user-supplied update manifest URL was removed
- Release pipeline now signs updater artifacts and publishes `latest.json` alongside the installer, portable executable and `SHA256SUMS.txt`; setup and key handling are documented in `docs/UPDATING.md`
- Users on v1.7.0 need one manual update to v1.8.0; automatic updates apply from v1.8.0 onward

## v1.7.0 (2026-12-30)
- Initial public open-source release (MIT OR Apache-2.0)
- Moved the application identifier to an owner-controlled namespace; on first launch, settings and 24-hour history are migrated from the legacy `%APPDATA%\com.monitorbar.app` folder (the old folder is kept as a backup)
- New icons: 16/24/32 px ICO frames drop the glow, thicken the line and simplify the pulse; dedicated transparent tray icons (light and dark variants) follow the Windows taskbar theme automatically
- Community and release readiness: CODE_OF_CONDUCT, README badges and clean screenshots, SHA-256 checksums in releases
