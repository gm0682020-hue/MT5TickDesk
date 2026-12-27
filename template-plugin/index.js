/** @type {import('../mt5tickdesk-sdk').PluginApply} */
export default function apply(ctx) {
  let count = Number(ctx.storage.get("count") || 0);
  const getTz = () => ctx.inject("time.projector?");

  ctx.provide("example.counter@1", {
    getCount: () => count,
    zone: () => {
      const tz = getTz();
      return tz && typeof tz.getMode === "function" ? tz.getMode() : "UTC";
    }
  });

  const render = () => {
    ctx.ui.render("counter-pill", {
      kind: "badge",
      id: "counter-badge",
      text: `${count} t`,
      tone: "neutral"
    });
  };

  render();

  ctx.on("tick.batch", (batch) => {
    count += Number(batch && batch.count ? batch.count : 0);
    render();
  });

  ctx.filter("session.collect", (snap) => {
    snap.plugins[ctx.pluginId] = { count };
    return snap;
  });

  ctx.on("session.restore", (plugins) => {
    if (plugins && plugins[ctx.pluginId]) {
      count = Number(plugins[ctx.pluginId].count || 0);
      ctx.storage.set("count", count);
      render();
    }
  });

  ctx.effect(() => {
    return () => {
      ctx.storage.set("count", count);
    };
  });
}
