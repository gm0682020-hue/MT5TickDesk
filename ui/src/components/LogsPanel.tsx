import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { Archive, ChevronDown, ChevronRight, Copy, FolderOpen, RefreshCw, Trash2 } from 'lucide-react';
import { resolveLocaleDir, t } from '../i18n';
import { ipc } from '../ipc';
import type { TraceSpan } from '../types';

const LEVELS = ['ALL', 'TRACE', 'DEBUG', 'INFO', 'WARN', 'ERROR'] as const;
const SOURCES = ['all', 'replay', 'bridge', 'mt5', 'tz', 'plugin', 'plugin_pkg', 'hotkey', 'workspace', 'window', 'trace', 'ui', 'app'] as const;

interface LogsPanelProps {
  lang?: string;
  dir?: 'ltr' | 'rtl';
}

export const LogsPanel: React.FC<LogsPanelProps> = ({ lang = 'en', dir: dirProp }) => {
  const dir: 'ltr' | 'rtl' = dirProp ?? resolveLocaleDir(lang);
  const [spans, setSpans] = useState<TraceSpan[]>([]);
  const [level, setLevel] = useState<string>('ALL');
  const [source, setSource] = useState<string>('all');
  const [pluginFilter, setPluginFilter] = useState<string>('');
  const [query, setQuery] = useState('');
  const [autoRefresh, setAutoRefresh] = useState(true);
  const [fullTrace, setFullTrace] = useState(false);
  const [includeTradesInZip, setIncludeTradesInZip] = useState(false);
  const [expandedTraces, setExpandedTraces] = useState<Record<string, boolean>>({});
  const [viewMode, setViewMode] = useState<'tree' | 'flat'>('tree');
  const [copied, setCopied] = useState(false);
  const [zipMsg, setZipMsg] = useState<string | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const list = await ipc.logsList({
        limit: 800,
        ...(level === 'ALL' ? {} : { level }),
        ...(source === 'all' ? {} : { source }),
        ...(pluginFilter.trim() ? { pluginId: pluginFilter.trim() } : {}),
        ...(query.trim() ? { query: query.trim() } : {}),
      });
      setSpans(list);
      setLoadError(null);
    } catch (err) {
      setLoadError(err instanceof Error ? err.message : String(err));
    }
  }, [level, source, pluginFilter, query]);

  useEffect(() => {
    void ipc.traceGetFullMode().then(setFullTrace).catch(() => {});
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    if (!autoRefresh) return;
    const id = window.setInterval(() => {
      void load();
    }, 1500);
    return () => window.clearInterval(id);
  }, [autoRefresh, load]);

  const handleToggleFullTrace = async (next: boolean) => {
    const val = await ipc.traceSetFullMode(next);
    setFullTrace(val);
  };

  const handleCopy = async () => {
    try {
      const text = await ipc.logsExportText();
      await navigator.clipboard.writeText(text);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      // ignore
    }
  };

  const handleExportZip = async () => {
    try {
      const saved = await ipc.traceExportDiagnosticZip(includeTradesInZip);
      if (saved) {
        setZipMsg(`Exported ${saved.split(/[\\/]/).pop()}`);
        window.setTimeout(() => setZipMsg(null), 3500);
      }
    } catch (err) {
      setZipMsg(err instanceof Error ? err.message : String(err));
      window.setTimeout(() => setZipMsg(null), 4000);
    }
  };

  const grouped = useMemo(() => {
    const map = new Map<string, TraceSpan[]>();
    for (const s of spans) {
      const list = map.get(s.traceId) ?? [];
      list.push(s);
      map.set(s.traceId, list);
    }
    const groups = Array.from(map.entries()).map(([traceId, items]) => {
      items.sort((a, b) => a.seq - b.seq);
      const hasErr = items.some((i) => i.level === 'ERROR');
      const hasWarn = items.some((i) => i.level === 'WARN');
      const maxDur = items.reduce((acc, i) => Math.max(acc, i.durationUs ?? 0), 0);
      const lastTs = items[items.length - 1]?.tsUtc ?? '';
      return { traceId, items, hasErr, hasWarn, maxDur, lastTs, root: items[0] };
    });
    groups.sort((a, b) => b.lastTs.localeCompare(a.lastTs));
    return groups;
  }, [spans]);

  const levelTone = (lvl: string) => {
    if (lvl === 'ERROR') return 'text-[var(--cr-sl)] bg-[var(--cr-sl-bg)]';
    if (lvl === 'WARN') return 'text-[var(--cr-be)] bg-[var(--cr-be-bg)]';
    if (lvl === 'TRACE' || lvl === 'DEBUG') return 'text-[var(--cr-muted)] bg-[var(--cr-surface-inset)]';
    return 'text-[var(--cr-ink-secondary)] bg-[var(--cr-surface-subtle)]';
  };

  return (
    <div className="h-full min-h-0 flex flex-col gap-3">
      {/* Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-2 shrink-0">
        <div className="flex flex-wrap items-center gap-2">
          <input
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search event, traceId, error..."
            aria-label="Filter event trace spans"
            className="h-8 w-52 px-2.5 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs text-[var(--cr-ink)]"
          />

          <input
            type="text"
            value={pluginFilter}
            onChange={(e) => setPluginFilter(e.target.value)}
            placeholder="Plugin id..."
            aria-label="Filter by plugin id"
            className="h-8 w-28 px-2.5 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs font-mono text-[var(--cr-ink)]"
          />

          <select
            value={level}
            onChange={(e) => setLevel(e.target.value)}
            aria-label="Trace severity filter"
            className="h-8 px-2 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs text-[var(--cr-ink)] cursor-pointer"
          >
            {LEVELS.map((l) => (
              <option key={l} value={l}>
                {l === 'ALL' ? t(lang, 'allLevels') : l}
              </option>
            ))}
          </select>

          <select
            value={source}
            onChange={(e) => setSource(e.target.value)}
            aria-label="Trace source filter"
            className="h-8 px-2 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs text-[var(--cr-ink)] cursor-pointer"
          >
            {SOURCES.map((s) => (
              <option key={s} value={s}>
                {s === 'all' ? t(lang, 'allSources') : s.toUpperCase()}
              </option>
            ))}
          </select>

          <div className="inline-flex bg-[var(--cr-surface-subtle)] p-0.5 rounded-lg">
            <button
              type="button"
              onClick={() => setViewMode('tree')}
              className={`h-7 px-2 rounded text-[11px] font-medium cursor-pointer ${
                viewMode === 'tree'
                  ? 'bg-[var(--cr-surface)] text-[var(--cr-ink)] border border-[var(--cr-border)]'
                  : 'text-[var(--cr-muted)]'
              }`}
            >
              {t(lang, 'traceTree')}
            </button>
            <button
              type="button"
              onClick={() => setViewMode('flat')}
              className={`h-7 px-2 rounded text-[11px] font-medium cursor-pointer ${
                viewMode === 'flat'
                  ? 'bg-[var(--cr-surface)] text-[var(--cr-ink)] border border-[var(--cr-border)]'
                  : 'text-[var(--cr-muted)]'
              }`}
            >
              {t(lang, 'timeline')}
            </button>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={() => void load()}
            className="inline-flex items-center gap-1 h-8 px-2.5 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs font-medium text-[var(--cr-ink)] cursor-pointer"
          >
            <RefreshCw size={12} />
            <span>{t(lang, 'refresh')}</span>
          </button>
          <button
            type="button"
            onClick={() => void ipc.logsOpenDir()}
            className="inline-flex items-center gap-1 h-8 px-2.5 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs font-medium text-[var(--cr-ink)] cursor-pointer"
          >
            <FolderOpen size={12} />
            <span>{t(lang, 'tracesDir')}</span>
          </button>
          <button
            type="button"
            onClick={() => void handleCopy()}
            className="inline-flex items-center gap-1 h-8 px-2.5 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs font-medium text-[var(--cr-ink)] cursor-pointer"
          >
            <Copy size={12} />
            <span>{copied ? t(lang, 'copied') : 'JSONL'}</span>
          </button>
          <button
            type="button"
            onClick={() => void handleExportZip()}
            className="inline-flex items-center gap-1 h-8 px-2.5 rounded-lg bg-[var(--cr-primary)] hover:bg-[var(--cr-primary-hover)] text-[var(--cr-primary-ink)] text-xs font-medium cursor-pointer"
          >
            <Archive size={12} />
            <span>{t(lang, 'diagnosticZip')}</span>
          </button>
          <button
            type="button"
            onClick={() => void ipc.logsClear().then(load)}
            className="inline-flex items-center gap-1 h-8 px-2.5 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs font-medium text-[var(--cr-sl)] cursor-pointer"
          >
            <Trash2 size={12} />
            <span>{t(lang, 'clear')}</span>
          </button>
        </div>
      </div>

      {/* Controls Strip */}
      <div className="flex flex-wrap items-center justify-between gap-3 px-3 py-2 rounded-lg bg-[var(--cr-surface-inset)] border border-[var(--cr-border-soft)] text-[11px] shrink-0">
        <div className="flex flex-wrap items-center gap-4">
          <label className="inline-flex items-center gap-1.5 text-[var(--cr-ink-secondary)] cursor-pointer select-none">
            <input
              type="checkbox"
              checked={autoRefresh}
              onChange={(e) => setAutoRefresh(e.target.checked)}
              className="h-3.5 w-3.5 accent-[var(--cr-primary)]"
            />
            <span>{t(lang, 'liveStream')}</span>
          </label>
          <label className="inline-flex items-center gap-1.5 text-[var(--cr-ink-secondary)] cursor-pointer select-none">
            <input
              type="checkbox"
              checked={fullTrace}
              onChange={(e) => void handleToggleFullTrace(e.target.checked)}
              className="h-3.5 w-3.5 accent-[var(--cr-primary)]"
            />
            <span>{t(lang, 'recordFullTrace')}</span>
          </label>
          <label className="inline-flex items-center gap-1.5 text-[var(--cr-muted)] cursor-pointer select-none">
            <input
              type="checkbox"
              checked={includeTradesInZip}
              onChange={(e) => setIncludeTradesInZip(e.target.checked)}
              className="h-3.5 w-3.5 accent-[var(--cr-primary)]"
            />
            <span>{t(lang, 'includeTradesInZip')}</span>
          </label>
        </div>
        <span className="font-mono text-[var(--cr-muted)] tabular-nums">
          {loadError
            ? `Trace error: ${loadError}`
            : zipMsg ?? `${spans.length} spans · ${grouped.length} traces (tokens & paths redacted)`}
        </span>
      </div>

      {/* Waterfall / Tree View — technical logs always flow LTR to preserve timestamps, paths, and JSON */}
      <div dir="ltr" className="flex-1 min-h-0 rounded-xl border border-[var(--cr-border)] bg-[var(--cr-surface)] overflow-y-auto font-mono text-[11px] divide-y divide-[var(--cr-border-soft)] text-start">
        {spans.length === 0 ? (
          <div dir={dir} className="p-8 text-center font-sans text-xs text-[var(--cr-muted)]">
            {t(lang, 'noTraceMatch')}
          </div>
        ) : viewMode === 'tree' ? (
          grouped.map((g) => {
            const isOpen = expandedTraces[g.traceId] ?? g.hasErr;
            return (
              <div key={g.traceId} className="bg-[var(--cr-surface)]">
                <button
                  type="button"
                  onClick={() =>
                    setExpandedTraces((prev) => ({ ...prev, [g.traceId]: !isOpen }))
                  }
                  className="w-full px-3 py-1.5 flex items-center justify-between gap-2 hover:bg-[var(--cr-surface-inset)] text-start cursor-pointer"
                >
                  <div className="flex items-center gap-2 min-w-0">
                    {isOpen ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
                    <span className="text-[var(--cr-muted)] tabular-nums shrink-0">
                      {g.lastTs.slice(11) || '--:--:--'}
                    </span>
                    <span
                      className={`px-1.5 py-0 rounded text-[10px] font-semibold uppercase shrink-0 ${levelTone(
                        g.hasErr ? 'ERROR' : g.hasWarn ? 'WARN' : g.root?.level ?? 'INFO'
                      )}`}
                    >
                      {g.hasErr ? 'ERROR' : g.hasWarn ? 'WARN' : g.root?.level ?? 'INFO'}
                    </span>
                    <span className="font-semibold text-[var(--cr-ink)] truncate">
                      {g.root?.event ?? g.traceId}
                    </span>
                    <span className="text-[10px] text-[var(--cr-muted)] truncate">
                      ({g.traceId})
                    </span>
                  </div>
                  <div className="flex items-center gap-2 shrink-0 text-[10px] text-[var(--cr-muted)] tabular-nums">
                    {g.maxDur > 0 && <span>{g.maxDur}us</span>}
                    <span>{g.items.length} span{g.items.length === 1 ? '' : 's'}</span>
                  </div>
                </button>
                {isOpen && (
                  <div className="border-t border-[var(--cr-border-soft)] bg-[var(--cr-surface-inset)] divide-y divide-[var(--cr-border-soft)]">
                    {g.items.map((s) => (
                      <div key={s.spanId} className="ps-8 pe-3 py-1 flex items-start gap-2">
                        <span
                          className={`px-1 rounded text-[10px] font-semibold uppercase shrink-0 ${levelTone(
                            s.level
                          )}`}
                        >
                          {s.level}
                        </span>
                        <span className="text-[var(--cr-ink-secondary)] font-semibold uppercase text-[10px] w-16 shrink-0 truncate">
                          {s.pluginId || s.source}
                        </span>
                        <span className="text-[var(--cr-ink)] font-medium shrink-0">
                          {s.event}
                        </span>
                        {s.durationUs ? (
                          <span className="text-[10px] text-[var(--cr-muted)] tabular-nums shrink-0">
                            {s.durationUs}us
                          </span>
                        ) : null}
                        <span className="text-[var(--cr-muted)] break-words min-w-0 flex-1">
                          {s.error ? (
                            <span className="text-[var(--cr-sl)]">{s.error}</span>
                          ) : s.payloadRedacted ? (
                            JSON.stringify(s.payloadRedacted)
                          ) : null}
                        </span>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            );
          })
        ) : (
          spans
            .slice()
            .reverse()
            .map((s) => (
              <div
                key={s.spanId}
                className="px-3 py-1.5 flex items-start gap-2 hover:bg-[var(--cr-surface-inset)]"
              >
                <span className="text-[var(--cr-muted)] tabular-nums shrink-0">
                  {s.tsUtc.slice(11) || '--:--:--'}
                </span>
                <span
                  className={`px-1.5 rounded text-[10px] font-semibold uppercase shrink-0 ${levelTone(
                    s.level
                  )}`}
                >
                  {s.level}
                </span>
                <span className="text-[var(--cr-ink-secondary)] font-semibold uppercase text-[10px] w-16 shrink-0 truncate">
                  {s.pluginId || s.source}
                </span>
                <span className="text-[var(--cr-ink)] font-medium shrink-0">{s.event}</span>
                <span className="text-[var(--cr-muted)] break-words min-w-0 flex-1">
                  {s.error ? (
                    <span className="text-[var(--cr-sl)]">{s.error}</span>
                  ) : s.payloadRedacted ? (
                    JSON.stringify(s.payloadRedacted)
                  ) : null}
                </span>
              </div>
            ))
        )}
      </div>
    </div>
  );
};
