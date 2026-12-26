const PRESETS = [
  { value: "NY_CLOSE_EET", label: "NY Close (UTC+2/+3)", shortLabel: "NY Close", iana: "America/New_York", extra: 420 },
  { value: "AMERICA_NEW_YORK", label: "New York (EST/EDT)", shortLabel: "New York", iana: "America/New_York", extra: 0 },
  { value: "EUROPE_LONDON", label: "London (GMT/BST)", shortLabel: "London", iana: "Europe/London", extra: 0 },
  { value: "ASIA_TOKYO", label: "Tokyo (JST)", shortLabel: "Tokyo", iana: "Asia/Tokyo", extra: 0 },
  { value: "UTC", label: "UTC+0", shortLabel: "UTC", iana: "UTC", extra: 0 },
  { value: "CUSTOM_OFFSET", label: "Custom Offset", shortLabel: "Custom", iana: "CUSTOM_OFFSET", extra: 0 }
];

function findPreset(mode) {
  return PRESETS.find((p) => p.value === mode) || PRESETS[0];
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

  const chartSecToUtc = (chartSec) => {
    const cSec = Math.trunc(Number(chartSec) || 0);
    const p1 = convertUtc(cSec);
    let utc = cSec - p1.offset_minutes * 60;
    const p2 = convertUtc(utc);
    if (p2.chart_sec !== cSec) {
      utc = cSec - p2.offset_minutes * 60;
    }
    return utc;
  };

  const chartTodToUtcRange = (dateIso, hms) => {
    const chartSec = parseDateHmsToEpoch(dateIso, hms);
    if (chartSec === null) return null;
    const utc = chartSecToUtc(chartSec);
    return { earliest_utc: utc, latest_utc: utc };
  };

  const installProjector = () => {
    if (projectorDisposer) {
      projectorDisposer();
      projectorDisposer = null;
    }
    const preset = findPreset(mode);
    const desc =
      mode === "CUSTOM_OFFSET"
        ? { modeId: "CUSTOM_OFFSET", fixedOffsetMinutes: customOffsetMinutes }
        : mode === "UTC"
          ? { modeId: "UTC", fixedOffsetMinutes: 0 }
          : { modeId: preset.value, ianaZone: preset.iana, extraOffsetMinutes: preset.extra };
    projectorDisposer = ctx.kernel.registerTimeProjector(desc);
  };

  const renderAll = () => {
    const preset = findPreset(mode);
    const pillText =
      mode === "CUSTOM_OFFSET"
        ? `UTC${customOffsetMinutes >= 0 ? "+" : ""}${Math.round(customOffsetMinutes / 60)}`
        : preset.shortLabel;
    ctx.ui.render("tz-pill", {
      kind: "button",
      id: "tz-cycle-btn",
      label: `TZ: ${pillText}`,
      title: `Chart timezone (${preset.label}) — click to cycle preset`,
      variant: "ghost",
      action: "cycle"
    });
    ctx.ui.render("tz-settings", {
      kind: "stack",
      direction: "column",
      gap: 10,
      children: [
        { kind: "text", text: "Chart Timezone Projection (Core 5310 Monotonic Guard active)", muted: true },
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

  ctx.ui.onMessage("tz-pill", (msg) => {
    if (msg && msg.action === "cycle") {
      const idx = PRESETS.findIndex((p) => p.value === mode);
      const next = PRESETS[(idx + 1) % (PRESETS.length - 1)]; // cycle standard presets cleanly
      setMode(next.value);
    }
  });

  ctx.ui.onMessage("tz-settings", (msg) => {
    if (!msg || typeof msg !== "object") return;
    if (msg.action === "set-mode" && msg.value) {
      setMode(String(msg.value));
    } else if (msg.action === "set-offset" && msg.value !== undefined) {
      setMode("CUSTOM_OFFSET", msg.value);
    }
  });

  ctx.filter("session.collect", (snap) => {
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
