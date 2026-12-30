# Security Policy

## Supported versions

Only the latest release receives security fixes. Please reproduce issues on the
newest version before reporting.

## Reporting a vulnerability

Please do **not** open a public issue for exploitable problems.

Use GitHub's private vulnerability reporting on the repository's **Security**
tab ("Report a vulnerability"). Include:

- MonitorBar version and Windows build
- Installation type (installer / portable) and display mode
- Steps to reproduce and the expected impact
- Relevant log excerpts from `%APPDATA%\io.github.emberyne.monitorbar\monitorbar.log`
  (remove personal paths, hostnames and process names if needed)

Reports are handled on a best-effort basis; you will get an acknowledgement and
a fix or mitigation plan when the report is valid.

## Scope and design notes

- MonitorBar is a local desktop application. It has **no telemetry and no
  analytics**.
- The only network access is an update check against a manifest URL configured
  by the user. The manifest is fetched for display; MonitorBar never
  auto-downloads or executes an update.
- An optional temperature source queries a local LibreHardwareMonitor web
  server at `127.0.0.1:8085`.
- The process manager can terminate processes by design. Critical system
  process names are blocked; actions still require the current user's
  privileges.
- Release binaries are currently **unsigned**. Verify the SHA-256 checksum
  published with each release. Windows SmartScreen may warn on first run.
