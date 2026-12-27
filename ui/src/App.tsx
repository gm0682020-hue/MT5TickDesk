import React, { useCallback, useEffect, useRef, useState } from 'react';
import { DrawerPanel } from './components/DrawerPanel';
import { FocusBar } from './components/FocusBar';
import { StudioModal } from './components/StudioModal';
import { WorkspaceHome } from './components/WorkspaceHome';
import { ipc, isTauriRuntime } from './ipc';
import { applyDocumentLanguage, registerPluginLocales, resolveLocaleDir, t } from './i18n';
import { applySanitizedThemes } from './theme';
import type {
  AppSettings,
  BridgeStatusDto,
  DrawerLayout,
  JournalRailFlash,
  JournalRailState,
  NewsEdgeStripeItem,
  OutboxFailureInfo,
  PluginSummaryDto,
  ReplaySnapshot,
  SavePluginsConfig,
  StudioTabId,
  WindowMode,
} from './types';

const INITIAL_SETTINGS: AppSettings = {
  tzMode: 'NY_CLOSE_EET',
  customTzOffsetMinutes: 0,
  lastCtfPath: null,
  lastTimeframe: 'M5',
  lastWarmupDays: 7,
  journalX: null,
  journalY: null,
  journalTopmost: true,
};

const INITIAL_SNAPSHOT: ReplaySnapshot = {
  state: 'Idle',
  symbol: null,
  digits: 5,
  speed: 5,
  speed_mode: 'time',
  speed_value: 5,
  utc_sec: 0,
  chart_ms: 0,
  seq_in_sec: 0,
  bid: null,
  ask: null,
  total_ticks_emitted: 0,
  clamped_5310_count: 0,
  day: 0,
  start_day: 0,
  end_day: 0,
  in_flight_batches: 0,
};

const INITIAL_BRIDGE: BridgeStatusDto = {
  status: 'Disconnected',
  commonPath: null,
  symbol: null,
  chartIds: [],
  m1Bars: null,
  activeTimerMs: null,
  lastHeartbeatMs: null,
};

export const App: React.FC = () => {
  const [mode, setMode] = useState<WindowMode>('WorkspaceHome');
  const [collapsed, setCollapsed] = useState(false);
  const [drawerLayout, setDrawerLayout] = useState<DrawerLayout>('stacked');
  const [anchored, setAnchored] = useState(false);
  const [topmost, setTopmost] = useState(false);
  const [speedMenuOpen, setSpeedMenuOpen] = useState(false);
  const [helpMenuOpen, setHelpMenuOpen] = useState(false);
  const [tooltipMenuOpen, setTooltipMenuOpen] = useState(false);
  const [appSettings, setAppSettings] = useState<AppSettings>(INITIAL_SETTINGS);
  const [forcedDrawerTab, setForcedDrawerTab] = useState<string | null>(null);
  const [studioTab, setStudioTab] = useState<StudioTabId>('plugins');
  const hasBarPluginsRef = useRef(false);

  const [snapshot, setSnapshot] = useState<ReplaySnapshot>(INITIAL_SNAPSHOT);
  const [bridgeStatus, setBridgeStatus] = useState<BridgeStatusDto>(INITIAL_BRIDGE);
  const [plugins, setPlugins] = useState<PluginSummaryDto[]>([]);
  const [savePluginsCfg, setSavePluginsCfg] = useState<SavePluginsConfig | null>(null);
  const [themeVersion, setThemeVersion] = useState(0);

  const [sessionSavedPulse, setSessionSavedPulse] = useState(false);
  const [toastText, setToastText] = useState<string | null>(null);
  const [outboxError, setOutboxError] = useState<OutboxFailureInfo | null>(null);

  const activeLang = appSettings.language || 'en';
  const activeDir = resolveLocaleDir(activeLang, plugins);

  useEffect(() => {
    registerPluginLocales(plugins);
    applyDocumentLanguage(activeLang, activeDir);
  }, [activeLang, activeDir, plugins]);

  const handleUpdateSettings = useCallback(
    async (patch: Partial<AppSettings>) => {
      try {
        const updated = await ipc.appSettingsUpdate(patch);
        setAppSettings(updated);
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err));
      }
    },
    []
  );

  const handleRetryOutbox = useCallback(async () => {
    try {
      await ipc.replayRetryFailedOutbox();
      setOutboxError(null);
      showToast(t(activeLang, 'retriedFailedBatch'));
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    }
  }, [activeLang]);

  // Browser-preview-only fallback dialog for opening .ctf when native dialog is absent
  const [previewCtfOpen, setPreviewCtfOpen] = useState(false);
  const [previewCtfPath, setPreviewCtfPath] = useState('EURUSD.ctf');
  const previewDialogRef = useRef<HTMLDialogElement | null>(null);

  const showToast = useCallback((text: string) => {
    setToastText(text);
  }, []);

  useEffect(() => {
    if (!toastText) return;
    const t = window.setTimeout(() => setToastText(null), 3500);
    return () => window.clearTimeout(t);
  }, [toastText]);

  useEffect(() => {
    const dlg = previewDialogRef.current;
    if (!dlg) return;
    if (previewCtfOpen && !dlg.open) dlg.showModal();
    else if (!previewCtfOpen && dlg.open) dlg.close();
  }, [previewCtfOpen]);

  const refreshAll = useCallback(async () => {
    const [snapRes, bridgeRes, pluginsRes, settingsRes, spCfgRes] = await Promise.allSettled([
      ipc.replaySnapshot(),
      ipc.bridgeStatus(),
      ipc.pluginsList(),
      ipc.appSettingsGet(),
      ipc.savePluginsConfigGet(),
    ]);
    if (snapRes.status === 'fulfilled') setSnapshot(snapRes.value);
    if (bridgeRes.status === 'fulfilled') setBridgeStatus(bridgeRes.value);
    if (settingsRes.status === 'fulfilled') setAppSettings(settingsRes.value);
    if (spCfgRes.status === 'fulfilled') setSavePluginsCfg(spCfgRes.value);
    if (pluginsRes.status === 'fulfilled') {
      const list = pluginsRes.value;
      setPlugins(list);
      const themes = list
        .filter((p) => p.enabled && p.themeCss)
        .map((p) => ({ pluginId: p.id, css: p.themeCss as string }));
      applySanitizedThemes(themes);
      setThemeVersion((v) => v + 1);
    }
  }, []);

  useEffect(() => {
    void refreshAll();

    const unlisteners: Array<() => void> = [];
    let disposed = false;

    const register = async () => {
      const fns = await Promise.all([
        ipc.listenTickSnapshot((evt) => {
          setSnapshot((prev) => ({
            ...prev,
            symbol: evt.symbol ?? prev.symbol,
            digits: evt.digits,
            utc_sec: evt.last_utc_sec,
            chart_ms: evt.last_chart_ms,
            bid: evt.last_bid,
            ask: evt.last_ask,
            state: evt.state,
            speed: evt.speed,
            speed_mode: evt.speed_mode ?? prev.speed_mode,
            speed_value: evt.speed_value ?? prev.speed_value,
            total_ticks_emitted: evt.total_ticks_emitted,
            clamped_5310_count: evt.clamped_5310_count,
          }));
        }),
        ipc.listenBridgeStatus((evt) => {
          setBridgeStatus(evt);
        }),
        ipc.listenSessionSaved((evt) => {
          if (evt.ok) {
            setSessionSavedPulse(true);
            window.setTimeout(() => setSessionSavedPulse(false), 2000);
          }
        }),
        ipc.listenPluginsChanged((evt) => {
          applySanitizedThemes(evt.themes);
          setThemeVersion((v) => v + 1);
          void ipc.pluginsList().then((list) => setPlugins(list));
        }),
        ipc.listenSlotUpdate((evt) => {
          setPlugins((prev) =>
            prev.map((p) => {
              if (p.id !== evt.pluginId) return p;
              const nextWidgets = { ...p.widgets };
              if (evt.spec === null) {
                delete nextWidgets[evt.widgetId];
              } else {
                nextWidgets[evt.widgetId] = evt.spec;
              }
              return { ...p, widgets: nextWidgets };
            })
          );
        }),
        ipc.listenToastNotice((evt) => {
          showToast(evt.text);
        }),
        ipc.listenSettingsChanged((evt) => {
          setAppSettings(evt);
        }),
        ipc.listenOutboxError((evt) => {
          setOutboxError(evt ?? null);
        }),
        ipc.listenPluginsVisibilityChanged((cfg) => {
          setSavePluginsCfg(cfg);
        }),
        ipc.listenWorkspaceChanged(() => {
          void ipc.savePluginsConfigGet().then(setSavePluginsCfg).catch(() => {});
        }),
        ipc.listenFocusWidget((evt) => {
          if (evt.slot === 'drawer.tabs' || evt.widgetId.includes('drawer')) {
            setForcedDrawerTab(`${evt.pluginId}:${evt.widgetId}`);
            setSpeedMenuOpen(false);
            setHelpMenuOpen(false);
            setMode('FocusBarWithDrawer');
            setCollapsed(false);
            void ipc.windowSetMode('FocusBarWithDrawer', {
              collapsed: false,
              hasBarPlugins: hasBarPluginsRef.current,
              speedPopoverOpen: false,
              helpPopoverOpen: false,
            });
          } else if (evt.slot === 'settings.tabs') {
            setSpeedMenuOpen(false);
            setHelpMenuOpen(false);
            setTooltipMenuOpen(false);
            setCollapsed(false);
            setStudioTab(`plugin:${evt.pluginId}:${evt.widgetId}`);
            setMode('StudioModal');
            void ipc.windowSetMode('StudioModal', {
              collapsed: false,
              speedPopoverOpen: false,
              helpPopoverOpen: false,
              tooltipPopoverOpen: false,
            });
          }
        }),
      ]);

      if (disposed) {
        fns.forEach((u) => u());
      } else {
        unlisteners.push(...fns);
      }
    };

    void register();
    return () => {
      disposed = true;
      unlisteners.forEach((u) => u());
    };
  }, [refreshAll, showToast]);

  // Global frontend error capture into rotating diagnostic logs
  useEffect(() => {
    const onErr = (ev: ErrorEvent) => {
      void ipc.logUiEvent('ERROR', ev.message || 'Unhandled window error', 'ui', {
        file: ev.filename,
        line: ev.lineno,
      });
    };
    const onRej = (ev: PromiseRejectionEvent) => {
      const msg = ev.reason instanceof Error ? ev.reason.message : String(ev.reason);
      void ipc.logUiEvent('ERROR', `Unhandled promise rejection: ${msg}`, 'ui');
    };
    window.addEventListener('error', onErr);
    window.addEventListener('unhandledrejection', onRej);
    const isTextEditable = (el: EventTarget | null) => {
      if (!(el instanceof HTMLElement)) return false;
      const tag = el.tagName.toLowerCase();
      return tag === 'input' || tag === 'textarea' || el.isContentEditable;
    };
    const onFocusIn = (ev: FocusEvent) => {
      if (isTextEditable(ev.target)) void ipc.inputFocusSet(true);
    };
    const onFocusOut = () => {
      window.setTimeout(() => {
        if (!isTextEditable(document.activeElement)) void ipc.inputFocusSet(false);
      }, 0);
    };
    const onBlur = () => {
      void ipc.inputFocusSet(false);
    };
    window.addEventListener('focusin', onFocusIn);
    window.addEventListener('focusout', onFocusOut);
    window.addEventListener('blur', onBlur);
    return () => {
      window.removeEventListener('error', onErr);
      window.removeEventListener('unhandledrejection', onRej);
      window.removeEventListener('focusin', onFocusIn);
      window.removeEventListener('focusout', onFocusOut);
      window.removeEventListener('blur', onBlur);
    };
  }, []);

  const activeDockPreset =
    savePluginsCfg?.dockPresets.find((p) => p.id === savePluginsCfg.dockStyleId) ??
    savePluginsCfg?.dockPresets[0];

  // Derive 3-segment Journal rail state & flash all 3 committed colors right in the rail on Enter!
  const lastCommitSeqRef = useRef(0);
  const initializedCommitRef = useRef(false);
  const [journalFlash, setJournalFlash] = useState<JournalRailFlash | null>(null);
  const journalPlugin = plugins.find((p) => p.id === 'quick-journal' && p.enabled);
  const rawRailText = (journalPlugin?.widgets['journal-rail'] as { text?: string } | undefined)?.text;
  let journalRail: JournalRailState = { level: 0, setupSegments: [] };
  let parsedCommit: {
    seq?: number;
    tokens?: Array<{ label: string; color: string }>;
    directionColor?: string | null;
    setupSegments?: Array<{ label: string; color: string }>;
    resultColor?: string | null;
  } | null = null;
  if (rawRailText) {
    try {
      const p = JSON.parse(rawRailText) as JournalRailState & {
        lastCommit?: {
          seq?: number;
          tokens?: Array<{ label: string; color: string }>;
          directionColor?: string | null;
          setupSegments?: Array<{ label: string; color: string }>;
          resultColor?: string | null;
        };
      };
      journalRail = p;
      parsedCommit = p.lastCommit ?? null;
    } catch {
      journalRail = { level: 0, setupSegments: [] };
    }
  }
  useEffect(() => {
    const seq = parsedCommit?.seq ?? 0;
    if (!initializedCommitRef.current) {
      initializedCommitRef.current = true;
      lastCommitSeqRef.current = seq;
      return;
    }
    const tokens = parsedCommit?.tokens ?? [];
    if (seq > lastCommitSeqRef.current && tokens.length > 0) {
      lastCommitSeqRef.current = seq;
      const dirColor =
        parsedCommit?.directionColor !== undefined
          ? parsedCommit.directionColor
          : (tokens[0]?.color ?? null);
      const resColor =
        parsedCommit?.resultColor !== undefined
          ? parsedCommit.resultColor
          : (tokens.length >= 2 ? tokens[tokens.length - 1]?.color ?? null : null);
      const setupSegs =
        Array.isArray(parsedCommit?.setupSegments)
          ? parsedCommit.setupSegments
          : tokens.length >= 3
            ? tokens.slice(1, -1)
            : [];
      setJournalFlash({
        seq,
        directionColor: dirColor,
        setupSegments: setupSegs,
        resultColor: resColor,
      });
      const timer = window.setTimeout(() => setJournalFlash(null), 950);
      return () => window.clearTimeout(timer);
    }
  }, [parsedCommit?.seq]);

  // Derive right-edge news stripe items directly from news-calendar's declarative `news-edge` widget
  const newsPlugin = plugins.find((p) => p.id === 'news-calendar' && p.enabled);
  const rawNewsEdgeText = (newsPlugin?.widgets['news-edge'] as { text?: string } | undefined)?.text;
  let newsEdgeItems: NewsEdgeStripeItem[] = [];
  if (rawNewsEdgeText) {
    try {
      const parsed = JSON.parse(rawNewsEdgeText);
      if (Array.isArray(parsed)) newsEdgeItems = parsed as NewsEdgeStripeItem[];
    } catch {
      newsEdgeItems = [];
    }
  }

  // Show `Next` on mini dock only if jump-slots is enabled AND has >=1 slot (or +1d fallback enabled)
  const jumpPlugin = plugins.find((p) => p.id === 'jump-slots' && p.enabled);
  const jumpBarSpec = jumpPlugin?.widgets['jump-bar'] as { children?: Array<{ id?: string }> } | undefined;
  const showMiniNext = Boolean(
    jumpPlugin &&
      (!jumpBarSpec?.children || jumpBarSpec.children.some((c) => c.id === 'jump-next'))
  );

  const handleMiniNext = useCallback(() => {
    void ipc.pluginRpc({ pluginId: 'jump-slots', commandId: 'jump.next' }).catch((err) => {
      showToast(err instanceof Error ? err.message : String(err));
    });
  }, [showToast]);

  const hasBarPlugins = plugins.some(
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
  hasBarPluginsRef.current = hasBarPlugins;

  const switchWindowMode = useCallback(
    async (
      nextMode: WindowMode,
      opts?: {
        collapsed?: boolean;
        drawerLayout?: DrawerLayout;
        hasBarPlugins?: boolean;
        speedPopoverOpen?: boolean;
        helpPopoverOpen?: boolean;
        tooltipPopoverOpen?: boolean;
      }
    ) => {
      const isFocusTarget = nextMode === 'FocusBar' || nextMode === 'FocusBarWithDrawer';
      const nextCollapsed = isFocusTarget ? (opts?.collapsed ?? collapsed) : false;
      const nextLayout = opts?.drawerLayout ?? drawerLayout;
      const nextBar = opts?.hasBarPlugins ?? hasBarPlugins;
      const nextSpeedOpen =
        nextMode === 'FocusBar'
          ? (opts?.speedPopoverOpen ?? speedMenuOpen)
          : false;
      const nextHelpOpen =
        nextMode === 'FocusBar' && !nextCollapsed
          ? (opts?.helpPopoverOpen ?? helpMenuOpen)
          : false;
      const nextTooltipOpen =
        nextMode === 'FocusBar'
          ? (opts?.tooltipPopoverOpen ?? tooltipMenuOpen)
          : false;
      setMode(nextMode);
      setCollapsed(nextCollapsed);
      setDrawerLayout(nextLayout);
      setSpeedMenuOpen(nextSpeedOpen);
      setHelpMenuOpen(nextHelpOpen);
      setTooltipMenuOpen(nextTooltipOpen);
      try {
        const res = await ipc.windowSetMode(nextMode, {
          collapsed: nextCollapsed,
          drawerLayout: nextLayout,
          hasBarPlugins: nextBar,
          speedPopoverOpen: nextSpeedOpen,
          helpPopoverOpen: nextHelpOpen,
          tooltipPopoverOpen: nextTooltipOpen,
        });
        setAnchored(res.anchored);
        setTopmost(res.topmost);
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        void ipc.logUiEvent('ERROR', `windowSetMode failed: ${msg}`, 'window');
        showToast(msg);
      }
    },
    [collapsed, drawerLayout, hasBarPlugins, speedMenuOpen, helpMenuOpen, tooltipMenuOpen, showToast]
  );

  // Resize FocusBar automatically when plugin bar widgets mount/unmount
  const prevBarPluginsRef = useRef(hasBarPlugins);
  useEffect(() => {
    if (prevBarPluginsRef.current !== hasBarPlugins) {
      prevBarPluginsRef.current = hasBarPlugins;
      if ((mode === 'FocusBar' || mode === 'FocusBarWithDrawer') && !collapsed) {
        void switchWindowMode(mode, { collapsed: false, hasBarPlugins });
      }
    }
  }, [hasBarPlugins, mode, collapsed, switchWindowMode]);

  const handleTimezoneChange = useCallback(
    async (nextMode: string, customOffsetMinutes: number) => {
      try {
        const updated = await ipc.replaySetTimezone(nextMode, customOffsetMinutes);
        setAppSettings(updated);
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        void ipc.logUiEvent('ERROR', `timezone change failed: ${msg}`, 'tz');
        showToast(msg);
      }
    },
    [showToast]
  );

  const handleToggleCornerJournal = useCallback(async () => {
    try {
      await ipc.journalWindowToggle();
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      void ipc.logUiEvent('ERROR', `corner journal toggle failed: ${msg}`, 'window');
      showToast(msg);
    }
  }, [showToast]);

  const handleStartSimulation = useCallback(
    async (opts: {
      path: string;
      startDate: string;
      timeframe: string;
      warmupDays: number;
      tzMode: string;
      customTzOffsetMinutes: number;
      sessionName?: string;
      createNewSession?: boolean;
    }) => {
      try {
        const next = await ipc.replayStartSimulation({ ...opts, createNewSession: opts.createNewSession ?? true });
        setSnapshot(next);
        await switchWindowMode('FocusBar', { collapsed: false });
        showToast(`${next.symbol ?? 'Chart'} opened (${opts.timeframe})`);
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        void ipc.logUiEvent('ERROR', `startSimulation failed: ${msg}`, 'replay');
        showToast(msg);
      }
    },
    [showToast, switchWindowMode]
  );

  const handleOpenCtf = useCallback(async () => {
    if (!isTauriRuntime()) {
      setPreviewCtfOpen(true);
      return;
    }
    try {
      const picked = await ipc.fsPickOpen(
        [{ name: t(activeLang, 'ctfFilesFilter'), extensions: ['ctf'] }],
        'Open .ctf Tick File'
      );
      if (!picked) return;
      const next = await ipc.replayOpenCtf(picked.path);
      setSnapshot(next);
      await switchWindowMode('FocusBar', { collapsed: false });
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    }
  }, [showToast, switchWindowMode]);

  const handlePlayPause = useCallback(async () => {
    try {
      const next = await ipc.replayPlayPause();
      setSnapshot(next);
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    }
  }, [showToast]);

  const handleStep = useCallback(
    async (opts: { ticks?: number; bars?: number; tfSeconds?: number }) => {
      try {
        const next = await ipc.replayStep(opts);
        setSnapshot(next);
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err));
      }
    },
    [showToast]
  );

  const handleSetSpeedMode = useCallback(
    async (speedMode: 'time' | 'ticks', value: number) => {
      try {
        const next = await ipc.replaySetSpeedMode(speedMode, value);
        setSnapshot(next);
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err));
      }
    },
    [showToast]
  );

  const handleToggleAnchor = useCallback(async () => {
    try {
      const res = await ipc.windowSetAnchor(!anchored);
      setAnchored(res.anchored);
      if (res.reason) showToast(res.reason);
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    }
  }, [anchored, showToast]);

  const handleToggleTopmost = useCallback(async () => {
    try {
      const res = await ipc.windowSetTopmost(!topmost);
      setTopmost(res.topmost);
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    }
  }, [topmost, showToast]);

  // Global FocusBar / mini dock keyboard shortcuts routed through the unified backend hotkey table
  useEffect(() => {
    if (mode !== 'FocusBar' && mode !== 'FocusBarWithDrawer') return;
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const tag = target?.tagName?.toLowerCase();
      if (tag === 'input' || tag === 'textarea' || tag === 'select' || target?.isContentEditable) {
        return;
      }
      if (e.repeat) return;
      if (e.code === 'Escape' && (speedMenuOpen || helpMenuOpen)) {
        setSpeedMenuOpen(false);
        setHelpMenuOpen(false);
        return;
      }
      if (e.code === 'Space' && !e.ctrlKey && !e.shiftKey && !e.altKey && !e.metaKey && snapshot.symbol) {
        e.preventDefault();
        void handlePlayPause();
        return;
      }
      if (e.code === 'Period' && !e.shiftKey && !e.ctrlKey && !e.altKey && !e.metaKey && snapshot.symbol && snapshot.state !== 'Playing') {
        e.preventDefault();
        void handleStep({ ticks: 1 });
        return;
      }
      const isModifierOnly =
        e.key === 'Shift' || e.key === 'Control' || e.key === 'Alt' || e.key === 'Meta' || e.key === 'CapsLock';
      if (isModifierOnly) return;

      // Use physical e.code so Persian/non-US layouts and Shift+key map reliably
      let normalized: string;
      if (e.code.startsWith('Key') && e.code.length === 4) {
        normalized = e.code.slice(3);
      } else if (e.code.startsWith('Digit') && e.code.length === 6) {
        normalized = e.code.slice(5);
      } else if (e.code === 'Period') {
        normalized = '.';
      } else if (e.code === 'Space') {
        normalized = 'Space';
      } else if (e.code === 'Enter' || e.code === 'NumpadEnter') {
        normalized = 'Enter';
      } else if (e.code === 'Escape') {
        normalized = 'Escape';
      } else {
        normalized = e.key.length === 1 ? e.key.toUpperCase() : e.key;
      }
      if (normalized === 'Enter' || (e.ctrlKey && normalized === 'Z')) {
        e.preventDefault();
      }
      void ipc.hotkeyDispatchLocal(normalized, e.ctrlKey, e.shiftKey, e.altKey).catch((err) => {
        void ipc.logUiEvent('WARN', `Hotkey dispatch failed (${normalized}): ${String(err)}`, 'ui');
      });
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [mode, snapshot.symbol, snapshot.state, speedMenuOpen, helpMenuOpen, handlePlayPause, handleStep]);

  const fitRafRef = useRef<number | null>(null);
  const lastFittedHeightRef = useRef<number>(0);
  const handleFocusBarHeightChange = useCallback(
    (height: number) => {
      if (mode !== 'FocusBar') return;
      const rounded = Math.ceil(height);
      if (Math.abs(rounded - lastFittedHeightRef.current) < 2) return;
      if (fitRafRef.current !== null) {
        window.cancelAnimationFrame(fitRafRef.current);
      }
      fitRafRef.current = window.requestAnimationFrame(() => {
        fitRafRef.current = null;
        lastFittedHeightRef.current = rounded;
        void ipc.windowFitFocusSize(rounded).catch(() => {});
      });
    },
    [mode]
  );

  useEffect(() => {
    lastFittedHeightRef.current = 0;
  }, [mode, collapsed]);

  useEffect(() => {
    return () => {
      if (fitRafRef.current !== null) {
        window.cancelAnimationFrame(fitRafRef.current);
      }
    };
  }, []);

  const openStudio = useCallback(
    (tab: StudioTabId = 'plugins') => {
      setStudioTab(tab);
      void switchWindowMode('StudioModal', {
        collapsed: false,
        speedPopoverOpen: false,
        helpPopoverOpen: false,
        tooltipPopoverOpen: false,
      });
    },
    [switchWindowMode]
  );

  return (
    <div className="h-full w-full relative overflow-hidden">
      {mode === 'WorkspaceHome' && (
        <WorkspaceHome
          snapshot={snapshot}
          bridgeStatus={bridgeStatus}
          plugins={plugins}
          appSettings={appSettings}
          lang={activeLang}
          dir={activeDir}
          onUpdateSettings={handleUpdateSettings}
          onTimezoneChange={handleTimezoneChange}
          onStartSimulation={handleStartSimulation}
          onOpenCtf={() => void handleOpenCtf()}
          onEnterFocusBar={() => void switchWindowMode('FocusBar', { collapsed: false })}
          onOpenStudio={openStudio}
        />
      )}

      {(mode === 'FocusBar' || mode === 'FocusBarWithDrawer') && (
        <div className="h-full w-full flex flex-col gap-1.5 bg-transparent">
          <FocusBar
            snapshot={snapshot}
            bridgeStatus={bridgeStatus}
            plugins={plugins}
            themeVersion={themeVersion}
            lang={activeLang}
            dir={activeDir}
            appSettings={appSettings}
            savePluginsCfg={savePluginsCfg}
            outboxError={outboxError}
            onRetryOutbox={() => void handleRetryOutbox()}
            onUpdateSettings={handleUpdateSettings}
            collapsed={collapsed}
            drawerOpen={mode === 'FocusBarWithDrawer'}
            isDock={mode === 'FocusBarWithDrawer' && drawerLayout === 'dock'}
            anchored={anchored}
            topmost={topmost}
            speedMenuOpen={speedMenuOpen}
            helpMenuOpen={helpMenuOpen}
            onSpeedMenuOpenChange={(open) => {
              setSpeedMenuOpen(open);
              if (open) setHelpMenuOpen(false);
              if (mode === 'FocusBar') {
                void ipc.windowSetMode('FocusBar', {
                  collapsed,
                  drawerLayout,
                  hasBarPlugins,
                  speedPopoverOpen: open,
                  helpPopoverOpen: false,
                });
              }
            }}
            onHelpMenuOpenChange={(open) => {
              setHelpMenuOpen(open);
              if (open) {
                setSpeedMenuOpen(false);
                setTooltipMenuOpen(false);
              }
              if (mode === 'FocusBar' && !collapsed) {
                void ipc.windowSetMode('FocusBar', {
                  collapsed: false,
                  drawerLayout,
                  hasBarPlugins,
                  speedPopoverOpen: false,
                  helpPopoverOpen: open,
                  tooltipPopoverOpen: false,
                });
              }
            }}
            onTooltipMenuOpenChange={(open) => {
              setTooltipMenuOpen(open);
              if (open) {
                setSpeedMenuOpen(false);
                setHelpMenuOpen(false);
              }
              if (mode === 'FocusBar') {
                void ipc.windowSetMode('FocusBar', {
                  collapsed,
                  drawerLayout,
                  hasBarPlugins,
                  speedPopoverOpen: false,
                  helpPopoverOpen: false,
                  tooltipPopoverOpen: open,
                });
              }
            }}
            sessionSavedPulse={sessionSavedPulse}
            toastText={mode === 'FocusBar' && !collapsed ? toastText : null}
            onDismissToast={() => setToastText(null)}
            dockPreset={activeDockPreset}
            journalRail={journalRail}
            journalFlash={journalFlash}
            newsEdgeItems={newsEdgeItems}
            showMiniNext={showMiniNext}
            onMiniNext={handleMiniNext}
            onOpenPluginSettings={(pid, wid) => openStudio(`plugin:${pid}:${wid}`)}
            onPlayPause={() => void handlePlayPause()}
            onStep={(opts) => void handleStep(opts)}
            onSetSpeedMode={(sm, val) => void handleSetSpeedMode(sm, val)}
            onOpenCtf={() => void handleOpenCtf()}
            onOpenHome={() => void switchWindowMode('WorkspaceHome', { collapsed: false, speedPopoverOpen: false, helpPopoverOpen: false, tooltipPopoverOpen: false })}
            onToggleCollapse={() => {
              const nextCollapsed = !collapsed;
              if (nextCollapsed) setToastText(null);
              void switchWindowMode(nextCollapsed ? 'FocusBar' : mode, {
                collapsed: nextCollapsed,
                speedPopoverOpen: false,
                helpPopoverOpen: false,
                tooltipPopoverOpen: false,
              });
            }}
            onToggleDrawer={() => {
              const nextMode: WindowMode =
                mode === 'FocusBarWithDrawer' ? 'FocusBar' : 'FocusBarWithDrawer';
              void switchWindowMode(nextMode, { collapsed: false, speedPopoverOpen: false, helpPopoverOpen: false });
            }}
            onToggleCornerJournal={() => void handleToggleCornerJournal()}
            onSwitchStacked={() =>
              void switchWindowMode('FocusBarWithDrawer', {
                collapsed: false,
                drawerLayout: 'stacked',
                speedPopoverOpen: false,
                helpPopoverOpen: false,
              })
            }
            onToggleAnchor={() => void handleToggleAnchor()}
            onToggleTopmost={() => void handleToggleTopmost()}
            onOpenStudio={openStudio}
            onContentHeightChange={handleFocusBarHeightChange}
          />

          {mode === 'FocusBarWithDrawer' && (
            <DrawerPanel
              plugins={plugins}
              themeVersion={themeVersion}
              lang={activeLang}
              dir={activeDir}
              layout={drawerLayout}
              savePluginsCfg={savePluginsCfg}
              forcedTabKey={forcedDrawerTab}
              onConsumeForcedTab={() => setForcedDrawerTab(null)}
              onToggleLayout={() => {
                const nextLayout: DrawerLayout =
                  drawerLayout === 'stacked' ? 'dock' : 'stacked';
                void switchWindowMode('FocusBarWithDrawer', {
                  collapsed: false,
                  drawerLayout: nextLayout,
                  speedPopoverOpen: false,
                  helpPopoverOpen: false,
                });
              }}
              onPopOutJournal={() => {
                void handleToggleCornerJournal();
                void switchWindowMode('FocusBar', {
                  collapsed: false,
                  speedPopoverOpen: false,
                  helpPopoverOpen: false,
                });
              }}
              onClose={() => void switchWindowMode('FocusBar', { collapsed: false, speedPopoverOpen: false, helpPopoverOpen: false })}
              onOpenPlugins={openStudio}
            />
          )}
        </div>
      )}

      {mode === 'StudioModal' && (
        <StudioModal
          activeTab={studioTab}
          onSelectTab={setStudioTab}
          snapshot={snapshot}
          bridgeStatus={bridgeStatus}
          plugins={plugins}
          appSettings={appSettings}
          savePluginsCfg={savePluginsCfg}
          onUpdateSettings={handleUpdateSettings}
          onTimezoneChange={handleTimezoneChange}
          themeVersion={themeVersion}
          lang={activeLang}
          dir={activeDir}
          anchored={anchored}
          topmost={topmost}
          drawerLayout={drawerLayout}
          onOpenCtf={() => void handleOpenCtf()}
          onOpenHome={() => void switchWindowMode('WorkspaceHome', { collapsed: false, speedPopoverOpen: false })}
          onReturnToFocusBar={() => void switchWindowMode('FocusBar', { collapsed: false, speedPopoverOpen: false })}
          onToggleAnchor={() => void handleToggleAnchor()}
          onToggleTopmost={() => void handleToggleTopmost()}
          onSetDrawerLayout={(layout) =>
            void switchWindowMode('StudioModal', { drawerLayout: layout })
          }
          onRefreshAll={refreshAll}
        />
      )}

      {/* Quiet Transient Toast (suppressed from overlapping 44px FocusBar / 220x44 collapsed strip) */}
      {toastText && mode !== 'FocusBar' && (
        <div
          role="status"
          aria-live="polite"
          className="fixed bottom-3 right-3 z-50 max-w-xs px-3 py-2 rounded-xl border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs font-medium text-[var(--cr-ink)] shadow-lg"
        >
          {toastText}
        </div>
      )}
      {toastText && mode === 'FocusBar' && collapsed && (
        <div role="status" aria-live="polite" className="sr-only">
          {toastText}
        </div>
      )}

      {/* Browser Preview .ctf Fallback Dialog */}
      <dialog
        ref={previewDialogRef}
        aria-labelledby="preview-ctf-title"
        onClose={() => setPreviewCtfOpen(false)}
        className="m-auto w-full max-w-sm rounded-2xl border border-[var(--cr-border)] p-6 shadow-lg"
      >
        <h1 id="preview-ctf-title" className="text-base font-semibold text-[var(--cr-ink)] mb-1.5">
          Open .ctf File (Preview)
        </h1>
        <p className="text-xs text-[var(--cr-muted)] mb-3">
          Enter a sample .ctf filename to preview the Focus Bar layout outside Tauri.
        </p>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            setPreviewCtfOpen(false);
            void ipc.replayOpenCtf(previewCtfPath).then((next) => {
              setSnapshot(next);
              void switchWindowMode('FocusBar', { collapsed: false });
            });
          }}
          className="space-y-4"
        >
          <input
            type="text"
            autoFocus
            value={previewCtfPath}
            onChange={(e) => setPreviewCtfPath(e.target.value)}
            aria-label="Sample .ctf filename"
            className="w-full h-8 px-3 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs font-mono text-[var(--cr-ink)]"
          />
          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={() => setPreviewCtfOpen(false)}
              className="h-8 px-3 rounded-lg border border-[var(--cr-border)] text-xs font-medium text-[var(--cr-ink)] cursor-pointer"
            >
              Cancel
            </button>
            <button
              type="submit"
              className="h-8 px-3 rounded-lg bg-[var(--cr-primary)] text-[var(--cr-primary-ink)] text-xs font-medium cursor-pointer"
            >
              Open
            </button>
          </div>
        </form>
      </dialog>
    </div>
  );
};
