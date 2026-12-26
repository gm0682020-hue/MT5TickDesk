# `.mtdplug` Packaging, GitHub URL Installer & Atomic Updates

**English** · [فارسی](./PLUGIN_PACKAGING_AND_UPDATES.fa.md)

## `.mtdplug` Archive Format

A `.mtdplug` file is a standard ZIP archive containing:
- `manifest.json` (`apiVersion: "2.1"`, `license: "MIT"`, optional `repository`, `icon`, `summary`, `usageGuide`, `variants`, `limits.maxMemoryMb`)
- `index.js` (or `theme.css` for CSS-only theme plugins)
- `README.md`, `README.fa.md`, `LICENSE`
- `assets/icon.svg` (or `.png`)
- Optional `widget.html`, `style.css`, `mt5tickdesk-plugin.json`

Build all 13 official packages:
```powershell
.\scripts\pack-plugins.ps1
```
```bash
./scripts/pack-plugins.sh
```

## `mt5tickdesk-plugin.json` Descriptor Schema

```json
{
  "schemaVersion": 1,
  "id": "my-plugin",
  "name": "My Plugin",
  "version": "1.0.0",
  "apiVersion": "2.1",
  "minAppVersion": "2.1.0",
  "description": "What this plugin does.",
  "license": "MIT",
  "repository": "https://github.com/owner/repo/tree/main/plugin",
  "readme": "README.md",
  "icon": "assets/icon.svg",
  "packageUrl": "https://github.com/owner/repo/releases/download/v1.0.0/my-plugin-1.0.0.mtdplug",
  "sha256": "<64-hex-sha256>"
}
```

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
