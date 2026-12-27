const DEFAULT_PROFILES = {
  standard: {
    label: "Standard (1=Sell, 2=Buy)",
    bindings: {
      playPause: "Space",
      stepTick: ".",
      stepBar: "Shift+.",
      speedUp: "]",
      speedDown: "[",
      sell: "1",
      buy: "2",
      setupA: "Q",
      setupB: "W",
      setupC: "E",
      setupD: "R",
      tp: "A",
      sl: "S",
      be: "D",
      saveTrade: "Enter",
      undoTrade: "Ctrl+Z"
    }
  },
  leftHand: {
    label: "One-Handed Left",
    bindings: {
      playPause: "Space",
      stepTick: "F",
      stepBar: "Shift+F",
      speedUp: "Z",
      speedDown: "X",
      sell: "1",
      buy: "2",
      setupA: "Q",
      setupB: "W",
      setupC: "E",
      setupD: "R",
      tp: "A",
      sl: "S",
      be: "D",
      saveTrade: "Enter",
      undoTrade: "Ctrl+Z"
    }
  }
};

const SCHEMA_VERSION = 2;

const COMMAND_IDS = {
  playPause: "hotkeys.play-pause",
  stepTick: "hotkeys.step-tick",
  stepBar: "hotkeys.step-bar",
  speedUp: "hotkeys.speed-up",
  speedDown: "hotkeys.speed-down",
  sell: "journal.dir.sell",
  buy: "journal.dir.buy",
  setupA: "journal.setup.setup-a",
  setupB: "journal.setup.setup-b",
  setupC: "journal.setup.setup-c",
  setupD: "journal.setup.setup-d",
  tp: "journal.res.tp",
  sl: "journal.res.sl",
  be: "journal.res.be",
  saveTrade: "journal.save",
  undoTrade: "journal.undo"
};

function formatCombo(evt) {
  const parts = [];
  if (evt.ctrl) parts.push("Ctrl");
  if (evt.shift) parts.push("Shift");
  if (evt.alt) parts.push("Alt");
  parts.push(String(evt.key || ""));
  return parts.join("+");
}

function parseCombo(comboStr, commandId) {
  const raw = String(comboStr || "").trim();
  if (!raw) return null;
  let ctrl = false;
  let shift = false;
  let alt = false;
  let key = "";

  if (raw === "+") {
    key = "+";
  } else {
    const tokens = raw.split("+");
    for (let i = 0; i < tokens.length; i++) {
      const tok = tokens[i].trim();
      if (!tok && i === tokens.length - 1 && tokens.length >= 2) {
        key = "+";
        break;
      }
      const low = tok.toLowerCase();
      if (low === "ctrl" || low === "control") ctrl = true;
      else if (low === "shift") shift = true;
      else if (low === "alt") alt = true;
      else if (low === "space" || low === " ") key = "Space";
      else if (low === "enter" || low === "return") key = "Enter";
      else if (low === "esc" || low === "escape") key = "Escape";
      else if (tok.length === 1) key = tok.toUpperCase();
      else key = tok;
    }
  }
  if (!key) return null;
  return { key, ctrl, shift, alt, commandId };
}

function normalizeCombo(comboStr) {
  const parsed = parseCombo(comboStr, "");
  if (!parsed) return "";
  return formatCombo(parsed);
}

export default function apply(ctx) {
  let customProfiles =
    ctx.storage.get("customProfiles") && typeof ctx.storage.get("customProfiles") === "object"
      ? { ...ctx.storage.get("customProfiles") }
      : {};
  let activeProfile = ctx.storage.get("activeProfile") || "standard";
  const getProfileMap = () => ({ ...DEFAULT_PROFILES, ...customProfiles });
  const storedVersion = Number(ctx.storage.get("schemaVersion") || 0);
  const savedBindings = ctx.storage.get("bindings");
  let pluginOverrides =
    ctx.storage.get("pluginOverrides") && typeof ctx.storage.get("pluginOverrides") === "object"
      ? { ...ctx.storage.get("pluginOverrides") }
      : {};
  const isLegacyV20 =
    storedVersion < SCHEMA_VERSION &&
    savedBindings &&
    savedBindings.buy === "1" &&
    savedBindings.sell === "2" &&
    (savedBindings.tp === "T" || savedBindings.be === "B");
  let bindings =
    savedBindings && typeof savedBindings === "object" && !isLegacyV20
      ? { ...DEFAULT_PROFILES.standard.bindings, ...savedBindings }
      : { ...(getProfileMap()[activeProfile]?.bindings || DEFAULT_PROFILES.standard.bindings) };
  let selectedAction = null;
  let pendingCombo = "";
  let newProfileName = "";
  let commandDisposers = [];

  const togglePlayPause = () => {
    const snap = ctx.replay.state();
    if (snap.state === "Playing") {
      ctx.replay.pause();
    } else if (snap.state === "Paused" || snap.state === "WarmingUp") {
      ctx.replay.play();
    }
  };

  const stepSpeed = (factor) => {
    const s = ctx.replay.state().speed || 1;
    const next = factor > 1
      ? Math.min(500, Math.round(s * factor * 100) / 100)
      : Math.max(0.25, Math.round(s * factor * 100) / 100);
    ctx.replay.setSpeed(next);
  };

  const buildBridgeBindings = () => {
    const out = [];
    for (const [actionName, combo] of Object.entries(bindings)) {
      const cmdId = COMMAND_IDS[actionName] || `hotkeys.${actionName}`;
      const parsed = parseCombo(combo, cmdId);
      if (parsed) out.push(parsed);
    }
    for (const [actionId, combo] of Object.entries(pluginOverrides)) {
      const parsed = parseCombo(combo, actionId);
      if (parsed) out.push(parsed);
    }
    return out;
  };

  const registerCommands = () => {
    for (const dispose of commandDisposers) {
      try {
        dispose();
      } catch (_e) {
        // ignore
      }
    }
    const resolveBarSec = () => {
      try {
        const vp = ctx.chart && typeof ctx.chart.viewport === "function" ? ctx.chart.viewport() : null;
        const tf = String((vp && (vp.timeframe || vp.tf)) || "").toUpperCase();
        const tfMap = { M1: 60, M2: 120, M3: 180, M5: 300, M10: 600, M15: 900, M30: 1800, H1: 3600, H2: 7200, H4: 14400, D1: 86400 };
        if (tfMap[tf]) return tfMap[tf];
      } catch (_) {}
      return 300;
    };
    commandDisposers = [
      ctx.command("hotkeys.play-pause", togglePlayPause),
      ctx.command("hotkeys.step-tick", () => ctx.replay.step(1)),
      ctx.command("hotkeys.step-bar", () => ctx.replay.stepBars(1, resolveBarSec())),
      ctx.command("hotkeys.speed-up", () => stepSpeed(2)),
      ctx.command("hotkeys.speed-down", () => stepSpeed(0.5))
    ];
  };

  const syncHotkeys = () => {
    const bridgeBindings = buildBridgeBindings();
    ctx.storage.set("schemaVersion", SCHEMA_VERSION);
    ctx.storage.set("activeProfile", activeProfile);
    ctx.storage.set("bindings", bindings);
    ctx.storage.set("pluginOverrides", pluginOverrides);
    ctx.storage.set("customProfiles", customProfiles);
    ctx.storage.set("bridgeBindings", bridgeBindings);
    registerCommands();
    ctx.emit("hotkeys.changed", { activeProfile, bindings, pluginOverrides, bridgeBindings });
  };

  const getPluginActions = () => {
    const builtinIds = new Set(Object.values(COMMAND_IDS));
    return ctx.hotkeys && typeof ctx.hotkeys.list === "function"
      ? ctx.hotkeys.list().filter((a) => {
          const aid = a.actionId || a.id || "";
          return Boolean(aid) && !builtinIds.has(aid);
        })
      : [];
  };

  const render = () => {
    const comboOwners = new Map();
    for (const [k, v] of Object.entries(bindings)) {
      const norm = normalizeCombo(v);
      if (!norm) continue;
      if (!comboOwners.has(norm)) comboOwners.set(norm, []);
      comboOwners.get(norm).push(k);
    }

    const pluginActions = getPluginActions();
    for (const a of pluginActions) {
      const aid = a.actionId || a.id;
      const effectiveKey = pluginOverrides[aid] ?? a.key ?? a.defaultKey ?? "";
      const norm = normalizeCombo(effectiveKey);
      if (!norm) continue;
      if (!comboOwners.has(norm)) comboOwners.set(norm, []);
      comboOwners.get(norm).push(a.label || aid);
    }

    const conflicts = [];
    for (const [combo, owners] of comboOwners.entries()) {
      if (owners.length > 1) conflicts.push(`${combo}: ${owners.join(", ")}`);
    }

    const profiles = getProfileMap();
    const isCustomActive = Object.prototype.hasOwnProperty.call(customProfiles, activeProfile);

    const rows = Object.entries(bindings).map(([k, v]) => {
      const norm = normalizeCombo(v);
      const dup = norm && (comboOwners.get(norm) || []).length > 1 ? " [CONFLICT]" : "";
      return {
        id: k,
        cells: [k, `${selectedAction === k ? `${v} (editing)` : String(v)}${dup}`],
        action: "select-binding"
      };
    });
    const children = [
      {
        kind: "segmented",
        id: "hotkey-profile-seg",
        value: activeProfile,
        options: Object.entries(profiles).map(([id, p]) => ({
          value: id,
          label: id === "standard" ? "Standard" : p.label || id
        })),
        action: "switch-profile"
      },
      {
        kind: "stack",
        id: "hotkey-profile-manage",
        direction: "row",
        gap: 8,
        children: [
          {
            kind: "input",
            id: "hotkey-new-profile-name",
            label: "New Profile Name",
            value: newProfileName,
            placeholder: "e.g. Scalping",
            action: "edit-profile-name"
          },
          {
            kind: "button",
            id: "hotkey-create-profile",
            label: "Save Profile",
            variant: "secondary",
            action: "create-profile"
          },
          ...(isCustomActive
            ? [
                {
                  kind: "button",
                  id: "hotkey-delete-profile",
                  label: "Delete Profile",
                  variant: "ghost",
                  action: "delete-profile"
                }
              ]
            : [])
        ]
      }
    ];
    if (conflicts.length > 0) {
      children.push({
        kind: "badge",
        id: "hotkey-conflicts",
        text: `Conflicts: ${conflicts.slice(0, 3).join(" | ")}`,
        tone: "warning"
      });
    }
    children.push({ kind: "row-list", id: "hotkey-list", rows });
    if (pluginActions.length > 0) {
      children.push({
        kind: "text",
        text: "Plugin-registered actions (click to rebind)",
        muted: true
      });
      children.push({
        kind: "row-list",
        id: "hotkey-plugin-list",
        rows: pluginActions.map((a) => {
          const aid = a.actionId || a.id;
          const rowId = `plg:${aid}`;
          const eff = pluginOverrides[aid] ?? a.key ?? a.defaultKey ?? "-";
          const norm = normalizeCombo(eff);
          const dup = norm && (comboOwners.get(norm) || []).length > 1 ? " [CONFLICT]" : "";
          return {
            id: rowId,
            cells: [
              `${a.group || a.pluginId || "Plugin"} · ${a.label || aid}`,
              `${selectedAction === rowId ? `${eff} (editing)` : String(eff || "-")}${dup}`
            ],
            action: "select-binding"
          };
        })
      });
    }

    const canEditSelected =
      selectedAction &&
      (Object.prototype.hasOwnProperty.call(bindings, selectedAction) ||
        selectedAction.startsWith("plg:"));
    if (canEditSelected) {
      const displayTarget = selectedAction.startsWith("plg:")
        ? selectedAction.slice(4)
        : selectedAction;
      children.push({
        kind: "stack",
        id: "hotkey-editor",
        direction: "row",
        gap: 8,
        children: [
          {
            kind: "input",
            id: "hotkey-edit-input",
            label: `Rebind ${displayTarget}`,
            value: pendingCombo,
            placeholder: "e.g. Space, Shift+., Ctrl+Z",
            action: "edit-combo"
          },
          {
            kind: "button",
            id: "hotkey-save-binding",
            label: "Save",
            variant: "primary",
            action: "save-binding"
          },
          {
            kind: "button",
            id: "hotkey-cancel-binding",
            label: "Cancel",
            variant: "ghost",
            action: "cancel-binding"
          }
        ]
      });
    }

    children.push({
      kind: "button",
      id: "hotkey-reset",
      label: "Reset Defaults",
      variant: "secondary",
      action: "reset"
    });

    ctx.ui.render("hotkey-settings", {
      kind: "stack",
      direction: "column",
      gap: 10,
      children
    });
  };

  const applyRebind = (targetKey, rawCombo) => {
    if (!targetKey) return false;
    const isPlugin = targetKey.startsWith("plg:");
    const isBuiltin = Object.prototype.hasOwnProperty.call(bindings, targetKey);
    if (!isPlugin && !isBuiltin) return false;
    const normalized = normalizeCombo(rawCombo);
    if (!normalized) {
      ctx.notice("Enter a valid key combo (e.g. Space, F1, Shift+., Ctrl+Z)");
      return false;
    }
    const existingOwner = Object.entries(bindings).find(
      ([k, v]) => k !== targetKey && normalizeCombo(v) === normalized
    );
    if (isPlugin) {
      const aid = targetKey.slice(4);
      pluginOverrides = { ...pluginOverrides, [aid]: normalized };
    } else {
      bindings = { ...bindings, [targetKey]: normalized };
    }
    selectedAction = null;
    pendingCombo = "";
    syncHotkeys();
    render();
    const label = isPlugin ? targetKey.slice(4) : targetKey;
    if (existingOwner) {
      ctx.notice(`Warning: ${normalized} is also bound to ${existingOwner[0]}`);
    } else {
      ctx.notice(`Bound ${label} -> ${normalized}`);
    }
    return true;
  };

  ctx.ui.onMessage("hotkey-settings", (msg) => {
    if (!msg || typeof msg !== "object") return;
    const profiles = getProfileMap();
    if (msg.action === "switch-profile" && profiles[msg.value]) {
      activeProfile = msg.value;
      bindings = { ...DEFAULT_PROFILES.standard.bindings, ...(profiles[activeProfile].bindings || {}) };
      pluginOverrides = { ...(profiles[activeProfile].pluginOverrides || {}) };
      selectedAction = null;
      pendingCombo = "";
      syncHotkeys();
      render();
      ctx.notice(`Hotkey profile: ${profiles[activeProfile].label || activeProfile}`);
    } else if (msg.action === "edit-profile-name") {
      newProfileName = String(msg.value || "");
      render();
    } else if (msg.action === "create-profile") {
      const rawName = String(msg.value || newProfileName || "").trim();
      if (!rawName) {
        ctx.notice("Enter a profile name first");
        return;
      }
      const slug = rawName
        .toLowerCase()
        .replace(/[^a-z0-9_-]+/g, "-")
        .replace(/^-+|-+$/g, "")
        .slice(0, 32);
      if (!slug || Object.prototype.hasOwnProperty.call(DEFAULT_PROFILES, slug)) {
        ctx.notice("Choose a unique custom profile name");
        return;
      }
      customProfiles = {
        ...customProfiles,
        [slug]: {
          label: rawName,
          bindings: { ...bindings },
          pluginOverrides: { ...pluginOverrides }
        }
      };
      activeProfile = slug;
      newProfileName = "";
      syncHotkeys();
      render();
      ctx.notice(`Saved custom profile: ${rawName}`);
    } else if (msg.action === "delete-profile") {
      const target = String(msg.value || activeProfile);
      if (!Object.prototype.hasOwnProperty.call(customProfiles, target)) return;
      const nextCustom = { ...customProfiles };
      delete nextCustom[target];
      customProfiles = nextCustom;
      if (activeProfile === target) {
        activeProfile = "standard";
        bindings = { ...DEFAULT_PROFILES.standard.bindings };
        pluginOverrides = {};
      }
      syncHotkeys();
      render();
      ctx.notice(`Deleted profile: ${target}`);
    } else if (msg.action === "select-binding" && msg.rowId) {
      const targetKey = String(msg.rowId);
      const isPlugin = targetKey.startsWith("plg:");
      const isBuiltin = Object.prototype.hasOwnProperty.call(bindings, targetKey);
      if (!isPlugin && !isBuiltin) return;
      const directCombo = msg.value ?? msg.combo;
      if (typeof directCombo === "string" && directCombo.trim()) {
        applyRebind(targetKey, directCombo);
      } else {
        selectedAction = targetKey;
        if (isPlugin) {
          const aid = targetKey.slice(4);
          const act = getPluginActions().find((a) => (a.actionId || a.id) === aid);
          pendingCombo = String(pluginOverrides[aid] ?? (act && (act.key || act.defaultKey)) ?? "");
        } else {
          pendingCombo = String(bindings[targetKey] || "");
        }
        render();
      }
    } else if (msg.action === "edit-combo") {
      pendingCombo = String(msg.value ?? "");
      render();
    } else if (msg.action === "save-binding") {
      const targetKey = String(msg.rowId || selectedAction || "");
      applyRebind(targetKey, msg.value ?? msg.combo ?? pendingCombo);
    } else if (msg.action === "rebind") {
      const targetKey = String(msg.rowId || msg.id || selectedAction || "");
      applyRebind(targetKey, msg.value ?? msg.combo ?? pendingCombo);
    } else if (msg.action === "cancel-binding") {
      selectedAction = null;
      pendingCombo = "";
      render();
    } else if (msg.action === "reset") {
      activeProfile = "standard";
      bindings = { ...DEFAULT_PROFILES.standard.bindings };
      pluginOverrides = {};
      selectedAction = null;
      pendingCombo = "";
      syncHotkeys();
      render();
      ctx.notice("Hotkeys reset to defaults");
    }
  });

  ctx.filter("session.collect", (snap) => {
    if (!snap || typeof snap !== "object") return snap;
    snap.plugins = snap.plugins || {};
    snap.plugins[ctx.pluginId] = {
      schemaVersion: SCHEMA_VERSION,
      activeProfile,
      bindings,
      pluginOverrides,
      customProfiles
    };
    return snap;
  });

  ctx.on("session.restore", (plugins) => {
    const saved = plugins && plugins[ctx.pluginId];
    if (saved && saved.bindings) {
      if (saved.customProfiles && typeof saved.customProfiles === "object") {
        customProfiles = { ...saved.customProfiles };
      }
      if (saved.pluginOverrides && typeof saved.pluginOverrides === "object") {
        pluginOverrides = { ...saved.pluginOverrides };
      }
      activeProfile = saved.activeProfile || "standard";
      bindings = { ...DEFAULT_PROFILES.standard.bindings, ...saved.bindings };
      selectedAction = null;
      pendingCombo = "";
      syncHotkeys();
      render();
    }
  });

  ctx.effect(() => {
    syncHotkeys();
    render();
    return () => {
      for (const dispose of commandDisposers) {
        try {
          dispose();
        } catch (_e) {
          // ignore
        }
      }
      commandDisposers = [];
    };
  });
}
