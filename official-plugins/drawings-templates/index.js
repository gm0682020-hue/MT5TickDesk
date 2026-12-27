const B64_CHARS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

function bytesToBase64(bytes) {
  if (!bytes || bytes.length === 0) return "";
  let out = "";
  for (let i = 0; i < bytes.length; i += 3) {
    const b0 = bytes[i];
    const has1 = i + 1 < bytes.length;
    const has2 = i + 2 < bytes.length;
    const b1 = has1 ? bytes[i + 1] : 0;
    const b2 = has2 ? bytes[i + 2] : 0;
    const trip = (b0 << 16) | (b1 << 8) | b2;
    out += B64_CHARS[(trip >> 18) & 63];
    out += B64_CHARS[(trip >> 12) & 63];
    out += has1 ? B64_CHARS[(trip >> 6) & 63] : "=";
    out += has2 ? B64_CHARS[trip & 63] : "=";
  }
  return out;
}

function fnv1aHex(bytes) {
  let h = 0x811c9dc5;
  for (let i = 0; i < bytes.length; i++) {
    h ^= bytes[i];
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h.toString(16).padStart(8, "0");
}

function base64ToBytes(b64) {
  const clean = String(b64 || "").replace(/\s+/g, "");
  if (!clean) return new Uint8Array(0);
  if (clean.length % 4 !== 0) return new Uint8Array(0);
  const len = clean.length;
  const pad = clean.endsWith("==") ? 2 : clean.endsWith("=") ? 1 : 0;
  const out = new Uint8Array((len * 3) / 4 - pad);
  let p = 0;
  for (let i = 0; i < len; i += 4) {
    const c0 = B64_CHARS.indexOf(clean[i]);
    const c1 = B64_CHARS.indexOf(clean[i + 1]);
    const c2 = clean[i + 2] === "=" ? 0 : B64_CHARS.indexOf(clean[i + 2]);
    const c3 = clean[i + 3] === "=" ? 0 : B64_CHARS.indexOf(clean[i + 3]);
    if (c0 < 0 || c1 < 0 || c2 < 0 || c3 < 0) return new Uint8Array(0);
    const trip = (c0 << 18) | (c1 << 12) | (c2 << 6) | c3;
    out[p++] = (trip >> 16) & 255;
    if (clean[i + 2] !== "=") out[p++] = (trip >> 8) & 255;
    if (clean[i + 3] !== "=") out[p++] = trip & 255;
  }
  return out;
}

export default function apply(ctx) {
  let trackedTfs = Array.isArray(ctx.storage.get("trackedTfs"))
    ? ctx.storage.get("trackedTfs")
    : ["M5", "H1"];
  let saveDrawings = ctx.storage.get("saveDrawings") === null ? true : Boolean(ctx.storage.get("saveDrawings"));
  let saveTemplates = ctx.storage.get("saveTemplates") === null ? true : Boolean(ctx.storage.get("saveTemplates"));
  let replaceAll = Boolean(ctx.storage.get("replaceAll"));
  let lastSnapshotInfo = ctx.storage.get("lastSnapshotInfo") || { drawings: 0, templates: 0, breakdown: "" };
  let drawingsDirty = false;

  const chartSecToUtc = (chartSec) => {
    const tz = ctx.inject("time.projector?");
    if (tz && typeof tz.chartSecToUtc === "function") {
      return tz.chartSecToUtc(chartSec);
    }
    const c1 = ctx.tz.convert(chartSec, "NY_CLOSE_EET");
    let utc = chartSec - c1.offset_minutes * 60;
    const c2 = ctx.tz.convert(utc, "NY_CLOSE_EET");
    if (c2.chart_sec !== chartSec) utc = chartSec - c2.offset_minutes * 60;
    return utc;
  };

  const utcToChartSec = (utcSec) => {
    const tz = ctx.inject("time.projector?");
    if (tz && typeof tz.convertUtc === "function") {
      return tz.convertUtc(utcSec).chart_sec;
    }
    return ctx.tz.convert(utcSec, "NY_CLOSE_EET").chart_sec;
  };

  const storeTemplateBlob = (tf, bytes) => {
    const hash = fnv1aHex(bytes);
    const key = `tpl_${String(tf).toUpperCase()}_${hash}_${bytes.length}`;
    if (ctx.storage && typeof ctx.storage.setBytes === "function") {
      ctx.storage.setBytes(key, bytes);
      return { storageKey: key, hash, size: bytes.length };
    }
    return { b64: bytesToBase64(bytes), hash, size: bytes.length };
  };

  const loadTemplateBlob = (entry) => {
    if (!entry) return new Uint8Array(0);
    if (typeof entry === "string") return base64ToBytes(entry);
    if (typeof entry === "object" && entry.storageKey && ctx.storage && typeof ctx.storage.getBytes === "function") {
      const b = ctx.storage.getBytes(entry.storageKey);
      if (b && b.length > 0) return b;
    }
    if (typeof entry === "object" && typeof entry.b64 === "string") {
      return base64ToBytes(entry.b64);
    }
    return new Uint8Array(0);
  };

  const snapshotState = () => {
    const rawDrawings = saveDrawings
      ? (() => {
          const exported = ctx.chart.exportDrawings();
          return Array.isArray(exported)
            ? exported
            : exported && Array.isArray(exported.drawings)
              ? exported.drawings
              : [];
        })()
      : [];
    const countsByType = {};
    for (const d of rawDrawings) {
      const t = String(d.type || d.object_type || "object");
      countsByType[t] = (countsByType[t] || 0) + 1;
    }
    const breakdown = Object.entries(countsByType)
      .map(([k, v]) => `${k}: ${v}`)
      .join(", ");
    const drawings = rawDrawings.map((d) => {
      const copy = { ...d };
      if (Array.isArray(d.anchors)) {
        copy.anchors = d.anchors.map((a) => {
          if (!a || typeof a !== "object") return a;
          const ac = { ...a };
          if (typeof ac.time_chart_sec === "number" && ac.time_chart_sec > 0) {
            ac.time_utc_sec = chartSecToUtc(ac.time_chart_sec);
          }
          return ac;
        });
      }
      if (
        typeof copy.time_chart_sec !== "number" &&
        Array.isArray(d.anchors) &&
        d.anchors[0] &&
        typeof d.anchors[0].time_chart_sec === "number"
      ) {
        copy.time_chart_sec = d.anchors[0].time_chart_sec;
        if (typeof copy.price !== "number" && typeof d.anchors[0].price === "number") {
          copy.price = d.anchors[0].price;
        }
      }
      if (
        typeof copy.time2_chart_sec !== "number" &&
        Array.isArray(d.anchors) &&
        d.anchors[1] &&
        typeof d.anchors[1].time_chart_sec === "number"
      ) {
        copy.time2_chart_sec = d.anchors[1].time_chart_sec;
        if (typeof copy.price2 !== "number" && typeof d.anchors[1].price === "number") {
          copy.price2 = d.anchors[1].price;
        }
      }
      if (
        typeof copy.time3_chart_sec !== "number" &&
        Array.isArray(d.anchors) &&
        d.anchors[2] &&
        typeof d.anchors[2].time_chart_sec === "number"
      ) {
        copy.time3_chart_sec = d.anchors[2].time_chart_sec;
        if (typeof copy.price3 !== "number" && typeof d.anchors[2].price === "number") {
          copy.price3 = d.anchors[2].price;
        }
      }
      if (typeof copy.time_chart_sec === "number" && copy.time_chart_sec > 0) {
        copy.time_utc_sec = chartSecToUtc(copy.time_chart_sec);
      }
      if (typeof copy.time2_chart_sec === "number" && copy.time2_chart_sec > 0) {
        copy.time2_utc_sec = chartSecToUtc(copy.time2_chart_sec);
      }
      if (typeof copy.time3_chart_sec === "number" && copy.time3_chart_sec > 0) {
        copy.time3_utc_sec = chartSecToUtc(copy.time3_chart_sec);
      }
      return copy;
    });

    const templates = {};
    if (saveTemplates) {
      for (const tf of trackedTfs) {
        try {
          const bytes = ctx.chart.saveTemplate(tf);
          if (bytes && bytes.length > 0) {
            templates[tf] = storeTemplateBlob(tf, bytes);
          }
        } catch (_e) {
          // Chart timeframe may not be open
        }
      }
    }

    drawingsDirty = false;
    lastSnapshotInfo = {
      drawings: drawings.length,
      templates: Object.keys(templates).length,
      breakdown
    };
    ctx.storage.set("lastSnapshotInfo", lastSnapshotInfo);
    return { drawings, templates, replaceAll };
  };

  const restoreState = (saved) => {
    if (!saved || typeof saved !== "object") return;
    if (saved.templates && typeof saved.templates === "object") {
      for (const [tf, entry] of Object.entries(saved.templates)) {
        const bytes = loadTemplateBlob(entry);
        if (bytes.length > 0) {
          try {
            ctx.chart.applyTemplate(tf, bytes);
          } catch (_e) {
            // Skip unavailable chart TF
          }
        }
      }
    }
    if (Array.isArray(saved.drawings)) {
      const shouldReplace = typeof saved.replaceAll === "boolean" ? saved.replaceAll : Boolean(replaceAll);
      if (saved.drawings.length > 0 || shouldReplace) {
        const converted = saved.drawings.map((d) => {
          const copy = { ...d };
          if (typeof d.time_utc_sec === "number" && d.time_utc_sec > 0) {
            copy.time_chart_sec = utcToChartSec(d.time_utc_sec);
          }
          if (typeof d.time2_utc_sec === "number" && d.time2_utc_sec > 0) {
            copy.time2_chart_sec = utcToChartSec(d.time2_utc_sec);
          }
          if (typeof d.time3_utc_sec === "number" && d.time3_utc_sec > 0) {
            copy.time3_chart_sec = utcToChartSec(d.time3_utc_sec);
          }
          if (Array.isArray(d.anchors)) {
            copy.anchors = d.anchors.map((a) => {
              if (!a || typeof a !== "object") return a;
              const ac = { ...a };
              if (typeof ac.time_utc_sec === "number" && ac.time_utc_sec > 0) {
                ac.time_chart_sec = utcToChartSec(ac.time_utc_sec);
              } else if (typeof ac.time_chart_sec === "number" && ac.time_chart_sec > 0 && d.time_utc_sec && d.time_chart_sec) {
                const shift = copy.time_chart_sec - d.time_chart_sec;
                ac.time_chart_sec = ac.time_chart_sec + shift;
              }
              return ac;
            });
          }
          return copy;
        });
        ctx.chart.importDrawings(converted, shouldReplace);
      }
    }
  };

  const render = () => {
    ctx.ui.render("drawings-settings", {
      kind: "stack",
      direction: "column",
      gap: 10,
      children: [
        {
          kind: "text",
          text: "Drawings = your trendlines, boxes, fibs & text drawn on the chart. Templates (.tpl) = chart colors, grid & attached indicators. Restore always loads .tpl FIRST, then drawings SECOND so nothing gets wiped.",
          muted: true
        },
        {
          kind: "text",
          text: `Last snapshot: ${lastSnapshotInfo.drawings} drawing(s)${lastSnapshotInfo.breakdown ? ` (${lastSnapshotInfo.breakdown})` : ""}, ${lastSnapshotInfo.templates} template(s)`,
          mono: true
        },
        {
          kind: "checkbox",
          id: "dt-save-drawings",
          label: "Save user-drawn chart objects (drawings.json)",
          checked: saveDrawings,
          action: "toggle-save-drawings"
        },
        {
          kind: "checkbox",
          id: "dt-save-tpl",
          label: "Save MT5 chart style & indicators (.tpl files)",
          checked: saveTemplates,
          action: "toggle-save-tpl"
        },
        {
          kind: "input",
          id: "dt-tfs",
          label: "Tracked Template Timeframes (comma-separated)",
          value: trackedTfs.join(","),
          action: "set-tfs"
        },
        {
          kind: "checkbox",
          id: "dt-replace",
          label: "Replace existing user drawings on restore (never touches plugin objects)",
          checked: replaceAll,
          action: "toggle-replace"
        },
        {
          kind: "stack",
          direction: "row",
          gap: 8,
          children: [
            { kind: "button", id: "dt-snap", label: "Snapshot Now", variant: "primary", action: "snap-now" },
            { kind: "button", id: "dt-restore", label: "Restore Backup", variant: "secondary", action: "restore-now" },
            { kind: "button", id: "dt-clear", label: "Clear Backup", variant: "ghost", action: "clear-now" }
          ]
        }
      ]
    });
  };

  const onSettingsMsg = (msg) => {
    if (!msg || typeof msg !== "object") return;
    if (msg.action === "set-tfs") {
      trackedTfs = String(msg.value || "M5,H1")
        .split(",")
        .map((s) => s.trim().toUpperCase())
        .filter(Boolean);
      ctx.storage.set("trackedTfs", trackedTfs);
      render();
    } else if (msg.action === "toggle-save-drawings") {
      saveDrawings = Boolean(msg.checked);
      ctx.storage.set("saveDrawings", saveDrawings);
      render();
    } else if (msg.action === "toggle-save-tpl") {
      saveTemplates = Boolean(msg.checked);
      ctx.storage.set("saveTemplates", saveTemplates);
      render();
    } else if (msg.action === "toggle-replace") {
      replaceAll = Boolean(msg.checked);
      ctx.storage.set("replaceAll", replaceAll);
      render();
    } else if (msg.action === "snap-now") {
      const snap = snapshotState();
      ctx.storage.set("manualBackup", snap);
      render();
      ctx.notice(`Snapshotted ${snap.drawings.length} drawing(s), ${Object.keys(snap.templates).length} template(s)`);
    } else if (msg.action === "restore-now") {
      const bak = ctx.storage.get("manualBackup");
      if (bak) {
        restoreState(bak);
        ctx.notice("Restored templates (.tpl) first, then drawings");
      } else {
        ctx.notice("No manual backup found yet");
      }
    } else if (msg.action === "clear-now") {
      ctx.storage.set("manualBackup", null);
      lastSnapshotInfo = { drawings: 0, templates: 0, breakdown: "" };
      ctx.storage.set("lastSnapshotInfo", lastSnapshotInfo);
      render();
      ctx.notice("Cleared stored drawings/template backup");
    }
  };

  ctx.effect(() => {
    const disposers = [];
    const track = (d) => { if (typeof d === "function") disposers.push(d); };
    track(ctx.ui.onMessage("drawings-settings", onSettingsMsg));
    track(ctx.on("chart.objectDragged", () => { drawingsDirty = true; }));
    track(ctx.on("chart.objectDeleted", () => { drawingsDirty = true; }));
    track(ctx.on("onBeforeClose", () => {
      try {
        const live = snapshotState();
        ctx.storage.set("manualBackup", live);
      } catch (_e) {
        // MT5 may be disconnected on shutdown; keep existing backup intact
      }
    }));
    track(ctx.filter("session.collect", (snap) => {
      if (!snap || typeof snap !== "object") return snap;
      snap.plugins = snap.plugins || {};
      const cached = ctx.storage.get("manualBackup");
      const wantLive = snap.explicit === true || drawingsDirty || !cached || typeof cached !== "object";
      if (wantLive) {
        try {
          const live = snapshotState();
          ctx.storage.set("manualBackup", live);
          snap.plugins[ctx.pluginId] = live;
          return snap;
        } catch (_e) {
          // Fall through to cached backup when MT5 is disconnected
        }
      }
      snap.plugins[ctx.pluginId] = cached && typeof cached === "object"
        ? cached
        : { drawings: [], templates: {}, replaceAll };
      return snap;
    }));
    track(ctx.on("session.restore", (plugins) => {
      const saved = plugins && plugins[ctx.pluginId];
      if (saved) {
        restoreState(saved);
        render();
      }
    }));
    render();
    return () => {
      for (const d of disposers) {
        try { d(); } catch (_e) { /* ignore */ }
      }
    };
  });
}
