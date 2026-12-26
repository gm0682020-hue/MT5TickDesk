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
  let activeProfile = ctx.storage.get("activeProfile") || "standard";
  const savedBindings = ctx.storage.get("bindings");
  let bindings =
    savedBindings && typeof savedBindings === "object"
      ? { ...DEFAULT_PROFILES.standard.bindings, ...savedBindings }
      : { ...DEFAULT_PROFILES.standard.bindings };
  let selectedAction = null;
  let pendingCombo = "";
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
    commandDisposers = [
      ctx.command("hotkeys.play-pause", togglePlayPause),
      ctx.command("hotkeys.step-tick", () => ctx.replay.step(1)),
      ctx.command("hotkeys.step-bar", () => ctx.replay.stepBars(1, 300)),
      ctx.command("hotkeys.speed-up", () => stepSpeed(2)),
      ctx.command("hotkeys.speed-down", () => stepSpeed(0.5))
    ];
  };

  const syncHotkeys = () => {
    const bridgeBindings = buildBridgeBindings();
    ctx.storage.set("activeProfile", activeProfile);
    ctx.storage.set("bindings", bindings);
    ctx.storage.set("bridgeBindings", bridgeBindings);
    registerCommands();
    ctx.emit("hotkeys.changed", { activeProfile, bindings, bridgeBindings });
  };

  const render = () => {
    const rows = Object.entries(bindings).map(([k, v]) => ({
      id: k,
      cells: [k, selectedAction === k ? `${v} (editing)` : String(v)],
      action: "select-binding"
    }));
    const children = [
      {
        kind: "segmented",
        id: "hotkey-profile-seg",
        value: activeProfile,
        options: [
          { value: "standard", label: "Standard" },
          { value: "leftHand", label: "One-Handed Left" }
        ],
        action: "switch-profile"
      },
      { kind: "row-list", id: "hotkey-list", rows }
    ];

    if (selectedAction && Object.prototype.hasOwnProperty.call(bindings, selectedAction)) {
      children.push({
        kind: "stack",
        id: "hotkey-editor",
        direction: "row",
        gap: 8,
        children: [
          {
            kind: "input",
            id: "hotkey-edit-input",
            label: `Rebind ${selectedAction}`,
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

  ctx.on("hotkey.pressed", (evt) => {
    if (!evt) return;
    const combo = formatCombo(evt).toLowerCase();
    const cmdId = String(evt.commandId || "");
    if (cmdId === "hotkeys.play-pause" || combo === String(bindings.playPause).toLowerCase()) {
      togglePlayPause();
    } else if (cmdId === "hotkeys.step-tick" || combo === String(bindings.stepTick).toLowerCase()) {
      ctx.replay.step(1);
    } else if (cmdId === "hotkeys.step-bar" || combo === String(bindings.stepBar).toLowerCase()) {
      ctx.replay.stepBars(1, 300);
    } else if (cmdId === "hotkeys.speed-up" || combo === String(bindings.speedUp).toLowerCase()) {
      stepSpeed(2);
    } else if (cmdId === "hotkeys.speed-down" || combo === String(bindings.speedDown).toLowerCase()) {
      stepSpeed(0.5);
    }
  });

  const applyRebind = (targetKey, rawCombo) => {
    if (!targetKey || !Object.prototype.hasOwnProperty.call(bindings, targetKey)) return false;
    const normalized = normalizeCombo(rawCombo);
    if (!normalized) {
      ctx.notice("Enter a valid key combo (e.g. Space, F1, Shift+., Ctrl+Z)");
      return false;
    }
    bindings = { ...bindings, [targetKey]: normalized };
    selectedAction = null;
    pendingCombo = "";
    syncHotkeys();
    render();
    ctx.notice(`Bound ${targetKey} -> ${normalized}`);
    return true;
  };

  ctx.ui.onMessage("hotkey-settings", (msg) => {
    if (!msg || typeof msg !== "object") return;
    if (msg.action === "switch-profile" && DEFAULT_PROFILES[msg.value]) {
      activeProfile = msg.value;
      bindings = { ...DEFAULT_PROFILES[activeProfile].bindings };
      selectedAction = null;
      pendingCombo = "";
      syncHotkeys();
      render();
      ctx.notice(`Hotkey profile: ${DEFAULT_PROFILES[activeProfile].label}`);
    } else if (msg.action === "select-binding" && msg.rowId) {
      const targetKey = String(msg.rowId);
      if (!Object.prototype.hasOwnProperty.call(bindings, targetKey)) return;
      const directCombo = msg.value ?? msg.combo;
      if (typeof directCombo === "string" && directCombo.trim()) {
        applyRebind(targetKey, directCombo);
      } else {
        selectedAction = targetKey;
        pendingCombo = String(bindings[targetKey] || "");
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
      selectedAction = null;
      pendingCombo = "";
      syncHotkeys();
      render();
      ctx.notice("Hotkeys reset to defaults");
    }
  });

  ctx.filter("session.collect", (snap) => {
    snap.plugins[ctx.pluginId] = { activeProfile, bindings };
    return snap;
  });

  ctx.on("session.restore", (plugins) => {
    const saved = plugins && plugins[ctx.pluginId];
    if (saved && saved.bindings) {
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
