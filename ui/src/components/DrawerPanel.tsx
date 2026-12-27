import React, { useEffect, useState } from 'react';
import { Columns2, ExternalLink, Rows2, SlidersHorizontal, X } from 'lucide-react';
import { resolveLocaleDir, t, trWidgetTitle } from '../i18n';
import type { DrawerLayout, PluginSummaryDto, SavePluginsConfig, StudioTabId } from '../types';
import { SlotHost } from './slots/SlotHost';

interface DrawerPanelProps {
  plugins: PluginSummaryDto[];
  themeVersion: number;
  lang?: string;
  dir?: 'ltr' | 'rtl';
  layout: DrawerLayout;
  savePluginsCfg?: SavePluginsConfig | null;
  forcedTabKey?: string | null;
  onConsumeForcedTab?: () => void;
  onToggleLayout: () => void;
  onPopOutJournal?: () => void;
  onClose: () => void;
  onOpenPlugins: (tab?: StudioTabId) => void;
}

export const DrawerPanel: React.FC<DrawerPanelProps> = ({
  plugins,
  themeVersion,
  lang = 'en',
  dir: dirProp,
  layout,
  savePluginsCfg = null,
  forcedTabKey = null,
  onConsumeForcedTab,
  onToggleLayout,
  onPopOutJournal,
  onClose,
  onOpenPlugins,
}) => {
  const drawerTabs = plugins.flatMap((plugin) => {
    if (!plugin.enabled) return [];
    const policy = savePluginsCfg?.plugins?.[plugin.id];
    if (policy && (!policy.enabled || !policy.drawer)) return [];
    return plugin.contributes.ui
      .filter((u) => u.slot === 'drawer.tabs')
      .map((u) => ({
        key: `${plugin.id}:${u.id}`,
        pluginId: plugin.id,
        widgetId: u.id,
        title: trWidgetTitle(lang, plugin.id, u.id, u.title),
      }));
  });

  const [selectedKey, setSelectedKey] = useState<string | null>(
    forcedTabKey ?? drawerTabs[0]?.key ?? null
  );

  useEffect(() => {
    if (forcedTabKey && drawerTabs.some((t) => t.key === forcedTabKey)) {
      setSelectedKey(forcedTabKey);
      onConsumeForcedTab?.();
    }
  }, [forcedTabKey, drawerTabs.map((t) => t.key).join('|'), onConsumeForcedTab]);

  useEffect(() => {
    if (drawerTabs.length === 0) {
      setSelectedKey(null);
    } else if (!selectedKey || !drawerTabs.some((t) => t.key === selectedKey)) {
      setSelectedKey(drawerTabs[0].key);
    }
  }, [drawerTabs.map((t) => t.key).join('|'), selectedKey]);

  const dir = dirProp ?? resolveLocaleDir(lang, plugins);
  const activeTab = drawerTabs.find((t) => t.key === selectedKey) ?? drawerTabs[0] ?? null;

  const handleTabKeyDown = (e: React.KeyboardEvent, idx: number) => {
    if (drawerTabs.length === 0) return;
    let nextIdx = idx;
    if (e.key === 'ArrowRight') nextIdx = dir === 'rtl' ? (idx - 1 + drawerTabs.length) % drawerTabs.length : (idx + 1) % drawerTabs.length;
    else if (e.key === 'ArrowLeft') nextIdx = dir === 'rtl' ? (idx + 1) % drawerTabs.length : (idx - 1 + drawerTabs.length) % drawerTabs.length;
    else if (e.key === 'Home') nextIdx = 0;
    else if (e.key === 'End') nextIdx = drawerTabs.length - 1;
    else return;

    e.preventDefault();
    const target = drawerTabs[nextIdx];
    setSelectedKey(target.key);
    const btn = document.getElementById(`drawer-tab-${target.key}`);
    btn?.focus();
  };

  return (
    <aside
      aria-label="Replay Drawer"
      className="flex-1 min-h-0 w-full flex flex-col bg-[var(--cr-surface)] border border-[var(--cr-border)] rounded-xl overflow-hidden"
    >
      {/* Tablist Header */}
      <div className="h-10 px-3 border-b border-[var(--cr-border)] flex items-center justify-between gap-2 shrink-0">
        {drawerTabs.length > 0 ? (
          <div
            role="tablist"
            aria-label="Drawer tools"
            className="flex items-center gap-3 overflow-x-auto min-w-0 h-full"
          >
            {drawerTabs.map((tab, idx) => {
              const selected = activeTab?.key === tab.key;
              return (
                <button
                  key={tab.key}
                  id={`drawer-tab-${tab.key}`}
                  type="button"
                  role="tab"
                  aria-selected={selected}
                  tabIndex={selected ? 0 : -1}
                  onClick={() => setSelectedKey(tab.key)}
                  onKeyDown={(e) => handleTabKeyDown(e, idx)}
                  className={`h-full px-1 text-xs font-medium whitespace-nowrap cursor-pointer transition-colors ${
                    selected
                      ? 'text-[var(--cr-ink)]'
                      : 'text-[var(--cr-muted)] hover:text-[var(--cr-ink)]'
                  }`}
                >
                  {tab.title}
                </button>
              );
            })}
          </div>
        ) : (
          <span className="text-xs font-medium text-[var(--cr-muted)]">Drawer</span>
        )}

        <div className="flex items-center gap-1 shrink-0">
          {onPopOutJournal && (
            <button
              type="button"
              onClick={onPopOutJournal}
              title="Pop out compact Journal to screen corner"
              aria-label="Pop out Journal"
              className="h-6 w-6 rounded-md text-[var(--cr-muted)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)] inline-flex items-center justify-center cursor-pointer transition-colors"
            >
              <ExternalLink size={12} />
            </button>
          )}
          <button
            type="button"
            onClick={onToggleLayout}
            title={layout === 'dock' ? 'Switch to stacked layout' : 'Switch to compact dock layout'}
            className="h-6 w-6 rounded-md text-[var(--cr-muted)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)] inline-flex items-center justify-center cursor-pointer transition-colors"
          >
            {layout === 'dock' ? <Rows2 size={13} /> : <Columns2 size={13} />}
          </button>

          <button
            type="button"
            onClick={onClose}
            aria-label="Close drawer"
            title="Close drawer"
            className="h-6 w-6 rounded-md text-[var(--cr-muted)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)] inline-flex items-center justify-center cursor-pointer transition-colors"
          >
            <X size={13} />
          </button>
        </div>
      </div>

      {/* Active Drawer Content */}
      <div className="flex-1 min-h-0 flex flex-col overflow-y-auto p-2 gap-2">
        {activeTab ? (
          <div
            role="tabpanel"
            aria-labelledby={`drawer-tab-${activeTab.key}`}
            className="flex-1 min-h-[200px] flex flex-col"
          >
            <SlotHost
              slot="drawer.tabs"
              plugins={plugins}
              themeVersion={themeVersion}
              lang={lang}
              surface="drawer"
              savePluginsCfg={savePluginsCfg}
              filterWidget={(pid, wid) => `${pid}:${wid}` === activeTab.key}
              className="flex-1 h-full w-full items-stretch"
            />
          </div>
        ) : (
          <div className="flex-1 flex flex-col items-center justify-center text-center px-4 py-8 gap-3">
            <p className="text-xs text-[var(--cr-muted)] max-w-[240px]">
              No drawer plugins active. Core tick replay works independently, or you can enable
              journal and news plugins.
            </p>
            <button
              type="button"
              onClick={() => onOpenPlugins('plugins')}
              className="inline-flex items-center gap-1.5 h-8 px-3 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] bg-[var(--cr-surface)] text-xs font-medium text-[var(--cr-ink)] cursor-pointer transition-colors"
            >
              <SlidersHorizontal size={13} />
              <span>{t(lang, 'studioOpenPlugins')}</span>
            </button>
          </div>
        )}

        <SlotHost
          slot="journal.fields"
          plugins={plugins}
          themeVersion={themeVersion}
          lang={lang}
          surface="drawer"
          savePluginsCfg={savePluginsCfg}
          className="flex-col items-stretch"
        />
        <SlotHost
          slot="journal.actions"
          plugins={plugins}
          themeVersion={themeVersion}
          lang={lang}
          surface="drawer"
          savePluginsCfg={savePluginsCfg}
          className="flex-wrap"
        />
      </div>
    </aside>
  );
};
