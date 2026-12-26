import React, { useEffect } from 'react';
import { ipc } from '../../ipc';
import type { PluginSummaryDto, SavePluginsConfig, UiSlot } from '../../types';
import { PluginErrorBoundary } from '../PluginErrorBoundary';
import { DeclarativeSlot } from './DeclarativeSlot';
import { SandboxedIframeSlot } from './SandboxedIframeSlot';

interface SlotHostProps {
  slot: UiSlot;
  plugins: PluginSummaryDto[];
  themeVersion: number;
  lang?: string;
  compact?: boolean;
  surface?: 'mini' | 'expanded' | 'drawer' | 'settings';
  savePluginsCfg?: SavePluginsConfig | null;
  journalCompact?: boolean;
  filterWidget?: (pluginId: string, widgetId: string) => boolean;
  className?: string;
}

export const SlotHost: React.FC<SlotHostProps> = ({
  slot,
  plugins,
  themeVersion,
  lang = 'en',
  compact = false,
  surface,
  savePluginsCfg,
  journalCompact,
  filterWidget,
  className = '',
}) => {
  const contributions = plugins.flatMap((plugin) => {
    if (!plugin.enabled) return [];
    const policy = savePluginsCfg?.plugins?.[plugin.id];
    if (policy && surface) {
      if (!policy.enabled) return [];
      if (surface === 'mini' && !policy.mini) return [];
      if (surface === 'expanded' && !policy.expanded) return [];
      if (surface === 'drawer' && !policy.drawer) return [];
      if (surface === 'settings' && !policy.settings) return [];
    }
    return plugin.contributes.ui
      .filter((u) => u.slot === slot && (!filterWidget || filterWidget(plugin.id, u.id)))
      .map((u) => ({ plugin, contribution: u }));
  });

  // Trigger lazy onSlot activation when enabled plugins expose widgets in this slot
  useEffect(() => {
    for (const { plugin, contribution } of contributions) {
      if (
        plugin.state === 'Registered' &&
        plugin.activation.some((a) => a === `onSlot:${slot}`)
      ) {
        void ipc.pluginRpc({
          pluginId: plugin.id,
          widgetId: contribution.id,
          message: { type: 'slot:mount', slot },
        });
      }
    }
  }, [slot, contributions.map((c) => `${c.plugin.id}:${c.plugin.state}:${c.contribution.id}`).join('|')]);

  if (contributions.length === 0) {
    return null;
  }

  return (
    <div className={`cr-slot-host flex items-center gap-1.5 min-w-0 ${className}`} data-slot={slot}>
      {contributions.map(({ plugin, contribution }) => {
        const key = `${plugin.id}:${contribution.id}`;
        if (contribution.mode === 'iframe' && contribution.entry) {
          return (
            <PluginErrorBoundary key={key} label={plugin.name}>
              <SandboxedIframeSlot
                pluginId={plugin.id}
                widgetId={contribution.id}
                entry={contribution.entry}
                title={contribution.title}
                themeVersion={themeVersion}
                lang={lang}
                plugins={plugins}
                journalCompact={journalCompact}
                className={journalCompact ? 'min-h-0' : 'min-h-[160px]'}
              />
            </PluginErrorBoundary>
          );
        }

        const spec = plugin.widgets[contribution.id];
        if (!spec) {
          return null;
        }
        return (
          <PluginErrorBoundary key={key} label={plugin.name}>
            <DeclarativeSlot
              pluginId={plugin.id}
              widgetId={contribution.id}
              node={spec}
              lang={lang}
              compact={compact}
            />
          </PluginErrorBoundary>
        );
      })}
    </div>
  );
};
