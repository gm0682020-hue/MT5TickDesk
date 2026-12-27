/**
 * paper-trader (trader@1) — Simulated Trading Engine (OrderSend = 0 in MT5 EA)
 *
 * SAFETY: Strictly locks order placement whenever MT5 account_info is missing OR
 * reports anything other than `trade_mode === "demo"`. Always attach MT5TickDesk
 * to a MetaQuotes Demo account — never a real broker account.
 *
 * Features:
 *   - Selectable Trade Bar mode: "canvas" (MT5 ARGB HUD) or "webview" (FocusBar buttons)
 *   - Accurate PnL math via symbolSpec() (`tick_size` / `tick_value` / `contract_size` * lots - commission)
 *   - 0-digit safe spread override & raw Bid/Ask quotes (handles 0-spread ticks cleanly)
 *   - Batch min/max Bid/Ask SL/TP evaluation (SL-first conservative fill + gap fills + symbol & count guards)
 *   - Safe UTC-only `after.seek` rewind: removes future trades AND re-opens trades that were open at target UTC
 *   - Full order ticket (Lots, SL pts, TP pts, Risk %) + Open Positions list (Close, 50% Partial, BE, Edit SL/TP)
 *   - Closed Trades summary + chart entry/exit arrows & connector trend lines
 *   - Exact CRC32-prefixed object drag/delete matching (`CR_PLG_<CRC32("paper-trader")>_sl_<ticket>`)
 *   - Deferred/opt-in `snap.capture()` so MT5 screenshots never block or timeout order execution
 *   - Emits `trade.beforeOpen/Modify/Close`, `trade.opened/modified/closed`, `trade.riskCalc`, and `session.dirty`
 */
export default function apply(ctx) {
  // IEEE CRC-32 ("paper-trader") matching Rust `mt5_plugin_object_name` and MQL5 `CrMakePluginObjName`
  const NS_CRC_HEX = (() => {
    const s = ctx.pluginId || "paper-trader";
    let crc = 0xffffffff;
    for (let i = 0; i < s.length; i++) {
      crc ^= s.charCodeAt(i) & 0xff;
      for (let b = 0; b < 8; b++) {
        crc = (crc >>> 1) ^ (crc & 1 ? 0xedb88320 : 0);
      }
    }
    return ((crc ^ 0xffffffff) >>> 0).toString(16).toUpperCase().padStart(8, "0");
  })();
  const SL_RE = new RegExp(`^CR_PLG_${NS_CRC_HEX}_sl_(\\d+)$`);
  const TP_RE = new RegExp(`^CR_PLG_${NS_CRC_HEX}_tp_(\\d+)$`);

  let barMode = ctx.storage.get("barMode") === "webview" ? "webview" : "canvas";
  let useFixedSpread = Boolean(ctx.storage.get("useFixedSpread"));
  let fixedSpreadDraft = String(ctx.storage.get("fixedSpreadPts") ?? 10);
  let fixedSpreadPts = Math.max(0, Number(fixedSpreadDraft) || 0);
  let commDraft = String(ctx.storage.get("commissionPerLot") ?? 0);
  let commissionPerLot = Math.max(0, Number(commDraft) || 0);
  let lotsDraft = String(ctx.storage.get("defaultLots") ?? 1.0);
  let defaultLots = Math.max(0.01, Number(lotsDraft) || 1.0);
  let defaultSlPtsDraft = String(ctx.storage.get("defaultSlPts") ?? 0);
  let defaultSlPts = Math.max(0, Number(defaultSlPtsDraft) || 0);
  let defaultTpPtsDraft = String(ctx.storage.get("defaultTpPts") ?? 0);
  let defaultTpPts = Math.max(0, Number(defaultTpPtsDraft) || 0);
  let riskPctDraft = String(ctx.storage.get("riskPct") ?? 0);
  let riskPct = Math.max(0, Number(riskPctDraft) || 0);
  let autoSnapOnTrade = Boolean(ctx.storage.get("autoSnapOnTrade"));
  let showSetupOnChart = ctx.storage.get("showSetupOnChart") !== false;
  let openPositions = Array.isArray(ctx.storage.get("openPositions")) ? ctx.storage.get("openPositions") : [];
  let closedTrades = Array.isArray(ctx.storage.get("closedTrades")) ? ctx.storage.get("closedTrades") : [];
  let nextTicket = Math.max(1, Number(ctx.storage.get("nextTicket") || 1));

  // Keep ticket monotonically above any restored trade ID
  const bumpNextTicket = () => {
    let maxT = 0;
    for (const p of openPositions) maxT = Math.max(maxT, Number(p.ticket) || 0);
    for (const c of closedTrades) maxT = Math.max(maxT, Number(c.ticket) || 0);
    if (nextTicket <= maxT) nextTicket = maxT + 1;
  };
  bumpNextTicket();

  const normalizeDigits = (d) => {
    const n = Number(d);
    return Number.isInteger(n) && n >= 0 && n <= 10 ? n : 5;
  };

  const tr = (s) => (ctx.i18n && ctx.i18n.t ? ctx.i18n.t(s, s) : s);

  const persist = () => {
    ctx.storage.set("barMode", barMode);
    ctx.storage.set("useFixedSpread", useFixedSpread);
    ctx.storage.set("fixedSpreadPts", fixedSpreadPts);
    ctx.storage.set("commissionPerLot", commissionPerLot);
    ctx.storage.set("defaultLots", defaultLots);
    ctx.storage.set("defaultSlPts", defaultSlPts);
    ctx.storage.set("defaultTpPts", defaultTpPts);
    ctx.storage.set("riskPct", riskPct);
    ctx.storage.set("autoSnapOnTrade", autoSnapOnTrade);
    ctx.storage.set("showSetupOnChart", showSetupOnChart);
    ctx.storage.set("openPositions", openPositions);
    ctx.storage.set("closedTrades", closedTrades);
    ctx.storage.set("nextTicket", nextTicket);
  };

  const getLockStatus = () => {
    try {
      const acc = ctx.chart.accountInfo ? ctx.chart.accountInfo() : null;
      if (!acc || !acc.trade_mode || acc.trade_mode === "unknown") {
        return { locked: true, reason: "missing_telemetry", account: null };
      }
      if (acc.trade_mode === "real") {
        return { locked: true, reason: "real_account", account: acc };
      }
      if (acc.trade_mode !== "demo") {
        return { locked: true, reason: "unsupported_mode", account: acc };
      }
      return { locked: false, reason: "demo_ok", account: acc };
    } catch (_) {
      return { locked: true, reason: "missing_telemetry", account: null };
    }
  };

  const resolveFillQuote = (side, rawBid, rawAsk, digits) => {
    const d = normalizeDigits(digits);
    const pt = Math.pow(10, -d);
    const bid = Number(rawBid) || 0;
    let ask = Number(rawAsk);
    if (!Number.isFinite(ask) || ask < bid) ask = bid;
    if (useFixedSpread) {
      ask = bid + Math.max(0, Number(fixedSpreadPts) || 0) * pt;
    }
    return {
      bid,
      ask,
      digits: d,
      point: pt,
      fill: side === "buy" ? ask : bid,
      closePx: side === "buy" ? bid : ask
    };
  };

  // Accurate PnL conversion using MT5 symbolSpec (never subtracts currency commission from raw price delta!)
  const calcPnl = (side, openPrice, closePrice, lots, commission, digits) => {
    const dir = side === "buy" ? 1 : -1;
    const priceDiff = (Number(closePrice) - Number(openPrice)) * dir;
    const d = normalizeDigits(digits);
    const pt = Math.pow(10, -d);
    const points = pt > 0 ? priceDiff / pt : 0;
    let spec = null;
    try {
      spec = ctx.chart.symbolSpec ? ctx.chart.symbolSpec() : null;
    } catch (_) {}

    let grossPnl = null;
    let pnlBasis = "points";
    if (spec && Number(spec.tick_size) > 0 && Number(spec.tick_value) > 0) {
      grossPnl = (priceDiff / Number(spec.tick_size)) * Number(spec.tick_value) * lots;
      pnlBasis = "tick_value";
    } else if (spec && Number(spec.contract_size) > 0) {
      // Fallback: accurate when quote currency == account currency (e.g. USD pairs on USD account)
      grossPnl = priceDiff * Number(spec.contract_size) * lots;
      pnlBasis = "contract_size";
    } else {
      grossPnl = null;
    }

    const comm = Number(commission) || 0;
    const netPnl = grossPnl !== null ? Math.round((grossPnl - comm) * 100) / 100 : null;
    return {
      priceDiff,
      points: Math.round(points * 10) / 10,
      grossPnl: grossPnl !== null ? Math.round(grossPnl * 100) / 100 : null,
      commission: Math.round(comm * 100) / 100,
      netPnl,
      pnlBasis
    };
  };

  const resolveLotsForOrder = (slPts, digits, opts) => {
    let lots = opts && opts.lots ? Number(opts.lots) : defaultLots;
    if ((!opts || !opts.lots) && riskPct > 0 && slPts > 0) {
      const lock = getLockStatus();
      const bal = lock.account && Number(lock.account.balance) > 0 ? Number(lock.account.balance) : 0;
      let spec = null;
      try {
        spec = ctx.chart.symbolSpec ? ctx.chart.symbolSpec() : null;
      } catch (_) {}
      const d = normalizeDigits(digits);
      const pt = Math.pow(10, -d);
      const slDist = slPts * pt;
      if (bal > 0 && spec && Number(spec.tick_size) > 0 && Number(spec.tick_value) > 0) {
        const riskMoney = bal * (riskPct / 100);
        const lossPerLot = (slDist / Number(spec.tick_size)) * Number(spec.tick_value);
        if (lossPerLot > 0) {
          lots = riskMoney / lossPerLot;
          const step = Number(spec.volume_step) > 0 ? Number(spec.volume_step) : 0.01;
          const vmin = Number(spec.volume_min) > 0 ? Number(spec.volume_min) : 0.01;
          const vmax = Number(spec.volume_max) > 0 ? Number(spec.volume_max) : 100;
          lots = Math.floor(lots / step) * step;
          lots = Math.max(vmin, Math.min(vmax, Math.round(lots * 10000) / 10000));
        }
      }
    }
    const base = { lots: Math.max(0.01, Number(lots) || 0.01), riskPct, slPts };
    try {
      const adj = ctx.applyFilter("trade.riskCalc", base);
      if (adj && Number(adj.lots) > 0) return Math.max(0.01, Number(adj.lots));
    } catch (_) {}
    return base.lots;
  };

  const scheduleDeferredSnap = (label, meta) => {
    if (!autoSnapOnTrade) return;
    ctx.setTimeout(() => {
      const snap = ctx.inject("snap@1?");
      if (snap && typeof snap.capture === "function") {
        try {
          snap.capture(label, meta);
        } catch (_) {}
      }
    }, 50);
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
        w: 84,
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

    // Also render closed trade arrows & entry-to-exit connector lines (capped safely under 256 primitives)
    const maxClosedToDraw = Math.max(0, Math.floor((240 - primitives.length) / 3));
    const recentClosed = maxClosedToDraw > 0 ? closedTrades.slice(-maxClosedToDraw) : [];
    for (const trd of recentClosed) {
      const won = typeof trd.netPnl === "number" ? trd.netPnl >= 0 : trd.priceDiff >= 0;
      const col = won ? "#16A34A" : "#DC2626";
      primitives.push({
        type: trd.side === "buy" ? "arrow_buy" : "arrow_sell",
        id: `ce_${trd.ticket}`,
        time_chart_sec: trd.openTimeSec,
        price: trd.openPrice,
        color: trd.side === "buy" ? "#16A34A" : "#DC2626",
        selectable: false,
        text: `#${trd.ticket} IN`
      });
      primitives.push({
        type: trd.side === "buy" ? "arrow_sell" : "arrow_buy",
        id: `cx_${trd.ticket}`,
        time_chart_sec: trd.closeTimeSec || trd.openTimeSec,
        price: trd.closePrice,
        color: col,
        selectable: false,
        text: `#${trd.ticket} ${trd.reason || "EXIT"}`
      });
      primitives.push({
        type: "trend",
        id: `cl_${trd.ticket}`,
        time_chart_sec: trd.openTimeSec,
        price: trd.openPrice,
        time2_chart_sec: trd.closeTimeSec || trd.openTimeSec,
        price2: trd.closePrice,
        color: col,
        width: 1,
        selectable: false,
        text: `#${trd.ticket}`
      });
    }

    try {
      if (ctx.chart.setScene) {
        ctx.chart.setScene({
          layer_mask: barMode === "canvas" ? 3 : 1,
          primitives
        });
      }
    } catch (_) {
      // Headless or not-yet-opened chart: will re-sync on chart.opened / scene.reset
    }
  };

  const openOrder = (side, opts) => {
    const lock = getLockStatus();
    if (lock.locked) {
      const msg =
        lock.reason === "real_account"
          ? "BLOCKED: Real MT5 account detected — switch to a MetaQuotes Demo account."
          : lock.reason === "unsupported_mode"
            ? "BLOCKED: Paper Trader allows MetaQuotes Demo accounts only."
            : "Waiting for MT5 account status — ensure MT5 bridge is connected to a Demo account.";
      ctx.notice(msg);
      return null;
    }
    const st = ctx.replay.state();
    if (!st || !st.bid || st.bid <= 0) {
      ctx.notice("Start replay first to get live Bid/Ask quotes.");
      return null;
    }
    const d = normalizeDigits(st.digits);
    const q = resolveFillQuote(side, st.bid, st.ask, d);
    const slPtsUse = opts && opts.slPts !== undefined ? Number(opts.slPts) : defaultSlPts;
    const tpPtsUse = opts && opts.tpPts !== undefined ? Number(opts.tpPts) : defaultTpPts;
    let sl = opts && opts.sl ? Number(opts.sl) : null;
    let tp = opts && opts.tp ? Number(opts.tp) : null;
    if (!sl && slPtsUse > 0) {
      sl = Number((side === "buy" ? q.fill - slPtsUse * q.point : q.fill + slPtsUse * q.point).toFixed(d));
    }
    if (!tp && tpPtsUse > 0) {
      tp = Number((side === "buy" ? q.fill + tpPtsUse * q.point : q.fill - tpPtsUse * q.point).toFixed(d));
    }
    const lots = resolveLotsForOrder(slPtsUse, d, opts);

    const req = { side, symbol: st.symbol || "SYMBOL", lots, price: q.fill, sl, tp };
    try {
      ctx.emit("trade.beforeOpen", req);
    } catch (_) {}

    const chartSec =
      st.chart_ms && st.chart_ms > 0
        ? Math.floor(st.chart_ms / 1000)
        : Number(st.utc_sec) || 0;
    const utcSec = Number(st.utc_sec) || 0;
    if (chartSec <= 0 || utcSec <= 0) {
      ctx.notice("Replay chart time not initialized yet.");
      return null;
    }
    const ticket = nextTicket++;
    const pos = {
      ticket,
      symbol: st.symbol || "SYMBOL",
      digits: d,
      side,
      lots,
      openPrice: q.fill,
      openTimeSec: chartSec,
      openUtcSec: utcSec,
      sl,
      tp,
      commission: Math.round(commissionPerLot * lots * 100) / 100,
      setupId: showSetupOnChart && opts && opts.setupId ? String(opts.setupId) : null,
      origin: "simulated"
    };
    openPositions.push(pos);
    persist();
    ctx.emit("session.dirty", { reason: "trade.open", ticket });
    ctx.emit("trade.opened", pos);
    scheduleDeferredSnap(`entry_${ticket}`, { visibility: "public", ticket, side, openPrice: pos.openPrice });
    syncScene();
    renderUi();
    ctx.notice(`Opened ${side.toUpperCase()} #${ticket} (${lots} lot) @ ${pos.openPrice.toFixed(d)}`);
    return pos;
  };

  const closePosition = (ticket, reason, explicitFillPrice, explicitLots) => {
    const idx = openPositions.findIndex((p) => p.ticket === ticket);
    if (idx < 0) return null;
    const pos = openPositions[idx];
    const st = ctx.replay.state() || {};
    const d = normalizeDigits(st.symbol === pos.symbol && st.digits !== undefined ? st.digits : pos.digits);
    const q = resolveFillQuote(pos.side, st.bid || pos.openPrice, st.ask || pos.openPrice, d);
    const closePx =
      typeof explicitFillPrice === "number" && Number.isFinite(explicitFillPrice) && explicitFillPrice > 0
        ? explicitFillPrice
        : q.closePx;

    const closeLots =
      typeof explicitLots === "number" && explicitLots > 0 && explicitLots < pos.lots
        ? Math.max(0.01, Math.round(explicitLots * 10000) / 10000)
        : pos.lots;
    const isPartial = closeLots < pos.lots - 1e-6;
    const closeComm = isPartial
      ? Math.round((pos.commission * (closeLots / pos.lots)) * 100) / 100
      : pos.commission;

    const pnl = calcPnl(pos.side, pos.openPrice, closePx, closeLots, closeComm, d);
    const closeTimeSec =
      st.chart_ms && st.chart_ms > 0 ? Math.floor(st.chart_ms / 1000) : Number(st.utc_sec) || pos.openTimeSec;
    const closeUtcSec = Number(st.utc_sec) || pos.openUtcSec;

    const closed = {
      ...pos,
      ticket: isPartial ? nextTicket++ : pos.ticket,
      parentTicket: isPartial ? pos.ticket : undefined,
      lots: closeLots,
      commission: pnl.commission,
      closePrice: closePx,
      closeTimeSec,
      closeUtcSec,
      priceDiff: pnl.priceDiff,
      points: pnl.points,
      grossPnl: pnl.grossPnl,
      netPnl: pnl.netPnl,
      netDiff: pnl.netPnl !== null ? pnl.netPnl : pnl.priceDiff,
      pnlBasis: pnl.pnlBasis,
      reason: reason || (isPartial ? "partial" : "manual")
    };

    if (isPartial) {
      pos.lots = Math.round((pos.lots - closeLots) * 10000) / 10000;
      pos.commission = Math.max(0, Math.round((pos.commission - closeComm) * 100) / 100);
    } else {
      openPositions.splice(idx, 1);
    }
    closedTrades.push(closed);
    persist();
    ctx.emit("session.dirty", { reason: "trade.close", ticket: closed.ticket });
    ctx.emit("trade.closed", closed);
    scheduleDeferredSnap(`exit_${closed.ticket}`, {
      visibility: "spoiler",
      ticket: closed.ticket,
      netPnl: closed.netPnl,
      points: closed.points,
      reason: closed.reason
    });
    syncScene();
    renderUi();
    const resTag =
      closed.netPnl !== null ? `${closed.netPnl >= 0 ? "+" : ""}${closed.netPnl}` : `${closed.points >= 0 ? "+" : ""}${closed.points} pts`;
    ctx.notice(`Closed #${closed.ticket} (${closed.reason}): ${resTag}`);
    return closed;
  };

  const modifyPosition = (ticket, patch) => {
    const pos = openPositions.find((p) => p.ticket === ticket);
    if (!pos) return null;
    const st = ctx.replay.state() || {};
    const q = resolveFillQuote(pos.side, st.bid || pos.openPrice, st.ask || pos.openPrice, pos.digits);
    const curPx = pos.side === "buy" ? q.bid : q.ask;
    if (patch.sl !== undefined) {
      const nextSl = patch.sl === null ? null : Number(patch.sl);
      if (nextSl !== null && (!Number.isFinite(nextSl) || nextSl <= 0)) return null;
      if (nextSl !== null && st.bid > 0) {
        if (pos.side === "buy" && nextSl >= curPx) {
          ctx.notice(`Rejected SL for BUY #${ticket}: SL must be below ${curPx.toFixed(pos.digits)}`);
          return null;
        }
        if (pos.side === "sell" && nextSl <= curPx) {
          ctx.notice(`Rejected SL for SELL #${ticket}: SL must be above ${curPx.toFixed(pos.digits)}`);
          return null;
        }
      }
      pos.sl = nextSl;
    }
    if (patch.tp !== undefined) {
      const nextTp = patch.tp === null ? null : Number(patch.tp);
      if (nextTp !== null && (!Number.isFinite(nextTp) || nextTp <= 0)) return null;
      if (nextTp !== null && st.bid > 0) {
        if (pos.side === "buy" && nextTp <= curPx) {
          ctx.notice(`Rejected TP for BUY #${ticket}: TP must be above ${curPx.toFixed(pos.digits)}`);
          return null;
        }
        if (pos.side === "sell" && nextTp >= curPx) {
          ctx.notice(`Rejected TP for SELL #${ticket}: TP must be below ${curPx.toFixed(pos.digits)}`);
          return null;
        }
      }
      pos.tp = nextTp;
    }
    persist();
    ctx.emit("session.dirty", { reason: "trade.modify", ticket });
    ctx.emit("trade.modified", pos);
    syncScene();
    renderUi();
    return pos;
  };

  const closeAll = () => {
    const ids = openPositions.map((p) => p.ticket);
    return ids.map((id) => closePosition(id, "close_all")).filter(Boolean);
  };

  const renderUi = () => {
    const lock = getLockStatus();
    const st = ctx.replay.state() || {};
    const d = normalizeDigits(st.digits);
    const hasQuote = st.bid && st.bid > 0;
    const q = hasQuote ? resolveFillQuote("buy", st.bid, st.ask, d) : null;
    const spreadTxt = q ? `${Math.round((q.ask - q.bid) / q.point)} pts` : "--";

    if (barMode === "webview") {
      ctx.ui.render("trade-bar", {
        kind: "stack",
        direction: "row",
        gap: 4,
        children: [
          {
            kind: "button",
            id: "pt-buy",
            label: "Buy",
            variant: "primary",
            disabled: lock.locked,
            title: lock.locked ? "MetaQuotes Demo account required" : q ? `Buy @ ${q.ask.toFixed(d)}` : "Buy",
            action: "buy"
          },
          {
            kind: "button",
            id: "pt-sell",
            label: "Sell",
            variant: "secondary",
            disabled: lock.locked,
            title: lock.locked ? "MetaQuotes Demo account required" : q ? `Sell @ ${q.bid.toFixed(d)}` : "Sell",
            action: "sell"
          },
          {
            kind: "button",
            id: "pt-close",
            label: `Close (${openPositions.length})`,
            variant: "secondary",
            disabled: openPositions.length === 0,
            action: "close_all"
          }
        ]
      });
    } else {
      ctx.ui.render("trade-bar", {
        kind: "button",
        id: "pt-toggle-hud",
        label: lock.locked ? `Sim Locked` : `Sim (${openPositions.length})`,
        title: lock.locked
          ? "Paper Trader locked: connect MT5 to a MetaQuotes Demo account"
          : "Canvas HUD active on MT5 chart — click to force refresh",
        variant: "secondary",
        action: "sync_hud"
      });
    }

    const posRows = openPositions.map((pos) => {
      const pq = hasQuote && st.symbol === pos.symbol ? resolveFillQuote(pos.side, st.bid, st.ask, pos.digits) : null;
      const fl = pq ? calcPnl(pos.side, pos.openPrice, pq.closePx, pos.lots, pos.commission, pos.digits) : null;
      const flTxt = fl ? (fl.netPnl !== null ? `${fl.netPnl >= 0 ? "+" : ""}${fl.netPnl}` : `${fl.points >= 0 ? "+" : ""}${fl.points}p`) : "--";
      return {
        id: String(pos.ticket),
        cells: [
          `#${pos.ticket} ${pos.side.toUpperCase()}`,
          `${pos.lots} @ ${pos.openPrice.toFixed(pos.digits)}`,
          `SL:${pos.sl ? pos.sl.toFixed(pos.digits) : "-"} TP:${pos.tp ? pos.tp.toFixed(pos.digits) : "-"}`,
          flTxt
        ],
        action: "close-one",
        actionLabel: "Close"
      };
    });

    const histRows = closedTrades.slice(-20).reverse().map((trd) => {
      const vTxt = trd.netPnl !== null && trd.netPnl !== undefined
        ? `${trd.netPnl >= 0 ? "+" : ""}${trd.netPnl}`
        : `${trd.points >= 0 ? "+" : ""}${trd.points}p`;
      return {
        id: String(trd.ticket),
        cells: [
          `#${trd.ticket} ${trd.side.toUpperCase()}`,
          `${trd.openPrice.toFixed(trd.digits)} -> ${trd.closePrice.toFixed(trd.digits)}`,
          trd.reason || "manual",
          vTxt
        ]
      };
    });

    const warnBanner =
      lock.reason === "real_account"
        ? "LOCKED: Real MT5 account detected. Switch to a MetaQuotes Demo account immediately."
        : lock.reason === "missing_telemetry"
          ? "LOCKED: Waiting for MT5 account status (connect MT5 bridge to a MetaQuotes Demo account)."
          : lock.reason === "unsupported_mode"
            ? "LOCKED: Paper Trader allows MetaQuotes Demo accounts only."
            : `DEMO READY (${lock.account.server || "MetaQuotes Demo"}) · OrderSend = 0 · Bid/Ask: ${q ? `${q.bid.toFixed(d)} / ${q.ask.toFixed(d)}` : "--"} (${spreadTxt})`;

    ctx.ui.render("trader-settings", {
      kind: "stack",
      direction: "column",
      gap: 10,
      children: [
        {
          kind: "badge",
          id: "pt-lock-badge",
          text: warnBanner,
          tone: lock.locked ? "negative" : "positive"
        },
        {
          kind: "stack",
          direction: "row",
          gap: 6,
          children: [
            { kind: "button", id: "pt-ticket-buy", label: "Buy Market", variant: "primary", disabled: lock.locked, action: "buy" },
            { kind: "button", id: "pt-ticket-sell", label: "Sell Market", variant: "secondary", disabled: lock.locked, action: "sell" },
            { kind: "button", id: "pt-ticket-be", label: "All to BE", variant: "secondary", disabled: openPositions.length === 0, action: "all-be" },
            { kind: "button", id: "pt-ticket-close", label: `Close All (${openPositions.length})`, variant: "secondary", disabled: openPositions.length === 0, action: "close_all" }
          ]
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
          kind: "stack",
          direction: "row",
          gap: 8,
          children: [
            { kind: "input", id: "pt-lots", label: "Default Lots", value: lotsDraft, inputType: "number", action: "set-lots" },
            { kind: "input", id: "pt-risk", label: "Risk % (0=fixed lot)", value: riskPctDraft, inputType: "number", action: "set-risk" },
            { kind: "input", id: "pt-sl-pts", label: "Default SL (pts)", value: defaultSlPtsDraft, inputType: "number", action: "set-sl-pts" },
            { kind: "input", id: "pt-tp-pts", label: "Default TP (pts)", value: defaultTpPtsDraft, inputType: "number", action: "set-tp-pts" }
          ]
        },
        {
          kind: "checkbox",
          id: "pt-fixed-sp",
          label: "Override spread with custom fixed spread (points)",
          checked: useFixedSpread,
          action: "toggle-fixed-spread"
        },
        {
          kind: "stack",
          direction: "row",
          gap: 8,
          children: [
            { kind: "input", id: "pt-sp-pts", label: "Fixed Spread (pts)", value: fixedSpreadDraft, inputType: "number", action: "set-fixed-spread" },
            { kind: "input", id: "pt-comm", label: "Commission / lot (round-turn)", value: commDraft, inputType: "number", action: "set-comm" }
          ]
        },
        {
          kind: "checkbox",
          id: "pt-autosnap",
          label: "Capture chart snapshot on entry/exit (deferred, opt-in)",
          checked: autoSnapOnTrade,
          action: "toggle-autosnap"
        },
        {
          kind: "text",
          text: `Open positions (${openPositions.length})`,
          muted: false
        },
        ...(posRows.length > 0
          ? [{ kind: "row-list", id: "pt-open-list", rows: posRows }]
          : [{ kind: "text", text: "No open positions.", muted: true }]),
        {
          kind: "text",
          text: `Closed simulated trades (${closedTrades.length})`,
          muted: false
        },
        ...(histRows.length > 0
          ? [{ kind: "row-list", id: "pt-closed-list", rows: histRows }]
          : [{ kind: "text", text: "No closed simulated trades yet.", muted: true }])
      ]
    });
  };

  ctx.provide("trader@1", {
    openOrder,
    closePosition,
    modifyPosition,
    closeAll,
    getState: () => ({
      barMode,
      useFixedSpread,
      fixedSpreadPts,
      commissionPerLot,
      defaultLots,
      defaultSlPts,
      defaultTpPts,
      riskPct,
      showSetupOnChart,
      openPositions: [...openPositions],
      closedTrades: [...closedTrades],
      lockStatus: getLockStatus(),
      realAccountLocked: getLockStatus().locked
    }),
    setShowSetupOnChart: (enabled) => {
      showSetupOnChart = Boolean(enabled);
      persist();
      syncScene();
    }
  });

  ctx.on("scene.action", (evt) => {
    if (!evt || !evt.element_id) return;
    if (evt.element_id === "paper-trader.buy") openOrder("buy");
    else if (evt.element_id === "paper-trader.sell") openOrder("sell");
    else if (evt.element_id === "paper-trader.close_all") closeAll();
  });

  ctx.on("chart.opened", () => syncScene());
  ctx.on("chart.templateApplied", () => syncScene());
  ctx.on("scene.reset", () => syncScene());
  ctx.on("account.infoUpdated", () => renderUi());
  ctx.on("symbol.specUpdated", () => renderUi());

  ctx.on("chart.objectDragged", (evt) => {
    if (!evt || !evt.object_name) return;
    const px = Number(evt.price);
    if (!Number.isFinite(px) || px <= 0) return;
    const mSl = SL_RE.exec(evt.object_name);
    const mTp = TP_RE.exec(evt.object_name);
    if (mSl) {
      modifyPosition(Number(mSl[1]), { sl: px });
    } else if (mTp) {
      modifyPosition(Number(mTp[1]), { tp: px });
    }
  });

  ctx.on("chart.objectDeleted", (evt) => {
    if (!evt || !evt.object_name) return;
    const mSl = SL_RE.exec(evt.object_name);
    const mTp = TP_RE.exec(evt.object_name);
    if (mSl) {
      modifyPosition(Number(mSl[1]), { sl: null });
    } else if (mTp) {
      modifyPosition(Number(mTp[1]), { tp: null });
    }
  });

  // Evaluate SL/TP hits cleanly on real tick batches using min/max extremes, fixed spread, and symbol match
  ctx.on("tick.batch", (batch) => {
    if (!batch || Number(batch.count) <= 0 || openPositions.length === 0) return;
    const d = normalizeDigits(batch.digits);
    const pt = Math.pow(10, -d);
    const rawMinBid = Number(batch.min_bid ?? batch.last_bid) || 0;
    const rawMaxBid = Number(batch.max_bid ?? batch.last_bid) || 0;
    if (rawMinBid <= 0) return;
    const rawMinAsk = Math.max(rawMinBid, Number(batch.min_ask ?? batch.last_ask) || rawMinBid);
    const rawMaxAsk = Math.max(rawMaxBid, Number(batch.max_ask ?? batch.last_ask) || rawMaxBid);
    const fixedSp = useFixedSpread ? Math.max(0, Number(fixedSpreadPts) || 0) * pt : null;
    const minAsk = fixedSp !== null ? rawMinBid + fixedSp : rawMinAsk;
    const maxAsk = fixedSp !== null ? rawMaxBid + fixedSp : rawMaxAsk;

    const toClose = [];
    for (const pos of openPositions) {
      if (batch.symbol && pos.symbol && pos.symbol !== batch.symbol) continue;
      // Conservative SL-first check across intra-batch extremes
      if (pos.sl && pos.sl > 0) {
        if (pos.side === "buy" && rawMinBid <= pos.sl) {
          toClose.push({ ticket: pos.ticket, reason: "SL", fill: Math.min(pos.sl, Number(batch.last_bid) <= pos.sl ? Number(batch.last_bid) : pos.sl) });
          continue;
        }
        if (pos.side === "sell" && maxAsk >= pos.sl) {
          const lastA = fixedSp !== null ? Number(batch.last_bid) + fixedSp : Math.max(Number(batch.last_bid), Number(batch.last_ask) || 0);
          toClose.push({ ticket: pos.ticket, reason: "SL", fill: Math.max(pos.sl, lastA >= pos.sl ? lastA : pos.sl) });
          continue;
        }
      }
      if (pos.tp && pos.tp > 0) {
        if (pos.side === "buy" && rawMaxBid >= pos.tp) {
          toClose.push({ ticket: pos.ticket, reason: "TP", fill: pos.tp });
        } else if (pos.side === "sell" && minAsk <= pos.tp) {
          toClose.push({ ticket: pos.ticket, reason: "TP", fill: pos.tp });
        }
      }
    }
    for (const c of toClose) closePosition(c.ticket, c.reason, c.fill);
  });

  // Safe UTC-only rewind reconciliation: removes future trades AND re-opens trades that were open at target UTC
  ctx.on("after.seek", (evt) => {
    const target = Number(evt && (evt.landed_utc_sec || evt.target_utc_sec)) || 0;
    if (target <= 0) return;
    let changed = false;

    const nextOpen = openPositions.filter((p) => Number(p.openUtcSec) > 0 && Number(p.openUtcSec) <= target);
    if (nextOpen.length !== openPositions.length) changed = true;

    const nextClosed = [];
    for (const c of closedTrades) {
      const oUtc = Number(c.openUtcSec) || 0;
      const cUtc = Number(c.closeUtcSec) || 0;
      if (oUtc > target) {
        changed = true; // Entirely in future
      } else if (cUtc > target) {
        // Trade was open at rewind target: re-open it cleanly!
        changed = true;
        if (!c.parentTicket) {
          nextOpen.push({
            ticket: c.ticket,
            symbol: c.symbol,
            digits: c.digits,
            side: c.side,
            lots: c.lots,
            openPrice: c.openPrice,
            openTimeSec: c.openTimeSec,
            openUtcSec: oUtc,
            sl: c.sl ?? null,
            tp: c.tp ?? null,
            commission: c.commission ?? 0,
            setupId: c.setupId ?? null,
            origin: "simulated"
          });
        }
      } else {
        nextClosed.push(c);
      }
    }

    if (changed) {
      openPositions = nextOpen;
      closedTrades = nextClosed;
      bumpNextTicket();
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
      defaultSlPts,
      defaultTpPts,
      riskPct,
      autoSnapOnTrade,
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
    if (typeof s.fixedSpreadPts === "number") { fixedSpreadPts = s.fixedSpreadPts; fixedSpreadDraft = String(fixedSpreadPts); }
    if (typeof s.commissionPerLot === "number") { commissionPerLot = s.commissionPerLot; commDraft = String(commissionPerLot); }
    if (typeof s.defaultLots === "number") { defaultLots = s.defaultLots; lotsDraft = String(defaultLots); }
    if (typeof s.defaultSlPts === "number") { defaultSlPts = s.defaultSlPts; defaultSlPtsDraft = String(defaultSlPts); }
    if (typeof s.defaultTpPts === "number") { defaultTpPts = s.defaultTpPts; defaultTpPtsDraft = String(defaultTpPts); }
    if (typeof s.riskPct === "number") { riskPct = s.riskPct; riskPctDraft = String(riskPct); }
    if (typeof s.autoSnapOnTrade === "boolean") autoSnapOnTrade = s.autoSnapOnTrade;
    if (typeof s.showSetupOnChart === "boolean") showSetupOnChart = s.showSetupOnChart;
    if (Array.isArray(s.openPositions)) openPositions = s.openPositions;
    if (Array.isArray(s.closedTrades)) closedTrades = s.closedTrades;
    if (typeof s.nextTicket === "number") nextTicket = s.nextTicket;
    bumpNextTicket();
    persist();
    syncScene();
    renderUi();
  });

  const handleAction = (msg) => {
    if (!msg) return;
    if (msg.action === "buy") openOrder("buy");
    else if (msg.action === "sell") openOrder("sell");
    else if (msg.action === "close_all") closeAll();
    else if (msg.action === "sync_hud") { syncScene(); renderUi(); }
    else if (msg.action === "close-one" && msg.rowId) closePosition(Number(msg.rowId), "manual");
    else if (msg.action === "all-be") {
      for (const p of [...openPositions]) modifyPosition(p.ticket, { sl: p.openPrice });
      ctx.notice("Moved eligible positions to Break-Even.");
    } else if (msg.action === "set-bar-mode") {
      barMode = msg.value === "webview" ? "webview" : "canvas";
      persist(); syncScene(); renderUi();
    } else if (msg.action === "toggle-fixed-spread") {
      useFixedSpread = Boolean(msg.checked);
      persist(); renderUi();
    } else if (msg.action === "toggle-autosnap") {
      autoSnapOnTrade = Boolean(msg.checked);
      persist(); renderUi();
    } else if (msg.action === "set-fixed-spread") {
      const n = Number(msg.value);
      fixedSpreadPts = Number.isFinite(n) && n >= 0 ? n : 0;
      fixedSpreadDraft = String(fixedSpreadPts);
      persist(); renderUi();
    } else if (msg.action === "set-comm") {
      const n = Number(msg.value);
      commissionPerLot = Number.isFinite(n) && n >= 0 ? n : 0;
      commDraft = String(commissionPerLot);
      persist(); renderUi();
    } else if (msg.action === "set-lots") {
      const n = Number(msg.value);
      defaultLots = Number.isFinite(n) && n >= 0.01 ? n : defaultLots;
      lotsDraft = String(defaultLots);
      persist(); renderUi();
    } else if (msg.action === "set-risk") {
      const n = Number(msg.value);
      riskPct = Number.isFinite(n) && n >= 0 ? Math.min(100, n) : 0;
      riskPctDraft = String(riskPct);
      persist(); renderUi();
    } else if (msg.action === "set-sl-pts") {
      const n = Number(msg.value);
      defaultSlPts = Number.isFinite(n) && n >= 0 ? n : 0;
      defaultSlPtsDraft = String(defaultSlPts);
      persist(); renderUi();
    } else if (msg.action === "set-tp-pts") {
      const n = Number(msg.value);
      defaultTpPts = Number.isFinite(n) && n >= 0 ? n : 0;
      defaultTpPtsDraft = String(defaultTpPts);
      persist(); renderUi();
    }
  };

  ctx.ui.onMessage("trade-bar", handleAction);
  ctx.ui.onMessage("trader-settings", handleAction);

  ctx.effect(() => {
    syncScene();
    renderUi();
  });
}
