import React, { useEffect, useRef, useState } from 'react';
import {
  ArrowRight,
  Download,
  ExternalLink,
  FolderPlus,
  Github,
  PackagePlus,
  Pin,
  RefreshCw,
  RotateCcw,
  ShieldAlert,
  Trash2,
} from 'lucide-react';
import { trPluginMeta } from '../i18n';
import { ipc } from '../ipc';
import {
  HIGH_RISK_PERMISSIONS,
  type AppUpdateInfo,
  type MemoryGovernorSnapshot,
  type OfficialPluginUpdateItem,
  type PluginInspectorSnapshot,
  type PluginSummaryDto,
  type PluginSurfacePolicy,
  type RemoteInstallPreview,
  type SavePluginsConfig,
  type UpdateStatusDto,
} from '../types';
import { formatBytesMb } from '../utils/time';

// Module-level asset caches prevent icon/cover flicker when switching Studio tabs
const iconDataCache = new Map<string, string>();
const coverDataCache = new Map<string, string>();

interface PluginManagerProps {
  plugins: PluginSummaryDto[];
  lang?: string;
  onRefreshPlugins: () => Promise<void>;
  onOpenPluginSettings?: (pluginId: string, widgetId: string) => void;
}

export const PluginManager: React.FC<PluginManagerProps> = ({
  plugins,
  lang = 'en',
  onRefreshPlugins,
  onOpenPluginSettings,
}) => {
  const [inspectors, setInspectors] = useState<PluginInspectorSnapshot[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(plugins[0]?.id ?? null);
  const [search, setSearch] = useState('');
  const [busyId, setBusyId] = useState<string | null>(null);
  const [lastReloadUs, setLastReloadUs] = useState<Record<string, number>>({});
  const [clearedLogTs, setClearedLogTs] = useState<Record<string, number>>({});
  const [governor, setGovernor] = useState<MemoryGovernorSnapshot | null>(null);
  const [saveCfg, setSaveCfg] = useState<SavePluginsConfig | null>(null);
  const [icons, setIcons] = useState<Record<string, string>>(() =>
    Object.fromEntries(iconDataCache.entries())
  );
  const [covers, setCovers] = useState<Record<string, string>>(() =>
    Object.fromEntries(coverDataCache.entries())
  );
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [updateStatus, setUpdateStatus] = useState<UpdateStatusDto | null>(null);
  const [appUpdateInfo, setAppUpdateInfo] = useState<AppUpdateInfo | null>(null);
  const [pluginUpdates, setPluginUpdates] = useState<OfficialPluginUpdateItem[]>([]);
  const [pinnedIds, setPinnedIds] = useState<Set<string>>(new Set());
  const [autoUpdateOfficial, setAutoUpdateOfficial] = useState(true);
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const [applyingUpdate, setApplyingUpdate] = useState(false);

  // GitHub URL / .mtdplug remote installer modal state
  const [remoteModalOpen, setRemoteModalOpen] = useState(false);
  const [remoteUrl, setRemoteUrl] = useState('');
  const [remotePat, setRemotePat] = useState('');
  const [remotePreview, setRemotePreview] = useState<RemoteInstallPreview | null>(null);
  const [remotePermsApproved, setRemotePermsApproved] = useState(false);
  const [remoteBusy, setRemoteBusy] = useState(false);
  const [remoteErr, setRemoteErr] = useState<string | null>(null);
  const remoteDialogRef = useRef<HTMLDialogElement | null>(null);

  const safeHttpsUrl = (raw?: string | null): string | null => {
    if (!raw) return null;
    try {
      const u = new URL(raw.trim());
      return u.protocol === 'https:' ? u.toString() : null;
    } catch {
      return null;
    }
  };

  // Capability confirmation modal state
  const [pendingEnable, setPendingEnable] = useState<PluginSummaryDto | null>(null);
  const capabilityDialogRef = useRef<HTMLDialogElement | null>(null);

  // Uninstall confirmation modal state
  const [pendingUninstall, setPendingUninstall] = useState<PluginSummaryDto | null>(null);
  const uninstallDialogRef = useRef<HTMLDialogElement | null>(null);

  const fetchInspector = async () => {
    try {
      const [list, gov, cfg, updSt, appSet] = await Promise.all([
        ipc.pluginInspector(),
        ipc.memoryGovernorGet(),
        ipc.savePluginsConfigGet(),
        ipc.appUpdateStatus().catch(() => null),
        ipc.appSettingsGet().catch(() => null),
      ]);
      setInspectors(list);
      setGovernor(gov);
      setSaveCfg(cfg);
      if (updSt) setUpdateStatus(updSt);
      if (appSet) {
        setAutoUpdateOfficial(appSet.autoUpdateOfficialPlugins ?? true);
        setPinnedIds(new Set(appSet.pinnedPlugins ?? []));
      }
    } catch {
      // ignore transient errors
    }
  };

  useEffect(() => {
    void fetchInspector();
    for (const p of plugins) {
      if (p.icon && !iconDataCache.has(p.id)) {
        void ipc.pluginIconDataUrl(p.id).then((dataUrl) => {
          if (dataUrl) {
            iconDataCache.set(p.id, dataUrl);
            setIcons((prev) => ({ ...prev, [p.id]: dataUrl }));
          }
        }).catch(() => {});
      }
      if (p.cover && !coverDataCache.has(p.id)) {
        void ipc.pluginAssetDataUrl(p.id, p.cover).then((dataUrl) => {
          if (dataUrl) {
            coverDataCache.set(p.id, dataUrl);
            setCovers((prev) => ({ ...prev, [p.id]: dataUrl }));
          }
        }).catch(() => {});
      }
    }
  }, [plugins]);

  useEffect(() => {
    const dlg = remoteDialogRef.current;
    if (!dlg) return;
    if (remoteModalOpen && !dlg.open) dlg.showModal();
    else if (!remoteModalOpen && dlg.open) dlg.close();
  }, [remoteModalOpen]);

  useEffect(() => {
    if (!selectedId && plugins.length > 0) {
      setSelectedId(plugins[0].id);
    } else if (selectedId && !plugins.some((p) => p.id === selectedId)) {
      setSelectedId(plugins[0]?.id ?? null);
    }
  }, [plugins, selectedId]);

  useEffect(() => {
    const dlg = capabilityDialogRef.current;
    if (!dlg) return;
    if (pendingEnable && !dlg.open) {
      dlg.showModal();
    } else if (!pendingEnable && dlg.open) {
      dlg.close();
    }
  }, [pendingEnable]);

  useEffect(() => {
    const dlg = uninstallDialogRef.current;
    if (!dlg) return;
    if (pendingUninstall && !dlg.open) {
      dlg.showModal();
    } else if (!pendingUninstall && dlg.open) {
      dlg.close();
    }
  }, [pendingUninstall]);

  const filteredPlugins = plugins.filter((p) => {
    const q = search.trim().toLowerCase();
    if (!q) return true;
    return (
      p.id.toLowerCase().includes(q) ||
      p.name.toLowerCase().includes(q) ||
      p.permissions.some((perm) => perm.toLowerCase().includes(q))
    );
  });

  const selectedPlugin = plugins.find((p) => p.id === selectedId) ?? null;
  const selectedInspector = inspectors.find((i) => i.id === selectedId) ?? null;

  const performToggle = async (pluginId: string, enabled: boolean) => {
    setBusyId(pluginId);
    try {
      await ipc.pluginToggle(pluginId, enabled);
      await onRefreshPlugins();
      await fetchInspector();
    } finally {
      setBusyId(null);
    }
  };

  const handleToggleClick = (plugin: PluginSummaryDto) => {
    const nextEnabled = !plugin.enabled;
    if (nextEnabled) {
      const risky = plugin.permissions.filter((p) => HIGH_RISK_PERMISSIONS.has(p));
      if (risky.length > 0) {
        setPendingEnable(plugin);
        return;
      }
    }
    void performToggle(plugin.id, nextEnabled);
  };

  const handleReload = async (pluginId: string) => {
    setBusyId(pluginId);
    try {
      const report = await ipc.pluginReload(pluginId);
      if (report) {
        setLastReloadUs((prev) => ({ ...prev, [pluginId]: report.durationUs }));
      }
      await onRefreshPlugins();
      await fetchInspector();
    } finally {
      setBusyId(null);
    }
  };

  const handleCheckAllUpdates = async () => {
    setCheckingUpdates(true);
    setStatusMsg(null);
    try {
      const [appInfo, plgList, updSt] = await Promise.all([
        ipc.appCheckUpdate().catch((e: unknown) => {
          setStatusMsg(`App update check failed: ${String(e)}`);
          return null;
        }),
        ipc.pluginsCheckOfficialUpdates().catch(() => []),
        ipc.appUpdateStatus().catch(() => null),
      ]);
      if (appInfo) setAppUpdateInfo(appInfo);
      setPluginUpdates(plgList);
      if (updSt) setUpdateStatus(updSt);
      if (appInfo && !appInfo.available && plgList.length === 0) {
        setStatusMsg(
          lang === 'fa' ? 'همه چیز به‌روز است.' : 'App and official plugins are up to date.'
        );
      }
    } finally {
      setCheckingUpdates(false);
    }
  };

  const handleInstallAppUpdate = async () => {
    setApplyingUpdate(true);
    setStatusMsg(null);
    try {
      await ipc.appInstallUpdate();
    } catch (err) {
      setStatusMsg(`Update failed: ${String(err)}`);
      const st = await ipc.appUpdateStatus().catch(() => null);
      if (st) setUpdateStatus(st);
    } finally {
      setApplyingUpdate(false);
    }
  };

  const handleRollbackUpdate = async () => {
    setApplyingUpdate(true);
    try {
      const bak = await ipc.appRollbackUpdate();
      setStatusMsg(
        lang === 'fa'
          ? `بازگشت به نسخه v${bak.version} انجام شد. متاتریدر ۵ را ببندید و باز کنید.`
          : `Rolled back to v${bak.version}. Close and reopen MetaTrader 5.`
      );
      await onRefreshPlugins();
      await fetchInspector();
    } catch (err) {
      setStatusMsg(`Rollback failed: ${String(err)}`);
    } finally {
      setApplyingUpdate(false);
    }
  };

  const handleUpdateOfficialPlugins = async (ids?: string[]) => {
    setApplyingUpdate(true);
    setStatusMsg(null);
    try {
      const updated = await ipc.pluginsUpdateOfficial(ids);
      setStatusMsg(
        updated.length > 0
          ? lang === 'fa'
            ? `${updated.length} پلاگین رسمی به‌روزرسانی شد.`
            : `Updated ${updated.length} official plugin(s).`
          : lang === 'fa'
            ? 'پلاگینی برای آپدیت باقی نمانده است.'
            : 'No eligible plugin updates to apply.'
      );
      setPluginUpdates(await ipc.pluginsCheckOfficialUpdates().catch(() => []));
      await onRefreshPlugins();
      await fetchInspector();
    } catch (err) {
      setStatusMsg(`Plugin update failed: ${String(err)}`);
    } finally {
      setApplyingUpdate(false);
    }
  };

  const handleTogglePin = async (pluginId: string) => {
    const nextPinned = !pinnedIds.has(pluginId);
    try {
      const list = await ipc.pluginSetPinned(pluginId, nextPinned);
      setPinnedIds(new Set(list));
    } catch (err) {
      setStatusMsg(`Pin failed: ${String(err)}`);
    }
  };

  const handleSyncMt5Ea = async () => {
    setApplyingUpdate(true);
    try {
      const res = await ipc.eaSyncBundled();
      setStatusMsg(
        lang === 'fa'
          ? `اکسپرت v${res.appVersion} در ${res.updatedTerminals.length} ترمینال کپی شد؛ متاتریدر ۵ را ببندید و باز کنید.`
          : `Synced MT5 EA v${res.appVersion} into ${res.updatedTerminals.length} terminal(s). Close and reopen MetaTrader 5.`
      );
      await fetchInspector();
    } catch (err) {
      setStatusMsg(`EA sync failed: ${String(err)}`);
    } finally {
      setApplyingUpdate(false);
    }
  };

  const handleInstallFolder = async () => {
    const picked = await ipc.fsPickFolder('Select Plugin Folder');
    if (!picked) return;
    await ipc.pluginInstall(picked.path);
    await onRefreshPlugins();
    await fetchInspector();
  };

  const handleInstallMtdplug = async () => {
    const picked = await ipc.fsPickOpen(
      [{ name: 'MT5TickDesk Plugin (.mtdplug)', extensions: ['mtdplug', 'zip'] }],
      'Install .mtdplug Plugin Package'
    );
    if (!picked) return;
    try {
      const snap = await ipc.pluginInstallMtdplug(picked.path);
      setStatusMsg(`Installed ${snap.name} v${snap.version} (atomic commit clean)`);
      window.setTimeout(() => setStatusMsg(null), 3500);
      await onRefreshPlugins();
      await fetchInspector();
    } catch (err) {
      setStatusMsg(err instanceof Error ? err.message : String(err));
    }
  };

  const handlePreviewRemote = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!remoteUrl.trim()) return;
    setRemoteBusy(true);
    setRemoteErr(null);
    setRemotePreview(null);
    try {
      const prev = await ipc.pluginPreviewRemote(
        remoteUrl.trim(),
        remotePat.trim() || undefined
      );
      setRemotePermsApproved(prev.newPermissions.length === 0);
      setRemotePreview(prev);
    } catch (err) {
      setRemoteErr(err instanceof Error ? err.message : String(err));
    } finally {
      setRemoteBusy(false);
    }
  };

  const handleConfirmRemoteInstall = async () => {
    if (!remotePreview) return;
    if (remotePreview.newPermissions.length > 0 && !remotePermsApproved) {
      setRemoteErr('Please review and approve the new permissions before installing.');
      return;
    }
    setRemoteBusy(true);
    setRemoteErr(null);
    try {
      const snap = await ipc.pluginInstallRemote({
        packageUrl: remotePreview.packageUrl,
        expectedId: remotePreview.descriptor.id,
        expectedSha256: remotePreview.sha256,
        patToken: remotePat.trim() || undefined,
        approvedPermissions: remotePermsApproved ? remotePreview.newPermissions : [],
      });
      setRemoteModalOpen(false);
      setRemoteUrl('');
      setRemotePat('');
      setRemotePreview(null);
      setRemotePermsApproved(false);
      setStatusMsg(`Installed/Updated ${snap.name} v${snap.version}`);
      window.setTimeout(() => setStatusMsg(null), 3500);
      await onRefreshPlugins();
      await fetchInspector();
    } catch (err) {
      setRemoteErr(err instanceof Error ? err.message : String(err));
    } finally {
      setRemoteBusy(false);
    }
  };

  const updateSurfacePolicy = async (
    pluginId: string,
    patch: Partial<PluginSurfacePolicy>
  ) => {
    if (!saveCfg) return;
    const cur: PluginSurfacePolicy = saveCfg.plugins[pluginId] ?? {
      enabled: true,
      mini: true,
      compact: true,
      expanded: true,
      drawer: true,
      settings: true,
      floating: true,
      styleVariant: null,
    };
    const next: SavePluginsConfig = {
      ...saveCfg,
      plugins: { ...saveCfg.plugins, [pluginId]: { ...cur, ...patch } },
    };
    setSaveCfg(next);
    await ipc.savePluginsConfigSet(next);
  };

  const handleConfirmUninstall = async () => {
    if (!pendingUninstall) return;
    const id = pendingUninstall.id;
    setPendingUninstall(null);
    setBusyId(id);
    try {
      await ipc.pluginUninstall(id);
      await onRefreshPlugins();
      await fetchInspector();
    } finally {
      setBusyId(null);
    }
  };

  const heapBytes = selectedInspector?.heapBytes ?? 0;
  const maxBytes = selectedInspector?.maxMemoryBytes ?? 32 * 1024 * 1024;
  const heapRatio = maxBytes > 0 ? Math.min(100, (heapBytes / maxBytes) * 100) : 0;
  const logCutoff = selectedId ? clearedLogTs[selectedId] ?? 0 : 0;
  const visibleLogs = (selectedInspector?.logs ?? []).filter((l) => l.ts_ms > logCutoff);

  return (
    <div className="flex flex-col gap-4 h-full min-h-0">
      {/* Toolbar + Global Memory Governor */}
      <div className="flex flex-wrap items-center justify-between gap-2 shrink-0">
        <div className="flex flex-wrap items-center gap-2.5">
          <input
            type="search"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Search plugins or permissions..."
            aria-label="Search plugins"
            className="h-8 w-56 px-3 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs text-[var(--cr-ink)] focus-visible:outline-none focus-visible:border-[var(--cr-ink)]"
          />
          <span className="text-xs text-[var(--cr-muted)] tabular-nums">
            {plugins.filter((p) => p.enabled).length} enabled / {plugins.length} total
          </span>
          {governor && (
            <span
              title="Adaptive global budget: <750MB Normal, 750-950MB TrimCaches, >=950MB Throttle"
              className={`px-2 py-0.5 rounded-md font-mono text-[10px] font-semibold tabular-nums ${
                governor.pressure === 'Throttle'
                  ? 'bg-[var(--cr-sl-bg)] text-[var(--cr-sl)]'
                  : governor.pressure === 'TrimCaches'
                    ? 'bg-[var(--cr-be-bg)] text-[var(--cr-be)]'
                    : 'bg-[var(--cr-surface-subtle)] text-[var(--cr-ink-secondary)]'
              }`}
            >
              JS {formatBytesMb(governor.totalPluginHeapBytes)} / 1024 MB · {governor.pressure}
            </span>
          )}
        </div>

        <div className="flex items-center gap-1.5 flex-wrap">
          <label className="inline-flex items-center gap-1 h-8 px-2 text-[11px] text-[var(--cr-muted)] cursor-pointer select-none">
            <input
              type="checkbox"
              checked={autoUpdateOfficial}
              onChange={(e) => {
                const v = e.target.checked;
                setAutoUpdateOfficial(v);
                void ipc.appSettingsUpdate({ autoUpdateOfficialPlugins: v }).catch(() => {});
              }}
              className="accent-[var(--cr-primary)]"
            />
            <span>{lang === 'fa' ? 'آپدیت خودکار رسمی' : 'Auto-update official'}</span>
          </label>
          <button
            type="button"
            disabled={checkingUpdates || applyingUpdate}
            onClick={() => void handleCheckAllUpdates()}
            className="inline-flex items-center gap-1.5 h-8 px-2.5 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] bg-[var(--cr-surface)] text-xs font-medium text-[var(--cr-ink)] cursor-pointer disabled:opacity-50"
          >
            <Download size={13} />
            <span>
              {checkingUpdates
                ? lang === 'fa'
                  ? 'در حال بررسی...'
                  : 'Checking...'
                : lang === 'fa'
                  ? 'بررسی آپدیت'
                  : 'Check Updates'}
            </span>
          </button>
          <button
            type="button"
            onClick={() => void handleInstallMtdplug()}
            className="inline-flex items-center gap-1.5 h-8 px-2.5 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] bg-[var(--cr-surface)] text-xs font-medium text-[var(--cr-ink)] cursor-pointer"
          >
            <PackagePlus size={13} />
            <span>Install .mtdplug</span>
          </button>
          <button
            type="button"
            onClick={() => {
              setRemoteErr(null);
              setRemotePreview(null);
              setRemoteModalOpen(true);
            }}
            className="inline-flex items-center gap-1.5 h-8 px-2.5 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] bg-[var(--cr-surface)] text-xs font-medium text-[var(--cr-ink)] cursor-pointer"
          >
            <Github size={13} />
            <span>From GitHub</span>
          </button>
          <button
            type="button"
            onClick={handleInstallFolder}
            className="inline-flex items-center gap-1.5 h-8 px-2.5 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] bg-[var(--cr-surface)] text-xs font-medium text-[var(--cr-ink)] cursor-pointer"
          >
            <FolderPlus size={13} />
            <span>Folder</span>
          </button>
        </div>
      </div>

      {(appUpdateInfo?.available ||
        pluginUpdates.some((u) => !u.pinned) ||
        updateStatus?.eaOutdated ||
        updateStatus?.pendingUpdate?.lastError) && (
        <div className="rounded-xl border border-[var(--cr-border)] bg-gradient-to-r from-[var(--cr-surface)] to-[var(--cr-surface-inset)] shadow-sm px-3.5 py-2.5 flex flex-wrap items-center justify-between gap-2.5 text-xs shrink-0">
          <div className="flex items-start gap-2.5 min-w-0">
            <div className="w-8 h-8 rounded-lg border border-[var(--cr-border-soft)] bg-[var(--cr-surface)] flex items-center justify-center shrink-0">
              <Download size={15} className={updateStatus?.pendingUpdate?.lastError ? 'text-[var(--cr-sl)]' : 'text-[var(--cr-primary)]'} />
            </div>
            <div className="flex flex-col gap-0.5 min-w-0">
            {updateStatus?.pendingUpdate?.lastError && (
              <span className="text-[var(--cr-sl)] font-medium">
                {lang === 'fa'
                  ? `آپدیت ناموفق بود: ${updateStatus.pendingUpdate.lastError}`
                  : `Last update failed: ${updateStatus.pendingUpdate.lastError}`}
              </span>
            )}
            {appUpdateInfo?.available && (
              <span className="text-[var(--cr-ink)] font-medium">
                {lang === 'fa'
                  ? `نسخه جدید برنامه آماده است: v${appUpdateInfo.version}`
                  : `App update available: v${appUpdateInfo.version} (current v${appUpdateInfo.currentVersion})`}
              </span>
            )}
            {pluginUpdates.some((u) => !u.pinned) && (
              <span className="text-[var(--cr-muted)]">
                {lang === 'fa'
                  ? `${pluginUpdates.filter((u) => !u.pinned).length} پلاگین رسمی آپدیت جدید دارند.`
                  : `${pluginUpdates.filter((u) => !u.pinned).length} official plugin update(s) ready.`}
              </span>
            )}
            {updateStatus?.eaOutdated && (
              <span className="text-[var(--cr-be)]">
                {lang === 'fa'
                  ? `اکسپرت متاتریدر قدیمی است (v${updateStatus.eaVersion} → v${updateStatus.currentVersion}).`
                  : `MT5 EA is outdated (v${updateStatus.eaVersion} → v${updateStatus.currentVersion}).`}
              </span>
            )}
            </div>
          </div>
          <div className="flex items-center gap-1.5">
            {appUpdateInfo?.available && (
              <button
                type="button"
                disabled={applyingUpdate}
                onClick={() => void handleInstallAppUpdate()}
                className="h-7 px-2.5 rounded-md bg-[var(--cr-primary)] hover:bg-[var(--cr-primary-hover)] text-[var(--cr-primary-ink)] font-medium cursor-pointer disabled:opacity-50"
              >
                {updateStatus?.pendingUpdate?.lastError
                  ? lang === 'fa'
                    ? 'تلاش دوباره'
                    : 'Retry Update'
                  : lang === 'fa'
                    ? 'به‌روزرسانی برنامه'
                    : 'Update App'}
              </button>
            )}
            {pluginUpdates.some((u) => !u.pinned && !u.requiresApproval) && (
              <button
                type="button"
                disabled={applyingUpdate}
                onClick={() => void handleUpdateOfficialPlugins()}
                className="h-7 px-2.5 rounded-md border border-[var(--cr-border)] bg-[var(--cr-surface)] hover:border-[var(--cr-border-hover)] text-[var(--cr-ink)] font-medium cursor-pointer disabled:opacity-50"
              >
                {lang === 'fa' ? 'آپدیت همه رسمی‌ها' : 'Update All Official'}
              </button>
            )}
            {updateStatus?.eaOutdated && (
              <button
                type="button"
                disabled={applyingUpdate}
                onClick={() => void handleSyncMt5Ea()}
                className="h-7 px-2.5 rounded-md border border-[var(--cr-border)] bg-[var(--cr-surface)] hover:border-[var(--cr-border-hover)] text-[var(--cr-ink)] font-medium cursor-pointer disabled:opacity-50"
              >
                {lang === 'fa' ? 'آپدیت اکسپرت' : 'Sync MT5 EA'}
              </button>
            )}
            {updateStatus?.hasBackup && (
              <button
                type="button"
                disabled={applyingUpdate}
                onClick={() => void handleRollbackUpdate()}
                className="inline-flex items-center gap-1 h-7 px-2 rounded-md border border-[var(--cr-border)] bg-[var(--cr-surface)] hover:border-[var(--cr-border-hover)] text-[var(--cr-muted)] hover:text-[var(--cr-ink)] cursor-pointer disabled:opacity-50"
                title={
                  lang === 'fa'
                    ? `برگشت به نسخه v${updateStatus.latestBackupVersion}`
                    : `Rollback to v${updateStatus.latestBackupVersion}`
                }
              >
                <RotateCcw size={12} />
                <span>{lang === 'fa' ? 'برگشت' : 'Rollback'}</span>
              </button>
            )}
          </div>
        </div>
      )}

      {statusMsg && (
        <div
          className={`px-3 py-1.5 rounded-lg text-xs font-medium shrink-0 ${
            /fail|error|invalid|denied|blocked/i.test(statusMsg)
              ? 'bg-[var(--cr-sl-bg)] text-[var(--cr-sl)]'
              : 'bg-[var(--cr-tp-bg)] text-[var(--cr-tp)]'
          }`}
        >
          {statusMsg}
        </div>
      )}

      {/* Master-Detail Grid */}
      {plugins.length === 0 ? (
        <div className="flex-1 rounded-xl border border-[var(--cr-border)] bg-[var(--cr-surface)] flex flex-col items-center justify-center p-8 text-center">
          <p className="text-sm font-medium text-[var(--cr-ink)] mb-1">
            No plugins installed
          </p>
          <p className="text-xs text-[var(--cr-muted)] max-w-md mb-4">
            CleanReplay is running in pure microkernel mode. Core .ctf replay, 5310 monotonic
            guard, and MT5 60B bridge operate without plugins.
          </p>
          <button
            type="button"
            onClick={handleInstallFolder}
            className="inline-flex items-center gap-1.5 h-8 px-3 rounded-lg bg-[var(--cr-primary)] hover:bg-[var(--cr-primary-hover)] text-[var(--cr-primary-ink)] text-xs font-medium cursor-pointer transition-colors"
          >
            <FolderPlus size={14} />
            <span>Install Plugin Folder</span>
          </button>
        </div>
      ) : (
        <div className="flex-1 min-h-0 grid grid-cols-1 md:grid-cols-12 gap-4">
          {/* Plugin List */}
          <div className="md:col-span-5 rounded-xl border border-[var(--cr-border)] bg-[var(--cr-surface)] overflow-y-auto divide-y divide-[var(--cr-border-soft)]">
            {filteredPlugins.map((plugin) => {
              const isSelected = plugin.id === selectedId;
              const riskyCount = plugin.permissions.filter((p) =>
                HIGH_RISK_PERMISSIONS.has(p)
              ).length;
              return (
                <div
                  key={plugin.id}
                  className={`p-3 flex items-center justify-between gap-2 transition-colors ${
                    isSelected ? 'bg-[var(--cr-surface-inset)]' : 'hover:bg-[var(--cr-surface-inset)]'
                  }`}
                >
                  <button
                    type="button"
                    onClick={() => setSelectedId(plugin.id)}
                    className="flex-1 min-w-0 text-start cursor-pointer flex items-center gap-2.5"
                  >
                    {icons[plugin.id] ? (
                      <div className="w-9 h-9 rounded-xl border border-[var(--cr-border-soft)] bg-[var(--cr-surface)] shadow-xs p-1.5 shrink-0 flex items-center justify-center">
                        <img
                          src={icons[plugin.id]}
                          alt=""
                          className="w-full h-full object-contain"
                        />
                      </div>
                    ) : (
                      <div className="w-9 h-9 rounded-xl border border-[var(--cr-border-soft)] bg-[var(--cr-surface-inset)] shrink-0" />
                    )}
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-1.5">
                        <span className="text-xs font-semibold text-[var(--cr-ink)] truncate">
                          {trPluginMeta(lang, plugin, 'name')}
                        </span>
                        <span className="text-[11px] font-mono text-[var(--cr-muted)] tabular-nums">
                          {plugin.version}
                        </span>
                        {riskyCount > 0 && (
                          <ShieldAlert
                            size={13}
                            className="text-[var(--cr-be)] shrink-0"
                            aria-label={`${riskyCount} elevated capabilities`}
                          />
                        )}
                      </div>
                      <div className="flex items-center gap-2 mt-0.5 text-[11px] text-[var(--cr-muted)]">
                        <span className="font-mono truncate">{plugin.id}</span>
                        <span>·</span>
                        <span
                          className={
                            plugin.state === 'Faulted'
                              ? 'text-[var(--cr-sl)] font-medium'
                              : plugin.state === 'Active'
                                ? 'text-[var(--cr-tp)] font-medium'
                                : ''
                          }
                        >
                          {plugin.cssOnly ? 'CSS-Only' : plugin.state}
                        </span>
                        {pluginUpdates.some((u) => u.id === plugin.id) && (
                          <span className="text-[10px] font-semibold text-[var(--cr-tp)]">
                            ↑ v{pluginUpdates.find((u) => u.id === plugin.id)?.availableVersion}
                          </span>
                        )}
                      </div>
                    </div>
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleTogglePin(plugin.id)}
                    title={
                      pinnedIds.has(plugin.id)
                        ? lang === 'fa'
                          ? 'پین شده (آپدیت خودکار خاموش)'
                          : 'Pinned (skip auto-update)'
                        : lang === 'fa'
                          ? 'پین کردن نسخه فعلی'
                          : 'Pin current version'
                    }
                    className={`p-1 rounded-md cursor-pointer transition-colors ${
                      pinnedIds.has(plugin.id)
                        ? 'text-[var(--cr-primary)] bg-[var(--cr-surface-subtle)]'
                        : 'text-[var(--cr-muted)] hover:text-[var(--cr-ink)]'
                    }`}
                  >
                    <Pin size={12} />
                  </button>

                  <div className="flex items-center gap-1.5 shrink-0">
                    <button
                      type="button"
                      disabled={busyId === plugin.id || !plugin.enabled}
                      onClick={() => void handleReload(plugin.id)}
                      title="Hot Reload"
                      aria-label={`Hot reload ${plugin.name}`}
                      className="h-7 w-7 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] bg-[var(--cr-surface)] text-[var(--cr-ink-secondary)] inline-flex items-center justify-center cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
                    >
                      <RefreshCw size={12} />
                    </button>

                    <label className="inline-flex items-center cursor-pointer">
                      <input
                        type="checkbox"
                        checked={plugin.enabled}
                        disabled={busyId === plugin.id}
                        onChange={() => handleToggleClick(plugin)}
                        aria-label={`Enable ${plugin.name}`}
                        className="h-4 w-4 accent-[var(--cr-primary)] cursor-pointer"
                      />
                    </label>
                  </div>
                </div>
              );
            })}
          </div>

          {/* Live Inspector Detail */}
          <div className="md:col-span-7 rounded-xl border border-[var(--cr-border)] bg-[var(--cr-surface)] p-4 overflow-y-auto flex flex-col gap-4">
            {selectedPlugin ? (
              <>
                    <div className="flex flex-col gap-2.5 pb-3 border-b border-[var(--cr-border-soft)]">
                      {covers[selectedPlugin.id] && (
                        <div className="w-full rounded-xl overflow-hidden border border-[var(--cr-border-soft)] bg-[var(--cr-bg)] flex items-center justify-center">
                          <img
                            src={covers[selectedPlugin.id]}
                            alt={`${selectedPlugin.name} preview`}
                            className="w-full max-h-44 object-contain block"
                          />
                        </div>
                      )}
                      <div className="flex items-start gap-3">
                        {icons[selectedPlugin.id] ? (
                          <img
                            src={icons[selectedPlugin.id]}
                            alt=""
                            className="w-10 h-10 rounded-lg border border-[var(--cr-border-soft)] bg-[var(--cr-surface-inset)] p-1 shrink-0 object-contain"
                          />
                        ) : (
                          <div className="w-10 h-10 rounded-lg border border-[var(--cr-border-soft)] bg-[var(--cr-surface-inset)] shrink-0" />
                        )}
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-2 flex-wrap">
                            <h2 className="text-sm font-semibold text-[var(--cr-ink)]">
                              {trPluginMeta(lang, selectedPlugin, 'name')}
                            </h2>
                            <span className="text-xs font-mono text-[var(--cr-muted)]">
                              v{selectedPlugin.version}
                            </span>
                            {selectedPlugin.license && (
                              <span className="px-1.5 py-0.5 rounded bg-[var(--cr-surface-subtle)] text-[10px] font-mono font-semibold text-[var(--cr-ink-secondary)]">
                                {selectedPlugin.license}
                              </span>
                            )}
                            {lastReloadUs[selectedPlugin.id] !== undefined && (
                              <span className="px-1.5 py-0.5 rounded-md bg-[var(--cr-surface-subtle)] text-[11px] font-mono tabular-nums text-[var(--cr-ink-secondary)]">
                                reloaded {(lastReloadUs[selectedPlugin.id] / 1000).toFixed(1)} ms
                              </span>
                            )}
                          </div>
                          {(selectedPlugin.summary || selectedPlugin.description) && (
                            <p className="text-xs text-[var(--cr-muted)] mt-1">
                              {trPluginMeta(lang, selectedPlugin, 'summary') ||
                                trPluginMeta(lang, selectedPlugin, 'description')}
                            </p>
                          )}
                          {selectedPlugin.usageGuide && (
                            <p className="text-[11px] text-[var(--cr-ink-secondary)] mt-1.5 px-2.5 py-1.5 rounded-lg bg-[var(--cr-surface-inset)] border border-[var(--cr-border-soft)]">
                              <strong>How to use:</strong> {selectedPlugin.usageGuide}
                            </p>
                          )}
                        </div>
                      </div>

                      <div className="flex items-center gap-1.5 flex-wrap">
                        {safeHttpsUrl(selectedPlugin.repository) && (
                          <a
                            href={safeHttpsUrl(selectedPlugin.repository)!}
                            target="_blank"
                            rel="noreferrer"
                            className="inline-flex items-center gap-1 h-7 px-2.5 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] text-xs font-medium text-[var(--cr-ink)]"
                          >
                            <ExternalLink size={12} />
                            <span>GitHub</span>
                          </a>
                        )}
                        {selectedPlugin.enabled &&
                          onOpenPluginSettings &&
                          (() => {
                            const settingsUi = selectedPlugin.contributes.ui.find(
                              (u) => u.slot === 'settings.tabs'
                            );
                            if (!settingsUi) return null;
                            return (
                              <button
                                type="button"
                                onClick={() => onOpenPluginSettings(selectedPlugin.id, settingsUi.id)}
                                className="inline-flex items-center gap-1 h-7 px-2.5 rounded-lg bg-[var(--cr-primary)] hover:bg-[var(--cr-primary-hover)] text-[var(--cr-primary-ink)] text-xs font-medium cursor-pointer"
                              >
                                <span>Open Settings</span>
                                <ArrowRight size={12} />
                              </button>
                            );
                          })()}
                        <button
                          type="button"
                          disabled={busyId === selectedPlugin.id || !selectedPlugin.enabled}
                          onClick={() => void handleReload(selectedPlugin.id)}
                          className="inline-flex items-center gap-1 h-7 px-2.5 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] text-xs font-medium text-[var(--cr-ink)] cursor-pointer disabled:opacity-40"
                        >
                          <RefreshCw size={12} />
                          <span>Reload</span>
                        </button>
                        <button
                          type="button"
                          disabled={busyId === selectedPlugin.id}
                          onClick={() => setPendingUninstall(selectedPlugin)}
                          className="inline-flex items-center gap-1 h-7 px-2.5 rounded-lg border border-[var(--cr-border)] hover:border-[var(--cr-border-hover)] text-xs font-medium text-[var(--cr-sl)] cursor-pointer"
                        >
                          <Trash2 size={12} />
                          <span>Uninstall</span>
                        </button>
                      </div>
                    </div>

                    {/* Per-Save Surface Visibility Matrix */}
                    {saveCfg && (() => {
                      const pol = saveCfg.plugins[selectedPlugin.id] ?? {
                        enabled: selectedPlugin.enabled,
                        mini: true,
                        compact: true,
                        expanded: true,
                        drawer: true,
                        settings: true,
                        floating: true,
                        styleVariant: null,
                      };
                      const surfaces: Array<keyof Pick<PluginSurfacePolicy, 'mini' | 'compact' | 'expanded' | 'drawer' | 'settings' | 'floating'>> = [
                        'mini',
                        'compact',
                        'expanded',
                        'drawer',
                        'settings',
                        'floating',
                      ];
                      return (
                        <div className="p-3 rounded-lg bg-[var(--cr-surface-inset)] border border-[var(--cr-border-soft)] space-y-2">
                          <div className="text-[11px] font-medium text-[var(--cr-muted)]">
                            Per-Save Visibility Matrix
                          </div>
                          <div className="flex flex-wrap gap-3">
                            {surfaces.map((surf) => (
                              <label
                                key={surf}
                                className="inline-flex items-center gap-1.5 text-[11px] text-[var(--cr-ink)] cursor-pointer capitalize"
                              >
                                <input
                                  type="checkbox"
                                  checked={Boolean(pol[surf])}
                                  onChange={(e) =>
                                    void updateSurfacePolicy(selectedPlugin.id, { [surf]: e.target.checked })
                                  }
                                  className="h-3.5 w-3.5 accent-[var(--cr-primary)]"
                                />
                                <span>{surf}</span>
                              </label>
                            ))}
                          </div>
                        </div>
                      );
                    })()}

                {/* QuickJS Heap Meter & Metrics */}
                <div className="grid grid-cols-3 gap-3">
                  <div className="p-3 rounded-lg bg-[var(--cr-surface-inset)] border border-[var(--cr-border-soft)]">
                    <div className="text-[11px] text-[var(--cr-muted)]">QuickJS Heap</div>
                    <div className="text-xs font-mono font-semibold text-[var(--cr-ink)] tabular-nums mt-0.5">
                      {selectedPlugin.cssOnly || selectedPlugin.state === 'Registered'
                        ? '0.0 MB (Lazy)'
                        : `${formatBytesMb(heapBytes)} / ${formatBytesMb(maxBytes)}`}
                    </div>
                    <div className="mt-1.5 h-1.5 w-full rounded-full bg-[var(--cr-border)] overflow-hidden">
                      <div
                        className={`h-full ${
                          heapRatio > 85 ? 'bg-[var(--cr-sl)]' : 'bg-[var(--cr-primary)]'
                        }`}
                        style={{ width: `${heapRatio}%` }}
                      />
                    </div>
                  </div>

                  <div className="p-3 rounded-lg bg-[var(--cr-surface-inset)] border border-[var(--cr-border-soft)]">
                    <div className="text-[11px] text-[var(--cr-muted)]">Hooks & Effects</div>
                    <div className="text-xs font-mono font-semibold text-[var(--cr-ink)] tabular-nums mt-0.5">
                      {selectedInspector?.activeHooks ?? 0} hooks ·{' '}
                      {selectedInspector?.activeEffects ?? 0} effects
                    </div>
                  </div>

                  <div className="p-3 rounded-lg bg-[var(--cr-surface-inset)] border border-[var(--cr-border-soft)]">
                    <div className="text-[11px] text-[var(--cr-muted)]">Last Exec</div>
                    <div className="text-xs font-mono font-semibold text-[var(--cr-ink)] tabular-nums mt-0.5">
                      {selectedInspector?.lastExecUs ?? 0} us
                    </div>
                  </div>
                </div>

                {/* DAG: Provides & Inject */}
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 text-xs">
                  <div>
                    <div className="text-[11px] font-medium text-[var(--cr-muted)] mb-1">
                      Provides Services
                    </div>
                    {selectedPlugin.provides.length === 0 ? (
                      <span className="text-[var(--cr-subtle-ink)]">None</span>
                    ) : (
                      <div className="flex flex-wrap gap-1">
                        {selectedPlugin.provides.map((svc) => (
                          <span
                            key={svc}
                            className="px-2 py-0.5 rounded-md bg-[var(--cr-surface-subtle)] font-mono text-[11px] text-[var(--cr-ink)]"
                          >
                            {svc}
                          </span>
                        ))}
                      </div>
                    )}
                  </div>

                  <div>
                    <div className="text-[11px] font-medium text-[var(--cr-muted)] mb-1">
                      Injected Dependencies (DAG)
                    </div>
                    {(selectedInspector?.injectStatus.length ?? 0) === 0 ? (
                      <span className="text-[var(--cr-subtle-ink)]">None</span>
                    ) : (
                      <div className="flex flex-wrap gap-1">
                        {selectedInspector?.injectStatus.map((inj) => (
                          <span
                            key={inj.spec}
                            className={`px-2 py-0.5 rounded-md font-mono text-[11px] ${
                              inj.satisfied
                                ? 'bg-[var(--cr-tp-bg)] text-[var(--cr-tp)]'
                                : inj.optional
                                  ? 'bg-[var(--cr-surface-subtle)] text-[var(--cr-muted)]'
                                  : 'bg-[var(--cr-sl-bg)] text-[var(--cr-sl)]'
                            }`}
                          >
                            {inj.spec} {inj.provider_id ? `<- ${inj.provider_id}` : ''}
                          </span>
                        ))}
                      </div>
                    )}
                  </div>
                </div>

                {/* Permissions */}
                <div>
                  <div className="text-[11px] font-medium text-[var(--cr-muted)] mb-1.5">
                    Capabilities & Permissions
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {selectedPlugin.permissions.map((perm) => {
                      const risky = HIGH_RISK_PERMISSIONS.has(perm);
                      return (
                        <span
                          key={perm}
                          className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-md font-mono text-[11px] ${
                            risky
                              ? 'bg-[var(--cr-be-bg)] text-[var(--cr-be)]'
                              : 'bg-[var(--cr-surface-subtle)] text-[var(--cr-ink-secondary)]'
                          }`}
                        >
                          {risky && <ShieldAlert size={11} />}
                          {perm}
                        </span>
                      );
                    })}
                  </div>
                </div>

                {/* Last Error Stack Trace */}
                {selectedInspector?.lastError && (
                  <div className="p-3 rounded-lg bg-[var(--cr-sl-bg)] text-[var(--cr-sl)] text-xs font-mono whitespace-pre-wrap break-words">
                    {selectedInspector.lastError}
                  </div>
                )}

                {/* Console Logs */}
                <div className="flex-1 min-h-[120px] flex flex-col">
                  <div className="flex items-center justify-between mb-1.5">
                    <span className="text-[11px] font-medium text-[var(--cr-muted)]">
                      Console Output
                    </span>
                    <button
                      type="button"
                      onClick={() => {
                        const maxTs =
                          selectedInspector?.logs.length
                            ? selectedInspector.logs.reduce(
                                (acc, l) => Math.max(acc, l.ts_ms),
                                0
                              )
                            : 0;
                        setClearedLogTs((prev) => ({
                          ...prev,
                          [selectedPlugin.id]: maxTs,
                        }));
                      }}
                      className="text-[11px] text-[var(--cr-muted)] hover:text-[var(--cr-ink)] cursor-pointer"
                    >
                      Clear Console
                    </button>
                  </div>
                  <div className="flex-1 rounded-lg border border-[var(--cr-border-soft)] bg-[var(--cr-surface-inset)] p-2.5 font-mono text-[11px] text-[var(--cr-ink-secondary)] overflow-y-auto space-y-1">
                    {visibleLogs.length === 0 ? (
                      <div className="text-[var(--cr-subtle-ink)]">No console logs.</div>
                    ) : (
                      visibleLogs.map((log, idx) => (
                        <div key={`${log.ts_ms}-${idx}`} className="flex gap-2">
                          <span className="text-[var(--cr-muted)] tabular-nums shrink-0">
                            [{log.level}]
                          </span>
                          <span className="break-words">{log.message}</span>
                        </div>
                      ))
                    )}
                  </div>
                </div>
              </>
            ) : (
              <div className="text-xs text-[var(--cr-muted)]">
                Select a plugin to inspect capabilities, heap usage, and logs.
              </div>
            )}
          </div>
        </div>
      )}

      {/* GitHub URL / Descriptor Installer Dialog */}
      <dialog
        ref={remoteDialogRef}
        aria-labelledby="remote-install-title"
        onClose={() => setRemoteModalOpen(false)}
        className="m-auto w-full max-w-md rounded-2xl border border-[var(--cr-border)] p-6 shadow-lg"
      >
        <div className="space-y-4">
          <div>
            <h1 id="remote-install-title" className="text-base font-semibold text-[var(--cr-ink)]">
              Install / Update Plugin from GitHub
            </h1>
            <p className="text-xs text-[var(--cr-muted)] mt-1">
              Paste a GitHub repo URL, <span className="font-mono">/tree/branch/subdir</span> link, or <span className="font-mono">mt5tickdesk-plugin.json</span> URL. HTTPS-only, SHA-256 checked, atomic self-cleaning update.
            </p>
          </div>
          <form onSubmit={handlePreviewRemote} className="space-y-3">
            <input
              type="url"
              value={remoteUrl}
              onChange={(e) => {
                setRemoteUrl(e.target.value);
                setRemotePreview(null);
                setRemoteErr(null);
              }}
              placeholder="https://github.com/owner/repo/tree/main/plugin"
              className="w-full h-8 px-3 rounded-lg border border-[var(--cr-border)] text-xs font-mono"
            />
            <input
              type="password"
              value={remotePat}
              onChange={(e) => {
                setRemotePat(e.target.value);
                setRemotePreview(null);
                setRemoteErr(null);
              }}
              placeholder="Optional PAT (private testing only — never saved)"
              className="w-full h-8 px-3 rounded-lg border border-[var(--cr-border)] text-xs"
            />
            {remoteErr && (
              <div className="text-xs text-[var(--cr-sl)] bg-[var(--cr-sl-bg)] p-2 rounded-lg">
                {remoteErr}
              </div>
            )}
            {remotePreview && (
              <div className="p-3 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface-inset)] text-xs space-y-2">
                <div className="font-semibold text-[var(--cr-ink)]">
                  {remotePreview.descriptor.name} v{remotePreview.descriptor.version}
                  {remotePreview.isUpdate && remotePreview.installedVersion
                    ? ` (update from ${remotePreview.installedVersion})`
                    : ''}
                </div>
                <div className="text-[11px] font-mono text-[var(--cr-muted)]">
                  License: {remotePreview.descriptor.license || 'unspecified'} · ID: {remotePreview.descriptor.id}
                </div>
                <div className="text-[10px] font-mono text-[var(--cr-muted)] break-all">
                  SHA-256: {remotePreview.sha256}
                </div>
                <div className="text-[11px] text-[var(--cr-ink-secondary)]">
                  {remotePreview.integrityNote}
                </div>
                {remotePreview.descriptor.description && (
                  <p className="text-[var(--cr-ink-secondary)]">{remotePreview.descriptor.description}</p>
                )}
                {remotePreview.newPermissions.length > 0 && (
                  <div className="p-2 rounded border border-[var(--cr-border)] bg-[var(--cr-surface)] space-y-1.5">
                    <div className="font-semibold text-[11px] text-[var(--cr-ink)]">
                      New permissions requested ({remotePreview.newPermissions.length}):
                    </div>
                    <div className="flex flex-wrap gap-1">
                      {remotePreview.newPermissions.map((perm) => {
                        const isHigh = remotePreview.highRiskPermissions.includes(perm);
                        return (
                          <span
                            key={perm}
                            className={`px-1.5 py-0.5 rounded font-mono text-[10px] font-semibold ${
                              isHigh
                                ? 'bg-[var(--cr-sl-bg)] text-[var(--cr-sl)]'
                                : 'bg-[var(--cr-surface-subtle)] text-[var(--cr-ink-secondary)]'
                            }`}
                          >
                            {perm}{isHigh ? ' (high-risk)' : ''}
                          </span>
                        );
                      })}
                    </div>
                    <label className="flex items-start gap-2 pt-1 text-[11px] text-[var(--cr-ink)] cursor-pointer">
                      <input
                        type="checkbox"
                        checked={remotePermsApproved}
                        onChange={(e) => setRemotePermsApproved(e.target.checked)}
                        className="mt-0.5"
                      />
                      <span>I reviewed and approve these permissions for this plugin.</span>
                    </label>
                  </div>
                )}
              </div>
            )}
            <div className="flex justify-end gap-2 pt-1">
              <button
                type="button"
                onClick={() => setRemoteModalOpen(false)}
                className="h-8 px-3 rounded-lg border border-[var(--cr-border)] text-xs font-medium cursor-pointer"
              >
                Close
              </button>
              {!remotePreview ? (
                <button
                  type="submit"
                  disabled={remoteBusy}
                  className="h-8 px-3 rounded-lg bg-[var(--cr-primary)] text-[var(--cr-primary-ink)] text-xs font-medium cursor-pointer disabled:opacity-50"
                >
                  {remoteBusy ? 'Checking...' : 'Fetch & Inspect'}
                </button>
              ) : (
                <button
                  type="button"
                  disabled={remoteBusy || (remotePreview.newPermissions.length > 0 && !remotePermsApproved)}
                  onClick={() => void handleConfirmRemoteInstall()}
                  className="h-8 px-3 rounded-lg bg-[var(--cr-primary)] text-[var(--cr-primary-ink)] text-xs font-medium cursor-pointer disabled:opacity-50"
                >
                  {remoteBusy ? 'Installing...' : remotePreview.isUpdate ? 'Atomic Update' : 'Install Plugin'}
                </button>
              )}
            </div>
          </form>
        </div>
      </dialog>

      {/* High-Risk Capability Warning Dialog */}
      <dialog
        ref={capabilityDialogRef}
        aria-labelledby="cap-warn-title"
        onClose={() => setPendingEnable(null)}
        className="m-auto w-full max-w-md rounded-2xl border border-[var(--cr-border)] p-6 shadow-lg"
      >
        {pendingEnable && (
          <div>
            <div className="flex items-center gap-2 text-[var(--cr-be)] mb-2">
              <ShieldAlert size={18} />
              <h1 id="cap-warn-title" className="text-base font-semibold text-[var(--cr-ink)]">
                Capability Warning
              </h1>
            </div>
            <p className="text-xs text-[var(--cr-ink-secondary)] mb-3">
              Enabling <strong>{pendingEnable.name}</strong> grants elevated access to:
            </p>
            <ul className="space-y-1.5 mb-5 text-xs font-mono">
              {pendingEnable.permissions
                .filter((p) => HIGH_RISK_PERMISSIONS.has(p))
                .map((p) => (
                  <li
                    key={p}
                    className="px-2.5 py-1.5 rounded-lg bg-[var(--cr-be-bg)] text-[var(--cr-be)]"
                  >
                    {p}
                  </li>
                ))}
            </ul>
            <div className="flex justify-end gap-2">
              <button
                type="button"
                autoFocus
                onClick={() => setPendingEnable(null)}
                className="h-8 px-3 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs font-medium text-[var(--cr-ink)] cursor-pointer"
              >
                Cancel
              </button>
              <button
                type="button"
                onClick={() => {
                  const target = pendingEnable;
                  setPendingEnable(null);
                  void performToggle(target.id, true);
                }}
                className="h-8 px-3 rounded-lg bg-[var(--cr-primary)] text-[var(--cr-primary-ink)] text-xs font-medium cursor-pointer"
              >
                Enable Plugin
              </button>
            </div>
          </div>
        )}
      </dialog>

      {/* Uninstall Confirmation Dialog */}
      <dialog
        ref={uninstallDialogRef}
        aria-labelledby="uninstall-title"
        onClose={() => setPendingUninstall(null)}
        className="m-auto w-full max-w-sm rounded-2xl border border-[var(--cr-border)] p-6 shadow-lg"
      >
        {pendingUninstall && (
          <div>
            <h1 id="uninstall-title" className="text-base font-semibold text-[var(--cr-ink)] mb-1.5">
              Uninstall {pendingUninstall.name}?
            </h1>
            <p className="text-xs text-[var(--cr-muted)] mb-5">
              Removes plugin files from the active plugins directory. Replay data and sessions
              remain untouched.
            </p>
            <div className="flex justify-end gap-2">
              <button
                type="button"
                autoFocus
                onClick={() => setPendingUninstall(null)}
                className="h-8 px-3 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs font-medium text-[var(--cr-ink)] cursor-pointer"
              >
                Keep Plugin
              </button>
              <button
                type="button"
                onClick={() => void handleConfirmUninstall()}
                className="h-8 px-3 rounded-lg bg-[var(--cr-sl)] text-white text-xs font-medium cursor-pointer"
              >
                Uninstall
              </button>
            </div>
          </div>
        )}
      </dialog>
    </div>
  );
};
