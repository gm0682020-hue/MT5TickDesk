const B64_CHARS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

function base64ToBytes(b64) {
  const clean = String(b64 || "").replace(/^data:image\/[^;]+;base64,/, "").replace(/[^A-Za-z0-9+/=]/g, "");
  if (!clean) return new Uint8Array(0);
  const len = clean.length;
  const pad = clean.endsWith("==") ? 2 : clean.endsWith("=") ? 1 : 0;
  const out = new Uint8Array((len * 3) / 4 - pad);
  let p = 0;
  for (let i = 0; i < len; i += 4) {
    const c0 = B64_CHARS.indexOf(clean[i]);
    const c1 = B64_CHARS.indexOf(clean[i + 1]);
    const c2 = clean[i + 2] === "=" ? 0 : B64_CHARS.indexOf(clean[i + 2]);
    const c3 = clean[i + 3] === "=" ? 0 : B64_CHARS.indexOf(clean[i + 3]);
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
  return String(s || "SYMBOL").replace(/[<>:"/\\|?*\x00-\x1f]/g, "_").slice(0, 64) || "SYMBOL";
}

export default function apply(ctx) {
  let snapIndex = Array.isArray(ctx.storage.get("snapIndex")) ? ctx.storage.get("snapIndex") : [];
  let chartTf = ctx.storage.get("chartTf") || "ACTIVE";
  let autoSnapBeforeJump = Boolean(ctx.storage.get("autoSnapBeforeJump"));
  let hotkey = ctx.storage.get("hotkey") || "CapsLock";

  const persist = () => {
    ctx.storage.set("snapIndex", snapIndex);
    ctx.storage.set("chartTf", chartTf);
    ctx.storage.set("autoSnapBeforeJump", autoSnapBeforeJump);
    ctx.storage.set("hotkey", hotkey);
  };

  const registerHk = () => {
    if (ctx.hotkeys && typeof ctx.hotkeys.register === "function") {
      ctx.hotkeys.register({
        id: "chart-snap.capture",
        label: "Capture Chart Snapshot (PNG)",
        group: "Chart Snapshots",
        defaultKey: hotkey,
        allowInCollapsed: true
      });
    }
  };

  const renderUi = () => {
    ctx.ui.render("snap-btn", {
      kind: "button",
      id: "cs-capture",
      label: `Snap (${snapIndex.length})`,
      title: `Save real PNG snapshot (hotkey: ${hotkey || "unbound"}) — preserves exact MT5 zoom & timeframe`,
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
          text: "Saves real PNG files directly into <active_save>/snapshots/ preserving your exact MT5 chart zoom and timeframe. Zero base64 bloat and no 20-image cap.",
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
      text: `${snapIndex.length} real PNG snapshot(s) saved inside workspace`,
      muted: true
    });
  };

  const captureSnap = (reason) => {
    const state = ctx.replay.state();
    const sym = (state && state.symbol) || "SYMBOL";
    // Pass empty/current timeframe without forcing resize or zoom change
    const img = ctx.chart.screenshot(chartTf === "ACTIVE" ? "" : chartTf, {});
    const trimmed = typeof img === "string" ? img.trim() : "";
    if (!trimmed) {
      ctx.notice("Chart screenshot unavailable (connect MT5 chart first)");
      return;
    }
    const pngBytes = base64ToBytes(trimmed);
    const fname = `${safeFileSegment(sym)}_${safeFileSegment(reason || "snap")}_${makeStamp()}`;
    let savedPath = "";
    try {
      if (ctx.workspace && typeof ctx.workspace.saveSnapshotPng === "function") {
        savedPath = ctx.workspace.saveSnapshotPng(fname, pngBytes);
      }
    } catch (e) {
      ctx.notice(`Snapshot save failed: ${e && e.message ? e.message : "select a save first"}`);
      return;
    }
    snapIndex.push({
      id: fname,
      symbol: sym,
      tf: chartTf,
      path: savedPath,
      tsUtc: Math.floor(Date.now() / 1000),
      reason: reason || "manual"
    });
    persist();
    renderUi();
    ctx.notice(`Saved PNG snapshot: ${fname}.png`);
  };

  ctx.command("chart-snap.capture", () => captureSnap("manual"));
  ctx.on("before.jump", () => {
    if (autoSnapBeforeJump) captureSnap("before_jump");
  });

  ctx.ui.onMessage("snap-btn", (msg) => {
    if (msg && msg.action === "capture") captureSnap("manual");
  });

  ctx.ui.onMessage("snap-settings", (msg) => {
    if (!msg || typeof msg !== "object") return;
    if (msg.action === "toggle-before-jump") autoSnapBeforeJump = Boolean(msg.checked);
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
  });

  ctx.filter("session.collect", (snap) => {
    snap.plugins[ctx.pluginId] = { snapIndex, chartTf, autoSnapBeforeJump, hotkey };
    return snap;
  });

  ctx.on("session.restore", (plugins) => {
    const saved = plugins && plugins[ctx.pluginId];
    if (saved) {
      if (Array.isArray(saved.snapIndex)) snapIndex = saved.snapIndex;
      if (saved.chartTf) chartTf = saved.chartTf;
      if (typeof saved.autoSnapBeforeJump === "boolean") autoSnapBeforeJump = saved.autoSnapBeforeJump;
      if (typeof saved.hotkey === "string") hotkey = saved.hotkey;
      persist();
      registerHk();
      renderUi();
    }
  });

  ctx.effect(() => {
    registerHk();
    renderUi();
  });
}
