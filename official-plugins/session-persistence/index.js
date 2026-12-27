function formatStamp() {
  const d = new Date();
  const p = (n) => String(n).padStart(2, "0");
  const ms = String(d.getUTCMilliseconds()).padStart(3, "0");
  return `${d.getUTCFullYear()}${p(d.getUTCMonth() + 1)}${p(d.getUTCDate())}_${p(d.getUTCHours())}${p(d.getUTCMinutes())}${p(d.getUTCSeconds())}_${ms}`;
}

function parseChecksumFile(text) {
  const entries = [];
  for (const line of String(text || "").split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    const m = /^([0-9a-f]{64})\s+(.+)$/i.exec(trimmed);
    if (m) entries.push({ sha256: m[1].toLowerCase(), file: m[2].trim() });
  }
  return entries;
}

export default function apply(ctx) {
  const enc = new TextEncoder();
  const dec = new TextDecoder();

  let dirToken = ctx.storage.get("dirToken") || null;
  if (dirToken) {
    try {
      ctx.fs.listDir(dirToken, { recursive: false });
      ctx.storage.set("dirToken", dirToken);
    } catch (_e) {
      dirToken = null;
      ctx.storage.set("dirToken", null);
    }
  }
  const rawInterval = ctx.storage.get("intervalSec");
  let intervalSec =
    rawInterval === 0 || rawInterval === "0"
      ? 0
      : Math.max(15, Math.min(3600, Number(rawInterval ?? 60)));
  let keepBackups = Math.max(1, Math.min(50, Number(ctx.storage.get("keepBackups") || 10)));
  let dirty = false;
  let statusText = "Idle";
  let statusTone = "neutral";
  let lastSavedIso = ctx.storage.get("lastSavedIso") || null;
  let autoTimerId = null;
  let debounceTimerId = null;
  let backupListCache = [];

  const renderUi = () => {
    const showBadge = (statusText && statusText !== "Idle") || dirty;
    const badgeText = dirty && statusText === "Idle" ? "Unsaved" : dirty ? `${statusText}*` : statusText;
    const badgeTone = dirty ? "warning" : statusTone;
    const pillChildren = [
      {
        kind: "button",
        id: "sp-save",
        label: dirty ? "Save*" : "Save",
        title: lastSavedIso
          ? `Save replay checkpoint (last saved: ${lastSavedIso}${dirty ? " · unsaved changes" : ""})`
          : "Save replay checkpoint (link folder in Settings -> Session Persistence)",
        variant: "ghost",
        action: "save-now"
      }
    ];
    if (showBadge) {
      pillChildren.push({
        kind: "badge",
        id: "sp-status",
        text: badgeText,
        title: "Session save status",
        tone: badgeTone
      });
    }
    ctx.ui.render("save-pill", {
      kind: "stack",
      direction: "row",
      gap: 3,
      children: pillChildren
    });

    const backupRows = backupListCache.slice(0, keepBackups).map((name) => ({
      id: name,
      cells: [name],
      action: "restore-backup",
      actionLabel: "Restore"
    }));

    ctx.ui.render("session-settings", {
      kind: "stack",
      direction: "column",
      gap: 10,
      children: [
        {
          kind: "text",
          text: dirToken
            ? `Session folder linked (${lastSavedIso ? `last saved ${lastSavedIso}` : "ready"})`
            : "No session folder linked yet.",
          muted: true
        },
        {
          kind: "stack",
          direction: "row",
          gap: 8,
          children: [
            { kind: "button", id: "sp-link", label: "Choose Session Folder", variant: "secondary", action: "pick-folder" },
            { kind: "button", id: "sp-save-btn", label: "Save Now", variant: "primary", action: "save-now" },
            { kind: "button", id: "sp-load-btn", label: "Load & Verify", variant: "secondary", action: "load-now" },
            { kind: "button", id: "sp-refresh-baks", label: "Refresh Backups", variant: "ghost", action: "refresh-backups" }
          ]
        },
        {
          kind: "input",
          id: "sp-interval",
          label: "Auto-Save Interval (seconds, 0=off, 15..3600)",
          value: String(intervalSec),
          inputType: "number",
          action: "set-interval"
        },
        {
          kind: "input",
          id: "sp-backups",
          label: "Rotating Backups Kept (default 10, max 50)",
          value: String(keepBackups),
          inputType: "number",
          action: "set-backups"
        },
        ...(backupRows.length > 0
          ? [
              { kind: "text", text: `Available Backups (${backupRows.length})`, muted: false },
              { kind: "row-list", id: "sp-backup-list", rows: backupRows }
            ]
          : [{ kind: "text", text: "No rotating backups found yet.", muted: true }])
      ]
    });
  };

  const ensureDirToken = () => {
    if (dirToken) return dirToken;
    const picked = ctx.fs.pickFolder();
    if (picked) {
      dirToken = picked;
      ctx.storage.set("dirToken", dirToken);
    }
    return dirToken;
  };

  const verifyBundleInPrefix = (tok, prefix) => {
    const pfx = prefix ? `${prefix}/` : "";
    const rawSums = dec.decode(ctx.fs.readInDir(tok, `${pfx}checksums.sha256`));
    const entries = parseChecksumFile(rawSums);
    if (entries.length === 0) throw new Error("Empty checksums.sha256");

    const files = {};
    for (const e of entries) {
      const bytes = ctx.fs.readInDir(tok, `${pfx}${e.file}`);
      const actual = ctx.crypto.sha256(bytes);
      if (actual !== e.sha256) {
        throw new Error(`SHA-256 mismatch on ${pfx}${e.file}`);
      }
      files[e.file] = bytes;
    }
    if (!files["session.json"]) throw new Error("Missing session.json");
    return files;
  };

  const listBackupDirs = (tok) => {
    const norm = (s) => String(s || "").replace(/\\/g, "/");
    const all = ctx.fs.listDir(tok, { recursive: false });
    const names = new Set();
    for (const entry of all) {
      const n = norm(entry.name);
      if (n.startsWith("backups/snap_") || (entry.isDir && n.startsWith("snap_"))) {
        names.add(n.replace(/^backups\//, "").split("/")[0]);
      }
    }
    // Also check recursive listing if host returns nested files under backups/
    if (names.size === 0) {
      const rec = ctx.fs.listDir(tok, { recursive: true });
      for (const entry of rec) {
        const n = norm(entry.name);
        const m = /^backups\/(snap_[^/]+)\//.exec(n);
        if (m) names.add(m[1]);
      }
    }
    return [...names].sort().reverse();
  };

  const refreshBackupList = () => {
    if (!dirToken) {
      backupListCache = [];
      return;
    }
    try {
      backupListCache = listBackupDirs(dirToken);
    } catch (_e) {
      backupListCache = [];
    }
  };

  const rotateExistingPrimaryToBackup = (tok) => {
    try {
      verifyBundleInPrefix(tok, "");
    } catch (_e) {
      return; // No valid primary yet or primary already corrupt — never overwrite a good backup with corrupt primary!
    }
    const snapDir = `backups/snap_${formatStamp()}`;
    const candidateFiles = ["session.json", "journal.json", "drawings.json", "checksums.sha256"];
    for (const f of candidateFiles) {
      try {
        ctx.fs.copyInDir(tok, f, `${snapDir}/${f}`);
      } catch (_e) {
        // Optional sidecar absent
      }
    }
    const snaps = listBackupDirs(tok);
    for (let i = keepBackups; i < snaps.length; i++) {
      try {
        ctx.fs.removeInDir(tok, `backups/${snaps[i]}`);
      } catch (_e) {
        // Ignore cleanup errors
      }
    }
  };

  const saveNow = (opts) => {
    const silent = Boolean(opts && opts.silent);
    const tok = ensureDirToken();
    if (!tok) return false;

    try {
      const cursor = ctx.replay.getCursor();
      const collected = ctx.applyFilter("session.collect", {
        schemaVersion: 1,
        savedAtUtc: Math.floor(Date.now() / 1000),
        explicit: !silent,
        cursor,
        plugins: {}
      });

      const plugins = collected.plugins || {};
      const journalData = plugins["quick-journal"] || null;
      const drawingsData = plugins["drawings-templates"] || null;
      const sessionMeta = {
        schemaVersion: 1,
        savedAtUtc: collected.savedAtUtc,
        cursor: collected.cursor,
        plugins
      };

      rotateExistingPrimaryToBackup(tok);

      const written = [];
      const writeJson = (rel, obj) => {
        const bytes = enc.encode(JSON.stringify(obj, null, 2));
        ctx.fs.writeAtomicInDir(tok, rel, bytes);
        written.push({ file: rel, sha256: ctx.crypto.sha256(bytes) });
      };

      writeJson("session.json", sessionMeta);
      if (journalData !== null) writeJson("journal.json", journalData);
      if (drawingsData !== null) writeJson("drawings.json", drawingsData);

      const manifestTxt = `${written.map((w) => `${w.sha256}  ${w.file}`).join("\n")}\n`;
      ctx.fs.writeAtomicInDir(tok, "checksums.sha256", enc.encode(manifestTxt));

      dirty = false;
      lastSavedIso = new Date().toISOString().replace("T", " ").slice(0, 19) + "Z";
      ctx.storage.set("lastSavedIso", lastSavedIso);
      statusText = "Saved";
      statusTone = "positive";
      refreshBackupList();
      renderUi();
      if (!silent) ctx.notice(`Session saved (${lastSavedIso})`);
      return true;
    } catch (err) {
      statusText = "Save Error";
      statusTone = "negative";
      renderUi();
      ctx.notice(`Session save failed: ${err && err.message ? err.message : err}`);
      return false;
    }
  };

  const applyLoadedBundle = (files) => {
    const sessionMeta = JSON.parse(dec.decode(files["session.json"]));
    if (files["journal.json"] && (!sessionMeta.plugins || !sessionMeta.plugins["quick-journal"])) {
      sessionMeta.plugins = sessionMeta.plugins || {};
      sessionMeta.plugins["quick-journal"] = JSON.parse(dec.decode(files["journal.json"]));
    }
    if (files["drawings.json"] && (!sessionMeta.plugins || !sessionMeta.plugins["drawings-templates"])) {
      sessionMeta.plugins = sessionMeta.plugins || {};
      sessionMeta.plugins["drawings-templates"] = JSON.parse(dec.decode(files["drawings.json"]));
    }
    if (sessionMeta.cursor) {
      ctx.replay.restoreCursor(sessionMeta.cursor);
    }
    if (sessionMeta.plugins) {
      ctx.emit("session.restore", sessionMeta.plugins);
    }
    dirty = false;
    return sessionMeta;
  };

  const loadNow = () => {
    const tok = ensureDirToken();
    if (!tok) return false;
    try {
      const files = verifyBundleInPrefix(tok, "");
      applyLoadedBundle(files);
      statusText = "Loaded";
      statusTone = "positive";
      renderUi();
      ctx.notice("Session verified (SHA-256) and restored");
      return true;
    } catch (primaryErr) {
      const snaps = listBackupDirs(tok);
      for (const snapName of snaps) {
        try {
          const bakFiles = verifyBundleInPrefix(tok, `backups/${snapName}`);
          applyLoadedBundle(bakFiles);
          statusText = `Backup ${snapName}`;
          statusTone = "warning";
          renderUi();
          ctx.notice(`Primary session corrupt — restored verified backup ${snapName}`);
          return true;
        } catch (_bakErr) {
          // Try next older backup
        }
      }
      statusText = "Corrupt";
      statusTone = "negative";
      renderUi();
      ctx.notice(`Session load failed: ${primaryErr && primaryErr.message ? primaryErr.message : primaryErr}`);
      return false;
    }
  };

  const resetAutoSaveTimer = () => {
    if (autoTimerId !== null) {
      ctx.clearInterval(autoTimerId);
      autoTimerId = null;
    }
    if (intervalSec > 0) {
      autoTimerId = ctx.setInterval(() => {
        if (dirty && dirToken) {
          try {
            saveNow({ silent: true });
          } catch (_e) {
            dirToken = null;
            ctx.storage.set("dirToken", null);
            statusText = "Folder Lost";
            statusTone = "warning";
            renderUi();
          }
        }
      }, intervalSec * 1000);
    }
  };

  const restoreBackupByName = (snapName) => {
    const tok = ensureDirToken();
    if (!tok || !snapName) return false;
    try {
      const cleanName = String(snapName).replace(/[\\/]/g, "");
      const bakFiles = verifyBundleInPrefix(tok, `backups/${cleanName}`);
      applyLoadedBundle(bakFiles);
      statusText = `Backup ${cleanName}`;
      statusTone = "warning";
      renderUi();
      ctx.notice(`Restored backup ${cleanName}`);
      return true;
    } catch (err) {
      statusText = "Backup Error";
      statusTone = "negative";
      renderUi();
      ctx.notice(`Backup restore failed: ${err && err.message ? err.message : err}`);
      return false;
    }
  };

  const scheduleDebouncedSave = () => {
    if (!dirToken) return;
    if (debounceTimerId !== null) {
      ctx.clearTimeout(debounceTimerId);
      debounceTimerId = null;
    }
    debounceTimerId = ctx.setTimeout(() => {
      debounceTimerId = null;
      if (dirty && dirToken) saveNow({ silent: true });
    }, 500);
  };

  ctx.provide("session.manager@1", {
    saveNow,
    loadNow,
    listBackups: () => { refreshBackupList(); return [...backupListCache]; },
    restoreBackup: restoreBackupByName,
    getStatus: () => ({ dirty, statusText, lastSavedIso, hasFolder: Boolean(dirToken) })
  });

  ctx.effect(() => {
    const disposers = [];
    const track = (d) => { if (typeof d === "function") disposers.push(d); };
    let lastPlaybackSaveMs = 0;
    track(ctx.on("tick.batch", () => {
      if (!dirty) {
        dirty = true;
        renderUi();
      }
      const now = Date.now();
      if (now - lastPlaybackSaveMs >= 10000) {
        lastPlaybackSaveMs = now;
        scheduleDebouncedSave();
      }
    }));
    track(ctx.on("session.dirty", () => {
      dirty = true;
      renderUi();
    }));
    track(ctx.on("journal.changed", () => {
      dirty = true;
      renderUi();
      if (dirToken) scheduleDebouncedSave();
    }));
    track(ctx.on("replay.state", (evt) => {
      if (
        evt &&
        evt.current === "Paused" &&
        (evt.previous === "Jumping" || evt.previous === "Playing" || evt.previous === "WarmingUp")
      ) {
        dirty = true;
        if (dirToken) saveNow({ silent: true });
        else renderUi();
      }
    }));
    track(ctx.on("onBeforeClose", () => {
      if (debounceTimerId !== null) {
        ctx.clearTimeout(debounceTimerId);
        debounceTimerId = null;
      }
      if (dirToken) saveNow({ silent: true });
    }));
    track(ctx.ui.onMessage("save-pill", (msg) => {
      if (msg && msg.action === "save-now") saveNow();
    }));
    track(ctx.ui.onMessage("session-settings", (msg) => {
      if (!msg || typeof msg !== "object") return;
      if (msg.action === "pick-folder") {
        const tok = ctx.fs.pickFolder();
        if (tok) {
          dirToken = tok;
          ctx.storage.set("dirToken", dirToken);
          refreshBackupList();
          renderUi();
        }
      } else if (msg.action === "save-now") {
        saveNow();
      } else if (msg.action === "load-now") {
        loadNow();
      } else if (msg.action === "refresh-backups") {
        refreshBackupList();
        renderUi();
      } else if (msg.action === "restore-backup" && msg.rowId) {
        restoreBackupByName(String(msg.rowId));
      } else if (msg.action === "set-interval") {
        const rawStr = msg.value === null || msg.value === undefined ? "" : String(msg.value).trim();
        if (rawStr === "") {
          // Ignore blank input instead of coercing Number("") === 0!
          renderUi();
          return;
        }
        const numVal = Number(rawStr);
        if (!Number.isFinite(numVal)) {
          renderUi();
          return;
        }
        const parsed = Math.trunc(numVal);
        intervalSec = parsed <= 0 ? 0 : Math.max(15, Math.min(3600, parsed));
        ctx.storage.set("intervalSec", intervalSec);
        resetAutoSaveTimer();
        renderUi();
      } else if (msg.action === "set-backups") {
        const rawStr = msg.value === null || msg.value === undefined ? "" : String(msg.value).trim();
        const numVal = Number(rawStr);
        if (rawStr !== "" && Number.isFinite(numVal)) {
          keepBackups = Math.max(1, Math.min(50, Math.trunc(numVal)));
          ctx.storage.set("keepBackups", keepBackups);
        }
        renderUi();
      }
    }));
    refreshBackupList();
    resetAutoSaveTimer();
    renderUi();
    return () => {
      for (const d of disposers) {
        try { d(); } catch (_e) { /* ignore */ }
      }
      if (debounceTimerId !== null) {
        ctx.clearTimeout(debounceTimerId);
        debounceTimerId = null;
      }
      if (autoTimerId !== null) {
        ctx.clearInterval(autoTimerId);
        autoTimerId = null;
      }
    };
  });
}
