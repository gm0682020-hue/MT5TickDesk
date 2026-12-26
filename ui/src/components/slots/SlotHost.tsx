import React, { useEffect } from 'react';
import { ipc } from '../../ipc';
import type { PluginSummaryDto, UiSlot } from '../../types';
import { DeclarativeSlot } from './DeclarativeSlot';
import { SandboxedIframeSlot } from './SandboxedIframeSlot';

interface SlotHostProps {
  slot: UiSlot;
  plugins: PluginSummaryDto[];
  themeVersion: number;
  compact?: boolean;
  filterWidget?: (pluginId: string, widgetId: string) => boolean;
  className?: string;
}

export const SlotHost: React.FC<SlotHostProps> = ({
  slot,
  plugins,
  themeVersion,
  compact = false,
  filterWidget,
  className = '',
}) => {
  const contributions = plugins.flatMap((plugin) => {
    if (!plugin.enabled) return [];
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
            <SandboxedIframeSlot
              key={key}
              pluginId={plugin.id}
              widgetId={contribution.id}
              entry={contribution.entry}
              title={contribution.title}
              themeVersion={themeVersion}
              className="min-h-[160px]"
            />
          );
        }

        const spec = plugin.widgets[contribution.id];
        if (!spec) {
          return null;
        }
        return (
          <DeclarativeSlot
            key={key}
            pluginId={plugin.id}
            widgetId={contribution.id}
            node={spec}
            compact={compact}
          />
        );
      })}
    </div>
  );
};
