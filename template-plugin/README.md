# MT5TickDesk Plugin Starter Kit

Copy this folder into `<AppData>/CleanReplay/plugins/<your-plugin-id>/` and click **Reload** in `Settings -> Plugins`.

## Files
- `manifest.json` — Plugin SDK v2 manifest (`apiVersion: "2.1"`), permissions, activation triggers, `provides`/`inject`/`extends`, and `contributes` (including `locales`).
- `index.js` — QuickJS ESM entrypoint (`export default function apply(ctx)`). Always resolve optional/swappable services lazily (`const getTz = () => ctx.inject("time.projector?")`) rather than caching them once at module activation.
- `style.css` — Optional `--cr-*` theme variables (sanitized on load).
- `widget.html` — Optional CSP-sandboxed `iframe` UI template (`mode: "iframe"`).

## TypeScript Autocomplete
Reference `../mt5tickdesk-sdk.d.ts` (or copy it next to your plugin) for full `CordisContext` IntelliSense in VS Code.
