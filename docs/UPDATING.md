# Automatic updates

MonitorBar 1.8.0 and later ship an in-app updater built on the official
[`tauri-plugin-updater`](https://v2.tauri.app/plugin/updater/).

- **Installer builds** check GitHub Releases for `latest.json` shortly after
  startup (at most once every 24 hours, configurable in Settings), download the
  signed NSIS installer, verify its minisign signature and run it in passive
  mode. The installer replaces the app and restarts it.
- **Portable builds** can check for updates and report a new version, but they
  never install in place; the button opens the GitHub Releases page instead.

## Signing keys

Two unrelated kinds of signing are involved:

| Purpose | Format | Where it lives |
|---|---|---|
| Update package verification (mandatory) | Tauri/minisign | Public key: `plugins.updater.pubkey` in `src-tauri/tauri.conf.json`. Private key: encrypted file in the maintainer's password manager and the `TAURI_SIGNING_PRIVATE_KEY` GitHub Actions secret. |
| Windows SmartScreen / Authenticode (optional) | Code-signing certificate | Not configured yet; see [SIGNING.md](SIGNING.md). |

The updater key pair is generated once with the Tauri CLI:

```powershell
cargo tauri signer generate -w "$HOME\.tauri\monitorbar.key"
```

Outputs:

- `monitorbar.key` — encrypted private key. **Never commit, paste into notes,
  attach to a release or share it.** Store it in a password manager (KPass) and
  keep an offline backup.
- `monitorbar.key.pub` — public key. Its content is copied verbatim into
  `src-tauri/tauri.conf.json` → `plugins.updater.pubkey`.

GitHub repository secrets required by the release workflow:

- `TAURI_SIGNING_PRIVATE_KEY` — **contents** of `monitorbar.key`
- `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` — the password that encrypts
  `monitorbar.key`

For a local signed build, set the same two environment variables (the key
variable may also point to the file path):

```powershell
$env:TAURI_SIGNING_PRIVATE_KEY = "$HOME\.tauri\monitorbar.key"
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "<password from KPass>"
cd src-tauri
cargo tauri build
```

`createUpdaterArtifacts: true` in `tauri.conf.json` makes the bundler emit
`MonitorBar_<version>_x64-setup.exe` plus a `.sig` file beside it.

### If the private key is lost or compromised

- **Lost**: existing installations cannot verify any future release signed with
  a new key. Generate a new pair, ship one release with the new public key
  (users update manually once), and then resume automatic updates from that
  release onward.
- **Compromised**: immediately rotate to a new pair, publish a release with the
  new public key, revoke the GitHub Actions secret, and remove affected release
  assets. Treat the old key as dead.

## Release flow

1. Bump `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json` to the same
   version, and update both `CHANGELOG.md` and `CHANGELOG.zh-CN.md`.
2. Run the local checks (`cargo fmt --check`, `cargo check`,
   `cargo clippy --all-targets -- -D warnings`, `node --check`).
3. Commit and push `main`.
4. Create and push an annotated tag `vX.Y.Z` with the noreply identity.
5. The **Release** workflow:
   - builds the NSIS installer with `TAURI_SIGNING_PRIVATE_KEY` and produces
     the `.sig` sidecar;
   - uploads the installer, `MonitorBar-vX.Y.Z-portable.exe`, and
     `SHA256SUMS.txt` to a **draft** GitHub Release;
   - generates `latest.json` from `tauri.conf.json`'s version, the `.sig` file,
     the `## vX.Y.Z` section of `CHANGELOG.md`, and the release asset URL, then
     uploads it as `latest.json`.
6. Review the draft Release assets (`setup.exe`, portable, `latest.json`,
   `SHA256SUMS.txt`) and publish it. The updater endpoint is
   `https://github.com/emberyne/monitorbar/releases/latest/download/latest.json`:
   GitHub's `/latest/` only resolves published, non-prerelease releases, so
   drafts are invisible to clients until published.

## Manifest format

The generated `latest.json` follows the static updater format:

```json
{
  "version": "1.8.0",
  "notes": "Release notes from CHANGELOG.md",
  "pub_date": "2026-12-31T00:00:00Z",
  "platforms": {
    "windows-x86_64": {
      "signature": "<contents of MonitorBar_1.8.0_x64-setup.exe.sig>",
      "url": "https://github.com/emberyne/monitorbar/releases/download/v1.8.0/MonitorBar_1.8.0_x64-setup.exe"
    }
  }
}
```

`signature` must be the `.sig` file content, not a URL. `dist/latest.example.json`
shows the shape; release builds always generate the real file in CI.

## Behaviour and safety rules

- Endpoint and download use HTTPS; the update package must verify against the
  bundled public key before it is executed. Verification happens inside the
  updater before the installer is launched; failures abort installation.
- The frontend never receives a URL or a signature it can replace: the backend
  keeps the checked `Update` object in state and installs exactly that object.
- Automatic checks are throttled to once per 24 hours across restarts
  (`last_update_check` in `config.json`) and can be disabled in Settings. Manual
  checks always run.
- Only NSIS **installer** builds auto-install. A build is treated as portable
  when there is no `uninstall.exe` beside the executable; portable builds only
  offer a link to the Releases page.
- The Windows installer runs in **passive** mode (`/P`): a small progress bar
  appears, no wizard interaction is required, and the app restarts after
  installation. State is flushed before the updater exits the process.

## Manual verification

After a release is published, check that:

1. `latest.json` has the expected `version`, a `windows-x86_64` entry, a
   non-empty `signature`, and a `url` pointing at the published installer.
2. `SHA256SUMS.txt` matches the published installer and portable executable.
3. On a test machine with the previous installer build:
   - wait for the update banner (or use Settings → Version & updates → Check);
   - click **Download & install** and watch the progress bar;
   - the passive installer finishes and MonitorBar restarts on the new version.
4. On a portable build, the same check offers **Download** and opens the
   Releases page without replacing the executable.
