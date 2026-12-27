/**
 * journal-addon-trader — Add-on extending `quick-journal` via `extends: ["quick-journal"]`
 *
 * - Runs at explicit `export.collect` priority 50 so `quick-journal` (priority 10) never overwrites simulated trades!
 * - Uses stable IDs (`sim_<ticket>`), normalized casing (`"Buy"`/`"Sell"`), real `netPnl` / `points`,
 *   and computes `extra.r_multiple` whenever `sl` is present so export-center KPIs & equity curves stay intact.
 * - Exposes interactive 3-way export bucket selector (`Master` / `Manual` / `Simulated`).
 */
export default function apply(ctx) {
  let showSetupOnChart = ctx.storage.get("showSetupOnChart") !== false;
  let exportBucket = ctx.storage.get("exportBucket") || "master"; // "master" | "manual" | "simulated"

  const syncTraderFlag = () => {
    const trader = ctx.inject("trader@1?");
    if (trader && typeof trader.setShowSetupOnChart === "function") {
      try {
        trader.setShowSetupOnChart(showSetupOnChart);
      } catch (_) {}
    }
  };

  const persist = () => {
    ctx.storage.set("showSetupOnChart", showSetupOnChart);
    ctx.storage.set("exportBucket", exportBucket);
    syncTraderFlag();
  };

  const renderUi = () => {
    ctx.ui.render("addon-settings", {
      kind: "stack",
      direction: "column",
      gap: 10,
      children: [
        {
          kind: "text",
          text: "Extends quick-journal without patching its code. Separates manual entries, simulated trades, and hybrid entries.",
          muted: true
        },
        {
          kind: "checkbox",
          id: "jat-setup-chart",
          label: "Show Setup Tagging on Chart (disable to tag inside Journal window)",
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
      kind: "segmented",
      id: "jat-export-scope",
      value: exportBucket,
      options: [
        { value: "master", label: "Master" },
        { value: "manual", label: "Manual" },
        { value: "simulated", label: "Simulated" }
      ],
      action: "set-bucket"
    });
  };

  // Explicit priority 50 guarantees execution AFTER quick-journal's default priority 10!
  ctx.filter(
    "export.collect",
    (payload) => {
      if (!payload || typeof payload !== "object") return payload;
      const manualList = Array.isArray(payload.trades)
        ? payload.trades.map((t) => ({ ...t, origin: t.origin || "manual" }))
        : [];
      const trader = ctx.inject("trader@1?");
      const simClosed =
        trader && typeof trader.getState === "function"
          ? (trader.getState().closedTrades || []).map((st) => {
              const netPnl =
                typeof st.netPnl === "number"
                  ? st.netPnl
                  : typeof st.netDiff === "number"
                    ? st.netDiff
                    : st.priceDiff;
              const score = typeof netPnl === "number" ? netPnl : Number(st.priceDiff) || 0;
              const chartSec = Number(st.closeTimeSec || st.openTimeSec || 0);
              const dirNorm = String(st.side || "").toLowerCase() === "sell" ? "Sell" : "Buy";
              let rMult = null;
              if (st.sl && Number(st.sl) > 0 && Number(st.openPrice) > 0) {
                const riskDist = Math.abs(Number(st.openPrice) - Number(st.sl));
                if (riskDist > 0 && typeof st.priceDiff === "number") {
                  rMult = Math.round((st.priceDiff / riskDist) * 100) / 100;
                }
              }
              return {
                id: `sim_${st.ticket}`,
                seq: Number(st.ticket) || 0,
                symbol: st.symbol || "SYMBOL",
                direction: dirNorm,
                setups: st.setupId ? [st.setupId] : ["Simulated"],
                result: score > 0 ? "TP" : score < 0 ? "SL" : "BE",
                replay_date:
                  chartSec > 0 ? new Date(chartSec * 1000).toISOString().slice(0, 10) : "---- -- --",
                origin: st.setupId ? "hybrid" : "simulated",
                extra: {
                  ticket: st.ticket,
                  lots: st.lots,
                  openPrice: st.openPrice,
                  closePrice: st.closePrice,
                  sl: st.sl,
                  tp: st.tp,
                  commission: st.commission,
                  points: st.points,
                  netPnl: st.netPnl,
                  r_multiple: rMult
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
    },
    { priority: 50 }
  );

  // Re-sync showSetupOnChart whenever paper-trader finishes opening or reloads
  ctx.on("trade.opened", () => syncTraderFlag());

  const onMsg = (msg) => {
    if (!msg) return;
    if (msg.action === "toggle-setup-chart") showSetupOnChart = Boolean(msg.checked);
    else if (msg.action === "set-bucket") {
      exportBucket = ["manual", "simulated", "master"].includes(msg.value) ? msg.value : "master";
    }
    persist();
    renderUi();
  };

  ctx.ui.onMessage("addon-settings", onMsg);
  ctx.ui.onMessage("addon-export", onMsg);

  ctx.effect(() => {
    persist();
    renderUi();
  });
}
