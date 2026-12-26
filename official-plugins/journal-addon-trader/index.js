/**
 * journal-addon-trader — Add-on extending `quick-journal` via `extends: ["quick-journal"]`
 *
 * - Distinguishes `origin`: "manual" | "simulated" | "hybrid"
 * - Provides `Show Setup Tagging on Chart` toggle (default ON; when OFF, users tag inside Journal)
 * - Supplies 3-way export buckets (`manualTrades`, `simulatedTrades`, `masterTrades`) via `export.collect`
 */
export default function apply(ctx) {
  let showSetupOnChart = ctx.storage.get("showSetupOnChart") !== false;
  let exportBucket = ctx.storage.get("exportBucket") || "master"; // "master" | "manual" | "simulated"

  const persist = () => {
    ctx.storage.set("showSetupOnChart", showSetupOnChart);
    ctx.storage.set("exportBucket", exportBucket);
    const trader = ctx.inject("trader@1?");
    if (trader && typeof trader.setShowSetupOnChart === "function") {
      try {
        trader.setShowSetupOnChart(showSetupOnChart);
      } catch (_) {}
    }
  };

  const renderUi = () => {
    ctx.ui.render("addon-settings", {
      kind: "stack",
      direction: "column",
      gap: 10,
      children: [
        {
          kind: "text",
          text: "Extends quick-journal without patching its code. Separates manual entries, simulated trades, and hybrid entries (simulated trades manually tagged/edited).",
          muted: true
        },
        {
          kind: "checkbox",
          id: "jat-setup-chart",
          label: "Show Setup Tagging on Chart (disable to require tagging inside Journal popup)",
          checked: showSetupOnChart,
          action: "toggle-setup-chart"
        },
        {
          kind: "select",
          id: "jat-bucket",
          label: "Default Export Scope",
          value: exportBucket,
          options: [
            { value: "master", label: "Master Journal (Manual + Simulated + Hybrid)" },
            { value: "manual", label: "Manual Journal Only" },
            { value: "simulated", label: "Simulated / Trade Journal Only" }
          ],
          action: "set-bucket"
        }
      ]
    });

    ctx.ui.render("addon-export", {
      kind: "text",
      text: `3-Way Export scope: ${exportBucket.toUpperCase()}`,
      muted: true
    });
  };

  ctx.filter("export.collect", (payload) => {
    const manualList = Array.isArray(payload.trades)
      ? payload.trades.map((t) => ({ ...t, origin: t.origin || "manual" }))
      : [];
    const trader = ctx.inject("trader@1?");
    const simClosed =
      trader && typeof trader.getState === "function"
        ? (trader.getState().closedTrades || []).map((st, idx) => {
            const net = typeof st.netDiff === "number" ? st.netDiff : st.priceDiff - (st.commission || 0);
            const tSec = Number(st.closeTimeSec || st.closeUtcSec || 0);
            return {
              seq: 100000 + idx + 1,
              symbol: st.symbol || (ctx.replay.state() && ctx.replay.state().symbol) || "SYMBOL",
              direction: st.side,
              setups: st.setupId ? [st.setupId] : ["Unspecified"],
              result: net > 0 ? "TP" : net < 0 ? "SL" : "BE",
              replay_date: tSec > 0 ? new Date(tSec * 1000).toISOString().slice(0, 10) : "---- -- --",
              origin: st.setupId ? "hybrid" : "simulated",
              extra: {
                ticket: st.ticket,
                openPrice: st.openPrice,
                closePrice: st.closePrice,
                commission: st.commission,
                netDiff: net
              }
            };
          })
        : [];
    const masterList = [...manualList, ...simClosed];
    payload.manualTrades = manualList;
    payload.simulatedTrades = simClosed;
    payload.masterTrades = masterList;
    payload.exportScope = exportBucket;
    if (exportBucket === "manual") payload.trades = manualList;
    else if (exportBucket === "simulated") payload.trades = simClosed;
    else payload.trades = masterList;
    return payload;
  });

  ctx.ui.onMessage("addon-settings", (msg) => {
    if (!msg) return;
    if (msg.action === "toggle-setup-chart") showSetupOnChart = Boolean(msg.checked);
    else if (msg.action === "set-bucket") {
      exportBucket = ["manual", "simulated", "master"].includes(msg.value) ? msg.value : "master";
    }
    persist();
    renderUi();
  });

  ctx.effect(() => {
    persist();
    renderUi();
  });
}
