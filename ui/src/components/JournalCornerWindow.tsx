import React, { useEffect, useState } from 'react';
import { GripVertical, Pin, X } from 'lucide-react';
import { ipc } from '../ipc';
import { applySanitizedThemes } from '../theme';
import type { PluginSummaryDto } from '../types';
import { SlotHost } from './slots/SlotHost';

export const JournalCornerWindow: React.FC = () => {
  const [plugins, setPlugins] = useState<PluginSummaryDto[]>([]);
  const [themeVersion, setThemeVersion] = useState(0);
  const [topmost, setTopmost] = useState(true);

  useEffect(() => {
    const sync = async () => {
      try {
        const [list, settings] = await Promise.all([
          ipc.pluginsList(),
          ipc.appSettingsGet(),
        ]);
        setPlugins(list);
        setTopmost(settings.journalTopmost);
        const themes = list
          .filter((p) => p.enabled && p.themeCss)
          .map((p) => ({ pluginId: p.id, css: p.themeCss as string }));
        applySanitizedThemes(themes);
        setThemeVersion((v) => v + 1);
      } catch {
        // ignore transient mount errors
      }
    };
    void sync();

    let unlisten: (() => void) | undefined;
    let disposed = false;
    void ipc
      .listenPluginsChanged((evt) => {
        applySanitizedThemes(evt.themes);
        setThemeVersion((v) => v + 1);
        void ipc.pluginsList().then(setPlugins);
      })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const hasJournal = plugins.some(
    (p) =>
      p.enabled &&
      p.id === 'quick-journal' &&
      p.contributes.ui.some((u) => u.id === 'journal-drawer')
  );

  const toggleTopmost = async () => {
    const next = await ipc.journalWindowSetTopmost(!topmost);
    setTopmost(next);
  };

  return (
    <div className="h-full w-full flex flex-col bg-[var(--cr-surface)] border border-[var(--cr-border)] rounded-xl overflow-hidden select-none">
      {/* Slim draggable corner header */}
      <header className="h-7 px-1.5 border-b border-[var(--cr-border-soft)] bg-[var(--cr-surface-inset)] flex items-center justify-between gap-1 shrink-0">
        <div
          data-tauri-drag-region
          className="flex items-center gap-1 min-w-0 flex-1 h-full cursor-grab"
          title="Drag Journal to any corner of MT5"
        >
          <GripVertical size={12} className="text-[var(--cr-muted)] shrink-0 pointer-events-none" />
          <span className="text-[11px] font-semibold text-[var(--cr-ink)] truncate pointer-events-none">
            Quick Journal
          </span>
        </div>

        <div className="flex items-center gap-0.5 shrink-0">
          <button
            type="button"
            onClick={() => void toggleTopmost()}
            title={topmost ? 'Pinned on top (click to unpin)' : 'Pin above MT5'}
            aria-label="Pin journal window"
            aria-pressed={topmost}
            className={`h-5 w-5 rounded inline-flex items-center justify-center cursor-pointer ${
              topmost
                ? 'bg-[var(--cr-surface-subtle)] text-[var(--cr-ink)] border border-[var(--cr-border)]'
                : 'text-[var(--cr-muted)] hover:text-[var(--cr-ink)]'
            }`}
          >
            <Pin size={10} />
          </button>
          <button
            type="button"
            onClick={() => void ipc.journalWindowToggle(false)}
            title="Hide Journal corner window"
            aria-label="Close journal window"
            className="h-5 w-5 rounded text-[var(--cr-muted)] hover:text-[var(--cr-ink)] hover:bg-[var(--cr-surface-subtle)] inline-flex items-center justify-center cursor-pointer"
          >
            <X size={11} />
          </button>
        </div>
      </header>

      {/* Compact iframe host */}
      <div className="flex-1 min-h-0 flex flex-col overflow-hidden">
        {hasJournal ? (
          <SlotHost
            slot="drawer.tabs"
            plugins={plugins}
            themeVersion={themeVersion}
            filterWidget={(pid, wid) => pid === 'quick-journal' && wid === 'journal-drawer'}
            className="flex-1 h-full w-full items-stretch gap-0"
          />
        ) : (
          <div className="flex-1 flex items-center justify-center p-4 text-center text-[11px] text-[var(--cr-muted)]">
            Enable the Blind Quick-Journal plugin in Settings -&gt; Plugins to log trades here.
          </div>
        )}
      </div>
    </div>
  );
};
