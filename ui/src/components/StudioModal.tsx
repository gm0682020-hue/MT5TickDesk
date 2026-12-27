import React, { useEffect, useState } from 'react';
import { ArrowLeft, FolderOpen, PanelTop } from 'lucide-react';
import { ipc } from '../ipc';
import type {
  AppSettings,
  BridgeStatusDto,
  DrawerLayout,
  PluginSummaryDto,
  ReplaySnapshot,
  SavePluginsConfig,
  StudioTabId,
} from '../types';
import { formatIsoDateTime, TZ_PRESETS } from '../utils/time';
import { getAvailableLanguages, resolveLocaleDir, t, trPluginMeta, trWidgetTitle, type AppLang } from '../i18n';
import { InfoTip } from './InfoTip';
import { LogsPanel } from './LogsPanel';
import { PluginManager } from './PluginManager';
import { SlotHost } from './slots/SlotHost';
import { WorkspaceSavesPanel } from './WorkspaceSavesPanel';

interface StudioModalProps {
  activeTab: StudioTabId;
  onSelectTab: (tab: StudioTabId) => void;
  snapshot: ReplaySnapshot;
  bridgeStatus: BridgeStatusDto;
  plugins: PluginSummaryDto[];
  appSettings: AppSettings;
  savePluginsCfg?: SavePluginsConfig | null;
  onUpdateSettings?: (patch: Partial<AppSettings>) => Promise<void>;
  onTimezoneChange: (mode: string, customOffsetMinutes: number) => Promise<void>;
  themeVersion: number;
  lang?: string;
  dir?: 'ltr' | 'rtl';
  anchored: boolean;
  topmost: boolean;
  drawerLayout: DrawerLayout;
  onOpenCtf: () => void;
  onOpenHome: () => void;
  onReturnToFocusBar: () => void;
  onToggleAnchor: () => void;
  onToggleTopmost: () => void;
  onSetDrawerLayout: (layout: DrawerLayout) => void;
  onRefreshAll: () => Promise<void>;
}

interface TabDef {
  id: StudioTabId;
  label: string;
  pluginId?: string;
  widgetId?: string;
}

export const StudioModal: React.FC<StudioModalProps> = ({
  activeTab,
  onSelectTab,
  snapshot,
  bridgeStatus,
  plugins,
  appSettings,
  savePluginsCfg = null,
  onUpdateSettings,
  onTimezoneChange,
  themeVersion,
  lang: langProp,
  dir: dirProp,
  anchored,
  topmost,
  drawerLayout,
  onOpenCtf,
  onOpenHome,
  onReturnToFocusBar,
  onToggleAnchor,
  onToggleTopmost,
  onSetDrawerLayout,
  onRefreshAll,
}) => {
  const [commonPathDraft, setCommonPathDraft] = useState(bridgeStatus.commonPath ?? '');
  const [savingBridge, setSavingBridge] = useState(false);
  const [confirmLeaveSession, setConfirmLeaveSession] = useState(false);

  useEffect(() => {
    setCommonPathDraft(bridgeStatus.commonPath ?? '');
  }, [bridgeStatus.commonPath]);

  const isExportSettingsWidget = (
    plugin: PluginSummaryDto,
    u: PluginSummaryDto['contributes']['ui'][number]
  ) =>
    u.slot === 'settings.tabs' &&
    (plugin.id === 'export-center' ||
      u.id === 'export-panel' ||
      u.title.trim().toLowerCase() === 'export');

  const exportSettingsTabs: TabDef[] = plugins.flatMap((plugin) => {
    if (!plugin.enabled) return [];
    return plugin.contributes.ui
      .filter((u) => isExportSettingsWidget(plugin, u))
      .map((u) => ({
        id: `plugin:${plugin.id}:${u.id}` as StudioTabId,
        label: u.title,
        pluginId: plugin.id,
        widgetId: u.id,
      }));
  });

  const uiLang: AppLang = langProp || appSettings.language || 'en';
  const uiDir: 'ltr' | 'rtl' = dirProp ?? resolveLocaleDir(uiLang, plugins);
  const availableLangs = getAvailableLanguages(plugins);
  const pluginSettingsTabs: TabDef[] = plugins.flatMap((plugin) => {
    if (!plugin.enabled) return [];
    const policy = savePluginsCfg?.plugins?.[plugin.id];
    if (policy && (!policy.enabled || !policy.settings)) return [];
    return plugin.contributes.ui
      .filter((u) => u.slot === 'settings.tabs' && !isExportSettingsWidget(plugin, u))
      .map((u) => ({
        id: `plugin:${plugin.id}:${u.id}` as StudioTabId,
        label: trWidgetTitle(uiLang, plugin.id, u.id, u.title),
        pluginId: plugin.id,
        widgetId: u.id,
      }));
  });

  const coreTabs: TabDef[] = [
    { id: 'session', label: t(uiLang, 'tabSession') },
    { id: 'plugins', label: t(uiLang, 'tabPlugins') },
    { id: 'export', label: t(uiLang, 'tabExport') },
    { id: 'logs', label: t(uiLang, 'tabLogs') },
  ];
  const allTabs: TabDef[] = [...coreTabs, ...pluginSettingsTabs];
  const hasSession = Boolean(snapshot.symbol);

  const resolvedActiveTab: StudioTabId = exportSettingsTabs.some((t) => t.id === activeTab)
    ? 'export'
    : activeTab;
  const currentTab = allTabs.find((t) => t.id === resolvedActiveTab) ?? coreTabs[0];

  const handleTabKeyDown = (e: React.KeyboardEvent, idx: number) => {
    let nextIdx = idx;
    if (e.key === 'ArrowDown') nextIdx = (idx + 1) % allTabs.length;
    else if (e.key === 'ArrowUp') nextIdx = (idx - 1 + allTabs.length) % allTabs.length;
    else if (e.key === 'Home') nextIdx = 0;
    else if (e.key === 'End') nextIdx = allTabs.length - 1;
    else return;

    e.preventDefault();
    const target = allTabs[nextIdx];
    onSelectTab(target.id);
    document.getElementById(`studio-tab-${target.id}`)?.focus();
  };

  const handleSaveBridgePath = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!commonPathDraft.trim()) return;
    setSavingBridge(true);
    try {
      await ipc.bridgeSetCommonPath(commonPathDraft.trim());
      await onRefreshAll();
    } finally {
      setSavingBridge(false);
    }
  };

  const handleBrowseBridgeFolder = async () => {
    const picked = await ipc.fsPickFolder('Select MT5 Common/Files Directory');
    if (!picked) return;
    setCommonPathDraft(picked.path);
    await ipc.bridgeSetCommonPath(picked.path);
    await onRefreshAll();
  };

  const hasExportPanel = exportSettingsTabs.length > 0;
  const hasExportSections = plugins.some(
    (p) =>
      p.enabled &&
      p.contributes.ui.some(
        (u) =>
          u.slot === 'export.sections' &&
          !(hasExportPanel && p.id === 'export-center' && u.id === 'export-summary')
      )
  );

  return (
    <div className="h-full w-full bg-[var(--cr-bg)] text-[var(--cr-ink)] flex flex-col overflow-hidden">
      {/* Crisp Minimal Header with Back to Home */}
      <header className="h-12 border-b border-[var(--cr-border)] bg-[var(--cr-surface)] px-4 flex items-center justify-between gap-4 shrink-0">
        <div className="flex items-center gap-3 min-w-0">
          <button
            type="button"
            onClick={hasSession ? onReturnToFocusBar : onOpenHome}
            className="inline-flex items-center gap-1.5 h-8 px-2.5 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] bg-[var(--cr-surface)] text-xs font-medium text-[var(--cr-ink)] cursor-pointer shrink-0 transition-colors"
          >
            {hasSession ? (
              <>
                <PanelTop size={14} />
                <span>{t(uiLang, 'backToBacktest')}</span>
              </>
            ) : (
              <>
                <ArrowLeft size={14} className={uiDir === 'rtl' ? 'rotate-180' : ''} />
                <span>{t(uiLang, 'home')}</span>
              </>
            )}
          </button>
          <div className="h-4 w-px bg-[var(--cr-border)] shrink-0" aria-hidden="true" />
          <span className="text-[15px] font-bold tracking-tight text-[var(--cr-ink)] whitespace-nowrap">
            {t(uiLang, 'appName')}
          </span>
          <span className="text-xs text-[var(--cr-muted)] truncate">/ {currentTab.label}</span>
        </div>

        <div className="flex items-center gap-2 shrink-0">
          {plugins.some((p) => p.id === 'theme-calm-dark') && (() => {
            const darkPlugin = plugins.find((p) => p.id === 'theme-calm-dark')!;
            return (
              <button
                type="button"
                onClick={() => {
                  void ipc.pluginToggle(darkPlugin.id, !darkPlugin.enabled).then(onRefreshAll);
                }}
                className="h-8 px-2.5 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] bg-[var(--cr-surface)] text-xs font-medium text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] cursor-pointer transition-colors"
              >
                {darkPlugin.enabled ? t(uiLang, 'studioLight') : t(uiLang, 'studioDark')}
              </button>
            );
          })()}
        </div>
      </header>

      {/* Two-Pane TradeMetrix Layout: Vertical Left Sidebar + Main Panel */}
      <div className="flex-1 min-h-0 flex overflow-hidden">
        <nav
          role="tablist"
          aria-orientation="vertical"
          aria-label="Studio sections"
          className="w-44 md:w-52 shrink-0 border-e border-[var(--cr-border)] bg-[var(--cr-surface)] overflow-y-auto p-3 space-y-5"
        >
          <div className="space-y-0.5">
            <div className="px-2.5 pb-1 text-[10px] font-semibold uppercase tracking-wider text-[var(--cr-muted)]">
              {t(uiLang, 'studioWorkspace')}
            </div>
            {coreTabs.map((tab, idx) => {
              const selected = currentTab.id === tab.id;
              return (
                <button
                  key={tab.id}
                  id={`studio-tab-${tab.id}`}
                  type="button"
                  role="tab"
                  aria-selected={selected}
                  aria-controls={`studio-panel-${tab.id}`}
                  tabIndex={selected ? 0 : -1}
                  onClick={() => onSelectTab(tab.id)}
                  onKeyDown={(e) => handleTabKeyDown(e, idx)}
                  className={`w-full text-start h-8 px-2.5 rounded-lg text-xs font-medium cursor-pointer transition-colors truncate ${
                    selected
                      ? 'bg-[var(--cr-surface-subtle)] text-[var(--cr-ink)] font-semibold'
                      : 'text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-inset)]'
                  }`}
                >
                  {tab.label}
                </button>
              );
            })}
          </div>

          <div className="space-y-0.5">
            <div className="px-2.5 pb-1 text-[10px] font-semibold uppercase tracking-wider text-[var(--cr-muted)]">
              {t(uiLang, 'studioPluginSettings')}
            </div>
            {pluginSettingsTabs.length === 0 ? (
              <div className="px-2.5 py-1 text-[11px] text-[var(--cr-muted)]">
                {t(uiLang, 'studioNoPluginSettings')}
              </div>
            ) : (
              pluginSettingsTabs.map((tab, offset) => {
                const idx = coreTabs.length + offset;
                const selected = currentTab.id === tab.id;
                return (
                  <button
                    key={tab.id}
                    id={`studio-tab-${tab.id}`}
                    type="button"
                    role="tab"
                    aria-selected={selected}
                    aria-controls={`studio-panel-${tab.id}`}
                    tabIndex={selected ? 0 : -1}
                    onClick={() => onSelectTab(tab.id)}
                    onKeyDown={(e) => handleTabKeyDown(e, idx)}
                    className={`w-full text-start h-8 px-2.5 rounded-lg text-xs font-medium cursor-pointer transition-colors truncate ${
                      selected
                        ? 'bg-[var(--cr-surface-subtle)] text-[var(--cr-ink)] font-semibold'
                        : 'text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-inset)]'
                    }`}
                  >
                    {tab.label}
                  </button>
                );
              })
            )}
          </div>
        </nav>

        {/* Main Content */}
        <main className="flex-1 min-h-0 overflow-y-auto p-6">
        {currentTab.id === 'session' && (
          <div
            id="studio-panel-session"
            role="tabpanel"
            aria-labelledby="studio-tab-session"
            className="max-w-3xl space-y-5"
          >
            {/* Replay Source */}
            <section className="rounded-xl border border-[var(--cr-border)] bg-[var(--cr-surface)] p-5">
              <div className="flex items-center justify-between mb-4">
                <h1 className="text-sm font-semibold text-[var(--cr-ink)]">
                  {t(uiLang, 'studioCoreEngine')}
                </h1>
                <button
                  type="button"
                  onClick={onOpenCtf}
                  className="inline-flex items-center gap-1.5 h-8 px-3 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] bg-[var(--cr-surface)] text-xs font-medium text-[var(--cr-ink)] cursor-pointer transition-colors"
                >
                  <FolderOpen size={14} />
                  <span>{t(uiLang, 'studioOpenCtf')}</span>
                </button>
              </div>

              <div className="grid grid-cols-2 sm:grid-cols-4 gap-3 text-xs">
                <div className="p-3 rounded-lg bg-[var(--cr-surface-inset)] border border-[var(--cr-border-soft)]">
                  <div className="text-[11px] text-[var(--cr-muted)]">{t(uiLang, 'studioSymbol')}</div>
                  <div className="font-mono font-semibold text-[var(--cr-ink)] mt-0.5" dir="ltr">
                    {snapshot.symbol ?? t(uiLang, 'studioNone')}
                  </div>
                </div>
                <div className="p-3 rounded-lg bg-[var(--cr-surface-inset)] border border-[var(--cr-border-soft)]">
                  <div className="text-[11px] text-[var(--cr-muted)]">{t(uiLang, 'studioChartClock')}</div>
                  <div className="font-mono text-[11px] font-semibold text-[var(--cr-ink)] tabular-nums truncate mt-0.5" dir="ltr" title={formatIsoDateTime(snapshot.chart_ms, snapshot.utc_sec)}>
                    {formatIsoDateTime(snapshot.chart_ms, snapshot.utc_sec)}
                  </div>
                </div>
                <div className="p-3 rounded-lg bg-[var(--cr-surface-inset)] border border-[var(--cr-border-soft)]">
                  <div className="text-[11px] text-[var(--cr-muted)]">{t(uiLang, 'studioTicksEmitted')}</div>
                  <div className="font-mono font-semibold text-[var(--cr-ink)] tabular-nums mt-0.5" dir="ltr">
                    {snapshot.total_ticks_emitted.toLocaleString()}
                  </div>
                </div>
                <div className="p-3 rounded-lg bg-[var(--cr-surface-inset)] border border-[var(--cr-border-soft)]">
                  <div className="text-[11px] text-[var(--cr-muted)]">{t(uiLang, 'studioClamps5310')}</div>
                  <div className="font-mono font-semibold text-[var(--cr-ink)] tabular-nums mt-0.5" dir="ltr">
                    {snapshot.clamped_5310_count}
                  </div>
                </div>
              </div>

              {snapshot.symbol && (
                <div className="mt-4 pt-3 border-t border-[var(--cr-border-soft)] flex items-center justify-between gap-2 text-xs">
                  <span className="text-[var(--cr-muted)]">{t(uiLang, 'studioOpenChartMt5')}</span>
                  <div className="flex items-center gap-1">
                    {['M1', 'M5', 'M15', 'H1', 'H4', 'D1'].map((tf) => (
                      <button
                        key={tf}
                        type="button"
                        onClick={() => void ipc.replayOpenChart(tf)}
                        className="h-7 px-2 rounded-md border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] bg-[var(--cr-surface)] font-mono text-[11px] font-medium text-[var(--cr-ink)] cursor-pointer"
                      >
                        {tf}
                      </button>
                    ))}
                  </div>
                </div>
              )}
            </section>

            {/* MT5 Bridge Mailbox */}
            <section className="rounded-xl border border-[var(--cr-border)] bg-[var(--cr-surface)] p-5">
              <div className="flex items-center justify-between mb-3">
                <h2 className="text-sm font-semibold text-[var(--cr-ink)]">
                  {t(uiLang, 'studioBridgeMailbox')}
                </h2>
                <span
                  className={`text-xs font-medium ${
                    bridgeStatus.status === 'Connected'
                      ? 'text-[var(--cr-tp)]'
                      : 'text-[var(--cr-muted)]'
                  }`}
                >
                  {bridgeStatus.status}
                </span>
              </div>

              <form onSubmit={handleSaveBridgePath} className="flex items-center gap-2">
                <label htmlFor="bridge-path-input" className="sr-only">
                  MT5 Common/Files directory path
                </label>
                <input
                  id="bridge-path-input"
                  type="text"
                  dir="ltr"
                  value={commonPathDraft}
                  onChange={(e) => setCommonPathDraft(e.target.value)}
                  placeholder="C:\Users\...\MetaQuotes\Terminal\Common\Files"
                  className="flex-1 h-8 px-3 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs font-mono text-[var(--cr-ink)] focus-visible:outline-none focus-visible:border-[var(--cr-ink)]"
                />
                <button
                  type="button"
                  onClick={() => void handleBrowseBridgeFolder()}
                  className="h-8 px-3 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] text-xs font-medium text-[var(--cr-ink)] cursor-pointer"
                >
                  {t(uiLang, 'browse')}
                </button>
                <button
                  type="submit"
                  disabled={savingBridge}
                  className="h-8 px-3 rounded-lg bg-[var(--cr-primary)] hover:bg-[var(--cr-primary-hover)] text-[var(--cr-primary-ink)] text-xs font-medium cursor-pointer disabled:opacity-50"
                >
                  {t(uiLang, 'apply')}
                </button>
              </form>
              <p className="text-[11px] text-[var(--cr-muted)] mt-2.5">
                {t(uiLang, 'autoLaunchHint')}
              </p>
            </section>

            {/* Explicit Switch / End Session guard when a backtest is active */}
            {hasSession && (
              <section className="rounded-xl border border-[var(--cr-border)] bg-[var(--cr-surface)] p-5 space-y-3 text-xs">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <div>
                    <h2 className="text-sm font-semibold text-[var(--cr-ink)]">
                      {t(uiLang, 'switchOrEndSession')}
                    </h2>
                    <p className="text-[var(--cr-muted)] mt-0.5">
                      {t(uiLang, 'switchOrEndSessionDesc')}
                    </p>
                  </div>
                  {!confirmLeaveSession && (
                    <button
                      type="button"
                      onClick={() => setConfirmLeaveSession(true)}
                      className="h-8 px-3 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-sl)] text-[var(--cr-sl)] font-medium cursor-pointer shrink-0"
                    >
                      {t(uiLang, 'leaveToHome')}
                    </button>
                  )}
                </div>
                {confirmLeaveSession && (
                  <div className="p-3 rounded-lg bg-[var(--cr-be-bg)] border border-[var(--cr-border)] space-y-2">
                    <div className="font-semibold text-[var(--cr-ink)]">
                      {t(uiLang, 'confirmLeaveTitle')}
                    </div>
                    <p className="text-[11px] text-[var(--cr-ink-secondary)]">
                      {t(uiLang, 'confirmLeaveDesc')}
                    </p>
                    <div className="flex items-center gap-2 pt-1">
                      <button
                        type="button"
                        onClick={() => {
                          setConfirmLeaveSession(false);
                          onOpenHome();
                        }}
                        className="h-7 px-3 rounded-md bg-[var(--cr-sl)] text-white font-medium cursor-pointer"
                      >
                        {t(uiLang, 'leaveToHome')}
                      </button>
                      <button
                        type="button"
                        onClick={() => setConfirmLeaveSession(false)}
                        className="h-7 px-3 rounded-md border border-[var(--cr-border)] bg-[var(--cr-surface)] text-[var(--cr-ink)] font-medium cursor-pointer"
                      >
                        {t(uiLang, 'stayInBacktest')}
                      </button>
                    </div>
                  </div>
                )}
              </section>
            )}

            {/* Chart Timezone */}
            <section className="rounded-xl border border-[var(--cr-border)] bg-[var(--cr-surface)] p-5 space-y-3">
              <div>
                <h2 className="text-sm font-semibold text-[var(--cr-ink)]">
                  {t(uiLang, 'studioTzTitle')}
                </h2>
                <p className="text-xs text-[var(--cr-muted)] mt-0.5">
                  {t(uiLang, 'tzDesc')}
                </p>
              </div>
              <div className="flex flex-wrap items-end gap-3">
                <div className="flex-1 min-w-[220px] space-y-1">
                  <label htmlFor="studio-tz-select" className="block text-xs font-medium text-[var(--cr-ink)]">
                    {t(uiLang, 'studioTzPreset')}
                  </label>
                  <select
                    id="studio-tz-select"
                    dir="ltr"
                    value={appSettings.tzMode}
                    onChange={(e) => void onTimezoneChange(e.target.value, appSettings.customTzOffsetMinutes)}
                    className="w-full h-8 px-2.5 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs text-[var(--cr-ink)] cursor-pointer"
                  >
                    {TZ_PRESETS.map((p) => (
                      <option key={p.value} value={p.value}>
                        {p.label}
                      </option>
                    ))}
                  </select>
                </div>
                {appSettings.tzMode === 'CUSTOM_OFFSET' && (
                  <div className="w-36 space-y-1">
                    <label htmlFor="studio-tz-offset" className="block text-xs font-medium text-[var(--cr-ink)]">
                      {t(uiLang, 'studioOffsetMin')}
                    </label>
                    <input
                      id="studio-tz-offset"
                      type="number"
                      dir="ltr"
                      min={-720}
                      max={840}
                      value={appSettings.customTzOffsetMinutes}
                      onChange={(e) => {
                        const v = Math.max(-720, Math.min(840, Number(e.target.value) || 0));
                        void onTimezoneChange('CUSTOM_OFFSET', v);
                      }}
                      className="w-full h-8 px-2.5 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs font-mono tabular-nums text-[var(--cr-ink)]"
                    />
                  </div>
                )}
              </div>
            </section>

            {/* Workspace, Saves & Auto-Save Checkpoints */}
            <WorkspaceSavesPanel lang={uiLang} dir={uiDir} />

            {/* Dual-License Notice */}
            {/* Language & Optional Dock Controls */}
            <section className="rounded-xl border border-[var(--cr-border)] bg-[var(--cr-surface)] p-5 space-y-3 text-xs">
              {(() => {
                const lang: AppLang = uiLang;
                return (
                  <>
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <h2 className="text-sm font-semibold text-[var(--cr-ink)]">{t(lang, 'optionalControls')}</h2>
                      <div className="inline-flex flex-wrap items-center gap-1 bg-[var(--cr-surface-subtle)] p-0.5 rounded-lg">
                        {availableLangs.map((opt) => (
                          <button
                            key={opt.code}
                            type="button"
                            onClick={() => void onUpdateSettings?.({ language: opt.code })}
                            className={`h-7 px-2.5 rounded-md font-medium cursor-pointer ${lang === opt.code ? 'bg-[var(--cr-surface)] text-[var(--cr-ink)] border border-[var(--cr-border)]' : 'text-[var(--cr-muted)]'}`}
                            title={opt.sourcePluginId ? `${opt.name} (${opt.sourcePluginId})` : opt.name}
                          >
                            {opt.nativeName}
                          </button>
                        ))}
                      </div>
                    </div>

                    <div className="flex items-center justify-between py-1 border-t border-[var(--cr-border-soft)] pt-3">
                      <div className="flex items-center gap-1.5">
                        <span className="font-medium text-[var(--cr-ink)]">{t(lang, 'barModeToggle')}</span>
                        <InfoTip text={t(lang, 'barModeTip')} />
                      </div>
                      <input
                        type="checkbox"
                        checked={Boolean(appSettings.showBarModeToggle)}
                        onChange={(e) => void onUpdateSettings?.({ showBarModeToggle: e.target.checked })}
                        className="h-4 w-4 accent-[var(--cr-primary)] cursor-pointer"
                      />
                    </div>

                    <div className="flex items-center justify-between py-1 border-t border-[var(--cr-border-soft)] pt-3">
                      <div className="flex items-center gap-1.5">
                        <span className="font-medium text-[var(--cr-ink)]">{t(lang, 'dailySavesToggle')}</span>
                        <InfoTip text={t(lang, 'dailySavesTip')} />
                      </div>
                      <input
                        type="checkbox"
                        checked={appSettings.dailySavesEnabled !== false}
                        onChange={(e) => void onUpdateSettings?.({ dailySavesEnabled: e.target.checked })}
                        className="h-4 w-4 accent-[var(--cr-primary)] cursor-pointer"
                      />
                    </div>

                    <div className="space-y-2 border-t border-[var(--cr-border-soft)] pt-3">
                      <div className="flex items-center justify-between">
                        <div className="flex items-center gap-1.5">
                          <span className="font-medium text-[var(--cr-ink)]">{t(lang, 'autoPauseToggle')}</span>
                          <InfoTip text={t(lang, 'autoPauseTip')} />
                        </div>
                        <input
                          type="checkbox"
                          checked={Boolean(appSettings.autoPauseEnabled)}
                          onChange={(e) => void onUpdateSettings?.({ autoPauseEnabled: e.target.checked })}
                          className="h-4 w-4 accent-[var(--cr-primary)] cursor-pointer"
                        />
                      </div>
                      {appSettings.autoPauseEnabled && (
                        <div className="flex items-center gap-2">
                          <span className="text-[var(--cr-muted)]">{t(lang, 'autoPausePrice')}:</span>
                          <input
                            type="number"
                            step="any"
                            dir="ltr"
                            defaultValue={appSettings.autoPausePrice ?? ''}
                            placeholder="e.g. 42250.5"
                            onBlur={(e) => {
                              const raw = e.target.value.trim();
                              void onUpdateSettings?.({
                                autoPausePrice: raw ? Number(raw) : null,
                              });
                            }}
                            className="h-7 w-36 px-2 rounded border border-[var(--cr-border)] font-mono text-xs"
                          />
                        </div>
                      )}
                    </div>
                  </>
                );
              })()}
            </section>

            {/* Window & Item 16 Anchor */}
            <section className="rounded-xl border border-[var(--cr-border)] bg-[var(--cr-surface)] p-5 space-y-3">
              <h2 className="text-sm font-semibold text-[var(--cr-ink)]">
                {t(uiLang, 'studioWindowBehavior')}
              </h2>

              <div className="flex items-center justify-between text-xs py-1">
                <div>
                  <div className="font-medium text-[var(--cr-ink)]">
                    {t(uiLang, 'studioAnchorTitle')}
                  </div>
                  <div className="text-[var(--cr-muted)]">
                    {t(uiLang, 'studioAnchorDesc')}
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={anchored}
                  onChange={onToggleAnchor}
                  aria-label={t(uiLang, 'studioAnchorTitle')}
                  className="h-4 w-4 accent-[var(--cr-primary)] cursor-pointer"
                />
              </div>

              <div className="flex items-center justify-between text-xs py-1 border-t border-[var(--cr-border-soft)] pt-3">
                <div>
                  <div className="font-medium text-[var(--cr-ink)]">{t(uiLang, 'studioAlwaysOnTop')}</div>
                  <div className="text-[var(--cr-muted)]">
                    {t(uiLang, 'studioAlwaysOnTopDesc')}
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={topmost}
                  onChange={onToggleTopmost}
                  aria-label={t(uiLang, 'studioAlwaysOnTop')}
                  className="h-4 w-4 accent-[var(--cr-primary)] cursor-pointer"
                />
              </div>

              <div className="flex items-center justify-between text-xs py-1 border-t border-[var(--cr-border-soft)] pt-3">
                <div>
                  <div className="font-medium text-[var(--cr-ink)]">{t(uiLang, 'studioDrawerLayout')}</div>
                  <div className="text-[var(--cr-muted)]">
                    {t(uiLang, 'drawerLayoutDesc')}
                  </div>
                </div>
                <div className="inline-flex bg-[var(--cr-surface-subtle)] p-0.5 rounded-lg">
                  <button
                    type="button"
                    onClick={() => onSetDrawerLayout('stacked')}
                    className={`h-7 px-2.5 rounded-md text-xs font-medium cursor-pointer ${
                      drawerLayout === 'stacked'
                        ? 'bg-[var(--cr-surface)] text-[var(--cr-ink)] border border-[var(--cr-border)]'
                        : 'text-[var(--cr-muted)]'
                    }`}
                  >
                    {t(uiLang, 'studioDrawerStacked')}
                  </button>
                  <button
                    type="button"
                    onClick={() => onSetDrawerLayout('dock')}
                    className={`h-7 px-2.5 rounded-md text-xs font-medium cursor-pointer ${
                      drawerLayout === 'dock'
                        ? 'bg-[var(--cr-surface)] text-[var(--cr-ink)] border border-[var(--cr-border)]'
                        : 'text-[var(--cr-muted)]'
                    }`}
                  >
                    {t(uiLang, 'studioDrawerDock')}
                  </button>
                </div>
              </div>
            </section>

            {/* Licensing & Official Distribution */}
            <section className="rounded-xl border border-[var(--cr-border)] bg-[var(--cr-surface)] p-5 space-y-2 text-xs">
              <div className="flex items-center justify-between gap-2">
                <h2 className="text-sm font-semibold text-[var(--cr-ink)]">
                  {t(uiLang, 'studioLicenseTitle')}
                </h2>
                <span className="font-mono text-[10px] px-1.5 py-0.5 rounded bg-[var(--cr-surface-subtle)] text-[var(--cr-ink-secondary)]">
                  Core: PolyForm NC 1.0.0 + Addendum · Plugins: MIT
                </span>
              </div>
              <p className="text-[var(--cr-muted)] leading-relaxed">
                {t(uiLang, 'licenseDesc')}
              </p>
              <div className="flex flex-wrap items-center gap-4">
                <a
                  href="https://github.com/gm0682020-hue/MT5TickDesk"
                  target="_blank"
                  rel="noreferrer"
                  className="inline-block font-mono text-xs text-[var(--cr-ink)] underline"
                >
                  https://github.com/gm0682020-hue/MT5TickDesk
                </a>
                <a
                  href="https://t.me/Soft4fxData"
                  target="_blank"
                  rel="noreferrer"
                  className="inline-block font-mono text-xs text-[var(--cr-ink)] underline"
                >
                  {t(uiLang, 'downloadDataCtf')}: t.me/Soft4fxData
                </a>
              </div>
            </section>
          </div>
        )}

        {currentTab.id === 'plugins' && (
          <div id="studio-panel-plugins" role="tabpanel" aria-labelledby="studio-tab-plugins" className="h-full min-h-0">
            <PluginManager
              plugins={plugins}
              lang={uiLang}
              dir={uiDir}
              onRefreshPlugins={onRefreshAll}
              onOpenPluginSettings={(pluginId, widgetId) => {
                if (exportSettingsTabs.some((t) => t.pluginId === pluginId && t.widgetId === widgetId)) {
                  onSelectTab('export');
                } else {
                  onSelectTab(`plugin:${pluginId}:${widgetId}`);
                }
              }}
            />
          </div>
        )}

        {currentTab.id === 'logs' && (
          <div id="studio-panel-logs" role="tabpanel" aria-labelledby="studio-tab-logs" className="h-full min-h-0">
            <LogsPanel lang={uiLang} dir={uiDir} />
          </div>
        )}

        {currentTab.id === 'export' && (
          <div
            id="studio-panel-export"
            role="tabpanel"
            aria-labelledby="studio-tab-export"
            className="max-w-4xl h-full flex flex-col gap-4"
          >
            {hasExportPanel && (
              <div className="flex-1 min-h-[380px] flex flex-col">
                <SlotHost
                  slot="settings.tabs"
                  plugins={plugins}
                  themeVersion={themeVersion}
                  lang={uiLang}
                  surface="settings"
                  savePluginsCfg={savePluginsCfg}
                  filterWidget={(pid, wid) =>
                    exportSettingsTabs.some((t) => t.pluginId === pid && t.widgetId === wid)
                  }
                  className="flex-1 h-full w-full items-stretch"
                />
              </div>
            )}
            {hasExportSections && (
                <SlotHost
                  slot="export.sections"
                  plugins={plugins}
                  themeVersion={themeVersion}
                  lang={uiLang}
                  surface="settings"
                  savePluginsCfg={savePluginsCfg}
                  filterWidget={(pid, wid) =>
                    !(hasExportPanel && pid === 'export-center' && wid === 'export-summary')
                  }
                  className="flex-col items-stretch gap-4 shrink-0"
                />
            )}
            {!hasExportPanel && !hasExportSections && (
              <div className="rounded-xl border border-[var(--cr-border)] bg-[var(--cr-surface)] p-8 text-center">
                <p className="text-sm font-medium text-[var(--cr-ink)] mb-1">
                  {t(uiLang, 'studioNoExportPlugins')}
                </p>
                <p className="text-xs text-[var(--cr-muted)] mb-4">
                  {t(uiLang, 'exportEmptyDesc')}
                </p>
                <button
                  type="button"
                  onClick={() => onSelectTab('plugins')}
                  className="h-8 px-3 rounded-lg bg-[var(--cr-primary)] text-[var(--cr-primary-ink)] text-xs font-medium cursor-pointer"
                >
                  {t(uiLang, 'studioOpenPlugins')}
                </button>
              </div>
            )}
          </div>
        )}

        {currentTab.pluginId && currentTab.widgetId && (() => {
          const activePlugin = plugins.find((p) => p.id === currentTab.pluginId);
          return (
            <div
              id={`studio-panel-${currentTab.id}`}
              role="tabpanel"
              aria-labelledby={`studio-tab-${currentTab.id}`}
              className="max-w-3xl w-full h-full min-h-[480px] flex flex-col gap-3 overflow-x-hidden"
            >
              <div className="flex flex-col gap-1.5 pb-2.5 border-b border-[var(--cr-border-soft)]">
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-2 min-w-0">
                    <h1 className="text-sm font-semibold text-[var(--cr-ink)] truncate">{currentTab.label}</h1>
                    {activePlugin?.license && (
                      <span className="px-1.5 py-0.5 rounded bg-[var(--cr-surface-subtle)] text-[10px] font-mono font-semibold text-[var(--cr-ink-secondary)]">
                        {activePlugin.license}
                      </span>
                    )}
                  </div>
                  <div className="flex items-center gap-2 shrink-0">
                    {(() => {
                      let safeRepo: string | null = null;
                      if (activePlugin?.repository) {
                        try {
                          const u = new URL(activePlugin.repository.trim());
                          if (u.protocol === 'https:') safeRepo = u.toString();
                        } catch {
                          safeRepo = null;
                        }
                      }
                      return safeRepo ? (
                        <a
                          key={`${activePlugin!.id}:${safeRepo}`}
                          href={safeRepo}
                          target="_blank"
                          rel="noreferrer"
                          className="text-xs text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] underline"
                        >
                          GitHub
                        </a>
                      ) : null;
                    })()}
                    <button
                      type="button"
                      onClick={() => onSelectTab('plugins')}
                      className="text-xs text-[var(--cr-muted)] hover:text-[var(--cr-ink)] cursor-pointer"
                    >
                      {t(uiLang, 'managePlugin')}
                    </button>
                  </div>
                </div>
                {(activePlugin?.usageGuide || activePlugin?.description) && (
                  <p className="text-[11px] text-[var(--cr-muted)]">
                    {activePlugin
                      ? trPluginMeta(uiLang, activePlugin, 'usageGuide') ||
                        trPluginMeta(uiLang, activePlugin, 'description')
                      : ''}
                  </p>
                )}
              </div>
              <div className="flex-1 min-h-[420px] flex flex-col">
                <SlotHost
                  slot="settings.tabs"
                  plugins={plugins}
                  themeVersion={themeVersion}
                  lang={uiLang}
                  surface="settings"
                  savePluginsCfg={savePluginsCfg}
                  filterWidget={(pid, wid) =>
                    pid === currentTab.pluginId && wid === currentTab.widgetId
                  }
                  className="flex-1 h-full w-full items-stretch"
                />
              </div>
            </div>
          );
        })()}
      </main>
      </div>
    </div>
  );
};
