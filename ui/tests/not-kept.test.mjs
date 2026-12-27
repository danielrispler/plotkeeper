// What the server leaves out of what plotkeeper keeps and sends, as the page says it: a file whose contents are not kept, a call whose input
// is not, the secrets taken out of a request, and the server's words for one that was not sent. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { El, connect, fakeDocument, tauri } from "./dom.mjs";

globalThis.marked = createRequire(import.meta.url)("marked");
const nodes = new Map();
const page = () => {
  globalThis.document = fakeDocument({
    getElementById: (id) => {
      if (!nodes.has(id)) nodes.set(id, connect(Object.assign(new El("div"), { id })));
      return nodes.get(id);
    },
    body: new El("body"),
  });
};
page();
const { drawDiff } = await import("../../dist/diff.js");
const { askAnchor, hunkText, whyAnswer, whyNotElement } = await import("../../dist/ask.js");
const { fileRow } = await import("../../dist/evidence.js");
const { decisionElement } = await import("../../dist/questions.js");
const { showDecisions } = await import("../../dist/decisions.js");
const { runRows, runsNodes } = await import("../../dist/map-runs.js");
const { lawAction, lawActionNodes } = await import("../../dist/patch-review.js");
const { exploreNode, exploreRow } = await import("../../dist/micro-world.js");
const { reviewLine } = await import("../../dist/ratify.js");

const NOT_KEPT = "Contents not kept: this file's name says it holds a secret, or its text may come from one.";
const NOT_SHOWN = "Contents not shown. See your terminal.";
const NOT_SENT = "Not sent: the secret check failed";
const REMOVED = [{ kind: "GitHub token", count: 2 }, { kind: "private key", count: 1 }, { kind: "GitHub token", count: 1 }];
const REMOVED_LINE = "4 secrets removed before sending: GitHub token, private key";
const later = () => new Promise((done) => setTimeout(done, 10));
/** @param {Node | HTMLElement} node @returns {string} */
const textOf = (node) => /** @type {any} */ (node).text;
const file = /** @type {any} */ ({ root: "/r", path: ".env", from: null, added: null, removed: null, not_kept: true, agent: null });

test("a file whose contents are not kept says so: on its row, in the diff pane and in Ask's hunk, with no hunk read for it", async () => {
  const calls = [];
  tauri(calls, () => null);
  const row = /** @type {any} */ (fileRow({ id: "s", project: "/p" }, 0, { kind: "file", label: ".env", file }));
  assert.equal(row.querySelector(".evidence-not-kept")?.textContent, NOT_KEPT);
  assert.doesNotMatch(row.text, /Binary/);
  const place = new El("div");
  drawDiff(place, { id: "s", turns: [/** @type {any} */ ({ files: { files: [file], merged: 0 }, checks: [] })] }, 0, () => {});
  assert.ok(place.text.includes(NOT_KEPT), place.text);
  await later();
  assert.deepEqual(calls.filter(([command]) => command === "turn_file_hunk"), []);
  assert.equal(hunkText({ text: "", left_out: 0, binary: false, not_kept: true, first_line: 1 }), NOT_KEPT);
});

test("a hunk that comes back not kept says so in the diff pane", async () => {
  tauri([], () => ({ text: "", left_out: 0, binary: false, not_kept: true, first_line: 1 }));
  const place = new El("div");
  drawDiff(place, { id: "s2", turns: [/** @type {any} */ ({ files: { files: [{ ...file, not_kept: false }], merged: 0 }, checks: [] })] }, 0, () => {});
  await later();
  assert.ok(place.text.includes(NOT_KEPT), place.text);
});

// Each call: its input as the server sends it, and the paths it shows. The count can be 0.
const inputs = /** @type {[string, string, Record<string, unknown>, string][]} */ ([
  ["a write", "Write", { file_path: "/r/.env", studio_not_kept: 40 }, "/r/.env"],
  ["a count of 0", "Read", { path: "/r/a.key", studio_not_kept: 0 }, "/r/a.key"],
  ["several files", "MultiEdit", { replacements: [{ filePath: "/r/.env" }, { filePath: "/r/b.pem" }], studio_not_kept: 9 }, "/r/.env\n/r/b.pem"],
  ["a patch", "apply_patch", { command: "*** Begin Patch\n*** Update File: .env\n*** Add File: notes.md", studio_not_kept: 9 }, ".env\nnotes.md"],
]);

test("a permission or a decision whose input is not kept shows its paths, says the rest is in the terminal, and keeps its buttons", () => {
  for (const [name, tool, input, paths] of inputs) {
    tauri([], () => null);
    const card = /** @type {any} */ (decisionElement(/** @type {any} */ ({ tool_name: tool, tool_input: input, nonce: name, agent_id: null })));
    assert.equal(card.querySelector("code")?.textContent, paths, name);
    assert.ok(card.text.includes(NOT_SHOWN), name);
    assert.doesNotMatch(card.text, /studio_not_kept|\*\*\*/, name);
    assert.deepEqual(card.find("button").map((each) => each.text.replace(/\d/g, "").trim()), ["Allow", "Deny"], name);
    showDecisions(/** @type {any} */ ([{ tool, input, answer: "allow", at: 1, source: "card", call: name }]), []);
    const history = /** @type {any} */ (document.getElementById("decisions-list"));
    assert.equal(history.querySelector("code")?.textContent, paths, name);
    assert.ok(history.text.includes(NOT_SHOWN), name);
  }
});

test("what the secret check removed is said under Ask's answer, why?, Why not and a run", async () => {
  tauri([], (command) => (command === "ask_anchor" ? { text: "It did.", removed: REMOVED } : { sections: [] }));
  const why = whyAnswer("s", { kind: "part", part: "hook", from: 0, to: 1 }, "Hook");
  const ask = /** @type {any} */ (askAnchor("s", { kind: "headline", turn: 0 }, "this turn"));
  ask.querySelector("textarea").value = "Why?";
  ask.find("button").find((each) => each.text === "Ask").listeners.click();
  await later();
  assert.ok(textOf(why).includes(REMOVED_LINE), textOf(why));
  assert.ok(ask.querySelector(".ask-reply").text.includes(REMOVED_LINE), ask.text);
  assert.ok(textOf(whyNotElement("a.rs", { facts: { sections: [] }, reasons: null, removed: REMOVED })).includes(REMOVED_LINE));
  assert.ok(!textOf(whyNotElement("a.rs", { facts: { sections: [] }, reasons: null })).includes("removed before sending"));
  const run = /** @type {any} */ ({ id: "r", kind: "first-map", state: "running", at: 0, outcome: null, line: null, denials: [], prompt: null, removed: [{ kind: "npm key", count: 1 }] });
  const drawn = /** @type {any[]} */ (runsNodes({ paused: null, runs: [run] }, /** @type {any} */ ({}))).map(textOf).join("\n");
  assert.ok(drawn.includes("1 secret removed before sending: npm key"), drawn);
});

test("the server's words for a request that was not sent show on a dropped run, a map text review, a rejected patch and a micro-world", () => {
  const dropped = "Not started: asked for before the update. Press again.";
  const run = /** @type {any} */ ({ id: "r", kind: "back-law", state: "ended", at: 0, outcome: "failed", line: dropped, denials: [], prompt: null });
  assert.equal(runRows({ paused: null, runs: [run] })[0]?.note, dropped);
  assert.equal(reviewLine(/** @type {any} */ ({ head: "h", state: "failed", line: NOT_SENT }))?.line, `Map text review failed: ${NOT_SENT}`);
  const patch = /** @type {any} */ ({ id: "n", law: "l", state: "rejected", line: NOT_SENT, at: 1 });
  const rejected = lawActionNodes(lawAction("l", [patch]), { start() {}, review() {}, discard() {}, confirm: async () => true });
  assert.ok(textOf(rejected[0]).includes(NOT_SENT));
  // The secret check failed on the prompt too, so there is none to copy.
  const world = /** @type {any} */ ({ on: true, worlds: { "flow:turn": { phase: "failed", page: false, stale: false, line: NOT_SENT, prompt: null } } });
  const row = /** @type {any} */ (exploreNode(world, "flow:turn", { explore() {}, open() {}, copy() {} }));
  assert.ok(row.text.includes(NOT_SENT));
  assert.deepEqual(row.find("button").map((each) => each.text), ["Try again"]);
});

test("Explore this with no run and no prompt shows the server's line", async () => {
  tauri([], (command) => (command === "micro_world_explore" ? { started: false, line: NOT_SENT, prompt: null } : null));
  const row = /** @type {any} */ (exploreRow("/p", /** @type {any} */ ({ on: false, worlds: {} }), "flow:turn", "Turn", { kind: "flow", id: "turn" }));
  row.find("button")[0].listeners.click();
  await later();
  assert.ok(row.text.includes(NOT_SENT), row.text);
});
