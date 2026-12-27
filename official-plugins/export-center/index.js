function escHtml(s) {
  return String(s == null ? "" : s).replace(/[&<>"']/g, (ch) => ({
    "&": "&amp;",
    "<": "&lt;",
    ">": "&gt;",
    "\"": "&quot;",
    "'": "&#39;"
  }[ch]));
}

function csvCell(v) {
  if (typeof v === "number" && Number.isFinite(v)) {
    return String(v);
  }
  let s = String(v == null ? "" : v);
  // Allow valid negative numbers (e.g. "-1.5", "-20.00") without spreadsheet formula prefix
  const isNegativeNum = /^-\d+(?:\.\d+)?$/.test(s.trim());
  if (!isNegativeNum && /^[=+\-@\t\r]/.test(s)) {
    s = "'" + s;
  }
  if (/[",\r\n]/.test(s)) {
    return `"${s.replace(/"/g, "\"\"")}"`;
  }
  return s;
}

const WEEKDAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

function weekdayFromDateIso(dateIso) {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(dateIso || ""));
  if (!m) return "Unknown";
  const dt = new Date(Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3])));
  return WEEKDAYS[dt.getUTCDay()] || "Unknown";
}

function resolveTradeR(t, setupDefaults) {
  if (t.extra && typeof t.extra.r_multiple === "number" && Number.isFinite(t.extra.r_multiple)) {
    return t.extra.r_multiple;
  }
  const res = String(t.result || "").toUpperCase();
  if (res === "BE") return 0;
  if (res === "SL") return -1;
  if (res === "TP" && setupDefaults && Array.isArray(t.setups)) {
    for (const sName of t.setups) {
      const def = setupDefaults[String(sName)];
      if (typeof def === "number" && Number.isFinite(def)) return def;
    }
  }
  return null;
}

function computeScorecard(trades, setupDefaults) {
  let tpCount = 0;
  let slCount = 0;
  let beCount = 0;
  let missedCount = 0;
  let buyCount = 0;
  let sellCount = 0;
  let totalR = 0;
  let rCount = 0;
  let missingRCount = 0;
  let grossWinR = 0;
  let grossLossR = 0;
  let winRCount = 0;
  let lossRCount = 0;
  let cumR = 0;
  let peakR = 0;
  let maxDrawdownR = 0;
  let curWinStreak = 0;
  let curLossStreak = 0;
  let maxWinStreak = 0;
  let maxLossStreak = 0;
  const equity = [{ seq: 0, date: "", value: 0 }];

  let pnlCount = 0;
  let cumPnl = 0;
  let peakPnl = 0;
  let maxDrawdownPnl = 0;
  let grossWinPnl = 0;
  let grossLossPnl = 0;
  const pnlEquity = [{ seq: 0, date: "", value: 0 }];

  const bySetup = new Map();
  const byDay = new Map();

  for (const t of trades) {
    const res = String(t.result || "").toUpperCase();
    const missed = Boolean(t.extra && t.extra.missed);
    if (missed) missedCount += 1;
    if (res === "TP") {
      tpCount += 1;
      curWinStreak += 1;
      curLossStreak = 0;
      if (curWinStreak > maxWinStreak) maxWinStreak = curWinStreak;
    } else if (res === "SL") {
      slCount += 1;
      curLossStreak += 1;
      curWinStreak = 0;
      if (curLossStreak > maxLossStreak) maxLossStreak = curLossStreak;
    } else if (res === "BE") {
      beCount += 1;
      curWinStreak = 0;
      curLossStreak = 0;
    }

    const dir = String(t.direction || "").toLowerCase();
    if (dir === "buy" || dir === "long") buyCount += 1;
    else if (dir === "sell" || dir === "short") sellCount += 1;

    const stepDelta = resolveTradeR(t, setupDefaults);
    if (stepDelta === null) {
      missingRCount += 1;
    } else {
      rCount += 1;
      totalR += stepDelta;
      cumR += stepDelta;
      if (cumR > peakR) peakR = cumR;
      const dd = peakR - cumR;
      if (dd > maxDrawdownR) maxDrawdownR = dd;
      if (stepDelta > 0) { grossWinR += stepDelta; winRCount += 1; }
      else if (stepDelta < 0) { grossLossR += Math.abs(stepDelta); lossRCount += 1; }
      equity.push({ seq: t.seq, date: t.replay_date, value: Math.round(cumR * 100) / 100 });
    }

    const np = t.extra && typeof t.extra.netPnl === "number" && Number.isFinite(t.extra.netPnl) ? t.extra.netPnl : null;
    if (np !== null) {
      pnlCount += 1;
      cumPnl += np;
      if (cumPnl > peakPnl) peakPnl = cumPnl;
      const ddP = peakPnl - cumPnl;
      if (ddP > maxDrawdownPnl) maxDrawdownPnl = ddP;
      if (np > 0) grossWinPnl += np;
      else if (np < 0) grossLossPnl += Math.abs(np);
      pnlEquity.push({ seq: t.seq, date: t.replay_date, value: Math.round(cumPnl * 100) / 100 });
    }

    const setups = Array.isArray(t.setups) && t.setups.length > 0 ? t.setups : ["Unspecified"];
    for (const sName of setups) {
      const sKey = String(sName);
      if (!bySetup.has(sKey)) bySetup.set(sKey, { name: sKey, total: 0, tp: 0, sl: 0, be: 0 });
      const b = bySetup.get(sKey);
      b.total += 1;
      if (res === "TP") b.tp += 1;
      else if (res === "SL") b.sl += 1;
      else if (res === "BE") b.be += 1;
    }

    const dow = weekdayFromDateIso(t.replay_date);
    if (!byDay.has(dow)) byDay.set(dow, { day: dow, total: 0, tp: 0, sl: 0, be: 0 });
    const dBucket = byDay.get(dow);
    dBucket.total += 1;
    if (res === "TP") dBucket.tp += 1;
    else if (res === "SL") dBucket.sl += 1;
    else if (res === "BE") dBucket.be += 1;
  }

  const decided = tpCount + slCount;
  const winRate = decided > 0 ? Math.round((tpCount / decided) * 1000) / 10 : 0;
  const hasAnyR = rCount > 0;
  const rComplete = missingRCount === 0 && trades.length > 0;
  const profitFactor =
    hasAnyR && grossLossR > 0
      ? Math.round((grossWinR / grossLossR) * 100) / 100
      : pnlCount > 0 && grossLossPnl > 0
        ? Math.round((grossWinPnl / grossLossPnl) * 100) / 100
        : null;

  return {
    totalTrades: trades.length,
    decidedTrades: decided,
    winRate,
    tpCount,
    slCount,
    beCount,
    missedCount,
    buyCount,
    sellCount,
    hasR: hasAnyR,
    rComplete,
    rCoveredCount: rCount,
    rCoverageLabel: `${rCount}/${trades.length}`,
    missingRCount,
    totalR: hasAnyR ? Math.round(totalR * 100) / 100 : null,
    expectancyR: hasAnyR ? Math.round((totalR / rCount) * 100) / 100 : null,
    avgWinR: winRCount > 0 ? Math.round((grossWinR / winRCount) * 100) / 100 : null,
    avgLossR: lossRCount > 0 ? Math.round((-grossLossR / lossRCount) * 100) / 100 : null,
    maxDrawdownR: hasAnyR ? Math.round(maxDrawdownR * 100) / 100 : null,
    profitFactor,
    maxWinStreak,
    maxLossStreak,
    hasPnl: pnlCount > 0,
    pnlCoveredCount: pnlCount,
    totalPnl: pnlCount > 0 ? Math.round(cumPnl * 100) / 100 : null,
    maxDrawdownPnl: pnlCount > 0 ? Math.round(maxDrawdownPnl * 100) / 100 : null,
    pnlEquityCurve: pnlCount > 0 ? pnlEquity : [],
    setupBreakdown: [...bySetup.values()],
    dayBreakdown: [...byDay.values()],
    equityCurve: hasAnyR ? equity : []
  };
}

function buildEquitySvg(points) {
  const w = 720;
  const h = 180;
  const pad = 16;
  if (!points || points.length <= 1) {
    return `<svg viewBox="0 0 ${w} ${h}" width="100%" height="${h}" role="img" aria-label="Equity curve"><line x1="${pad}" y1="${h / 2}" x2="${w - pad}" y2="${h / 2}" stroke="#E5E7EB" stroke-width="1"/></svg>`;
  }
  const vals = points.map((p) => p.value);
  const minV = Math.min(0, ...vals);
  const maxV = Math.max(1, ...vals);
  const span = maxV - minV || 1;
  const xStep = (w - pad * 2) / Math.max(1, points.length - 1);
  const coords = points.map((p, i) => {
    const x = pad + i * xStep;
    const y = h - pad - ((p.value - minV) / span) * (h - pad * 2);
    return [Math.round(x * 10) / 10, Math.round(y * 10) / 10];
  });
  const linePath = coords.map((c, i) => `${i === 0 ? "M" : "L"}${c[0]} ${c[1]}`).join(" ");
  const areaPath = `${linePath} L${coords[coords.length - 1][0]} ${h - pad} L${coords[0][0]} ${h - pad} Z`;
  const zeroY = Math.round((h - pad - ((0 - minV) / span) * (h - pad * 2)) * 10) / 10;

  return `<svg viewBox="0 0 ${w} ${h}" width="100%" height="${h}" role="img" aria-label="Cumulative Equity Curve">
    <defs>
      <linearGradient id="crEqFill" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0%" stop-color="#1A1A1A" stop-opacity="0.14"/>
        <stop offset="100%" stop-color="#1A1A1A" stop-opacity="0.0"/>
      </linearGradient>
    </defs>
    <line x1="${pad}" y1="${zeroY}" x2="${w - pad}" y2="${zeroY}" stroke="#E5E7EB" stroke-dasharray="3 3" stroke-width="1"/>
    <path d="${areaPath}" fill="url(#crEqFill)"/>
    <path d="${linePath}" fill="none" stroke="#1A1A1A" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/>
  </svg>`;
}

function renderPluginSectionHtml(sec) {
  if (sec.kind === "cards" && Array.isArray(sec.data)) {
    const cards = sec.data
      .map((item) => {
        const imgHtml =
          item && typeof item.dataUri === "string" && item.dataUri.startsWith("data:image/")
            ? `<img src="${escHtml(item.dataUri)}" alt="${escHtml(item.label || "Chart Snap")}" style="max-width:100%;border-radius:8px;border:1px solid #E5E7EB;"/>`
            : "";
        return `<div class="snap-card"><div class="mono" style="margin-bottom:6px;">${escHtml(item.replay_date || "")} · ${escHtml(item.symbol || "")} ${escHtml(item.tf || "")}</div>${imgHtml}</div>`;
      })
      .join("");
    return `<section class="card"><div class="card-h">${escHtml(sec.title)}</div><div class="snap-grid">${cards}</div></section>`;
  }
  if (sec.kind === "table" && Array.isArray(sec.data) && sec.data.length > 0 && typeof sec.data[0] === "object") {
    const cols = Object.keys(sec.data[0]);
    const head = cols.map((c) => `<th>${escHtml(c)}</th>`).join("");
    const body = sec.data
      .map((row) => `<tr>${cols.map((c) => `<td>${escHtml(row && row[c] !== undefined ? row[c] : "")}</td>`).join("")}</tr>`)
      .join("");
    return `<section class="card"><div class="card-h">${escHtml(sec.title)}</div><table><thead><tr>${head}</tr></thead><tbody>${body}</tbody></table></section>`;
  }
  if (sec.kind === "html") {
    // Always escape raw plugin HTML to prevent XSS inside standalone report
    return `<section class="card"><div class="card-h">${escHtml(sec.title)}</div><div class="mono" style="white-space:pre-wrap;">${escHtml(typeof sec.data === "string" ? sec.data : JSON.stringify(sec.data, null, 2))}</div></section>`;
  }
  if (sec.kind === "markdown") {
    const lines = String(sec.data == null ? "" : sec.data).split(/\r?\n/);
    const rendered = lines
      .map((line) => {
        if (line.startsWith("### ")) return `<h4>${escHtml(line.slice(4))}</h4>`;
        if (line.startsWith("## ")) return `<h3>${escHtml(line.slice(3))}</h3>`;
        if (line.startsWith("# ")) return `<h2>${escHtml(line.slice(2))}</h2>`;
        if (line.startsWith("- ")) return `<div>&bull; ${escHtml(line.slice(2))}</div>`;
        return `<p style="margin:4px 0;">${escHtml(line)}</p>`;
      })
      .join("");
    return `<section class="card"><div class="card-h">${escHtml(sec.title)}</div>${rendered}</section>`;
  }
  return `<section class="card"><div class="card-h">${escHtml(sec.title)}</div><pre class="mono" style="white-space:pre-wrap;margin:0;">${escHtml(JSON.stringify(sec.data, null, 2))}</pre></section>`;
}

function renderHtmlReport(trades, sections, includeStats, setupDefaults) {
  const stats = includeStats ? computeScorecard(trades, setupDefaults) : null;
  const rLabel = stats && stats.hasR
    ? `${stats.totalR}R (${stats.rCoverageLabel})`
    : stats
      ? `Unknown (${stats.missingRCount} missing R)`
      : "";
  const expLabel = stats && stats.hasR ? `${stats.expectancyR}R` : "";
  const kpiHtml = stats
    ? `<section class="grid">
        <div class="kpi"><div class="k-lbl">Total Trades</div><div class="k-val">${stats.totalTrades}</div></div>
        <div class="kpi"><div class="k-lbl">Win Rate (ex-BE)</div><div class="k-val">${stats.winRate}%</div></div>
        <div class="kpi"><div class="k-lbl">TP / SL / BE</div><div class="k-val">${stats.tpCount} / ${stats.slCount} / ${stats.beCount}</div></div>
        <div class="kpi"><div class="k-lbl">Net R / Expectancy</div><div class="k-val" style="font-size:${stats.hasR ? "18px" : "13px"}">${escHtml(rLabel)}${stats.hasR ? ` · ${escHtml(expLabel)}` : ""}</div></div>
        <div class="kpi"><div class="k-lbl">Profit Factor</div><div class="k-val">${stats.profitFactor !== null ? escHtml(stats.profitFactor) : "-"}</div></div>
        <div class="kpi"><div class="k-lbl">Max Drawdown</div><div class="k-val">${stats.maxDrawdownR !== null ? `${escHtml(stats.maxDrawdownR)}R` : stats.maxDrawdownPnl !== null ? escHtml(stats.maxDrawdownPnl) : "-"}</div></div>
        <div class="kpi"><div class="k-lbl">Avg Win / Avg Loss</div><div class="k-val" style="font-size:16px">${stats.avgWinR !== null ? `${stats.avgWinR}R` : "-"} / ${stats.avgLossR !== null ? `${stats.avgLossR}R` : "-"}</div></div>
        <div class="kpi"><div class="k-lbl">Streaks (W / L)</div><div class="k-val">${stats.maxWinStreak} / ${stats.maxLossStreak}</div></div>
      </section>
      <section class="card">
        <div class="card-h">Cumulative R Curve (${escHtml(stats.rCoverageLabel)} covered)</div>
        ${stats.hasR ? buildEquitySvg(stats.equityCurve) : `<p class="mono" style="color:#6B7280;margin:0;">Unknown — enter R multiple for TP trades (${stats.missingRCount} missing R) or configure per-setup default R.</p>`}
        ${stats.missingRCount > 0 && stats.hasR ? `<p class="mono" style="color:#6B7280;margin:6px 0 0;font-size:11px;">Unknown R on ${stats.missingRCount} trade(s); curve computed over ${stats.rCoverageLabel} covered trades.</p>` : ""}
      </section>
      ${stats.hasPnl ? `<section class="card"><div class="card-h">Net PnL Equity Curve (${stats.totalPnl >= 0 ? "+" : ""}${stats.totalPnl}, ${stats.pnlCoveredCount}/${stats.totalTrades})</div>${buildEquitySvg(stats.pnlEquityCurve)}</section>` : ""}
      <section class="split">
        <div class="card">
          <div class="card-h">Setup Breakdown</div>
          <table><thead><tr><th>Setup</th><th>Trades</th><th>TP</th><th>SL</th><th>BE</th></tr></thead>
          <tbody>${stats.setupBreakdown.map((s) => `<tr><td>${escHtml(s.name)}</td><td class="mono">${s.total}</td><td class="mono">${s.tp}</td><td class="mono">${s.sl}</td><td class="mono">${s.be}</td></tr>`).join("")}</tbody></table>
        </div>
        <div class="card">
          <div class="card-h">Day of Week</div>
          <table><thead><tr><th>Day</th><th>Trades</th><th>TP</th><th>SL</th><th>BE</th></tr></thead>
          <tbody>${stats.dayBreakdown.map((d) => `<tr><td>${escHtml(d.day)}</td><td class="mono">${d.total}</td><td class="mono">${d.tp}</td><td class="mono">${d.sl}</td><td class="mono">${d.be}</td></tr>`).join("")}</tbody></table>
        </div>
      </section>`
    : "";

  const tradeRows = trades
    .map(
      (t) => {
        const resUp = String(t.result || "").toUpperCase();
        const origin = t.origin || "manual";
        const netTxt = t.extra && typeof t.extra.netPnl === "number" ? `${t.extra.netPnl >= 0 ? "+" : ""}${t.extra.netPnl}` : "-";
        return `<tr data-res="${escHtml(resUp)}" data-origin="${escHtml(origin)}" data-setups="${escHtml((t.setups || []).join("|"))}">
        <td class="mono">${escHtml(t.seq)}</td>
        <td class="mono">${escHtml(t.replay_date)}</td>
        <td>${escHtml(origin)}</td>
        <td>${escHtml(t.symbol)}</td>
        <td>${escHtml(t.direction)}</td>
        <td>${escHtml((t.setups || []).join(", "))}</td>
        <td class="res-${escHtml(resUp)}">${escHtml(resUp)}</td>
        <td class="mono">${t.extra && t.extra.r_multiple !== null && t.extra.r_multiple !== undefined ? escHtml(t.extra.r_multiple) : "-"}</td>
        <td class="mono">${escHtml(netTxt)}</td>
        <td>${escHtml((t.extra && t.extra.note) || "")}</td>
      </tr>`;
      }
    )
    .join("");

  const extraSectionsHtml = (sections || [])
    .filter((s) => s.pluginId !== "quick-journal")
    .map(renderPluginSectionHtml)
    .join("");

  return `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>MT5TickDesk Export Report</title>
  <style>
    * { box-sizing: border-box; }
    body { margin: 0; background: #F8F9FA; color: #111827; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; font-size: 13px; }
    header { height: 56px; background: #FFFFFF; border-bottom: 1px solid #E5E7EB; display: flex; align-items: center; justify-content: space-between; padding: 0 24px; }
    .wordmark { font-size: 17px; font-weight: 600; letter-spacing: -0.02em; }
    main { max-width: 1040px; margin: 24px auto; padding: 0 20px; display: flex; flex-direction: column; gap: 16px; }
    .grid { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 12px; }
    .split { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
    .kpi, .card { background: #FFFFFF; border: 1px solid #E5E7EB; border-radius: 12px; padding: 16px; }
    .k-lbl { font-size: 12px; color: #6B7280; margin-bottom: 6px; }
    .k-val { font-size: 22px; font-weight: 600; font-variant-numeric: tabular-nums; }
    .card-h { font-size: 14px; font-weight: 600; margin-bottom: 12px; }
    table { width: 100%; border-collapse: collapse; }
    th, td { text-align: left; padding: 8px 10px; border-bottom: 1px solid #F3F4F6; }
    th { font-size: 11px; color: #6B7280; text-transform: uppercase; letter-spacing: 0.03em; }
    .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-variant-numeric: tabular-nums; }
    .res-TP { color: #047857; font-weight: 600; }
    .res-SL { color: #BE123C; font-weight: 600; }
    .res-BE { color: #B45309; font-weight: 600; }
    .filters { display: flex; gap: 6px; margin-bottom: 10px; }
    .fbtn { border: 1px solid #E5E7EB; background: #FFFFFF; border-radius: 8px; padding: 4px 10px; font-size: 12px; cursor: pointer; }
    .fbtn.active { background: #171717; color: #FFFFFF; border-color: #171717; }
    .snap-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
  </style>
</head>
<body>
  <header>
    <span class="wordmark">MT5TickDesk</span>
    <span class="mono" style="color:#6B7280;">Offline Session Report</span>
  </header>
  <main>
    ${kpiHtml}
    <section class="card">
      <div class="card-h">Chronological Trade Log (Replay Date Only)</div>
      <div class="filters" id="fltBar">
        <button class="fbtn active" data-res="ALL" type="button">All</button>
        <button class="fbtn" data-res="TP" type="button">TP</button>
        <button class="fbtn" data-res="SL" type="button">SL</button>
        <button class="fbtn" data-res="BE" type="button">BE</button>
        <span style="width:1px;background:#E5E7EB;margin:0 4px;"></span>
        <button class="fbtn active" data-origin="ALL" type="button">All Origins</button>
        <button class="fbtn" data-origin="manual" type="button">Manual</button>
        <button class="fbtn" data-origin="simulated" type="button">Simulated</button>
      </div>
      <table>
        <thead><tr><th>#</th><th>Replay Date</th><th>Origin</th><th>Symbol</th><th>Dir</th><th>Setups</th><th>Result</th><th>R</th><th>Net PnL</th><th>Note</th></tr></thead>
        <tbody id="logBody">${tradeRows}</tbody>
      </table>
    </section>
    ${extraSectionsHtml}
  </main>
  <script>
    let activeRes = "ALL";
    let activeOrigin = "ALL";
    const applyFilters = () => {
      document.querySelectorAll("#logBody tr").forEach((tr) => {
        const okRes = activeRes === "ALL" || tr.getAttribute("data-res") === activeRes;
        const okOrig = activeOrigin === "ALL" || tr.getAttribute("data-origin") === activeOrigin;
        tr.style.display = okRes && okOrig ? "" : "none";
      });
    };
    document.querySelectorAll("#fltBar .fbtn[data-res]").forEach((btn) => {
      btn.addEventListener("click", () => {
        document.querySelectorAll("#fltBar .fbtn[data-res]").forEach((b) => b.classList.remove("active"));
        btn.classList.add("active");
        activeRes = btn.getAttribute("data-res") || "ALL";
        applyFilters();
      });
    });
    document.querySelectorAll("#fltBar .fbtn[data-origin]").forEach((btn) => {
      btn.addEventListener("click", () => {
        document.querySelectorAll("#fltBar .fbtn[data-origin]").forEach((b) => b.classList.remove("active"));
        btn.classList.add("active");
        activeOrigin = btn.getAttribute("data-origin") || "ALL";
        applyFilters();
      });
    });
  </script>
</body>
</html>`;
}

function renderCsvReport(trades, sections, includeStats, setupDefaults) {
  const header = ["Seq", "ReplayDate", "Origin", "Symbol", "Direction", "Setups", "Result", "Ticket", "Lots", "OpenPrice", "ClosePrice", "Commission", "NetPnl", "Missed", "RMultiple", "Note"].join(",");
  const rows = trades.map((t) => {
    const ex = t.extra || {};
    const resolvedR =
      ex.r_multiple !== null && ex.r_multiple !== undefined
        ? ex.r_multiple
        : resolveTradeR(t, setupDefaults);
    return [
      csvCell(t.seq),
      csvCell(t.replay_date),
      csvCell(t.origin || "manual"),
      csvCell(t.symbol),
      csvCell(t.direction),
      csvCell((t.setups || []).join("; ")),
      csvCell(String(t.result || "").toUpperCase()),
      csvCell(ex.ticket ?? ""),
      csvCell(ex.lots ?? ""),
      csvCell(ex.openPrice ?? ""),
      csvCell(ex.closePrice ?? ""),
      csvCell(ex.commission ?? ""),
      csvCell(ex.netPnl ?? ""),
      csvCell(Boolean(ex.missed)),
      csvCell(resolvedR !== null && resolvedR !== undefined ? resolvedR : ""),
      csvCell(ex.note || "")
    ].join(",");
  });
  const lines = [header, ...rows];
  if (includeStats) {
    const s = computeScorecard(trades, setupDefaults);
    lines.push("");
    lines.push(["SummaryMetric", "Value"].join(","));
    lines.push([csvCell("TotalTrades"), csvCell(s.totalTrades)].join(","));
    lines.push([csvCell("WinRatePct"), csvCell(s.winRate)].join(","));
    lines.push([csvCell("TP/SL/BE"), csvCell(`${s.tpCount}/${s.slCount}/${s.beCount}`)].join(","));
    lines.push([csvCell("NetR"), csvCell(s.totalR !== null ? s.totalR : "")].join(","));
    lines.push([csvCell("RCoverage"), csvCell(s.rCoverageLabel)].join(","));
    lines.push([csvCell("ProfitFactor"), csvCell(s.profitFactor !== null ? s.profitFactor : "")].join(","));
    lines.push([csvCell("MaxDrawdownR"), csvCell(s.maxDrawdownR !== null ? s.maxDrawdownR : "")].join(","));
    lines.push([csvCell("MaxWinStreak"), csvCell(s.maxWinStreak)].join(","));
    lines.push([csvCell("MaxLossStreak"), csvCell(s.maxLossStreak)].join(","));
    if (s.hasPnl) lines.push([csvCell("TotalNetPnl"), csvCell(s.totalPnl)].join(","));
  }
  const extraSecs = (sections || []).filter((sec) => sec && sec.pluginId !== "quick-journal");
  for (const sec of extraSecs) {
    lines.push("");
    lines.push([csvCell(`Section:${sec.title || sec.pluginId}`), csvCell(sec.kind || "data")].join(","));
    if (Array.isArray(sec.data) && sec.data.length > 0 && typeof sec.data[0] === "object") {
      const cols = Object.keys(sec.data[0]);
      lines.push(cols.map(csvCell).join(","));
      for (const row of sec.data) {
        lines.push(cols.map((c) => csvCell(row && row[c] !== undefined && c !== "dataUri" ? row[c] : c === "dataUri" ? "[embedded]" : "")).join(","));
      }
    } else if (sec.data !== undefined) {
      lines.push(csvCell(typeof sec.data === "string" ? sec.data : JSON.stringify(sec.data)));
    }
  }
  return `\uFEFF${lines.join("\r\n")}\r\n`;
}

function mdEsc(s) {
  return String(s == null ? "" : s).replace(/\|/g, "\\|").replace(/\r?\n/g, " ");
}

function renderMarkdownReport(trades, sections, includeStats, setupDefaults) {
  const lines = ["# MT5TickDesk Export Report", ""];
  if (includeStats) {
    const s = computeScorecard(trades, setupDefaults);
    lines.push("## Summary", "");
    lines.push(`- Total Trades: **${s.totalTrades}**`);
    lines.push(`- Win Rate (ex-BE): **${s.winRate}%** (${s.tpCount} TP / ${s.slCount} SL / ${s.beCount} BE)`);
    lines.push(
      s.hasR
        ? `- Net R: **${s.totalR}R** (Expectancy: **${s.expectancyR}R**)`
        : `- Net R / Expectancy: **Unknown** (${s.missingRCount} trade(s) missing R multiple)`,
      ""
    );
  }
  lines.push("## Trades", "", "| # | Replay Date | Origin | Symbol | Direction | Setups | Result | R | Net PnL |", "|---|---|---|---|---|---|---|---|---|");
  for (const t of trades) {
    const rv = resolveTradeR(t, setupDefaults);
    const np = t.extra && typeof t.extra.netPnl === "number" ? t.extra.netPnl : "-";
    lines.push(`| ${mdEsc(t.seq)} | ${mdEsc(t.replay_date)} | ${mdEsc(t.origin || "manual")} | ${mdEsc(t.symbol)} | ${mdEsc(t.direction)} | ${mdEsc((t.setups || []).join(", "))} | ${mdEsc(String(t.result || "").toUpperCase())} | ${rv === null ? "Unknown" : rv} | ${np} |`);
  }
  const extraSecs = (sections || []).filter((sec) => sec && sec.pluginId !== "quick-journal");
  for (const sec of extraSecs) {
    lines.push("", `## ${mdEsc(sec.title || sec.pluginId)}`, "");
    if (Array.isArray(sec.data) && sec.data.length > 0 && typeof sec.data[0] === "object") {
      const cols = Object.keys(sec.data[0]).filter((c) => c !== "dataUri");
      if (cols.length > 0) {
        lines.push(`| ${cols.map(mdEsc).join(" | ")} |`, `|${cols.map(() => "---").join("|")}|`);
        for (const row of sec.data) {
          lines.push(`| ${cols.map((c) => mdEsc(row && row[c] !== undefined ? row[c] : "")).join(" | ")} |`);
        }
      }
    } else if (typeof sec.data === "string") {
      lines.push(sec.data);
    } else if (sec.data !== undefined) {
      lines.push("```json", JSON.stringify(sec.data, null, 2), "```");
    }
  }
  return `${lines.join("\n")}\n`;
}

export default function apply(ctx) {
  let includeSummaryStats =
    ctx.storage.get("includeSummaryStats") === null
      ? true
      : Boolean(ctx.storage.get("includeSummaryStats"));
  let format = ctx.storage.get("format") || "html";
  let lastExport = ctx.storage.get("lastExport") || null;
  let setupDefaultR = ctx.storage.get("setupDefaultR") || {};
  let previewRevealed = false;

  const isBlindModeActive = () => {
    try {
      const journal = ctx.has("journal@1") ? ctx.inject("journal@1?") : null;
      if (journal && typeof journal.getSchema === "function") {
        const sc = journal.getSchema();
        if (sc && typeof sc.blindMode === "boolean") return sc.blindMode;
      }
      if (journal && typeof journal.getLiveView === "function") {
        const lv = journal.getLiveView();
        if (lv && typeof lv.blind_mode === "boolean") return lv.blind_mode;
      }
    } catch (_) {}
    return false;
  };

  const collectExportData = () => {
    const journal = ctx.has("journal@1") ? ctx.inject("journal@1?") : null;
    const baseTrades = journal && typeof journal.getAllTrades === "function" ? journal.getAllTrades() : [];
    const collected = ctx.applyFilter("export.collect", {
      sections: [],
      trades: baseTrades
    });
    const trades = Array.isArray(collected.trades) ? collected.trades : baseTrades;
    const sections = Array.isArray(collected.sections) ? collected.sections : [];
    return {
      trades,
      sections,
      manualTrades: Array.isArray(collected.manualTrades) ? collected.manualTrades : trades,
      simulatedTrades: Array.isArray(collected.simulatedTrades) ? collected.simulatedTrades : [],
      masterTrades: Array.isArray(collected.masterTrades) ? collected.masterTrades : trades,
      exportScope: collected.exportScope || "master"
    };
  };

  const pushState = () => {
    const { trades, sections } = collectExportData();
    const blindMode = isBlindModeActive();
    const canShowPreview = includeSummaryStats && (!blindMode || previewRevealed);
    const previewStats = canShowPreview ? computeScorecard(trades, setupDefaultR) : null;
    ctx.ui.post("export-panel", {
      type: "state",
      format,
      includeSummaryStats,
      blindMode,
      previewRevealed,
      setupDefaultR,
      tradeCount: trades.length,
      sectionCount: sections.length,
      previewStats,
      lastExport
    });
    ctx.ui.render("export-summary", {
      kind: "stack",
      direction: "row",
      gap: 8,
      children: [
        { kind: "text", text: `${trades.length} trade(s) ready for export`, mono: true },
        { kind: "button", id: "exp-now", label: `Export ${format.toUpperCase()}`, variant: "primary", action: "export-now" }
      ]
    });
  };

  const runExport = (fmt, withStats) => {
    const collected = collectExportData();
    const { trades, sections, manualTrades, simulatedTrades, masterTrades, exportScope } = collected;
    const chosenFmt = fmt || format || "html";
    const useStats = withStats !== undefined ? Boolean(withStats) : includeSummaryStats;
    const extMap = { html: "html", csv: "csv", md: "md", json: "json" };
    const ext = extMap[chosenFmt] || "html";
    const tok = ctx.fs.pickSave(`mt5tickdesk_export.${ext}`, [
      { name: `${ext.toUpperCase()} Report`, extensions: [ext] }
    ]);
    if (!tok) return;

    let content = "";
    if (ext === "html") {
      content = renderHtmlReport(trades, sections, useStats, setupDefaultR);
    } else if (ext === "csv") {
      content = renderCsvReport(trades, sections, useStats, setupDefaultR);
    } else if (ext === "md") {
      content = renderMarkdownReport(trades, sections, useStats, setupDefaultR);
    } else {
      content = JSON.stringify(
        {
          schemaVersion: 2,
          exportScope,
          exportedAtUtc: Math.floor(Date.now() / 1000),
          summary: useStats ? computeScorecard(trades, setupDefaultR) : null,
          setupDefaultR,
          trades,
          manualTrades,
          simulatedTrades,
          masterTrades,
          sections
        },
        null,
        2
      );
    }

    const bytes = new TextEncoder().encode(content);
    ctx.fs.writeAtomic(tok, bytes);
    lastExport = { format: ext, bytes: bytes.length, tradeCount: trades.length };
    ctx.storage.set("lastExport", lastExport);
    ctx.notice(`Exported ${trades.length} trade(s) to ${ext.toUpperCase()}`);
    pushState();
  };

  ctx.effect(() => {
    const d1 = ctx.ui.onMessage("export-summary", (msg) => {
      if (msg && msg.action === "export-now") {
        runExport(format, includeSummaryStats);
      }
    });
    const d2 = ctx.ui.onMessage("export-panel", (msg) => {
      if (!msg || typeof msg !== "object") return;
      if (msg.type === "ready" || msg.type === "refresh") {
        pushState();
      } else if (msg.type === "revealPreview") {
        previewRevealed = Boolean(msg.revealed);
        pushState();
      } else if (msg.type === "setOptions") {
        if (msg.format) format = String(msg.format);
        if (msg.includeSummaryStats !== undefined) includeSummaryStats = Boolean(msg.includeSummaryStats);
        if (msg.setupDefaultR && typeof msg.setupDefaultR === "object") {
          const clean = {};
          for (const [k, v] of Object.entries(msg.setupDefaultR)) {
            const n = Number(v);
            if (Number.isFinite(n)) clean[String(k)] = n;
          }
          setupDefaultR = clean;
          ctx.storage.set("setupDefaultR", setupDefaultR);
        }
        ctx.storage.set("format", format);
        ctx.storage.set("includeSummaryStats", includeSummaryStats);
        pushState();
      } else if (msg.type === "export") {
        runExport(msg.format || format, msg.includeSummaryStats);
      }
    });
    const d3 = ctx.on("journal.changed", pushState);
    pushState();
    return () => {
      if (typeof d1 === "function") try { d1(); } catch (_) {}
      if (typeof d2 === "function") try { d2(); } catch (_) {}
      if (typeof d3 === "function") try { d3(); } catch (_) {}
    };
  });
}
