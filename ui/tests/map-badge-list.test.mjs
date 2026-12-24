// The open list of a part's agents through live updates (spec #1035, ticket #1039; #1563): a running step updates its rows in place, so the row
// under the pointer keeps its session found and a focused row its focus; an agent joining or leaving draws the rows afresh; and the list
// stays open, on the one count that opened it, through each paint and redraw, and closes when nobody waits there. Drawn whole on the tests'
// small DOM (`dom.mjs`), its live nodes, which hold the focus as a page does.
import { test } from "node:test";
import assert from "node:assert/strict";
import { connect, fakeDocument, Live, tauri } from "./dom.mjs";

const els = new Map();
const get = (id) => {
  if (!els.has(id)) els.set(id, connect(Object.assign(new Live("div"), { hidden: false })));
  return els.get(id);
};
const body = { classList: { contains: () => true, add() {}, remove() {}, toggle() {} } };
globalThis.document = fakeDocument({ getElementById: get, body, createElementNS: (_ns, tag) => new Live(tag) }, Live);
globalThis.history = /** @type {any} */ ({ replaceState() {} });
globalThis.location = /** @type {any} */ ({ hash: "", pathname: "/", search: "" });
globalThis.matchMedia = /** @type {any} */ (() => ({ matches: false }));
Live.prototype.animate = () => ({ finished: Promise.resolve() });

const part = (id) => ({ id, name: id, caption: "", purpose: "", holds: [], tier: "core", paths: [] });
const source = JSON.stringify({ version: 2, zones: [], parts: [part("core"), part("hook")], actors: [], links: [], laws: [] });
const now = Date.now();
const file = (path) => ({ root: "/z", path, from: null, added: 1, removed: 0, agent: null });
const turn = (paths) => ({ started_at: now - 1000, ended_at: now - 500, prompt: "", id: null, message: null, checks: [], listed: [], files: { files: paths.map(file), merged: 0 } });
const session = (id, state, paths, extra = {}) => /** @type {any} */ ({
  id, state, name: `session ${id}`, cwd: "/z", project: "/z", asker: null, agents: [], turns: [turn(paths)], last_step: null,
  capabilities: { turn_trees: true }, identity: { name: `identity ${id}` }, unseen: false, ...extra,
});
const placed = { "c/core.rs": ["core"], "h/hook.rs": ["hook"] };
const state = {
  project: "/z", status: "loaded", source, from: "default-branch", pending: null, problems: [], reference: null, commit: null, note: null,
  user: { tiers: {}, positions: { core: [300, 200], hook: [700, 200] } },
  fog: {}, ci: null, ready: [], ratify: [], runs: { paused: null, runs: [] }, stale: {}, stale_why: {}, catch_ups: {},
};

const { startMap, openMap, reloadMap } = await import("../../dist/map.js");
const { startMapAgents, hoverAgents, paint, refreshAgents } = await import("../../dist/map-agents.js");
// The sessions the window has, and each one's second line, which a running step changes.
/** @type {any[]} */
let live = [];
/** @type {Record<string, string>} */
let lines = {};
tauri([], (command) => (command === "map_state" ? state : command === "map_place" ? placed : null));
const page = /** @type {any} */ (globalThis.window);
page.__TAURI__.event = { listen: async () => () => {} };
Object.assign(page, { addEventListener() {} });
startMap({ selectedProject: () => null, removeProject() {}, shown() {}, select() {}, history() {} });
startMapAgents({ sessions: () => live, select() {}, briefOpen: () => false, name: (s) => s.name, line: (s) => lines[s.id] ?? null, placed() {} });
openMap("/z");
await new Promise((done) => setTimeout(done, 30));

const canvas = () => get("map-body");
const plate = (id) => canvas().querySelectorAll(".plate").find((p) => p.getAttribute("data-id") === id);
// A part has room for one avatar where nothing is measured, so its second agent is in the count.
const count = (id) => plate(id)?.querySelector(".crew-count") ?? null;
const found = () => canvas().querySelectorAll(".avatar").filter((one) => one.classList.contains("found")).map((one) => one.dataset.agent);
const list = () => get("map-badge-list");
const rows = () => list().querySelectorAll(".agent-pick");
const words = () => rows().map((row) => row.textContent);
// Places `sessions` on an empty map and draws them, and opens core's list with a press.
async function openCore(sessions, given = {}) {
  live = [];
  paint();
  [live, lines] = [sessions, given];
  await refreshAgents();
  list().hidePopover();
  count("core").listeners.click({ stopPropagation() {}, detail: 1 });
}

const worker = { id: "w1", parent: "session", kind: "worker", name: "Map chips", status: "running", started_at: now, turn: 0, last_touch: { path: "/z/c/core.rs", changed: false, at: now } };
/** @type {{ name: string, change: () => void, kept: boolean, want: string[] }[]} */
const updates = [
  { name: "a running step changes a row's line", change: () => (lines = { a: "Edit core.rs" }), kept: true, want: ["session bNeeds you", "session aEditingEdit core.rs"] },
  { name: "an agent's look changes", change: () => (live = [session("a", "your_turn", ["c/core.rs"], { unseen: true }), live[1]]), kept: true, want: ["session bNeeds you", "session aFinishedRead core.rs"] },
  { name: "the needs you moves", change: () => (live = [session("a", "needs_you", ["c/core.rs"]), session("b", "running", ["c/core.rs"])]), kept: true, want: ["session aNeeds youRead core.rs", "session bEditing"] },
  { name: "a session joins", change: () => live.push(session("c", "running", ["c/core.rs"])), kept: false, want: ["session bNeeds you", "session aEditingRead core.rs", "session cEditing"] },
  { name: "a subagent joins", change: () => (live = [{ ...live[0], agents: [worker] }, live[1]]), kept: false, want: ["session bNeeds you", "session aEditingRead core.rs", "Map chipsReadingSubagent of session a"] },
];

test("a part's open list keeps its row nodes, the hovered row's session found and the focus through a running step, and draws afresh when an agent joins", async () => {
  for (const { name, change, kept, want } of updates) {
    await openCore([session("a", "running", ["c/core.rs"]), session("b", "needs_you", ["c/core.rs"])], { a: "Read core.rs" });
    const before = rows();
    const row = before.find((one) => one.dataset.session === "b");
    row.focus();
    row.listeners.pointerenter();
    change();
    paint();
    const after = rows();
    assert.deepEqual(words(), want, name);
    assert.equal(list().matches(":popover-open"), true, `${name}: the list stays open`);
    if (kept) {
      assert.equal(after.length === before.length && after.every((one) => before.includes(one)), true, `${name}: the same row nodes`);
      assert.equal(globalThis.document.activeElement, row, `${name}: the focused row keeps the focus`);
      assert.deepEqual(found(), ["b"], `${name}: the hovered row keeps its session found`);
    } else assert.equal(after.some((one) => before.includes(one)), false, `${name}: the rows are drawn afresh`);
    row.listeners.pointerleave?.();
    hoverAgents(null);
  }
});

test("each paint and redraw keeps the count that opened the list, and the list with it, until nobody waits there", async () => {
  await openCore([session("a", "running", ["c/core.rs"]), session("b", "running", ["c/core.rs", "h/hook.rs"])]);
  const opened = count("core");
  const open = () => [count("core") === opened, opened.getAttribute("aria-expanded"), list().matches(":popover-open")];
  assert.deepEqual([opened.textContent, ...open()], ["+1", true, "true", true]);
  paint();
  assert.deepEqual(open(), [true, "true", true], "a paint");
  // A map redraw (a commit landing) draws the plates afresh, and puts the count on the new one.
  const drawn = plate("core");
  state.fog = { hook: "thin" };
  await reloadMap();
  assert.notEqual(plate("core"), drawn, "the map drew its plates again");
  assert.deepEqual(open(), [true, "true", true], "a redraw");
  // Finding a session from the list marks the count its agent waits in.
  rows().find((row) => row.dataset.session === "b").listeners.pointerenter();
  assert.deepEqual([opened.classList.contains("found"), found(), ...open()], [true, [], true, "true", true]);
  hoverAgents(null);
  live = [session("b", "running", ["c/core.rs"])];
  await refreshAgents();
  assert.deepEqual([count("core"), list().matches(":popover-open")], [null, false], "nobody waits: the list closes with its count");
});
