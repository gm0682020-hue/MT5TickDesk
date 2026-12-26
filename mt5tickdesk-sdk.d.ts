/**
 * CleanReplay Plugin SDK v2.0 — Ambient TypeScript Declarations
 *
 * Official and community plugins run inside an isolated QuickJS runtime with
 * deny-by-default capabilities declared in `manifest.json` (`apiVersion: "2.0"`).
 */

declare global {
  export type PluginPermission =
    | "data:read"
    | "time:read"
    | "journal:read"
    | "journal:write"
    | "replay:control"
    | "chart:draw"
    | "chart:drawings"
    | "chart:template"
    | "chart:snap"
    | "kernel:data-provider"
    | "kernel:time-projector"
    | "ui:slots"
    | "theme:override"
    | "export:register"
    | "hotkey:register"
    | "storage:own"
    | "fs:ask";

  export type UiSlot =
    | "bar.left"
    | "bar.center"
    | "bar.right"
    | "drawer.tabs"
    | "journal.fields"
    | "journal.actions"
    | "settings.tabs"
    | "status.pills"
    | "export.sections";

  export type ActivationTrigger =
    | "onStartup"
    | "onSessionOpen"
    | `onCommand:${string}`
    | `onSlot:${UiSlot}`
    | `onEvent:${string}`;

  export interface ManifestCommand {
    id: string;
    title: string;
    defaultHotkey?: string;
  }

  export interface ManifestUiContribution {
    id: string;
    slot: UiSlot;
    mode: "declarative" | "iframe";
    entry?: string;
    title?: string;
  }

  export interface ManifestLimits {
    maxMemoryMb?: number;
    maxExecMs?: number;
  }

  export interface ManifestV2 {
    id: string;
    name: string;
    version: string;
    apiVersion: "2.0";
    description?: string;
    author?: string;
    permissions: PluginPermission[];
    activation?: ActivationTrigger[];
    provides?: string[];
    inject?: string[];
    main?: string;
    theme?: string;
    limits?: ManifestLimits;
    contributes?: {
      commands?: ManifestCommand[];
      ui?: ManifestUiContribution[];
      settingsSchema?: Record<string, unknown>;
    };
  }

  export type Disposer = () => void;

  export type ReplayPlaybackState =
    | "Idle"
    | "WarmingUp"
    | "Paused"
    | "Playing"
    | "Stepping"
    | "Jumping"
    | "Disconnected"
    | "EndOfData";

  export interface ReplayCursor {
    source_idx: number;
    day: number;
    tick_in_day: number;
    unix_sec: number;
    seq_in_sec: number;
    last_emitted_ms?: number | null;
    symbol: string;
    digits: number;
  }

  export interface ReplaySnapshot {
    state: ReplayPlaybackState;
    symbol: string | null;
    digits: number;
    speed: number;
    utc_sec: number;
    chart_ms: number;
    seq_in_sec: number;
    bid: number | null;
    ask: number | null;
    total_ticks_emitted: number;
    clamped_5310_count: number;
    day: number;
    start_day: number;
    end_day: number;
  }

  export interface SeekOpts {
    pauseAfter?: boolean;
    bulk?: boolean;
  }

  export interface TickSummary {
    utc_sec: number;
    chart_ms: number;
    seq_in_sec: number;
    bid: number;
    ask: number;
  }

  export interface TickBatchEvent {
    symbol: string;
    digits: number;
    count: number;
    first_utc_sec: number;
    last_utc_sec: number;
    last_chart_ms: number;
    last_bid: number;
    last_ask: number;
    state: ReplayPlaybackState;
  }

  export interface ReplayStateEvent {
    previous: ReplayPlaybackState;
    current: ReplayPlaybackState;
    utc_sec: number;
    chart_ms: number;
  }

  export interface HotkeyPressedEvent {
    commandId: string;
    key: string;
    ctrl: boolean;
    shift: boolean;
    alt: boolean;
  }

  export interface BeforeSeekContext {
    from_utc_sec: number;
    target_utc_sec: number;
    opts: SeekOpts;
  }

  export type InterceptDecision =
    | { action: "continue" }
    | { action: "cancel"; reason: string };

  export interface ChartObjectSpec {
    id: string;
    type: "vline" | "hline" | "trend" | "rect" | "text" | "label";
    chart_tf?: string;
    time_chart_sec: number;
    price?: number;
    time2_chart_sec?: number;
    price2?: number;
    color: string;
    style?: "solid" | "dash" | "dot" | "dashdot";
    width?: number;
    hidden?: boolean;
    selectable?: boolean;
    back?: boolean;
    text?: string;
  }

  export interface ExportedDrawing {
    name: string;
    type: string;
    chart_tf: string;
    time_chart_sec: number;
    price: number;
    time2_chart_sec?: number;
    price2?: number;
    color?: string;
    style?: string;
    width?: number;
    text?: string;
    [key: string]: unknown;
  }

  export interface ScreenshotOptions {
    width?: number;
    height?: number;
    align?: "left" | "right";
  }

  export interface StitchSegmentDescriptor {
    fileToken: string;
    fromDay: number;
    toDay: number;
    digits: number;
  }

  export interface StitchPlanDescriptor {
    symbol: string;
    digits: number;
    segments: StitchSegmentDescriptor[];
  }

  export interface TimeProjectorDescriptor {
    modeId: string;
    ianaZone?: string;
    extraOffsetMinutes?: number;
    fixedOffsetMinutes?: number;
  }

  export type DeclarativeNode =
    | { kind: "badge"; id?: string; text: string; tone?: "neutral" | "positive" | "negative" | "warning" }
    | { kind: "text"; id?: string; text: string; muted?: boolean; mono?: boolean }
    | { kind: "button"; id: string; label: string; variant?: "primary" | "secondary" | "ghost"; disabled?: boolean; action?: string }
    | { kind: "segmented"; id: string; value: string; options: Array<{ value: string; label: string }>; action?: string }
    | { kind: "checkbox"; id: string; label: string; checked: boolean; action?: string }
    | { kind: "input"; id: string; label?: string; value: string; placeholder?: string; inputType?: "text" | "number"; action?: string }
    | { kind: "select"; id: string; label?: string; value: string; options: Array<{ value: string; label: string }>; action?: string }
    | { kind: "row-list"; id?: string; rows: Array<{ id: string; cells: string[]; action?: string }> }
    | { kind: "stack"; id?: string; direction?: "row" | "column"; gap?: number; children: DeclarativeNode[] };

  export interface FileFilter {
    name: string;
    extensions: string[];
  }

  export interface DirEntryInfo {
    name: string;
    isDir: boolean;
    size: number;
  }

  export interface FsStat {
    name: string;
    size: number;
    isDir: boolean;
  }

  export interface TzConversionResult {
    utc_sec: number;
    chart_sec: number;
    chart_ms: number;
    offset_minutes: number;
    date_iso: string;
    time_hms: string;
  }

  export interface ReplayApi {
    /** Requires `data:read`. */
    state(): ReplaySnapshot;
    /** Requires `data:read`. */
    getCursor(): ReplayCursor | null;
    /** Requires `replay:control`. */
    play(): void;
    /** Requires `replay:control`. */
    pause(): void;
    /** Requires `replay:control`. */
    setSpeed(speed: number): void;
    /** Requires `replay:control`. */
    step(ticks: number): void;
    /** Requires `replay:control`. */
    stepBars(bars: number, tfSeconds: number): void;
    /** Requires `replay:control`. */
    seekUtc(utcSec: number, opts?: SeekOpts): void;
    /** Requires `replay:control`. */
    restoreCursor(cursor: ReplayCursor): void;
  }

  export interface ChartApi {
    /** Requires `chart:draw`. Object is namespaced under `CR_PLG_<namespace>_<id>`. */
    setObject(namespace: string, obj: ChartObjectSpec): void;
    /** Requires `chart:draw`. */
    deleteObject(namespace: string, id: string): void;
    /** Requires `chart:draw`. */
    clearNamespace(namespace: string): void;
    /** Requires `chart:drawings`. */
    exportDrawings(): ExportedDrawing[];
    /** Requires `chart:drawings`. */
    importDrawings(drawings: ExportedDrawing[], replaceAll?: boolean): void;
    /** Requires `chart:template`. */
    saveTemplate(chartTf: string): Uint8Array;
    /** Requires `chart:template`. */
    applyTemplate(chartTf: string, bytes: Uint8Array): void;
    /** Requires `chart:snap`. Returns PNG bytes or base64 data URI string. */
    screenshot(chartTf: string, opts?: ScreenshotOptions): string;
  }

  export interface KernelApi {
    /** Requires `kernel:data-provider`. Installs a native Rust `StitchedDataProvider`. */
    registerDataProvider(plan: StitchPlanDescriptor): Disposer;
    /** Requires `kernel:time-projector`. Core `MonotonicGuard` (`5310`) remains active underneath. */
    registerTimeProjector(projector: TimeProjectorDescriptor): Disposer;
  }

  export interface UiApi {
    /** Requires `ui:slots`. Renders a declarative widget tree into a contributed slot widget. */
    render(widgetId: string, spec: DeclarativeNode): void;
    /** Requires `ui:slots`. Sends a JSON payload to a contributed `iframe` widget. */
    post(widgetId: string, message: unknown): void;
    /** Requires `ui:slots`. Subscribes to messages from declarative actions or `iframe` RPC. */
    onMessage(widgetId: string, handler: (message: unknown) => void): Disposer;
  }

  export interface StorageApi {
    /** Requires `storage:own`. */
    get<T = unknown>(key: string): T | null;
    /** Requires `storage:own`. */
    set<T = unknown>(key: string, value: T): void;
    /** Requires `storage:own`. */
    getBytes(key: string): Uint8Array | null;
    /** Requires `storage:own`. */
    setBytes(key: string, bytes: Uint8Array): void;
  }

  export interface FsApi {
    /** Requires `fs:ask`. Prompts user to choose a file to read; returns opaque `fileToken` or null. */
    pickOpen(filters?: FileFilter[]): string | null;
    /** Requires `fs:ask`. Prompts user to choose a file destination; returns opaque `fileToken` or null. */
    pickSave(defaultName: string, filters?: FileFilter[]): string | null;
    /** Requires `fs:ask`. Prompts user to choose a directory; returns opaque `dirToken` or null. */
    pickFolder(): string | null;
    /** Requires `fs:ask`. Lists files inside a consented `dirToken`. */
    listDir(dirToken: string, opts?: { recursive?: boolean; extension?: string }): DirEntryInfo[];
    /** Requires `fs:ask`. Reads entire consented `fileToken`. */
    readPicked(fileToken: string): Uint8Array;
    /** Requires `fs:ask`. Reads a byte slice `[offset, offset + len)` from a consented `fileToken`. */
    readSlice(fileToken: string, offset: number, len: number): Uint8Array;
    /** Requires `fs:ask`. Atomically writes a consented `fileToken` (`*.tmp -> sync -> rename`). */
    writeAtomic(fileToken: string, bytes: Uint8Array): void;
    /** Requires `fs:ask`. Atomically writes `relPath` inside consented `dirToken`. */
    writeAtomicInDir(dirToken: string, relPath: string, bytes: Uint8Array): void;
    /** Requires `fs:ask`. Reads `relPath` inside consented `dirToken`. */
    readInDir(dirToken: string, relPath: string): Uint8Array;
    /** Requires `fs:ask`. Copies `srcRel` to `dstRel` inside consented `dirToken`. */
    copyInDir(dirToken: string, srcRel: string, dstRel: string): void;
    /** Requires `fs:ask`. Removes `relPath` inside consented `dirToken`. */
    removeInDir(dirToken: string, relPath: string): void;
    /** Requires `fs:ask`. Returns metadata (`name`, `size`, `isDir`) for a file token, dir token, or `dirToken::relPath`. */
    stat(token: string): FsStat;
  }

  export interface CryptoApi {
    /** Returns lowercase hex SHA-256 digest of `bytes`. */
    sha256(bytes: Uint8Array): string;
  }

  export interface TzApi {
    /** Pure Rust `chrono-tz` UTC-to-IANA conversion primitive. Requires `time:read` or any time permission. */
    convert(utcSec: number, ianaZone: string, extraOffsetMinutes?: number): TzConversionResult;
  }

  export interface HookFilterOptions {
    priority?: number;
  }

  export interface SessionCollectPayload {
    cursor: ReplayCursor | null;
    plugins: Record<string, unknown>;
  }

  export interface ExportCollectSection {
    pluginId: string;
    title: string;
    kind: "table" | "cards" | "html" | "markdown";
    data: unknown;
  }

  export interface ExportCollectPayload {
    sections: ExportCollectSection[];
    trades?: unknown[];
  }

  export interface WindowsApi {
    /** Requires `window:create`. Max 4 sibling windows per plugin; auto-closed on disable/reload/crash. */
    create(spec: {
      id: string;
      entry?: string;
      kind?: "toast" | "floating" | "anchored-panel" | "edge-overlay" | "modal";
      width?: number;
      height?: number;
      offsetX?: number;
      offsetY?: number;
      title?: string;
    }): string;
    update(winId: string, patch: { width?: number; height?: number; visible?: boolean; offsetX?: number; offsetY?: number }): void;
    post(winId: string, message: unknown): void;
    close(winId: string): void;
  }

  export interface HotkeysApi {
    /** Requires `hotkey:register`. Dynamically registers an action across Hotkey Profiles & router. */
    register(spec: {
      id: string;
      label: string;
      group?: string;
      defaultKey?: string;
      allowInCollapsed?: boolean;
    }): void;
    unregister(actionId: string): void;
    list(): Array<{ pluginId: string; actionId: string; label: string; group: string; key: string; allowInCollapsed: boolean }>;
  }

  export interface WorkspaceApi {
    /** Requires `storage:own`. Returns active save-centric workspace summary. */
    info(): { root: string | null; activeSave: string | null };
    writeSaveFile(relPath: string, bytes: Uint8Array): void;
    readSaveFile(relPath: string): Uint8Array | null;
    /** Requires `chart:snap`. Writes raw PNG bytes directly into `<active_save>/snapshots/`. */
    saveSnapshotPng(name: string, pngBytes: Uint8Array): string;
  }

  export interface DbApi {
    /** Requires `db:own`. Opt-in sandboxed indexed table store. */
    get<T = unknown>(table: string, key: string): T | null;
    set<T = unknown>(table: string, key: string, value: T): void;
    delete(table: string, key: string): void;
    queryPrefix<T = unknown>(table: string, prefix: string): Array<{ key: string; value: T }>;
  }

  export interface TraceApi {
    span(event: string, payload?: unknown): void;
  }

  export interface NetApi {
    /** Requires `net:fetch` (default OFF, explicit domain allowlist required). */
    fetch(url: string, opts?: unknown): unknown;
  }

  export interface WorkersApi {
    runChunked<T, R>(items: T[], chunkSize: number, fn: (slice: T[], offset: number) => R): R[];
  }

  export interface MigrationsApi {
    onUpgrade(targetVersion: number, fn: (fromVersion: number, toVersion: number) => void): number;
  }

  export interface CordisContext {
    readonly pluginId: string;

    /** Registers a versioned service in the Cordis DI registry (auto-removed on unload). */
    provide<T = unknown>(serviceName: string, api: T): Disposer;
    /** Resolves an injected service declared in `manifest.inject`, or null if optional and absent. */
    inject<T = unknown>(serviceName: string): T | null;
    /** Checks if a service is currently registered and active. */
    has(serviceName: string): boolean;

    /** Registers a tracked effect; returned disposer runs strictly in LIFO order on unload/reload. */
    effect(fn: () => void | Disposer): Disposer;

    /** Subscribes to an action event (`tick.batch`, `replay.state`, `session.restore`, `hotkey.pressed`, `onBeforeClose`). */
    on<T = unknown>(event: string, handler: (payload: T) => void): Disposer;
    /** Emits an event to registered action listeners. */
    emit<T = unknown>(event: string, payload: T): void;
    /** Registers a priority-ordered waterfall filter (`session.collect`, `export.collect`). */
    filter<T = unknown>(hook: string, handler: (value: T) => T, opts?: HookFilterOptions): Disposer;
    /** Invokes a waterfall filter chain across plugins. */
    applyFilter<T = unknown>(hook: string, initialValue: T): T;
    /** Registers a bail/veto interceptor (e.g. `beforeSeek`). */
    intercept<T = unknown>(guard: string, handler: (ctx: T) => InterceptDecision): Disposer;

    /** Registers a command handler for a manifest-contributed command ID. */
    command(commandId: string, handler: (args?: unknown) => void): Disposer;
    /** Shows a quiet toast notice in the shell. */
    notice(text: string): void;

    setTimeout(fn: () => void, ms: number): number;
    clearTimeout(id: number): void;
    setInterval(fn: () => void, ms: number): number;
    clearInterval(id: number): void;

    readonly replay: ReplayApi;
    readonly chart: ChartApi;
    readonly kernel: KernelApi;
    readonly ui: UiApi;
    readonly storage: StorageApi;
    readonly fs: FsApi;
    readonly crypto: CryptoApi;
    readonly tz: TzApi;
    readonly windows: WindowsApi;
    readonly hotkeys: HotkeysApi;
    readonly workspace: WorkspaceApi;
    readonly db: DbApi;
    readonly trace: TraceApi;
    readonly net: NetApi;
    readonly workers: WorkersApi;
    readonly migrations: MigrationsApi;
  }

  /** Plugin entrypoint exported as `export default function apply(ctx: CordisContext): void` */
  export type PluginApply = (ctx: CordisContext) => void | Disposer;
}

export {};
