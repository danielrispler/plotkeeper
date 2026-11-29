// plotkeeper's OpenCode plugin (`plugin-opencode/plotkeeper.js`), loaded as OpenCode loads it, with a fake OpenCode
// context and a fake `plotkeeper-hook` that appends each line it gets to a file. These tests run no OpenCode. Run:
// `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { chmodSync, existsSync, mkdtempSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const source = join(import.meta.dirname, "../../plugin-opencode/plotkeeper.js");

/** The plugin rendered as install renders it, its hook a script that appends each line to `lines.jsonl`. */
async function loadPlugin() {
  const bin = realpathSync(mkdtempSync(join(tmpdir(), "opencode-plugin-test-")));
  const out = join(bin, "lines.jsonl");
  writeFileSync(join(bin, "plotkeeper-hook"), `#!/bin/sh\nline=$(cat)\nprintf '%s\\n' "$line" >> "${out}"\n`);
  chmodSync(join(bin, "plotkeeper-hook"), 0o755);
  const rendered = join(bin, "plotkeeper.js");
  writeFileSync(rendered, readFileSync(source, "utf8").replaceAll("__PLOTKEEPER_BIN__", bin));
  const plugin = (await import(pathToFileURL(rendered).href)).default;
  const lines = () => (existsSync(out) ? readFileSync(out, "utf8").trim().split("\n").filter(Boolean).map((l) => JSON.parse(l)) : []);
  return { plugin, lines };
}

/** A fake OpenCode context: sessions by parent, the hooks the plugin adds, and an event stream fed by `emit`. */
function fakeContext(parents) {
  const hooks = {};
  const queue = [];
  let wake = () => {};
  const ctx = {
    location: { directory: "/Users/me/work/hello" },
    session: {
      get: async ({ sessionID }) => ({ id: sessionID, parentID: parents[sessionID] }),
      hook: (name, fn) => (hooks[`session.${name}`] = fn),
    },
    tool: { hook: (name, fn) => (hooks[`tool.${name}`] = fn) },
    event: {
      subscribe: ({ types }) => ({
        async *[Symbol.asyncIterator]() {
          for (;;) {
            while (queue.length) {
              const event = queue.shift();
              if (event === null) return;
              if (types.includes(event.type)) yield event;
            }
            await new Promise((resolve) => (wake = () => resolve(undefined)));
          }
        },
      }),
    },
  };
  const emit = (type, data) => {
    queue.push({ type, data });
    wake();
  };
  const end = () => {
    queue.push(null);
    wake();
  };
  return { ctx, hooks, emit, end };
}

/** Waits until `lines` holds `count` lines, then a little longer, so a line too many shows. */
async function settled(lines, count) {
  const until = Date.now() + 10_000;
  while (lines().length < count && Date.now() < until) await new Promise((r) => setTimeout(r, 25));
  await new Promise((r) => setTimeout(r, 300));
  return lines();
}

const P = "ses_parent";
const result = (inboxID, source, metadata) => ({
  sessionID: P,
  inboxID,
  item: { type: "synthetic", payload: { text: "<background-result>", metadata: { source, ...metadata } }, delivery: "steer" },
});

// #779: a wake-up waits for its turn's first step and carries the subagent results the turn took by then, by
// `inbox.delivered`; a result delivered later in a turn goes on a line of its own; a shell job's result names no one.
test("a wake-up carries the subagent results its turn took, and a later one its own line", async () => {
  const { plugin, lines } = await loadPlugin();
  const { ctx, hooks, emit, end } = fakeContext({ ses_a: P, ses_b: P });
  const stop = plugin.setup(ctx);
  await hooks["session.prompt"]({ sessionID: P, messageID: "msg_0", prompt: { text: "Spawn two." } });
  emit("session.execution.started", { sessionID: P });
  emit("session.execution.succeeded", { sessionID: P });
  // B's and a shell job's results wake the session; A's joins its turn after its first step.
  emit("session.inbox.enqueued", result("in_b", "subagent", { childID: "ses_b", state: "error" }));
  emit("session.inbox.enqueued", result("in_sh", "shell", {}));
  emit("session.execution.started", { sessionID: P });
  emit("session.inbox.delivered", { sessionID: P, inboxID: "in_b" });
  emit("session.inbox.delivered", { sessionID: P, inboxID: "in_sh" });
  emit("session.step.started", { sessionID: P, model: { id: "big-pickle" } });
  emit("session.inbox.enqueued", result("in_a", "subagent", { childID: "ses_a", state: "completed" }));
  emit("session.inbox.delivered", { sessionID: P, inboxID: "in_a" });
  emit("session.execution.succeeded", { sessionID: P });
  // A shell job alone wakes it: the wake-up names no one, and goes at the turn's end when no step came.
  emit("session.inbox.enqueued", result("in_sh2", "shell", {}));
  emit("session.execution.started", { sessionID: P });
  emit("session.inbox.delivered", { sessionID: P, inboxID: "in_sh2" });
  emit("session.execution.succeeded", { sessionID: P });
  end();

  const got = await settled(lines, 7);
  stop();
  const shape = got
    .map((l) => ({ name: l.hook_event_name, sent: l.sent_ms, reported: l.reported }))
    .sort((x, y) => x.sent - y.sent)
    .map(({ name, reported }) => (reported === undefined ? name : `${name} ${JSON.stringify(reported)}`));
  const bError = '[{"subagent_session_id":"ses_b","state":"error"}]';
  const aCompleted = '[{"subagent_session_id":"ses_a","state":"completed"}]';
  assert.deepEqual(new Set(shape), new Set([
    "session.prompt",
    "session.execution.succeeded",
    `session.execution.started ${bError}`,
    `session.inbox.delivered ${aCompleted}`,
    "session.execution.started []",
  ]));
  assert.equal(got.length, 7, JSON.stringify(shape));
});

/** A fake context whose subscriptions are counted and each ends after `perStream` events, or never when 0. */
/** @param {any[][]} streams */
function countingContext(streams) {
  const { ctx, hooks } = fakeContext({});
  /** @type {any} */
  const event = ctx.event;
  let subscribed = 0;
  // The abort listeners on the plugin's signal, added and not yet removed or run.
  const listeners = new Set();
  // Events flow once the prompt hook has made the session seen.
  let release = () => {};
  const gate = new Promise((resolve) => (release = () => resolve(undefined)));
  event.subscribe = ({ signal }) => {
    if (!subscribed) {
      const [add, remove] = [signal.addEventListener.bind(signal), signal.removeEventListener.bind(signal)];
      signal.addEventListener = (type, fn, options) => {
        if (type === "abort") listeners.add(fn);
        add(type, fn, options);
      };
      signal.removeEventListener = (type, fn, options) => {
        if (type === "abort") listeners.delete(fn);
        remove(type, fn, options);
      };
      add("abort", () => listeners.clear());
    }
    const mine = streams[subscribed++] ?? [];
    return {
      async *[Symbol.asyncIterator]() {
        await gate;
        for (const event of mine) yield event;
        if (!/** @type {any} */ (mine).ended) return;
        await new Promise((resolve) => signal.addEventListener("abort", resolve));
      },
    };
  };
  return { ctx, hooks, release, subscribed: () => subscribed, listening: () => listeners.size };
}

async function until(check) {
  const limit = Date.now() + 10_000;
  while (!check() && Date.now() < limit) await new Promise((r) => setTimeout(r, 25));
}

const succeeded = (sessionID) => ({ type: "session.execution.succeeded", data: { sessionID } });

// #914: one event whose handling throws is skipped silently; the plugin never writes to OpenCode's console.
test("a throwing event is skipped and the next is recorded, with nothing on the console", async () => {
  const { plugin, lines } = await loadPlugin();
  const bad = { type: "session.step.started", get data() { throw new Error("bad event"); } };
  const { ctx, hooks, release } = countingContext([[bad, succeeded("ses_a")]]);
  const written = [];
  const real = { ...console };
  for (const name of ["log", "error", "warn", "info", "debug"]) console[name] = (...args) => written.push(args);
  try {
    const stop = plugin.setup(ctx);
    await hooks["session.prompt"]({ sessionID: "ses_a", messageID: "msg_0", prompt: { text: "hi" } });
    release();
    const got = await settled(lines, 2);
    stop();
    assert.deepEqual(got.map((l) => l.hook_event_name).sort(), ["session.execution.succeeded", "session.prompt"]);
  } finally {
    Object.assign(console, real);
  }
  assert.deepEqual(written, []);
});

// #914: a subscription that ends while the plugin runs is subscribed again; an aborted one is not. Each pause before
// subscribing again takes its abort listener off when it ends, and none starts once the signal is raised.
test("a stream that ends unaborted is subscribed again, an aborted one is not", async () => {
  const { plugin, lines } = await loadPlugin();
  /** @type {any} */
  const open = [];
  open.ended = true;
  const { ctx, hooks, release, subscribed, listening } = countingContext([[], [succeeded("ses_a")], open]);
  const stop = plugin.setup(ctx);
  await hooks["session.prompt"]({ sessionID: "ses_a", messageID: "msg_0", prompt: { text: "hi" } });
  release();
  await until(() => subscribed() === 3);
  assert.equal(subscribed(), 3);
  assert.ok((await settled(lines, 2)).some((l) => l.hook_event_name === "session.execution.succeeded"));
  // Only the open stream's own listener is left: the two pauses took theirs off.
  assert.equal(listening(), 1);
  const real = globalThis.setTimeout;
  /** @type {number[]} */
  const pauses = [];
  // A recording stand-in for the plugin's timer.
  globalThis.setTimeout = /** @type {any} */ ((/** @type {any} */ fn, /** @type {number} */ ms, /** @type {any[]} */ ...rest) => {
    if (ms === 1000) pauses.push(ms);
    return real(fn, ms, ...rest);
  });
  try {
    stop();
    await new Promise((r) => real(r, 1500));
  } finally {
    globalThis.setTimeout = real;
  }
  assert.deepEqual(pauses, [], "no pause starts once the signal is raised");
  assert.equal(subscribed(), 3);
});
