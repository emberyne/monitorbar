# Code signing

MonitorBar is currently distributed without an Authenticode certificate.
Windows SmartScreen may warn on first run (`More info → Run anyway`), and some
antivirus products are more suspicious of new unsigned binaries. Signing is not
required to build or use the app, but it materially improves trust and adoption.

> The in-app updater uses a separate **minisign** key to verify update packages
> (`plugins.updater.pubkey`). That key is already configured and is unrelated to
> Authenticode signing; see [UPDATING.md](UPDATING.md) for key storage and
> release steps. Authenticode signing below is the next trust improvement, not
> a prerequisite for automatic updates.

This document lists the practical options for an open-source project. Always
check the current requirements and pricing on the vendor's website; the terms
change.

## Option A — SignPath Foundation (recommended for OSS)

SignPath provides a free code-signing service for open-source projects. It signs
artifacts inside their HSM from CI; you do not buy or store a certificate.

Prerequisites:

- A public repository with an OSI-approved license (this project: MIT OR
  Apache-2.0).
- Signing performed from CI, not by uploading arbitrary binaries.
- A project application accepted by SignPath (manual review).

Setup outline:

1. Apply at <https://signpath.org/> with the repository, license, maintainers and
   the artifacts to sign (`MonitorBar.exe` and the NSIS setup).
2. Create a SignPath project + signing policy for the repository.
3. Add repository secrets: `SIGNPATH_API_TOKEN`, `SIGNPATH_ORGANIZATION_ID`,
   `SIGNPATH_PROJECT_SLUG`, `SIGNPATH_POLICY_SLUG`.
4. Add a signing step after the Tauri build, for example:

```yaml
      - name: Sign artifacts with SignPath
        if: ${{ env.SIGNPATH_API_TOKEN != '' }}
        uses: signpath/github-action-submit-signing-request@v1
        with:
          api-token: ${{ secrets.SIGNPATH_API_TOKEN }}
          organization-id: ${{ secrets.SIGNPATH_ORGANIZATION_ID }}
          project-slug: ${{ secrets.SIGNPATH_PROJECT_SLUG }}
          signing-policy-slug: ${{ secrets.SIGNPATH_POLICY_SLUG }}
          artifact-configuration-slug: monitorbar
          github-artifact-id: ${{ steps.upload-unsigned.outputs.artifact-id }}
          wait-for-completion: true
          output-artifact-directory: signed/
```

5. Verify locally with:

```powershell
Get-AuthenticodeSignature .\MonitorBar.exe
signtool verify /pa /v .\MonitorBar.exe
```

The signature is issued through SignPath Foundation, not in your personal or
company name. SmartScreen reputation still builds over time.

## Option B — Certum Open Source Code Signing

Certum (Asseco Data Systems) offers a free code-signing certificate for
open-source projects. Expect identity verification (possibly translated or
notarized documents), a hardware token or their cloud signing service, and
international shipping/communication. This takes longer than SignPath but the
certificate is issued to the project/developer identity.

## Option C — Microsoft Store

If the app is packaged as MSIX and published to the Microsoft Store, Microsoft
signs the package; you do not need your own certificate. There is a one-time
developer-account fee, plus Store review and update cadence. Tauri can produce
MSIX with additional tooling.

## Option D — Azure Trusted Signing

A managed signing service billed monthly, with identity validation and
region/eligibility restrictions. It is cheaper than a traditional OV/EV
certificate but may not be available to individuals in every country.

## What not to do

- Do not commit certificates, private keys, tokens or signing passwords.
- Self-signed certificates and GPG signatures are useful for integrity checks
  but do not satisfy Windows SmartScreen.
- Do not buy an OV/EV certificate for a free hobby project unless you are
  moving to commercial distribution; the annual cost and hardware-token
  logistics are hard to justify.

## Until signed

- Publish SHA-256 checksums with every release.
- Keep the "unsigned build" note in the README and release notes.
- Point users to `More info → Run anyway` on the SmartScreen prompt.
