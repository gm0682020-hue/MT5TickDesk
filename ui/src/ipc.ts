import type {
  AnchorState,
  AppSettings,
  AppUpdateInfo,
  BackupSummary,
  BridgeStatusDto,
  CtfProfileDto,
  DrawerLayout,
  DynamicHotkeyEntry,
  EaSyncStatus,
  FileFilter,
  FocusWidgetEvent,
  IframeMessageEvent,
  JournalToastToken,
  LocalCtfEntry,
  MemoryGovernorSnapshot,
  OfficialPluginUpdateItem,
  OutboxFailureInfo,
  PickedFileResult,
  PluginInspectorSnapshot,
  PluginSummaryDto,
  PluginsChangedEvent,
  ReloadReport,
  RemoteInstallPreview,
  ReplaySnapshot,
  SavePluginsConfig,
  SessionSavedEvent,
  SlotUpdateEvent,
  TickCursor,
  TickSnapshotEvent,
  ToastNoticeEvent,
  TraceSpan,
  UpdateStatusDto,
  WindowMode,
  WindowModeState,
  WorkspaceBackupEntry,
  WorkspaceSaveSummary,
  WorkspaceStatusDto,
} from './types';

type UnlistenFn = () => void;

export function isTauriRuntime(): boolean {
  return (
    typeof window !== 'undefined' &&
    '__TAURI_INTERNALS__' in (window as unknown as Record<string, unknown>)
  );
}

// Browser preview fallback state so `vite dev` / headless browser renders cleanly
const previewState: {
  snapshot: ReplaySnapshot;
  bridge: BridgeStatusDto;
  windowMode: WindowModeState;
  plugins: PluginSummaryDto[];
  inspector: PluginInspectorSnapshot[];
} = {
  snapshot: {
    state: 'Idle',
    symbol: null,
    digits: 5,
    speed: 5,
    speed_mode: 'time',
    speed_value: 5,
    utc_sec: 1739541731,
    chart_ms: 1739541731000,
    seq_in_sec: 0,
    bid: null,
    ask: null,
    total_ticks_emitted: 0,
    clamped_5310_count: 0,
    day: 0,
    start_day: 0,
    end_day: 0,
    in_flight_batches: 0,
  },
  bridge: {
    status: 'Disconnected',
    commonPath: null,
    symbol: null,
    chartIds: [],
    m1Bars: null,
    activeTimerMs: null,
    lastHeartbeatMs: null,
  },
  windowMode: {
    mode: 'WorkspaceHome',
    width: 920,
    height: 620,
    x: 120,
    y: 80,
    collapsed: false,
    drawerLayout: 'stacked',
    anchored: false,
    topmost: false,
  },
  plugins: [],
  inspector: [],
};

const previewListeners = new Map<string, Set<(payload: unknown) => void>>();

function emitPreviewEvent(event: string, payload: unknown): void {
  const handlers = previewListeners.get(event);
  if (!handlers) return;
  for (const fn of handlers) {
    fn(payload);
  }
}

async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauriRuntime()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(cmd, args);
  }
  return previewInvoke<T>(cmd, args);
}

async function previewInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  switch (cmd) {
    case 'replay_snapshot':
      return { ...previewState.snapshot } as T;
    case 'replay_scan_local_ctfs':
      return [] as T;
    case 'replay_start_simulation': {
      const path = String(args?.path ?? 'SAMPLE.ctf');
      const base = path.split(/[\\/]/).pop()?.replace(/\.ctf$/i, '') || 'EURUSD';
      previewState.snapshot = {
        ...previewState.snapshot,
        state: 'Paused',
        symbol: base.toUpperCase(),
        bid: 1.08425,
        ask: 1.08432,
      };
      return { ...previewState.snapshot } as T;
    }
    case 'replay_open_chart':
      return null as T;
    case 'replay_open_ctf': {
      const path = String(args?.path ?? 'SAMPLE.ctf');
      const base = path.split(/[\\/]/).pop()?.replace(/\.ctf$/i, '') || 'EURUSD';
      previewState.snapshot = {
        ...previewState.snapshot,
        state: 'Paused',
        symbol: base.toUpperCase(),
        bid: 1.08425,
        ask: 1.08432,
      };
      return { ...previewState.snapshot } as T;
    }
    case 'replay_play_pause': {
      if (!previewState.snapshot.symbol) {
        return { ...previewState.snapshot } as T;
      }
      previewState.snapshot = {
        ...previewState.snapshot,
        state: previewState.snapshot.state === 'Playing' ? 'Paused' : 'Playing',
      };
      return { ...previewState.snapshot } as T;
    }
    case 'replay_step': {
      const ticks = Number(args?.ticks ?? 1);
      const bars = Number(args?.bars ?? 0);
      const tfSec = Number(args?.tfSeconds ?? 60);
      const deltaSec = bars > 0 ? bars * tfSec : Math.max(1, ticks);
      previewState.snapshot = {
        ...previewState.snapshot,
        state: 'Paused',
        utc_sec: previewState.snapshot.utc_sec + deltaSec,
        chart_ms: previewState.snapshot.chart_ms + deltaSec * 1000,
        total_ticks_emitted: previewState.snapshot.total_ticks_emitted + Math.max(1, ticks),
      };
      return { ...previewState.snapshot } as T;
    }
    case 'replay_set_speed': {
      const speed = Math.min(500, Math.max(0.25, Number(args?.speed ?? 5)));
      previewState.snapshot = {
        ...previewState.snapshot,
        speed,
        speed_mode: 'time',
        speed_value: speed,
      };
      return { ...previewState.snapshot } as T;
    }
    case 'replay_set_speed_mode': {
      const mode = String(args?.mode ?? 'time') === 'ticks' ? 'ticks' : 'time';
      const maxVal = mode === 'ticks' ? 500 : 3600;
      const minVal = mode === 'ticks' ? 0.5 : 0.25;
      const val = Math.min(maxVal, Math.max(minVal, Number(args?.value ?? 5)));
      previewState.snapshot = {
        ...previewState.snapshot,
        speed: val,
        speed_mode: mode,
        speed_value: val,
      };
      return { ...previewState.snapshot } as T;
    }
    case 'replay_seek_utc': {
      const utcSec = Number(args?.utcSec ?? previewState.snapshot.utc_sec);
      previewState.snapshot = {
        ...previewState.snapshot,
        state: args?.pauseAfter === false ? previewState.snapshot.state : 'Paused',
        utc_sec: utcSec,
        chart_ms: utcSec * 1000,
      };
      return { ...previewState.snapshot } as T;
    }
    case 'replay_get_cursor':
      return null as T;
    case 'replay_restore_cursor':
      return { ...previewState.snapshot } as T;
    case 'app_settings_get':
      return {
        tzMode: 'NY_CLOSE_EET',
        customTzOffsetMinutes: 0,
        lastCtfPath: null,
        lastTimeframe: 'M5',
        lastWarmupDays: 7,
        journalX: null,
        journalY: null,
        journalTopmost: true,
      } as T;
    case 'replay_set_timezone':
      return {
        tzMode: String(args?.mode ?? 'NY_CLOSE_EET'),
        customTzOffsetMinutes: Number(args?.customOffsetMinutes ?? 0),
        lastCtfPath: null,
        lastTimeframe: 'M5',
        lastWarmupDays: 7,
        journalX: null,
        journalY: null,
        journalTopmost: true,
      } as T;
    case 'logs_list':
      return [] as T;
    case 'logs_clear':
    case 'log_ui_event':
    case 'input_focus_set':
    case 'dock_toast_hide':
    case 'jump_emit_hook':
      return null as T;
    case 'logs_export_text':
    case 'logs_open_dir':
      return '' as T;
    case 'trace_get_full_mode':
    case 'trace_set_full_mode':
      return Boolean(args?.enabled ?? false) as T;
    case 'trace_export_diagnostic_zip':
      return null as T;
    case 'memory_governor_get':
      return {
        totalPluginHeapBytes: 0,
        budgetBytes: 1024 * 1024 * 1024,
        pressure: 'Normal',
        perPlugin: [],
      } as T;
    case 'hotkey_list_dynamic':
      return [] as T;
    case 'dock_toast_show':
    case 'journal_commit_trade_hook':
      return null as T;
    case 'workspace_status':
    case 'workspace_set_root':
    case 'workspace_set_auto_save':
      return {
        root: 'Documents/MT5TickDesk_Workspace',
        activeSave: null,
        autoSaveIntervalSec: 60,
        keepBackups: 10,
        lastAutoSaveUtc: null,
        saves: [],
        templates: [],
      } as T;
    case 'workspace_list_backups':
    case 'workspace_list_snapshots':
      return [] as T;
    case 'save_plugins_config_get':
      return {
        dockStyleId: 'swiss-crisp',
        dockPresets: [
          {
            id: 'swiss-crisp',
            name: 'Swiss Crisp',
            heightPx: 48,
            fontScale: 1.05,
            iconSizePx: 17,
            paddingX: 12,
            radiusPx: 12,
            opacity: 0.98,
            railThicknessPx: 4,
            accentHex: '#171717',
          },
        ],
        plugins: {},
      } as T;
    case 'save_plugins_config_set':
      return null as T;
    case 'plugin_icon_data_url':
      return null as T;
    case 'journal_window_toggle':
      return Boolean(args?.open ?? true) as T;
    case 'journal_window_set_topmost':
      return Boolean(args?.enabled ?? true) as T;
    case 'journal_window_set_compact':
      return Boolean(args?.compact ?? false) as T;
    case 'window_set_mode': {
      const mode = (args?.mode as WindowMode) ?? previewState.windowMode.mode;
      const collapsed = Boolean(args?.collapsed ?? false);
      const drawerLayout = (args?.drawerLayout as DrawerLayout) ?? previewState.windowMode.drawerLayout;
      const extraBar = Boolean(args?.hasBarPlugins) && !collapsed;
      const speedTray = Boolean(args?.speedPopoverOpen);
      const helpTray = Boolean(args?.helpPopoverOpen) && !collapsed;
      const dims: Record<WindowMode, [number, number]> = {
        WorkspaceHome: [920, 620],
        FocusBar: [
          collapsed ? 492 : extraBar ? 660 : 560,
          collapsed
            ? speedTray ? 200 : 62
            : helpTray ? (extraBar ? 256 : 216) : speedTray ? (extraBar ? 260 : 220) : extraBar ? 108 : 66,
        ],
        FocusBarWithDrawer:
          drawerLayout === 'dock' ? [276, 444] : [660, extraBar ? 460 : 416],
        StudioModal: [1080, 720],
      };
      const [width, height] = dims[mode];
      previewState.windowMode = {
        ...previewState.windowMode,
        mode,
        collapsed,
        drawerLayout,
        width,
        height,
      };
      return { ...previewState.windowMode } as T;
    }
    case 'window_fit_focus_size': {
      if (previewState.windowMode.mode === 'FocusBar') {
        if (typeof args?.height === 'number') {
          previewState.windowMode.height = Math.max(48, Math.min(560, Math.ceil(args.height)));
        }
        if (typeof args?.width === 'number') {
          previewState.windowMode.width = Math.max(260, Math.min(920, Math.ceil(args.width)));
        }
      }
      return null as T;
    }
    case 'window_set_anchor': {
      const enabled = Boolean(args?.enabled);
      previewState.windowMode.anchored = enabled;
      return {
        anchored: enabled,
        mt5Found: false,
        reason: enabled ? 'Browser preview mode (Win32 HWND unavailable)' : null,
      } as T;
    }
    case 'window_set_topmost': {
      const enabled = Boolean(args?.enabled);
      previewState.windowMode.topmost = enabled;
      return { topmost: enabled } as T;
    }
    case 'bridge_status':
      return { ...previewState.bridge } as T;
    case 'bridge_set_common_path': {
      previewState.bridge = {
        ...previewState.bridge,
        commonPath: String(args?.path ?? ''),
      };
      return { ...previewState.bridge } as T;
    }
    case 'plugins_list':
      return [...previewState.plugins] as T;
    case 'plugin_inspector':
      return [...previewState.inspector] as T;
    case 'plugin_toggle':
    case 'plugin_reload':
    case 'plugin_install':
    case 'plugin_uninstall':
      return null as T;
    case 'plugin_rpc':
      return { ok: true } as T;
    case 'plugin_iframe_asset':
      return '<!doctype html><html><body></body></html>' as T;
    case 'fs_pick_open':
    case 'fs_pick_save':
    case 'fs_pick_folder':
      return null as T;
    default:
      throw new Error(`Unknown preview IPC command: ${cmd}`);
  }
}

export async function listenEvent<T>(
  event: string,
  handler: (payload: T) => void
): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    const { listen } = await import('@tauri-apps/api/event');
    return listen<T>(event, (evt) => handler(evt.payload));
  }
  let set = previewListeners.get(event);
  if (!set) {
    set = new Set();
    previewListeners.set(event, set);
  }
  const wrapped = (payload: unknown) => handler(payload as T);
  set.add(wrapped);
  return () => {
    set?.delete(wrapped);
  };
}

export const ipc = {
  replaySnapshot: () => tauriInvoke<ReplaySnapshot>('replay_snapshot'),
  replayScanLocalCtfs: (extraDir?: string) =>
    tauriInvoke<LocalCtfEntry[]>('replay_scan_local_ctfs', extraDir ? { extraDir } : {}),
  replayInspectCtfProfile: (path: string) =>
    tauriInvoke<CtfProfileDto>('replay_inspect_ctf_profile', { path }),
  replayRetryFailedOutbox: () => tauriInvoke<number>('replay_retry_failed_outbox'),
  replayStartSimulation: (opts: {
    path: string;
    startDate?: string;
    timeframe?: string;
    warmupDays?: number;
    tzMode?: string;
    customTzOffsetMinutes?: number;
    sessionName?: string;
    createNewSession?: boolean;
  }) => tauriInvoke<ReplaySnapshot>('replay_start_simulation', opts),
  replayOpenChart: (timeframe: string) =>
    tauriInvoke<null>('replay_open_chart', { timeframe }),
  replayOpenCtf: (path: string) => tauriInvoke<ReplaySnapshot>('replay_open_ctf', { path }),
  replayPlayPause: () => tauriInvoke<ReplaySnapshot>('replay_play_pause'),
  replayStep: (opts: { ticks?: number; bars?: number; tfSeconds?: number; barEnd?: boolean }) =>
    tauriInvoke<ReplaySnapshot>('replay_step', opts),
  replaySetSpeed: (speed: number) => tauriInvoke<ReplaySnapshot>('replay_set_speed', { speed }),
  replaySetSpeedMode: (mode: 'time' | 'ticks', value: number) =>
    tauriInvoke<ReplaySnapshot>('replay_set_speed_mode', { mode, value }),
  replaySeekUtc: (utcSec: number, pauseAfter = true, bulk = true) =>
    tauriInvoke<ReplaySnapshot>('replay_seek_utc', { utcSec, pauseAfter, bulk }),
  replayGetCursor: () => tauriInvoke<TickCursor | null>('replay_get_cursor'),
  replayRestoreCursor: (cursor: TickCursor) =>
    tauriInvoke<ReplaySnapshot>('replay_restore_cursor', { cursor }),

  appSettingsGet: () => tauriInvoke<AppSettings>('app_settings_get'),
  appSettingsUpdate: (patch: Partial<AppSettings>) =>
    tauriInvoke<AppSettings>('app_settings_update', { patch }),
  replaySetTimezone: (mode: string, customOffsetMinutes = 0) =>
    tauriInvoke<AppSettings>('replay_set_timezone', { mode, customOffsetMinutes }),

  logsList: (params?: {
    limit?: number;
    level?: string;
    source?: string;
    pluginId?: string;
    replayDate?: string;
    query?: string;
  }) => tauriInvoke<TraceSpan[]>('logs_list', params ?? {}),
  logsClear: () => tauriInvoke<null>('logs_clear'),
  logsExportText: () => tauriInvoke<string>('logs_export_text'),
  logsOpenDir: () => tauriInvoke<string>('logs_open_dir'),
  logUiEvent: (level: 'INFO' | 'WARN' | 'ERROR' | 'DEBUG', message: string, source = 'ui', meta?: unknown) =>
    tauriInvoke<null>('log_ui_event', { level, source, message, meta }),
  traceSetFullMode: (enabled: boolean) => tauriInvoke<boolean>('trace_set_full_mode', { enabled }),
  traceGetFullMode: () => tauriInvoke<boolean>('trace_get_full_mode'),
  traceExportDiagnosticZip: (includeTrades = false) =>
    tauriInvoke<string | null>('trace_export_diagnostic_zip', { includeTrades }),

  memoryGovernorGet: () => tauriInvoke<MemoryGovernorSnapshot>('memory_governor_get'),
  inputFocusSet: (focused: boolean) => tauriInvoke<null>('input_focus_set', { focused }),
  hotkeyListDynamic: () => tauriInvoke<DynamicHotkeyEntry[]>('hotkey_list_dynamic'),
  dockToastShow: (tokens: JournalToastToken[], durationMs = 2000) =>
    tauriInvoke<null>('dock_toast_show', { tokens, durationMs }),
  dockToastHide: () => tauriInvoke<null>('dock_toast_hide'),
  journalCommitTradeHook: (tokens: JournalToastToken[]) =>
    tauriInvoke<null>('journal_commit_trade_hook', { tokens }),
  jumpEmitHook: (phase: 'before' | 'after', payload?: unknown) =>
    tauriInvoke<null>('jump_emit_hook', { phase, payload }),

  workspaceStatus: () => tauriInvoke<WorkspaceStatusDto>('workspace_status'),
  workspaceSetRoot: (rootPath: string) => tauriInvoke<WorkspaceStatusDto>('workspace_set_root', { rootPath }),
  workspaceSetAutoSave: (intervalSec: number, keepBackups: number) =>
    tauriInvoke<WorkspaceStatusDto>('workspace_set_auto_save', { intervalSec, keepBackups }),
  workspaceCreateSave: (name: string, templateName?: string) =>
    tauriInvoke<WorkspaceSaveSummary>('workspace_create_save', { name, templateName }),
  workspaceSwitchSave: (name: string) => tauriInvoke<WorkspaceSaveSummary>('workspace_switch_save', { name }),
  workspaceRenameSave: (oldName: string, newName: string) =>
    tauriInvoke<WorkspaceSaveSummary>('workspace_rename_save', { oldName, newName }),
  workspaceDeleteSave: (name: string, deleteSnapshots: boolean) =>
    tauriInvoke<string | null>('workspace_delete_save', { name, deleteSnapshots }),
  workspaceOpenSaveDir: (name?: string) =>
    tauriInvoke<string>('workspace_open_save_dir', name ? { name } : {}),
  workspaceSaveTemplate: (name: string, payload: unknown) =>
    tauriInvoke<string>('workspace_save_template', { name, payload }),
  workspaceCheckpointNow: () => tauriInvoke<WorkspaceBackupEntry>('workspace_checkpoint_now'),
  workspaceListBackups: (name?: string) =>
    tauriInvoke<WorkspaceBackupEntry[]>('workspace_list_backups', name ? { name } : {}),
  workspaceRestoreBackup: (backupId: string) =>
    tauriInvoke<null>('workspace_restore_backup', { backupId }),
  workspaceListSnapshots: (name?: string) =>
    tauriInvoke<string[]>('workspace_list_snapshots', name ? { name } : {}),

  savePluginsConfigGet: (name?: string) =>
    tauriInvoke<SavePluginsConfig>('save_plugins_config_get', name ? { name } : {}),
  savePluginsConfigSet: (cfg: SavePluginsConfig, name?: string) =>
    tauriInvoke<null>('save_plugins_config_set', { cfg, ...(name ? { name } : {}) }),

  journalWindowToggle: (open?: boolean) =>
    tauriInvoke<boolean>('journal_window_toggle', open === undefined ? {} : { open }),
  journalWindowSetTopmost: (enabled: boolean) =>
    tauriInvoke<boolean>('journal_window_set_topmost', { enabled }),
  journalWindowSetCompact: (compact: boolean) =>
    tauriInvoke<boolean>('journal_window_set_compact', { compact }),

  windowSetMode: (
    mode: WindowMode,
    opts?: {
      collapsed?: boolean;
      drawerLayout?: DrawerLayout;
      hasBarPlugins?: boolean;
      speedPopoverOpen?: boolean;
      helpPopoverOpen?: boolean;
      tooltipPopoverOpen?: boolean;
    }
  ) => tauriInvoke<WindowModeState>('window_set_mode', { mode, ...opts }),
  windowFitFocusSize: (height: number, width?: number) =>
    tauriInvoke<null>('window_fit_focus_size', width === undefined ? { height } : { height, width }),
  windowSetAnchor: (enabled: boolean) =>
    tauriInvoke<AnchorState>('window_set_anchor', { enabled }),
  windowSetTopmost: (enabled: boolean) =>
    tauriInvoke<{ topmost: boolean }>('window_set_topmost', { enabled }),

  bridgeStatus: () => tauriInvoke<BridgeStatusDto>('bridge_status'),
  bridgeSetCommonPath: (path: string) =>
    tauriInvoke<BridgeStatusDto>('bridge_set_common_path', { path }),

  pluginsList: () => tauriInvoke<PluginSummaryDto[]>('plugins_list'),
  pluginToggle: (pluginId: string, enabled: boolean) =>
    tauriInvoke<PluginInspectorSnapshot>('plugin_toggle', { pluginId, enabled }),
  pluginReload: (pluginId: string) =>
    tauriInvoke<ReloadReport>('plugin_reload', { pluginId }),
  pluginInstall: (sourcePath: string) =>
    tauriInvoke<PluginInspectorSnapshot>('plugin_install', { sourcePath }),
  pluginInstallMtdplug: (mtdplugPath: string, expectedSha256?: string) =>
    tauriInvoke<PluginInspectorSnapshot>('plugin_install_mtdplug', { mtdplugPath, expectedSha256 }),
  pluginPreviewRemote: (url: string, patToken?: string) =>
    tauriInvoke<RemoteInstallPreview>('plugin_preview_remote', { url, patToken }),
  pluginInstallRemote: (params: {
    packageUrl: string;
    expectedId: string;
    expectedSha256: string;
    patToken?: string;
    approvedPermissions?: string[];
  }) => tauriInvoke<PluginInspectorSnapshot>('plugin_install_remote', params),
  pluginIconDataUrl: (pluginId: string) =>
    tauriInvoke<string | null>('plugin_icon_data_url', { pluginId }),
  pluginAssetDataUrl: (pluginId: string, relPath: string) =>
    tauriInvoke<string | null>('plugin_asset_data_url', { pluginId, relPath }),
  hotkeyDispatchLocal: (key: string, ctrl: boolean, shift: boolean, alt: boolean) =>
    tauriInvoke<boolean>('hotkey_dispatch_local', { key, ctrl, shift, alt }),
  pluginUninstall: (pluginId: string) =>
    tauriInvoke<null>('plugin_uninstall', { pluginId }),
  pluginInspector: (pluginId?: string) =>
    tauriInvoke<PluginInspectorSnapshot[]>('plugin_inspector', pluginId ? { pluginId } : {}),
  pluginRpc: (params: {
    pluginId: string;
    widgetId?: string;
    commandId?: string;
    message?: unknown;
  }) => tauriInvoke<{ ok: boolean }>('plugin_rpc', params),
  pluginIframeAsset: (pluginId: string, entry: string) =>
    tauriInvoke<string>('plugin_iframe_asset', { pluginId, entry }),

  fsPickOpen: (filters?: FileFilter[], title?: string) =>
    tauriInvoke<PickedFileResult | null>('fs_pick_open', { filters, title }),
  fsPickSave: (defaultName?: string, filters?: FileFilter[], title?: string) =>
    tauriInvoke<PickedFileResult | null>('fs_pick_save', { defaultName, filters, title }),
  fsPickFolder: (title?: string) =>
    tauriInvoke<PickedFileResult | null>('fs_pick_folder', { title }),

  listenTickSnapshot: (fn: (e: TickSnapshotEvent) => void) =>
    listenEvent<TickSnapshotEvent>('replay:tick_snapshot', fn),
  listenBridgeStatus: (fn: (e: BridgeStatusDto) => void) =>
    listenEvent<BridgeStatusDto>('bridge:status', fn),
  listenSessionSaved: (fn: (e: SessionSavedEvent) => void) =>
    listenEvent<SessionSavedEvent>('session:saved', fn),
  listenPluginsChanged: (fn: (e: PluginsChangedEvent) => void) =>
    listenEvent<PluginsChangedEvent>('plugins:changed', fn),
  listenSlotUpdate: (fn: (e: SlotUpdateEvent) => void) =>
    listenEvent<SlotUpdateEvent>('plugin:slot_update', fn),
  listenIframeMsg: (fn: (e: IframeMessageEvent) => void) =>
    listenEvent<IframeMessageEvent>('plugin:iframe_msg', fn),
  listenToastNotice: (fn: (e: ToastNoticeEvent) => void) =>
    listenEvent<ToastNoticeEvent>('toast:notice', fn),
  listenFocusWidget: (fn: (e: FocusWidgetEvent) => void) =>
    listenEvent<FocusWidgetEvent>('ui:focus_widget', fn),
  listenSettingsChanged: (fn: (e: AppSettings) => void) =>
    listenEvent<AppSettings>('settings:changed', fn),
  listenDockToastShow: (fn: (e: { tokens: JournalToastToken[]; durationMs?: number }) => void) =>
    listenEvent<{ tokens: JournalToastToken[]; durationMs?: number }>('dock:toast_show', fn),
  listenWorkspaceChanged: (fn: (e: WorkspaceStatusDto) => void) =>
    listenEvent<WorkspaceStatusDto>('workspace:changed', fn),
  listenPluginsVisibilityChanged: (fn: (e: SavePluginsConfig) => void) =>
    listenEvent<SavePluginsConfig>('plugins:visibility_changed', fn),
  listenOutboxError: (fn: (e: OutboxFailureInfo | null) => void) =>
    listenEvent<OutboxFailureInfo | null>('replay:outbox_error', fn),

  appUpdateStatus: () => tauriInvoke<UpdateStatusDto>('app_update_status'),
  appConfirmUpdateHealthy: () => tauriInvoke<null>('app_confirm_update_healthy'),
  appCheckUpdate: () => tauriInvoke<AppUpdateInfo>('app_check_update'),
  appInstallUpdate: () => tauriInvoke<null>('app_install_update'),
  appRollbackUpdate: () => tauriInvoke<BackupSummary>('app_rollback_update'),
  pluginsCheckOfficialUpdates: () =>
    tauriInvoke<OfficialPluginUpdateItem[]>('plugins_check_official_updates'),
  pluginsUpdateOfficial: (pluginIds?: string[], approvedNewPermsIds?: string[]) =>
    tauriInvoke<string[]>('plugins_update_official', { pluginIds, approvedNewPermsIds }),
  pluginSetPinned: (pluginId: string, pinned: boolean) =>
    tauriInvoke<string[]>('plugin_set_pinned', { pluginId, pinned }),
  eaSyncBundled: () => tauriInvoke<EaSyncStatus>('ea_sync_bundled'),

  emitLocalToast: (text: string) =>
    emitPreviewEvent('toast:notice', { pluginId: null, text } satisfies ToastNoticeEvent),
};
