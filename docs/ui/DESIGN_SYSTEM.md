# MT5TickDesk Design System & UI Architecture

> **Source Audit Basis:** Direct inspection of `gm0682020-hue/TRADEMETRIX` (`src/index.css`, `src/dashboard/LandingScreen.tsx`, `src/dashboard/Dashboard.tsx`, `src/dashboard/ExportCenterModal.tsx`, `index.html`).  
> **UI Language:** Bilingual **English & Persian (`fa` RTL)** built into Core, extensible via language-pack plugins (`contributes.locales`).  
> **Themes:** **Crisp Light** built into Core (`~96%` neutral TradeMetrix-authentic) + **`theme-calm-dark`** shipped as an official 1-file `--cr-*` CSS plugin.  
> **Microkernel Note (`v3.0.0`):** With **0 plugins**, MT5TickDesk renders a minimal Focus Bar (`Play/Pause`, `Speed`, `Step`, `Clock`, `Settings`). Jump Slots, Marker countdown, Save dot, Journal Drawer, Export Center, News pill, Paper Trader, and Calm Dark all mount cleanly via the **13 public UI slots**.  
> **Status:** Active Production Reference (`v3.0.0`).

---

## 1. Honest Diagnosis: Why Concept Demo v1 Failed ("AI Slop" Audit)

The initial standalone HTML concept demo missed TradeMetrix's essence in six specific ways. Every item below is **banned** in CleanReplay's real UI:

| Defect in Demo v1 | Real TradeMetrix (`LandingScreen.tsx` / `Dashboard.tsx`) | CleanReplay Rule |
|---|---|---|
| Boxy black `CR` monogram square in header | Plain typographic wordmark: `17px font-semibold tracking-tight text-neutral-900` | Plain wordmark `CleanReplay` — no fake app-icon badge in the bar |
| Pulsing green `MT5 Connected · UI Demo` pill in header | Zero decorative status pills clogging top navigation | One tiny `6px` dot beside symbol only when disconnected/error; silent when healthy |
| Box-in-box-in-box border soup (`rounded-2xl` + `shadow-sm` + bordered buttons + separators + redundant side pill) | Flat paper-like hierarchy: outer `bg-white border border-neutral-200 rounded-xl`, inner tiles `bg-neutral-50/60 border-neutral-200/80` with **no shadows** | Maximum **2 border depths** visible on any screen; group related controls inside a single `bg-neutral-100 p-0.5 rounded-lg` track |
| Unicode emoji glyphs (`▶`, `●`, `→`) and noisy colored chips (`● 14:30 · 28m`) | `lucide-react` uniform outline icons (`14px–16px`, `1.75px` stroke); `~96%` monochrome neutral pixels | **Zero emojis anywhere**; use `lucide` icons only; color appears strictly for meaningful data outcomes (`TP`/`SL`/`BE`/error/gap) |
| Bloated fake chart canvas competing with MT5 | Generous quiet whitespace around real content | Replay mode is a **slim utility strip + optional narrow drawer** built to sit alongside native MT5 charts — never a fake dashboard |
| Cluttered marketing/explain text inside controls | Terse 1–2 word labels (`Overview`, `Filter`, `Export`, `Workspaces`) | Zero fluff subtitles or explanatory sentences inside operational HUD bars |

---

## 2. Core Aesthetic Principles (TradeMetrix DNA + Replay Ergonomics)

1. **Swiss Paper Flatness:** Canvas `#F8F9FA`, cards `#FFFFFF`, subtle wells `#F3F4F6`/`#FAFAFA`, structural `1px` hairlines `#E5E7EB`. No gradients, no glassmorphism, no neon glows, no drop shadows on resting panels (`shadow-lg` reserved strictly for transient dialogs/toasts).
2. **Quiet Until Needed:** During live replay, only the active Play/Pause CTA (`#171717`), current replay clock (`tabular-nums`), jump slots, and active marker countdown compete for attention. Every secondary button uses `text-neutral-600` until hovered.
3. **Blind-Mode Honesty:** No win-rate, P/L, streak, green/red dominance meter, or trade summary counter appears in the Focus Bar or Journal Drawer during live replay. Outcome color is limited to a tiny quiet label on logged rows (`TP` / `SL` / `BE`) or plain monochrome when strict-blind is enabled.
4. **Typography Over Chrome:** Distinguish hierarchy with weight (`400/500/600`), spacing, and font family (`Plus Jakarta Sans` vs `JetBrains Mono`) — never by slapping extra borders or background pills on text.
5. **Ergonomic First, Minimal Pixels:** Every frequent action (`Play/Pause`, `Step`, `Jump Slot`, `Buy/Sell`, `Outcome`, `Save Trade`) is reachable in **1 click or 1 hotkey**, with predictable fixed widths (`tabular-nums`) so buttons never jitter while ticks stream.

---

## 3. Design Tokens (CSS Custom Properties)

Plugins with `"theme:override"` permission may override **only** `--cr-*` tokens (never raw selectors or layout geometry).

| Token | Crisp Light (Default) | Calm Dark | TradeMetrix Source Match |
|---|---|---|---|
| `--cr-bg` | `#F8F9FA` | `#0C0E11` | `bg-[#F8F9FA]` (`index.html`) |
| `--cr-surface` | `#FFFFFF` | `#13161B` | `bg-white` |
| `--cr-surface-subtle` | `#F3F4F6` | `#1A1F26` | `bg-neutral-100` |
| `--cr-surface-inset` | `#F9FAFB` | `#161A20` | `bg-neutral-50/60` |
| `--cr-border` | `#E5E7EB` | `#252B34` | `border-neutral-200` |
| `--cr-border-soft` | `#F3F4F6` | `#1E232B` | `border-neutral-100` |
| `--cr-border-hover` | `#9CA3AF` | `#4B5563` | `hover:border-neutral-400` |
| `--cr-ink` | `#111827` | `#F3F4F6` | `text-[#111827]` / `text-neutral-900` |
| `--cr-ink-secondary` | `#4B5563` | `#CBD5E1` | `text-neutral-600` |
| `--cr-muted` | `#6B7280` | `#8B95A5` | `text-neutral-500` |
| `--cr-subtle-ink` | `#9CA3AF` | `#64748B` | `text-neutral-400` |
| `--cr-primary` | `#171717` | `#F3F4F6` | `bg-neutral-900` (`#171717` CTA) |
| `--cr-primary-hover` | `#262626` | `#FFFFFF` | `hover:bg-neutral-800` |
| `--cr-primary-ink` | `#FFFFFF` | `#0C0E11` | `text-white` |
| `--cr-equity` | `#1A1A1A` | `#E5E7EB` | `#1A1A1A` (`Dashboard.tsx` AreaChart) |
| `--cr-tp` | `#047857` | `#34D399` | `text-emerald-700` (subtle cue only) |
| `--cr-tp-bg` | `#ECFDF5` | `rgba(16,185,129,0.12)` | Quiet outcome pill / export |
| `--cr-sl` | `#BE123C` | `#FB7185` | `text-rose-700` / `text-red-600` |
| `--cr-sl-bg` | `#FFF1F2` | `rgba(244,63,94,0.12)` | Quiet outcome pill / export |
| `--cr-be` | `#B45309` | `#FBBF24` | `text-amber-700` (marker/gap/BE) |
| `--cr-be-bg` | `#FFFBEB` | `rgba(245,158,11,0.12)` | Quiet marker/gap cue |
| `--cr-font-sans` | `"Plus Jakarta Sans", -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif` | same | `src/index.css` |
| `--cr-font-mono` | `"JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, monospace` | same | `src/index.css` |

> **Offline Font Guarantee:** Bundle local WOFF2 subsets of `Plus Jakarta Sans` (`400/500/600/700`) and `JetBrains Mono` (`400/500/600`) inside `ui/public/fonts/` (~140 KB total) — **zero** Google Fonts CDN calls so offline replay renders identically on Windows 10/11 and Linux.

### Spacing, Radius & Motion Scale
- **Spacing grid:** `4px` base (`gap-1.5` = `6px`, `gap-2` = `8px`, `gap-3` = `12px`, `p-5` = `20px`, `p-6` = `24px`, `p-7` = `28px`).
- **Radius:**
  - `6px` (`rounded-md`): active segment button inside a segmented track
  - `8px` (`rounded-lg`): standard buttons, inputs, selects, segmented tracks
  - `12px` (`rounded-xl`): panels, Focus Bar window, KPI tiles, modal sections
  - `16px` (`rounded-2xl`): Workspace Home chooser cards and dialogs
- **Transitions:** `120ms ease` color/border/opacity only; honor `prefers-reduced-motion: reduce`. No spring/bounce gimmicks inside replay HUD.

---

## 4. Exact Anatomy of All 4 Single-Window UI Modes

CleanReplay uses **1 WebView window** that morphs cleanly between 4 modes (preserving `≤ 300 MB` RAM ceiling).

### Mode A — Workspace Home (`920×620`, TradeMetrix `LandingScreen.tsx` lineage)

```text
+------------------------------------------------------------------------+
| CleanReplay                                      [Light/Dark] [Config] |  <- h-16, bg-white, border-b #E5E7EB
+------------------------------------------------------------------------+
|                                                                        |
|   Workspaces                                                           |  <- 24px font-semibold tracking-tight
|                                                                        |
|   +-------------------------------+  +-------------------------------+ |
|   | [Play Icon in neutral-100]    |  | [History Icon in neutral-100] | |  <- bg-white border #E5E7EB
|   |                               |  |                               | |     rounded-2xl p-7
|   | New Session                   |  | Resume Session                | |
|   | Select symbol, date, and TZ.  |  | NY Open DJI30 · 2025-02-14    | |
|   |                               |  |                               | |
|   | ----------------------------- |  | ----------------------------- | |  <- pt-4 border-t #F3F4F6
|   | Configure session          -> |  | Continue session           -> | |
|   +-------------------------------+  +-------------------------------+ |
|                                                                        |
|   Recent Sessions  (quiet flat rows, border-b #F3F4F6, max 4 shown)    |
|   DJI30   NY Open   2025-02-14 14:02   Healthy (SHA-256)    [Resume]   |
|   XAUUSD  London    2024-09-10 08:00   Healthy (SHA-256)    [Resume]   |
|                                                                        |
+------------------------------------------------------------------------+
| Catalog (12 symbols · 25 files)                     Export · Plugins   |  <- py-3.5 border-t #E5E7EB, 12px muted
+------------------------------------------------------------------------+
```

Notice what is **removed**: no welcome banners, no hero slogans, no KPI cards on Home, no loud badges, no fake icons beside every word.

---

### Mode B — Replay Focus Bar (Core Minimal `~260×44` → Plugin-Augmented `~540×44`)

Core itself renders **only** `[>] +1t 5x | 14:02:11 | Open | Focus | Plugins`. Every other pill below mounts dynamically from its **Official Plugin** into `bar.left`, `bar.center`, or `bar.right` (`declarative` mode, zero iframe overhead!):

```text
+-----------------------------------------------------------------------------+
| [>] +1t 5x | 12:00  13:00  14:00 [>>] | 14:30 · 18m | 14:02:11 | S  J  ... |
+-----------------------------------------------------------------------------+
   ^    ^  ^      ^                   ^        ^            ^      ^  ^   ^
   |    |  |      |                   |        |            |      |  |   Menu/Settings icon
   |    |  |      |                   |        |            |      |  Journal drawer toggle
   |    |  |      |                   |        |            |      Save icon (dot turns green 2s on save)
   |    |  |      |                   |        |            Monospace clock (tabular-nums, tooltip shows full date + TZ)
   |    |  |      |                   |        Quiet amber-700 text countdown (VANISHES cleanly at T-5m; NO pause!)
   |    |  |      |                   Next-slot button (same-day if later, else next trading day)
   |    |  |      Segmented track (bg-neutral-100 p-0.5 rounded-lg) — 1-click teleport slots
   |    |  Speed popover (1x..500x, tick/bar step)
   |    Step button (+1t or +1b)
   Primary Play/Pause button (bg-neutral-900 text-white h-7 w-7 rounded-lg, ONLY dark button on the strip)
```

- **Width behavior:** `~480–580px` with all defaults ON; collapses to **`~220px` Minimal Strip** (`[>] | 14:02:11 | J | ...`) when `Focus` toggle is active!
- **Drag handle:** subtle 6px left margin grip (`data-tauri-drag-region`) with zero visible grip dots clutter.
- **Disconnect state:** if MT5 heartbeat stops `>2s`, clock text turns muted italic and a single quiet `Reconnecting` text link replaces the marker slot — auto-recovers with zero modal popup!

---

### Mode C — Focus Bar + Blind Quick-Journal Drawer (`Focus Bar` + `296px` right panel)

Dockable left or right of MT5 (single window expands vertically beneath the Focus Bar, or side-aligned with `SetWindowLongPtr` owner link).

```text
+----------------------------------+
| Journal           2025-02-14  [x]|  <- h-11, border-b #E5E7EB; replay date mono ONLY
+----------------------------------+
| Direction                        |  <- 11px medium #6B7280
| [  Buy  |  Sell  ]               |  <- bg-neutral-100 p-0.5 rounded-lg, active = bg-white shadow-xs
|                                  |
| Setups                           |
| [x] Setup A                      |  <- clean flat rows / crisp checkboxes, custom groups from schema
| [ ] Setup B                      |
|                                  |
| Result                           |
| [  TP  |  SL  |  BE  ]           |  <- segmented track; optional "Missed" slot if enabled in schema
|                                  |
| (Optional toggled fields only)   |  <- Note / R-Multiple / Rule Check hidden by default
|                                  |
| [         Save Trade          ]  |  <- h-9 w-full rounded-lg bg-neutral-900 text-white font-medium
|                                  |
| -------------------------------- |  <- border-t #E5E7EB
| Recent                           |  <- 11px medium #6B7280; ZERO stats, ZERO win-rate, ZERO counts
| 2025-02-14  Buy   A      TP      |  <- flat row, h-8, border-b #F3F4F6, hover bg-neutral-50
| 2025-02-14  Sell  A, B   SL      |     click row -> opens clean <dialog> Editor (keeps original date!)
| 2025-02-13  Buy   B      BE      |
+----------------------------------+
```

- **Keyboard-first logging (~1 second, zero mouse):** `1`/`2` Direction · `Q`/`W`/`E` toggle setups · `T`/`S`/`B` Result · `Enter` Save · `Ctrl+Z` Undo toast (`5s` window).
- **Edit Dialog:** Pure TradeMetrix flat modal (`rounded-2xl bg-white border border-neutral-200 max-w-sm`), displays locked `Replay Date: 2025-02-14`, editable Direction/Setups/Result/Optional fields, `Delete` (text-rose-700, confirm inline) + `Save Changes`.

---

### Mode D — Settings, Data Catalog, Plugins & Export Center (`960×680`)

Follows TradeMetrix `Dashboard.tsx` top navigation bar literally:
- `h-14 border-b border-neutral-200 bg-white` header with plain wordmark `CleanReplay`, hairline divider, underline tabs:
  - `Catalog` · `Modules` · `Time & Jumps` · `Markers` · `Journal Schema` · `Hotkeys` · `Plugins` · `Appearance` · `Export`
- **Export Center** mirrors `ExportCenterModal.tsx`: clean format selector (`Standalone HTML`, `CSV`, `Markdown`, `JSON`), section checkboxes (`Chronological Trade Log`, `KPI Scorecard`, `Equity Curve (SVG)`, `Breakdown by Setup`, `Breakdown by Day/Session`), scope (`Active Session` / `Compare Sessions`).
- **Standalone HTML Export** adopts TradeMetrix's exact `Executive Overview` visual look (`final_step_49.png`): `#F8F9FA` canvas, flat white `Key Performance Indicators` grid, `#1A1A1A` monochrome SVG equity curve with soft gradient fill, filter pills per table, crisp `tabular-nums` chronological trade log showing **replay date only** (matching user spec!). **Zero external CDN links** — works offline forever.

---

## 5. Accessibility & Interaction Standards (Modern Web Guidance Aligned)

- **Native `<dialog>`** for trade edit & session delete confirmation (top-layer focus trap, `Esc` closes cleanly, `overscroll-behavior: contain`).
- **Accessible Tabs** (`role="tablist"`, `aria-selected`, Left/Right arrow navigation, underline indicator via `border-block-end`).
- **Focus Visible** (`outline: 2px solid var(--cr-ink); outline-offset: 2px`), never suppressed.
- **No horizontal overflow** at `360px` (compact journal width) or `920px` (home).
- **High-DPI scaling** checked at `100%`, `125%`, `150%` on Windows 10/11 and Linux Wayland/X11.

---

## 6. Anti-AI-Slop Pre-Flight Checklist (Mandatory Before Phase 3 Sign-Off)

- [ ] Zero decorative emojis, fake app-icon boxes, glowing status dots, or marketing copy inside operational UI.
- [ ] Single-window morph verified with **zero** duplicate windows and **zero** layout shift during live tick playback.
- [ ] At least `90%` neutral pixels on Workspace Home, Focus Bar, and Journal Drawer.
- [ ] Side-by-side visual check against `final_step_49.png` (TradeMetrix) confirms matching restraint, border weights, typography, and whitespace.
- [ ] Offline font check: disconnecting internet still renders `Plus Jakarta Sans` + `JetBrains Mono`.
- [ ] Strict Blind Mode check: zero win-rate/equity/W-L hints leak anywhere outside Export Center.
