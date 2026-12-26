function hmsToMin(hms) {
  const p = String(hms || "00:00:00").split(":").map(Number);
  return (p[0] || 0) * 60 + (p[1] || 0);
}

function activeSessionsAt(ctx, utcSec) {
  const tyo = hmsToMin(ctx.tz.convert(utcSec, "Asia/Tokyo").time_hms);
  const lon = hmsToMin(ctx.tz.convert(utcSec, "Europe/London").time_hms);
  const ny = hmsToMin(ctx.tz.convert(utcSec, "America/New_York").time_hms);

  const list = [];
  if (tyo >= 540 && tyo < 1080) list.push({ id: "asia", name: "Asia", remMin: 1080 - tyo, color: "#6B7280" });
  if (lon >= 480 && lon < 990) list.push({ id: "london", name: "London", remMin: 990 - lon, color: "#047857" });
  if (ny >= 480 && ny < 1020) list.push({ id: "ny", name: "NY", remMin: 1020 - ny, color: "#B45309" });
  return list;
}

export default function apply(ctx) {
  let drawLines = Boolean(ctx.storage.get("drawLines"));
  let lastDayKey = null;

  const projectUtc = (utcSec) => {
    const tz = ctx.inject("time.projector?");
    if (tz && typeof tz.convertUtc === "function") return tz.convertUtc(utcSec);
    return ctx.tz.convert(utcSec, "NY_CLOSE_EET");
  };

  const updateAt = (utcSec) => {
    if (!utcSec || utcSec <= 0) {
      ctx.ui.render("sessions-pill", { kind: "text", text: "Sessions: --", muted: true });
      return;
    }
    const active = activeSessionsAt(ctx, utcSec);
    const label =
      active.length === 0
        ? "Off-Hours"
        : active.map((s) => `${s.name} ${Math.floor(s.remMin / 60)}h${String(s.remMin % 60).padStart(2, "0")}m`).join(" · ");

    ctx.ui.render("sessions-pill", {
      kind: "badge",
      id: "sess-badge",
      text: label,
      tone: "neutral"
    });

    const cur = projectUtc(utcSec);
    if (drawLines && cur.date_iso !== lastDayKey) {
      lastDayKey = cur.date_iso;
      const parts = cur.date_iso.split("-").map(Number);
      const dayMidnightUtc = Math.floor(Date.UTC(parts[0], parts[1] - 1, parts[2]) / 1000);
      const markers = [
        { id: "asia", label: "Asia Open", chartSec: projectUtc(dayMidnightUtc).chart_sec, color: "#6B7280" },
        { id: "london", label: "London Open", chartSec: projectUtc(dayMidnightUtc + 8 * 3600).chart_sec, color: "#047857" },
        { id: "ny", label: "NY Open", chartSec: projectUtc(dayMidnightUtc + 13 * 3600).chart_sec, color: "#B45309" }
      ];
      for (const m of markers) {
        ctx.chart.setObject(ctx.pluginId, {
          id: m.id,
          type: "vline",
          time_chart_sec: m.chartSec,
          color: m.color,
          style: "dot",
          width: 1,
          hidden: true,
          selectable: false,
          back: true,
          text: m.label
        });
      }
    } else if (!drawLines && lastDayKey !== null) {
      lastDayKey = null;
      ctx.chart.clearNamespace(ctx.pluginId);
    }
  };

  const renderSettings = () => {
    ctx.ui.render("sessions-settings", {
      kind: "stack",
      direction: "column",
      gap: 10,
      children: [
        {
          kind: "checkbox",
          id: "sess-lines",
          label: "Draw subtle Asia / London / NY open hairlines on MT5 chart",
          checked: drawLines,
          action: "toggle-lines"
        }
      ]
    });
  };

  ctx.ui.onMessage("sessions-settings", (msg) => {
    if (msg && msg.action === "toggle-lines") {
      drawLines = Boolean(msg.checked);
      ctx.storage.set("drawLines", drawLines);
      lastDayKey = null;
      if (!drawLines) ctx.chart.clearNamespace(ctx.pluginId);
      const snap = ctx.replay.state();
      updateAt(snap ? snap.utc_sec : 0);
      renderSettings();
    }
  });

  ctx.on("tick.batch", (b) => updateAt(b ? b.last_utc_sec : 0));
  ctx.on("replay.state", (e) => updateAt(e ? e.utc_sec : 0));

  ctx.effect(() => {
    renderSettings();
    const snap = ctx.replay.state();
    updateAt(snap ? snap.utc_sec : 0);
    return () => {
      ctx.chart.clearNamespace(ctx.pluginId);
    };
  });
}
