# Plugin Architecture Benchmark & Design Synthesis

> **Goal:** Study world-class extensible applications and frameworks — including **DeepSeek Harness (`Cordis`)**, **VS Code**, **Obsidian**, **Figma**, **Zed**, **Raycast**, **Grafana**, **Backstage**, **Blender**, **Neovim (`lazy.nvim`)**, and **WordPress / Tapable / Pluggy** — to design a CleanReplay Plugin System that is **dead simple for developers** yet **powerful enough to host every feature outside the replay microkernel** (including Save/Load, Teleport, Markers, Journal, Export, Timezone Presets, Multi-File Catalog, News, and Themes).  
> **Status:** Research & Architectural Synthesis (no code started).

---

## 1. Benchmark Comparison Matrix (11 Proven Ecosystems)

| System | Core Philosophy | Extension / Hook Model | Inter-Plugin Wiring | Lifecycle & Teardown | Sandbox / Isolation | Developer Experience (DX) | Key Lesson Taken for CleanReplay |
|---|---|---|---|---|---|---|---|
| **DeepSeek Harness (`dsh` / `Cordis`)** | *"Everything is a plugin"* — even the core loop, router, session log, and models are swappable | `ctx.on()` + Proxy-scoped `ctx` | **Spatial:** `ctx.provide(name, api)` & `ctx.inject(['svc'])` reactive mounting | **Temporal:** `ctx.effect(() => cleanup)` **LIFO auto-disposal** on unload/HMR | Fiber-scoped context isolation (JS/TS host) | High composability; zero leaked listeners or stale globals | **Crown jewel:** `provide` / `inject` / `effect` lets `session-persistence`, `journal`, `drawings`, and `export` collaborate with **zero hardcoded names** and 100% leak-free hot reload! |
| **VS Code** | Minimal workbench + declarative contributions | `activationEvents` + commands + views | Service/API contracts via Extension API | `activate` / `deactivate` + `context.subscriptions` | Out-of-process **Extension Host** + async JSON-RPC IPC | Rich `.d.ts` + static `package.json` `contributes` | **Static manifests + lazy activation:** render UI slots/commands/themes with **0 JS executed** until triggered; `Memento` managed storage avoids raw FS access |
| **Obsidian** | Tiny note core + massive community ecosystem | `Plugin` class (`onload`/`onunload`), `addCommand`, `addSettingTab`, `registerEvent` | `app.plugins` / Vault events | Auto-cleanup wrappers (`registerEvent`, `registerInterval`) | In-process Electron JS (trust-based review) | Arguably the **lowest barrier to entry** (`manifest.json` + `main.js` + CSS) | **Zero-ceremony ergonomics:** simple plugin = 2 files, no build step required, Sentence-case native setting helpers, strict no-`innerHTML` rules |
| **Figma** | Secure canvas + rich custom web UIs | Dual-context: headless VM + UI iframe | JSON `postMessage` bridge | Explicit close / cancel | **Headless JS sandbox** (no DOM/fetch) + **browser `iframe`** | Very clean separation; easy HTML/CSS widgets | **Dual-context security:** QuickJS backend (zero DOM/network) + optional `<iframe sandbox="allow-scripts">` UI with strict CSP and typed `postMessage` RPC |
| **Zed Editor** | Ultra-fast Rust core + minimal memory | WASM guests via **WIT** component contracts | Explicit host-guest interface types | Wasmtime instance drop | **WASM memory isolation** (crash-proof) | Strong types, harder toolchain (Rust compile required) | **Strict typed contract & zero host crashes** (we keep JS/QuickJS for easy DX instead of forcing Rust/WASM on every trader-developer!) |
| **Raycast** | Fast desktop launcher | Declarative React → native OS UI | Minimal isolation per command | Command lifecycle | Managed Node worker | Super consistent native look | **Declarative UI mode:** JSON UI specs render natively in TradeMetrix style with `<50 KB` RAM (no iframe needed for simple pills/fields!) |
| **Grafana** | Enterprise data & dashboards | Go backend (`gRPC`) + React panels | Stable wire protocol schema | Process restart / versioned plugin SDK | Out-of-process gRPC | Versioned protobuf ABI | **Stable `apiVersion: "1.0"` seam** so core upgrades don't break community plugins |
| **Backstage** | Modular portal | `ApiRef` DI tokens + `createBackendModule` | Explicit dependency graph (no globals) | Graph teardown | Process/network boundaries | Clean at scale, verbose boilerplate | **Explicit DI graph + cycle detection** (without Backstage's heavy boilerplate!) |
| **Blender** | 3D suite + Python addons | `bl_info` + `register()` / `unregister()` | `bpy.types` registry | **Strict symmetry** required for `F8` hot reload | None (full Python) | Fast iteration via hot reload | **Mandatory symmetric teardown** (automated via `ctx.effect` so devs cannot forget `unregister`!) |
| **Neovim (`lazy.nvim`)** | Tiny editor kernel + Lua plugins | Declarative plugin specs (`event`, `cmd`, `ft`, `opts`, `dependencies`) | Spec DAG resolution | Lazy load on intent | In-process Lua | Terse, readable declarative config | **Lazy triggers + user `opts` override** without editing plugin source |
| **WordPress / Tapable / Pluggy** | Ubiquitous hook pipelines | **Actions** (fire-and-forget), **Filters** (transform chain), **Bail/Waterfall** (`Tapable`), `@hookspec`/`@hookimpl` (`Pluggy`) | Priority-ordered pipelines | Hook unregister | None | Immediately intuitive mental model for every developer | **3 clean hook primitives:** `on` (action), `filter` (waterfall transform), `intercept` (bail/veto) with deterministic numeric priority |

---

## 2. What Makes a Plugin System *Both* Simple AND All-Powerful?

Most plugin systems fail in one of two ways:
- **Too heavy (Backstage / Eclipse OSGi):** Developers must learn 30 abstractions and a build toolchain just to add a button.
- **Too fragile (WordPress / naive eval):** Easy to write 10 lines, but plugins leak timers, fight over global state, crash the host, or hardcode each other's internals.

**CleanReplay Plugin SDK v2** avoids both traps by combining **only 6 orthogonal ideas**:

1. **Cordis Spatiotemporal Core (`provide` / `inject` / `effect`):**
   - Plugins declare what services they **provide** and **inject**.
   - Every registration inside `apply(ctx)` automatically returns a tracked **LIFO disposer** — disabling or hot-reloading a plugin leaves **zero leaks** (timers, listeners, chart objects, UI slots, services all disappear cleanly!).
2. **VS Code Static Manifest + Lazy Activation:**
   - CleanReplay renders buttons, slot labels, hotkey bindings, themes, and settings **before running any plugin JS**.
   - Unneeded plugins consume **`0 MB`** QuickJS heap until triggered.
3. **Obsidian 2-File Zero-Build DX:**
   - A working plugin can be literally `manifest.json` + a 15-line `index.js` — no webpack, no npm, no Rust required! (Advanced TypeScript devs get `mt5tickdesk-sdk.d.ts` + optional `esbuild` template.)
4. **Figma Dual Sandbox (`QuickJS` + `declarative` / `iframe` UI):**
   - Simple UIs use `declarative` JSON (renders identically to TradeMetrix, ~0 RAM).
   - Complex UIs use `<iframe sandbox="allow-scripts">` with strict CSP (`connect-src 'none'`) and typed `postMessage` RPC.
5. **WordPress / Tapable 3-Hook Semantics:**
   - `ctx.on(event, fn)` — **Action** (react to events)
   - `ctx.filter(hook, fn, { priority })` — **Waterfall Filter** (transform data sequentially)
   - `ctx.intercept(guard, fn)` — **Bail / Veto** (inspect/cancel/redirect actions like `beforeSeek`)
6. **Microkernel "Dumb Primitives, Smart Plugins":**
   - Even **Session Save/Load**, **Smart Teleport**, **Target Markers**, **Quick Journal**, **Export Center**, **Multi-File Catalog**, **Timezone Presets**, **Hotkey Profiles**, **News Calendar**, and **Calm Dark Theme** are standalone plugins built strictly on this public SDK!

---

## 3. Why This Architecture Also Fits `≤ 300 MB` RAM & Cross-Platform Goals
- **Why NOT WASM-only (Zed style)?** Forcing every trader-developer to install Rust + `wasm32` target hurts simplicity. `rquickjs` compiles to C in `~2s` on Windows & Linux, gives instant hot-reload of plain `.js` files, supports `8 MB` hard heap cap + `250 ms` interrupt handler, and requires zero toolchain for plugin authors!
- **Why NOT Node.js Extension Host (VS Code / Raycast style)?** Shipping Node.js adds `~60–100 MB` disk and `~50–90 MB` baseline RAM per worker — threatening our `300 MB` total budget. QuickJS baseline per plugin is **`~250 KB–2 MB`**!
- **Why NOT gRPC subprocess per plugin (Grafana style)?** Too much IPC/RAM overhead for 10+ tiny trading plugins. (Future power-user plugins can stay cleanly inside QuickJS + `fs:ask`; core MT5 bridge already stays decoupled via Zero-DLL mailbox.)
