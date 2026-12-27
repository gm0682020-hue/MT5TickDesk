# `.mtdplug` Packaging, GitHub URL Installer & Atomic Updates

**English** · [فارسی](./PLUGIN_PACKAGING_AND_UPDATES.fa.md)

## `.mtdplug` Archive Format

A `.mtdplug` file is a standard ZIP archive containing:
- `manifest.json` (`apiVersion: "2.1"`, `license: "MIT"`, optional `repository`, `icon`, `summary`, `usageGuide`, `variants`, `limits.maxMemoryMb`)
- `index.js` (or `style.css` only for CSS-only theme plugins)
- `README.md`, `README.fa.md`, `LICENSE`
- `assets/icon.svg` (or `.png`)
- Optional `widget.html`, `style.css`, `mt5tickdesk-plugin.json`

Build all 15 official packages:
```bash
node scripts/release-artifacts.mjs pack-plugins dist-assets/mtdplug
```
*(Legacy PowerShell helper `.\scripts\pack-plugins.ps1` is also available; `scripts/pack-plugins.sh` has been replaced by `scripts/release-artifacts.mjs`.)*

## `mt5tickdesk-plugin.json` Descriptor Schema

```json
{
  "schemaVersion": 1,
  "id": "my-plugin",
  "name": "My Plugin",
  "version": "1.0.0",
  "apiVersion": "2.1",
  "minAppVersion": "3.0.0",
  "description": "What this plugin does.",
  "license": "MIT",
  "repository": "https://github.com/owner/repo/tree/main/plugin",
  "readme": "README.md",
  "icon": "assets/icon.svg",
  "packageUrl": "https://github.com/owner/repo/releases/download/v1.0.0/my-plugin-1.0.0.mtdplug",
  "sha256": "<64-hex-sha256>"
}
```

## Official Ed25519 Signed Releases vs. Community URL Installs
- **Official releases (`registry.json` + `.mtdplug`):** Signed with **Ed25519** (`registry.json.sig` and `<plugin>-<ver>.mtdplug.sig`) and verified against the embedded public key in `src-tauri/tauri.conf.json` before extraction.
- **Third-party GitHub URL installs:** Verified via 64-hex `SHA-256` + real archive `manifest.json` inspection and explicit user approval for any newly requested permissions.

## Transactional Atomic Update State Machine (Offline-Proof & Self-Cleaning)

```mermaid
stateDiagram-v2
  [*] --> CheckRemote
  CheckRemote --> DownloadPart: HTTPS URL validated
  DownloadPart --> AbortClean: network drops / timeout
  AbortClean: Delete .staging/*.part\nOld plugin stays 100% live!
  DownloadPart --> Verify: complete
  Verify --> AbortClean: SHA-256 / zip-slip / 20MB / manifest fail
  Verify --> SwapToRollback: valid
  SwapToRollback: Move plugins/<id> -> .rollback/<id>-<old>\nKeep plugin-storage/<id> untouched!
  SwapToRollback --> HealthProbe: move staged -> plugins/<id>
  HealthProbe --> CommitClean: activation PASS
  CommitClean: DELETE .rollback/<id>-<old>!\n(Zero leftover old files)
  HealthProbe --> AutoRollback: activation FAIL / crash
  AutoRollback: Restore .rollback -> plugins/<id>\nEmit ERROR Event Trace span
```

Startup crash recovery automatically cleans stale `.staging/` directories and restores orphaned `.rollback/` entries after power loss.
