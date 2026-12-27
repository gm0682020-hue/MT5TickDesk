import React, { useEffect, useRef, useState } from 'react';
import type { DeclarativeNode } from '../../types';
import { t, trPlugin } from '../../i18n';
import { ipc } from '../../ipc';

interface DeclarativeInputProps {
  pluginId: string;
  lang: string;
  node: Extract<DeclarativeNode, { kind: 'input' }>;
  compact: boolean;
  onInteract: (payload: Record<string, unknown>) => void;
}

const DeclarativeInput: React.FC<DeclarativeInputProps> = ({
  pluginId,
  lang,
  node,
  compact,
  onInteract,
}) => {
  const [draft, setDraft] = useState(node.value);
  const focusedRef = useRef(false);
  const isLtr =
    node.inputType === 'number' ||
    /^[#0-9:+\-.,\sA-Za-z_]*$/.test(node.value);

  useEffect(() => {
    // Do NOT overwrite the user's in-progress typing (e.g. "0.", "-", "M5, ") while focused!
    if (!focusedRef.current) {
      setDraft(node.value);
    }
  }, [node.value]);

  const commit = (val: string) => {
    onInteract({
      kind: 'input',
      id: node.id,
      action: node.action ?? node.id,
      value: val,
    });
  };

  return (
    <label className="inline-flex items-center gap-1.5 text-xs text-[var(--cr-ink-secondary)] min-w-0">
      {node.label && (
        <span className="font-medium whitespace-nowrap">
          {trPlugin(lang, pluginId, node.label)}
        </span>
      )}
      <input
        type={node.inputType === 'number' ? 'number' : 'text'}
        step={node.inputType === 'number' ? 'any' : undefined}
        dir={isLtr ? 'ltr' : undefined}
        value={draft}
        placeholder={node.placeholder ? trPlugin(lang, pluginId, node.placeholder) : undefined}
        onFocus={() => {
          focusedRef.current = true;
        }}
        onChange={(e) => {
          setDraft(e.target.value);
        }}
        onBlur={(e) => {
          focusedRef.current = false;
          if (e.target.value !== node.value) {
            commit(e.target.value);
          }
        }}
        onKeyDown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            commit(draft);
            (e.currentTarget as HTMLInputElement).blur();
          } else if (e.key === 'Escape') {
            e.preventDefault();
            setDraft(node.value);
            focusedRef.current = false;
            (e.currentTarget as HTMLInputElement).blur();
          }
        }}
        className={`${
          compact ? 'h-7 px-2 text-xs w-24' : 'h-8 px-2.5 text-xs min-w-[84px]'
        } rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-[var(--cr-ink)] font-mono tabular-nums focus-visible:outline-none focus-visible:border-[var(--cr-ink)]`}
      />
    </label>
  );
};

interface DeclarativeSlotProps {
  pluginId: string;
  widgetId: string;
  node: DeclarativeNode;
  lang?: string;
  compact?: boolean;
}

export const DeclarativeSlot: React.FC<DeclarativeSlotProps> = ({
  pluginId,
  widgetId,
  node,
  lang = 'en',
  compact = false,
}) => {
  const [rpcError, setRpcError] = useState<string | null>(null);
  const sendInteraction = (payload: Record<string, unknown>) => {
    setRpcError(null);
    void ipc
      .pluginRpc({
        pluginId,
        widgetId,
        message: payload,
      })
      .catch((err) => {
        setRpcError(err instanceof Error ? err.message : String(err));
      });
  };

  // Collapse empty stacks so plugins returning { kind: "stack", children: [] } leave zero phantom gaps
  if (node.kind === 'stack' && node.children.length === 0) {
    return null;
  }

  return (
    <div className={`cr-declarative-widget flex ${compact ? 'items-center' : 'flex-col items-stretch w-full'} gap-1.5 min-w-0`}>
      <RenderNode
        pluginId={pluginId}
        lang={lang}
        node={node}
        compact={compact}
        onInteract={sendInteraction}
      />
      {rpcError && (
        <span className="text-[10px] text-[var(--cr-sl)] truncate max-w-[260px]" title={rpcError}>
          {rpcError}
        </span>
      )}
    </div>
  );
};

interface RenderNodeProps {
  pluginId: string;
  lang: string;
  node: DeclarativeNode;
  compact: boolean;
  onInteract: (payload: Record<string, unknown>) => void;
}

const RenderNode: React.FC<RenderNodeProps> = ({ pluginId, lang, node, compact, onInteract }) => {
  const tr = (s: string | undefined) => trPlugin(lang, pluginId, s);
  switch (node.kind) {
    case 'badge': {
      const toneClass =
        node.tone === 'positive'
          ? 'text-[var(--cr-tp)] bg-[var(--cr-tp-bg)] border-transparent'
          : node.tone === 'negative'
            ? 'text-[var(--cr-sl)] bg-[var(--cr-sl-bg)] border-transparent'
            : node.tone === 'warning'
              ? 'text-[var(--cr-be)] bg-[var(--cr-be-bg)] border-transparent'
              : 'text-[var(--cr-ink-secondary)] bg-[var(--cr-surface-subtle)] border-[var(--cr-border)]';
      return (
        <span
          title={node.title ? tr(node.title) : tr(node.text)}
          className={`inline-flex items-center px-1.5 py-0.5 rounded-md border text-[10px] font-medium tabular-nums whitespace-nowrap ${
            compact ? 'max-w-[180px] truncate' : ''
          } ${toneClass}`}
        >
          {tr(node.text)}
        </span>
      );
    }

    case 'text': {
      return (
        <span
          title={node.title ? tr(node.title) : undefined}
          className={`text-[11px] ${
            compact ? 'whitespace-nowrap truncate max-w-[200px]' : 'break-words min-w-0 leading-relaxed'
          } ${
            node.muted ? 'text-[var(--cr-muted)]' : 'text-[var(--cr-ink)]'
          } ${node.mono ? 'font-mono tabular-nums' : ''}`}
        >
          {tr(node.text)}
        </span>
      );
    }

    case 'button': {
        const variantClass =
        node.variant === 'primary'
          ? 'bg-[var(--cr-primary)] hover:bg-[var(--cr-primary-hover)] text-[var(--cr-primary-ink)] border-transparent'
          : node.variant === 'ghost'
            ? 'bg-transparent hover:bg-[var(--cr-surface-subtle)] text-[var(--cr-ink-secondary)] border-transparent'
            : 'bg-[var(--cr-surface)] hover:bg-[var(--cr-surface-inset)] text-[var(--cr-ink)] border-[var(--cr-border)] hover:border-[var(--cr-border-hover)]';
      return (
        <button
          type="button"
          title={node.title ? tr(node.title) : tr(node.label)}
          disabled={node.disabled}
          onClick={() =>
            onInteract({
              kind: 'button',
              id: node.id,
              action: node.action ?? node.id,
            })
          }
          className={`inline-flex items-center justify-center ${
            compact ? 'h-7 px-2.5 text-xs max-w-[180px]' : 'h-8 px-2.5 text-xs'
          } rounded-lg border font-medium whitespace-nowrap transition-colors cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed ${variantClass}`}
        >
          <span className={compact ? 'truncate' : ''}>{tr(node.label)}</span>
        </button>
      );
    }

    case 'segmented': {
      return (
        <div
          role="group"
          className="inline-flex items-center bg-[var(--cr-surface-subtle)] p-0.5 rounded-lg"
        >
          {node.options.map((opt) => {
            const active = opt.value === node.value;
            return (
              <button
                key={opt.value}
                type="button"
                aria-pressed={active}
                onClick={() =>
                  onInteract({
                    kind: 'segmented',
                    id: node.id,
                    action: node.action ?? node.id,
                    value: opt.value,
                  })
                }
                className={`${
                  compact ? 'h-6 px-2 text-[11px]' : 'h-7 px-2.5 text-xs'
                } rounded-md font-medium whitespace-nowrap tabular-nums transition-colors cursor-pointer ${
                  active
                    ? 'bg-[var(--cr-surface)] text-[var(--cr-ink)] border border-[var(--cr-border)]'
                    : 'text-[var(--cr-muted)] hover:text-[var(--cr-ink)] border border-transparent'
                }`}
              >
                {tr(opt.label)}
              </button>
            );
          })}
        </div>
      );
    }

    case 'checkbox': {
      return (
        <label className="inline-flex items-center gap-2 text-xs text-[var(--cr-ink)] cursor-pointer select-none">
          <input
            type="checkbox"
            checked={node.checked}
            onChange={(e) =>
              onInteract({
                kind: 'checkbox',
                id: node.id,
                action: node.action ?? node.id,
                checked: e.target.checked,
              })
            }
            className="h-3.5 w-3.5 rounded border-[var(--cr-border)] accent-[var(--cr-primary)] cursor-pointer"
          />
          <span>{tr(node.label)}</span>
        </label>
      );
    }

    case 'input': {
      return (
        <DeclarativeInput
          pluginId={pluginId}
          lang={lang}
          node={node}
          compact={compact}
          onInteract={onInteract}
        />
      );
    }

    case 'select': {
      return (
        <label className="inline-flex items-center gap-1.5 text-xs text-[var(--cr-ink-secondary)]">
          {node.label && <span className="font-medium whitespace-nowrap">{tr(node.label)}</span>}
          <select
            value={node.value}
            onChange={(e) =>
              onInteract({
                kind: 'select',
                id: node.id,
                action: node.action ?? node.id,
                value: e.target.value,
              })
            }
            className={`${
              compact ? 'h-7 px-2 text-xs' : 'h-8 px-2.5 text-xs'
            } rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-[var(--cr-ink)] focus-visible:outline-none focus-visible:border-[var(--cr-ink)] cursor-pointer`}
          >
            {node.options.map((opt) => (
              <option key={opt.value} value={opt.value}>
                {tr(opt.label)}
              </option>
            ))}
          </select>
        </label>
      );
    }

    case 'row-list': {
      if (node.rows.length === 0) {
        return null;
      }
      return (
        <div className="w-full divide-y divide-[var(--cr-border-soft)] border border-[var(--cr-border)] rounded-xl bg-[var(--cr-surface)] overflow-hidden">
          {node.rows.map((row) => (
            <div
              key={row.id}
              className="flex items-center justify-between gap-3 px-3 py-2 text-xs text-[var(--cr-ink)] hover:bg-[var(--cr-surface-inset)] transition-colors"
            >
              <div className="flex items-center gap-3 min-w-0 truncate tabular-nums">
                {row.cells.map((cell, idx) => (
                  <span
                    key={idx}
                    className={
                      idx === 0
                        ? 'font-mono text-[var(--cr-ink)]'
                        : 'text-[var(--cr-ink-secondary)] truncate'
                    }
                  >
                    {tr(cell)}
                  </span>
                ))}
              </div>
              {row.action && (() => {
                const act = row.action.toLowerCase();
                const isDestructive = act.includes('remove') || act.includes('delete');
                const btnLabel = row.actionLabel
                  ? tr(row.actionLabel)
                  : isDestructive
                    ? t(lang, 'remove')
                    : t(lang, 'open');
                return (
                  <button
                    type="button"
                    onClick={() =>
                      onInteract({
                        kind: 'row-list',
                        id: node.id ?? 'row-list',
                        action: row.action,
                        rowId: row.id,
                      })
                    }
                    className={`px-2 py-1 rounded-md border border-[var(--cr-border)] bg-[var(--cr-surface)] text-[11px] font-medium hover:border-[var(--cr-border-hover)] cursor-pointer shrink-0 ${
                      isDestructive ? 'text-[var(--cr-sl)]' : 'text-[var(--cr-ink)]'
                    }`}
                  >
                    {btnLabel}
                  </button>
                );
              })()}
            </div>
          ))}
        </div>
      );
    }

    case 'stack': {
      if (node.children.length === 0) {
        return null;
      }
      const isCol = node.direction === 'column';
      const gapPx = typeof node.gap === 'number' ? node.gap : 6;
      return (
        <div
          className={`flex ${isCol ? 'flex-col items-stretch w-full' : 'flex-row items-center flex-wrap'}`}
          style={{ gap: `${gapPx}px` }}
        >
          {node.children.map((child, idx) => (
            <RenderNode
              key={child.id ?? `${child.kind}-${idx}`}
              pluginId={pluginId}
              lang={lang}
              node={child}
              compact={compact}
              onInteract={onInteract}
            />
          ))}
        </div>
      );
    }

    default: {
      return null;
    }
  }
};
