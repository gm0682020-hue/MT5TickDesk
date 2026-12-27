export type ReplayPlaybackState =
  | 'Idle'
  | 'WarmingUp'
  | 'Paused'
  | 'Playing'
  | 'Stepping'
  | 'Jumping'
  | 'Disconnected'
  | 'EndOfData';

export interface LocalCtfEntry {
  path: string;
  fileName: string;
  symbol: string;
  digits: number;
  startDay: number;
  endDay: number;
  startDate: string;
  endDate: string;
  sizeMb: number;
}

export interface ReplaySnapshot {
  state: ReplayPlaybackState;
  symbol: string | null;
  digits: number;
  speed: number;
  speed_mode?: 'time' | 'ticks';
  speed_value?: number;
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
  in_flight_batches?: number;
}

export interface TickSnapshotEvent {
  symbol: string | null;
  digits: number;
  count: number;
  first_utc_sec: number;
  last_utc_sec: number;
  last_chart_ms: number;
  last_bid: number | null;
  last_ask: number | null;
  state: ReplayPlaybackState;
  speed: number;
  speed_mode?: 'time' | 'ticks';
  speed_value?: number;
  total_ticks_emitted: number;
  clamped_5310_count: number;
}

export interface TickCursor {
  source_idx: number;
  day: number;
  tick_in_day: number;
  unix_sec: number;
  seq_in_sec: number;
  last_emitted_ms?: number | null;
  symbol: string;
  digits: number;
}

export type WindowMode =
  | 'WorkspaceHome'
  | 'FocusBar'
  | 'FocusBarWithDrawer'
  | 'StudioModal';

export type DrawerLayout = 'stacked' | 'dock';

export interface WindowModeState {
  mode: WindowMode;
  width: number;
  height: number;
  x: number;
  y: number;
  collapsed: boolean;
  drawerLayout: DrawerLayout;
  anchored: boolean;
  topmost: boolean;
}

export interface AnchorState {
  anchored: boolean;
  mt5Found: boolean;
  reason: string | null;
}

export type BridgeConnectionStatus = 'Connected' | 'Reconnecting' | 'Disconnected';

export interface BridgeStatusDto {
  status: BridgeConnectionStatus;
  commonPath: string | null;
  symbol: string | null;
  chartIds: number[];
  m1Bars: number | null;
  activeTimerMs: number | null;
  lastHeartbeatMs: number | null;
}

export type UiSlot =
  | 'bar.left'
  | 'bar.center'
  | 'bar.right'
  | 'drawer.tabs'
  | 'journal.fields'
  | 'journal.actions'
  | 'settings.tabs'
  | 'status.pills'
  | 'export.sections'
  | 'dock.edge.right'
  | 'dock.rail'
  | 'dock.tooltip'
  | 'dock.mini';

export interface AppSettings {
  tzMode: string;
  customTzOffsetMinutes: number;
  lastCtfPath: string | null;
  lastCtfDir?: string | null;
  lastTimeframe: string;
  lastWarmupDays: number;
  journalX: number | null;
  journalY: number | null;
  journalTopmost: boolean;
  journalCompact?: boolean;
  workspaceRoot?: string | null;
  autoSaveIntervalSec?: number;
  keepBackups?: number;
  recordFullTrace?: boolean;
  dockStyleId?: string;
  language?: string;
  showBarModeToggle?: boolean;
  barStepAtEnd?: boolean;
  dailySavesEnabled?: boolean;
  autoPauseEnabled?: boolean;
  autoPausePrice?: number | null;
  autoPauseUtcSec?: number | null;
  autoPauseOnHighNews?: boolean;
  lastStartDate?: string | null;
  autoUpdateOfficialPlugins?: boolean;
  autoCheckUpdates?: boolean;
  pinnedPlugins?: string[];
}

export interface OfficialPluginUpdateItem {
  id: string;
  name: string;
  installedVersion: string | null;
  availableVersion: string;
  packageUrl: string;
  signatureUrl: string;
  sha256: string;
  pinned: boolean;
  requiresApproval: boolean;
  newPermissions: string[];
  changelog: string | null;
}

export interface AppUpdateInfo {
  currentVersion: string;
  available: boolean;
  version: string | null;
  body: string | null;
  date: string | null;
}

export interface PendingUpdateState {
  fromVersion: string;
  toVersion: string;
  backupDir: string;
  createdAtUtcMs: number;
  lastError: string | null;
}

export interface BackupSummary {
  backupDir: string;
  version: string;
  createdAtUtcMs: number;
  pluginsCount: number;
}

export interface UpdateStatusDto {
  currentVersion: string;
  hasBackup: boolean;
  latestBackupVersion: string | null;
  pendingUpdate: PendingUpdateState | null;
  eaOutdated: boolean;
  eaVersion: string | null;
}

export interface EaSyncStatus {
  appVersion: string;
  eaVersion: string | null;
  outdated: boolean;
  updatedTerminals: string[];
}

export interface CtfProfileDto {
  path: string;
  symbol: string;
  fileLen: number;
  digits: number;
  pointSize: number;
  examplePrice: string;
  startDay: number;
  endDay: number;
  activeDays: number;
  firstUtcSec: number;
  lastUtcSec: number;
  firstDateIso: string;
  lastDateIso: string;
  clockGuess: 'utc' | 'possible_broker_shifted' | 'unknown' | string;
  is24_7: boolean;
  recommendedTz: string;
  warning: string | null;
}

export interface OutboxFailureInfo {
  batchSeq: number;
  count: number;
  attempts: number;
  reason: string;
}

export interface TraceSpan {
  seq: number;
  tsUtcNs: number;
  tsUtc: string;
  traceId: string;
  spanId: string;
  parentId?: string | null;
  level: string;
  source: string;
  pluginId?: string | null;
  event: string;
  durationUs?: number | null;
  replayUtcSec?: number | null;
  replayDate?: string | null;
  symbol?: string | null;
  payloadRedacted?: Record<string, unknown> | null;
  error?: string | null;
}

export type DiagnosticLogEntry = TraceSpan;

export interface JournalToastToken {
  label: string;
  color: string;
}

export interface JournalRailState {
  level: 0 | 1 | 2 | 3;
  directionColor?: string | null;
  directionLabel?: string | null;
  setupSegments: Array<{ label: string; color: string }>;
  resultColor?: string | null;
  resultLabel?: string | null;
}

export interface JournalRailFlash {
  seq: number;
  directionColor: string | null;
  setupSegments: Array<{ label: string; color: string }>;
  resultColor: string | null;
}

export interface NewsEdgeStripeItem {
  title: string;
  currency: string;
  time: string;
  color: string;
}

export interface PluginSurfacePolicy {
  enabled: boolean;
  mini: boolean;
  compact: boolean;
  expanded: boolean;
  drawer: boolean;
  settings: boolean;
  floating: boolean;
  styleVariant?: string | null;
}

export interface MiniDockStylePreset {
  id: string;
  name: string;
  heightPx: number;
  fontScale: number;
  iconSizePx: number;
  paddingX: number;
  radiusPx: number;
  opacity: number;
  railThicknessPx: number;
  accentHex: string;
}

export interface SavePluginsConfig {
  dockStyleId: string;
  dockPresets: MiniDockStylePreset[];
  plugins: Record<string, PluginSurfacePolicy>;
}

export interface WorkspaceSaveSummary {
  name: string;
  path: string;
  updatedUtc?: string | null;
  backupCount: number;
  snapshotCount: number;
  hasSession: boolean;
  hasJournal: boolean;
  hasDrawings: boolean;
  checksumOk: boolean;
}

export interface WorkspaceBackupEntry {
  id: string;
  path: string;
  createdUtc: string;
  fileCount: number;
}

export interface WorkspaceStatusDto {
  root: string;
  activeSave?: string | null;
  autoSaveIntervalSec: number;
  keepBackups: number;
  lastAutoSaveUtc?: string | null;
  saves: WorkspaceSaveSummary[];
  templates: string[];
}

export interface MemoryGovernorSnapshot {
  totalPluginHeapBytes: number;
  budgetBytes: number;
  pressure: 'Normal' | 'TrimCaches' | 'Throttle' | string;
  perPlugin: Array<{ id: string; heapBytes: number; limitBytes: number }>;
}

export interface DynamicHotkeyEntry {
  pluginId: string;
  actionId: string;
  label: string;
  group: string;
  key: string;
  allowInCollapsed: boolean;
}

export interface RemoteInstallPreview {
  descriptor: {
    schemaVersion: number;
    id: string;
    name: string;
    version: string;
    apiVersion: string;
    minAppVersion?: string | null;
    description?: string | null;
    license?: string | null;
    repository?: string | null;
    readme?: string | null;
    icon?: string | null;
    packageUrl?: string | null;
    sha256?: string | null;
    changelog?: string | null;
  };
  sourceUrl: string;
  packageUrl: string;
  sha256: string;
  integrityNote: string;
  newPermissions: string[];
  highRiskPermissions: string[];
  isUpdate: boolean;
  installedVersion?: string | null;
}

export type DeclarativeNode =
  | {
      kind: 'badge';
      id?: string;
      text: string;
      title?: string;
      tone?: 'neutral' | 'positive' | 'negative' | 'warning';
    }
  | {
      kind: 'text';
      id?: string;
      text: string;
      title?: string;
      muted?: boolean;
      mono?: boolean;
    }
  | {
      kind: 'button';
      id: string;
      label: string;
      title?: string;
      variant?: 'primary' | 'secondary' | 'ghost';
      disabled?: boolean;
      action?: string;
    }
  | {
      kind: 'segmented';
      id: string;
      value: string;
      options: Array<{ value: string; label: string }>;
      action?: string;
    }
  | {
      kind: 'checkbox';
      id: string;
      label: string;
      checked: boolean;
      action?: string;
    }
  | {
      kind: 'input';
      id: string;
      label?: string;
      value: string;
      placeholder?: string;
      inputType?: 'text' | 'number';
      action?: string;
    }
  | {
      kind: 'select';
      id: string;
      label?: string;
      value: string;
      options: Array<{ value: string; label: string }>;
      action?: string;
    }
  | {
      kind: 'row-list';
      id?: string;
      rows: Array<{ id: string; cells: string[]; action?: string; actionLabel?: string }>;
    }
  | {
      kind: 'stack';
      id?: string;
      direction?: 'row' | 'column';
      gap?: number;
      children: DeclarativeNode[];
    };

export interface ManifestCommand {
  id: string;
  title: string;
  defaultHotkey?: string | null;
}

export interface ManifestUiContribution {
  id: string;
  slot: UiSlot;
  mode: 'declarative' | 'iframe';
  entry?: string | null;
  title: string;
}

export interface LocaleContribution {
  code: string;
  name: string;
  nativeName: string;
  dir: 'ltr' | 'rtl';
  file: string;
}

export interface PluginLocaleMeta {
  name?: string;
  description?: string;
  summary?: string;
  usageGuide?: string;
  widgets?: Record<string, string>;
  commands?: Record<string, string>;
}

export interface PluginLocaleBundle {
  meta?: PluginLocaleMeta;
  strings?: Record<string, string>;
  app?: Record<string, string>;
  plugins?: Record<string, { meta?: PluginLocaleMeta; strings?: Record<string, string> }>;
}

export interface PluginSummaryDto {
  id: string;
  name: string;
  version: string;
  description?: string | null;
  summary?: string | null;
  usageGuide?: string | null;
  author?: string | null;
  license?: string | null;
  repository?: string | null;
  homepage?: string | null;
  icon?: string | null;
  cover?: string | null;
  variants?: Record<string, string[]> | null;
  enabled: boolean;
  state: PluginState;
  cssOnly: boolean;
  provides: string[];
  inject: string[];
  permissions: string[];
  activation: string[];
  contributes: {
    commands: ManifestCommand[];
    ui: ManifestUiContribution[];
    locales?: LocaleContribution[];
    settingsSchema?: Record<string, unknown> | null;
  };
  themeCss: string | null;
  widgets: Record<string, DeclarativeNode>;
  locales?: Record<string, PluginLocaleBundle>;
}

export type PluginState =
  | 'Discovered'
  | 'Validated'
  | 'Invalid'
  | 'Registered'
  | 'Activating'
  | 'Active'
  | 'Suspending'
  | 'Faulted';

export interface InjectResolution {
  spec: string;
  optional: boolean;
  resolved_service: string | null;
  provider_id: string | null;
  satisfied: boolean;
}

export interface LogEntry {
  level: string;
  message: string;
  ts_ms: number;
}

export interface PluginInspectorSnapshot {
  id: string;
  name: string;
  version: string;
  state: PluginState;
  cssOnly: boolean;
  provides: string[];
  injectStatus: InjectResolution[];
  permissions: string[];
  activation: string[];
  heapBytes: number;
  maxMemoryBytes: number;
  activeHooks: number;
  activeEffects: number;
  lastExecUs: number;
  lastError: string | null;
  logs: LogEntry[];
}

export interface ReloadReport {
  pluginId: string;
  durationUs: number;
  state: string;
}

export interface PickedFileResult {
  token: string;
  path: string;
  name: string;
}

export interface FileFilter {
  name: string;
  extensions: string[];
}

export interface PluginsChangedEvent {
  pluginsDir: string;
  count: number;
  activeIds: string[];
  themes: Array<{ pluginId: string; css: string }>;
}

export interface SlotUpdateEvent {
  pluginId: string;
  widgetId: string;
  slot: UiSlot | null;
  spec: DeclarativeNode | null;
}

export interface IframeMessageEvent {
  pluginId: string;
  widgetId: string;
  message: unknown;
}

export interface SessionSavedEvent {
  ts_utc_ms: number;
  ok: boolean;
}

export interface ToastNoticeEvent {
  pluginId: string | null;
  text: string;
}

export interface FocusWidgetEvent {
  pluginId: string;
  widgetId: string;
  slot: UiSlot | null;
}

export type StudioTabId = 'session' | 'plugins' | 'export' | 'logs' | `plugin:${string}`;

export const HIGH_RISK_PERMISSIONS = new Set([
  'replay:control',
  'fs:ask',
  'chart:drawings',
  'chart:template',
  'chart:snap',
  'journal:write',
  'theme:override',
  'kernel:data-provider',
  'kernel:time-projector',
  'window:create',
  'net:fetch',
]);
