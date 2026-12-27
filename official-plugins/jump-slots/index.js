const DEFAULT_SLOTS = [
  { id: "slot-1", label: "12:00", time: "12:00", rule: "same_day_if_later_else_next" },
  { id: "slot-2", label: "13:00", time: "13:00", rule: "same_day_if_later_else_next" },
  { id: "slot-3", label: "14:00", time: "14:00", rule: "same_day_if_later_else_next" }
];

function parseTimeToSec(hhmm) {
  const m = /^([01]\d|2[0-3]):([0-5]\d)(?::([0-5]\d))?$/.exec(String(hhmm || "").trim());
  if (!m) return null;
  return Number(m[1]) * 3600 + Number(m[2]) * 60 + Number(m[3] || 0);
}

function addDaysIso(dateIso, days) {
  const parts = String(dateIso).split("-").map(Number);
  const dt = new Date(Date.UTC(parts[0], parts[1] - 1, parts[2] + days));
  return dt.toISOString().slice(0, 10);
}

function hmsToSec(hms) {
  const p = String(hms || "00:00:00").split(":").map(Number);
  return (p[0] || 0) * 3600 + (p[1] || 0) * 60 + (p[2] || 0);
}

function chartDateTimeToUtc(ctx, tzSvc, dateIso, timeStr) {
  const secOfDay = parseTimeToSec(timeStr);
  if (secOfDay === null) return null;
  const hh = String(Math.floor(secOfDay / 3600)).padStart(2, "0");
  const mm = String(Math.floor((secOfDay % 3600) / 60)).padStart(2, "0");
  const ss = String(secOfDay % 60).padStart(2, "0");
  const hms = `${hh}:${mm}:${ss}`;

  if (tzSvc && typeof tzSvc.chartTodToUtcRange === "function") {
    const r = tzSvc.chartTodToUtcRange(dateIso, hms);
    if (r && typeof r.earliest_utc === "number") return r.earliest_utc;
  }

  const p = dateIso.split("-").map(Number);
  const chartEpoch = Math.floor(Date.UTC(p[0], p[1] - 1, p[2], Number(hh), Number(mm), Number(ss)) / 1000);
  const conv1 = ctx.tz.convert(chartEpoch, "NY_CLOSE_EET");
  let utc = chartEpoch - conv1.offset_minutes * 60;
  const conv2 = ctx.tz.convert(utc, "NY_CLOSE_EET");
  if (conv2.chart_sec !== chartEpoch) {
    utc = chartEpoch - conv2.offset_minutes * 60;
  }
  return utc;
}

export default function apply(ctx) {
  const storedSlots = ctx.storage.get("slots");
  // Allow 0..N slots explicitly (distinguish null/undefined = defaults vs [] = intentionally 0 slots!)
  let slots = Array.isArray(storedSlots) ? storedSlots : DEFAULT_SLOTS.map((s) => ({ ...s }));
  let autoPauseOnJump =
    ctx.storage.get("autoPauseOnJump") === null
      ? true
      : Boolean(ctx.storage.get("autoPauseOnJump"));
  let nextDayFallbackWhenEmpty = Boolean(ctx.storage.get("nextDayFallbackWhenEmpty"));
  let newSlotInput = "15:00";
  let newSlotRule = "same_day_if_later_else_next";
  let slotSeq = 0;
  let cmdDisposers = [];

  const getTz = () => ctx.inject("time.projector?");

  const convertNow = (utcSec) => {
    const tz = getTz();
    if (tz && typeof tz.convertUtc === "function") return tz.convertUtc(utcSec);
    return ctx.tz.convert(utcSec, "NY_CLOSE_EET");
  };

  const getCurrentBaseUtc = (snap) => {
    if (snap && snap.utc_sec > 0) return snap.utc_sec;
    if (snap && snap.chart_ms > 0) return Math.floor(snap.chart_ms / 1000);
    if (snap && snap.start_day > 0) return Math.floor(snap.start_day * 86400);
    return 0;
  };

  const persist = () => {
    ctx.storage.set("slots", slots);
    ctx.storage.set("autoPauseOnJump", autoPauseOnJump);
    ctx.storage.set("nextDayFallbackWhenEmpty", nextDayFallbackWhenEmpty);
  };

  let registeredHotkeyIds = [];

  const registerSlotHotkeys = () => {
    for (const d of cmdDisposers) {
      try { d(); } catch (_e) { /* ignore */ }
    }
    cmdDisposers = [];
    if (ctx.hotkeys && typeof ctx.hotkeys.unregister === "function") {
      for (const oldId of registeredHotkeyIds) {
        try { ctx.hotkeys.unregister(oldId); } catch (_e) { /* ignore */ }
      }
    }
    registeredHotkeyIds = [];
    slots.forEach((s, idx) => {
      const cmdId = `jump.slot-${idx + 1}`;
      cmdDisposers.push(ctx.command(cmdId, () => jumpToSlot(slots[idx])));
      if (ctx.hotkeys && typeof ctx.hotkeys.register === "function") {
        ctx.hotkeys.register({
          id: cmdId,
          label: `Jump to ${s.label || s.time}`,
          group: "Jump Slots",
          defaultKey: idx < 9 ? `F${idx + 1}` : "",
          allowInCollapsed: true
        });
        registeredHotkeyIds.push(cmdId);
      }
    });
    if (ctx.hotkeys && typeof ctx.hotkeys.register === "function") {
      ctx.hotkeys.register({
        id: "jump.next",
        label: "Jump to Next Slot",
        group: "Jump Slots",
        defaultKey: "N",
        allowInCollapsed: true
      });
      registeredHotkeyIds.push("jump.next");
    }
  };

  const jumpToTargetUtc = (targetUtc, targetDateIso, label) => {
    ctx.emit("before.jump", { targetUtc, targetDateIso, label });
    try {
      ctx.replay.seekUtc(targetUtc, { pauseAfter: autoPauseOnJump, bulk: true });
    } catch (err) {
      ctx.notice(`Jump blocked: ${err && err.message ? err.message : err}`);
      return;
    }
    const after = ctx.replay.state();
    ctx.emit("after.jump", { targetUtc, landedUtc: after ? after.utc_sec : 0, label });

    if (after.state === "EndOfData") {
      ctx.notice("Reached end of replay data");
      return;
    }
    if (after.utc_sec > 0) {
      const landed = convertNow(after.utc_sec);
      if (landed.date_iso > targetDateIso) {
        ctx.notice(`Skipped empty/gap day -> ${landed.date_iso} ${landed.time_hms.slice(0, 5)}`);
      }
    }
  };

  const jumpToSlot = (slot) => {
    if (!slot) return;
    const snap = ctx.replay.state();
    if (!snap || snap.state === "Idle") {
      ctx.notice("Open a .ctf archive before jumping");
      return;
    }
    const baseUtc = getCurrentBaseUtc(snap);
    const cur = convertNow(baseUtc);
    const curTodSec = hmsToSec(cur.time_hms);
    const slotTodSec = parseTimeToSec(slot.time);
    if (slotTodSec === null) {
      ctx.notice(`Invalid jump time: ${slot.time}`);
      return;
    }

    const useNextDay = slot.rule === "always_next_day" || slotTodSec <= curTodSec;
    const targetDateIso = useNextDay ? addDaysIso(cur.date_iso, 1) : cur.date_iso;
    const targetUtc = chartDateTimeToUtc(ctx, getTz(), targetDateIso, slot.time);
    if (targetUtc === null) return;

    jumpToTargetUtc(targetUtc, targetDateIso, slot.time);
  };

  const jumpNext = () => {
    const snap = ctx.replay.state();
    if (!snap || snap.state === "Idle") {
      ctx.notice("Open a .ctf archive before jumping");
      return;
    }
    const baseUtc = getCurrentBaseUtc(snap);
    const cur = convertNow(baseUtc);

    if (slots.length === 0) {
      if (!nextDayFallbackWhenEmpty) return;
      const nextDate = addDaysIso(cur.date_iso, 1);
      const targetUtc = chartDateTimeToUtc(ctx, getTz(), nextDate, cur.time_hms.slice(0, 5));
      if (targetUtc !== null) jumpToTargetUtc(targetUtc, nextDate, "+1d");
      return;
    }

    const curTodSec = hmsToSec(cur.time_hms);
    const sorted = [...slots]
      .map((s) => ({ slot: s, sec: parseTimeToSec(s.time) ?? 0 }))
      .sort((a, b) => a.sec - b.sec);
    const later = sorted.find((item) => item.sec > curTodSec);
    const picked = later ? later.slot : sorted[0].slot;
    jumpToSlot(picked);
  };

  const computeNextLabel = () => {
    if (slots.length === 0) {
      return nextDayFallbackWhenEmpty ? "Next +1d" : null;
    }
    const snap = ctx.replay.state();
    const baseUtc = getCurrentBaseUtc(snap);
    const curTodSec = baseUtc > 0 ? hmsToSec(convertNow(baseUtc).time_hms) : -1;
    const sorted = [...slots]
      .map((s) => ({ slot: s, sec: parseTimeToSec(s.time) ?? 0 }))
      .sort((a, b) => a.sec - b.sec);
    const later = curTodSec >= 0 ? sorted.find((item) => item.sec > curTodSec) : sorted[0];
    return later ? `Next ${later.slot.time}` : `Next ${sorted[0].slot.time} (+1d)`;
  };

  const renderBar = () => {
    const nextLabel = computeNextLabel();
    if (!nextLabel) {
      ctx.ui.render("jump-bar", { kind: "stack", id: "jump-track", direction: "row", gap: 0, children: [] });
      return;
    }
    ctx.ui.render("jump-bar", {
      kind: "button",
      id: "jump-next",
      label: nextLabel,
      title: "Advance to next configured session time (+1 means next day)",
      variant: "secondary",
      action: "jump-next"
    });
  };

  const renderSettings = () => {
    const rows = slots.map((s, idx) => ({
      id: String(idx),
      cells: [s.time, s.rule === "always_next_day" ? "Next Day" : "Same Day / Next"],
      action: "toggle-rule",
      actionLabel: s.rule === "always_next_day" ? "Use Same/Next" : "Use Next Day"
    }));
    const removeRows = slots.map((s, idx) => ({
      id: String(idx),
      cells: [s.time, s.id],
      action: "remove-slot",
      actionLabel: "Remove"
    }));
    ctx.ui.render("jump-settings", {
      kind: "stack",
      direction: "column",
      gap: 10,
      children: [
        {
          kind: "text",
          text: "Configure 0, 1, 2, 3, or 4+ daily session times. Removing all slots hides Next unless '+1 day fallback' is checked.",
          muted: true
        },
        {
          kind: "checkbox",
          id: "jump-autopause",
          label: "Auto-pause after jump",
          checked: autoPauseOnJump,
          action: "toggle-autopause"
        },
        {
          kind: "checkbox",
          id: "jump-nextday-fallback",
          label: "When 0 slots configured, make Next jump +1 day (same time)",
          checked: nextDayFallbackWhenEmpty,
          action: "toggle-empty-fallback"
        },
        ...(rows.length > 0
          ? [
              { kind: "text", text: "Slot Rules", muted: true },
              { kind: "row-list", id: "jump-slot-list", rows },
              { kind: "text", text: "Remove Slots", muted: true },
              { kind: "row-list", id: "jump-slot-remove-list", rows: removeRows }
            ]
          : []),
        {
          kind: "stack",
          direction: "row",
          gap: 8,
          children: [
            { kind: "input", id: "jump-new-time", label: "Add HH:MM", value: newSlotInput, placeholder: "15:30", action: "edit-new-time" },
            {
              kind: "select",
              id: "jump-new-rule",
              label: "Rule",
              value: newSlotRule,
              options: [
                { value: "same_day_if_later_else_next", label: "Same Day / Next" },
                { value: "always_next_day", label: "Always Next Day" }
              ],
              action: "edit-new-rule"
            },
            { kind: "button", id: "jump-add-btn", label: "Add Slot", variant: "primary", action: "add-slot" },
            { kind: "button", id: "jump-clear-btn", label: "Clear All (0)", variant: "ghost", action: "clear-slots" }
          ]
        }
      ]
    });
  };

  ctx.command("jump.next", jumpNext);

  ctx.ui.onMessage("jump-bar", (msg) => {
    if (!msg || typeof msg !== "object") return;
    if (msg.action === "jump-next") jumpNext();
  });

  ctx.ui.onMessage("jump-settings", (msg) => {
    if (!msg || typeof msg !== "object") return;
    if (msg.action === "toggle-autopause") {
      autoPauseOnJump = Boolean(msg.checked);
    } else if (msg.action === "toggle-empty-fallback") {
      nextDayFallbackWhenEmpty = Boolean(msg.checked);
    } else if (msg.action === "edit-new-time") {
      newSlotInput = String(msg.value || "");
      renderSettings();
      return;
    } else if (msg.action === "edit-new-rule") {
      newSlotRule = msg.value === "always_next_day" ? "always_next_day" : "same_day_if_later_else_next";
      renderSettings();
      return;
    } else if (msg.action === "toggle-rule" && msg.rowId !== undefined) {
      const idx = Number(msg.rowId);
      if (!Number.isNaN(idx) && idx >= 0 && idx < slots.length) {
        slots[idx] = {
          ...slots[idx],
          rule:
            slots[idx].rule === "always_next_day"
              ? "same_day_if_later_else_next"
              : "always_next_day"
        };
      }
    } else if (msg.action === "add-slot") {
      if (parseTimeToSec(newSlotInput) === null) {
        ctx.notice("Enter HH:MM (00:00 - 23:59)");
        return;
      }
      const clean = newSlotInput.trim().slice(0, 5);
      if (slots.some((s) => s.time === clean)) {
        ctx.notice(`Slot ${clean} already exists`);
        return;
      }
      slotSeq += 1;
      slots.push({
        id: `slot-${Date.now()}-${slotSeq}`,
        label: clean,
        time: clean,
        rule: newSlotRule
      });
      slots.sort((a, b) => (parseTimeToSec(a.time) ?? 0) - (parseTimeToSec(b.time) ?? 0));
      registerSlotHotkeys();
    } else if (msg.action === "remove-slot" && msg.rowId !== undefined) {
      const idx = Number(msg.rowId);
      if (!Number.isNaN(idx) && idx >= 0 && idx < slots.length) {
        slots.splice(idx, 1);
        registerSlotHotkeys();
      }
    } else if (msg.action === "clear-slots") {
      slots = [];
      registerSlotHotkeys();
    }
    persist();
    renderBar();
    renderSettings();
  });

  ctx.filter("session.collect", (snap) => {
    if (!snap || typeof snap !== "object") return snap;
    snap.plugins = snap.plugins || {};
    snap.plugins[ctx.pluginId] = { slots, autoPauseOnJump, nextDayFallbackWhenEmpty };
    return snap;
  });

  ctx.on("session.restore", (plugins) => {
    const saved = plugins && plugins[ctx.pluginId];
    if (saved) {
      if (Array.isArray(saved.slots)) {
        slots = [...saved.slots].sort(
          (a, b) => (parseTimeToSec(a.time) ?? 0) - (parseTimeToSec(b.time) ?? 0)
        );
      }
      if (typeof saved.autoPauseOnJump === "boolean") autoPauseOnJump = saved.autoPauseOnJump;
      if (typeof saved.nextDayFallbackWhenEmpty === "boolean") {
        nextDayFallbackWhenEmpty = saved.nextDayFallbackWhenEmpty;
      }
      persist();
      registerSlotHotkeys();
      renderBar();
      renderSettings();
    }
  });

  let lastNextLabel = "";
  const refreshBarIfNextChanged = () => {
    const lbl = computeNextLabel() || "";
    if (lbl !== lastNextLabel) {
      lastNextLabel = lbl;
      renderBar();
    }
  };

  ctx.on("replay.state", refreshBarIfNextChanged);
  ctx.on("timezone.changed", () => { lastNextLabel = ""; renderBar(); });
  ctx.on("tick.batch", refreshBarIfNextChanged);

  ctx.effect(() => {
    registerSlotHotkeys();
    renderBar();
    renderSettings();
    return () => {
      for (const d of cmdDisposers) {
        try { d(); } catch (_e) { /* ignore */ }
      }
      cmdDisposers = [];
    };
  });
}
