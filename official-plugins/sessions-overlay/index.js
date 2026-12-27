function hmsToMin(hms) {
  const p = String(hms || "00:00:00").split(":").map(Number);
  return (p[0] || 0) * 60 + (p[1] || 0);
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
      ctx.ui.render("sessions-pill", { kind: "stack", id: "sess-empty", children: [] });
      return;
    }
    const cur = projectUtc(utcSec);
    const curMin = hmsToMin(cur.time_hms);
    const tokyoMin = hmsToMin(ctx.tz.convert(utcSec, "Asia/Tokyo").time_hms);
    const ldnMin = hmsToMin(ctx.tz.convert(utcSec, "Europe/London").time_hms);
    const nyMin = hmsToMin(ctx.tz.convert(utcSec, "America/New_York").time_hms);
    const activeNames = [];
    if (tokyoMin >= 9 * 60 && tokyoMin < 18 * 60) activeNames.push("Asia");
    if (ldnMin >= 8 * 60 && ldnMin < 17 * 60) activeNames.push("London");
    if (nyMin >= 8 * 60 && nyMin < 17 * 60) activeNames.push("NY");
    ctx.ui.render("sessions-pill", {
      kind: "badge",
      id: "sess-active",
      text: activeNames.length > 0 ? activeNames.join(" · ") : "Off-Hours",
      tone: activeNames.length > 0 ? "neutral" : "warning"
    });
    void curMin;
    if (drawLines && cur.date_iso !== lastDayKey) {
      lastDayKey = cur.date_iso;
      const markers = [
        { id: "asia", label: "Asia Open (09:00 JST)", utcSec: ianaTodToUtc(ctx, cur.date_iso, "Asia/Tokyo", 9 * 60), color: "#6B7280" },
        { id: "london", label: "London Open (08:00 LDN)", utcSec: ianaTodToUtc(ctx, cur.date_iso, "Europe/London", 8 * 60), color: "#047857" },
        { id: "ny", label: "NY Open (08:00 NY)", utcSec: ianaTodToUtc(ctx, cur.date_iso, "America/New_York", 8 * 60), color: "#B45309" }
      ];
      for (const m of markers) {
        ctx.chart.setObject(ctx.pluginId, {
          id: m.id,
          type: "vline",
          time_chart_sec: projectUtc(m.utcSec).chart_sec,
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
          label: "Draw subtle Asia / London / NY open hairlines on MT5 chart (DST-aware)",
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
  ctx.on("timezone.changed", () => {
    lastDayKey = null;
    const snap = ctx.replay.state();
    updateAt(snap ? snap.utc_sec : 0);
  });

  ctx.effect(() => {
    renderSettings();
    const snap = ctx.replay.state();
    updateAt(snap ? snap.utc_sec : 0);
    return () => {
      ctx.chart.clearNamespace(ctx.pluginId);
    };
  });
}
