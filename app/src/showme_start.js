async (page) => {
  // Rookery: start (or go on) noting what the person does in this browser.
  // The page script goes into every page and frame from now on; its reports
  // are kept here, in the browser server, until Rookery collects them.
  const ctx = page.context();
  if (!ctx.__rookery) {
    // a fresh secret for this browser: steps without it came from a page
    const c = globalThis.crypto;
    const TOKEN = c && c.randomUUID ? c.randomUUID() + c.randomUUID() : null;
    if (!TOKEN) throw new Error("no secure random numbers here");
    const SCRIPT = __SCRIPT__.replace("__TOKEN__", TOKEN);
    const rk = (ctx.__rookery = { on: false, ev: [], script: SCRIPT });
    const push = (e) => {
      if (rk.on && rk.ev.length < 2000) rk.ev.push(Object.assign({ t: Date.now() }, e));
    };
    await ctx.exposeBinding("__rookeryStep", (src, e) => {
      if (!e || typeof e !== "object" || e.rk !== TOKEN) return;
      delete e.rk;
      const top = src.page && src.frame === src.page.mainFrame();
      push(Object.assign({}, e, { url: src.frame.url(), frame: !top }));
    });
    await ctx.addInitScript({ content: SCRIPT });
    const watch = (p) => {
      p.on("framenavigated", (f) => {
        if (f === p.mainFrame()) push({ k: "go", url: f.url() });
      });
      p.on("load", async () => {
        try {
          push({ k: "title", url: p.url(), title: await p.title() });
        } catch (_) {}
      });
      p.on("download", (d) => push({ k: "download", name: d.suggestedFilename(), url: d.url() }));
    };
    ctx.pages().forEach(watch);
    ctx.on("page", watch);
    for (const p of ctx.pages()) {
      for (const f of p.frames()) {
        try {
          await f.evaluate(ctx.__rookery.script);
        } catch (_) {}
      }
    }
  }
  ctx.__rookery.on = true;
  return { on: true, at: page.url() };
}
