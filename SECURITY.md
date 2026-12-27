# Security Policy

## Scope & Controls
- **Zero broker trading access:** `MT5TickDesk.ex5` and `CleanReplayHelper.ex5` contain zero `OrderSend`, `PositionOpen`, `CTrade`, or credential-reading calls.
- **Safe auto-launch (no `install_path.txt`):** Legacy `install_path.txt` in `Common\Files\CleanReplay\` is ignored and deleted by the installer. `EnableAutoLaunch` defaults to `true` and launches **only** the deterministic per-user install path `%LOCALAPPDATA%\MT5TickDesk\cleanreplay.exe` (derived from `TERMINAL_COMMONDATA_PATH`), or an explicit user-supplied `InpAppExePath` checked by `CrIsSafeLocalDesktopExe` (rejects UNC paths, `..` traversal, and filenames other than `cleanreplay.exe`). `ShellExecuteW` runs only when the user enables MT5's `Allow DLL imports` checkbox; keeping it off leaves the Zero-DLL file mailbox fully functional. Note that filename checks alone do not authenticate a user-supplied executable on disk.
- **Plugin sandbox:** QuickJS (`rquickjs`) plugins run with explicit memory (`1..=512 MB`, `32 MB` default under the `1,024 MB` adaptive Memory Governor) and execution (`10..=10000 ms`) caps, zero DOM/shell globals, deny-by-default `net:fetch`, user-consented `fs:ask` file tokens with symlink/reserved-name/ADS checks, declared-service checks (`ctx.provide`), command-ownership checks, 4 MiB `readSlice` cap, bounded plugin log memory (`64 KiB` total / `2 KiB` per line), and max recursion depth (`16`) for `emit`/`applyFilter`.
- **`.mtdplug` & remote update integrity:**
  - Remote GitHub PAT tokens are passed via `curl --config -` (never on the command line), reject `\r`/`\n`/`"`/`\`, and are sent **only** when the parsed HTTPS host is exactly `github.com`, `api.github.com`, or `raw.githubusercontent.com`.
  - Plugin IDs are validated before constructing staging paths.
  - Official app releases and all 15 official `.mtdplug` bundles are signed with **Ed25519** (`registry.json.sig`, `<plugin>.mtdplug.sig`, verified against the embedded public key in `src-tauri/tauri.conf.json`). Third-party remote URL installs require a 64-hex `SHA-256` digest, inspect the real archive `manifest.json` before swapping, and require explicit user approval for any newly requested permissions. Note: for third-party URLs without Ed25519 signatures, a SHA-256 digest fetched from the same URL verifies file integrity only, **not** publisher identity.
  - ZIP extraction enforces entry count (`1024`), symlink rejection, real copied-byte accounting (`20 MiB`), and staging cleanup on error.
  - Startup recovery preserves `.rollback` if the target directory is incomplete (missing `manifest.json`).
  - Cached remote icons validate image magic bytes and track a `.url` sidecar for cache invalidation.
- **UI & report isolation:** Custom `iframe` widgets load from isolated cross-origin `crplugin://` (`http://crplugin.localhost` on Windows) with `sandbox="allow-scripts"` and strict CSP (`default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'none';`). Theme CSS sanitization blocks `\`, `image-set(`, `data:`, `@import`, external `url(...)`, and unclosed blocks, and requires `theme:override`. `export-center` HTML-escapes report fields and neutralizes CSV formula prefixes (`=`, `+`, `-`, `@`, `\t`, `\r`).
- **Event Trace redaction:** Traces and exported `.zip` bundles redact all occurrences of Bearer tokens, PAT prefixes, user home directories (`C:\Users\<USER>`, `/home/<USER>`), and keep trade history excluded unless explicitly opted in (and redacted when opted in).
- **Focus-scoped `CapsLock` hook:** On Windows 10/11, `WH_KEYBOARD_LL` intercepts `CapsLock` only when bound, MT5TickDesk or attached MT5 is focused (not minimized), and no text input is focused (including inputs inside the Quick Journal iframe).

## Official Distribution
- The **only official distribution channel** for MT5TickDesk is `https://github.com/gm0682020-hue/MT5TickDesk`.
- Under the `LICENSE` Additional Terms Addendum, no broker, prop firm, company, or influencer may bundle, mirror, re-host, or advertise MT5TickDesk. Verify `SHA256SUMS.txt` on every release.

## Reporting a Vulnerability
Report security issues privately via **GitHub Security Advisories** (`https://github.com/gm0682020-hue/MT5TickDesk/security/advisories/new`). Never post account numbers, API tokens, or credentials in public issues.
