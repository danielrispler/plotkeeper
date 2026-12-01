// The page's transport (danielrispler/plotkeeper#325): commands over `fetch`, events over one `EventSource`, log lines posted.
import { test } from "node:test";
import assert from "node:assert/strict";

const requests = [];
let reply = { ok: true, body: null };
let offline = false;
// biome-ignore lint/suspicious/useAwait: a stand-in for an async API, so a throw in it rejects as the real one's would
globalThis.fetch = /** @type {any} */ (async (url, init) => {
  if (offline) throw new TypeError("Failed to fetch");
  requests.push([url, init.method, JSON.parse(init.body)]);
  return { ok: reply.ok, status: reply.ok ? 200 : 500, json: async () => reply.body };
});
const sources = [];
globalThis.EventSource = /** @type {any} */ (class {
  handlers = {};
  readyState = 0;
  constructor(url) {
    this.url = url;
    sources.push(this);
  }
  addEventListener(name, handler) {
    this.handlers[name] = [...(this.handlers[name] ?? []), handler];
  }
  removeEventListener(name, handler) {
    this.handlers[name] = (this.handlers[name] ?? []).filter((h) => h !== handler);
  }
  close() {
    this.readyState = 2;
  }
  fire(name) {
    for (const h of this.handlers[name] ?? []) h({});
  }
});
// The page's globals, stood in for with only what transport.ts reads.
globalThis.document = /** @type {any} */ ({ visibilityState: "visible", hasFocus: () => true, addEventListener() {} });
globalThis.addEventListener = () => {};
globalThis.window = /** @type {any} */ ({});
await import("../../dist/transport.js");
const seam = () => window.__TAURI__;

test("a command is a POST to /api/<command> with its arguments as JSON, and its reply is the JSON answer", async () => {
  reply = { ok: true, body: [{ id: "s1" }] };
  assert.deepEqual(await seam().core.invoke("select", { id: "s1" }), [{ id: "s1" }]);
  assert.deepEqual(requests.at(-1), ["/api/select", "POST", { id: "s1" }]);
  await seam().core.invoke("sessions");
  assert.deepEqual(requests.at(-1), ["/api/sessions", "POST", {}]);
});

// A refusal is an `Error` (#554): its message is the server's reason.
test("a refused command rejects with a CommandError carrying the server's reason", async () => {
  const { CommandError } = await import("../../dist/transport.js");
  reply = { ok: false, body: "not a session id" };
  await assert.rejects(seam().core.invoke("rename", { id: "x", name: "y" }), (e) =>
    e instanceof CommandError && e instanceof Error && e.message === "not a session id");
  reply = { ok: false, body: null };
  await assert.rejects(seam().core.invoke("rename", { id: "x", name: "y" }), { message: "rename: 500" });
  reply = { ok: false, body: "To get started with GitHub CLI, run: gh auth login" };
  await assert.rejects(seam().core.invoke("pre_flight_issues", { project: "p" }), { message: "To get started with GitHub CLI, run: gh auth login" });
});

// The browser's network failure (plotkeeper is down) is plain words, not "Failed to fetch".
test("a fetch that rejects makes the command reject with a CommandError saying plotkeeper is not reachable", async () => {
  const { CommandError } = await import("../../dist/transport.js");
  offline = true;
  try {
    await assert.rejects(seam().core.invoke("select", { id: "s1" }), (e) => e instanceof CommandError && e.message === "plotkeeper is not reachable");
  } finally {
    offline = false;
  }
});

test("one event stream carries every event to the listeners of its name, until one is removed", async () => {
  const seen = [];
  const off = await seam().event.listen("cards", (event) => seen.push(["a", event.payload]));
  await seam().event.listen("cards", (event) => seen.push(["b", event.payload]));
  await seam().event.listen("notice", (event) => seen.push(["notice", event.payload]));
  assert.equal(sources.length, 1);
  assert.equal(sources[0].url, "/events");
  for (const h of sources[0].handlers.cards) h({ data: '{"n":1}' });
  for (const h of sources[0].handlers.notice) h({ data: '"hi"' });
  assert.deepEqual(seen, [["a", { n: 1 }], ["b", { n: 1 }], ["notice", "hi"]]);
  off();
  for (const h of sources[0].handlers.cards) h({ data: "2" });
  assert.deepEqual(seen.at(-1), ["b", 2]);
});

test("a log line is posted at its level", async () => {
  reply = { ok: true, body: null };
  await seam().log.warn("select: boom");
  assert.deepEqual(requests.at(-1), ["/api/log", "POST", { level: "warn", line: "select: boom" }]);
  await seam().log.error("x");
  assert.deepEqual(requests.at(-1)[2], { level: "error", line: "x" });
});

test("the page tells the server whether it is visible and focused when the stream opens", async () => {
  for (const h of sources[0].handlers.open) h();
  await new Promise((done) => setTimeout(done));
  assert.deepEqual(requests.at(-1), ["/api/page_focus", "POST", { focused: true }]);
});

// Repro of a review finding (2026-11-29): a server restart makes a new token, so the stream's reconnect gets 403 and the
// browser closes it for good. Nothing listens for that, so the tab keeps showing the old state without a word.
test("the transport hears its event stream fail, so a tab can say it is no longer live", () => {
  assert.ok((sources[0].handlers.error ?? []).length > 0, "no listener for the stream's error event");
});

// A tab across a restart or a drop (#909): the page hears its first open, the load's, as `opened`, each open after it as `reopened`, an error the
// browser retries, and a stream closed for good. An error before the first open is retried too, and its open clears the line.
test("the page hears its stream open, reopen, retry and close for good", async () => {
  const { transport } = await import("../../dist/transport.js");
  for (const [fired, heard] of [
    [["open"], ["opened"]],
    [["open", "open"], ["opened", "reopened"]],
    [["open", "error", "open", "error", "open"], ["opened", "retrying", "reopened", "retrying", "reopened"]],
    [["open", "closed"], ["opened", "closed"]],
    [["error", "open", "open"], ["retrying", "opened", "reopened"]],
  ]) {
    const seam = transport();
    const states = [];
    seam.event.connection((state) => states.push(state));
    const source = sources.at(-1);
    for (const name of fired) {
      // A refused stream is one the browser closed before its error.
      if (name === "closed") source.readyState = 2;
      source.fire(name === "closed" ? "error" : name);
    }
    assert.deepEqual(states, heard, fired.join(", "));
  }
});

test("a stopped stream is closed, so no event of it reaches the page", async () => {
  const { transport } = await import("../../dist/transport.js");
  const seam = transport();
  await seam.event.listen("cards", () => {});
  seam.event.stop();
  assert.equal(sources.at(-1).readyState, 2);
});
