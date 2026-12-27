// Pre-flight (spec #378, ticket #394), run on the `tsc` output: its inputs, the hand picker after a failed prediction, the predicted parts
// with their laws on trust, fog and staleness, the brief's expected-against-touched line, and no single-key shortcut while typing in its field.
import { test } from "node:test";
import assert from "node:assert/strict";
import { writtenBy } from "./brief-writers.mjs";
import { fakeDocument, tauri } from "./dom.mjs";

globalThis.document = fakeDocument();
const { expectedLine, issuesOf, paintPreFlight, preFlightNodes, preFlightRows, settle } = await import("../../dist/map-pre-flight.js");
const { windowBinding } = await import("../../dist/keys.js");
const { initial } = await import("../../dist/settings.js");

/** @returns {import("../../dist/map-model.js").Part} */
const part = (id, name) => ({ id, name, caption: "", purpose: "", holds: [], tier: "core", paths: [] });
/** @type {import("../../dist/map.js").LoadedMap} */
const doc = {
  ok: true,
  parts: [part("hook", "Hook"), part("core", "Core"), part("window", "Window")],
  actors: [],
  links: [],
  zones: [],
  laws: [
    { id: "core-order", on: "core", backing: "trust", text: "Events apply in order." },
    { id: "core-pure", on: "core", backing: "check", text: "The core reads no file." },
    { id: "hook-held", on: "hook", backing: "trust", text: "A held question blocks the agent." },
  ],
};
// A map state holding only the fields pre-flight reads.
/** @type {any} */
const state = { fog: { core: "thick" } };
/** @returns {import("../../dist/types.js").PreFlight} */
const pre = (extra = {}) => ({ issue: 378, title: "Studio: Spec: the modules", parts: ["core", "hook"], predicted: true, at: 1, ...extra });
const acts = (calls) => ({
  predict: (issue, text) => calls.push(["predict", issue, text]),
  byHand: () => calls.push(["byHand"]),
  pick: (parts) => calls.push(["pick", parts]),
  clear: () => calls.push(["clear"]),
});
// The page's nodes as the stand-in DOM holds them.
/** @param {any[]} nodes */
const buttons = (nodes) => nodes.flatMap((node) => node.find("button"));
const button = (nodes, words) => buttons(nodes).find((each) => each.text.includes(words));
/** @param {any[]} nodes */
const texts = (nodes) => nodes.map((node) => node.text).join("\n");

test("the predicted parts show with their laws on trust, their fog and their staleness band, in the pre-flight's order", () => {
  const stale = { ...state, stale: { hook: 2 } };
  assert.deepEqual(preFlightRows(pre({ parts: ["core", "hook", "gone"] }), doc, stale), [
    { id: "core", name: "Core", trust: ["Events apply in order."], fog: "its laws, links or flows changed", stale: null },
    { id: "hook", name: "Hook", trust: ["A held question blocks the agent."], fog: null, stale: "You last engaged with this part 6 weeks or more ago" },
  ]);
});

test("a failed prediction shows the hand picker with why; a prediction frames its parts", async () => {
  assert.deepEqual(await settle(Promise.reject("the writer named no part on the map")), { kind: "pick", why: "the writer named no part on the map" });
  assert.deepEqual(await settle(Promise.resolve(pre())), { kind: "result", pre: pre() });
});

test("a press of Predict or of Add a new law names the writer its button named, though another was picked since it was drawn", async () => {
  const { briefWriters, namedWriter, startBriefWriter } = await import("../../dist/brief-writer.js");
  const { guardNodes } = await import("../../dist/patch-review.js");
  const { hintOf } = await import("../../dist/dom.js");
  let now = writtenBy("claude");
  tauri([], () => now);
  Object.assign(globalThis.window, { addEventListener() {} });
  const read = async () => {
    startBriefWriter();
    await new Promise((done) => setImmediate(done));
  };
  await read();
  const named = [];
  const press = (/** @type {any} */ who) => named.push(namedWriter(who));
  const nodes = /** @type {any[]} */ (preFlightNodes({ kind: "start", issues: [{ number: 394, title: "Studio: pre-flight" }] }, doc, state, { ...acts([]), predict: (_issue, _text, who) => press(who) }));
  const guard = /** @type {any} */ (guardNodes({ back: [], added: [] }, [], /** @type {any} */ ({ add: press })));
  now = writtenBy("codex");
  await read();
  assert.equal(briefWriters()?.by?.kind, "codex");
  for (const each of [button(nodes, "#394"), button([guard], "Add a new law")]) {
    assert.match(hintOf(each)?.textContent ?? "", /Sends Claude Code/);
    each.listeners.click();
  }
  assert.deepEqual(named, ["claude", "claude"]);
});

test("the inputs: an open issue, one or two lines of text, or parts by hand", () => {
  const calls = [];
  const nodes = /** @type {any[]} */ (preFlightNodes({ kind: "start", issues: [{ number: 394, title: "Studio: pre-flight" }] }, doc, state, acts(calls)));
  button(nodes, "#394").listeners.click();
  const [field] = nodes.flatMap((node) => node.find("textarea"));
  assert.ok(field, "the free text is a text field");
  field.value = "  Make the hook faster  ";
  button(nodes, "Predict").listeners.click();
  button(nodes, "Pick parts by hand").listeners.click();
  assert.deepEqual(calls, [["predict", 394, ""], ["predict", null, "Make the hook faster"], ["byHand"]]);
  assert.match(texts(preFlightNodes({ kind: "start", issues: null }, doc, state, acts([]))), /Reading the open issues/);
});

test("no single-key shortcut fires while typing in the pre-flight's field, and Esc still closes what is on top", () => {
  const key = (code, k) => ({ key: k, code, metaKey: false, ctrlKey: false, altKey: false, shiftKey: false });
  assert.equal(windowBinding(initial.keymap, key("Digit1", "1"), false, false, true)?.[0], "studio::Answer", "1 is a shortcut outside a field");
  assert.equal(windowBinding(initial.keymap, key("Digit1", "1"), true, false, true), undefined);
  assert.equal(windowBinding(initial.keymap, key("Escape", "Escape"), true), "studio::Dismiss");
});

test("the hand picker lists every part and frames the ones ticked", () => {
  const calls = [];
  const nodes = /** @type {any[]} */ (preFlightNodes({ kind: "pick", why: "the writer named no part on the map" }, doc, state, acts(calls)));
  assert.match(texts(nodes), /the writer named no part on the map/);
  const boxes = nodes.flatMap((node) => node.find("input"));
  assert.deepEqual(boxes.map((box) => box.value), ["hook", "core", "window"]);
  boxes[0].checked = true;
  boxes[2].checked = true;
  button(nodes, "Show these parts").listeners.click();
  assert.deepEqual(calls, [["pick", ["hook", "window"]]]);
});

test("a pre-flight framed on the map lists its parts as predicted, and Clear takes it away", () => {
  const calls = [];
  const nodes = preFlightNodes({ kind: "result", pre: pre() }, doc, state, acts(calls));
  const shown = texts(nodes);
  assert.match(shown, /#378 Studio: Spec: the modules/);
  assert.match(shown, /Predicted/);
  assert.match(shown, /Core.*Events apply in order\./s);
  assert.doesNotMatch(shown, /The core reads no file/, "a law backed by a check is not a blind spot");
  button(nodes, "Clear").listeners.click();
  assert.deepEqual(calls, [["clear"]]);
  assert.match(texts(preFlightNodes({ kind: "result", pre: pre({ issue: null, title: "", predicted: false }) }, doc, state, acts([]))), /Picked by hand/);
});

test("a matched brief says what was expected against what it touched; an unmatched one says nothing", () => {
  assert.equal(expectedLine({ expected: ["hook", "core"], touched: ["window", "hook"] }, doc), "You expected Hook, Core; it touched Window, Hook");
  assert.equal(expectedLine(undefined, doc), null);
  assert.equal(expectedLine({ expected: ["gone"], touched: [] }, null), "You expected gone; it touched nothing");
});

test("a map redraw keeps what was typed and ticked in the overlay, and its focus, until the overlay moves on", async () => {
  const { El } = await import("./dom.mjs");
  const box = new El("div");
  /** @type {import("../../dist/map-pre-flight.js").Phase} */
  const start = { kind: "start", issues: [] };
  paintPreFlight(box, start, doc, state, acts([]));
  const [field] = box.find("textarea");
  field.value = "Make the hook faster";
  // The map is drawn again (a landed push, window focus) over a new payload.
  paintPreFlight(box, start, doc, { ...state }, acts([]));
  assert.equal(box.find("textarea")[0], field, "the same field, so its focus stays");
  assert.equal(field.value, "Make the hook faster");

  /** @type {import("../../dist/map-pre-flight.js").Phase} */
  const pick = { kind: "pick", why: null };
  paintPreFlight(box, pick, doc, state, acts([]));
  const ticked = box.find("input")[1];
  ticked.checked = true;
  paintPreFlight(box, pick, doc, { ...state }, acts([]));
  assert.equal(box.find("input")[1].checked, true);

  // A new phase is drawn afresh.
  paintPreFlight(box, { kind: "result", pre: pre() }, doc, state, acts([]));
  assert.equal(box.find("textarea").length + box.find("input").length, 0);
});

test("the overlay says its status in one live region that outlives its redraws and exists before its words change (#452's review)", async () => {
  const { El } = await import("./dom.mjs");
  const box = new El("div");
  const later = () => new Promise((done) => setTimeout(done, 150));
  const region = () => box.childNodes.filter((node) => node instanceof El && node.getAttribute("role") === "status");
  const all = (node) => [node, ...node.childNodes.filter((c) => c instanceof El).flatMap(all)];
  paintPreFlight(box, { kind: "start", issues: null }, doc, state, acts([]));
  const [live] = region();
  assert.ok(live, "the overlay has a status region");
  assert.equal(region().length, 1);
  assert.equal(live.text, "", "the region is drawn empty, so its first words are a change a screen reader hears");
  await later();
  assert.equal(live.text, "Reading the open issues…");
  paintPreFlight(box, { kind: "predicting" }, doc, state, acts([]));
  assert.deepEqual(region(), [live], "the same region, still in the overlay");
  assert.equal(live.text, "Asking the writer which parts this will cross…");
  paintPreFlight(box, { kind: "pick", why: "the writer is not set" }, doc, state, acts([]));
  assert.deepEqual(region(), [live]);
  assert.equal(live.text, "No prediction: the writer is not set. Pick the parts by hand.");
  paintPreFlight(box, { kind: "result", pre: pre() }, doc, state, acts([]));
  assert.deepEqual(region(), [live]);
  assert.equal(live.text, "");
  assert.equal(all(box).filter((node) => node.getAttribute("role") === "status").length, 1, "no other line is a status");
});

// Closing the overlay empties its box (`paint`) and leaves the region detached with its last words; opened again, the region is drawn
// empty once more, so its words are a change a screen reader hears, never a stale line (#452's outside review).
test("the overlay opened again draws its status region empty before its words", async () => {
  const { El } = await import("./dom.mjs");
  const box = new El("div");
  const later = () => new Promise((done) => setTimeout(done, 150));
  const region = () => box.childNodes.find((node) => node instanceof El && node.getAttribute("role") === "status");
  paintPreFlight(box, { kind: "start", issues: null }, doc, state, acts([]));
  await later();
  assert.equal(region().text, "Reading the open issues…");
  box.replaceChildren();
  paintPreFlight(box, { kind: "pick", why: "the writer is not set" }, doc, state, acts([]));
  assert.equal(region().text, "", "the region opened again is empty");
  await later();
  assert.equal(region().text, "No prediction: the writer is not set. Pick the parts by hand.");
});

test("issues that could not be read say so with the reason, and the text box and Pick parts by hand stay", async () => {
  const calls = [];
  const issues = await issuesOf(Promise.reject(new Error("gh: not logged in to github.com\nrun gh auth login")));
  assert.deepEqual(issues, { failed: "gh: not logged in to github.com" }, "the reason's first line");
  const nodes = /** @type {any[]} */ (preFlightNodes({ kind: "start", issues }, doc, state, acts(calls)));
  const said = texts(nodes);
  assert.match(said, /The open issues could not be read: gh: not logged in to github.com/);
  assert.doesNotMatch(said, /No open issues/);
  const [field] = nodes.flatMap((node) => node.find("textarea"));
  assert.ok(field, "the free text is a text field");
  field.value = "Make it faster";
  button(nodes, "Predict").listeners.click();
  button(nodes, "Pick parts by hand").listeners.click();
  assert.deepEqual(calls, [["predict", null, "Make it faster"], ["byHand"]]);
});

test("the Pre-flight button appears when the open project gets a readable map", async () => {
  const { openPage } = await import("./address-page.mjs");
  const { mapState } = await import("../../scripts/snap/fixtures-shared.ts");
  const { map, settle } = await openPage("");
  const button = document.getElementById("pre-flight-button");
  const live = mapState({ project: "/w/a" });
  const empty = { ...live, status: "none", from: null, source: null };
  let reply = empty;
  /** @type {any} */ (window).__TAURI__.core.invoke = command => Promise.resolve(command === "map_state" ? reply : null);
  map.openMap(live.project);
  await settle();
  assert.equal(button.hidden, true, "before the first map");
  for (const [state, hidden] of /** @type {const} */ ([[live, false], [{ ...live, source: "{" }, true], [empty, true]])) {
    reply = state;
    await map.reloadMap();
    assert.equal(button.hidden, hidden, state.status);
  }
});
