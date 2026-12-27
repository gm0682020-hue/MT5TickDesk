import React, { useEffect, useMemo, useRef, useState } from 'react';
import { getPluginStrings, resolveLocaleDir } from '../../i18n';
import { ipc, isTauriRuntime } from '../../ipc';
import { readCurrentCrThemeVars } from '../../theme';
import type { PluginSummaryDto } from '../../types';

const STRICT_IFRAME_CSP =
  "default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'none';";

function buildPluginIframeUrl(pluginId: string, entry: string): string {
  const cleanEntry = entry.replace(/^\/+/, '');
  const isWindows =
    typeof navigator !== 'undefined' && /windows/i.test(navigator.userAgent);
  const base = isWindows ? 'http://crplugin.localhost' : 'crplugin://localhost';
  return `${base}/${encodeURIComponent(pluginId)}/${cleanEntry}`;
}

interface SandboxedIframeSlotProps {
  pluginId: string;
  widgetId: string;
  entry: string;
  title: string;
  themeVersion: number;
  lang?: string;
  plugins?: PluginSummaryDto[];
  journalCompact?: boolean;
  className?: string;
}

function injectCspAndTheme(rawHtml: string, tokens: Record<string, string>): string {
  const cspMeta = `<meta http-equiv="Content-Security-Policy" content="${STRICT_IFRAME_CSP}" />`;
  const varLines = Object.entries(tokens)
    .map(([k, v]) => `  ${k}: ${v};`)
    .join('\n');
  const themeStyle = `<style id="cr-host-tokens">\n:root {\n${varLines}\n}\n</style>`;
  const injection = `${cspMeta}\n${themeStyle}`;

  if (/<head[^>]*>/i.test(rawHtml)) {
    return rawHtml.replace(/<head([^>]*)>/i, `<head$1>\n${injection}`);
  }
  if (/<html[^>]*>/i.test(rawHtml)) {
    return rawHtml.replace(/<html([^>]*)>/i, `<html$1>\n<head>${injection}</head>`);
  }
  return `<!doctype html><html lang="en"><head>${injection}</head><body>${rawHtml}</body></html>`;
}

export const SandboxedIframeSlot: React.FC<SandboxedIframeSlotProps> = ({
  pluginId,
  widgetId,
  entry,
  title,
  themeVersion,
  lang = 'en',
  plugins,
  journalCompact,
  className = '',
}) => {
  const iframeRef = useRef<HTMLIFrameElement | null>(null);
  const [rawHtml, setRawHtml] = useState<string | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const useCustomScheme = isTauriRuntime();
  const pluginUrl = useMemo(
    () => (useCustomScheme ? buildPluginIframeUrl(pluginId, entry) : null),
    [useCustomScheme, pluginId, entry]
  );

  useEffect(() => {
    if (useCustomScheme) {
      setLoadError(null);
      return;
    }
    let cancelled = false;
    setLoadError(null);
    ipc
      .pluginIframeAsset(pluginId, entry)
      .then((html) => {
        if (!cancelled) setRawHtml(html);
      })
      .catch((err) => {
        if (!cancelled) setLoadError(err instanceof Error ? err.message : String(err));
      });
    return () => {
      cancelled = true;
    };
  }, [useCustomScheme, pluginId, entry]);

  const srcDoc = useMemo(() => {
    if (useCustomScheme || rawHtml === null) return undefined;
    return injectCspAndTheme(rawHtml, readCurrentCrThemeVars());
  }, [useCustomScheme, rawHtml]);

  const i18nSig = useMemo(
    () => `${lang}|${resolveLocaleDir(lang, plugins)}|${JSON.stringify(getPluginStrings(lang, pluginId))}`,
    [lang, plugins, pluginId]
  );
  const lastPushSigRef = useRef<string>('');

  // Push live --cr-* tokens + active i18n bundle ONLY when values actually change (prevents 15Hz postMessage spam!)
  useEffect(() => {
    const win = iframeRef.current?.contentWindow;
    if (!win) return;
    const sig = `${themeVersion}|${Boolean(srcDoc)}|${i18nSig}|${String(journalCompact)}`;
    if (lastPushSigRef.current === sig) return;
    lastPushSigRef.current = sig;
    win.postMessage(
      {
        type: 'cr:theme',
        tokens: readCurrentCrThemeVars(),
      },
      '*'
    );
    win.postMessage(
      {
        type: 'cr:i18n',
        lang,
        dir: resolveLocaleDir(lang, plugins),
        strings: getPluginStrings(lang, pluginId),
      },
      '*'
    );
    if (journalCompact !== undefined) {
      win.postMessage({ type: 'cr:journalMode', compact: journalCompact }, '*');
    }
  }, [themeVersion, srcDoc, i18nSig, lang, plugins, pluginId, journalCompact]);

  // Forward plugin:iframe_msg -> iframe.contentWindow.postMessage (single `ready` fired inside onLoad!)
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void ipc
      .listenIframeMsg((evt) => {
        if (evt.pluginId !== pluginId || evt.widgetId !== widgetId) return;
        const win = iframeRef.current?.contentWindow;
        if (win) {
          win.postMessage(evt.message, '*');
        }
      })
      .then((fn) => {
        if (cancelled) {
          fn();
          return;
        }
        unlisten = fn;
      });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [pluginId, widgetId]);

  // Forward iframe -> host postMessage straight to plugin_rpc (intercepting focus & resize reports)
  useEffect(() => {
    let iframeFocused = false;
    const onWindowMessage = (event: MessageEvent) => {
      if (!iframeRef.current || event.source !== iframeRef.current.contentWindow) {
        return;
      }
      if (event.data === undefined || event.data === null) return;
      if (typeof event.data === 'object' && (event.data as { type?: string }).type === 'cr:focus') {
        iframeFocused = Boolean((event.data as { focused?: boolean }).focused);
        void ipc.inputFocusSet(iframeFocused);
        return;
      }
      if (typeof event.data === 'object' && (event.data as { type?: string }).type === 'cr:hotkey') {
        const hk = event.data as { key?: string; ctrl?: boolean; shift?: boolean; alt?: boolean };
        if (hk.key) {
          void ipc.hotkeyDispatchLocal(hk.key, Boolean(hk.ctrl), Boolean(hk.shift), Boolean(hk.alt));
        }
        return;
      }
      void ipc.pluginRpc({
        pluginId,
        widgetId,
        message: event.data,
      });
    };
    window.addEventListener('message', onWindowMessage);
    return () => {
      window.removeEventListener('message', onWindowMessage);
      if (iframeFocused) {
        void ipc.inputFocusSet(false);
      }
    };
  }, [pluginId, widgetId]);

  if (loadError) {
    return (
      <div className="p-3 rounded-xl border border-[var(--cr-border)] bg-[var(--cr-surface)] text-xs text-[var(--cr-sl)]">
        Failed to load widget "{title}": {loadError}
      </div>
    );
  }

  if (!useCustomScheme && srcDoc === undefined) {
    return (
      <div className="p-3 text-xs text-[var(--cr-muted)]">
        Loading {title}...
      </div>
    );
  }

  return (
    <iframe
      ref={iframeRef}
      title={`${pluginId}:${title}`}
      sandbox="allow-scripts"
      src={pluginUrl ?? undefined}
      srcDoc={pluginUrl ? undefined : srcDoc}
      onLoad={() => {
        const win = iframeRef.current?.contentWindow;
        if (win) {
          win.postMessage({ type: 'cr:theme', tokens: readCurrentCrThemeVars() }, '*');
          win.postMessage(
            {
              type: 'cr:i18n',
              lang,
              dir: resolveLocaleDir(lang, plugins),
              strings: getPluginStrings(lang, pluginId),
            },
            '*'
          );
          if (journalCompact !== undefined) {
            win.postMessage({ type: 'cr:journalMode', compact: journalCompact }, '*');
          }
        }
        void ipc.pluginRpc({
          pluginId,
          widgetId,
          message: { type: 'ready' },
        });
      }}
      className={`w-full h-full border-0 bg-transparent ${className}`}
    />
  );
};
