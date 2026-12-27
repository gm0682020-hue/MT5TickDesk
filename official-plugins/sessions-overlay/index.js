function hmsToMin(hms) {
  const p = String(hms || "00:00:00").split(":").map(Number);
  return (p[0] || 0) * 60 + (p[1] || 0);
}

function parseHmToMin(hm, fallback) {
  const m = /^([01]\d|2[0-3]):([0-5]\d)$/.exec(String(hm || "").trim());
  if (!m) return fallback;
  return Number(m[1]) * 60 + Number(m[2]);
}

function isWeekendDateIso(dateIso) {
  const p = String(dateIso || "").split("-").map(Number);
  if (p.length !== 3) return false;
  const dow = new Date(Date.UTC(p[0], p[1] - 1, p[2])).getUTCDay();
  return dow === 0 || dow === 6;
}

/** Finds exact UTC epoch for `localTodMin` on `dateIso` in an IANA zone (DST-aware). */
function ianaTodToUtc(ctx, dateIso, ianaZone, localTodMin) {
  const parts = String(dateIso).split("-").map(Number);
  const baseUtc = Math.floor(Date.UTC(parts[0], parts[1] - 1, parts[2], 0, 0, 0) / 1000) + localTodMin * 60;
  const c1 = ctx.tz.convert(baseUtc, ianaZone);
  let utc = baseUtc - (c1.offset_minutes || 0) * 60;
  const c2 = ctx.tz.convert(utc, ianaZone);
  if (hmsToMin(c2.time_hms) !== localTodMin || c2.offset_minutes !== c1.offset_minutes) {
    utc = baseUtc - (c2.offset_minutes || 0) * 60;
  }
  return utc;
}

const DEFAULT_SESSIONS = [
  { id: "asia", name: "Asia", zone: "Asia/Tokyo", open: "09:00", close: "18:00", color: "#6B7280" },
  { id: "london", name: "London", zone: "Europe/London", open: "08:00", close: "17:00", color: "#047857" },
  { id: "ny", name: "NY", zone: "America/New_York", open: "08:00", close: "17:00", color: "#B45309" }
];

export default function apply(ctx) {
  let drawLines = Boolean(ctx.storage.get("drawLines"));
  let drawBoxes = Boolean(ctx.storage.get("drawBoxes"));
  let excludeWeekends = ctx.storage.get("excludeWeekends") !== false;
  const storedSessions = ctx.storage.get("sessions");
  let sessions =
    Array.isArray(storedSessions) && storedSessions.length === DEFAULT_SESSIONS.length
      ? storedSessions.map((s, idx) => ({ ...DEFAULT_SESSIONS[idx], ...s }))
      : DEFAULT_SESSIONS.map((s) => ({ ...s }));
  let lastDayKey = null;

  const persist = () => {
    ctx.storage.set("drawLines", drawLines);
    ctx.storage.set("drawBoxes", drawBoxes);
    ctx.storage.set("excludeWeekends", excludeWeekends);
    ctx.storage.set("sessions", sessions);
  };

  const projectUtc = (utcSec) => {
    const tz = ctx.inject("time.projector?");
    if (tz && typeof tz.convertUtc === "function") return tz.convertUtc(utcSec);
    return ctx.tz.convert(utcSec, "NY_CLOSE_EET");
  };

  const updateAt = (utcSec) => {
    if (!utcSec || utcSec <= 0) {
      ctx.ui.render("sessions-pill", { kind: "stack", id: "sess-empty", children: [] });
      return;
    }
    const activeNames = [];
    for (const sess of sessions) {
      const loc = ctx.tz.convert(utcSec, sess.zone);
      if (excludeWeekends && isWeekendDateIso(loc.date_iso)) continue;
      const locMin = hmsToMin(loc.time_hms);
      const oMin = parseHmToMin(sess.open, 8 * 60);
      const cMin = parseHmToMin(sess.close, 17 * 60);
      const isOpen = oMin <= cMin ? (locMin >= oMin && locMin < cMin) : (locMin >= oMin || locMin < cMin);
      if (isOpen) activeNames.push(sess.name);
    }
    ctx.ui.render("sessions-pill", {
      kind: "badge",
      id: "sess-active",
      text: activeNames.length > 0 ? activeNames.join(" · ") : "Off-Hours",
      tone: activeNames.length > 0 ? "neutral" : "warning"
    });

    const cur = projectUtc(utcSec);
    if ((drawLines || drawBoxes) && cur.date_iso !== lastDayKey) {
      lastDayKey = cur.date_iso;
      ctx.chart.clearNamespace(ctx.pluginId);
      const snap = ctx.replay.state() || {};
      const refPrice = Number(snap.bid) > 0 ? Number(snap.bid) : 0;
      const boxHalfBand = refPrice > 0 ? refPrice * 0.005 : 0;

      for (const sess of sessions) {
        // Resolve each session's OWN local calendar date in its target IANA zone (never chart cur.date_iso!)
        const localDateIso = ctx.tz.convert(utcSec, sess.zone).date_iso;
        if (excludeWeekends && isWeekendDateIso(localDateIso)) continue;
        const openMin = parseHmToMin(sess.open, 8 * 60);
        const closeMin = parseHmToMin(sess.close, 17 * 60);
        const openUtc = ianaTodToUtc(ctx, localDateIso, sess.zone, openMin);
        const closeUtc =
          openMin <= closeMin
            ? ianaTodToUtc(ctx, localDateIso, sess.zone, closeMin)
            : ianaTodToUtc(ctx, localDateIso, sess.zone, closeMin) + 86400;
        const openChartSec = projectUtc(openUtc).chart_sec;
        const closeChartSec = projectUtc(closeUtc).chart_sec;

        if (drawLines) {
          ctx.chart.setObject(ctx.pluginId, {
            id: `${sess.id}_open`,
            type: "vline",
            time_chart_sec: openChartSec,
            color: sess.color,
            style: "dot",
            width: 1,
            hidden: true,
            selectable: false,
            back: true,
            text: `${sess.name} Open (${sess.open})`
          });
          ctx.chart.setObject(ctx.pluginId, {
            id: `${sess.id}_close`,
            type: "vline",
            time_chart_sec: closeChartSec,
            color: sess.color,
            style: "dash",
            width: 1,
            hidden: true,
            selectable: false,
            back: true,
            text: `${sess.name} Close (${sess.close})`
          });
        }
        if (drawBoxes && refPrice > 0) {
          ctx.chart.setObject(ctx.pluginId, {
            id: `${sess.id}_box`,
            type: "rect",
            time_chart_sec: openChartSec,
            price: refPrice + boxHalfBand,
            time2_chart_sec: closeChartSec,
            price2: Math.max(0, refPrice - boxHalfBand),
            color: sess.color,
            width: 1,
            hidden: true,
            selectable: false,
            back: true,
            text: `${sess.name} ${sess.open}-${sess.close}`
          });
        }
      }
    } else if (!drawLines && !drawBoxes && lastDayKey !== null) {
      lastDayKey = null;
      ctx.chart.clearNamespace(ctx.pluginId);
    }
  };

  const renderSettings = () => {
    const children = [
      {
        kind: "checkbox",
        id: "sess-lines",
        label: "Draw Asia / London / NY open & close hairlines on MT5 chart (DST-aware)",
        checked: drawLines,
        action: "toggle-lines"
      },
      {
        kind: "checkbox",
        id: "sess-boxes",
        label: "Draw shaded session window boxes (rect) on MT5 chart",
        checked: drawBoxes,
        action: "toggle-boxes"
      },
      {
        kind: "checkbox",
        id: "sess-no-wknd",
        label: "Exclude weekends (Sat/Sun in session timezone)",
        checked: excludeWeekends,
        action: "toggle-weekends"
      }
    ];
    for (const s of sessions) {
      children.push({
        kind: "stack",
        direction: "row",
        gap: 6,
        children: [
          { kind: "input", id: `sess-open-${s.id}`, label: `${s.name} Open`, value: s.open, action: `set-open:${s.id}` },
          { kind: "input", id: `sess-close-${s.id}`, label: `${s.name} Close`, value: s.close, action: `set-close:${s.id}` },
          { kind: "input", id: `sess-color-${s.id}`, label: `${s.name} Color`, value: s.color, action: `set-color:${s.id}` }
        ]
      });
    }
    ctx.ui.render("sessions-settings", {
      kind: "stack",
      direction: "column",
      gap: 10,
      children
    });
  };

  const onSettingsMsg = (msg) => {
    if (!msg || typeof msg !== "object") return;
    if (msg.action === "toggle-lines") {
      drawLines = Boolean(msg.checked);
    } else if (msg.action === "toggle-boxes") {
      drawBoxes = Boolean(msg.checked);
    } else if (msg.action === "toggle-weekends") {
      excludeWeekends = Boolean(msg.checked);
    } else if (typeof msg.action === "string" && msg.action.startsWith("set-open:")) {
      const id = msg.action.slice(9);
      const target = sessions.find((s) => s.id === id);
      const val = String(msg.value || "").trim();
      if (target && /^([01]\d|2[0-3]):[0-5]\d$/.test(val)) {
        target.open = val;
      } else {
        ctx.notice("Invalid open time (use HH:MM, 00:00-23:59)");
        return;
      }
    } else if (typeof msg.action === "string" && msg.action.startsWith("set-close:")) {
      const id = msg.action.slice(10);
      const target = sessions.find((s) => s.id === id);
      const val = String(msg.value || "").trim();
      if (target && /^([01]\d|2[0-3]):[0-5]\d$/.test(val)) {
        target.close = val;
      } else {
        ctx.notice("Invalid close time (use HH:MM, 00:00-23:59)");
        return;
      }
    } else if (typeof msg.action === "string" && msg.action.startsWith("set-color:")) {
      const id = msg.action.slice(10);
      const target = sessions.find((s) => s.id === id);
      const val = String(msg.value || "").trim();
      if (target && /^#[0-9a-fA-F]{6}$/.test(val)) {
        target.color = val;
      } else {
        ctx.notice("Invalid color (use #RRGGBB)");
        return;
      }
    } else {
      return;
    }
    persist();
    lastDayKey = null;
    if (!drawLines && !drawBoxes) ctx.chart.clearNamespace(ctx.pluginId);
    const snap = ctx.replay.state();
    updateAt(snap ? snap.utc_sec : 0);
    renderSettings();
  };

  ctx.effect(() => {
    const disposers = [];
    const track = (d) => { if (typeof d === "function") disposers.push(d); };
    track(ctx.ui.onMessage("sessions-settings", onSettingsMsg));
    track(ctx.on("tick.batch", (b) => updateAt(b ? b.last_utc_sec : 0)));
    track(ctx.on("replay.state", (e) => updateAt(e ? e.utc_sec : 0)));
    track(ctx.filter("session.collect", (snap) => {
      if (!snap || typeof snap !== "object") return snap;
      snap.plugins = snap.plugins || {};
      snap.plugins[ctx.pluginId] = { drawLines, drawBoxes, excludeWeekends, sessions };
      return snap;
    }));
    track(ctx.on("session.restore", (snap) => {
      const saved = snap && snap.plugins && snap.plugins[ctx.pluginId];
      if (!saved || typeof saved !== "object") return;
      if (typeof saved.drawLines === "boolean") drawLines = saved.drawLines;
      if (typeof saved.drawBoxes === "boolean") drawBoxes = saved.drawBoxes;
      if (typeof saved.excludeWeekends === "boolean") excludeWeekends = saved.excludeWeekends;
      if (Array.isArray(saved.sessions) && saved.sessions.length > 0) sessions = saved.sessions;
      persist();
      lastDayKey = null;
      renderSettings();
      const st = ctx.replay.state();
      updateAt(st ? st.utc_sec : 0);
    }));
    track(ctx.on("timezone.changed", () => {
      lastDayKey = null;
      const snap = ctx.replay.state();
      updateAt(snap ? snap.utc_sec : 0);
    }));
    renderSettings();
    const snap = ctx.replay.state();
    updateAt(snap ? snap.utc_sec : 0);
    return () => {
      for (const d of disposers) {
        try { d(); } catch (_e) { /* ignore */ }
      }
      ctx.chart.clearNamespace(ctx.pluginId);
    };
  });
}
