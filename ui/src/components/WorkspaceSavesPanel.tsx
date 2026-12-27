import React, { useEffect, useState } from 'react';
import { FolderOpen, Plus, RefreshCw, RotateCcw, Save, Trash2 } from 'lucide-react';
import { resolveLocaleDir, t } from '../i18n';
import { ipc } from '../ipc';
import type {
  SavePluginsConfig,
  WorkspaceBackupEntry,
  WorkspaceStatusDto,
} from '../types';

interface WorkspaceSavesPanelProps {
  lang?: string;
  dir?: 'ltr' | 'rtl';
}

export const WorkspaceSavesPanel: React.FC<WorkspaceSavesPanelProps> = ({
  lang = 'en',
  dir: dirProp,
}) => {
  const dir: 'ltr' | 'rtl' = dirProp ?? resolveLocaleDir(lang);
  const [status, setStatus] = useState<WorkspaceStatusDto | null>(null);
  const [backups, setBackups] = useState<WorkspaceBackupEntry[]>([]);
  const [pluginsCfg, setPluginsCfg] = useState<SavePluginsConfig | null>(null);
  const [newSaveName, setNewSaveName] = useState('');
  const [selectedTemplate, setSelectedTemplate] = useState('');
  const [newTemplateName, setNewTemplateName] = useState('');
  const [intervalSec, setIntervalSec] = useState(60);
  const [keepBackups, setKeepBackups] = useState(10);
  const [notice, setNotice] = useState<string | null>(null);
  const [pendingDelete, setPendingDelete] = useState<{ name: string; snapshotCount: number } | null>(null);

  const load = async () => {
    try {
      const [st, cfg] = await Promise.all([
        ipc.workspaceStatus(),
        ipc.savePluginsConfigGet(),
      ]);
      setStatus(st);
      setIntervalSec(st.autoSaveIntervalSec);
      setKeepBackups(st.keepBackups);
      setPluginsCfg(cfg);
      if (st.activeSave) {
        const b = await ipc.workspaceListBackups(st.activeSave);
        setBackups(Array.isArray(b) ? b : []);
      } else {
        setBackups([]);
      }
    } catch {
      // ignore
    }
  };

  useEffect(() => {
    void load();
    let unlisten: (() => void) | undefined;
    void ipc.listenWorkspaceChanged(() => {
      void load();
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  const flash = (msg: string) => {
    setNotice(msg);
    window.setTimeout(() => setNotice(null), 3000);
  };

  const handleCreateSave = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newSaveName.trim()) return;
    try {
      const s = await ipc.workspaceCreateSave(
        newSaveName.trim(),
        selectedTemplate || undefined
      );
      setNewSaveName('');
      flash(t(lang, 'wsCreatedSave', { name: s.name }));
      await load();
    } catch (err) {
      flash(err instanceof Error ? err.message : String(err));
    }
  };

  const handleSaveTemplate = async () => {
    if (!newTemplateName.trim()) return;
    try {
      await ipc.workspaceSaveTemplate(newTemplateName.trim(), {
        createdUtc: new Date().toISOString(),
        pluginsConfig: pluginsCfg,
      });
      setNewTemplateName('');
      flash(t(lang, 'wsSavedTemplate'));
      await load();
    } catch (err) {
      flash(err instanceof Error ? err.message : String(err));
    }
  };

  const handleChangeDockPreset = async (dockStyleId: string) => {
    if (!pluginsCfg) return;
    const next = { ...pluginsCfg, dockStyleId };
    setPluginsCfg(next);
    await ipc.savePluginsConfigSet(next);
    flash(t(lang, 'wsDockStyleSet', { id: dockStyleId }));
  };

  const handlePickRoot = async () => {
    const picked = await ipc.fsPickFolder('Choose MT5TickDesk Workspace Folder');
    if (!picked) return;
    await ipc.workspaceSetRoot(picked.path);
    flash(t(lang, 'wsRootUpdated'));
    await load();
  };

  return (
    <section dir={dir} className="rounded-xl border border-[var(--cr-border)] bg-[var(--cr-surface)] p-5 space-y-4">
      <div className="flex items-start justify-between gap-3">
        <div>
          <h2 className="text-sm font-semibold text-[var(--cr-ink)]">
            {t(lang, 'wsTitle')}
          </h2>
          <p className="text-xs text-[var(--cr-muted)] mt-0.5">
            Save-centric folders store session, journal, drawings, real <span className="font-mono">.tpl</span> files, real <span className="font-mono">.png</span> snapshots, and up to {keepBackups} verified previous backups.
          </p>
        </div>
        <div className="flex items-center gap-1.5 shrink-0">
          <button
            type="button"
            onClick={() => void handlePickRoot()}
            className="h-7 px-2.5 rounded-lg border border-[var(--cr-border)] text-[11px] font-medium text-[var(--cr-ink)] cursor-pointer inline-flex items-center gap-1"
          >
            <FolderOpen size={12} />
            <span>{t(lang, 'wsChangeFolder')}</span>
          </button>
          <button
            type="button"
            onClick={() => void ipc.workspaceOpenSaveDir(status?.activeSave ?? undefined)}
            className="h-7 px-2.5 rounded-lg border border-[var(--cr-border)] text-[11px] font-medium text-[var(--cr-ink)] cursor-pointer"
          >
            {t(lang, 'wsOpenExplorer')}
          </button>
        </div>
      </div>

      <div dir="ltr" className="text-[11px] font-mono text-[var(--cr-muted)] bg-[var(--cr-surface-inset)] px-3 py-1.5 rounded-lg truncate">
        {status?.root ?? '...'} {status?.activeSave ? ` / saves / ${status.activeSave}` : ` ${t(lang, 'wsNoActiveSave')}`}
      </div>

      {notice && (
        <div className="text-xs font-medium text-[var(--cr-tp)] bg-[var(--cr-tp-bg)] px-3 py-1.5 rounded-lg">
          {notice}
        </div>
      )}

      {pendingDelete && (
        <div className="p-3.5 rounded-xl border border-[var(--cr-sl)] bg-[var(--cr-sl-bg)] space-y-2.5 text-xs">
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
                    flash(t(lang, 'deletedSessionAndSnaps', { name: target.name }));
                    return load();
                  })
                  .catch((err) => flash(err instanceof Error ? err.message : String(err)));
              }}
              className="h-7 px-3 rounded-lg bg-[var(--cr-sl)] text-white text-[11px] font-medium cursor-pointer"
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
                    flash(
                      archived
                        ? t(lang, 'deletedSessionKeptSnaps', { path: archived })
                        : t(lang, 'deletedSessionOnly', { name: target.name })
                    );
                    return load();
                  })
                  .catch((err) => flash(err instanceof Error ? err.message : String(err)));
              }}
              className="h-7 px-3 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-[var(--cr-ink)] text-[11px] font-medium cursor-pointer"
            >
              {t(lang, 'deleteSessionKeepSnaps')}
            </button>
            <button
              type="button"
              onClick={() => setPendingDelete(null)}
              className="h-7 px-2.5 rounded-lg border border-[var(--cr-border)] text-[var(--cr-muted)] text-[11px] cursor-pointer"
            >
              {t(lang, 'cancel')}
            </button>
          </div>
        </div>
      )}

      {/* Create New Save */}
      <form onSubmit={handleCreateSave} className="flex flex-wrap items-end gap-2">
        <div className="flex-1 min-w-[160px] space-y-1">
          <label className="block text-[11px] font-medium text-[var(--cr-ink)]">{t(lang, 'wsNewSaveName')}</label>
          <input
            type="text"
            value={newSaveName}
            onChange={(e) => setNewSaveName(e.target.value)}
            placeholder="e.g. EURUSD-London-2024"
            className="w-full h-8 px-2.5 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs text-[var(--cr-ink)]"
          />
        </div>
        <div className="w-40 space-y-1">
          <label className="block text-[11px] font-medium text-[var(--cr-ink)]">{t(lang, 'wsFromTemplate')}</label>
          <select
            value={selectedTemplate}
            onChange={(e) => setSelectedTemplate(e.target.value)}
            className="w-full h-8 px-2 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs text-[var(--cr-ink)]"
          >
            <option value="">{t(lang, 'wsBlankDefaults')}</option>
            {(status?.templates ?? []).map((tpl) => (
              <option key={tpl} value={tpl}>{tpl}</option>
            ))}
          </select>
        </div>
        <button
          type="submit"
          className="h-8 px-3 rounded-lg bg-[var(--cr-primary)] text-[var(--cr-primary-ink)] text-xs font-medium inline-flex items-center gap-1 cursor-pointer"
        >
          <Plus size={13} />
          <span>{t(lang, 'wsCreateSave')}</span>
        </button>
      </form>

      {/* Existing Saves */}
      {(status?.saves.length ?? 0) > 0 && (
        <div className="rounded-lg border border-[var(--cr-border-soft)] divide-y divide-[var(--cr-border-soft)] max-h-40 overflow-y-auto">
          {status?.saves.map((s) => {
            const active = s.name === status.activeSave;
            return (
              <div
                key={s.name}
                className={`px-3 py-2 flex items-center justify-between gap-2 text-xs ${
                  active ? 'bg-[var(--cr-surface-subtle)]' : ''
                }`}
              >
                <div className="min-w-0">
                  <span className="font-semibold text-[var(--cr-ink)]">{s.name}</span>
                  <span dir="ltr" className="text-[11px] text-[var(--cr-muted)] font-mono ms-2">
                    {s.backupCount} backups · {s.snapshotCount} PNGs · {s.checksumOk ? 'SHA OK' : 'CHECK FAIL'}
                  </span>
                </div>
                <div className="flex items-center gap-1.5 shrink-0">
                  {!active ? (
                    <button
                      type="button"
                      onClick={() => void ipc.workspaceSwitchSave(s.name).then(load)}
                      className="h-6 px-2 rounded border border-[var(--cr-border)] text-[11px] font-medium cursor-pointer"
                    >
                      {t(lang, 'wsActivate')}
                    </button>
                  ) : (
                    <span className="text-[10px] font-semibold text-[var(--cr-tp)]">{t(lang, 'wsActive')}</span>
                  )}
                  <button
                    type="button"
                    title={`${t(lang, 'deleteSessionBtn')}: ${s.name}`}
                    onClick={() => setPendingDelete({ name: s.name, snapshotCount: s.snapshotCount })}
                    className="h-6 w-6 rounded border border-[var(--cr-border)] text-[var(--cr-sl)] inline-flex items-center justify-center cursor-pointer hover:bg-[var(--cr-sl-bg)]"
                  >
                    <Trash2 size={11} />
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      )}

      {/* Auto-Save & Checkpoint Controls */}
      <div className="grid grid-cols-1 sm:grid-cols-3 gap-3 pt-3 border-t border-[var(--cr-border-soft)] items-end">
        <div className="space-y-1">
          <label className="block text-[11px] font-medium text-[var(--cr-ink)]">
            {t(lang, 'wsAutoSaveInterval')}
          </label>
          <input
            type="number"
            min={0}
            max={3600}
            value={intervalSec}
            onChange={(e) => setIntervalSec(Math.max(0, Math.min(3600, Number(e.target.value) || 0)))}
            className="w-full h-8 px-2.5 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs font-mono tabular-nums"
          />
        </div>
        <div className="space-y-1">
          <label className="block text-[11px] font-medium text-[var(--cr-ink)]">
            {t(lang, 'wsKeepBackups')}
          </label>
          <input
            type="number"
            min={1}
            max={50}
            value={keepBackups}
            onChange={(e) => setKeepBackups(Math.max(1, Math.min(50, Number(e.target.value) || 10)))}
            className="w-full h-8 px-2.5 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs font-mono tabular-nums"
          />
        </div>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() =>
              void ipc.workspaceSetAutoSave(intervalSec, keepBackups).then(() => {
                flash(t(lang, 'wsScheduleSaved'));
                return load();
              })
            }
            className="h-8 px-3 rounded-lg border border-[var(--cr-border)] text-xs font-medium cursor-pointer"
          >
            {t(lang, 'apply')}
          </button>
          <button
            type="button"
            disabled={!status?.activeSave}
            onClick={() =>
              void ipc
                .workspaceCheckpointNow()
                .then((b) => {
                  flash(t(lang, 'wsCheckpointSaved', { id: b.id }));
                  return load();
                })
                .catch((err) => flash(err instanceof Error ? err.message : String(err)))
            }
            className="h-8 px-3 rounded-lg bg-[var(--cr-primary)] text-[var(--cr-primary-ink)] text-xs font-medium inline-flex items-center gap-1 cursor-pointer disabled:opacity-40"
          >
            <Save size={12} />
            <span>{t(lang, 'wsCheckpoint')}</span>
          </button>
        </div>
      </div>

      {/* Reusable Settings Template & Mini-Dock Style Preset */}
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 pt-3 border-t border-[var(--cr-border-soft)] items-end">
        <div className="flex items-end gap-2">
          <div className="flex-1 space-y-1">
            <label className="block text-[11px] font-medium text-[var(--cr-ink)]">
              {t(lang, 'wsSaveTemplateLabel')}
            </label>
            <input
              type="text"
              value={newTemplateName}
              onChange={(e) => setNewTemplateName(e.target.value)}
              placeholder="e.g. London-Clean"
              className="w-full h-8 px-2.5 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs"
            />
          </div>
          <button
            type="button"
            onClick={() => void handleSaveTemplate()}
            className="h-8 px-3 rounded-lg border border-[var(--cr-border)] text-xs font-medium cursor-pointer"
          >
            {t(lang, 'wsSaveTemplateBtn')}
          </button>
        </div>

        <div className="space-y-1">
          <label className="block text-[11px] font-medium text-[var(--cr-ink)]">
            {t(lang, 'wsMiniDockPreset')}
          </label>
          <select
            value={pluginsCfg?.dockStyleId ?? 'swiss-crisp'}
            onChange={(e) => void handleChangeDockPreset(e.target.value)}
            className="w-full h-8 px-2.5 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs"
          >
            {(pluginsCfg?.dockPresets ?? []).map((p) => (
              <option key={p.id} value={p.id}>
                {p.name} ({p.heightPx}px · {p.iconSizePx}px icons)
              </option>
            ))}
          </select>
        </div>
      </div>

      {/* Last 10 Checkpoints */}
      {status?.activeSave && backups.length > 0 && (
        <div className="pt-2 border-t border-[var(--cr-border-soft)] space-y-1.5">
          <div className="flex items-center justify-between text-[11px] text-[var(--cr-muted)]">
            <span>{t(lang, 'wsRollingHistory', { count: backups.length, max: keepBackups })}</span>
            <button
              type="button"
              onClick={() => void load()}
              className="inline-flex items-center gap-1 hover:text-[var(--cr-ink)] cursor-pointer"
            >
              <RefreshCw size={10} /> {t(lang, 'refresh')}
            </button>
          </div>
          <div className="max-h-32 overflow-y-auto divide-y divide-[var(--cr-border-soft)] rounded-lg border border-[var(--cr-border-soft)]">
            {backups.map((b) => (
              <div key={b.id} className="px-3 py-1.5 flex items-center justify-between text-[11px]">
                <span className="font-mono text-[var(--cr-ink)]">{b.id}</span>
                <button
                  type="button"
                  onClick={() =>
                    void ipc
                      .workspaceRestoreBackup(b.id)
                      .then(() => {
                        flash(t(lang, 'wsRestoredBackup', { id: b.id }));
                        return load();
                      })
                      .catch((err) => flash(err instanceof Error ? err.message : String(err)))
                  }
                  className="inline-flex items-center gap-1 text-[var(--cr-ink-secondary)] hover:text-[var(--cr-ink)] cursor-pointer"
                >
                  <RotateCcw size={10} /> {t(lang, 'restore')}
                </button>
              </div>
            ))}
          </div>
        </div>
      )}
    </section>
  );
};
