# MT5TickDesk — System Architecture

**English** · [فارسی](./ARCHITECTURE.fa.md)

## 1. High-Level Layers

```mermaid
flowchart TB
  UI["React + Vite Shell (ui/)\nFocusBar · DockToast · CornerJournal · StudioModal"]
  Tauri["Tauri v2 Host (src-tauri/)\nEventTracer · SiblingWindowManager · CapsLockHook\nWorkspaceManager · PluginPkg Updater · AppHostApi"]
  Core["Replay Core (crates/core/)\n.ctf Reader · ReplayEngine · TzGuard 5310"]
  Bridge["MT5 Bridge Codec (crates/bridge/)\n60B MqlTick · CRTB CRC-32 · Atomic Mailbox"]
  Plugins["Plugin Kernel v4 (crates/plugins/ — MIT)\nDAG Registry · LIFO Effects · rquickjs Sandboxes"]
  MT5["MetaTrader 5\nMT5TickDesk.ex5 · CleanReplayHelper.ex5"]

  UI <--> Tauri
  Tauri <--> Core
  Tauri <--> Bridge
  Tauri <--> Plugins
  Bridge <--> MT5
```

## 2. Save-Centric Workspace Layout

```mermaid
flowchart LR
  Root["MT5TickDesk_Workspace/"]
  Tpl["templates/\n<name>.json\n(settings only, no trades)"]
  Saves["saves/<save-name>/"]
  S1["session.json · journal.json · drawings.json · plugins.json"]
  S2["templates/*.tpl (real MT5 template files)"]
  S3["snapshots/*.png (real PNG screenshots)"]
  S4["backups/snap_*/ (10 verified previous checkpoints)"]
  S5["checksums.sha256"]

  Root --> Tpl
  Root --> Saves
  Saves --> S1
  Saves --> S2
  Saves --> S3
  Saves --> S4
  Saves --> S5
```

## 3. Adaptive RAM Governor (`<= 1 GB` Ceiling)

```mermaid
stateDiagram-v2
  [*] --> Normal
  Normal: < 750 MB\nFull performance, warm caches
  TrimCaches: 750 – 950 MB\nEvict cold inactive UI/icon caches
  Throttle: >= 950 MB\nPause non-essential preloads + WARN Trace
  Normal --> TrimCaches: total >= 750 MB
  TrimCaches --> Throttle: total >= 950 MB
  TrimCaches --> Normal: total < 750 MB
  Throttle --> TrimCaches: total < 950 MB
```

- Simple plugins run `< 1 MB`. Default soft cap per plugin is `32 MB`; heavy plugins may declare up to `512 MB` in `manifest.json` (`limits.maxMemoryMb`).
- Active plugins and live tick playback are **never** killed by soft pressure transitions.

## 4. `Drawings & Templates` Restore Ordering

1. Apply `.tpl` chart template files **FIRST** (restores chart colors, grid, indicators).
2. Import `drawings.json` user-drawn objects **SECOND** (converts `UTC <-> chart_sec`, preserves anchors/styles/timeframes, never deletes plugin-owned prefixed objects).

## 5. `CapsLock` Focus-Scoped Intercept

On Windows 10/11, `WH_KEYBOARD_LL` swallows `CapsLock` (zero LED toggle) **only** when all 4 hold:
1. `CapsLock` is currently bound by an active plugin/command.
2. Foreground window belongs to `MT5TickDesk` (not minimized) or attached `terminal64.exe`.
3. No `<input>`, `<textarea>`, or `[contenteditable]` element is focused.
4. State clears immediately on focus change, unbind, disable, or exit.
