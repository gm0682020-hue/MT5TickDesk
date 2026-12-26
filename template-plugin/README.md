# CleanReplay Plugin Starter Kit

Copy this folder into `<AppData>/CleanReplay/plugins/<your-plugin-id>/` and click **Reload** in `Settings -> Plugins`.

## Files
- `manifest.json` — Plugin SDK v2 manifest (`apiVersion: "2.0"`), permissions, activation triggers, `provides`/`inject`, and `contributes`.
- `index.js` — QuickJS ESM entrypoint (`export default function apply(ctx)`).
- `style.css` — Optional `--cr-*` theme variables (sanitized on load).
- `widget.html` — Optional CSP-sandboxed `iframe` UI template (`mode: "iframe"`).

## TypeScript Autocomplete
Reference `../mt5tickdesk-sdk.d.ts` (or copy it next to your plugin) for full `CordisContext` IntelliSense in VS Code.
