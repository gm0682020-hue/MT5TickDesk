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

function dateIsoAtTodChartSec(dateIso, targetTodSec) {
  const parts = String(dateIso).split("-").map(Number);
  const midnightChartSec = Math.floor(Date.UTC(parts[0], parts[1] - 1, parts[2], 0, 0, 0) / 1000);
  return midnightChartSec + targetTodSec;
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

    const cur = projectUtc(utcSec);
    const curTodSec = hmsToSec(cur.time_hms);
    let visibleBadges = [];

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
      // If hide window wraps past midnight and we are on the prior evening, target line is tomorrow!
      const rawBase = dateIsoAtTodChartSec(cur.date_iso, targetTodSec);
      const targetChartSec =
        hideStartSec < 0 && targetTodSec < curTodSec ? rawBase + 86400 : rawBase;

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
    const primary = markers[0] || DEFAULT_MARKER;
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
        {
          kind: "input",
          id: "mk-time",
          label: "Target Time (HH:MM)",
          value: primary.time,
          action: "set-time"
        },
        {
          kind: "input",
          id: "mk-hide",
          label: "Hide Minutes Before",
          value: String(primary.hideMinutesBefore),
          inputType: "number",
          action: "set-hide"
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
        }
      ]
    });
  };

  ctx.on("tick.batch", (batch) => {
    if (batch && typeof batch.last_utc_sec === "number") {
      evaluateAtUtc(batch.last_utc_sec);
    }
  });

  ctx.on("replay.state", (evt) => {
    if (evt && typeof evt.utc_sec === "number") {
      evaluateAtUtc(evt.utc_sec);
    }
  });

  ctx.on("timezone.changed", () => {
    const snap = ctx.replay.state();
    if (snap && snap.utc_sec) evaluateAtUtc(snap.utc_sec);
  });

  ctx.ui.onMessage("marker-settings", (msg) => {
    if (!msg || typeof msg !== "object") return;
    const primary = markers[0];
    if (!primary) return;
    if (msg.action === "set-time" && parseTodSec(msg.value) !== null) {
      primary.time = String(msg.value).trim().slice(0, 5);
      primary.label = primary.time;
    } else if (msg.action === "set-hide") {
      const mins = Math.max(0, Math.min(240, Math.trunc(Number(msg.value) || 0)));
      primary.hideMinutesBefore = mins;
    } else if (msg.action === "set-style" && ["badge", "vline", "both"].includes(msg.value)) {
      primary.style = msg.value;
    }
    primary.pauseOnHide = false;
    persist();
    renderSettings();
    const snap = ctx.replay.state();
    evaluateAtUtc(snap ? snap.utc_sec : 0);
  });

  ctx.filter("session.collect", (snap) => {
    snap.plugins[ctx.pluginId] = {
      markers: markers.map((m) => ({ ...m, pauseOnHide: false }))
    };
    return snap;
  });

  ctx.on("session.restore", (plugins) => {
    const saved = plugins && plugins[ctx.pluginId];
    if (saved && Array.isArray(saved.markers) && saved.markers.length > 0) {
      markers = saved.markers.map((m) => ({ ...DEFAULT_MARKER, ...m, pauseOnHide: false }));
      persist();
      renderSettings();
      const snap = ctx.replay.state();
      evaluateAtUtc(snap ? snap.utc_sec : 0);
    }
  });

  ctx.effect(() => {
    renderSettings();
    const snap = ctx.replay.state();
    evaluateAtUtc(snap ? snap.utc_sec : 0);
    return () => {
      activeVlines.clear();
      ctx.chart.clearNamespace(ctx.pluginId);
    };
  });
}
