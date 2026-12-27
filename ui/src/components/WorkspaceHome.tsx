import React, { useEffect, useState } from 'react';
import {
  ArrowLeft,
  ArrowRight,
  CheckCircle2,
  ExternalLink,
  FolderOpen,
  History,
  PanelTop,
  Play,
  RefreshCw,
  RotateCcw,
  SlidersHorizontal,
  Trash2,
  TriangleAlert,
} from 'lucide-react';
import { ipc, isTauriRuntime } from '../ipc';
import { getAvailableLanguages, resolveLocaleDir, t, type AppLang } from '../i18n';
import type {
  AppSettings,
  BridgeStatusDto,
  CtfProfileDto,
  LocalCtfEntry,
  PluginSummaryDto,
  ReplaySnapshot,
  StudioTabId,
  WorkspaceSaveSummary,
} from '../types';
import { formatIsoDateTime, TZ_PRESETS } from '../utils/time';
import { InfoTip } from './InfoTip';

const TIMEFRAMES = ['M1', 'M5', 'M15', 'M30', 'H1', 'H4', 'D1'];

type HomeView = 'home' | 'new' | 'load';

interface WorkspaceHomeProps {
  snapshot: ReplaySnapshot;
  bridgeStatus: BridgeStatusDto;
  plugins: PluginSummaryDto[];
  appSettings: AppSettings;
  lang?: string;
  dir?: 'ltr' | 'rtl';
  onUpdateSettings: (patch: Partial<AppSettings>) => Promise<void>;
  onTimezoneChange: (mode: string, customOffsetMinutes: number) => Promise<void>;
  onStartSimulation: (opts: {
    path: string;
    startDate: string;
    timeframe: string;
    warmupDays: number;
    tzMode: string;
    customTzOffsetMinutes: number;
    sessionName?: string;
    createNewSession?: boolean;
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
  lang: langProp,
  dir: dirProp,
  onUpdateSettings,
  onTimezoneChange: _onTimezoneChange,
  onStartSimulation,
  onOpenCtf,
  onEnterFocusBar,
  onOpenStudio,
}) => {
  const lang: AppLang = langProp || appSettings.language || 'en';
  const dir: 'ltr' | 'rtl' = dirProp ?? resolveLocaleDir(lang, plugins);
  const availableLangs = getAvailableLanguages(plugins);
  const [view, setView] = useState<HomeView>('home');
  const [wizardStep, setWizardStep] = useState<1 | 2 | 3>(1);

  const [archives, setArchives] = useState<LocalCtfEntry[]>([]);
  const [scanning, setScanning] = useState(false);
  const [selectedPath, setSelectedPath] = useState(appSettings.lastCtfPath || '');
  const [profile, setProfile] = useState<CtfProfileDto | null>(null);
  const [inspectError, setInspectError] = useState<string | null>(null);
  const [profiling, setProfiling] = useState(false);
  const [startDate, setStartDate] = useState(appSettings.lastStartDate || '');
  const [timeframe, setTimeframe] = useState(appSettings.lastTimeframe || 'M5');
  const [warmupDays, setWarmupDays] = useState(appSettings.lastWarmupDays ?? 7);
  const [tzMode, setTzMode] = useState(appSettings.tzMode || 'NY_CLOSE_EET');
  const [customOffset, setCustomOffset] = useState(appSettings.customTzOffsetMinutes || 0);
  const [sessionName, setSessionName] = useState('');
  const [starting, setStarting] = useState(false);

  const [saves, setSaves] = useState<WorkspaceSaveSummary[]>([]);
  const [loadingSaves, setLoadingSaves] = useState(false);
  const [pendingDelete, setPendingDelete] = useState<WorkspaceSaveSummary | null>(null);
  const [deleteMsg, setDeleteMsg] = useState<string | null>(null);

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

  const inspectFile = async (path: string): Promise<CtfProfileDto | null> => {
    if (!path) {
      setProfile(null);
      setInspectError(null);
      return null;
    }
    if (!isTauriRuntime()) {
      setProfile(null);
      setInspectError(null);
      return null;
    }
    setProfiling(true);
    setInspectError(null);
    try {
      const p = await ipc.replayInspectCtfProfile(path);
      setProfile(p);
      // Auto-recommend fixed UTC for 24/7 crypto or broker-shifted files
      if (p.recommendedTz && p.recommendedTz !== tzMode && (p.is24_7 || p.clockGuess === 'possible_broker_shifted')) {
        setTzMode(p.recommendedTz);
      }
      if (p.firstDateIso && p.lastDateIso) {
        setStartDate((prev) => {
          if (!prev || prev < p.firstDateIso || prev > p.lastDateIso) {
            return defaultMidDate(p.firstDateIso, p.lastDateIso);
          }
          return prev;
        });
      }
      return p;
    } catch (err) {
      setProfile(null);
      const msg = err instanceof Error ? err.message : String(err);
      setInspectError(msg || 'Failed to read .ctf file');
      void ipc.logUiEvent('WARN', `CTF inspect failed (${path}): ${msg}`, 'replay');
      return null;
    } finally {
      setProfiling(false);
    }
  };

  const scanArchives = async (extraDir?: string, preserveSelected = false) => {
    setScanning(true);
    try {
      const targetDir = extraDir ?? appSettings.lastCtfDir ?? undefined;
      const list = await ipc.replayScanLocalCtfs(targetDir);
      setArchives(list);
      if (preserveSelected && selectedPath) {
        return;
      }
      if (list.length > 0) {
        const curExists = selectedPath ? list.some((a) => a.path === selectedPath) : false;
        if (!curExists && !profile) {
          const remembered = appSettings.lastCtfPath
            ? list.find((a) => a.path === appSettings.lastCtfPath)
            : undefined;
          const picked = remembered ?? list[0];
          setSelectedPath(picked.path);
          setStartDate(defaultMidDate(picked.startDate, picked.endDate));
          void inspectFile(picked.path);
        } else if (selectedPath && !profile && isTauriRuntime()) {
          void inspectFile(selectedPath);
        }
      } else if (selectedPath && isTauriRuntime()) {
        const p = await inspectFile(selectedPath);
        if (!p) {
          setSelectedPath('');
        }
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      void ipc.logUiEvent('WARN', `CTF scan failed: ${msg}`, 'replay');
      setInspectError(msg);
    } finally {
      setScanning(false);
    }
  };

  const loadSaves = async () => {
    setLoadingSaves(true);
    try {
      const ws = await ipc.workspaceStatus();
      setSaves(ws.saves ?? []);
    } catch {
      setSaves([]);
    } finally {
      setLoadingSaves(false);
    }
  };

  useEffect(() => {
    if (view === 'new') {
      void scanArchives(appSettings.lastCtfDir ?? undefined);
    } else if (view === 'load') {
      void loadSaves();
    }
  }, [view]);

  const handleSelectArchive = (path: string) => {
    setSelectedPath(path);
    setProfile(null);
    setInspectError(null);
    const entry = archives.find((a) => a.path === path);
    if (entry) {
      setStartDate(defaultMidDate(entry.startDate, entry.endDate));
    }
    void inspectFile(path);
  };

  const handleBrowseFolder = async () => {
    if (!isTauriRuntime()) {
      onOpenCtf();
      return;
    }
    const picked = await ipc.fsPickFolder(t(lang, 'browseFolder'));
    if (picked) {
      void onUpdateSettings({ lastCtfDir: picked.path });
      await scanArchives(picked.path);
    }
  };

  const handleBrowseFile = async () => {
    if (!isTauriRuntime()) {
      onOpenCtf();
      return;
    }
    const picked = await ipc.fsPickOpen(
      [{ name: 'Tick Archive (.ctf)', extensions: ['ctf'] }],
      t(lang, 'browseFile')
    );
    if (picked) {
      setSelectedPath(picked.path);
      setProfile(null);
      setInspectError(null);
      const parentDir = picked.path.replace(/[\\/][^\\/]+$/, '');
      if (parentDir && parentDir !== picked.path) {
        void onUpdateSettings({ lastCtfDir: parentDir });
      }
      const p = await inspectFile(picked.path);
      if (parentDir && parentDir !== picked.path) {
        void scanArchives(parentDir, Boolean(p));
      }
    }
  };

  const handleStart = async (overridePath?: string) => {
    const targetPath = overridePath ?? selectedPath;
    if (!targetPath) {
      setView('new');
      setWizardStep(1);
      setInspectError(t(lang, 'noFilesFound'));
      return;
    }
    if (!overridePath && isTauriRuntime() && !profile) {
      setWizardStep(1);
      setInspectError(inspectError || t(lang, 'noFilesFound'));
      return;
    }
    setStarting(true);
    try {
      const effectiveStartDate = overridePath
        ? (appSettings.lastStartDate || startDate)
        : startDate;
      await onStartSimulation({
        path: targetPath,
        startDate: effectiveStartDate,
        timeframe,
        warmupDays,
        tzMode,
        customTzOffsetMinutes: customOffset,
        sessionName: sessionName.trim() || undefined,
        createNewSession: true,
      });
    } finally {
      setStarting(false);
    }
  };

  const handleSwitchSave = async (name: string) => {
    try {
      await ipc.workspaceSwitchSave(name);
      onEnterFocusBar();
    } catch {
      onOpenStudio('session');
    }
  };

  const activeCount = plugins.filter((p) => p.enabled).length;
  const hasSession = Boolean(snapshot.symbol);
  const mt5Connected = bridgeStatus.status === 'Connected';
  const canRepeat = Boolean(appSettings.lastCtfPath);
  const selectedEntry = archives.find((a) => a.path === selectedPath) ?? null;

  const canAdvanceStep1 = Boolean(selectedPath && !profiling && (!isTauriRuntime() || profile));

  return (
    <div className="h-full w-full bg-[var(--cr-bg)] text-[var(--cr-ink)] flex flex-col overflow-hidden">
      {/* Simple Flat Header */}
      <header className="h-14 border-b border-[var(--cr-border)] bg-[var(--cr-surface)] px-6 flex items-center justify-between shrink-0">
        <div className="flex items-center gap-3">
          {view !== 'home' && (
            <button
              type="button"
              onClick={() => {
                setView('home');
                setWizardStep(1);
              }}
              className="h-8 px-2.5 rounded-lg border border-[var(--cr-border)] hover:bg-[var(--cr-surface-subtle)] text-xs inline-flex items-center gap-1 cursor-pointer"
            >
              <ArrowLeft size={13} className={dir === 'rtl' ? 'rotate-180' : ''} />
              <span>{t(lang, 'back')}</span>
            </button>
          )}
          <span className="text-[17px] font-bold tracking-tight text-[var(--cr-ink)] whitespace-nowrap">
            {t(lang, 'appName')}
          </span>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => onOpenStudio('session')}
            className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg text-xs text-[var(--cr-muted)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)] cursor-pointer transition-colors"
            title={mt5Connected ? t(lang, 'mt5Connected') : t(lang, 'mt5WaitingHint')}
          >
            <span
              className={`w-2 h-2 rounded-full ${
                mt5Connected ? 'bg-[var(--cr-tp)]' : 'bg-[var(--cr-be)]'
              }`}
            />
            <span>{mt5Connected ? t(lang, 'mt5Connected') : t(lang, 'mt5Waiting')}</span>
          </button>

          {/* Dynamic Language Switcher (built-in EN/FA + plugin language packs) */}
          <select
            aria-label={t(lang, 'language')}
            value={lang}
            onChange={(e) => void onUpdateSettings({ language: e.target.value })}
            className="h-7 px-2 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] bg-[var(--cr-surface)] text-[11px] font-semibold text-[var(--cr-ink)] cursor-pointer"
            title="Switch Language / تغییر زبان"
          >
            {availableLangs.map((opt) => (
              <option key={opt.code} value={opt.code}>
                {opt.nativeName}
              </option>
            ))}
          </select>

          {hasSession && (
            <button
              type="button"
              onClick={onEnterFocusBar}
              className="h-8 px-3 rounded-lg bg-[var(--cr-primary)] hover:bg-[var(--cr-primary-hover)] text-[var(--cr-primary-ink)] text-xs font-medium inline-flex items-center gap-1.5 cursor-pointer"
            >
              <PanelTop size={13} />
              <span>{t(lang, 'focusBarBtn')}</span>
            </button>
          )}
        </div>
      </header>

      {/* Main Content */}
      <main className="flex-1 min-h-0 overflow-y-auto px-6 py-8 flex items-start justify-center">
        {view === 'home' && (
          <div className="w-full max-w-xl my-auto flex flex-col gap-4">
            {!mt5Connected && (
              <div className="px-4 py-3 rounded-xl border border-[var(--cr-border)] bg-[var(--cr-be-bg)] text-xs text-[var(--cr-be)] flex items-center gap-2.5">
                <TriangleAlert size={15} className="shrink-0" />
                <span>{t(lang, 'mt5WaitingHint')}</span>
              </div>
            )}

            <button
              type="button"
              onClick={() => {
                setView('new');
                setWizardStep(1);
              }}
              className="w-full p-5 rounded-xl border border-[var(--cr-border)] hover:border-[var(--cr-ink)] bg-[var(--cr-surface)] text-start flex items-center justify-between gap-4 cursor-pointer transition-colors"
            >
              <div className="flex items-center gap-4 min-w-0">
                <span className="w-11 h-11 rounded-xl bg-[var(--cr-primary)] text-[var(--cr-primary-ink)] inline-flex items-center justify-center shrink-0">
                  <Play size={18} />
                </span>
                <div className="min-w-0">
                  <div className="text-base font-semibold text-[var(--cr-ink)]">
                    {t(lang, 'startNewSession')}
                  </div>
                  <div className="text-xs text-[var(--cr-muted)] mt-0.5">
                    {t(lang, 'startNewSessionDesc')}
                  </div>
                </div>
              </div>
              <ArrowRight size={18} className={`text-[var(--cr-muted)] shrink-0 ${dir === 'rtl' ? 'rotate-180' : ''}`} />
            </button>

            <button
              type="button"
              onClick={() => setView('load')}
              className="w-full p-5 rounded-xl border border-[var(--cr-border)] hover:border-[var(--cr-ink)] bg-[var(--cr-surface)] text-start flex items-center justify-between gap-4 cursor-pointer transition-colors"
            >
              <div className="flex items-center gap-4 min-w-0">
                <span className="w-11 h-11 rounded-xl bg-[var(--cr-surface-subtle)] text-[var(--cr-ink)] inline-flex items-center justify-center shrink-0">
                  <History size={18} />
                </span>
                <div className="min-w-0">
                  <div className="text-base font-semibold text-[var(--cr-ink)]">
                    {t(lang, 'loadPrevSession')}
                  </div>
                  <div className="text-xs text-[var(--cr-muted)] mt-0.5">
                    {t(lang, 'loadPrevSessionDesc')}
                  </div>
                </div>
              </div>
              <ArrowRight size={18} className={`text-[var(--cr-muted)] shrink-0 ${dir === 'rtl' ? 'rotate-180' : ''}`} />
            </button>

            <button
              type="button"
              onClick={() => onOpenStudio('session')}
              className="w-full p-5 rounded-xl border border-[var(--cr-border)] hover:border-[var(--cr-ink)] bg-[var(--cr-surface)] text-start flex items-center justify-between gap-4 cursor-pointer transition-colors"
            >
              <div className="flex items-center gap-4 min-w-0">
                <span className="w-11 h-11 rounded-xl bg-[var(--cr-surface-subtle)] text-[var(--cr-ink)] inline-flex items-center justify-center shrink-0">
                  <SlidersHorizontal size={18} />
                </span>
                <div className="min-w-0">
                  <div className="text-base font-semibold text-[var(--cr-ink)]">
                    {t(lang, 'settings')}
                  </div>
                  <div className="text-xs text-[var(--cr-muted)] mt-0.5">
                    {t(lang, 'settingsDesc')}
                  </div>
                </div>
              </div>
              <span className="text-[11px] font-mono text-[var(--cr-muted)] shrink-0">
                {activeCount} {t(lang, 'pluginsActive')}
              </span>
            </button>

            {canRepeat && (
              <div className="pt-1 flex items-center justify-between text-xs text-[var(--cr-muted)] px-1">
                <button
                  type="button"
                  disabled={starting}
                  onClick={() => void handleStart(appSettings.lastCtfPath ?? undefined)}
                  className="inline-flex items-center gap-1.5 text-[var(--cr-ink)] hover:underline cursor-pointer disabled:opacity-50"
                >
                  <RotateCcw size={13} />
                  <span>{t(lang, 'repeatLastSetup')}</span>
                </button>
                <span className="font-mono text-[11px] truncate max-w-[260px]" dir="ltr">
                  {appSettings.lastTimeframe} · {appSettings.tzMode}
                </span>
              </div>
            )}
          </div>
        )}

        {view === 'new' && (
          <div className="w-full max-w-2xl rounded-2xl border border-[var(--cr-border)] bg-[var(--cr-surface)] p-6 space-y-5">
            {/* Stepper Header */}
                <div className="flex items-center gap-2 text-xs">
              {([1, 2, 3] as const).map((step) => {
                const reachable = step === 1 || canAdvanceStep1;
                return (
                  <button
                    key={step}
                    type="button"
                    disabled={!reachable}
                    onClick={() => step <= wizardStep && reachable && setWizardStep(step)}
                    className={`flex-1 py-2 px-2 rounded-lg text-center font-medium transition-colors disabled:opacity-45 disabled:cursor-not-allowed ${
                      wizardStep === step
                        ? 'bg-[var(--cr-primary)] text-[var(--cr-primary-ink)]'
                        : step < wizardStep
                          ? 'bg-[var(--cr-surface-subtle)] text-[var(--cr-ink)] cursor-pointer'
                          : 'bg-[var(--cr-surface-inset)] text-[var(--cr-subtle-ink)]'
                    }`}
                  >
                    {step === 1
                      ? t(lang, 'step1Title')
                      : step === 2
                        ? t(lang, 'step2Title')
                        : t(lang, 'step3Title')}
                  </button>
                );
              })}
            </div>

            {wizardStep === 1 && (
              <div className="space-y-4">
                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    onClick={() => void handleBrowseFile()}
                    className="h-9 px-3.5 rounded-lg bg-[var(--cr-primary)] text-[var(--cr-primary-ink)] text-xs font-medium inline-flex items-center gap-1.5 cursor-pointer"
                  >
                    <FolderOpen size={14} />
                    <span>{t(lang, 'browseFile')}</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleBrowseFolder()}
                    className="h-9 px-3.5 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] text-xs font-medium inline-flex items-center gap-1.5 cursor-pointer"
                  >
                    <FolderOpen size={14} />
                    <span>{t(lang, 'browseFolder')}</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => void scanArchives()}
                    className="h-9 px-3 rounded-lg border border-[var(--cr-border)] text-xs inline-flex items-center gap-1.5 cursor-pointer"
                  >
                    <RefreshCw size={13} className={scanning ? 'animate-spin' : ''} />
                    <span>{t(lang, 'rescan')}</span>
                  </button>
                  <a
                    href="https://t.me/Soft4fxData"
                    target="_blank"
                    rel="noreferrer"
                    title={t(lang, 'downloadDataCtfHint')}
                    className="h-9 px-3 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] text-xs font-medium text-[var(--cr-ink)] inline-flex items-center gap-1.5 ms-auto"
                  >
                    <ExternalLink size={13} />
                    <span>{t(lang, 'downloadDataCtf')}</span>
                  </a>
                </div>

                {archives.length === 0 ? (
                  <div className="text-xs text-[var(--cr-muted)] p-4 rounded-xl bg-[var(--cr-surface-inset)] border border-[var(--cr-border-soft)] space-y-2">
                    <p>{t(lang, 'noFilesFound')}</p>
                    <a
                      href="https://t.me/Soft4fxData"
                      target="_blank"
                      rel="noreferrer"
                      className="inline-flex items-center gap-1.5 text-[var(--cr-ink)] font-medium underline"
                    >
                      <ExternalLink size={12} />
                      <span>{t(lang, 'downloadDataCtfHint')}</span>
                    </a>
                  </div>
                ) : (
                  <div className="max-h-56 overflow-y-auto border border-[var(--cr-border)] rounded-xl divide-y divide-[var(--cr-border-soft)]">
                    {archives.map((item) => {
                      const active = item.path === selectedPath;
                      return (
                        <button
                          key={item.path}
                          type="button"
                          onClick={() => handleSelectArchive(item.path)}
                          className={`w-full px-4 py-2.5 flex items-center justify-between text-start text-xs cursor-pointer transition-colors ${
                            active
                              ? 'bg-[var(--cr-surface-subtle)] font-semibold text-[var(--cr-ink)]'
                              : 'hover:bg-[var(--cr-surface-inset)] text-[var(--cr-ink-secondary)]'
                          }`}
                        >
                          <div className="min-w-0">
                            <span className="font-mono text-[var(--cr-ink)]" dir="ltr">{item.symbol}</span>
                            <span className="ms-2 text-[11px] text-[var(--cr-muted)]" dir="ltr">
                              {item.startDate} → {item.endDate}
                            </span>
                          </div>
                          <span className="font-mono text-[11px] text-[var(--cr-muted)] shrink-0" dir="ltr">
                            {item.sizeMb.toFixed(1)} MB
                          </span>
                        </button>
                      );
                    })}
                  </div>
                )}

                {/* MT5 Simulator-style Live Green File Preview + Telegram Auto-Detection */}
                {(profiling || profile) && (
                  <div className="p-4 rounded-xl border border-[var(--cr-border)] bg-[var(--cr-surface-inset)] space-y-2 text-xs">
                    {profiling ? (
                      <div className="text-[var(--cr-muted)]">{t(lang, 'checkingFile')}</div>
                    ) : profile && (
                      <>
                        <div className="flex flex-wrap items-center justify-between gap-2">
                          <span className="font-semibold text-[var(--cr-tp)] inline-flex items-center gap-1.5">
                            <CheckCircle2 size={14} />
                            <span>
                              {t(lang, 'availableData')}:{' '}
                              <span className="font-mono" dir="ltr">
                                {profile.firstDateIso} → {profile.lastDateIso}
                              </span>{' '}
                              ({profile.activeDays} {t(lang, 'activeDays')})
                            </span>
                          </span>
                          <span className="px-2 py-0.5 rounded bg-[var(--cr-surface)] border border-[var(--cr-border)] font-mono text-[11px]" dir="ltr">
                            {t(lang, 'digitsLabel')}: {profile.digits} (e.g. {profile.examplePrice}) · {t(lang, 'pointLabel')}: {profile.pointSize}
                          </span>
                        </div>
                        <div className="text-[11px] text-[var(--cr-ink-secondary)]">
                          {profile.clockGuess === 'utc'
                            ? t(lang, 'clockUtc')
                            : profile.clockGuess === 'possible_broker_shifted'
                              ? t(lang, 'clockShifted')
                              : t(lang, 'clockUnknown')}
                        </div>
                        {profile.warning && (
                          <div className="p-2 rounded-lg bg-[var(--cr-be-bg)] text-[var(--cr-be)] text-[11px] flex items-start gap-2">
                            <TriangleAlert size={13} className="mt-0.5 shrink-0" />
                            <span>{profile.is24_7 ? t(lang, 'cryptoWarning') : profile.warning}</span>
                          </div>
                        )}
                      </>
                    )}
                  </div>
                )}

                {inspectError && (
                  <div
                    role="alert"
                    className="p-3 rounded-xl border border-[var(--cr-sl)] bg-[var(--cr-sl-bg)] text-[var(--cr-sl)] text-xs flex items-start gap-2"
                  >
                    <TriangleAlert size={14} className="mt-0.5 shrink-0" />
                    <div className="min-w-0 break-words">
                      <div className="font-semibold">
                        {t(lang, 'invalidCtfFile')}
                      </div>
                      <div className="font-mono text-[11px] opacity-90 mt-0.5" dir="ltr">
                        {inspectError}
                      </div>
                    </div>
                  </div>
                )}

                <div className="flex justify-end">
                  <button
                    type="button"
                    disabled={!canAdvanceStep1}
                    onClick={() => {
                      if (!canAdvanceStep1) return;
                      setWizardStep(2);
                    }}
                    className="h-9 px-5 rounded-lg bg-[var(--cr-primary)] text-[var(--cr-primary-ink)] text-xs font-semibold cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
                  >
                    {t(lang, 'next')}
                  </button>
                </div>
              </div>
            )}

            {wizardStep === 2 && (
              <div className="space-y-4 text-xs">
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
                  <label className="space-y-1.5">
                    <span className="font-medium text-[var(--cr-ink)]">{t(lang, 'startDate')}</span>
                    <input
                      type="date"
                      value={startDate}
                      min={profile?.firstDateIso || selectedEntry?.startDate || undefined}
                      max={profile?.lastDateIso || selectedEntry?.endDate || undefined}
                      onChange={(e) => setStartDate(e.target.value)}
                      dir="ltr"
                      className="w-full h-9 px-3 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] font-mono"
                    />
                  </label>

                  <label className="space-y-1.5">
                    <span className="font-medium text-[var(--cr-ink)] inline-flex items-center gap-1.5">
                      <span>{t(lang, 'timezone')}</span>
                      <InfoTip text={t(lang, 'timezoneTip')} />
                    </span>
                    <select
                      value={tzMode}
                      onChange={(e) => setTzMode(e.target.value)}
                      dir="ltr"
                      className="w-full h-9 px-3 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)]"
                    >
                      {TZ_PRESETS.map((z) => (
                        <option key={z.value} value={z.value}>{z.label}</option>
                      ))}
                    </select>
                  </label>

                  <label className="space-y-1.5">
                    <span className="font-medium text-[var(--cr-ink)] inline-flex items-center gap-1.5">
                      <span>{t(lang, 'timeframe')}</span>
                      <InfoTip text={t(lang, 'timeframeTip')} />
                    </span>
                    <select
                      value={timeframe}
                      onChange={(e) => setTimeframe(e.target.value)}
                      dir="ltr"
                      className="w-full h-9 px-3 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] font-mono"
                    >
                      {TIMEFRAMES.map((tf) => (
                        <option key={tf} value={tf}>{tf}</option>
                      ))}
                    </select>
                  </label>

                  <label className="space-y-1.5">
                    <span className="font-medium text-[var(--cr-ink)] inline-flex items-center gap-1.5">
                      <span>{t(lang, 'warmupDays')}</span>
                      <InfoTip text={t(lang, 'warmupTip')} />
                    </span>
                    <input
                      type="number"
                      min={0}
                      max={60}
                      value={warmupDays}
                      onChange={(e) => setWarmupDays(Math.max(0, Math.min(60, Number(e.target.value) || 0)))}
                      dir="ltr"
                      className="w-full h-9 px-3 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] font-mono"
                    />
                  </label>
                </div>

                {tzMode === 'CUSTOM_OFFSET' && (
                  <label className="block space-y-1.5 max-w-xs">
                    <span className="font-medium text-[var(--cr-ink)]">Custom UTC Offset (minutes)</span>
                    <input
                      type="number"
                      min={-720}
                      max={840}
                      step={15}
                      value={customOffset}
                      onChange={(e) => setCustomOffset(Number(e.target.value) || 0)}
                      dir="ltr"
                      className="w-full h-9 px-3 rounded-lg border border-[var(--cr-border)] font-mono"
                    />
                  </label>
                )}

                <div className="flex justify-between pt-2">
                  <button
                    type="button"
                    onClick={() => setWizardStep(1)}
                    className="h-9 px-4 rounded-lg border border-[var(--cr-border)] font-medium cursor-pointer"
                  >
                    {t(lang, 'back')}
                  </button>
                  <button
                    type="button"
                    onClick={() => setWizardStep(3)}
                    className="h-9 px-5 rounded-lg bg-[var(--cr-primary)] text-[var(--cr-primary-ink)] font-semibold cursor-pointer"
                  >
                    {t(lang, 'next')}
                  </button>
                </div>
              </div>
            )}

            {wizardStep === 3 && (
              <div className="space-y-4 text-xs">
                <label className="block space-y-1.5">
                  <span className="font-medium text-[var(--cr-ink)]">
                    {t(lang, 'newSessionFolderName')}
                  </span>
                  <input
                    type="text"
                    value={sessionName}
                    onChange={(e) => setSessionName(e.target.value)}
                    placeholder={`${profile?.symbol || 'SYMBOL'}_${startDate || 'session'}`}
                    dir="ltr"
                    className="w-full h-9 px-3 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] font-mono"
                  />
                  <span className="block text-[11px] text-[var(--cr-muted)]">
                    {t(lang, 'newSessionFolderHint')}
                  </span>
                </label>

                <div className="p-4 rounded-xl bg-[var(--cr-surface-inset)] border border-[var(--cr-border)] space-y-2">
                  <div className="flex justify-between gap-2">
                    <span className="text-[var(--cr-muted)]">File</span>
                    <span className="font-mono font-medium truncate max-w-[380px]" dir="ltr">{selectedPath}</span>
                  </div>
                  <div className="flex justify-between gap-2">
                    <span className="text-[var(--cr-muted)]">{t(lang, 'startDate')}</span>
                    <span className="font-mono font-semibold" dir="ltr">{startDate || '(first available)'}</span>
                  </div>
                  <div className="flex justify-between gap-2">
                    <span className="text-[var(--cr-muted)]">{t(lang, 'timezone')}</span>
                    <span className="font-mono font-semibold" dir="ltr">{tzMode}</span>
                  </div>
                  <div className="flex justify-between gap-2">
                    <span className="text-[var(--cr-muted)]">{t(lang, 'timeframe')}</span>
                    <span className="font-mono font-semibold" dir="ltr">{timeframe} ({warmupDays}d)</span>
                  </div>
                </div>

                {hasSession && (
                  <div className="text-[11px] text-[var(--cr-muted)] font-mono" dir="ltr">
                    Current: {snapshot.symbol} · {formatIsoDateTime(snapshot.chart_ms, snapshot.utc_sec)}
                  </div>
                )}

                <div className="flex justify-between pt-2">
                  <button
                    type="button"
                    onClick={() => setWizardStep(2)}
                    className="h-9 px-4 rounded-lg border border-[var(--cr-border)] font-medium cursor-pointer"
                  >
                    {t(lang, 'back')}
                  </button>
                  <button
                    type="button"
                    disabled={starting}
                    onClick={() => void handleStart()}
                    className="h-10 px-6 rounded-lg bg-[var(--cr-primary)] hover:bg-[var(--cr-primary-hover)] text-[var(--cr-primary-ink)] font-semibold inline-flex items-center gap-2 cursor-pointer disabled:opacity-50"
                  >
                    <Play size={14} />
                    <span>{starting ? t(lang, 'starting') : t(lang, 'startBacktest')}</span>
                  </button>
                </div>
              </div>
            )}
          </div>
        )}

        {view === 'load' && (
          <div className="w-full max-w-2xl rounded-2xl border border-[var(--cr-border)] bg-[var(--cr-surface)] p-6 space-y-4">
            <div className="flex items-center justify-between">
              <h2 className="text-sm font-semibold text-[var(--cr-ink)]">{t(lang, 'savedSessions')}</h2>
              <button
                type="button"
                onClick={() => void loadSaves()}
                className="h-8 px-3 rounded-lg border border-[var(--cr-border)] text-xs inline-flex items-center gap-1 cursor-pointer"
              >
                <RefreshCw size={12} className={loadingSaves ? 'animate-spin' : ''} />
                <span>{t(lang, 'rescan')}</span>
              </button>
            </div>
            {deleteMsg && (
              <div className="text-[11px] px-3 py-2 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface-inset)] text-[var(--cr-ink)]">
                {deleteMsg}
              </div>
            )}
            {pendingDelete && (
              <div className="p-4 rounded-xl border border-[var(--cr-sl)] bg-[var(--cr-sl-bg)] space-y-3 text-xs">
                <div className="font-semibold text-[var(--cr-sl)]">
                  {t(lang, 'deleteSessionTitle', { name: pendingDelete.name, count: pendingDelete.snapshotCount })}
                </div>
                <p className="text-[11px] text-[var(--cr-ink)]">
                  {t(lang, 'deleteSessionBody')}
                </p>
                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    onClick={() => {
                      const target = pendingDelete;
                      setPendingDelete(null);
                      void ipc
                        .workspaceDeleteSave(target.name, true)
                        .then(() => {
                          setDeleteMsg(t(lang, 'deletedSessionAndSnaps', { name: target.name }));
                          return loadSaves();
                        })
                        .catch((err) => {
                          setDeleteMsg(err instanceof Error ? err.message : String(err));
                        });
                    }}
                    className="h-8 px-3 rounded-lg bg-[var(--cr-sl)] text-white font-medium cursor-pointer"
                  >
                    {t(lang, 'deleteSessionAndSnaps')}
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      const target = pendingDelete;
                      setPendingDelete(null);
                      void ipc
                        .workspaceDeleteSave(target.name, false)
                        .then((archived) => {
                          setDeleteMsg(
                            archived
                              ? t(lang, 'deletedSessionKeptSnaps', { path: archived })
                              : t(lang, 'deletedSessionOnly', { name: target.name })
                          );
                          return loadSaves();
                        })
                        .catch((err) => {
                          setDeleteMsg(err instanceof Error ? err.message : String(err));
                        });
                    }}
                    className="h-8 px-3 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-[var(--cr-ink)] font-medium cursor-pointer"
                  >
                    {t(lang, 'deleteSessionKeepSnaps')}
                  </button>
                  <button
                    type="button"
                    onClick={() => setPendingDelete(null)}
                    className="h-8 px-3 rounded-lg border border-[var(--cr-border)] text-[var(--cr-muted)] font-medium cursor-pointer"
                  >
                    {t(lang, 'cancel')}
                  </button>
                </div>
              </div>
            )}
            {saves.length === 0 ? (
              <p className="text-xs text-[var(--cr-muted)] p-4 rounded-xl bg-[var(--cr-surface-inset)]">
                {t(lang, 'noSavedSessions')}
              </p>
            ) : (
              <div className="border border-[var(--cr-border)] rounded-xl divide-y divide-[var(--cr-border-soft)]">
                {saves.map((sv) => (
                  <div key={sv.name} className="px-4 py-3 flex items-center justify-between gap-3 text-xs">
                    <div className="min-w-0">
                      <div className="font-semibold text-[var(--cr-ink)] truncate">{sv.name}</div>
                      <div className="text-[11px] font-mono text-[var(--cr-muted)]" dir="ltr">
                        {sv.updatedUtc || '—'} · {sv.backupCount} backups · {sv.snapshotCount} snaps
                      </div>
                    </div>
                    <div className="flex items-center gap-1.5 shrink-0">
                      <button
                        type="button"
                        onClick={() => void handleSwitchSave(sv.name)}
                        className="h-8 px-3.5 rounded-lg bg-[var(--cr-primary)] text-[var(--cr-primary-ink)] font-medium cursor-pointer"
                      >
                        {t(lang, 'openSession')}
                      </button>
                      <button
                        type="button"
                        title={t(lang, 'deleteSessionBtn')}
                        onClick={() => setPendingDelete(sv)}
                        className="h-8 w-8 rounded-lg border border-[var(--cr-border)] text-[var(--cr-sl)] inline-flex items-center justify-center cursor-pointer hover:bg-[var(--cr-sl-bg)]"
                      >
                        <Trash2 size={13} />
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}
      </main>
    </div>
  );
};

function defaultMidDate(startIso: string, endIso: string): string {
  const s = Date.parse(startIso);
  const e = Date.parse(endIso);
  if (!Number.isFinite(s) || !Number.isFinite(e) || e <= s) return startIso || '';
  const mid = new Date(s + Math.floor((e - s) * 0.65));
  return mid.toISOString().slice(0, 10);
}
