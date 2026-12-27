import React, { useEffect, useState } from 'react';
import { ipc } from '../ipc';
import type { JournalToastToken } from '../types';

export const DockToastWindow: React.FC = () => {
  const [tokens, setTokens] = useState<JournalToastToken[]>([]);
  const [visible, setVisible] = useState(false);

  useEffect(() => {
    let hideTimer: number | undefined;
    let clearTimer: number | undefined;
    let unlisten: (() => void) | undefined;
    let disposed = false;

    void ipc
      .listenDockToastShow((payload) => {
        if (hideTimer) window.clearTimeout(hideTimer);
        if (clearTimer) window.clearTimeout(clearTimer);
        const list = Array.isArray(payload.tokens) ? payload.tokens : [];
        if (list.length === 0) return;
        setTokens(list);
        setVisible(true);
        const holdMs = Math.max(800, Math.min(5000, Number(payload.durationMs) || 2000));
        hideTimer = window.setTimeout(() => {
          setVisible(false);
          clearTimer = window.setTimeout(() => {
            setTokens([]);
            void ipc.dockToastHide();
          }, 260);
        }, holdMs);
      })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      });

    return () => {
      disposed = true;
      if (hideTimer) window.clearTimeout(hideTimer);
      if (clearTimer) window.clearTimeout(clearTimer);
      unlisten?.();
    };
  }, []);

  if (tokens.length === 0) {
    return <div className="h-full w-full bg-transparent" />;
  }

  return (
    <div
      role="region"
      aria-label="Trade saved notification"
      className="h-full w-full flex items-start justify-center bg-transparent pointer-events-none select-none overflow-hidden px-1"
    >
      <div
        className={`mt-0.5 max-w-full px-3 py-1.5 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] shadow-md flex items-center gap-2 overflow-hidden transition-all duration-200 ${
          visible ? 'opacity-100 translate-y-0' : 'opacity-0 -translate-y-4'
        }`}
      >
        {tokens.map((tok, i) => (
          <React.Fragment key={`${tok.label}-${i}`}>
            {i > 0 && (
              <span className="text-[var(--cr-subtle-ink)] text-xs shrink-0" aria-hidden="true">
                ·
              </span>
            )}
            <span
              className="text-sm font-bold tracking-tight whitespace-nowrap truncate max-w-[140px]"
              title={tok.label}
              style={{ color: tok.color || 'var(--cr-ink)' }}
            >
              {tok.label}
            </span>
          </React.Fragment>
        ))}
      </div>
    </div>
  );
};
