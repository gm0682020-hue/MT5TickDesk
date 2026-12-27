const DEFAULT_MARKER = {
  id: "ny-open",
  label: "14:30",
  time: "14:30",
  hideMinutesBefore: 5,
  color: "#B45309",
  style: "both",
  pauseOnHide: false // Immutable invariant: NEVER pauses replay on hide!
};

function parseTodSec(hhmm) {
  const m = /^([01]\d|2[0-3]):([0-5]\d)(?::([0-5]\d))?$/.exec(String(hhmm || "").trim());
  if (!m) return null;
  return Number(m[1]) * 3600 + Number(m[2]) * 60 + Number(m[3] || 0);
}

function hmsToSec(hms) {
  const p = String(hms || "00:00:00").split(":").map(Number);
  return (p[0] || 0) * 3600 + (p[1] || 0) * 60 + (p[2] || 0);
}

function addDaysIso(dateIso, days) {
  const parts = String(dateIso).split("-").map(Number);
  const dt = new Date(Date.UTC(parts[0], parts[1] - 1, parts[2] + days));
  return dt.toISOString().slice(0, 10);
}

function dateIsoAtTodChartSec(ctx, tzSvc, dateIso, targetTodSec) {
  const hh = String(Math.floor(targetTodSec / 3600)).padStart(2, "0");
  const mm = String(Math.floor((targetTodSec % 3600) / 60)).padStart(2, "0");
  const ss = String(targetTodSec % 60).padStart(2, "0");
  const hms = `${hh}:${mm}:${ss}`;
  if (tzSvc && typeof tzSvc.chartTodToUtcRange === "function") {
    const r = tzSvc.chartTodToUtcRange(dateIso, hms);
    if (r && typeof r.earliest_utc === "number") {
      return tzSvc.convertUtc(r.earliest_utc).chart_sec;
    }
  }
  const parts = String(dateIso).split("-").map(Number);
  const naiveChartSec = Math.floor(Date.UTC(parts[0], parts[1] - 1, parts[2], Number(hh), Number(mm), Number(ss)) / 1000);
  const c1 = ctx.tz.convert(naiveChartSec, "NY_CLOSE_EET");
  let utc = naiveChartSec - (c1.offset_minutes || 0) * 60;
  const c2 = ctx.tz.convert(utc, "NY_CLOSE_EET");
  if (c2.chart_sec !== naiveChartSec) utc = naiveChartSec - (c2.offset_minutes || 0) * 60;
  return ctx.tz.convert(utc, "NY_CLOSE_EET").chart_sec;
}

function formatCountdown(diffSec) {
  if (diffSec <= 0) return "0m";
  if (diffSec < 600) {
    const m = Math.floor(diffSec / 60);
    const s = diffSec % 60;
    return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  }
  const mins = Math.ceil(diffSec / 60);
  if (mins >= 60) {
    const h = Math.floor(mins / 60);
    const rm = mins % 60;
    return `${h}h ${rm}m`;
  }
  return `${mins}m`;
}

export default function apply(ctx) {
  const stored = ctx.storage.get("markers");
  let markers =
    Array.isArray(stored) && stored.length > 0
      ? stored.map((m) => ({ ...DEFAULT_MARKER, ...m, pauseOnHide: false }))
      : [{ ...DEFAULT_MARKER }];
  let selectedIdx = 0;
  let newTimeDraft = "09:30";
  let newHideDraft = "5";
  let newStyleDraft = "both";
  let markerSeq = 0;

  // Track last rendered chart line state per marker id
  const activeVlines = new Map();
  let lastStates = new Map();

  const persist = () => {
    ctx.storage.set(
      "markers",
      markers.map((m) => ({ ...m, pauseOnHide: false }))
    );
  };

  const projectUtc = (utcSec) => {
    const tz = ctx.inject("time.projector?");
    if (tz && typeof tz.convertUtc === "function") {
      return tz.convertUtc(utcSec);
    }
    return ctx.tz.convert(utcSec, "NY_CLOSE_EET");
  };

  const evaluateAtUtc = (utcSec) => {
    if (!utcSec || utcSec <= 0) {
      for (const id of activeVlines.keys()) {
        ctx.chart.deleteObject(ctx.pluginId, id);
      }
      activeVlines.clear();
      return;
    }

    const tz = ctx.inject("time.projector?");
    const cur = projectUtc(utcSec);
    const curTodSec = hmsToSec(cur.time_hms);
    let visibleBadges = [];

    // Remove chart lines for deleted markers
    const liveIds = new Set(markers.map((m) => m.id));
    for (const oldId of [...activeVlines.keys()]) {
      if (!liveIds.has(oldId)) {
        ctx.chart.deleteObject(ctx.pluginId, oldId);
        activeVlines.delete(oldId);
      }
    }

    for (const m of markers) {
      const targetTodSec = parseTodSec(m.time);
      if (targetTodSec === null) continue;
      const hideSec = Math.max(0, Number(m.hideMinutesBefore) || 0) * 60;
      const hideStartSec = targetTodSec - hideSec;

      let state = "PassedDay";
      if (hideStartSec < 0) {
        // Hide window wraps past midnight (e.g. target 00:02 with 5m hide -> 23:57..00:02)
        const wrappedStart = 86400 + hideStartSec;
        if (curTodSec < targetTodSec || curTodSec >= wrappedStart) {
          state = "HiddenPreTarget";
        } else {
          state = "ArmedVisible";
        }
      } else if (curTodSec < hideStartSec) {
        state = "ArmedVisible";
      } else if (curTodSec < targetTodSec) {
        state = "HiddenPreTarget";
      }

      lastStates.set(m.id, state);

      const shouldDrawVline =
        state === "ArmedVisible" && (m.style === "vline" || m.style === "both");
      // DST-safe midnight wrap: compute target date in chart TZ via time.projector@1 / ctx.tz.convert
      const targetDateIso =
        hideStartSec < 0 && targetTodSec < curTodSec
          ? addDaysIso(cur.date_iso, 1)
          : cur.date_iso;
      const targetChartSec = dateIsoAtTodChartSec(ctx, tz, targetDateIso, targetTodSec);

      if (shouldDrawVline) {
        if (activeVlines.get(m.id) !== targetChartSec) {
          ctx.chart.setObject(ctx.pluginId, {
            id: m.id,
            type: "vline",
            time_chart_sec: targetChartSec,
            color: m.color || "#B45309",
            style: "dash",
            width: 1,
            hidden: true,
            selectable: false,
            back: true,
            text: m.label || m.time
          });
          activeVlines.set(m.id, targetChartSec);
        }
      } else if (activeVlines.has(m.id)) {
        // Non-pausing hide: never calls ctx.replay.pause()!
        ctx.chart.deleteObject(ctx.pluginId, m.id);
        activeVlines.delete(m.id);
      }

      if (state === "ArmedVisible" && (m.style === "badge" || m.style === "both")) {
        const deltaSec =
          targetTodSec >= curTodSec ? targetTodSec - curTodSec : 86400 - curTodSec + targetTodSec;
        visibleBadges.push({
          kind: "badge",
          id: `mk-${m.id}`,
          text: `Mark ${m.label || m.time} · ${formatCountdown(deltaSec)}`,
          title: `Target vertical line at ${m.time} (hides ${m.hideMinutesBefore}m before target; never pauses replay)`,
          tone: "warning"
        });
      }
    }

    ctx.ui.render("marker-pill", {
      kind: "stack",
      id: "mk-pills",
      direction: "row",
      gap: 4,
      children: visibleBadges
    });
  };

  const renderSettings = () => {
    if (selectedIdx >= markers.length) selectedIdx = Math.max(0, markers.length - 1);
    const primary = markers[selectedIdx] || DEFAULT_MARKER;
    const rows = markers.map((m, idx) => ({
      id: String(idx),
      cells: [
        idx === selectedIdx ? `${m.time} (editing)` : m.time,
        `-${m.hideMinutesBefore}m`,
        m.style
      ],
      action: "select-marker",
      actionLabel: "Edit"
    }));
    ctx.ui.render("marker-settings", {
      kind: "stack",
      direction: "column",
      gap: 10,
      children: [
        {
          kind: "text",
          text: "Target markers vanish silently before target time without pausing replay (pauseOnHide = false).",
          muted: true
        },
        { kind: "row-list", id: "mk-list", rows },
        {
          kind: "stack",
          direction: "row",
          gap: 6,
          children: [
            { kind: "input", id: "mk-time", label: "Selected Time (HH:MM)", value: primary.time, action: "set-time" },
            { kind: "input", id: "mk-label", label: "Label", value: primary.label || primary.time, action: "set-label" },
            { kind: "input", id: "mk-hide", label: "Hide Min Before", value: String(primary.hideMinutesBefore), inputType: "number", action: "set-hide" },
            { kind: "input", id: "mk-color", label: "Color (#RRGGBB)", value: primary.color || "#D97706", action: "set-color" },
            ...(markers.length > 1
              ? [{ kind: "button", id: "mk-del", label: "Delete Selected", variant: "ghost", action: "delete-marker" }]
              : [])
          ]
        },
        {
          kind: "segmented",
          id: "mk-style",
          value: primary.style,
          options: [
            { value: "both", label: "Badge + Line" },
            { value: "badge", label: "Badge" },
            { value: "vline", label: "Line" }
          ],
          action: "set-style"
        },
        {
          kind: "stack",
          direction: "row",
          gap: 6,
          children: [
            { kind: "input", id: "mk-new-time", label: "New Marker (HH:MM)", value: newTimeDraft, action: "edit-new-time" },
            { kind: "input", id: "mk-new-hide", label: "Hide Min", value: newHideDraft, inputType: "number", action: "edit-new-hide" },
            { kind: "button", id: "mk-add", label: "Add Marker", variant: "primary", action: "add-marker" }
          ]
        }
      ]
    });
  };

  const onSettingsMsg = (msg) => {
    if (!msg || typeof msg !== "object") return;
    const primary = markers[selectedIdx] || markers[0];
    if (msg.action === "select-marker" && msg.rowId !== undefined) {
      const idx = Number(msg.rowId);
      if (Number.isInteger(idx) && idx >= 0 && idx < markers.length) {
        selectedIdx = idx;
        renderSettings();
      }
      return;
    } else if (msg.action === "edit-new-time") {
      newTimeDraft = String(msg.value || "");
      return;
    } else if (msg.action === "edit-new-hide") {
      newHideDraft = String(msg.value || "5");
      return;
    } else if (msg.action === "add-marker") {
      const tRaw = String(msg.time || newTimeDraft || "").trim();
      if (parseTodSec(tRaw) === null) {
        ctx.notice("Enter HH:MM (00:00 - 23:59)");
        return;
      }
      const clean = tRaw.slice(0, 5);
      markerSeq += 1;
      const rawHide = Number(msg.hideMinutesBefore ?? newHideDraft);
      const hideMin = Number.isFinite(rawHide) && rawHide >= 0 ? Math.min(240, Math.trunc(rawHide)) : 5;
      markers.push({
        ...DEFAULT_MARKER,
        id: `mk-${Date.now()}-${markerSeq}`,
        label: clean,
        time: clean,
        hideMinutesBefore: hideMin,
        style: ["badge", "vline", "both"].includes(msg.style || newStyleDraft) ? (msg.style || newStyleDraft) : "both",
        pauseOnHide: false
      });
      selectedIdx = markers.length - 1;
    } else if (msg.action === "delete-marker") {
      const idx = msg.rowId !== undefined ? Number(msg.rowId) : selectedIdx;
      if (markers.length <= 1) {
        ctx.notice("Keep at least one marker");
        return;
      }
      if (Number.isInteger(idx) && idx >= 0 && idx < markers.length) {
        const [removed] = markers.splice(idx, 1);
        if (removed && activeVlines.has(removed.id)) {
          ctx.chart.deleteObject(ctx.pluginId, removed.id);
          activeVlines.delete(removed.id);
        }
        selectedIdx = Math.max(0, Math.min(selectedIdx, markers.length - 1));
      }
    } else if (primary) {
      if (msg.action === "set-time" && parseTodSec(msg.value) !== null) {
        const prevTime = primary.time;
        primary.time = String(msg.value).trim().slice(0, 5);
        if (!primary.label || primary.label === prevTime) {
          primary.label = primary.time;
        }
      } else if (msg.action === "set-label") {
        const lbl = String(msg.value || "").trim().slice(0, 32);
        primary.label = lbl || primary.time;
      } else if (msg.action === "set-color") {
        const col = String(msg.value || "").trim();
        if (/^#[0-9a-fA-F]{6}$/.test(col)) {
          primary.color = col;
        } else {
          ctx.notice("Use #RRGGBB hex color");
        }
      } else if (msg.action === "set-hide") {
        const rawHide = Number(msg.value);
        const mins = Number.isFinite(rawHide) && rawHide >= 0 ? Math.min(240, Math.trunc(rawHide)) : 0;
        primary.hideMinutesBefore = mins;
      } else if (msg.action === "set-style" && ["badge", "vline", "both"].includes(msg.value)) {
        primary.style = msg.value;
      }
      primary.pauseOnHide = false;
    }
    persist();
    renderSettings();
    const snap = ctx.replay.state();
    evaluateAtUtc(snap ? snap.utc_sec : 0);
  };

  ctx.effect(() => {
    const disposers = [];
    const track = (d) => { if (typeof d === "function") disposers.push(d); };
    track(ctx.on("tick.batch", (batch) => {
      if (batch && typeof batch.last_utc_sec === "number") {
        evaluateAtUtc(batch.last_utc_sec);
      }
    }));
    track(ctx.on("replay.state", (evt) => {
      if (evt && typeof evt.utc_sec === "number") {
        evaluateAtUtc(evt.utc_sec);
      }
    }));
    track(ctx.on("timezone.changed", () => {
      activeVlines.clear();
      const snap = ctx.replay.state();
      if (snap && snap.utc_sec) evaluateAtUtc(snap.utc_sec);
    }));
    track(ctx.ui.onMessage("marker-settings", onSettingsMsg));
    track(ctx.filter("session.collect", (snap) => {
      if (!snap || typeof snap !== "object") return snap;
      snap.plugins = snap.plugins || {};
      snap.plugins[ctx.pluginId] = {
        markers: markers.map((m) => ({ ...m, pauseOnHide: false }))
      };
      return snap;
    }));
    track(ctx.on("session.restore", (plugins) => {
      const saved = plugins && plugins[ctx.pluginId];
      if (saved && Array.isArray(saved.markers) && saved.markers.length > 0) {
        markers = saved.markers.map((m) => ({ ...DEFAULT_MARKER, ...m, pauseOnHide: false }));
        selectedIdx = 0;
        persist();
        renderSettings();
        const snap = ctx.replay.state();
        evaluateAtUtc(snap ? snap.utc_sec : 0);
      }
    }));
    renderSettings();
    const snap = ctx.replay.state();
    evaluateAtUtc(snap ? snap.utc_sec : 0);
    return () => {
      for (const d of disposers) {
        try { d(); } catch (_e) { /* ignore */ }
      }
      activeVlines.clear();
      ctx.chart.clearNamespace(ctx.pluginId);
    };
  });
}
