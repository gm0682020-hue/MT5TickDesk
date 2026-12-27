const B64_CHARS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

const MAX_SNAP_INDEX = 500;
const MAX_EMBED_IMAGE_BYTES = 2 * 1024 * 1024; // 2 MiB guard per embedded dataUri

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

function base64ToBytes(b64) {
  const clean = String(b64 || "").replace(/^data:image\/[^;]+;base64,/, "").replace(/\s+/g, "");
  if (!clean) return new Uint8Array(0);
  if (clean.length % 4 !== 0) {
    throw new Error("Invalid base64 length");
  }
  const len = clean.length;
  const pad = clean.endsWith("==") ? 2 : clean.endsWith("=") ? 1 : 0;
  if (clean.indexOf("=") !== -1 && clean.indexOf("=") < len - pad) {
    throw new Error("Invalid base64 padding");
  }
  const out = new Uint8Array((len * 3) / 4 - pad);
  let p = 0;
  for (let i = 0; i < len; i += 4) {
    const c0 = B64_CHARS.indexOf(clean[i]);
    const c1 = B64_CHARS.indexOf(clean[i + 1]);
    const c2 = clean[i + 2] === "=" ? 0 : B64_CHARS.indexOf(clean[i + 2]);
    const c3 = clean[i + 3] === "=" ? 0 : B64_CHARS.indexOf(clean[i + 3]);
    if (c0 < 0 || c1 < 0 || c2 < 0 || c3 < 0) {
      throw new Error("Invalid base64 character");
    }
    const trip = (c0 << 18) | (c1 << 12) | (c2 << 6) | c3;
    out[p++] = (trip >> 16) & 255;
    if (clean[i + 2] !== "=") out[p++] = (trip >> 8) & 255;
    if (clean[i + 3] !== "=") out[p++] = trip & 255;
  }
  return out;
}

function makeStamp() {
  const d = new Date();
  const p = (n) => String(n).padStart(2, "0");
  const ms = String(d.getUTCMilliseconds()).padStart(3, "0");
  return `${d.getUTCFullYear()}${p(d.getUTCMonth() + 1)}${p(d.getUTCDate())}_${p(d.getUTCHours())}${p(d.getUTCMinutes())}${p(d.getUTCSeconds())}_${ms}`;
}

function safeFileSegment(s) {
  return (
    String(s || "SYMBOL")
      .replace(/[^A-Za-z0-9_-]/g, "_")
      .replace(/^_+|_+$/g, "")
      .slice(0, 64) || "SYMBOL"
  );
}

/**
 * snap@1 v2 (ReplayMoment Architecture):
 * - Separates fast capture (T0: lossless PNG + immutable sidecar JSON with viewport_calibration)
 *   from lazy export/review rendering (T1).
 * - Capability-gated Blind Vault masks `visibility: "spoiler"` fields until review.
 */
export default function apply(ctx) {
  let snapIndex = Array.isArray(ctx.storage.get("snapIndex")) ? ctx.storage.get("snapIndex") : [];
  let chartTf = ctx.storage.get("chartTf") || "ACTIVE";
  let autoSnapBeforeJump = Boolean(ctx.storage.get("autoSnapBeforeJump"));
  let hotkey = ctx.storage.get("hotkey") || "CapsLock";
  let blindMode = ctx.storage.get("blindMode") !== false;
  let hideHudOnSnap = ctx.storage.get("hideHudOnSnap") !== false;
  let symbolAliases = ctx.storage.get("symbolAliases") || {};
  const contributors = new Map();

  const persist = () => {
    if (snapIndex.length > MAX_SNAP_INDEX) {
      snapIndex = snapIndex.slice(-MAX_SNAP_INDEX);
    }
    ctx.storage.set("snapIndex", snapIndex);
    ctx.storage.set("chartTf", chartTf);
    ctx.storage.set("autoSnapBeforeJump", autoSnapBeforeJump);
    ctx.storage.set("hotkey", hotkey);
    ctx.storage.set("blindMode", blindMode);
    ctx.storage.set("hideHudOnSnap", hideHudOnSnap);
    ctx.storage.set("symbolAliases", symbolAliases);
  };

  const getAlias = (sym) => {
    if (!symbolAliases[sym]) {
      const idx = Object.keys(symbolAliases).length;
      symbolAliases[sym] = `PAIR-${String.fromCharCode(65 + (idx % 26))}`;
    }
    return symbolAliases[sym];
  };

  const registerHk = () => {
    if (!ctx.hotkeys) return;
    if (!String(hotkey || "").trim()) {
      if (typeof ctx.hotkeys.unregister === "function") {
        ctx.hotkeys.unregister("chart-snap.capture");
      }
      return;
    }
    if (typeof ctx.hotkeys.register === "function") {
      ctx.hotkeys.register({
        id: "chart-snap.capture",
        label: "Capture Chart Snapshot (PNG)",
        group: "Chart Snapshots",
        defaultKey: hotkey,
        allowInCollapsed: true
      });
    }
  };

  const collectContributions = (momentCtx) => {
    const out = {};
    for (const [id, fn] of contributors.entries()) {
      try {
        const res = fn(momentCtx);
        if (res && typeof res === "object") out[id] = res;
      } catch (_) {
        // Isolate contributor errors so snap capture never breaks
      }
    }
    return out;
  };

  const captureSnap = (reason, extraMeta) => {
    const state = ctx.replay.state();
    const sym = (state && state.symbol) || "SYMBOL";
    const simUtc = (state && state.utc_sec) || 0;
    const img = ctx.chart.screenshot(chartTf === "ACTIVE" ? "" : chartTf, {
      hide_hud: hideHudOnSnap,
      blind_mask: blindMode
    });
    const trimmed = typeof img === "string" ? img.trim() : "";
    if (!trimmed) {
      ctx.notice("Chart screenshot unavailable (connect MT5 chart first)");
      return null;
    }
    let pngBytes;
    try {
      pngBytes = base64ToBytes(trimmed);
    } catch (e) {
      ctx.notice(`Invalid chart screenshot payload: ${e && e.message ? e.message : e}`);
      return null;
    }
    if (pngBytes.length === 0) {
      ctx.notice("Chart screenshot payload was empty");
      return null;
    }
    const fname = `${safeFileSegment(sym)}_${safeFileSegment(reason || "snap")}_${makeStamp()}`;
    let savedPath = "";
    try {
      if (ctx.workspace && typeof ctx.workspace.saveSnapshotPng === "function") {
        savedPath = ctx.workspace.saveSnapshotPng(fname, pngBytes);
      }
    } catch (e) {
      ctx.notice(`Snapshot save failed: ${e && e.message ? e.message : "select a save first"}`);
      return null;
    }

    let viewport = null;
    try {
      if (ctx.chart && typeof ctx.chart.viewport === "function") {
        viewport = ctx.chart.viewport();
      }
    } catch (_) {
      viewport = null;
    }

    const baseCtx = { snapId: fname, symbol: sym, tf: chartTf, simUtc, reason: reason || "manual" };
    const contribMeta = collectContributions(baseCtx);
    try {
      ctx.emit("snap.captureMeta", baseCtx);
    } catch (_) {}
    const sidecar = {
      schemaVersion: 2,
      snapId: fname,
      symbol: sym,
      tf: chartTf,
      simUtc,
      cursor: ctx.replay.getCursor ? ctx.replay.getCursor() : null,
      path: savedPath,
      reason: reason || "manual",
      viewport_calibration: viewport,
      blind_ctx: {
        aliasSymbol: getAlias(sym),
        aliasTime: `T+${snapIndex.length + 1}`
      },
      contributions: contribMeta,
      attachments: extraMeta && typeof extraMeta === "object" ? [extraMeta] : [],
      tsUtc: Math.floor(Date.now() / 1000)
    };

    try {
      if (ctx.workspace && typeof ctx.workspace.saveSnapshotMeta === "function") {
        ctx.workspace.saveSnapshotMeta(fname, sidecar);
      }
    } catch (_) {
      // Sidecar persistence is best-effort for headless mock hosts
    }

    const entry = {
      id: fname,
      symbol: sym,
      tf: chartTf,
      path: savedPath,
      tsUtc: sidecar.tsUtc,
      simUtc,
      reason: sidecar.reason,
      hasCalibration: Boolean(viewport),
      blind_ctx: sidecar.blind_ctx
    };
    snapIndex.push(entry);
    if (snapIndex.length > MAX_SNAP_INDEX) {
      snapIndex = snapIndex.slice(-MAX_SNAP_INDEX);
    }
    persist();
    renderUi();
    ctx.notice(`Saved PNG snapshot: ${fname}.png`);
    return gateBlind(sidecar, blindMode);
  };

  const redactDeep = (val) => {
    if (Array.isArray(val)) {
      return val.filter((item) => !(item && typeof item === "object" && item.visibility === "spoiler")).map(redactDeep);
    }
    if (val && typeof val === "object") {
      const out = {};
      for (const [k, v] of Object.entries(val)) {
        if (v && typeof v === "object" && v.visibility === "spoiler") continue;
        out[k] = redactDeep(v);
      }
      return out;
    }
    return val;
  };

  const gateBlind = (sidecar, forceBlind) => {
    if (!sidecar) return null;
    const useBlind = forceBlind === undefined ? blindMode : Boolean(forceBlind);
    if (!useBlind) return sidecar;
    const aliasSym = (sidecar.blind_ctx && sidecar.blind_ctx.aliasSymbol) || "PAIR-?";
    const aliasTime = (sidecar.blind_ctx && sidecar.blind_ctx.aliasTime) || "T+?";
    return {
      schemaVersion: sidecar.schemaVersion || 2,
      snapId: `${aliasSym}_${aliasTime}`,
      symbol: aliasSym,
      tf: "MASKED",
      simUtc: 0,
      reason: "blind",
      contributions: redactDeep(sidecar.contributions || {}),
      attachments: redactDeep(sidecar.attachments || []),
      blindMasked: true
    };
  };

  const renderUi = () => {
    ctx.ui.render("snap-btn", {
      kind: "button",
      id: "cs-capture",
      label: `Snap (${snapIndex.length})`,
      title: `Save real PNG + ReplayMoment sidecar (hotkey: ${hotkey || "unbound"})`,
      variant: "secondary",
      action: "capture"
    });
    ctx.ui.render("snap-settings", {
      kind: "stack",
      direction: "column",
      gap: 10,
      children: [
        {
          kind: "text",
          text: "ReplayMoment (snap@1): saves lossless PNG + viewport_calibration sidecar JSON inside <active_session>/snapshots/. Blind Vault hides spoiler metadata during replay.",
          muted: true
        },
        {
          kind: "checkbox",
          id: "cs-before-jump",
          label: "Auto-snapshot right before Next jump (before.jump hook)",
          checked: autoSnapBeforeJump,
          action: "toggle-before-jump"
        },
        {
          kind: "checkbox",
          id: "cs-blind-mode",
          label: "Blind Vault (mask spoiler tags, real symbol & date in previews)",
          checked: blindMode,
          action: "toggle-blind"
        },
        {
          kind: "checkbox",
          id: "cs-hide-hud",
          label: "Hide MT5 on-chart HUD bar during screenshot capture",
          checked: hideHudOnSnap,
          action: "toggle-hide-hud"
        },
        {
          kind: "input",
          id: "cs-tf",
          label: "Target Timeframe (ACTIVE = current chart)",
          value: chartTf,
          action: "set-tf"
        },
        {
          kind: "input",
          id: "cs-hotkey",
          label: "Snapshot Hotkey (empty = disable CapsLock intercept)",
          value: hotkey,
          action: "set-hotkey"
        },
        {
          kind: "button",
          id: "cs-snap-now",
          label: "Capture Snapshot Now",
          variant: "primary",
          action: "capture"
        }
      ]
    });
    ctx.ui.render("snap-export", {
      kind: "text",
      text: `${snapIndex.length} ReplayMoment PNG(s) saved in current session`,
      muted: true
    });
  };

  ctx.provide("snap@1", {
    capture: (reason, extraMeta) => captureSnap(reason || "service", extraMeta),
    registerContributor: (id, fn) => {
      if (id && typeof fn === "function") {
        const key = String(id);
        contributors.set(key, fn);
        return () => contributors.delete(key);
      }
      return null;
    },
    attachMeta: (snapId, meta) => {
      try {
        const existing = ctx.workspace.readSnapshotMeta
          ? ctx.workspace.readSnapshotMeta(snapId)
          : null;
        if (!existing) return false;
        existing.attachments = Array.isArray(existing.attachments) ? existing.attachments : [];
        existing.attachments.push(meta);
        if (ctx.workspace.saveSnapshotMeta) {
          ctx.workspace.saveSnapshotMeta(snapId, existing);
        }
        return true;
      } catch (_) {
        return false;
      }
    },
    getSnap: (snapId, opts) => {
      const meta = ctx.workspace.readSnapshotMeta
        ? ctx.workspace.readSnapshotMeta(snapId)
        : null;
      return gateBlind(meta, opts && opts.blindMode);
    },
    queryMatrix: (opts) => {
      const useBlind = opts && opts.blindMode !== undefined ? Boolean(opts.blindMode) : blindMode;
      return snapIndex.map((e) => {
        const meta = ctx.workspace.readSnapshotMeta ? ctx.workspace.readSnapshotMeta(e.id) : e;
        return gateBlind(meta || e, useBlind);
      });
    }
  });

  const readSnapDataUri = (id) => {
    try {
      if (!ctx.workspace || typeof ctx.workspace.readSaveFile !== "function") return null;
      const bytes = ctx.workspace.readSaveFile(`snapshots/${id}.png`);
      if (!bytes || !bytes.length || bytes.length > MAX_EMBED_IMAGE_BYTES) return null;
      return `data:image/png;base64,${bytesToBase64(bytes)}`;
    } catch (_) {
      return null;
    }
  };

  ctx.effect(() => {
    const disposers = [];
    const track = (d) => { if (typeof d === "function") disposers.push(d); };
    track(ctx.on("workspace.saveChanged", () => {
      try {
        const files = ctx.workspace.listSnapshots ? ctx.workspace.listSnapshots() : [];
        if (Array.isArray(files)) {
          const known = new Set(files.map((f) => String(f).replace(/\.png$/i, "")));
          snapIndex = snapIndex.filter((e) => known.has(e.id));
          persist();
          renderUi();
        }
      } catch (_) {}
    }));
    track(ctx.filter("export.collect", (payload) => {
      if (!payload || !Array.isArray(payload.sections) || snapIndex.length === 0) return payload;
      payload.sections.push({
        pluginId: ctx.pluginId,
        title: "Chart Snapshots",
        kind: "cards",
        data: snapIndex.map((e) => {
          const rawMeta = {
            schemaVersion: 2,
            snapId: e.id,
            symbol: e.symbol,
            tf: e.tf,
            simUtc: e.simUtc,
            reason: e.reason,
            blind_ctx: e.blind_ctx || { aliasSymbol: getAlias(e.symbol), aliasTime: "T+?" }
          };
          const gated = blindMode ? gateBlind(rawMeta, true) : rawMeta;
          const dataUri = readSnapDataUri(e.id);
          return {
            id: gated.snapId,
            label: gated.snapId,
            symbol: gated.symbol,
            tf: gated.tf,
            replay_date: !blindMode && e.simUtc > 0 ? new Date(e.simUtc * 1000).toISOString().slice(0, 10) : (blindMode ? "MASKED" : ""),
            path: blindMode ? "" : e.path,
            blindMasked: Boolean(blindMode),
            ...(dataUri ? { dataUri } : {})
          };
        })
      });
      return payload;
    }));
    track(ctx.command("chart-snap.capture", () => captureSnap("manual")));
    track(ctx.on("before.jump", () => {
      if (autoSnapBeforeJump) captureSnap("before_jump");
    }));
    track(ctx.ui.onMessage("snap-btn", (msg) => {
      if (msg && msg.action === "capture") captureSnap("manual");
    }));
    track(ctx.ui.onMessage("snap-settings", (msg) => {
      if (!msg || typeof msg !== "object") return;
      if (msg.action === "toggle-before-jump") autoSnapBeforeJump = Boolean(msg.checked);
      else if (msg.action === "toggle-blind") blindMode = Boolean(msg.checked);
      else if (msg.action === "toggle-hide-hud") hideHudOnSnap = Boolean(msg.checked);
      else if (msg.action === "set-tf") chartTf = String(msg.value || "ACTIVE").trim().toUpperCase() || "ACTIVE";
      else if (msg.action === "set-hotkey") {
        hotkey = String(msg.value || "").trim();
        registerHk();
      } else if (msg.action === "capture") {
        captureSnap("manual");
        return;
      }
      persist();
      renderUi();
    }));
    track(ctx.filter("session.collect", (snap) => {
      if (!snap || typeof snap !== "object") return snap;
      snap.plugins = snap.plugins || {};
      snap.plugins[ctx.pluginId] = { snapIndex, chartTf, autoSnapBeforeJump, hotkey, blindMode, hideHudOnSnap, symbolAliases };
      return snap;
    }));
    track(ctx.on("session.restore", (plugins) => {
      const saved = plugins && plugins[ctx.pluginId];
      if (saved) {
        if (Array.isArray(saved.snapIndex)) snapIndex = saved.snapIndex.slice(-MAX_SNAP_INDEX);
        if (saved.chartTf) chartTf = saved.chartTf;
        if (typeof saved.autoSnapBeforeJump === "boolean") autoSnapBeforeJump = saved.autoSnapBeforeJump;
        if (typeof saved.hotkey === "string") hotkey = saved.hotkey;
        if (typeof saved.blindMode === "boolean") blindMode = saved.blindMode;
        if (typeof saved.hideHudOnSnap === "boolean") hideHudOnSnap = saved.hideHudOnSnap;
        if (saved.symbolAliases && typeof saved.symbolAliases === "object") symbolAliases = saved.symbolAliases;
        persist();
        registerHk();
        renderUi();
      }
    }));
    registerHk();
    renderUi();
    return () => {
      for (const d of disposers) {
        try { d(); } catch (_) {}
      }
    };
  });
}
