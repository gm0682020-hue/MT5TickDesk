# Security Policy

## Scope & Guarantees
- **Zero broker trading access:** `MT5TickDesk.ex5` and `CleanReplayHelper.ex5` contain **zero** `OrderSend`, `PositionOpen`, `CTrade`, or credential-reading calls.
- **Optional DLL import:** `MT5TickDesk.ex5` imports only `shell32.dll::ShellExecuteW` strictly to auto-launch the installed desktop companion referenced in `Common\Files\CleanReplay\install_path.txt` when the user enables `Allow DLL imports` in MT5. Disabling DLL imports keeps the Zero-DLL file mailbox fully functional.
- **Plugin sandbox:** QuickJS (`rquickjs`) plugins run with explicit memory (`1..=512 MB`, `32 MB` default under the `1,024 MB` adaptive Memory Governor) and execution (`10..=10000 ms`) limits, zero DOM/shell globals, deny-by-default network (`net:fetch` requires explicit domain allowlist + user consent), and user-consented `fs:ask` file tokens.
- **`.mtdplug` & update integrity:** Remote and local plugin packages enforce HTTPS-only downloads, `zip-slip` path traversal rejection, `20 MiB` uncompressed caps, `SHA-256` verification, and transactional `.staging`/`.rollback` atomic updates (auto-deleting old versions on success and rolling back automatically on failure/crash).
- **UI isolation:** Custom `iframe` widgets load from isolated cross-origin `crplugin://` (`http://crplugin.localhost` on Windows) with `sandbox="allow-scripts"` and strict CSP (`default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'none';`).
- **Event Trace privacy & redaction:** Diagnostic traces and exported `.zip` bundles automatically redact tokens/PATs, Bearer headers, and user home paths (`C:\Users\<USER>`). User trade history is excluded from diagnostic zips unless explicitly opted in.
- **Focus-scoped `CapsLock` hook:** On Windows 10/11, `WH_KEYBOARD_LL` intercepts `CapsLock` only when bound, MT5TickDesk or attached MT5 is focused (not minimized), and no text input is focused.
- **XSS safety & theme sanitizer:** `export-center` HTML-escapes all user fields before emitting standalone HTML reports; theme CSS sanitizer strips `@import`, external `url(...)`, and non-`--cr-*` declarations.

## Official Distribution & Anti-Impersonation
- The **only official distribution channel** for MT5TickDesk installers and releases is **`https://github.com/gm0682020-hue/MT5TickDesk`**.
- Under the `LICENSE` Additional Terms Addendum, no broker, prop firm, company, or influencer is authorized to bundle, mirror, re-host, or advertise MT5TickDesk. Verify `SHA256SUMS.txt` on every release and never run installers distributed through third-party portals, Telegram packs, or broker links.

## Reporting a Vulnerability
Please report security issues privately via **GitHub Security Advisories** (`https://github.com/gm0682020-hue/MT5TickDesk/security/advisories/new`) or by opening a minimal non-exploiting issue without sensitive broker data. Never post account numbers, API tokens, or credentials in public issues.
