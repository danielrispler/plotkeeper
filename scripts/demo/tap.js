// The recorder's tap (spec danielrispler/plotkeeper#1608, "The recorder"). `record.mjs` puts this function's source in the page before its own
// code, so it uses nothing from outside itself. It wraps the page's one seam to its server (`ui/transport.ts`): `fetch` and `EventSource`.

/**
 * Hands each reply and each event on, with its time, through the `demoTape` binding. In the walking tab `walk` is what `replies.mjs` lists: only
 * its kept commands are sent, any other is answered with its empty value, and of the events only that a map landed is told, since the first
 * tab hears them all, and tells when plotkeeper is gone.
 */
export function tap(walk) {
  const hand = (line) => window.demoTape(JSON.stringify(line));
  const read = (text) => { try { return JSON.parse(text); } catch { return null; } };
  // `record.mjs` reads the page's files off this list.
  performance.setResourceTimingBufferSize(5000);

  let [waiting, answered, shown] = [0, 0, null];
  let state = { ready: [], catch_ups: {} };
  // The PRs whose explanation is there and current. In a project that explains its PRs by itself, opening any other would write one, and so can
  // opening one that code made (`short`).
  const current = (brief) => brief?.chapters.length && !brief.stale && !brief.quiet && !brief.writing && !brief.failed && !(brief.short && state.pr_consent === "on");
  const explained = () => state.ready.filter(({ brief }) => current(brief)).map(({ number }) => number);
  const reads = (name, args) => walk.kept.includes(name) && (name !== "pr_brief" || (!args.press && explained().includes(args.number)));
  window.demoTab = {
    // Every answer has come, and the page has had a moment to ask for more.
    idle: () => waiting === 0 && answered > 0 && Date.now() - answered > 100,
    // The project whose map the page asked for last.
    shown: () => shown,
    explained,
    // The parts whose unread change is a merged PR with an explanation, which their panel offers to read.
    told: () => Object.entries(state.catch_ups).filter(([, { kind }]) => kind === "chapter").map(([part]) => part),
  };

  const send = window.fetch.bind(window);
  window.fetch = async (url, init) => {
    const name = /\/api\/(\w+)$/.exec(String(url))?.[1];
    if (!name) return send(url, init);
    const args = read(init?.body) ?? {};
    if (walk && !reads(name, args)) {
      hand({ kind: "not-sent", name });
      return Response.json(walk.empty[name] ?? null);
    }
    if (name === "map_state") shown = args.project;
    waiting++;
    try {
      const [asked, reply] = [Date.now(), await send(url, init)];
      const text = await reply.text();
      const body = read(text);
      if (name === "map_state" && reply.ok) state = body;
      hand({ kind: "reply", name, args, asked, at: Date.now(), ok: reply.ok, body });
      return new Response(text, { status: reply.status, headers: reply.headers });
    } finally { [waiting, answered] = [waiting - 1, Date.now()]; }
  };

  window.EventSource = class extends window.EventSource {
    #heard = new Set(["open", "error"]);
    constructor(...given) { super(...given); if (!walk) super.addEventListener("error", () => hand({ kind: "lost" }), { once: true }); }
    addEventListener(name, ...rest) {
      if (!this.#heard.has(name)) {
        this.#heard.add(name);
        // Before the page's own listener, so the time is when it came.
        super.addEventListener(name, ({ data }) => {
          if (!walk) hand({ kind: "event", name, at: Date.now(), data: read(data) });
          else if (name === "map-landed") hand({ kind: "landed" });
        });
      }
      super.addEventListener(name, ...rest);
    }
  };
}
