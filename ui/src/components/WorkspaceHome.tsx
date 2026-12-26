import React, { useEffect, useState } from 'react';
import { ArrowRight, FolderOpen, PanelTop, RefreshCw, SlidersHorizontal } from 'lucide-react';
import { ipc, isTauriRuntime } from '../ipc';
import type {
  AppSettings,
  BridgeStatusDto,
  LocalCtfEntry,
  PluginSummaryDto,
  ReplaySnapshot,
  StudioTabId,
} from '../types';
import { formatIsoDateTime, TZ_PRESETS } from '../utils/time';

const TIMEFRAMES = ['M1', 'M5', 'M15', 'H1', 'H4', 'D1'];

interface WorkspaceHomeProps {
  snapshot: ReplaySnapshot;
  bridgeStatus: BridgeStatusDto;
  plugins: PluginSummaryDto[];
  appSettings: AppSettings;
  onTimezoneChange: (mode: string, customOffsetMinutes: number) => Promise<void>;
  onStartSimulation: (opts: {
    path: string;
    startDate: string;
    timeframe: string;
    warmupDays: number;
    tzMode: string;
    customTzOffsetMinutes: number;
  }) => Promise<void>;
  onOpenCtf: () => void;
  onEnterFocusBar: () => void;
  onOpenStudio: (tab?: StudioTabId) => void;
}

export const WorkspaceHome: React.FC<WorkspaceHomeProps> = ({
  snapshot,
  bridgeStatus,
  plugins,
  appSettings,
  onTimezoneChange,
  onStartSimulation,
  onOpenCtf,
  onEnterFocusBar,
  onOpenStudio,
}) => {
  const [archives, setArchives] = useState<LocalCtfEntry[]>([]);
  const [scanning, setScanning] = useState(false);
  const [selectedPath, setSelectedPath] = useState('');
  const [startDate, setStartDate] = useState('');
  const [timeframe, setTimeframe] = useState(appSettings.lastTimeframe || 'M5');
  const [warmupDays, setWarmupDays] = useState(appSettings.lastWarmupDays ?? 7);
  const [tzMode, setTzMode] = useState(appSettings.tzMode || 'NY_CLOSE_EET');
  const [customOffset, setCustomOffset] = useState(appSettings.customTzOffsetMinutes || 0);
  const [starting, setStarting] = useState(false);

  useEffect(() => {
    setTzMode(appSettings.tzMode || 'NY_CLOSE_EET');
    setCustomOffset(appSettings.customTzOffsetMinutes || 0);
    if (appSettings.lastTimeframe) setTimeframe(appSettings.lastTimeframe);
    if (typeof appSettings.lastWarmupDays === 'number') setWarmupDays(appSettings.lastWarmupDays);
  }, [
    appSettings.tzMode,
    appSettings.customTzOffsetMinutes,
    appSettings.lastTimeframe,
    appSettings.lastWarmupDays,
  ]);

  const scanArchives = async (extraDir?: string) => {
    setScanning(true);
    try {
      const list = await ipc.replayScanLocalCtfs(extraDir);
      setArchives(list);
      if (list.length > 0 && !selectedPath) {
        const remembered = appSettings.lastCtfPath
          ? list.find((a) => a.path === appSettings.lastCtfPath)
          : undefined;
        const picked = remembered ?? list[0];
        setSelectedPath(picked.path);
        setStartDate(defaultMidDate(picked.startDate, picked.endDate));
      }
    } finally {
      setScanning(false);
    }
  };

  useEffect(() => {
    void scanArchives();
  }, []);

  const selectedEntry = archives.find((a) => a.path === selectedPath) ?? null;

  const handleSelectArchive = (path: string) => {
    setSelectedPath(path);
    const entry = archives.find((a) => a.path === path);
    if (entry) {
      setStartDate(defaultMidDate(entry.startDate, entry.endDate));
    }
  };

  const handleBrowseFolder = async () => {
    if (!isTauriRuntime()) {
      onOpenCtf();
      return;
    }
    const picked = await ipc.fsPickFolder('Select Historical .ctf Data Folder');
    if (picked) {
      await scanArchives(picked.path);
    }
  };

  const handleStart = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!selectedPath) {
      onOpenCtf();
      return;
    }
    setStarting(true);
    try {
      await onStartSimulation({
        path: selectedPath,
        startDate,
        timeframe,
        warmupDays,
        tzMode,
        customTzOffsetMinutes: customOffset,
      });
    } finally {
      setStarting(false);
    }
  };

  const activeCount = plugins.filter((p) => p.enabled).length;
  const hasSession = Boolean(snapshot.symbol);
  const mt5Connected = bridgeStatus.status === 'Connected';

  return (
    <div className="h-full w-full bg-[var(--cr-bg)] text-[var(--cr-ink)] flex flex-col overflow-hidden">
      {/* TradeMetrix-authentic flat header */}
      <header className="h-14 border-b border-[var(--cr-border)] bg-[var(--cr-surface)] px-8 flex items-center justify-between shrink-0">
        <span className="text-[17px] font-bold tracking-tight text-[var(--cr-ink)] whitespace-nowrap">
          MT5TickDesk
        </span>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => onOpenStudio('session')}
            className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg text-xs text-[var(--cr-muted)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)] cursor-pointer transition-colors"
          >
            <span
              className={`w-1.5 h-1.5 rounded-full ${
                mt5Connected ? 'bg-[var(--cr-tp)]' : 'bg-[var(--cr-be)]'
              }`}
            />
            <span>{mt5Connected ? 'MT5 Connected' : 'Waiting for MT5'}</span>
          </button>

          {hasSession && (
            <button
              type="button"
              onClick={onEnterFocusBar}
              className="inline-flex items-center gap-1.5 h-8 px-3 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] bg-[var(--cr-surface)] text-xs font-medium text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] cursor-pointer transition-colors"
            >
              <PanelTop size={14} />
              <span>Focus Bar</span>
            </button>
          )}

          <button
            type="button"
            onClick={() => onOpenStudio('plugins')}
            className="inline-flex items-center gap-1.5 h-8 px-3 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] bg-[var(--cr-surface)] text-xs font-medium text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] cursor-pointer transition-colors"
          >
            <SlidersHorizontal size={14} />
            <span>Plugins</span>
          </button>
        </div>
      </header>

      {/* Main Self-Explanatory Soft4FX-Style Setup Grid */}
      <main className="flex-1 min-h-0 overflow-y-auto px-8 py-5">
        <div className="w-full max-w-4xl mx-auto grid grid-cols-1 md:grid-cols-[minmax(0,1.45fr)_minmax(0,1fr)] gap-5 items-start">
          {/* Primary Card: New Historical Replay */}
          <form
            onSubmit={handleStart}
            className="bg-[var(--cr-surface)] border border-[var(--cr-border)] rounded-2xl p-5 space-y-4"
          >
            <div>
              <h1 className="text-xl font-semibold tracking-tight text-[var(--cr-ink)]">
                New Historical Replay
              </h1>
              <p className="text-xs text-[var(--cr-muted)] mt-1">
                Pick your historical tick data and starting date to open a live replay chart inside MetaTrader 5.
              </p>
            </div>

            {/* Step 1: Historical Data */}
            <div className="space-y-1.5">
              <div className="flex items-center justify-between">
                <label
                  htmlFor="sim-archive-select"
                  className="text-xs font-medium text-[var(--cr-ink)]"
                >
                  1. Historical Symbol (.ctf)
                </label>
                <div className="flex items-center gap-2 text-[11px]">
                  <button
                    type="button"
                    onClick={() => void scanArchives()}
                    className="inline-flex items-center gap-1 text-[var(--cr-muted)] hover:text-[var(--cr-ink)] cursor-pointer"
                    title="Rescan local folders"
                  >
                    <RefreshCw size={11} className={scanning ? 'animate-spin' : ''} />
                    <span>Rescan</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleBrowseFolder()}
                    className="text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] font-medium cursor-pointer"
                  >
                    Add Folder
                  </button>
                  <button
                    type="button"
                    onClick={onOpenCtf}
                    className="text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] font-medium cursor-pointer"
                  >
                    Pick File
                  </button>
                </div>
              </div>

              {archives.length > 0 ? (
                <select
                  id="sim-archive-select"
                  value={selectedPath}
                  onChange={(e) => handleSelectArchive(e.target.value)}
                  className="w-full h-9 px-3 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs font-mono text-[var(--cr-ink)] focus-visible:outline-none focus-visible:border-[var(--cr-ink)]"
                >
                  {archives.map((a) => (
                    <option key={a.path} value={a.path}>
                      {a.symbol} · {a.startDate} to {a.endDate} ({Math.round(a.sizeMb)} MB)
                    </option>
                  ))}
                </select>
              ) : (
                <button
                  type="button"
                  onClick={onOpenCtf}
                  className="w-full h-9 px-3 rounded-lg border border-dashed border-[var(--cr-border-hover)] bg-[var(--cr-surface-inset)] text-xs text-[var(--cr-muted)] hover:text-[var(--cr-ink)] inline-flex items-center justify-center gap-2 cursor-pointer"
                >
                  <FolderOpen size={14} />
                  <span>{scanning ? 'Scanning historical files...' : 'Select a .ctf tick file'}</span>
                </button>
              )}

              {selectedEntry && (
                <p className="text-[11px] font-mono text-[var(--cr-muted)] truncate" title={selectedEntry.path}>
                  Available: {selectedEntry.startDate} to {selectedEntry.endDate} · {selectedEntry.digits} digits
                </p>
              )}
              {isThinLiquidityDate(startDate) && (
                <p className="text-[11px] text-[var(--cr-ink-secondary)] border-l-2 border-[var(--cr-border-hover)] pl-2">
                  Weekend or holiday date selected — raw tick feed may have gaps, flat bars, and wide spreads.
                </p>
              )}
            </div>

            {/* Step 2: Start Date & Warm-up */}
            <div className="grid grid-cols-2 gap-3">
              <div className="space-y-1.5">
                <label
                  htmlFor="sim-start-date"
                  className="block text-xs font-medium text-[var(--cr-ink)]"
                >
                  2. Start Date
                </label>
                <input
                  id="sim-start-date"
                  type="date"
                  value={startDate}
                  min={selectedEntry?.startDate}
                  max={selectedEntry?.endDate}
                  onChange={(e) => setStartDate(e.target.value)}
                  className="w-full h-9 px-3 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs font-mono text-[var(--cr-ink)] tabular-nums"
                />
              </div>

              <div className="space-y-1.5">
                <label
                  htmlFor="sim-warmup-days"
                  className="block text-xs font-medium text-[var(--cr-ink)]"
                >
                  Warm-up History (days)
                </label>
                <input
                  id="sim-warmup-days"
                  type="number"
                  min={0}
                  max={60}
                  value={warmupDays}
                  onChange={(e) => setWarmupDays(Math.max(0, Math.min(60, Number(e.target.value) || 0)))}
                  className="w-full h-9 px-3 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs font-mono text-[var(--cr-ink)] tabular-nums"
                />
              </div>
            </div>

            {/* Step 3: Chart Timeframe & Timezone */}
            <div className="space-y-1.5">
              <span className="block text-xs font-medium text-[var(--cr-ink)]">
                3. Initial Chart Timeframe
              </span>
              <div className="grid grid-cols-6 bg-[var(--cr-surface-subtle)] p-0.5 rounded-lg">
                {TIMEFRAMES.map((tf) => (
                  <button
                    key={tf}
                    type="button"
                    onClick={() => setTimeframe(tf)}
                    className={`h-7 rounded-md text-xs font-mono font-medium cursor-pointer transition-colors ${
                      timeframe === tf
                        ? 'bg-[var(--cr-surface)] text-[var(--cr-ink)] border border-[var(--cr-border)]'
                        : 'text-[var(--cr-muted)] hover:text-[var(--cr-ink)]'
                    }`}
                  >
                    {tf}
                  </button>
                ))}
              </div>
            </div>

            <div
              className={
                tzMode === 'CUSTOM_OFFSET'
                  ? 'grid grid-cols-1 sm:grid-cols-[minmax(0,1fr)_120px] gap-3 items-end'
                  : 'space-y-1.5'
              }
            >
              <div className="space-y-1.5">
                <label
                  htmlFor="sim-tz-select"
                  className="block text-xs font-medium text-[var(--cr-ink)]"
                >
                  4. Chart Timezone
                </label>
                <select
                  id="sim-tz-select"
                  value={tzMode}
                  onChange={(e) => {
                    const nextMode = e.target.value;
                    setTzMode(nextMode);
                    void onTimezoneChange(nextMode, customOffset);
                  }}
                  className="w-full h-9 px-3 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs text-[var(--cr-ink)] focus-visible:outline-none focus-visible:border-[var(--cr-ink)] cursor-pointer"
                >
                  {TZ_PRESETS.map((p) => (
                    <option key={p.value} value={p.value}>
                      {p.label}
                    </option>
                  ))}
                </select>
              </div>

              {tzMode === 'CUSTOM_OFFSET' && (
                <div className="space-y-1.5">
                  <label
                    htmlFor="sim-tz-offset"
                    className="block text-xs font-medium text-[var(--cr-ink)]"
                  >
                    Offset (min)
                  </label>
                  <input
                    id="sim-tz-offset"
                    type="number"
                    min={-720}
                    max={840}
                    value={customOffset}
                    onChange={(e) => {
                      const v = Math.max(-720, Math.min(840, Number(e.target.value) || 0));
                      setCustomOffset(v);
                      void onTimezoneChange('CUSTOM_OFFSET', v);
                    }}
                    className="w-full h-9 px-2.5 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs font-mono tabular-nums text-[var(--cr-ink)]"
                  />
                </div>
              )}
            </div>

            {/* Action CTA */}
            <button
              type="submit"
              disabled={starting}
              className="w-full h-10 rounded-xl bg-[var(--cr-primary)] hover:bg-[var(--cr-primary-hover)] text-[var(--cr-primary-ink)] text-sm font-medium inline-flex items-center justify-center gap-2 cursor-pointer disabled:opacity-50 transition-colors"
            >
              <span>{starting ? 'Loading historical candles...' : 'Start Replay'}</span>
              {!starting && <ArrowRight size={16} />}
            </button>
          </form>

          {/* Side Card: Quick Guide & Resume */}
          <div className="space-y-4">
            {hasSession && (
              <div className="bg-[var(--cr-surface)] border border-[var(--cr-border)] rounded-2xl p-5 space-y-3">
                <div className="text-sm font-semibold text-[var(--cr-ink)]">
                  Active Session · {snapshot.symbol}
                </div>
                <div className="text-xs font-mono tabular-nums text-[var(--cr-muted)]">
                  {formatIsoDateTime(snapshot.chart_ms, snapshot.utc_sec)}
                </div>
                <button
                  type="button"
                  onClick={onEnterFocusBar}
                  className="w-full h-9 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] bg-[var(--cr-surface)] text-xs font-medium text-[var(--cr-ink)] inline-flex items-center justify-center gap-1.5 cursor-pointer"
                >
                  <PanelTop size={14} />
                  <span>Return to Focus Bar</span>
                </button>
              </div>
            )}

            <div className="bg-[var(--cr-surface)] border border-[var(--cr-border)] rounded-2xl p-5 space-y-3.5">
              <div className="text-sm font-semibold text-[var(--cr-ink)]">
                How It Works
              </div>
              <ol className="space-y-2.5 text-xs text-[var(--cr-ink-secondary)] list-decimal list-inside">
                <li>
                  In MT5, attach <span className="font-mono text-[var(--cr-ink)]">Expert Advisors -&gt; MT5TickDesk</span> to one idle chart with <span className="font-medium text-[var(--cr-ink)]">Allow DLL imports</span> enabled.
                </li>
                <li>
                  Pick a historical symbol, start date, warm-up days, and timeframe, then click <span className="font-medium text-[var(--cr-ink)]">Start Replay</span>.
                </li>
                <li>
                  A native MT5 chart opens with candles pre-loaded. Use <span className="font-mono text-[var(--cr-ink)]">Space</span> to Play/Pause and <span className="font-mono text-[var(--cr-ink)]">.</span> to step ticks.
                </li>
              </ol>

              <div className="pt-3 border-t border-[var(--cr-border-soft)] flex items-center justify-between text-xs">
                <span className="text-[var(--cr-muted)]">
                  Plugins: <span className="text-[var(--cr-ink)] tabular-nums">{activeCount}/{plugins.length}</span>
                </span>
                <button
                  type="button"
                  onClick={() => onOpenStudio('plugins')}
                  className="font-medium text-[var(--cr-ink)] hover:underline cursor-pointer"
                >
                  Manage plugins
                </button>
              </div>
            </div>
          </div>
        </div>
      </main>

      {/* Quiet Footer */}
      <footer className="border-t border-[var(--cr-border)] bg-[var(--cr-surface)] px-8 py-3 flex items-center justify-between text-xs text-[var(--cr-muted)] shrink-0">
        <span>MT5TickDesk v2.1.1</span>
        <div className="flex items-center gap-4">
          <button
            type="button"
            onClick={() => onOpenStudio('session')}
            className="hover:text-[var(--cr-ink)] cursor-pointer transition-colors"
          >
            Session & Bridge
          </button>
          <button
            type="button"
            onClick={() => onOpenStudio('export')}
            className="hover:text-[var(--cr-ink)] cursor-pointer transition-colors"
          >
            Export
          </button>
          <button
            type="button"
            onClick={() => onOpenStudio('plugins')}
            className="hover:text-[var(--cr-ink)] cursor-pointer transition-colors"
          >
            Plugins
          </button>
        </div>
      </footer>
    </div>
  );
};

function isThinLiquidityDate(dateStr: string): boolean {
  if (!dateStr) return false;
  const parts = dateStr.split('-').map(Number);
  if (parts.length !== 3 || parts.some(Number.isNaN)) return false;
  const d = new Date(Date.UTC(parts[0], parts[1] - 1, parts[2]));
  const dow = d.getUTCDay(); // 0=Sun, 6=Sat
  const mo = d.getUTCMonth() + 1;
  const day = d.getUTCDate();
  return dow === 0 || dow === 6 || (mo === 12 && day >= 23) || (mo === 1 && day <= 3);
}

function defaultMidDate(start: string, end: string): string {
  // Default to a normal liquid weekday ~90 days before end_date (avoiding weekends and Dec 19 - Jan 4 holidays)
  if (!end) return start;
  const parts = end.split('-').map(Number);
  if (parts.length !== 3 || parts.some(Number.isNaN)) return start;
  const endMs = Date.UTC(parts[0], parts[1] - 1, parts[2]);
  const startParts = start.split('-').map(Number);
  const startMs =
    startParts.length === 3 && !startParts.some(Number.isNaN)
      ? Date.UTC(startParts[0], startParts[1] - 1, startParts[2])
      : endMs;
  let candidate = Math.max(startMs, endMs - 90 * 86_400_000);
  for (let i = 0; i < 24; i++) {
    const d = new Date(candidate);
    const dow = d.getUTCDay(); // 0=Sun, 6=Sat
    const mo = d.getUTCMonth() + 1;
    const day = d.getUTCDate();
    const isHoliday = (mo === 12 && day >= 19) || (mo === 1 && day <= 4);
    if (dow >= 2 && dow <= 4 && !isHoliday) {
      break;
    }
    candidate = Math.max(startMs, candidate - 86_400_000);
  }
  const d = new Date(candidate);
  const y = d.getUTCFullYear();
  const m = String(d.getUTCMonth() + 1).padStart(2, '0');
  const day = String(d.getUTCDate()).padStart(2, '0');
  return `${y}-${m}-${day}`;
}
