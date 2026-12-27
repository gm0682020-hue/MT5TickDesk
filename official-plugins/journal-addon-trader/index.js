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
  let tagTicketDraft = "";
  let tagSetupDraft = "";
  let simSetupOverrides =
    ctx.storage.get("simSetupOverrides") && typeof ctx.storage.get("simSetupOverrides") === "object"
      ? { ...ctx.storage.get("simSetupOverrides") }
      : {};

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
    ctx.storage.set("simSetupOverrides", simSetupOverrides);
    syncTraderFlag();
  };

  const notifyRefresh = () => {
    try {
      ctx.emit("journal.changed", { source: ctx.pluginId, bucket: exportBucket });
    } catch (_) {}
  };

  const renderUi = () => {
    const trader = ctx.inject("trader@1?");
    const simTrades =
      trader && typeof trader.getState === "function"
        ? trader.getState().closedTrades || []
        : [];
    const tagRows = simTrades.slice(-10).reverse().map((st) => {
      const assigned = simSetupOverrides[String(st.ticket)] || st.setupId || "";
      return {
        id: String(st.ticket),
        cells: [`#${st.ticket} ${String(st.side || "").toUpperCase()}`, assigned ? `Setup: ${assigned}` : "Untagged"],
        action: "pick-sim-tag",
        actionLabel: "Tag"
      };
    });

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
        },
        ...(tagRows.length > 0
          ? [
              { kind: "text", text: "Tag simulated trade with setup (creates hybrid entry)", muted: true },
              { kind: "row-list", id: "jat-sim-tags", rows: tagRows },
              {
                kind: "stack",
                direction: "row",
                gap: 6,
                children: [
                  { kind: "input", id: "jat-tag-ticket", label: "Ticket #", value: tagTicketDraft, action: "edit-tag-ticket" },
                  { kind: "input", id: "jat-tag-setup", label: "Setup Name", value: tagSetupDraft, placeholder: "Setup A", action: "edit-tag-setup" },
                  { kind: "button", id: "jat-tag-apply", label: "Apply Tag", variant: "primary", action: "apply-sim-tag" }
                ]
              }
            ]
          : [])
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
  const onExportCollect = (payload) => {
    if (!payload || typeof payload !== "object") return payload;
    const manualList = Array.isArray(payload.trades)
      ? payload.trades.map((t, idx) => ({
          ...t,
          seq: Number(t.seq) || idx + 1,
          origin: t.origin || "manual"
        }))
      : [];
    const maxManualSeq = manualList.reduce((mx, t) => Math.max(mx, Number(t.seq) || 0), 0);
    const seqOffset = Math.max(100000, maxManualSeq + 1);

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
            // Compute R-multiple from entry initialSl (not moved BE sl) and net P&L including commission
            const riskSl =
              st.initialSl !== undefined && st.initialSl !== null && Number(st.initialSl) > 0
                ? Number(st.initialSl)
                : Number(st.sl) > 0
                  ? Number(st.sl)
                  : 0;
            let rMult = null;
            if (riskSl > 0 && Number(st.openPrice) > 0) {
              const riskDist = Math.abs(Number(st.openPrice) - riskSl);
              if (riskDist > 0) {
                const rawGross = typeof st.grossPnl === "number" ? st.grossPnl : null;
                const comm = Number(st.commission) || 0;
                const lots = Number(st.lots) || 0;
                if (rawGross !== null && typeof st.priceDiff === "number" && Math.abs(st.priceDiff) > 1e-12 && lots > 0) {
                  const moneyPerPriceUnit = rawGross / st.priceDiff;
                  const riskMoney = Math.abs(riskDist * moneyPerPriceUnit);
                  if (riskMoney > 0) {
                    const effectiveNet = typeof st.netPnl === "number" ? st.netPnl : rawGross - comm;
                    rMult = Math.round((effectiveNet / riskMoney) * 100) / 100;
                  }
                } else if (typeof st.priceDiff === "number") {
                  // On exact BE close (priceDiff == 0) with commission, reflect commission drag if riskMoney is known
                  const riskMoneyEst = typeof st.riskAmount === "number" && st.riskAmount > 0 ? st.riskAmount : 0;
                  if (Math.abs(st.priceDiff) <= 1e-12 && comm > 0 && riskMoneyEst > 0) {
                    rMult = Math.round((-comm / riskMoneyEst) * 100) / 100;
                  } else {
                    rMult = Math.round((st.priceDiff / riskDist) * 100) / 100;
                  }
                }
              }
            }
            const rawReason = String(st.reason || "").trim().toLowerCase();
            const resultLabel =
              rawReason === "tp"
                ? "TP"
                : rawReason === "sl"
                  ? "SL"
                  : rawReason === "be"
                    ? "BE"
                    : rawReason
                      ? rawReason
                      : score > 0
                        ? "TP"
                        : score < 0
                          ? "SL"
                          : "BE";
            const setupTag = simSetupOverrides[String(st.ticket)] || st.setupId || null;
            const simTicketNum = Number(st.ticket) || 0;
            return {
              id: `sim_${st.ticket}`,
              seq: seqOffset + simTicketNum,
              symbol: st.symbol || "SYMBOL",
              direction: dirNorm,
              setups: setupTag ? [setupTag] : ["Simulated"],
              result: resultLabel,
              closeReason: rawReason || (score > 0 ? "tp" : score < 0 ? "sl" : "be"),
              replay_date:
                chartSec > 0 ? new Date(chartSec * 1000).toISOString().slice(0, 10) : "---- -- --",
              origin: setupTag ? "hybrid" : "simulated",
              extra: {
                ticket: st.ticket,
                lots: st.lots,
                openPrice: st.openPrice,
                closePrice: st.closePrice,
                initialSl: riskSl > 0 ? riskSl : null,
                sl: st.sl,
                tp: st.tp,
                commission: st.commission,
                points: st.points,
                netPnl: st.netPnl,
                closeReason: rawReason || (score > 0 ? "tp" : score < 0 ? "sl" : "be"),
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
  };

  const onMsg = (msg) => {
    if (!msg) return;
    if (msg.action === "toggle-setup-chart") {
      showSetupOnChart = Boolean(msg.checked);
      persist();
      syncTraderFlag();
      renderUi();
    } else if (msg.action === "set-bucket") {
      exportBucket = ["manual", "simulated", "master"].includes(msg.value) ? msg.value : "master";
      persist();
      renderUi();
      notifyRefresh();
    } else if (msg.action === "pick-sim-tag" && msg.rowId) {
      tagTicketDraft = String(msg.rowId);
      tagSetupDraft = simSetupOverrides[tagTicketDraft] || "";
      renderUi();
    } else if (msg.action === "edit-tag-ticket") {
      tagTicketDraft = String(msg.value || "").trim();
    } else if (msg.action === "edit-tag-setup") {
      tagSetupDraft = String(msg.value || "").trim();
    } else if (msg.action === "apply-sim-tag") {
      const tkt = String(msg.ticket || tagTicketDraft || "").trim();
      const stp = String(msg.setupId || tagSetupDraft || "").trim();
      if (!tkt) return;
      if (stp) simSetupOverrides[tkt] = stp;
      else delete simSetupOverrides[tkt];
      persist();
      renderUi();
      notifyRefresh();
    }
  };

  ctx.effect(() => {
    const disposers = [];
    const track = (d) => { if (typeof d === "function") disposers.push(d); };
    track(ctx.filter("export.collect", onExportCollect, { priority: 50 }));
    track(ctx.on("trade.opened", () => {
      syncTraderFlag();
      renderUi();
    }));
    track(ctx.on("trade.closed", () => {
      renderUi();
      notifyRefresh();
    }));
    track(ctx.ui.onMessage("addon-settings", onMsg));
    track(ctx.ui.onMessage("addon-export", onMsg));
    persist();
    renderUi();
    return () => {
      for (const d of disposers) {
        try { d(); } catch (_) {}
      }
    };
  });
}
