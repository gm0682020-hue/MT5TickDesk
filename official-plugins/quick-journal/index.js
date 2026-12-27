const DEFAULT_SCHEMA = {
  directions: [
    { id: "sell", label: "Sell", color: "#DC2626", key: "1" },
    { id: "buy", label: "Buy", color: "#16A34A", key: "2" }
  ],
  setups: [
    { id: "setup-a", label: "Setup A", color: "#2563EB", key: "Q", mode: "multi" },
    { id: "setup-b", label: "Setup B", color: "#7C3AED", key: "W", mode: "multi" },
    { id: "setup-c", label: "Setup C", color: "#D97706", key: "E", mode: "exclusive" },
    { id: "setup-d", label: "Setup D", color: "#0891B2", key: "R", mode: "exclusive" }
  ],
  outcomes: [
    { id: "tp", label: "TP", color: "#16A34A", key: "A" },
    { id: "sl", label: "SL", color: "#DC2626", key: "S" },
    { id: "be", label: "BE", color: "#D97706", key: "D" }
  ],
  // Back-compat shape derived dynamically for existing iframe UI consumers
  setupGroups: [],
  includeMissed: false,
  includeNote: false,
  includeRMultiple: false,
  blindMode: true,
  recentCount: 5
};

function normKey(k) {
  return String(k || "").trim().toUpperCase();
}

function sanitizeSchema(raw) {
  const s = raw && typeof raw === "object" ? raw : {};
  const dirs =
    Array.isArray(s.directions) && s.directions.length >= 2 && typeof s.directions[0] === "object"
      ? s.directions.map((d, idx) => ({
          id: String(d.id || `dir-${idx}`),
          label: String(d.label || (idx === 0 ? "Sell" : "Buy")),
          color: String(d.color || (idx === 0 ? "#DC2626" : "#16A34A")),
          key: normKey(d.key || (idx === 0 ? "1" : "2"))
        }))
      : DEFAULT_SCHEMA.directions.map((d) => ({ ...d }));

  const setups =
    Array.isArray(s.setups) && s.setups.length > 0
      ? s.setups.map((st, idx) => ({
          id: String(st.id || `setup-${idx}`),
          label: String(st.label || `Setup ${idx + 1}`),
          color: String(st.color || "#2563EB"),
          key: normKey(st.key || ""),
          mode: st.mode === "exclusive" ? "exclusive" : "multi"
        }))
      : DEFAULT_SCHEMA.setups.map((st) => ({ ...st }));

  const outs =
    Array.isArray(s.outcomes) && s.outcomes.length >= 2 && typeof s.outcomes[0] === "object"
      ? s.outcomes.map((o, idx) => ({
          id: String(o.id || `out-${idx}`),
          label: String(o.label || ["TP", "SL", "BE"][idx] || `Out ${idx + 1}`),
          color: String(o.color || ["#16A34A", "#DC2626", "#D97706"][idx] || "#6B7280"),
          key: normKey(o.key || ["A", "S", "D"][idx] || "")
        }))
      : DEFAULT_SCHEMA.outcomes.map((o) => ({ ...o }));

  return {
    directions: dirs,
    setups,
    outcomes: outs,
    setupGroups: [
      {
        id: "primary",
        label: "Setups",
        selection: "multi",
        items: setups.map((st) => st.label)
      }
    ],
    includeMissed: Boolean(s.includeMissed),
    includeNote: Boolean(s.includeNote),
    includeRMultiple: Boolean(s.includeRMultiple),
    blindMode: s.blindMode === undefined ? true : Boolean(s.blindMode),
    recentCount: Math.max(1, Math.min(25, Math.trunc(Number(s.recentCount) || 5)))
  };
}

/**
 * Pure FSM reducer for keyboard-first trade capture:
 *  L0 EMPTY   : 1/2 -> L1 DIR | else ignored
 *  L1 DIR     : 1/2 toggles/edits in-level (same key -> L0) | Setup -> L2 | Result/Enter -> L0
 *  L2 SETUP   : Setup edits/toggles (mixed multi/exclusive "Last Decision Wins"; 0 left -> L1)
 *               | Result -> L3 | 1/2 or Enter -> L0
 *  L3 RESULT  : Result edits in-level (same key -> L2) | Enter -> COMMIT+L0 | 1/2 or Setup -> L0
 */
function emptyDraft() {
  return { level: 0, directionId: null, setupIds: [], outcomeId: null };
}

function applySetupDecision(activeIds, setup, schemaSetups) {
  const idx = activeIds.indexOf(setup.id);
  if (idx >= 0) {
    return activeIds.filter((id) => id !== setup.id);
  }
  if (setup.mode === "exclusive") {
    // Exclusive clears ALL conflicting multi or previous exclusive setups (Last Decision Wins)
    return [setup.id];
  }
  // Multi clears any currently active exclusive setup, keeps other active multi setups
  const byId = new Map(schemaSetups.map((s) => [s.id, s]));
  const keptMulti = activeIds.filter((id) => {
    const item = byId.get(id);
    return item && item.mode === "multi";
  });
  keptMulti.push(setup.id);
  return keptMulti;
}

export default function apply(ctx) {
  let schema = sanitizeSchema(ctx.storage.get("schema"));
  let trades = Array.isArray(ctx.storage.get("trades")) ? ctx.storage.get("trades") : [];
  let nextSeq = Number(
    ctx.storage.get("nextSeq") ||
      (trades.length > 0 ? Math.max(...trades.map((t) => Number(t.seq) || 0)) + 1 : 1)
  );
  let draft = emptyDraft();
  let lastCommit = { seq: 0, tokens: [] };
  let newSetupLabel = "OB";
  let newSetupKey = "T";
  let newSetupColor = "#0EA5E9";
  let newSetupMode = "multi";
  let undoSnapshot = null;
  let undoTimer = null;
  let dynamicCmdDisposers = [];

  const persist = () => {
    ctx.storage.set("schema", schema);
    ctx.storage.set("trades", trades);
    ctx.storage.set("nextSeq", nextSeq);
  };

  let lastReplayDate = "";
  const getReplayDate = () => {
    const snap = ctx.replay.state();
    const utcSec =
      snap && snap.utc_sec > 0
        ? snap.utc_sec
        : snap && snap.start_day > 0
          ? snap.start_day * 86400
          : 0;
    if (utcSec <= 0) return "---- -- --";
    const tz = ctx.inject("time.projector?");
    if (tz && typeof tz.formatChartDate === "function") {
      return tz.formatChartDate(utcSec);
    }
    // Use chart_ms computed by Core's active timezone projector when timezone-presets is off!
    if (snap && Number(snap.chart_ms) > 0) {
      return new Date(Math.floor(Number(snap.chart_ms))).toISOString().slice(0, 10);
    }
    return ctx.tz.convert(utcSec, "UTC").date_iso;
  };

  const buildRailPayload = () => {
    const dir = schema.directions.find((d) => d.id === draft.directionId) || null;
    const pickedSetups = draft.setupIds
      .map((id) => schema.setups.find((s) => s.id === id))
      .filter(Boolean);
    const out = schema.outcomes.find((o) => o.id === draft.outcomeId) || null;
    return {
      level: draft.level,
      directionColor: dir ? dir.color : null,
      directionLabel: dir ? dir.label : null,
      setupSegments: pickedSetups.map((s) => ({ label: s.label, color: s.color })),
      resultColor: out ? out.color : null,
      resultLabel: out ? out.label : null,
      lastCommit
    };
  };

  const renderRail = () => {
    const rail = buildRailPayload();
    ctx.ui.render("journal-rail", {
      kind: "text",
      id: "journal-rail-state",
      text: JSON.stringify(rail)
    });
    ctx.emit("journal.stateChanged", rail);
  };

  const resetDraft = (reason) => {
    draft = emptyDraft();
    renderRail();
    if (reason) {
      ctx.trace.span("journal.fsm.reset", { reason });
    }
  };

  // Register dynamic setup + direction + outcome hotkeys & command handlers
  const registerDynamicHotkeys = () => {
    for (const d of dynamicCmdDisposers) {
      try { d(); } catch (_e) { /* ignore */ }
    }
    dynamicCmdDisposers = [];
    for (const d of schema.directions) {
      dynamicCmdDisposers.push(ctx.command(`journal.dir.${d.id}`, () => handleDirectionKey(d.id)));
      if (d.key && ctx.hotkeys && typeof ctx.hotkeys.register === "function") {
        ctx.hotkeys.register({
          id: `journal.dir.${d.id}`,
          label: `Journal: ${d.label}`,
          group: "Quick Journal",
          defaultKey: d.key,
          allowInCollapsed: true
        });
      }
    }
    for (const st of schema.setups) {
      dynamicCmdDisposers.push(ctx.command(`journal.setup.${st.id}`, () => handleSetupKey(st)));
      if (st.key && ctx.hotkeys && typeof ctx.hotkeys.register === "function") {
        ctx.hotkeys.register({
          id: `journal.setup.${st.id}`,
          label: `Journal: ${st.label} (${st.mode})`,
          group: "Quick Journal",
          defaultKey: st.key,
          allowInCollapsed: true
        });
      }
    }
    for (const o of schema.outcomes) {
      dynamicCmdDisposers.push(ctx.command(`journal.res.${o.id}`, () => handleOutcomeKey(o.id)));
      if (o.key && ctx.hotkeys && typeof ctx.hotkeys.register === "function") {
        ctx.hotkeys.register({
          id: `journal.res.${o.id}`,
          label: `Journal: ${o.label}`,
          group: "Quick Journal",
          defaultKey: o.key,
          allowInCollapsed: true
        });
      }
    }
    if (ctx.hotkeys && typeof ctx.hotkeys.register === "function") {
      ctx.hotkeys.register({
        id: "journal.save",
        label: "Journal: Commit / Save Trade",
        group: "Quick Journal",
        defaultKey: "Enter",
        allowInCollapsed: true
      });
      ctx.hotkeys.register({
        id: "journal.cancel",
        label: "Journal: Cancel / Reset Draft",
        group: "Quick Journal",
        defaultKey: "Escape",
        allowInCollapsed: true
      });
      ctx.hotkeys.register({
        id: "journal.undo",
        label: "Journal: Undo Last Trade",
        group: "Quick Journal",
        defaultKey: "Ctrl+Z",
        allowInCollapsed: true
      });
    }
  };

  // Strict Blind Mode live view: zero win-rate, counts, streaks, or equity fields!
  const buildLiveView = () => {
    const n = schema.recentCount;
    const recent = trades
      .slice(-n)
      .reverse()
      .map((t) => ({
        id: t.id,
        seq: t.seq,
        replay_date: t.replay_date,
        symbol: t.symbol,
        direction: t.direction,
        setups: Array.isArray(t.setups) ? [...t.setups] : [],
        result: t.result,
        extra: t.extra || {}
      }));
    return {
      replay_date: getReplayDate(),
      recent_trades: recent,
      total_trades: trades.length,
      recent_limit: n,
      blind_mode: schema.blindMode,
      schema: {
        ...schema,
        directions: schema.directions.map((d) => d.label),
        outcomes: schema.outcomes.map((o) => o.label)
      },
      draft: buildRailPayload(),
      can_undo: undoSnapshot !== null
    };
  };

  const pushLiveView = () => {
    ctx.ui.post("journal-drawer", {
      type: "state",
      view: buildLiveView()
    });
  };

  const renderToggle = () => {
    // Date is now displayed directly beside the replay clock on the top row of FocusBar
    // (no duplicate bottom-row date pill).
  };

  const renderSettings = () => {
    const setupRows = schema.setups.map((st) => ({
      id: st.id,
      cells: [st.label, `Key: ${st.key || "-"}`, st.mode, st.color],
      action: "remove-setup",
      actionLabel: "Remove"
    }));
    ctx.ui.render("journal-schema", {
      kind: "stack",
      direction: "column",
      gap: 10,
      children: [
        {
          kind: "text",
          text: "Keyboard FSM: 1=Sell, 2=Buy -> Setup(s) Q/W/E/R -> A=TP, S=SL, D=BE -> Enter=Save. In-level edits allowed; skipped or backward step resets to empty. Mixed multi/exclusive uses Last Decision Wins.",
          muted: true
        },
        {
          kind: "checkbox",
          id: "j-blind",
          label: "Strict Blind Mode (hide all statistics during replay)",
          checked: schema.blindMode,
          action: "toggle-blind"
        },
        {
          kind: "row-list",
          id: "j-setup-list",
          rows: setupRows
        },
        {
          kind: "stack",
          direction: "row",
          gap: 6,
          children: [
            { kind: "input", id: "j-new-label", label: "Setup Name", value: newSetupLabel, action: "edit-setup-label" },
            { kind: "input", id: "j-new-key", label: "Key", value: newSetupKey, action: "edit-setup-key" },
            { kind: "input", id: "j-new-color", label: "Color", value: newSetupColor, action: "edit-setup-color" },
            {
              kind: "select",
              id: "j-new-mode",
              label: "Mode",
              value: newSetupMode,
              options: [
                { value: "multi", label: "multi" },
                { value: "exclusive", label: "exclusive" }
              ],
              action: "edit-setup-mode"
            },
            { kind: "button", id: "j-add-setup", label: "Add", variant: "primary", action: "add-setup" }
          ]
        },
        {
          kind: "input",
          id: "j-recent",
          label: "Recent Trades Shown (1..25)",
          value: String(schema.recentCount),
          inputType: "number",
          action: "set-recent"
        }
      ]
    });
  };

  const armUndo = (prevTrades, prevSeq, label) => {
    if (undoTimer !== null) {
      ctx.clearTimeout(undoTimer);
      undoTimer = null;
    }
    undoSnapshot = { trades: prevTrades, nextSeq: prevSeq, label };
    undoTimer = ctx.setTimeout(() => {
      undoSnapshot = null;
      undoTimer = null;
      pushLiveView();
    }, 5000);
  };

  const undoLast = () => {
    if (!undoSnapshot) return false;
    if (undoTimer !== null) {
      ctx.clearTimeout(undoTimer);
      undoTimer = null;
    }
    trades = undoSnapshot.trades;
    nextSeq = undoSnapshot.nextSeq;
    const lbl = undoSnapshot.label;
    undoSnapshot = null;
    persist();
    pushLiveView();
    ctx.emit("session.dirty", { source: ctx.pluginId });
    ctx.notice(`Undid: ${lbl}`);
    return true;
  };

  const emitCommitToast = (dirObj, setupObjs, outObj) => {
    const tokens = [];
    if (dirObj) tokens.push({ label: dirObj.label, color: dirObj.color });
    for (const s of setupObjs) tokens.push({ label: s.label, color: s.color });
    if (outObj) tokens.push({ label: outObj.label, color: outObj.color });
    lastCommit = {
      seq: lastCommit.seq + 1,
      tokens,
      directionColor: dirObj ? dirObj.color : null,
      setupSegments: setupObjs.map((s) => ({ label: s.label, color: s.color })),
      resultColor: outObj ? outObj.color : null
    };
    renderRail();
    // Pure colored labels — zero numbers, zero keybinds, zero prefix labels!
    ctx.emit("journal.commitToast", { tokens });
    const summaryText = tokens.map((t) => t.label).join(" ");
    ctx.notice(summaryText);
  };

  const addTrade = (payload) => {
    const snap = ctx.replay.state();
    const replayDate = getReplayDate();
    if (replayDate === "---- -- --") {
      ctx.notice("Load a .ctf session before logging trades");
      return null;
    }
    const prevTrades = trades.map((t) => ({
      ...t,
      setups: [...t.setups],
      extra: { ...t.extra }
    }));
    const prevSeq = nextSeq;
    const dirLabel = String(payload.direction || schema.directions[0].label);
    const setupLabels = Array.isArray(payload.setups) ? payload.setups.map(String) : [];
    const resLabel = String(payload.result || schema.outcomes[0].label);

    const seq = nextSeq++;
    const entry = {
      id: `tr_${seq}_${Date.now()}`,
      seq,
      replay_date: replayDate,
      symbol: (snap && snap.symbol) || "SYMBOL",
      direction: dirLabel,
      setups: setupLabels,
      result: resLabel,
      extra: payload.extra && typeof payload.extra === "object" ? { ...payload.extra } : {},
      logged_at_utc: Math.floor(Date.now() / 1000),
      edited_at_utc: null
    };
    trades.push(entry);
    armUndo(prevTrades, prevSeq, `${entry.direction} ${entry.result}`);
    persist();
    pushLiveView();
    const dirObj = schema.directions.find((d) => d.label === dirLabel) || { label: dirLabel, color: "#171717" };
    const setupObjs = setupLabels.map((lbl) => {
      const found = schema.setups.find((s) => s.label === lbl);
      return { label: lbl, color: found ? found.color : "#2563EB" };
    });
    const outObj = schema.outcomes.find((o) => o.label === resLabel) || { label: resLabel, color: "#16A34A" };
    emitCommitToast(dirObj, setupObjs, outObj);
    ctx.emit("journal.changed", { action: "add", tradeId: entry.id });
    ctx.emit("session.dirty", { source: ctx.pluginId });
    return entry;
  };

  // --- Strict FSM Step Handlers ---
  const handleDirectionKey = (dirId) => {
    if (draft.level === 0) {
      draft = { level: 1, directionId: dirId, setupIds: [], outcomeId: null };
      renderRail();
      pushLiveView();
    } else if (draft.level === 1) {
      if (draft.directionId === dirId) {
        resetDraft("dir-toggle-off");
      } else {
        draft.directionId = dirId; // in-level edit allowed!
        renderRail();
      }
      pushLiveView();
    } else {
      // Backward step from L2 or L3 -> reset to L0!
      resetDraft("backward-dir");
      pushLiveView();
    }
  };

  const handleSetupKey = (setup) => {
    if (draft.level === 0) {
      return; // ignored at L0
    }
    if (draft.level === 1) {
      draft = {
        level: 2,
        directionId: draft.directionId,
        setupIds: [setup.id],
        outcomeId: null
      };
      renderRail();
      pushLiveView();
    } else if (draft.level === 2) {
      const next = applySetupDecision(draft.setupIds, setup, schema.setups);
      if (next.length === 0) {
        draft = { level: 1, directionId: draft.directionId, setupIds: [], outcomeId: null };
      } else {
        draft.setupIds = next;
      }
      renderRail();
      pushLiveView();
    } else {
      // Backward step from L3 -> reset to L0!
      resetDraft("backward-setup");
      pushLiveView();
    }
  };

  const handleOutcomeKey = (outcomeId) => {
    if (draft.level === 0) {
      return; // ignored at L0
    }
    if (draft.level === 1) {
      // Skipped setup step -> reset to L0!
      resetDraft("skipped-setup");
      pushLiveView();
    } else if (draft.level === 2) {
      draft = {
        level: 3,
        directionId: draft.directionId,
        setupIds: [...draft.setupIds],
        outcomeId
      };
      renderRail();
      pushLiveView();
    } else if (draft.level === 3) {
      if (draft.outcomeId === outcomeId) {
        draft = { level: 2, directionId: draft.directionId, setupIds: [...draft.setupIds], outcomeId: null };
      } else {
        draft.outcomeId = outcomeId; // in-level edit allowed!
      }
      renderRail();
      pushLiveView();
    }
  };

  const handleEnterCommit = () => {
    if (draft.level !== 3) {
      // Incomplete draft on Enter -> reset cleanly to L0!
      if (draft.level > 0) {
        resetDraft("incomplete-enter");
        pushLiveView();
      }
      return;
    }
    const dirObj = schema.directions.find((d) => d.id === draft.directionId);
    const setupObjs = draft.setupIds
      .map((id) => schema.setups.find((s) => s.id === id))
      .filter(Boolean);
    const outObj = schema.outcomes.find((o) => o.id === draft.outcomeId);
    if (!dirObj || setupObjs.length === 0 || !outObj) {
      resetDraft("invalid-draft");
      pushLiveView();
      return;
    }
    const added = addTrade({
      direction: dirObj.label,
      setups: setupObjs.map((s) => s.label),
      result: outObj.label
    });
    if (added) {
      resetDraft("committed");
    }
    pushLiveView();
  };

  const editTrade = (payload) => {
    const idx = trades.findIndex((t) => t.id === payload.id);
    if (idx < 0) return false;
    const prevTrades = trades.map((t) => ({ ...t, setups: [...t.setups], extra: { ...t.extra } }));
    const prevSeq = nextSeq;
    const cur = trades[idx];
    trades[idx] = {
      ...cur,
      seq: cur.seq,
      replay_date: cur.replay_date,
      direction: String(payload.direction || cur.direction),
      setups: Array.isArray(payload.setups) ? payload.setups.map(String) : cur.setups,
      result: String(payload.result || cur.result),
      extra: payload.extra && typeof payload.extra === "object" ? { ...payload.extra } : cur.extra,
      edited_at_utc: Math.floor(Date.now() / 1000)
    };
    armUndo(prevTrades, prevSeq, `edit #${cur.seq}`);
    persist();
    pushLiveView();
    ctx.emit("journal.changed", { action: "edit", tradeId: cur.id });
    ctx.emit("session.dirty", { source: ctx.pluginId });
    return true;
  };

  const deleteTrade = (id) => {
    const idx = trades.findIndex((t) => t.id === id);
    if (idx < 0) return false;
    const prevTrades = trades.map((t) => ({ ...t, setups: [...t.setups], extra: { ...t.extra } }));
    const prevSeq = nextSeq;
    const removed = trades[idx];
    trades.splice(idx, 1);
    armUndo(prevTrades, prevSeq, `delete #${removed.seq}`);
    persist();
    pushLiveView();
    ctx.emit("journal.changed", { action: "delete", tradeId: id });
    ctx.emit("session.dirty", { source: ctx.pluginId });
    return true;
  };

  ctx.provide("journal@1", {
    getLiveView: buildLiveView,
    getSchema: () => schema,
    getAllTrades: () => trades,
    getDraft: buildRailPayload,
    addTrade,
    pressKey: (key) => {
      const k = normKey(key);
      if (k === "ESCAPE" || k === "ESC") { resetDraft("escape"); return buildRailPayload(); }
      if (k === "ENTER" || k === "RETURN") { handleEnterCommit(); return buildRailPayload(); }
      const d = schema.directions.find((x) => x.key === k);
      if (d) { handleDirectionKey(d.id); return buildRailPayload(); }
      const st = schema.setups.find((x) => x.key === k);
      if (st) { handleSetupKey(st); return buildRailPayload(); }
      const o = schema.outcomes.find((x) => x.key === k);
      if (o) { handleOutcomeKey(o.id); return buildRailPayload(); }
      return buildRailPayload();
    }
  });

  const handleKeyEvent = (evt) => {
    if (!evt) return false;
    const k = normKey(evt.key);
    if (evt.ctrl && k === "Z") { undoLast(); return true; }
    if (k === "ESCAPE" || k === "ESC") { resetDraft("hotkey-esc"); pushLiveView(); return true; }
    if (k === "ENTER" || k === "RETURN") { handleEnterCommit(); return true; }
    const d = schema.directions.find((x) => x.key === k);
    if (d) { handleDirectionKey(d.id); return true; }
    const st = schema.setups.find((x) => x.key === k);
    if (st) { handleSetupKey(st); return true; }
    const o = schema.outcomes.find((x) => x.key === k);
    if (o) { handleOutcomeKey(o.id); return true; }
    return false;
  };

  ctx.command("journal.cancel", () => { resetDraft("command-cancel"); pushLiveView(); });
  ctx.command("journal.save", (args) => {
    if (args && typeof args === "object" && args.direction) {
      addTrade(args);
    } else if (draft.level > 0) {
      handleEnterCommit();
    } else {
      ctx.ui.post("journal-drawer", { type: "requestSave" });
    }
  });
  ctx.command("journal.undo", undoLast);

  ctx.on("hotkey.pressed", (evt) => {
    handleKeyEvent(evt);
  });

  ctx.ui.onMessage("journal-drawer", (msg) => {
    if (!msg || typeof msg !== "object") return;
    if (msg.type === "ready" || msg.type === "refresh") pushLiveView();
    else if (msg.type === "hotkey") handleKeyEvent(msg);
    else if (msg.type === "addTrade") addTrade(msg.payload || {});
    else if (msg.type === "editTrade") editTrade(msg.payload || {});
    else if (msg.type === "deleteTrade") deleteTrade(msg.id);
    else if (msg.type === "undo") undoLast();
  });

  ctx.ui.onMessage("journal-schema", (msg) => {
    if (!msg || typeof msg !== "object") return;
    if (msg.action === "toggle-blind") schema.blindMode = Boolean(msg.checked);
    else if (msg.action === "set-recent") {
      schema.recentCount = Math.max(1, Math.min(25, Math.trunc(Number(msg.value) || 5)));
    } else if (msg.action === "edit-setup-label") newSetupLabel = String(msg.value || "");
    else if (msg.action === "edit-setup-key") newSetupKey = normKey(msg.value || "").slice(0, 8);
    else if (msg.action === "edit-setup-color") newSetupColor = String(msg.value || "#2563EB");
    else if (msg.action === "edit-setup-mode") newSetupMode = msg.value === "exclusive" ? "exclusive" : "multi";
    else if (msg.action === "add-setup") {
      if (!newSetupLabel.trim()) return;
      schema.setups.push({
        id: `setup-${Date.now()}`,
        label: newSetupLabel.trim(),
        key: normKey(newSetupKey),
        color: newSetupColor || "#2563EB",
        mode: newSetupMode
      });
      schema = sanitizeSchema(schema);
      newSetupLabel = "";
      newSetupKey = "";
      registerDynamicHotkeys();
    } else if (msg.action === "remove-setup" && msg.rowId) {
      if (schema.setups.length <= 1) {
        ctx.notice("Keep at least one setup item");
        return;
      }
      schema.setups = schema.setups.filter((s) => s.id !== msg.rowId);
      schema = sanitizeSchema(schema);
      registerDynamicHotkeys();
    }
    persist();
    renderSettings();
    pushLiveView();
  });

  // Only push iframe updates when replay date actually changes — prevents 15Hz DOM wipes while user types notes!
  ctx.on("tick.batch", () => {
    const curDate = getReplayDate();
    if (curDate !== lastReplayDate) {
      lastReplayDate = curDate;
      renderToggle();
      pushLiveView();
    }
  });
  ctx.on("replay.state", () => {
    lastReplayDate = getReplayDate();
    renderToggle();
    pushLiveView();
  });
  ctx.on("timezone.changed", () => {
    lastReplayDate = getReplayDate();
    renderToggle();
    pushLiveView();
  });

  ctx.filter("session.collect", (snap) => {
    snap.plugins[ctx.pluginId] = { schema, trades, nextSeq };
    return snap;
  });

  ctx.on("session.restore", (plugins) => {
    const saved = plugins && plugins[ctx.pluginId];
    if (saved) {
      if (undoTimer !== null) {
        ctx.clearTimeout(undoTimer);
        undoTimer = null;
      }
      undoSnapshot = null;
      if (saved.schema) schema = sanitizeSchema(saved.schema);
      if (Array.isArray(saved.trades)) trades = saved.trades;
      if (typeof saved.nextSeq === "number") nextSeq = saved.nextSeq;
      persist();
      registerDynamicHotkeys();
      renderToggle();
      renderRail();
      renderSettings();
      pushLiveView();
    }
  });

  ctx.filter(
    "export.collect",
    (payload) => {
      payload.trades = trades;
      payload.sections.push({
        pluginId: ctx.pluginId,
        title: "Journal Trades",
        kind: "table",
        data: trades.map((t) => ({
          seq: t.seq,
          replay_date: t.replay_date,
          symbol: t.symbol,
          direction: t.direction,
          setups: (t.setups || []).join(", "),
          result: t.result,
          origin: t.origin || "manual"
        }))
      });
      return payload;
    },
    { priority: 10 }
  );

  ctx.effect(() => {
    registerDynamicHotkeys();
    renderToggle();
    renderRail();
    renderSettings();
    return () => {
      for (const d of dynamicCmdDisposers) {
        try { d(); } catch (_e) { /* ignore */ }
      }
      dynamicCmdDisposers = [];
      if (undoTimer !== null) {
        ctx.clearTimeout(undoTimer);
        undoTimer = null;
      }
    };
  });
}
