import React, { useEffect, useState } from 'react';
import {
  Anchor,
  BookOpen,
  ChevronDown,
  ChevronUp,
  FastForward,
  FolderOpen,
  HelpCircle,
  Home,
  LayoutGrid,
  Maximize2,
  Minimize2,
  Minus,
  PanelBottom,
  Pause,
  Play,
  Plus,
  SlidersHorizontal,
  StepForward,
} from 'lucide-react';
import type {
  BridgeStatusDto,
  JournalRailState,
  MiniDockStylePreset,
  NewsEdgeStripeItem,
  PluginSummaryDto,
  ReplaySnapshot,
  StudioTabId,
} from '../types';
import {
  formatClockHms,
  formatIsoDateTime,
  formatSpeed,
  sliderToSpeed,
  speedToSlider,
} from '../utils/time';
import { SlotHost } from './slots/SlotHost';

const TIME_QUICK_PRESETS = [
  { value: 1, label: '1s' },
  { value: 5, label: '5s' },
  { value: 30, label: '30s' },
  { value: 60, label: '1m' },
  { value: 300, label: '5m' },
];
const TICK_QUICK_PRESETS = [
  { value: 1, label: '1' },
  { value: 10, label: '10' },
  { value: 25, label: '25' },
  { value: 50, label: '50' },
  { value: 200, label: '200' },
];
const STEP_MODES = [
  { label: '+1t', ticks: 1, bars: 0, tfSeconds: 0 },
  { label: 'M1', ticks: 0, bars: 1, tfSeconds: 60 },
  { label: 'M5', ticks: 0, bars: 1, tfSeconds: 300 },
  { label: 'M15', ticks: 0, bars: 1, tfSeconds: 900 },
  { label: 'H1', ticks: 0, bars: 1, tfSeconds: 3600 },
];

interface FocusBarProps {
  snapshot: ReplaySnapshot;
  bridgeStatus: BridgeStatusDto;
  plugins: PluginSummaryDto[];
  themeVersion: number;
  collapsed: boolean;
  drawerOpen: boolean;
  isDock?: boolean;
  anchored: boolean;
  topmost: boolean;
  speedMenuOpen: boolean;
  helpMenuOpen: boolean;
  onSpeedMenuOpenChange: (open: boolean) => void;
  onHelpMenuOpenChange: (open: boolean) => void;
  onTooltipMenuOpenChange?: (open: boolean) => void;
  sessionSavedPulse: boolean;
  toastText?: string | null;
  onDismissToast?: () => void;
  dockPreset?: MiniDockStylePreset;
  journalRail?: JournalRailState;
  newsEdgeItems?: NewsEdgeStripeItem[];
  showMiniNext?: boolean;
  onMiniNext?: () => void;
  onOpenPluginSettings?: (pluginId: string, widgetId: string) => void;
  onPlayPause: () => void;
  onStep: (opts: { ticks?: number; bars?: number; tfSeconds?: number }) => void;
  onSetSpeedMode: (mode: 'time' | 'ticks', value: number) => void;
  onOpenCtf: () => void;
  onOpenHome: () => void;
  onToggleCollapse: () => void;
  onToggleDrawer: () => void;
  onToggleCornerJournal: () => void;
  onSwitchStacked?: () => void;
  onToggleAnchor: () => void;
  onToggleTopmost: () => void;
  onOpenStudio: (tab?: StudioTabId) => void;
}

export const FocusBar: React.FC<FocusBarProps> = ({
  snapshot,
  bridgeStatus,
  plugins,
  themeVersion,
  collapsed,
  drawerOpen,
  isDock = false,
  anchored,
  topmost,
  speedMenuOpen,
  helpMenuOpen,
  onSpeedMenuOpenChange,
  onHelpMenuOpenChange,
  onTooltipMenuOpenChange,
  sessionSavedPulse,
  toastText = null,
  onDismissToast,
  dockPreset,
  journalRail,
  newsEdgeItems = [],
  showMiniNext = true,
  onMiniNext,
  onOpenPluginSettings,
  onPlayPause,
  onStep,
  onSetSpeedMode,
  onOpenCtf,
  onOpenHome,
  onToggleCollapse,
  onToggleDrawer,
  onToggleCornerJournal,
  onSwitchStacked,
  onToggleAnchor,
  onToggleTopmost,
  onOpenStudio,
}) => {
  const [stepIndex, setStepIndex] = useState(0);
  const speedMode: 'time' | 'ticks' = snapshot.speed_mode === 'ticks' ? 'ticks' : 'time';
  const speedValue = snapshot.speed_value ?? snapshot.speed;

  useEffect(() => {
    if (!speedMenuOpen && !helpMenuOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        onSpeedMenuOpenChange(false);
        onHelpMenuOpenChange(false);
      }
    };
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  }, [speedMenuOpen, helpMenuOpen, onSpeedMenuOpenChange, onHelpMenuOpenChange]);

  useEffect(() => {
    const ids = ['cr-mini-tooltip-popover', 'cr-full-tooltip-popover'];
    const listeners: Array<[HTMLElement, (e: Event) => void]> = [];
    for (const id of ids) {
      const el = document.getElementById(id);
      if (!el) continue;
      const handler = (e: Event) => {
        const te = e as Event & { newState?: string };
        onTooltipMenuOpenChange?.(te.newState === 'open');
      };
      el.addEventListener('toggle', handler);
      listeners.push([el, handler]);
    }
    return () => {
      for (const [el, handler] of listeners) {
        el.removeEventListener('toggle', handler);
      }
    };
  }, [collapsed, isDock, onTooltipMenuOpenChange]);

  const isPlaying = snapshot.state === 'Playing';
  const hasSource = Boolean(snapshot.symbol);
  const isBridgeStale = hasSource && bridgeStatus.status !== 'Connected';
  const activeStep = STEP_MODES[stepIndex];
  const rawClockText = formatClockHms(snapshot.chart_ms, snapshot.utc_sec);
  const clockText = hasSource && rawClockText === '--:--:--' ? 'Ready' : rawClockText;
  const fullIso = formatIsoDateTime(snapshot.chart_ms, snapshot.utc_sec);
  const shortDate = fullIso.length >= 10 && /^\d{4}-/.test(fullIso) ? fullIso.slice(5, 10) : '';

  const nudgeSlider = (delta: number) => {
    const pos = speedToSlider(speedValue, speedMode);
    const nextPos = Math.max(0, Math.min(100, pos + delta));
    onSetSpeedMode(speedMode, sliderToSpeed(nextPos, speedMode));
  };

  const renderSpeedTrigger = () => (
    <button
      type="button"
      onClick={() => {
        onHelpMenuOpenChange(false);
        onSpeedMenuOpenChange(!speedMenuOpen);
      }}
      aria-expanded={speedMenuOpen}
      aria-controls="cr-speed-tray"
      title="Playback speed slider (switch between Real Time and Ticks/sec)"
      className={`h-6 px-1.5 rounded-md border text-[11px] font-mono font-medium tabular-nums inline-flex items-center gap-0.5 cursor-pointer shrink-0 transition-colors ${
        speedMenuOpen
          ? 'border-[var(--cr-ink)] bg-[var(--cr-surface-subtle)] text-[var(--cr-ink)]'
          : 'border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] bg-[var(--cr-surface)] text-[var(--cr-ink)]'
      }`}
    >
      <span>{formatSpeed(speedValue, speedMode)}</span>
      {speedMenuOpen ? (
        <ChevronUp size={10} className="text-[var(--cr-muted)]" />
      ) : (
        <ChevronDown size={10} className="text-[var(--cr-muted)]" />
      )}
    </button>
  );

  const renderSpeedTray = () => {
    if (!speedMenuOpen) return null;
    const sliderPos = speedToSlider(speedValue, speedMode);
    const presets = speedMode === 'ticks' ? TICK_QUICK_PRESETS : TIME_QUICK_PRESETS;
    return (
      <div
        id="cr-speed-tray"
        className="w-full px-2.5 py-2 border-t border-[var(--cr-border)] bg-[var(--cr-surface)] space-y-2"
      >
        <div className="flex items-center justify-between gap-2">
          <div className="inline-flex bg-[var(--cr-surface-subtle)] p-0.5 rounded-md">
            <button
              type="button"
              onClick={() => onSetSpeedMode('time', speedMode === 'time' ? speedValue : 5)}
              title="Advance by chart seconds per real second"
              className={`h-5 px-2 rounded text-[10px] font-medium cursor-pointer transition-colors ${
                speedMode === 'time'
                  ? 'bg-[var(--cr-surface)] text-[var(--cr-ink)] border border-[var(--cr-border)]'
                  : 'text-[var(--cr-muted)] hover:text-[var(--cr-ink)] border border-transparent'
              }`}
            >
              Real Time
            </button>
            <button
              type="button"
              onClick={() => onSetSpeedMode('ticks', speedMode === 'ticks' ? speedValue : 15)}
              title="Advance by fixed ticks per real second"
              className={`h-5 px-2 rounded text-[10px] font-medium cursor-pointer transition-colors ${
                speedMode === 'ticks'
                  ? 'bg-[var(--cr-surface)] text-[var(--cr-ink)] border border-[var(--cr-border)]'
                  : 'text-[var(--cr-muted)] hover:text-[var(--cr-ink)] border border-transparent'
              }`}
            >
              Ticks / s
            </button>
          </div>

          <div className="flex items-center gap-1">
            {presets.map((p) => (
              <button
                key={p.value}
                type="button"
                onClick={() => onSetSpeedMode(speedMode, p.value)}
                className={`h-5 px-1.5 rounded text-[10px] font-mono tabular-nums cursor-pointer transition-colors ${
                  speedValue === p.value
                    ? 'bg-[var(--cr-primary)] text-[var(--cr-primary-ink)]'
                    : 'bg-[var(--cr-surface-subtle)] text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)]'
                }`}
              >
                {p.label}
              </button>
            ))}
          </div>
        </div>

        {/* Logarithmic Speed Slider */}
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => nudgeSlider(-6)}
            aria-label="Slower"
            title="Slower"
            className="h-5 w-5 rounded border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] inline-flex items-center justify-center text-[var(--cr-ink)] cursor-pointer shrink-0"
          >
            <Minus size={10} />
          </button>

          <input
            type="range"
            min={0}
            max={100}
            step={1}
            value={sliderPos}
            aria-label={speedMode === 'ticks' ? 'Ticks per second slider' : 'Time speed slider'}
            onChange={(e) => {
              const nextVal = sliderToSpeed(Number(e.target.value), speedMode);
              onSetSpeedMode(speedMode, nextVal);
            }}
            className="cr-slider flex-1 min-w-0"
          />

          <button
            type="button"
            onClick={() => nudgeSlider(6)}
            aria-label="Faster"
            title="Faster"
            className="h-5 w-5 rounded border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] inline-flex items-center justify-center text-[var(--cr-ink)] cursor-pointer shrink-0"
          >
            <Plus size={10} />
          </button>

          <span className="min-w-[56px] text-right font-mono text-[11px] font-semibold tabular-nums text-[var(--cr-ink)] shrink-0">
            {formatSpeed(speedValue, speedMode)}
          </span>
        </div>

        {/* Compact Step Unit Row */}
        <div className="flex items-center justify-between gap-2 pt-1.5 border-t border-[var(--cr-border-soft)]">
          <span className="text-[10px] text-[var(--cr-muted)]">
            Step button (<span className="font-mono">.</span>)
          </span>
          <div className="flex items-center gap-1">
            {STEP_MODES.map((m, idx) => (
              <button
                key={m.label}
                type="button"
                onClick={() => setStepIndex(idx)}
                className={`h-5 px-1.5 rounded text-[10px] font-mono tabular-nums cursor-pointer transition-colors ${
                  stepIndex === idx
                    ? 'bg-[var(--cr-primary)] text-[var(--cr-primary-ink)]'
                    : 'bg-[var(--cr-surface-subtle)] text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)]'
                }`}
              >
                {m.label}
              </button>
            ))}
          </div>
        </div>
      </div>
    );
  };

  const renderHelpTray = () => {
    if (!helpMenuOpen) return null;
    return (
      <div
        id="cr-help-tray"
        className="w-full px-3 py-2 border-t border-[var(--cr-border)] bg-[var(--cr-surface)] grid grid-cols-2 gap-x-4 gap-y-1 text-[10px]"
      >
        <div className="font-semibold text-[var(--cr-ink)] mb-0.5">Controls</div>
        <div className="font-semibold text-[var(--cr-ink)] mb-0.5">Plugin Bar & Keys</div>
        <div className="text-[var(--cr-ink-secondary)]"><span className="font-mono text-[var(--cr-ink)]">Play / .</span> — Play/Pause (Space) &amp; step (.)</div>
        <div className="text-[var(--cr-ink-secondary)]"><span className="font-mono text-[var(--cr-ink)]">12:00 / Next</span> — Jump to session time</div>
        <div className="text-[var(--cr-ink-secondary)]"><span className="font-mono text-[var(--cr-ink)]">Speed</span> — Drag slider (Time vs Ticks/s)</div>
        <div className="text-[var(--cr-ink-secondary)]"><span className="font-mono text-[var(--cr-ink)]">Mark 14:30</span> — Auto-hiding vertical line</div>
        <div className="text-[var(--cr-ink-secondary)]"><span className="font-mono text-[var(--cr-ink)]">Journal icon</span> — Detachable corner logger</div>
        <div className="text-[var(--cr-ink-secondary)]"><span className="font-mono text-[var(--cr-ink)]">Save</span> — Checkpoint session folder</div>
        <div className="text-[var(--cr-ink-secondary)]"><span className="font-mono text-[var(--cr-ink)]">Pin icon</span> — Attach over MT5 (r-click: top)</div>
        <div className="text-[var(--cr-ink-secondary)]"><span className="font-mono text-[var(--cr-ink)]">TZ / News</span> — Switch timezone / open news</div>
        <div className="text-[var(--cr-ink-secondary)]"><span className="font-mono text-[var(--cr-ink)]">Sliders</span> — Settings, Timezone, Plugins, Logs</div>
        <div className="text-[var(--cr-ink-secondary)]"><span className="font-mono text-[var(--cr-ink)]">Home / Folder</span> — Switch pair, date, or .ctf</div>
      </div>
    );
  };

  const renderNewsEdgeStripe = () => {
    if (!newsEdgeItems || newsEdgeItems.length === 0) return null;
    const tip = newsEdgeItems
      .map((i) => `${i.currency} ${i.title}${i.time ? ` (${i.time})` : ''}`)
      .join(' · ');
    return (
      <div
        title={tip}
        aria-label={`Watched news today: ${tip}`}
        className="w-1.5 self-stretch flex flex-col overflow-hidden rounded-r-lg shrink-0"
      >
        {newsEdgeItems.map((item, idx) => (
          <div
            key={`${item.title}-${idx}`}
            className="flex-1 w-full"
            style={{ backgroundColor: item.color || '#BE123C' }}
          />
        ))}
      </div>
    );
  };

  const renderJournalRail = () => {
    const thickness = Math.max(3, Math.min(8, dockPreset?.railThicknessPx ?? 4));
    const dirColor = journalRail?.directionColor || null;
    const setupSegs = journalRail?.setupSegments ?? [];
    const resColor = journalRail?.resultColor || null;
    return (
      <div
        aria-label="Journal selection progress"
        className="w-full flex items-stretch gap-1 px-1.5 pb-0.5 pt-0.5 bg-[var(--cr-surface)] rounded-b-xl shrink-0"
      >
        <div
          title={journalRail?.directionLabel ? `Direction: ${journalRail.directionLabel}` : 'Direction (1=Sell, 2=Buy)'}
          className="flex-1 rounded-full bg-[var(--cr-border-soft)] overflow-hidden transition-colors"
          style={{ height: `${thickness}px`, backgroundColor: dirColor ?? undefined }}
        />
        <div
          title={
            setupSegs.length > 0
              ? `Setup: ${setupSegs.map((s) => s.label).join(', ')}`
              : 'Setup (Q/W/E/R)'
          }
          className="flex-[1.35] rounded-full bg-[var(--cr-border-soft)] overflow-hidden flex items-stretch"
          style={{ height: `${thickness}px` }}
        >
          {setupSegs.map((seg, i) => (
            <div
              key={`${seg.label}-${i}`}
              className="flex-1 h-full"
              style={{ backgroundColor: seg.color }}
            />
          ))}
        </div>
        <div
          title={journalRail?.resultLabel ? `Result: ${journalRail.resultLabel}` : 'Result (A=TP, S=SL, D=BE)'}
          className="flex-1 rounded-full bg-[var(--cr-border-soft)] overflow-hidden transition-colors"
          style={{ height: `${thickness}px`, backgroundColor: resColor ?? undefined }}
        />
      </div>
    );
  };

  const tooltipPlugins = plugins.filter(
    (p) =>
      p.enabled &&
      p.contributes.ui.some(
        (u) =>
          u.slot === 'dock.tooltip' ||
          u.slot === 'dock.mini' ||
          u.slot === 'settings.tabs' ||
          u.slot === 'drawer.tabs'
      )
  );

  const renderTooltipPopover = (popoverId: string) => (
    <div id={popoverId} popover="auto" className="cr-tooltip-popover">
      <div className="px-2 py-1 text-[10px] font-semibold uppercase tracking-wider text-[var(--cr-muted)] border-b border-[var(--cr-border-soft)] mb-1">
        Active Plugins
      </div>
      {tooltipPlugins.length === 0 ? (
        <div className="px-2 py-3 text-xs text-[var(--cr-muted)] text-center">
          No active plugins.
        </div>
      ) : (
        <div className="space-y-0.5">
          {tooltipPlugins.map((p) => {
            const settingsUi = p.contributes.ui.find((u) => u.slot === 'settings.tabs');
            const statusText =
              p.widgets['news-pill'] && typeof (p.widgets['news-pill'] as { label?: string }).label === 'string'
                ? (p.widgets['news-pill'] as { label: string }).label
                : p.widgets['journal-toggle'] &&
                    typeof (p.widgets['journal-toggle'] as { text?: string }).text === 'string'
                  ? (p.widgets['journal-toggle'] as { text: string }).text
                  : p.state;
            return (
              <button
                key={p.id}
                type="button"
                onClick={() => {
                  const pop = document.getElementById(popoverId) as HTMLElement & { hidePopover?: () => void };
                  pop?.hidePopover?.();
                  onTooltipMenuOpenChange?.(false);
                  if (settingsUi && onOpenPluginSettings) {
                    onOpenPluginSettings(p.id, settingsUi.id);
                  } else {
                    onOpenStudio('plugins');
                  }
                }}
                className="w-full px-2.5 py-2 rounded-lg hover:bg-[var(--cr-surface-subtle)] flex items-center justify-between gap-2 text-left cursor-pointer transition-colors"
              >
                <div className="min-w-0">
                  <div className="text-xs font-semibold text-[var(--cr-ink)] truncate">
                    {p.name}
                  </div>
                  <div className="text-[10px] font-mono text-[var(--cr-muted)] truncate">
                    {statusText}
                  </div>
                </div>
                <span className="text-[10px] text-[var(--cr-muted)] shrink-0">Open</span>
              </button>
            );
          })}
        </div>
      )}
    </div>
  );

  if (collapsed) {
    const iconSz = dockPreset?.iconSizePx ?? 16;
    const minH = Math.max(42, dockPreset?.heightPx ?? 46);
    const radius = dockPreset?.radiusPx ?? 12;
    return (
      <div
        role="toolbar"
        aria-label="Focus Bar (mini)"
        className="w-full flex flex-col bg-[var(--cr-surface)] border border-[var(--cr-border)] select-none overflow-hidden shadow-sm"
        style={{
          borderRadius: `${radius}px`,
          opacity: dockPreset?.opacity ?? 0.98,
        }}
      >
        <div className="w-full flex items-stretch" style={{ minHeight: `${minH}px` }}>
          <div className="flex-1 min-w-0 px-2.5 flex items-center justify-between gap-2">
            <div className="flex items-center gap-2 min-w-0">
              <div
                data-tauri-drag-region
                className="w-1.5 h-5 rounded-sm bg-[var(--cr-border)] hover:bg-[var(--cr-border-hover)] cursor-grab shrink-0"
                title="Drag dock anywhere"
              />

              <button
                type="button"
                onClick={onPlayPause}
                disabled={!hasSource}
                aria-label={isPlaying ? 'Pause replay' : 'Play replay'}
                title="Play / Pause (Space)"
                className="h-8 w-8 rounded-lg bg-[var(--cr-primary)] hover:bg-[var(--cr-primary-hover)] text-[var(--cr-primary-ink)] inline-flex items-center justify-center cursor-pointer disabled:opacity-40 shrink-0"
              >
                {isPlaying ? <Pause size={iconSz} /> : <Play size={iconSz} />}
              </button>

              <span
                title={fullIso}
                className={`font-mono text-[14px] font-semibold tabular-nums shrink-0 whitespace-nowrap ${
                  isBridgeStale ? 'text-[var(--cr-muted)] italic' : 'text-[var(--cr-ink)]'
                }`}
              >
                {clockText}
              </span>
            </div>

            <div className="flex items-center gap-1 shrink-0">
              {showMiniNext && onMiniNext && (
                <button
                  type="button"
                  onClick={onMiniNext}
                  disabled={!hasSource}
                  aria-label="Next jump slot"
                  title="Jump to next configured session slot"
                  className="h-8 px-2.5 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] bg-[var(--cr-surface)] text-xs font-semibold text-[var(--cr-ink)] inline-flex items-center gap-1 cursor-pointer disabled:opacity-40"
                >
                  <FastForward size={13} />
                  <span>Next</span>
                </button>
              )}

              <button
                type="button"
                onClick={onToggleCornerJournal}
                aria-label="Quick Journal"
                title="Open / hide Quick Journal window"
                className="h-8 w-8 rounded-lg text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)] inline-flex items-center justify-center cursor-pointer"
              >
                <BookOpen size={iconSz - 1} />
              </button>

              <button
                type="button"
                {...({ popovertarget: 'cr-mini-tooltip-popover' } as Record<string, string>)}
                aria-label="Plugin actions list"
                title="Quick plugin tooltip & actions"
                className="h-8 w-8 rounded-lg text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)] inline-flex items-center justify-center cursor-pointer"
              >
                <LayoutGrid size={iconSz - 1} />
              </button>

              <button
                type="button"
                onClick={onToggleCollapse}
                aria-label="Expand Focus Bar"
                title="Expand full Focus Bar"
                className="h-8 w-8 rounded-lg text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)] inline-flex items-center justify-center cursor-pointer"
              >
                <Maximize2 size={iconSz - 2} />
              </button>

              <button
                type="button"
                onClick={() => onOpenStudio('plugins')}
                aria-label="Settings & Plugins"
                title="Settings, Plugins, Workspace & Event Trace"
                className="h-8 w-8 rounded-lg text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)] inline-flex items-center justify-center cursor-pointer"
              >
                <SlidersHorizontal size={iconSz - 1} />
              </button>
            </div>
          </div>
          {renderNewsEdgeStripe()}
        </div>
        {renderJournalRail()}
        {renderTooltipPopover('cr-mini-tooltip-popover')}
      </div>
    );
  }

  if (isDock) {
    return (
      <div
        role="toolbar"
        aria-label="Focus Bar (dock)"
        className="w-full px-1.5 py-1 flex flex-col gap-1 bg-[var(--cr-surface)] border border-[var(--cr-border)] rounded-lg select-none shrink-0"
      >
        <div className="h-6 w-full flex items-center justify-between gap-1 min-w-0">
          <div className="flex items-center gap-1 shrink-0">
            <div
              data-tauri-drag-region
              className="w-1 h-4 rounded-sm bg-[var(--cr-border)] cursor-grab shrink-0"
              title="Drag Focus Bar"
            />
            <button
              type="button"
              onClick={onPlayPause}
              disabled={!hasSource}
              aria-label={isPlaying ? 'Pause replay' : 'Play replay'}
              title="Play / Pause (Space)"
              className="h-6 w-6 rounded-md bg-[var(--cr-primary)] text-[var(--cr-primary-ink)] inline-flex items-center justify-center cursor-pointer disabled:opacity-40 shrink-0"
            >
              {isPlaying ? <Pause size={12} /> : <Play size={12} />}
            </button>
            <button
              type="button"
              onClick={() =>
                onStep(
                  activeStep.bars > 0
                    ? { bars: activeStep.bars, tfSeconds: activeStep.tfSeconds }
                    : { ticks: activeStep.ticks }
                )
              }
              disabled={!hasSource || isPlaying}
              title={`Step ${activeStep.label} (.)`}
              className="h-6 px-1.5 rounded-md border border-[var(--cr-border)] text-[10px] font-mono text-[var(--cr-ink)] cursor-pointer disabled:opacity-40 shrink-0"
            >
              {activeStep.label}
            </button>
            {renderSpeedTrigger()}
          </div>

          <span title={fullIso} className="font-mono text-[10px] font-medium tabular-nums text-[var(--cr-ink)] truncate">
            {clockText}
          </span>
        </div>

        <div className="h-6 pt-0.5 border-t border-[var(--cr-border-soft)] w-full flex items-center justify-between gap-1">
          <div className="flex items-center gap-0.5">
            <button type="button" onClick={onOpenHome} title="Home / Switch Symbol" className="h-5 w-5 rounded hover:bg-[var(--cr-surface-subtle)] inline-flex items-center justify-center cursor-pointer text-[var(--cr-ink-secondary)]">
              <Home size={11} />
            </button>
            <button type="button" onClick={onToggleCornerJournal} title="Pop out corner Journal" className="h-5 w-5 rounded hover:bg-[var(--cr-surface-subtle)] inline-flex items-center justify-center cursor-pointer text-[var(--cr-ink-secondary)]">
              <BookOpen size={11} />
            </button>
            <button type="button" onClick={onSwitchStacked ?? onToggleDrawer} title="Switch to stacked drawer" className="h-5 px-1 rounded text-[10px] bg-[var(--cr-surface-subtle)] text-[var(--cr-ink)] cursor-pointer">
              Stack
            </button>
          </div>
          <div className="flex items-center gap-0.5">
            <button
              type="button"
              onClick={onToggleAnchor}
              onContextMenu={(e) => {
                e.preventDefault();
                onToggleTopmost();
              }}
              title="Pin over MT5 (right-click: Always on Top)"
              className={`h-5 w-5 rounded inline-flex items-center justify-center cursor-pointer ${
                anchored || topmost ? 'bg-[var(--cr-surface-subtle)] text-[var(--cr-ink)]' : 'text-[var(--cr-ink-secondary)]'
              }`}
            >
              <Anchor size={11} />
            </button>
            <button type="button" onClick={() => onOpenStudio('session')} title="Settings & Logs" className="h-5 w-5 rounded hover:bg-[var(--cr-surface-subtle)] inline-flex items-center justify-center cursor-pointer text-[var(--cr-ink-secondary)]">
              <SlidersHorizontal size={11} />
            </button>
          </div>
        </div>
        {renderSpeedTray()}
      </div>
    );
  }

  const hasBarPluginWidgets = plugins.some(
    (p) =>
      p.enabled &&
      p.contributes.ui.some(
        (u) =>
          (u.slot === 'bar.left' ||
            u.slot === 'bar.center' ||
            u.slot === 'status.pills' ||
            u.slot === 'bar.right') &&
          Boolean(p.widgets[u.id])
      )
  );

  return (
    <div
      role="toolbar"
      aria-label="Focus Bar"
      className="w-full flex flex-col bg-[var(--cr-surface)] border border-[var(--cr-border)] rounded-xl select-none shrink-0 overflow-hidden shadow-sm"
    >
      <div className="w-full flex items-stretch">
      <div className="flex-1 min-w-0 flex flex-col">
      {/* Row 1: Crisp Core Replay Strip (40px) */}
      <div className="h-10 w-full px-2 flex items-center justify-between gap-2">
        <div className="flex items-center gap-1 shrink-0">
          <div
            data-tauri-drag-region
            className="w-1 h-4 rounded-sm bg-[var(--cr-border)] cursor-grab shrink-0"
            title="Drag Focus Bar anywhere on screen"
          />

          <button
            type="button"
            onClick={onPlayPause}
            disabled={!hasSource}
            aria-label={isPlaying ? 'Pause replay' : 'Play replay'}
            title={isPlaying ? 'Pause replay (Space)' : 'Play replay (Space)'}
            className="h-6 w-6 rounded-md bg-[var(--cr-primary)] hover:bg-[var(--cr-primary-hover)] text-[var(--cr-primary-ink)] inline-flex items-center justify-center cursor-pointer disabled:opacity-40 shrink-0"
          >
            {isPlaying ? <Pause size={12} /> : <Play size={12} />}
          </button>

          <button
            type="button"
            onClick={() =>
              onStep(
                activeStep.bars > 0
                  ? { bars: activeStep.bars, tfSeconds: activeStep.tfSeconds }
                  : { ticks: activeStep.ticks }
              )
            }
            disabled={!hasSource || isPlaying}
            title={`Step forward ${activeStep.label} (shortcut: .) — change unit inside speed menu`}
            className="h-6 px-1.5 rounded-md border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] bg-[var(--cr-surface)] text-[11px] font-mono font-medium text-[var(--cr-ink)] tabular-nums inline-flex items-center gap-0.5 cursor-pointer disabled:opacity-40 shrink-0"
          >
            <StepForward size={10} className="text-[var(--cr-muted)] shrink-0" />
            <span>{activeStep.label}</span>
          </button>

          {renderSpeedTrigger()}
        </div>

        {/* Center Symbol, Date & Clock */}
        <div
          title={fullIso}
          className="flex items-center gap-1.5 px-2 h-6 rounded-md bg-[var(--cr-surface-subtle)] min-w-0"
        >
          {snapshot.symbol && (
            <span className="text-[11px] font-semibold text-[var(--cr-ink-secondary)] tracking-tight truncate max-w-[72px]">
              {snapshot.symbol}
            </span>
          )}
          {shortDate && (
            <span className="font-mono text-[10px] text-[var(--cr-muted)] tabular-nums shrink-0 hidden sm:inline">
              {shortDate}
            </span>
          )}
          <span
            className={`font-mono text-[11px] font-medium tabular-nums shrink-0 ${
              isBridgeStale ? 'text-[var(--cr-muted)] italic' : 'text-[var(--cr-ink)]'
            }`}
          >
            {clockText}
          </span>
          {sessionSavedPulse && (
            <span className="w-1.5 h-1.5 rounded-full bg-[var(--cr-tp)] shrink-0" title="Session saved" />
          )}
          {isBridgeStale && !toastText && (
            <button
              type="button"
              onClick={() => onOpenStudio('session')}
              title="MT5 Bridge disconnected — click to inspect Settings & Logs"
              className="text-[10px] font-medium text-[var(--cr-be)] hover:underline cursor-pointer shrink-0"
            >
              Offline
            </button>
          )}
        </div>

        {/* Right Crisp Icon Utilities (clear tooltips) */}
        <div className="flex items-center gap-0.5 shrink-0">
          <button
            type="button"
            onClick={onOpenHome}
            aria-label="Home"
            title="Home — pick symbol, date, or timezone"
            className="h-6 w-6 rounded-md text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)] inline-flex items-center justify-center cursor-pointer"
          >
            <Home size={13} />
          </button>

          <button
            type="button"
            onClick={onOpenCtf}
            aria-label="Open file"
            title="Open another .ctf historical file"
            className="h-6 w-6 rounded-md text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)] inline-flex items-center justify-center cursor-pointer"
          >
            <FolderOpen size={13} />
          </button>

          <button
            type="button"
            onClick={onToggleCornerJournal}
            aria-label="Quick Journal"
            title="Open / hide Quick Journal corner window"
            className="h-7 px-2 rounded-md text-xs font-medium text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)] inline-flex items-center gap-1 cursor-pointer"
          >
            <BookOpen size={13} />
            <span className="hidden md:inline">Journal</span>
          </button>

          <button
            type="button"
            {...({ popovertarget: 'cr-full-tooltip-popover' } as Record<string, string>)}
            aria-label="Plugin actions list"
            title="Quick plugin tooltip & actions"
            className="h-7 w-7 rounded-md text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)] inline-flex items-center justify-center cursor-pointer"
          >
            <LayoutGrid size={13} />
          </button>

          <button
            type="button"
            onClick={onToggleDrawer}
            aria-label="Toggle Drawer"
            aria-pressed={drawerOpen}
            title="Toggle News & Journal drawer below bar"
            className={`h-6 w-6 rounded-md inline-flex items-center justify-center cursor-pointer ${
              drawerOpen
                ? 'bg-[var(--cr-surface-subtle)] text-[var(--cr-ink)]'
                : 'text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)]'
            }`}
          >
            <PanelBottom size={13} />
          </button>

          <button
            type="button"
            onClick={() => {
              onSpeedMenuOpenChange(false);
              onHelpMenuOpenChange(!helpMenuOpen);
            }}
            aria-label="Button guide"
            aria-expanded={helpMenuOpen}
            title="Button guide & keyboard shortcuts"
            className={`h-6 w-6 rounded-md inline-flex items-center justify-center cursor-pointer ${
              helpMenuOpen
                ? 'bg-[var(--cr-surface-subtle)] text-[var(--cr-ink)]'
                : 'text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)]'
            }`}
          >
            <HelpCircle size={13} />
          </button>

          <button
            type="button"
            onClick={onToggleCollapse}
            aria-label="Shrink bar"
            title="Shrink to minimal Play + Clock strip"
            className="h-6 w-6 rounded-md text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)] inline-flex items-center justify-center cursor-pointer"
          >
            <Minimize2 size={12} />
          </button>

          <button
            type="button"
            onClick={onToggleAnchor}
            onContextMenu={(e) => {
              e.preventDefault();
              onToggleTopmost();
            }}
            aria-label="Pin to MT5"
            aria-pressed={anchored || topmost}
            title={
              anchored
                ? 'Pinned over MT5 window (click to unpin, right-click for Always on Top)'
                : topmost
                  ? 'Always on Top (click to pin strictly to MT5)'
                  : 'Pin over MT5 window (right-click for Always on Top)'
            }
            className={`h-6 w-6 rounded-md inline-flex items-center justify-center cursor-pointer ${
              anchored || topmost
                ? 'bg-[var(--cr-surface-subtle)] text-[var(--cr-ink)] border border-[var(--cr-border)]'
                : 'text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)]'
            }`}
          >
            <Anchor size={12} />
          </button>

          <button
            type="button"
            onClick={() => onOpenStudio('session')}
            aria-label="Settings & Plugins"
            title="Settings, Timezone, Plugins & Diagnostic Logs"
            className="h-6 w-6 rounded-md text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)] inline-flex items-center justify-center cursor-pointer"
          >
            <SlidersHorizontal size={13} />
          </button>
        </div>
      </div>

      {/* Row 2: Single Slim Plugin Strip (only when plugins mount bar widgets) */}
      {(hasBarPluginWidgets || toastText) && (
        <div className="h-9 px-1.5 border-t border-[var(--cr-border-soft)] bg-[var(--cr-surface-inset)] flex items-center justify-between gap-2 overflow-hidden">
          <div className="flex items-center gap-1 min-w-0 shrink-0">
            <SlotHost slot="bar.left" plugins={plugins} themeVersion={themeVersion} compact />
            <SlotHost slot="bar.center" plugins={plugins} themeVersion={themeVersion} compact />
          </div>
          <div className="flex items-center gap-1 shrink-0">
            {toastText && (
              <button
                type="button"
                onClick={onDismissToast}
                title={toastText}
                className="px-1.5 py-0.5 rounded border border-[var(--cr-border)] bg-[var(--cr-surface)] text-[10px] font-medium text-[var(--cr-ink-secondary)] truncate max-w-[140px] cursor-pointer"
              >
                {toastText}
              </button>
            )}
            <SlotHost slot="status.pills" plugins={plugins} themeVersion={themeVersion} compact />
            <SlotHost slot="bar.right" plugins={plugins} themeVersion={themeVersion} compact />
          </div>
        </div>
      )}

      {renderSpeedTray()}
      {renderHelpTray()}
      </div>
      {renderNewsEdgeStripe()}
      </div>
      {renderJournalRail()}
      {renderTooltipPopover('cr-full-tooltip-popover')}
    </div>
  );
};
