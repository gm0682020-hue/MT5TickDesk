import React, { useEffect, useRef, useState } from 'react';
import {
  Anchor,
  BookOpen,
  ChevronDown,
  ChevronUp,
  FastForward,
  Home,
  Maximize2,
  Minimize2,
  Minus,
  Pause,
  Play,
  Plus,
  SlidersHorizontal,
  StepForward,
} from 'lucide-react';
import type {
  AppSettings,
  BridgeStatusDto,
  JournalRailFlash,
  JournalRailState,
  MiniDockStylePreset,
  NewsEdgeStripeItem,
  OutboxFailureInfo,
  PluginSummaryDto,
  ReplaySnapshot,
  SavePluginsConfig,
  StudioTabId,
} from '../types';
import { resolveLocaleDir, t } from '../i18n';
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
  lang?: string;
  dir?: 'ltr' | 'rtl';
  appSettings?: AppSettings;
  savePluginsCfg?: SavePluginsConfig | null;
  outboxError?: OutboxFailureInfo | null;
  onRetryOutbox?: () => void;
  onUpdateSettings?: (patch: Partial<AppSettings>) => Promise<void>;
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
  journalFlash?: JournalRailFlash | null;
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
  onContentHeightChange?: (height: number) => void;
}

export const FocusBar: React.FC<FocusBarProps> = ({
  snapshot,
  bridgeStatus,
  plugins,
  themeVersion,
  lang: langProp,
  dir: dirProp,
  appSettings,
  savePluginsCfg,
  outboxError,
  onRetryOutbox,
  onUpdateSettings,
  collapsed,
  drawerOpen: _drawerOpen,
  isDock = false,
  anchored,
  topmost,
  speedMenuOpen,
  helpMenuOpen,
  onSpeedMenuOpenChange,
  onHelpMenuOpenChange,
  onTooltipMenuOpenChange: _onTooltipMenuOpenChange,
  sessionSavedPulse,
  toastText = null,
  onDismissToast,
  dockPreset,
  journalRail,
  journalFlash = null,
  newsEdgeItems = [],
  showMiniNext = true,
  onMiniNext,
  onOpenPluginSettings: _onOpenPluginSettings,
  onPlayPause,
  onStep,
  onSetSpeedMode,
  onOpenCtf: _onOpenCtf,
  onOpenHome,
  onToggleCollapse,
  onToggleDrawer,
  onToggleCornerJournal,
  onSwitchStacked,
  onToggleAnchor,
  onToggleTopmost,
  onOpenStudio,
  onContentHeightChange,
}) => {
  const uiLang = langProp || appSettings?.language || 'en';
  const uiDir = dirProp ?? resolveLocaleDir(uiLang, plugins);
  const [stepIndex, setStepIndex] = useState(0);
  const [confirmLeaveDock, setConfirmLeaveDock] = useState(false);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const speedMode: 'time' | 'ticks' = snapshot.speed_mode === 'ticks' ? 'ticks' : 'time';
  const speedValue = snapshot.speed_value ?? snapshot.speed;

  // Report live rendered DOM height so Tauri auto-fits the FocusBar OS window with zero clipping
  useEffect(() => {
    if (!onContentHeightChange) return;
    const el = rootRef.current;
    if (!el) return;
    const measure = () => {
      const h = Math.ceil(el.getBoundingClientRect().height);
      if (h > 0) onContentHeightChange(h);
    };
    measure();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => measure());
    ro.observe(el);
    return () => ro.disconnect();
  }, [onContentHeightChange, collapsed, isDock, speedMenuOpen, helpMenuOpen, toastText, outboxError, plugins]);

  useEffect(() => {
    if (!confirmLeaveDock) return;
    const timer = window.setTimeout(() => setConfirmLeaveDock(false), 3000);
    return () => window.clearTimeout(timer);
  }, [confirmLeaveDock]);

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

  const isPlaying = snapshot.state === 'Playing';
  const hasSource = Boolean(snapshot.symbol);
  const isBridgeStale = hasSource && bridgeStatus.status !== 'Connected';
  const activeStep = STEP_MODES[stepIndex];
  const rawClockText = formatClockHms(snapshot.chart_ms, snapshot.utc_sec);
  const isWarming = snapshot.state === 'WarmingUp';
  const clockText = isWarming
    ? t(uiLang, 'loadingWarmup')
    : hasSource && rawClockText === '--:--:--'
      ? t(uiLang, 'ready')
      : rawClockText;
  const fullIso = formatIsoDateTime(snapshot.chart_ms, snapshot.utc_sec);
  const shortDate = fullIso.length >= 10 && /^\d{4}-/.test(fullIso) ? fullIso.slice(5, 10) : '';
  const dateClockText = isWarming
    ? t(uiLang, 'loadingWarmup')
    : hasSource && rawClockText === '--:--:--'
      ? t(uiLang, 'ready')
      : shortDate
        ? `${shortDate} ${clockText}`
        : clockText;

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
      title="Playback speed slider (Real Time vs Ticks/sec)"
      className={`h-8 px-2.5 rounded-lg border text-xs font-mono font-semibold tabular-nums inline-flex items-center gap-1 cursor-pointer shrink-0 transition-colors ${
        speedMenuOpen
          ? 'border-[var(--cr-ink)] bg-[var(--cr-surface-subtle)] text-[var(--cr-ink)]'
          : 'border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] bg-[var(--cr-surface)] text-[var(--cr-ink)]'
      }`}
    >
      <span>{formatSpeed(speedValue, speedMode)}</span>
      {speedMenuOpen ? (
        <ChevronUp size={12} className="text-[var(--cr-muted)]" />
      ) : (
        <ChevronDown size={12} className="text-[var(--cr-muted)]" />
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
        <div className="flex flex-wrap items-center justify-between gap-1.5">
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
              {t(uiLang, 'realTime')}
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
              {t(uiLang, 'ticksPerSec')}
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

          <span dir="ltr" className="min-w-[56px] text-end font-mono text-[11px] font-semibold tabular-nums text-[var(--cr-ink)] shrink-0">
            {formatSpeed(speedValue, speedMode)}
          </span>
        </div>

        {/* Compact Step Unit Row */}
        <div className="flex items-center justify-between gap-2 pt-1.5 border-t border-[var(--cr-border-soft)]">
          <span className="text-[10px] text-[var(--cr-muted)]">
            {t(uiLang, 'stepButtonLabel')} (<span className="font-mono">.</span>)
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
        dir={uiDir}
        className="w-full px-3 py-2 border-t border-[var(--cr-border)] bg-[var(--cr-surface)] grid grid-cols-2 gap-x-4 gap-y-1 text-[10px]"
      >
        <div className="font-semibold text-[var(--cr-ink)] mb-0.5">{t(uiLang, 'helpControls')}</div>
        <div className="font-semibold text-[var(--cr-ink)] mb-0.5">{t(uiLang, 'helpPluginKeys')}</div>
        <div className="text-[var(--cr-ink-secondary)]"><span dir="ltr" className="font-mono text-[var(--cr-ink)]">Play / .</span> — {t(uiLang, 'helpPlayStep')}</div>
        <div className="text-[var(--cr-ink-secondary)]"><span dir="ltr" className="font-mono text-[var(--cr-ink)]">12:00 / Next</span> — {t(uiLang, 'helpJumpSlot')}</div>
        <div className="text-[var(--cr-ink-secondary)]"><span dir="ltr" className="font-mono text-[var(--cr-ink)]">Speed</span> — {t(uiLang, 'helpSpeedSlider')}</div>
        <div className="text-[var(--cr-ink-secondary)]"><span dir="ltr" className="font-mono text-[var(--cr-ink)]">Mark 14:30</span> — {t(uiLang, 'helpMarkLine')}</div>
        <div className="text-[var(--cr-ink-secondary)]"><span dir="ltr" className="font-mono text-[var(--cr-ink)]">Journal</span> — {t(uiLang, 'helpJournalBtn')}</div>
        <div className="text-[var(--cr-ink-secondary)]"><span dir="ltr" className="font-mono text-[var(--cr-ink)]">Save</span> — {t(uiLang, 'helpSaveBtn')}</div>
        <div className="text-[var(--cr-ink-secondary)]"><span dir="ltr" className="font-mono text-[var(--cr-ink)]">Pin</span> — {t(uiLang, 'helpPinBtn')}</div>
        <div className="text-[var(--cr-ink-secondary)]"><span dir="ltr" className="font-mono text-[var(--cr-ink)]">TZ / News</span> — {t(uiLang, 'helpTzNews')}</div>
        <div className="text-[var(--cr-ink-secondary)]"><span dir="ltr" className="font-mono text-[var(--cr-ink)]">Sliders</span> — {t(uiLang, 'helpSlidersBtn')}</div>
        <div className="text-[var(--cr-ink-secondary)]"><span dir="ltr" className="font-mono text-[var(--cr-ink)]">Home / Folder</span> — {t(uiLang, 'helpHomeFolder')}</div>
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
    const thickness = Math.max(5, Math.min(8, dockPreset?.railThicknessPx ?? 6));
    const flashing = Boolean(journalFlash);
    const dirColor = flashing
      ? journalFlash?.directionColor || null
      : journalRail?.directionColor || null;
    const setupSegs = flashing
      ? (journalFlash?.setupSegments ?? [])
      : (journalRail?.setupSegments ?? []);
    const resColor = flashing
      ? journalFlash?.resultColor || null
      : journalRail?.resultColor || null;
    const flashKey = flashing ? `flash-${journalFlash!.seq}` : 'idle';
    return (
      <div
        key={flashKey}
        dir="ltr"
        aria-label="Journal selection progress"
        className="w-full flex items-stretch gap-1 px-2 pb-1.5 pt-0.5 bg-[var(--cr-surface)] rounded-b-xl shrink-0"
      >
        <div
          title={journalRail?.directionLabel ? `Direction: ${journalRail.directionLabel}` : 'Direction (1=Sell, 2=Buy)'}
          className={`flex-1 rounded-full bg-[var(--cr-border)] overflow-hidden transition-colors ${
            flashing && dirColor ? 'cr-rail-segment-glow' : ''
          }`}
          style={{
            height: `${thickness}px`,
            backgroundColor: dirColor ?? undefined,
            ['--cr-glow-color' as string]: dirColor ?? undefined,
          }}
        />
        <div
          title={
            setupSegs.length > 0
              ? `Setup: ${setupSegs.map((s) => s.label).join(', ')}`
              : 'Setup (Q/W/E/R)'
          }
          className={`flex-[1.35] rounded-full bg-[var(--cr-border)] overflow-hidden flex items-stretch ${
            flashing && setupSegs.length > 0 ? 'cr-rail-segment-glow' : ''
          }`}
          style={{
            height: `${thickness}px`,
            ['--cr-glow-color' as string]: setupSegs[0]?.color ?? undefined,
          }}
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
          className={`flex-1 rounded-full bg-[var(--cr-border)] overflow-hidden transition-colors ${
            flashing && resColor ? 'cr-rail-segment-glow' : ''
          }`}
          style={{
            height: `${thickness}px`,
            backgroundColor: resColor ?? undefined,
            ['--cr-glow-color' as string]: resColor ?? undefined,
          }}
        />
      </div>
    );
  };

  if (collapsed) {
    const iconSz = dockPreset?.iconSizePx ?? 16;
    const minH = Math.max(44, dockPreset?.heightPx ?? 48);
    const radius = dockPreset?.radiusPx ?? 12;
    return (
      <div
        ref={rootRef}
        dir="ltr"
        role="toolbar"
        aria-label={t(uiLang, 'focusBarMini')}
        className="w-full flex flex-col shrink-0 bg-[var(--cr-surface)] border border-[var(--cr-border)] select-none overflow-hidden shadow-sm"
        style={{
          borderRadius: `${radius}px`,
          opacity: dockPreset?.opacity ?? 0.98,
        }}
      >
        <div className="w-full flex items-stretch" style={{ minHeight: `${minH}px` }}>
          <div className="flex-1 min-w-0 px-2.5 flex items-center justify-between gap-1.5">
            <div className="flex items-center gap-1.5 min-w-0">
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

              {renderSpeedTrigger()}

              <span
                title={fullIso}
                className={`font-mono text-[13px] font-semibold tabular-nums truncate ${
                  isBridgeStale ? 'text-[var(--cr-muted)] italic' : 'text-[var(--cr-ink)]'
                }`}
              >
                {dateClockText}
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
                onClick={onToggleCollapse}
                aria-label="Expand Focus Bar"
                title="Expand Focus Bar"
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
        {renderSpeedTray()}
        {renderJournalRail()}
      </div>
    );
  }

  if (isDock) {
    return (
      <div
        ref={rootRef}
        dir="ltr"
        role="toolbar"
        aria-label={t(uiLang, 'focusBarDock')}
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
            <button
              type="button"
              onClick={() => {
                if (hasSource && !confirmLeaveDock) {
                  setConfirmLeaveDock(true);
                  return;
                }
                setConfirmLeaveDock(false);
                onOpenHome();
              }}
              title={hasSource ? t(uiLang, 'switchOrEndSession') : 'Home / Switch Symbol'}
              className={`h-5 rounded inline-flex items-center justify-center cursor-pointer ${
                confirmLeaveDock
                  ? 'px-1.5 bg-[var(--cr-sl-bg)] text-[var(--cr-sl)] text-[10px] font-semibold'
                  : 'w-5 hover:bg-[var(--cr-surface-subtle)] text-[var(--cr-ink-secondary)]'
              }`}
            >
              {confirmLeaveDock ? t(uiLang, 'leaveBtnShort') : <Home size={11} />}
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
        {renderJournalRail()}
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
      ref={rootRef}
      dir="ltr"
      role="toolbar"
      aria-label={t(uiLang, 'focusBar')}
      className="w-full flex flex-col bg-[var(--cr-surface)] border border-[var(--cr-border)] rounded-xl select-none shrink-0 overflow-hidden shadow-sm"
    >
      <div className="w-full flex items-stretch">
        <div className="flex-1 min-w-0 flex flex-col">
          {/* Row 1: Minimal, Readable Core Replay Strip matching mini dock (48px) */}
          <div className="h-12 w-full px-2.5 flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5 shrink-0">
              <div
                data-tauri-drag-region
                className="w-1.5 h-5 rounded-sm bg-[var(--cr-border)] hover:bg-[var(--cr-border-hover)] cursor-grab shrink-0"
                title="Drag Focus Bar anywhere on screen"
              />

              <button
                type="button"
                onClick={onPlayPause}
                disabled={!hasSource}
                aria-label={isPlaying ? 'Pause replay' : 'Play replay'}
                title={isPlaying ? 'Pause replay (Space)' : 'Play replay (Space)'}
                className="h-8 w-8 rounded-lg bg-[var(--cr-primary)] hover:bg-[var(--cr-primary-hover)] text-[var(--cr-primary-ink)] inline-flex items-center justify-center cursor-pointer disabled:opacity-40 shrink-0"
              >
                {isPlaying ? <Pause size={15} /> : <Play size={15} />}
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
                title={`Step forward ${activeStep.label} (shortcut: .)`}
                className="h-8 px-2 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] bg-[var(--cr-surface)] text-xs font-mono font-semibold text-[var(--cr-ink)] tabular-nums inline-flex items-center gap-1 cursor-pointer disabled:opacity-40 shrink-0"
              >
                <StepForward size={12} className="text-[var(--cr-muted)] shrink-0" />
                <span>{activeStep.label}</span>
              </button>

              {renderSpeedTrigger()}
            </div>

            {/* Center Symbol + Date + Clock together */}
            <div
              title={fullIso}
              className="flex items-center gap-2 px-2.5 h-8 rounded-lg bg-[var(--cr-surface-subtle)] min-w-0 shrink-0"
            >
              {snapshot.symbol && (
                <span className="text-xs font-bold text-[var(--cr-ink-secondary)] tracking-tight whitespace-nowrap truncate max-w-[110px]">
                  {snapshot.symbol}
                </span>
              )}
              <span
                className={`font-mono text-[13px] font-semibold tabular-nums whitespace-nowrap ${
                  isBridgeStale ? 'text-[var(--cr-muted)] italic' : 'text-[var(--cr-ink)]'
                }`}
              >
                {dateClockText}
              </span>
              {sessionSavedPulse && (
                <span className="w-2 h-2 rounded-full bg-[var(--cr-tp)] shrink-0" title="Session saved" />
              )}
              {isBridgeStale && !toastText && (
                <button
                  type="button"
                  onClick={() => onOpenStudio('session')}
                  title="MT5 Bridge disconnected — click to inspect Settings & Logs"
                  className="text-[11px] font-semibold text-[var(--cr-be)] hover:underline cursor-pointer shrink-0"
                >
                  {t(uiLang, 'offline')}
                </button>
              )}
            </div>

            {/* Right Minimal Controls (no Home/Open/Help/Drawer/LayoutGrid clutter) */}
            <div className="flex items-center gap-1 shrink-0">
              <button
                type="button"
                onClick={onToggleCornerJournal}
                aria-label="Quick Journal"
                title="Open / hide Quick Journal corner window"
                className="h-8 w-8 rounded-lg text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)] inline-flex items-center justify-center cursor-pointer"
              >
                <BookOpen size={15} />
              </button>

              <button
                type="button"
                onClick={onToggleCollapse}
                aria-label="Shrink bar"
                title="Shrink to minimal Play + Clock dock"
                className="h-8 w-8 rounded-lg text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)] inline-flex items-center justify-center cursor-pointer"
              >
                <Minimize2 size={14} />
              </button>

              <button
                type="button"
                onClick={() => onOpenStudio('plugins')}
                aria-label="Settings & Plugins"
                title="Settings, Plugins, Home, Timezone & Event Trace"
                className="h-8 w-8 rounded-lg text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)] inline-flex items-center justify-center cursor-pointer"
              >
                <SlidersHorizontal size={15} />
              </button>
            </div>
          </div>

          {/* Row 2: Action Strip — wraps cleanly on any dock width; ResizeObserver fits OS window height so nothing is EVER clipped */}
          {(hasBarPluginWidgets || toastText || outboxError || appSettings?.showBarModeToggle || appSettings?.autoPauseEnabled) && (
            <div className="min-h-9 py-1.5 px-2.5 border-t border-[var(--cr-border-soft)] bg-[var(--cr-surface-inset)] flex flex-wrap items-center justify-between gap-1.5">
              <div className="flex flex-wrap items-center gap-1.5 min-w-0">
                <SlotHost slot="bar.left" plugins={plugins} themeVersion={themeVersion} lang={uiLang} compact surface="expanded" savePluginsCfg={savePluginsCfg} />
                <SlotHost slot="bar.center" plugins={plugins} themeVersion={themeVersion} lang={uiLang} compact surface="expanded" savePluginsCfg={savePluginsCfg} />
                {appSettings?.showBarModeToggle && (
                  <button
                    type="button"
                    onClick={() => void onUpdateSettings?.({ barStepAtEnd: !appSettings.barStepAtEnd })}
                    title="Toggle candle step target: Bar Start vs Bar End"
                    className="h-6 px-1.5 rounded border border-[var(--cr-border)] bg-[var(--cr-surface)] text-[10px] font-mono text-[var(--cr-ink)] cursor-pointer shrink-0"
                  >
                    {appSettings.barStepAtEnd ? t(uiLang, 'barEnd') : t(uiLang, 'barStart')}
                  </button>
                )}
                {appSettings?.autoPauseEnabled && (
                  <span
                    title="Auto-Pause is enabled (configure price/time in Settings)"
                    className="h-6 px-1.5 rounded border border-[var(--cr-border)] bg-[var(--cr-be-bg)] text-[10px] font-mono text-[var(--cr-be)] inline-flex items-center shrink-0"
                  >
                    AP{appSettings.autoPausePrice ? `:${appSettings.autoPausePrice}` : ''}
                  </span>
                )}
              </div>
              <div className="flex flex-wrap items-center gap-1.5 min-w-0">
                {outboxError && onRetryOutbox && (
                  <button
                    type="button"
                    onClick={onRetryOutbox}
                    title={`MT5 failed batch #${outboxError.batchSeq}: ${outboxError.reason}`}
                    className="h-6 px-2 rounded-md border border-[var(--cr-sl)] bg-[var(--cr-sl-bg)] text-[10px] font-semibold text-[var(--cr-sl)] cursor-pointer shrink-0"
                  >
                    {t(uiLang, 'retryBatch')} #{outboxError.batchSeq}
                  </button>
                )}
                {toastText && (
                  <button
                    type="button"
                    dir="auto"
                    onClick={onDismissToast}
                    title={toastText}
                    className="px-2 py-0.5 rounded-md border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs font-medium text-[var(--cr-ink-secondary)] truncate max-w-[160px] cursor-pointer"
                  >
                    {toastText}
                  </button>
                )}
                <SlotHost slot="status.pills" plugins={plugins} themeVersion={themeVersion} lang={uiLang} compact surface="expanded" savePluginsCfg={savePluginsCfg} />
                <SlotHost slot="bar.right" plugins={plugins} themeVersion={themeVersion} lang={uiLang} compact surface="expanded" savePluginsCfg={savePluginsCfg} />
              </div>
            </div>
          )}

          {renderSpeedTray()}
          {renderHelpTray()}
        </div>
        {renderNewsEdgeStripe()}
      </div>
      {renderJournalRail()}
    </div>
  );
};
