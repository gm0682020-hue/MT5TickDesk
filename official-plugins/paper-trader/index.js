/**
 * paper-trader (trader@1) — Simulated Trading Engine (OrderSend = 0 in MT5 EA)
 *
 * SAFETY: Strictly locks order placement whenever MT5 reports `accountInfo().trade_mode === "real"`.
 * Always instruct users to attach MT5TickDesk to a MetaQuotes Demo account.
 * Supports BOTH Trade Bar modes (selectable):
 *   - "canvas": single-surface ARGB OBJ_BITMAP_LABEL pills inside MT5 chart (`setScene`)
 *   - "webview": compact FocusBar button group (`bar.right`)
 */
export default function apply(ctx) {
  let barMode = ctx.storage.get("barMode") === "webview" ? "webview" : "canvas";
  let useFixedSpread = Boolean(ctx.storage.get("useFixedSpread"));
  let fixedSpreadPts = Number(ctx.storage.get("fixedSpreadPts") ?? 10);
  let commissionPerLot = Number(ctx.storage.get("commissionPerLot") ?? 0);
  let defaultLots = Number(ctx.storage.get("defaultLots") ?? 1.0);
  let showSetupOnChart = ctx.storage.get("showSetupOnChart") !== false;
  let openPositions = Array.isArray(ctx.storage.get("openPositions")) ? ctx.storage.get("openPositions") : [];
  let closedTrades = Array.isArray(ctx.storage.get("closedTrades")) ? ctx.storage.get("closedTrades") : [];
  let nextTicket = Number(ctx.storage.get("nextTicket") || 1);

  const persist = () => {
    ctx.storage.set("barMode", barMode);
    ctx.storage.set("useFixedSpread", useFixedSpread);
    ctx.storage.set("fixedSpreadPts", fixedSpreadPts);
    ctx.storage.set("commissionPerLot", commissionPerLot);
    ctx.storage.set("defaultLots", defaultLots);
    ctx.storage.set("showSetupOnChart", showSetupOnChart);
    ctx.storage.set("openPositions", openPositions);
    ctx.storage.set("closedTrades", closedTrades);
    ctx.storage.set("nextTicket", nextTicket);
  };

  const isRealAccountLocked = () => {
    try {
      const acc = ctx.chart.accountInfo ? ctx.chart.accountInfo() : null;
      // Fail-closed: require explicit MetaQuotes Demo (or Contest) confirmation before allowing order placement
      return !acc || acc.trade_mode !== "demo";
    } catch (_) {
      return true;
    }
  };

  const resolveFillQuote = (side, rawBid, rawAsk, digits) => {
    const pt = Math.pow(10, -(Number(digits) || 5));
    const bid = Number(rawBid) || 0;
    // Handle real 0-spread ticks cleanly (e.g. ~0.52% of DJI30)
    let ask = Number(rawAsk);
    if (!Number.isFinite(ask) || ask < bid) ask = bid;
    if (useFixedSpread) {
      const sp = Math.max(0, Number(fixedSpreadPts) || 0) * pt;
      ask = bid + sp;
    }
    return {
      bid,
      ask,
      fill: side === "buy" ? ask : bid,
      closePx: side === "buy" ? bid : ask
    };
  };

  const syncScene = () => {
    const primitives = [];
    if (barMode === "canvas") {
      primitives.push({
        type: "pill",
        id: "hud_buy",
        x: 0,
        y: 0,
        w: 68,
        h: 28,
        color: "#16A34A",
        text: "BUY",
        action_id: "paper-trader.buy"
      });
      primitives.push({
        type: "pill",
        id: "hud_sell",
        x: 74,
        y: 0,
        w: 68,
        h: 28,
        color: "#DC2626",
        text: "SELL",
        action_id: "paper-trader.sell"
      });
      primitives.push({
        type: "pill",
        id: "hud_close",
        x: 148,
        y: 0,
        w: 76,
        h: 28,
        color: "#18181B",
        text: `CLOSE (${openPositions.length})`,
        action_id: "paper-trader.close_all"
      });
    }

    for (const pos of openPositions) {
      primitives.push({
        type: pos.side === "buy" ? "arrow_buy" : "arrow_sell",
        id: `ent_${pos.ticket}`,
        time_chart_sec: pos.openTimeSec,
        price: pos.openPrice,
        color: pos.side === "buy" ? "#16A34A" : "#DC2626",
        selectable: false,
        text: `#${pos.ticket} ${pos.side.toUpperCase()} ${pos.lots}`
      });
      if (pos.sl && pos.sl > 0) {
        primitives.push({
          type: "hline",
          id: `sl_${pos.ticket}`,
          time_chart_sec: pos.openTimeSec,
          price: pos.sl,
          color: "#DC2626",
          width: 1,
          selectable: true,
          text: `SL #${pos.ticket}`
        });
      }
      if (pos.tp && pos.tp > 0) {
        primitives.push({
          type: "hline",
          id: `tp_${pos.ticket}`,
          time_chart_sec: pos.openTimeSec,
          price: pos.tp,
          color: "#16A34A",
          width: 1,
          selectable: true,
          text: `TP #${pos.ticket}`
        });
      }
    }

    try {
      if (ctx.chart.setScene) {
        ctx.chart.setScene({
          layer_mask: barMode === "canvas" ? 3 : 1,
          primitives
        });
      }
    } catch (_) {
      // Headless mock hosts may not wire MT5 scene
    }
  };

  const openOrder = (side, opts) => {
    if (isRealAccountLocked()) {
      ctx.notice("BLOCKED: Paper Trader requires a MetaQuotes Demo account (Real account detected).");
      return null;
    }
    const st = ctx.replay.state();
    if (!st || !st.bid || st.bid <= 0) {
      ctx.notice("Start replay first to get live Bid/Ask quotes.");
      return null;
    }
    const lots = Math.max(0.01, Number((opts && opts.lots) || defaultLots) || 1.0);
    const q = resolveFillQuote(side, st.bid, st.ask, st.digits);
    const ticket = nextTicket++;
    const chartSec =
      st.chart_ms && st.chart_ms > 0
        ? Math.floor(st.chart_ms / 1000)
        : st.utc_sec || 0;
    if (chartSec <= 0) {
      ctx.notice("Replay chart time not initialized yet.");
      return null;
    }
    const pos = {
      ticket,
      symbol: st.symbol || "SYMBOL",
      digits: st.digits || 5,
      side,
      lots,
      openPrice: q.fill,
      openTimeSec: chartSec,
      openUtcSec: st.utc_sec || chartSec,
      sl: opts && opts.sl ? Number(opts.sl) : null,
      tp: opts && opts.tp ? Number(opts.tp) : null,
      commission: Math.round(commissionPerLot * lots * 100) / 100,
      setupId: showSetupOnChart && opts && opts.setupId ? String(opts.setupId) : null,
      origin: "simulated"
    };
    openPositions.push(pos);
    const snap = ctx.inject("snap@1?");
    if (snap && typeof snap.capture === "function") {
      try {
        snap.capture(`entry_${ticket}`, { visibility: "public", ticket, side, openPrice: pos.openPrice });
      } catch (_) {}
    }
    persist();
    syncScene();
    renderUi();
    ctx.notice(`Opened ${side.toUpperCase()} #${ticket} @ ${pos.openPrice.toFixed(pos.digits)}`);
    return pos;
  };

  const closePosition = (ticket, reason) => {
    const idx = openPositions.findIndex((p) => p.ticket === ticket);
    if (idx < 0) return null;
    const pos = openPositions[idx];
    const st = ctx.replay.state() || {};
    const q = resolveFillQuote(pos.side, st.bid || pos.openPrice, st.ask || pos.openPrice, pos.digits);
    const dir = pos.side === "buy" ? 1 : -1;
    const priceDiff = (q.closePx - pos.openPrice) * dir;
    const closed = {
      ...pos,
      closePrice: q.closePx,
      closeTimeSec: st.chart_ms && st.chart_ms > 0 ? Math.floor(st.chart_ms / 1000) : st.utc_sec || pos.openTimeSec,
      closeUtcSec: st.utc_sec || pos.openUtcSec || pos.openTimeSec,
      priceDiff,
      netDiff: priceDiff - (pos.commission || 0),
      reason: reason || "manual"
    };
    openPositions.splice(idx, 1);
    closedTrades.push(closed);
    const snap = ctx.inject("snap@1?");
    if (snap && typeof snap.capture === "function") {
      try {
        snap.capture(`exit_${ticket}`, { visibility: "spoiler", ticket, priceDiff, reason: closed.reason });
      } catch (_) {}
    }
    persist();
    syncScene();
    renderUi();
    ctx.notice(`Closed #${ticket} (${closed.reason})`);
    return closed;
  };

  const closeAll = () => {
    const ids = openPositions.map((p) => p.ticket);
    return ids.map((id) => closePosition(id, "close_all")).filter(Boolean);
  };

  const renderUi = () => {
    const locked = isRealAccountLocked();
    if (barMode === "webview") {
      ctx.ui.render("trade-bar", {
        kind: "stack",
        direction: "row",
        gap: 4,
        children: [
          { kind: "button", id: "pt-buy", label: "Buy", variant: "primary", action: "buy" },
          { kind: "button", id: "pt-sell", label: "Sell", variant: "secondary", action: "sell" },
          { kind: "button", id: "pt-close", label: `Close (${openPositions.length})`, variant: "secondary", action: "close_all" }
        ]
      });
    } else {
      ctx.ui.render("trade-bar", {
        kind: "button",
        id: "pt-toggle-hud",
        label: `Sim (${openPositions.length})`,
        title: "Canvas HUD Trade Bar active on MT5 chart — switch mode in Paper Trader Settings",
        variant: "secondary",
        action: "sync_hud"
      });
    }

    ctx.ui.render("trader-settings", {
      kind: "stack",
      direction: "column",
      gap: 10,
      children: [
        {
          kind: "text",
          text: locked
            ? "WARNING: Real MT5 account detected — simulated order placement is LOCKED. Switch to a MetaQuotes Demo account."
            : "DEMO-ONLY WARNING: Always use a MetaQuotes Demo account when using Paper Trader. MT5TickDesk executes zero real OrderSend calls.",
          muted: false
        },
        {
          kind: "select",
          id: "pt-bar-mode",
          label: "Trade Bar Mode",
          value: barMode,
          options: [
            { value: "canvas", label: "Canvas HUD inside MT5 chart (recommended)" },
            { value: "webview", label: "Compact WebView bar in FocusBar" }
          ],
          action: "set-bar-mode"
        },
        {
          kind: "checkbox",
          id: "pt-fixed-sp",
          label: "Override spread with custom fixed spread (points)",
          checked: useFixedSpread,
          action: "toggle-fixed-spread"
        },
        {
          kind: "input",
          id: "pt-sp-pts",
          label: "Fixed Spread Override (points, e.g. 5 or 50)",
          value: String(fixedSpreadPts),
          action: "set-fixed-spread"
        },
        {
          kind: "input",
          id: "pt-comm",
          label: "Commission per lot (round-turn)",
          value: String(commissionPerLot),
          action: "set-comm"
        },
        {
          kind: "input",
          id: "pt-lots",
          label: "Default Lot Size",
          value: String(defaultLots),
          action: "set-lots"
        },
        {
          kind: "text",
          text: `Open positions: ${openPositions.length} | Closed simulated trades: ${closedTrades.length}`,
          muted: true
        }
      ]
    });
  };

  ctx.provide("trader@1", {
    openOrder,
    closePosition,
    closeAll,
    getState: () => ({
      barMode,
      useFixedSpread,
      fixedSpreadPts,
      commissionPerLot,
      defaultLots,
      showSetupOnChart,
      openPositions: [...openPositions],
      closedTrades: [...closedTrades],
      realAccountLocked: isRealAccountLocked()
    }),
    setShowSetupOnChart: (enabled) => {
      showSetupOnChart = Boolean(enabled);
      persist();
      syncScene();
    }
  });

  ctx.on("scene.action", (evt) => {
    if (!evt || !evt.element_id) return;
    if (evt.element_id === "paper-trader.buy" || evt.element_id === "trader.buy") openOrder("buy");
    else if (evt.element_id === "paper-trader.sell" || evt.element_id === "trader.sell") openOrder("sell");
    else if (evt.element_id === "paper-trader.close_all" || evt.element_id === "trader.close_all") closeAll();
  });

  ctx.on("chart.objectDragged", (evt) => {
    if (!evt || !evt.object_name) return;
    const px = Number(evt.price);
    if (!Number.isFinite(px) || px <= 0) return;
    const mSl = /_sl_(\d+)$/.exec(evt.object_name);
    const mTp = /_tp_(\d+)$/.exec(evt.object_name);
    if (mSl) {
      const pos = openPositions.find((p) => p.ticket === Number(mSl[1]));
      if (pos) {
        pos.sl = px;
        persist();
      }
    } else if (mTp) {
      const pos = openPositions.find((p) => p.ticket === Number(mTp[1]));
      if (pos) {
        pos.tp = px;
        persist();
      }
    }
  });

  ctx.on("chart.objectDeleted", (evt) => {
    if (!evt || !evt.object_name) return;
    const mSl = /_sl_(\d+)$/.exec(evt.object_name);
    const mTp = /_tp_(\d+)$/.exec(evt.object_name);
    if (mSl) {
      const pos = openPositions.find((p) => p.ticket === Number(mSl[1]));
      if (pos) { pos.sl = null; persist(); syncScene(); }
    } else if (mTp) {
      const pos = openPositions.find((p) => p.ticket === Number(mTp[1]));
      if (pos) { pos.tp = null; persist(); syncScene(); }
    }
  });

  // Trigger simulated SL/TP hits cleanly on incoming tick batches
  ctx.on("tick.batch", (batch) => {
    if (!batch || openPositions.length === 0) return;
    const bid = Number(batch.last_bid) || 0;
    const ask = Number(batch.last_ask) >= bid ? Number(batch.last_ask) : bid;
    if (bid <= 0) return;
    const toClose = [];
    for (const pos of openPositions) {
      const px = pos.side === "buy" ? bid : ask;
      if (pos.sl && pos.sl > 0) {
        const hitSl = pos.side === "buy" ? px <= pos.sl : px >= pos.sl;
        if (hitSl) { toClose.push({ ticket: pos.ticket, reason: "SL" }); continue; }
      }
      if (pos.tp && pos.tp > 0) {
        const hitTp = pos.side === "buy" ? px >= pos.tp : px <= pos.tp;
        if (hitTp) { toClose.push({ ticket: pos.ticket, reason: "TP" }); }
      }
    }
    for (const c of toClose) closePosition(c.ticket, c.reason);
  });

  // Reconcile both open and closed trades ONLY after seek succeeds (zero future-leakage)
  ctx.on("after.seek", (evt) => {
    const target = Number(evt && evt.target_utc_sec) || 0;
    if (target <= 0) return;
    const bOpen = openPositions.length;
    const bClosed = closedTrades.length;
    openPositions = openPositions.filter((p) => (p.openUtcSec || p.openTimeSec) <= target);
    closedTrades = closedTrades.filter((c) => (c.closeUtcSec || c.closeTimeSec) <= target);
    if (openPositions.length !== bOpen || closedTrades.length !== bClosed) {
      persist();
      syncScene();
      renderUi();
    }
  });

  ctx.filter("session.collect", (snap) => {
    if (!snap || typeof snap !== "object") return snap;
    snap.plugins = snap.plugins || {};
    snap.plugins[ctx.pluginId] = {
      barMode,
      useFixedSpread,
      fixedSpreadPts,
      commissionPerLot,
      defaultLots,
      showSetupOnChart,
      openPositions,
      closedTrades,
      nextTicket
    };
    return snap;
  });

  ctx.on("session.restore", (plugins) => {
    const s = plugins && plugins[ctx.pluginId];
    if (!s) return;
    if (s.barMode) barMode = s.barMode === "webview" ? "webview" : "canvas";
    if (typeof s.useFixedSpread === "boolean") useFixedSpread = s.useFixedSpread;
    if (typeof s.fixedSpreadPts === "number") fixedSpreadPts = s.fixedSpreadPts;
    if (typeof s.commissionPerLot === "number") commissionPerLot = s.commissionPerLot;
    if (typeof s.defaultLots === "number") defaultLots = s.defaultLots;
    if (typeof s.showSetupOnChart === "boolean") showSetupOnChart = s.showSetupOnChart;
    if (Array.isArray(s.openPositions)) openPositions = s.openPositions;
    if (Array.isArray(s.closedTrades)) closedTrades = s.closedTrades;
    if (typeof s.nextTicket === "number") nextTicket = s.nextTicket;
    persist();
    syncScene();
    renderUi();
  });

  ctx.ui.onMessage("trade-bar", (msg) => {
    if (!msg) return;
    if (msg.action === "buy") openOrder("buy");
    else if (msg.action === "sell") openOrder("sell");
    else if (msg.action === "close_all") closeAll();
    else if (msg.action === "sync_hud") syncScene();
  });

  ctx.ui.onMessage("trader-settings", (msg) => {
    if (!msg) return;
    if (msg.action === "set-bar-mode") barMode = msg.value === "webview" ? "webview" : "canvas";
    else if (msg.action === "toggle-fixed-spread") useFixedSpread = Boolean(msg.checked);
    else if (msg.action === "set-fixed-spread") fixedSpreadPts = Math.max(0, Number(msg.value) || 0);
    else if (msg.action === "set-comm") commissionPerLot = Math.max(0, Number(msg.value) || 0);
    else if (msg.action === "set-lots") defaultLots = Math.max(0.01, Number(msg.value) || 1.0);
    persist();
    syncScene();
    renderUi();
  });

  ctx.effect(() => {
    syncScene();
    renderUi();
  });
}
