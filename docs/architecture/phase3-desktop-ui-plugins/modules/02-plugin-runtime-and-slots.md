# Module 3.2 — Plugin Runtime, Cordis DI & UI Slots (`crates/plugins`)

> **Full SDK Contract:** [PLUGIN_SDK_V2.md](../../PLUGIN_SDK_V2.md).  
> **Design Basis:** [PLUGIN_ARCHITECTURE_BENCHMARK.md](../../../research/PLUGIN_ARCHITECTURE_BENCHMARK.md) (**DeepSeek Harness / Cordis** + VS Code + Obsidian + Figma + Raycast + Tapable).  
> **Phase 0 Verified:** `rquickjs 0.9.0` builds cleanly on VS 2026 (`QUICKJS_OK val=42`).

---

## 1. Runtime Responsibilities (Six Orthogonal Components)

| Component | File | Duty |
|---|---|---|
| **Static Manifest Loader** | `manifest.rs` | Validates `manifest.json` v2 (`contributes`, `activation`, `provides`, `inject`, `permissions`, `limits`) with **zero JS executed** |
| **Topological Service Registry** | `registry.rs` | Cordis-style `provide(name, api)` / `inject(name)` with reactive mount/unmount and startup cycle detection (`CyclicDependency`) |
| **3-Primitive Hook Pipeline** | `hooks.rs` | Priority-ordered `on()` (action), `filter()` (waterfall transform), `intercept()` (bail/veto) |
| **Lifecycle & LIFO Disposer** | `lifecycle.rs` | Tracks every registration made via `ctx.effect()`, timers, UI slots, and `CR_PLG_<id>_*` MT5 objects; tears down strictly LIFO on disable/reload/dependency drop |
| **QuickJS Sandbox Pool** | `sandbox.rs` | Per-plugin isolated `rquickjs` `Runtime`/`Context`, `8 MB` heap cap (max `32 MB`), `250 ms` interrupt handler, zero DOM/network/FS globals |
| **Theme CSS Sanitizer** | `theme_sanitize.rs` | Parses plugin `style.css`, keeps **only** `--cr-*` custom properties under `:root` / `.cr-theme`, strips `@import`, `url(http...)`, and raw layout overrides |

---

## 2. Two UI Slot Rendering Modes (9 Slots)

**Slots:** `bar.left` · `bar.center` · `bar.right` · `drawer.tabs` · `journal.fields` · `journal.actions` · `settings.tabs` · `status.pills` · `export.sections`.

1. **`declarative` *(default for pills/buttons/toggles — zero iframe RAM!)*:**
   - Plugin emits a tiny JSON UI tree (`badge`, `button`, `segmented`, `checkbox`, `input`, `select`, `row-list`).
   - Core renders it natively with exact TradeMetrix tokens (`DESIGN_SYSTEM.md`), so every plugin feels 100% cohesive and costs `< 50 KB` RAM.
2. **`iframe` *(for rich bespoke UIs like Journal Drawer / Export Preview / News Table)*:**
   - `<iframe sandbox="allow-scripts">` (NO `allow-same-origin`, NO `allow-top-navigation`, NO `allow-popups`).
   - CSP: `default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'none';`.
   - Typed JSON `postMessage` RPC filtered by `manifest.permissions[]`.
   - Automatic `--cr-*` theme variable sync on mount and theme-plugin toggle!

---

## 3. Developer Ergonomics (Zero-Build Option + DevTools)
- **Zero-build:** Copy `manifest.json` + 15-line `index.js` into `<AppData>/CleanReplay/plugins/<id>/` → hit **Reload** in `Settings → Plugins` (`< 50 ms`).
- **Typed SDK:** Repository ships `mt5tickdesk-sdk.d.ts` for full autocomplete & JSDoc in VS Code.
- **Built-in Plugin Inspector:** Displays `provides`, `inject` graph status, granted permissions, heap used (`MB / cap`), hook execution time, error stack trace, and live log stream.
