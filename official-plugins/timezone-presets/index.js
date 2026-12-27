const PRESETS = [
  { value: "NY_CLOSE_EET", label: "NY Close (UTC+2/+3)", shortLabel: "NY Close", iana: "America/New_York", extra: 420 },
  { value: "AMERICA_NEW_YORK", label: "New York (EST/EDT)", shortLabel: "New York", iana: "America/New_York", extra: 0 },
  { value: "EUROPE_LONDON", label: "London (GMT/BST)", shortLabel: "London", iana: "Europe/London", extra: 0 },
  { value: "ASIA_TOKYO", label: "Tokyo (JST)", shortLabel: "Tokyo", iana: "Asia/Tokyo", extra: 0 },
  { value: "UTC", label: "UTC+0", shortLabel: "UTC", iana: "UTC", extra: 0 },
  { value: "CUSTOM_OFFSET", label: "Custom Offset", shortLabel: "Custom", iana: "CUSTOM_OFFSET", extra: 0 }
];

function findPreset(mode) {
  const raw = String(mode || "").trim();
  const up = raw.toUpperCase();
  const byValue = PRESETS.find((p) => p.value.toUpperCase() === up);
  if (byValue) return byValue;
  const byIana = PRESETS.find((p) => p.extra === 0 && p.iana.toUpperCase() === up);
  if (byIana) return byIana;
  return PRESETS[0];
}

function clampCustomOffset(min) {
  const n = Math.trunc(Number(min) || 0);
  return Math.max(-720, Math.min(840, n));
}

function parseDateHmsToEpoch(dateIso, hms) {
  const parts = String(dateIso).split("-").map((x) => Number(x));
  const tparts = String(hms || "00:00:00").split(":").map((x) => Number(x));
  if (parts.length !== 3) return null;
  const ms = Date.UTC(
    parts[0],
    parts[1] - 1,
    parts[2],
    tparts[0] || 0,
    tparts[1] || 0,
    tparts[2] || 0
  );
  return Math.floor(ms / 1000);
}

export default function apply(ctx) {
  let mode = ctx.storage.get("mode") || "NY_CLOSE_EET";
  let customOffsetMinutes = clampCustomOffset(ctx.storage.get("customOffsetMinutes") || 0);
  let projectorDisposer = null;

  const convertUtc = (utcSec) => {
    const preset = findPreset(mode);
    const extra = mode === "CUSTOM_OFFSET" ? customOffsetMinutes : preset.extra;
    const zone = mode === "NY_CLOSE_EET" ? "NY_CLOSE_EET" : preset.iana;
    return ctx.tz.convert(Math.trunc(Number(utcSec) || 0), zone, mode === "CUSTOM_OFFSET" ? extra : 0);
  };

  const resolveChartSecMatches = (chartSec) => {
    const cSec = Math.trunc(Number(chartSec) || 0);
    const p1 = convertUtc(cSec);
    const baseUtc = cSec - p1.offset_minutes * 60;
    const offsets = new Set([p1.offset_minutes]);
    for (const delta of [-7200, -5400, -3600, -1800, 0, 1800, 3600, 5400, 7200]) {
      const probe = convertUtc(baseUtc + delta);
      if (probe && Number.isFinite(probe.offset_minutes)) {
        offsets.add(probe.offset_minutes);
      }
    }
    const matches = [];
    for (const off of offsets) {
      const cand = cSec - off * 60;
      const check = convertUtc(cand);
      if (check && check.chart_sec === cSec && !matches.includes(cand)) {
        matches.push(cand);
      }
    }
    matches.sort((a, b) => a - b);
    if (matches.length > 0) return matches;
    const p2 = convertUtc(baseUtc);
    const fallback = p2 && p2.chart_sec !== cSec ? cSec - p2.offset_minutes * 60 : baseUtc;
    return [fallback];
  };

  const chartSecToUtc = (chartSec) => {
    return resolveChartSecMatches(chartSec)[0];
  };

  const chartTodToUtcRange = (dateIso, hms) => {
    const chartSec = parseDateHmsToEpoch(dateIso, hms);
    if (chartSec === null) return null;
    const matches = resolveChartSecMatches(chartSec);
    return {
      earliest_utc: matches[0],
      latest_utc: matches[matches.length - 1]
    };
  };

  const installProjector = () => {
    const prevDisposer = projectorDisposer;
    const preset = findPreset(mode);
    const desc =
      mode === "CUSTOM_OFFSET"
        ? { modeId: "CUSTOM_OFFSET", fixedOffsetMinutes: customOffsetMinutes }
        : mode === "UTC"
          ? { modeId: "UTC", fixedOffsetMinutes: 0 }
          : { modeId: preset.value, ianaZone: preset.iana, extraOffsetMinutes: preset.extra };
    // Register NEW projector BEFORE disposing old one to eliminate transient UTC flash!
    projectorDisposer = ctx.kernel.registerTimeProjector(desc);
    if (prevDisposer) {
      try { prevDisposer(); } catch (_) {}
    }
  };

  const renderAll = () => {
    // Timezone selector lives in Home & Settings -> Timezones (removed from Focus Bar dock).
    const st = ctx.replay && typeof ctx.replay.state === "function" ? ctx.replay.state() : null;
    const previewUtc = st && Number(st.utc_sec) > 0 ? Number(st.utc_sec) : Math.floor(Date.now() / 1000);
    const conv = convertUtc(previewUtc);
    const utcConv = ctx.tz.convert(previewUtc, "UTC");
    const previewLine = `UTC ${utcConv.time_hms}  ->  Chart ${conv.time_hms} (${conv.offset_minutes >= 0 ? "+" : ""}${conv.offset_minutes}m)`;
    ctx.ui.render("tz-settings", {
      kind: "stack",
      direction: "column",
      gap: 10,
      children: [
        { kind: "text", text: "Chart Timezone Projection (Core 5310 Monotonic Guard active)", muted: true },
        { kind: "text", text: previewLine, mono: true },
        {
          kind: "select",
          id: "tz-mode-select",
          label: "Preset",
          value: mode,
          options: PRESETS.map((p) => ({ value: p.value, label: p.label })),
          action: "set-mode"
        },
        {
          kind: "input",
          id: "tz-custom-offset",
          label: "Custom Offset (minutes, -720..840)",
          value: String(customOffsetMinutes),
          inputType: "number",
          action: "set-offset"
        }
      ]
    });
  };

  const setMode = (nextMode, nextOffset) => {
    mode = findPreset(nextMode).value;
    if (nextOffset !== undefined) {
      customOffsetMinutes = clampCustomOffset(nextOffset);
    }
    ctx.storage.set("mode", mode);
    ctx.storage.set("customOffsetMinutes", customOffsetMinutes);
    installProjector();
    renderAll();
    ctx.emit("timezone.changed", { mode, customOffsetMinutes });
  };

  ctx.provide("time.projector@1", {
    getMode: () => mode,
    getCustomOffsetMinutes: () => customOffsetMinutes,
    setMode,
    convertUtc,
    chartSecToUtc,
    chartTodToUtcRange,
    formatChartDate: (utcSec) => convertUtc(utcSec).date_iso,
    formatChartHms: (utcSec) => convertUtc(utcSec).time_hms
  });

  ctx.ui.onMessage("tz-settings", (msg) => {
    if (!msg || typeof msg !== "object") return;
    if (msg.action === "set-mode" && msg.value) {
      setMode(String(msg.value));
    } else if (msg.action === "set-offset" && msg.value !== undefined) {
      const raw = String(msg.value).trim();
      if (raw === "" || !Number.isFinite(Number(raw))) return;
      setMode("CUSTOM_OFFSET", Number(raw));
    }
  });

  ctx.filter("session.collect", (snap) => {
    if (!snap || typeof snap !== "object") return snap;
    snap.plugins = snap.plugins || {};
    snap.plugins[ctx.pluginId] = { mode, customOffsetMinutes };
    return snap;
  });

  ctx.on("session.restore", (plugins) => {
    const saved = plugins && plugins[ctx.pluginId];
    if (saved && saved.mode) {
      setMode(saved.mode, saved.customOffsetMinutes);
    }
  });

  ctx.effect(() => {
    installProjector();
    renderAll();
    return () => {
      if (projectorDisposer) {
        projectorDisposer();
        projectorDisposer = null;
      }
    };
  });
}
