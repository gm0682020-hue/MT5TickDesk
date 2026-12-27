const CTF_HEADER_SIZE = 64;
const CTF_OFFSET_ENTRIES = 30000;
const CTF_DATA_START = CTF_HEADER_SIZE + CTF_OFFSET_ENTRIES * 8; // 240064

function dayToIso(day) {
  const d = new Date(Number(day) * 86400000);
  return d.toISOString().slice(0, 10);
}

function normalizeSymbol(name) {
  const baseName = String(name || "SYMBOL").split(/[\\/]/).pop() || "SYMBOL";
  let stripped = baseName
    .replace(/\.ctf$/i, "")
    .replace(/^sim_ticks_/i, "")
    .replace(/^ticks_/i, "");
  // Strip only trailing year/quarter/date/part suffixes (keep index numbers like SPX_500, US_30, NAS_100)
  for (let i = 0; i < 3; i++) {
    const next = stripped.replace(
      /_(?:\d{4}-\d{2}-\d{2}|\d{4}-\d{4}|(?:19|20)\d{2}(?:\d{2})?(?:\d{2})?|Q[1-4]|part\d*|[1-9])$/i,
      ""
    );
    if (next === stripped || !next) break;
    stripped = next;
  }
  return stripped || "SYMBOL";
}

function readU64Le(dv, byteOffset) {
  const lo = dv.getUint32(byteOffset, true);
  const hi = dv.getUint32(byteOffset + 4, true);
  return lo + hi * 4294967296;
}

function parseCtfHeaderSlice(bytes, fileNameHint, totalSizeHint) {
  if (!bytes || bytes.length < CTF_HEADER_SIZE) {
    throw new Error("Truncated .ctf header");
  }
  const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const startDay = dv.getUint32(0, true);
  const endDay = dv.getUint32(4, true);
  const digits = dv.getUint32(8, true);
  if (endDay < startDay || endDay >= CTF_OFFSET_ENTRIES) {
    throw new Error(`Invalid day bounds: ${startDay}..${endDay}`);
  }
  if (digits > 10) {
    throw new Error(`Invalid digits: ${digits}`);
  }

  let nonEmptyDays = endDay - startDay + 1;
  if (bytes.length >= CTF_DATA_START) {
    nonEmptyDays = 0;
    const scanEnd = Math.min(CTF_OFFSET_ENTRIES, endDay + 2);
    for (let d = startDay; d <= endDay; d++) {
      const off0 = readU64Le(dv, CTF_HEADER_SIZE + d * 8);
      if (off0 === 0 || off0 < CTF_DATA_START) continue;
      if (totalSizeHint && off0 > totalSizeHint) continue;
      let off1 = totalSizeHint || Number.MAX_SAFE_INTEGER;
      for (let nd = d + 1; nd < scanEnd; nd++) {
        const cand = readU64Le(dv, CTF_HEADER_SIZE + nd * 8);
        if (cand !== 0) {
          off1 = cand;
          break;
        }
      }
      if (off1 > off0) nonEmptyDays += 1;
    }
  }

  return {
    symbol: normalizeSymbol(fileNameHint),
    startDay,
    endDay,
    digits,
    nonEmptyDays
  };
}

function buildStitchEntries(files) {
  const bySymbol = new Map();
  for (const f of files) {
    if (!bySymbol.has(f.symbol)) bySymbol.set(f.symbol, []);
    bySymbol.get(f.symbol).push(f);
  }

  const catalog = [];
  for (const [symbol, list] of bySymbol.entries()) {
    const sorted = [...list].sort(
      (a, b) => a.startDay - b.startDay || b.endDay - a.endDay || (b.size || 0) - (a.size || 0)
    );
    const segments = [];
    const gaps = [];
    let maxDigits = 0;
    let prevEnd = null;

    for (const item of sorted) {
      if (item.digits > maxDigits) maxDigits = item.digits;
      let effFrom = item.startDay;
      const effTo = item.endDay;
      if (prevEnd !== null) {
        if (effFrom <= prevEnd) {
          effFrom = prevEnd + 1;
        } else if (effFrom > prevEnd + 1) {
          const gapFrom = prevEnd + 1;
          const gapTo = effFrom - 1;
          gaps.push({
            fromDay: gapFrom,
            toDay: gapTo,
            gapDays: gapTo - gapFrom + 1,
            fromIso: dayToIso(gapFrom),
            toIso: dayToIso(gapTo)
          });
        }
      }
      if (effFrom > effTo) continue;
      prevEnd = effTo;
      segments.push({
        fileToken: item.fileToken || null,
        name: item.name,
        fromDay: effFrom,
        toDay: effTo,
        fromIso: dayToIso(effFrom),
        toIso: dayToIso(effTo),
        digits: item.digits,
        nonEmptyDays: item.nonEmptyDays
      });
    }

    if (segments.length > 0) {
      const firstDay = segments[0].fromDay;
      const lastDay = segments[segments.length - 1].toDay;
      catalog.push({
        symbol,
        digits: maxDigits,
        firstDay,
        lastDay,
        firstIso: dayToIso(firstDay),
        lastIso: dayToIso(lastDay),
        segments,
        gaps,
        readyToActivate: segments.every((s) => Boolean(s.fileToken))
      });
    }
  }

  catalog.sort((a, b) => a.symbol.localeCompare(b.symbol));
  return catalog;
}

export default function apply(ctx) {
  let files = Array.isArray(ctx.storage.get("files")) ? ctx.storage.get("files") : [];
  let folderEntries = Array.isArray(ctx.storage.get("folderEntries"))
    ? ctx.storage.get("folderEntries")
    : [];
  let activeSymbol = ctx.storage.get("activeSymbol") || null;
  let blindMode = Boolean(ctx.storage.get("blindMode"));
  let activeDisposer = null;
  let lastError = null;

  const persistMeta = () => {
    // Keep fileToken (persisted via Rust fs-grants.json) so stitched catalogs survive restarts!
    ctx.storage.set(
      "files",
      files.map((f) => ({
        name: f.name,
        fileToken: f.fileToken || null,
        symbol: f.symbol,
        startDay: f.startDay,
        endDay: f.endDay,
        digits: f.digits,
        nonEmptyDays: f.nonEmptyDays,
        size: f.size || 0
      }))
    );
    ctx.storage.set("folderEntries", folderEntries);
    ctx.storage.set("activeSymbol", activeSymbol);
    ctx.storage.set("blindMode", blindMode);
  };

  const getCatalog = () => buildStitchEntries(files);

  const pushWidgetState = () => {
    ctx.ui.post("catalog-settings", {
      type: "state",
      activeSymbol,
      blindMode,
      catalog: getCatalog(),
      folderEntries,
      lastError
    });
  };

  const activateSymbol = (symbol) => {
    const entries = getCatalog();
    const entry = entries.find((e) => e.symbol === symbol);
    if (!entry) {
      lastError = `Symbol '${symbol}' not found in catalog`;
      pushWidgetState();
      return false;
    }
    if (!entry.readyToActivate) {
      lastError = `Link .ctf file tokens via 'Add .ctf File' for ${symbol} before activating stitched playback.`;
      ctx.notice(lastError);
      pushWidgetState();
      return false;
    }
    let nextDisposer = null;
    try {
      nextDisposer = ctx.kernel.registerDataProvider({
        symbol: entry.symbol,
        digits: entry.digits,
        segments: entry.segments.map((s) => ({
          fileToken: s.fileToken,
          fromDay: s.fromDay,
          toDay: s.toDay,
          digits: s.digits
        }))
      });
    } catch (err) {
      lastError = `Failed to register provider for ${entry.symbol}: ${err && err.message ? err.message : err}`;
      ctx.notice(lastError);
      pushWidgetState();
      return false;
    }
    const prevDisposer = activeDisposer;
    activeDisposer = nextDisposer;
    if (prevDisposer) {
      try { prevDisposer(); } catch (_) {}
    }
    activeSymbol = entry.symbol;
    lastError = null;
    persistMeta();
    pushWidgetState();
    const gapMsg =
      entry.gaps.length > 0
        ? ` (${entry.gaps.length} gap${entry.gaps.length > 1 ? "s" : ""})`
        : "";
    ctx.notice(`Stitched provider active: ${entry.symbol}${gapMsg}`);
    return true;
  };

  const addPickedCtfFile = () => {
    const token = ctx.fs.pickOpen([{ name: "MT5TickDesk Tick Archive", extensions: ["ctf"] }]);
    if (!token) return;
    try {
      const slice = ctx.fs.readSlice(token, 0, CTF_DATA_START);
      let info = null;
      if (typeof ctx.fs.stat === "function") {
        try {
          info = ctx.fs.stat(token);
        } catch (_e) {
          info = null;
        }
      }
      const nameHint = (info && info.name) ? info.name : `archive_${files.length + 1}.ctf`;
      const sizeHint = (info && typeof info.size === "number" && info.size > 0) ? info.size : null;
      const meta = parseCtfHeaderSlice(slice, nameHint, sizeHint);
      files = files.filter(
        (f) =>
          !(
            f.symbol === meta.symbol &&
            f.startDay === meta.startDay &&
            f.endDay === meta.endDay
          )
      );
      files.push({
        fileToken: token,
        name: (info && info.name) ? info.name : `${meta.symbol}_${dayToIso(meta.startDay)}_${dayToIso(meta.endDay)}.ctf`,
        symbol: meta.symbol,
        startDay: meta.startDay,
        endDay: meta.endDay,
        digits: meta.digits,
        nonEmptyDays: meta.nonEmptyDays,
        size: (info && typeof info.size === "number") ? info.size : 0
      });
      lastError = null;
      persistMeta();
      pushWidgetState();
    } catch (err) {
      lastError = String(err && err.message ? err.message : err);
      ctx.notice(`Catalog error: ${lastError}`);
      pushWidgetState();
    }
  };

  const scanFolder = () => {
    const dirToken = ctx.fs.pickFolder();
    if (!dirToken) return;
    try {
      const entries = ctx.fs.listDir(dirToken, { recursive: true, extension: "ctf" });
      const discovered = [];
      for (const item of entries) {
        if (item.isDir || !/\.ctf$/i.test(item.name)) continue;
        const compositeToken = `${dirToken}::${item.name}`;
        const symbol = normalizeSymbol(item.name);
        let parsed = null;
        try {
          const slice = ctx.fs.readSlice(compositeToken, 0, CTF_DATA_START);
          parsed = parseCtfHeaderSlice(slice, item.name, item.size > 0 ? item.size : null);
        } catch (_e) {
          parsed = null;
        }
        if (parsed) {
          files = files.filter(
            (f) =>
              !(
                f.symbol === parsed.symbol &&
                f.startDay === parsed.startDay &&
                f.endDay === parsed.endDay
              )
          );
          files.push({
            fileToken: compositeToken,
            name: item.name,
            symbol: parsed.symbol,
            startDay: parsed.startDay,
            endDay: parsed.endDay,
            digits: parsed.digits,
            nonEmptyDays: parsed.nonEmptyDays,
            size: item.size || 0
          });
        }
        discovered.push({
          name: item.name,
          symbol: parsed ? parsed.symbol : symbol,
          size: item.size,
          startDay: parsed ? parsed.startDay : null,
          endDay: parsed ? parsed.endDay : null,
          digits: parsed ? parsed.digits : null,
          startIso: parsed ? dayToIso(parsed.startDay) : null,
          endIso: parsed ? dayToIso(parsed.endDay) : null
        });
      }
      folderEntries = discovered;
      lastError = null;
      persistMeta();
      pushWidgetState();
      ctx.notice(`Scanned ${discovered.length} .ctf archive(s)`);
    } catch (err) {
      lastError = String(err && err.message ? err.message : err);
      pushWidgetState();
    }
  };

  ctx.provide("data.provider@1", {
    getCatalog,
    getActiveSymbol: () => activeSymbol,
    getGaps: (symbol) => {
      const entry = getCatalog().find((e) => e.symbol === symbol);
      return entry ? entry.gaps : [];
    }
  });

  ctx.command("catalog.add-files", addPickedCtfFile);
  ctx.command("catalog.scan-folder", scanFolder);

  ctx.ui.onMessage("catalog-settings", (msg) => {
    if (!msg || typeof msg !== "object") return;
    if (msg.type === "ready" || msg.type === "refresh") {
      pushWidgetState();
    } else if (msg.type === "addFile") {
      addPickedCtfFile();
    } else if (msg.type === "scanFolder") {
      scanFolder();
    } else if (msg.type === "activate" && msg.symbol) {
      activateSymbol(String(msg.symbol));
    } else if (msg.type === "setBlindMode") {
      blindMode = Boolean(msg.blindMode);
      persistMeta();
      pushWidgetState();
    } else if (msg.type === "clearCatalog") {
      if (activeDisposer) {
        activeDisposer();
        activeDisposer = null;
      }
      files = [];
      folderEntries = [];
      activeSymbol = null;
      lastError = null;
      persistMeta();
      pushWidgetState();
    }
  });

  ctx.filter("session.collect", (snap) => {
    if (!snap || typeof snap !== "object") return snap;
    snap.plugins = snap.plugins || {};
    snap.plugins[ctx.pluginId] = {
      activeSymbol,
      blindMode,
      files: files.map((f) => ({
        name: f.name,
        fileToken: f.fileToken || null,
        symbol: f.symbol,
        startDay: f.startDay,
        endDay: f.endDay,
        digits: f.digits,
        nonEmptyDays: f.nonEmptyDays,
        size: f.size || 0
      })),
      catalog: getCatalog().map((e) => ({
        symbol: e.symbol,
        digits: e.digits,
        firstDay: e.firstDay,
        lastDay: e.lastDay,
        gaps: e.gaps,
        segmentCount: e.segments.length,
        segments: e.segments.map((s) => ({
          name: s.name,
          fileToken: s.fileToken || null,
          fromDay: s.fromDay,
          toDay: s.toDay,
          digits: s.digits,
          nonEmptyDays: s.nonEmptyDays
        }))
      }))
    };
    return snap;
  });

  ctx.on("session.restore", (plugins) => {
    const saved = plugins && plugins[ctx.pluginId];
    if (!saved) return;
    if (typeof saved.blindMode === "boolean") blindMode = saved.blindMode;
    if (Array.isArray(saved.files) && saved.files.length > 0) {
      const localByName = new Map(files.map((f) => [f.name, f]));
      files = saved.files.map((sf) => {
        const local = localByName.get(sf.name);
        return {
          ...sf,
          fileToken: sf.fileToken || (local && local.fileToken) || null
        };
      });
    } else if (Array.isArray(saved.catalog) && saved.catalog.length > 0 && files.length === 0) {
      const rebuilt = [];
      for (const entry of saved.catalog) {
        if (!Array.isArray(entry.segments)) continue;
        for (const seg of entry.segments) {
          rebuilt.push({
            fileToken: seg.fileToken || null,
            name: seg.name || `${entry.symbol}.ctf`,
            symbol: entry.symbol,
            startDay: seg.fromDay,
            endDay: seg.toDay,
            digits: seg.digits ?? entry.digits,
            nonEmptyDays: seg.nonEmptyDays || 0,
            size: 0
          });
        }
      }
      if (rebuilt.length > 0) files = rebuilt;
    }
    if (saved.activeSymbol) {
      activeSymbol = String(saved.activeSymbol);
      persistMeta();
      activateSymbol(activeSymbol);
    } else {
      persistMeta();
      pushWidgetState();
    }
  });

  ctx.effect(() => {
    if (activeSymbol && files.length > 0) {
      const curEntry = getCatalog().find((e) => e.symbol === activeSymbol);
      if (curEntry && curEntry.readyToActivate && !activeDisposer) {
        try {
          activeDisposer = ctx.kernel.registerDataProvider({
            symbol: curEntry.symbol,
            digits: curEntry.digits,
            segments: curEntry.segments.map((s) => ({
              fileToken: s.fileToken,
              fromDay: s.fromDay,
              toDay: s.toDay,
              digits: s.digits
            }))
          });
        } catch (_e) {
          // Leave unloaded gracefully if persisted token is stale
        }
      }
    }
    return () => {
      if (activeDisposer) {
        activeDisposer();
        activeDisposer = null;
      }
    };
  });
}
