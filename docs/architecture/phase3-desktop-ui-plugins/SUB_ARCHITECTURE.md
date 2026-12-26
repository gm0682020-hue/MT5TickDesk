# Phase 3 Sub-Architecture — Minimal Shell, Plugin Host & Official Plugins Pack

> **Paradigm (`v2.0-microkernel`):** The desktop app ships a **razor-minimal `Crisp Light` replay strip** (plus `Focus` collapse & `Win32 Anchor / Always-on-Top`, item 16 kept in Core). All **13** remaining features ship as **standalone Official Plugins** inside `official-plugins/`, running strictly on the public **Plugin SDK v2**!  
> **Reference:** [PLUGIN_SDK_V2.md](../PLUGIN_SDK_V2.md) · [PLUGIN_ARCHITECTURE_BENCHMARK.md](../../research/PLUGIN_ARCHITECTURE_BENCHMARK.md) · [DESIGN_SYSTEM.md](../../ui/DESIGN_SYSTEM.md).  
> **Status:** Architecture Specification Only (no code started).

---

## 1. Layering Diagram

```mermaid
flowchart TB
  subgraph COREUI["Core Desktop Shell (Minimal — Zero Feature Bloat)"]
    BAR["Barebones Focus Bar (Crisp Light)\nPlay/Pause · Speed · Step · UTC Clock\nOpen .ctf · Plugins · Focus · Win32 Anchor"]
    HOSTUI["UI Slot Host (9 Slots)\nDeclarative Native Renderer + Sandboxed iframe"]
    PMUI["Plugin Manager & Dev Inspector\nEnable/Disable · Hot Reload · DAG · Heap · Logs"]
  end

  subgraph TAURI["src-tauri/ (Thin Rust Shell)"]
    SINGLE["Single-Instance Guard"]
    ANCHOR["Win32 SetWindowLongPtr Anchor (Item 16)"]
    MEM["MemoryUsageLevel::Low on hide/min"]
    CMDS["Minimal Tauri IPC\n(Replay + Plugin Host + fs:ask Tokens)"]
  end

  subgraph PACK["official-plugins/ (13 Standalone Plugins — Public SDK v2 Only!)"]
    direction LR
    G1["Kernel-Seam Plugins\nmulti-file-catalog\ntimezone-presets\nhotkey-profiles"]
    G2["Replay Ergonomics\njump-slots\ntarget-markers\nsessions-overlay"]
    G3["Journal & State\nsession-persistence\ndrawings-templates\nquick-journal\nexport-center\nchart-snap"]
    G4["Data & Appearance\nnews-calendar\ntheme-calm-dark"]
  end

  BAR --- HOSTUI
  BAR --- PMUI
  HOSTUI <--> CMDS
  PMUI <--> CMDS
  CMDS <--> PACK
```

---

## 2. Why Barebones Core Makes Verification Bulletproof
- **Test 1 — Zero-Plugin Boot:** Move all plugins out of `plugins/` → CleanReplay still opens a `.ctf`, connects to MT5, plays/pauses/steps raw ticks seamlessly in **`~52–80 MB` RAM** with zero errors!
- **Test 2 — Individual Plugin Toggle:** Turn on `jump-slots` alone, `target-markers` alone, `theme-calm-dark` alone, or `session-persistence` + `quick-journal` + `drawings-templates` together → every feature mounts cleanly, and disabling any one leaves **zero orphan listeners, timers, or MT5 chart objects** (`ctx.effect` LIFO teardown).
- **Test 3 — Full Pack Soak Test (15 min):** Core + active official plugins stay strictly **`≤ 300 MB` RAM** (target `106–185 MB`), visually verified side-by-side against TradeMetrix (`final_step_49.png`).

---

## 3. Linux / Cross-Platform WebKitGTK Safeguards
- Respects `WEBKIT_DISABLE_DMABUF_RENDERER=1` / `__NV_DISABLE_EXPLICIT_SYNC=1` fallback wrapper when NVIDIA + Wayland is detected.
- Auto-discovers `Common/Files/CleanReplay/` on Windows 10/11, Linux Wine, `~/.mt5/`, Bottles, CrossOver, plus explicit folder picker.

---

## 4. Module Specs Index
1. [01-tauri-shell-and-ui.md](./modules/01-tauri-shell-and-ui.md) — Minimal Core Focus Bar, `Win32 Anchor` (Item 16), `Focus` collapse, `MemoryUsageLevel::Low`, single-window morph.
2. [02-plugin-runtime-and-slots.md](./modules/02-plugin-runtime-and-slots.md) — Cordis-style `rquickjs` runtime, `provide/inject/effect`, lazy activation, UI slots, iframe CSP, theme sanitizer.
3. [03-builtin-plugins-and-news.md](./modules/03-builtin-plugins-and-news.md) — Full catalog of all **13 Official Standalone Plugins** (+ 2 future examples & `template-plugin/`).
