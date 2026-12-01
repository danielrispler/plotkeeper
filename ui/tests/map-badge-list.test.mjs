// A session badge's open list through live updates (spec #1035, ticket #1039): a running step updates its rows in place, so the row under
// the pointer keeps its spotlight and a focused row its focus; a session or subagent joining or leaving draws the rows afresh; and each
// paint, which replaces every badge, leaves the list anchored to its part's badge, or closes it when the part has none. Drawn whole on the
// tests' small DOM (`dom.mjs`), its live nodes, which hold the focus as a page does.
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
Live.prototype.animate = () => {};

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
const badge = (id) => plate(id)?.querySelector(".session-badge") ?? null;
const list = () => get("map-badge-list");
const rows = () => list().querySelectorAll(".session-pick");
const words = () => rows().map((row) => row.textContent);
// Places `sessions` and draws their badges, and opens core's list with a press.
async function openCore(sessions, given = {}) {
  [live, lines] = [sessions, given];
  await refreshAgents();
  list().hidePopover();
  badge("core").listeners.click({ stopPropagation() {}, detail: 1 });
}

/** @type {{ name: string, change: () => void, kept: boolean, want: string[] }[]} */
const updates = [
  { name: "a running step changes a row's line", change: () => (lines = { a: "Edit core.rs" }), kept: true, want: ["session bNeeds you", "session aRunningEdit core.rs"] },
  { name: "a session's state changes", change: () => (live = [session("a", "your_turn", ["c/core.rs"], { unseen: true }), live[1]]), kept: true, want: ["session bNeeds you", "session aYour turn, not seenRead core.rs"] },
  { name: "a session joins", change: () => live.push(session("c", "running", ["c/core.rs"])), kept: false, want: ["session bNeeds you", "session aRunningRead core.rs", "session cRunning"] },
  { name: "a session leaves", change: () => live.pop(), kept: false, want: ["session aRunningRead core.rs"] },
];

test("a badge's open list keeps its row nodes, the hovered row's spotlight and the focus through a running step, and draws afresh when a session joins or leaves", async () => {
  for (const { name, change, kept, want } of updates) {
    await openCore([session("a", "running", ["c/core.rs"]), session("b", "needs_you", ["c/core.rs"])], { a: "Read core.rs" });
    const before = rows();
    const first = before.find((row) => row.dataset.session === "a");
    first.focus();
    first.listeners.pointerenter();
    change();
    paint();
    const after = rows();
    assert.deepEqual(words(), want, name);
    assert.equal(list().matches(":popover-open"), true, `${name}: the list stays open`);
    if (kept) {
      assert.equal(after.length === before.length && after.every((row, i) => row === before[i]), true, `${name}: the same row nodes`);
      assert.equal(globalThis.document.activeElement, first, `${name}: the focused row keeps the focus`);
      assert.equal(plate("core").querySelector(".spot-chip")?.textContent.startsWith("session a"), true, `${name}: the hovered row keeps its session spotlit`);
    } else assert.equal(after.some((row) => before.includes(row)), false, `${name}: the rows are drawn afresh`);
    first.listeners.pointerleave?.();
    hoverAgents(null);
  }
});

// The list is anchored to its part's chip row, the badge's place at the plate's foot (`.list-anchor`, which the stylesheet names as the
// list's anchor): the badge's own box, there alone, and still the badge's place while a spotlit chip stands in it.
const anchors = () => canvas().querySelectorAll(".list-anchor");

test("each paint, which replaces every badge, leaves the open list anchored to its part's badge, through a spotlit chip, and closes it when the part has none", async () => {
  await openCore([session("a", "running", ["c/core.rs"]), session("b", "running", ["c/core.rs", "h/hook.rs"])]);
  const opened = badge("core");
  assert.equal(anchors().length, 1, "one anchor");
  assert.equal(anchors()[0].contains(opened), true, "the list opens anchored to its badge");
  paint();
  const repainted = badge("core");
  assert.notEqual(repainted, opened, "a paint replaced the badge");
  assert.equal(list().matches(":popover-open"), true);
  assert.deepEqual([anchors().length, anchors()[0]?.contains(repainted)], [1, true], "the list is anchored to the badge's new copy");
  assert.equal(repainted.getAttribute("aria-expanded"), "true");
  // A map redraw (a commit landing) draws the plates afresh: the list moves to the new plate's badge.
  const drawn = plate("core");
  state.fog = { hook: "thin" };
  await reloadMap();
  assert.notEqual(plate("core"), drawn, "the map drew its plates again");
  assert.equal(list().matches(":popover-open"), true);
  assert.deepEqual([anchors().length, anchors()[0]?.contains(badge("core"))], [1, true], "the list is anchored to the redrawn plate's badge");
  // Hovering a row spotlights its session, whose chip takes the badge's place: the list stays, where the badge was.
  rows().find((row) => row.dataset.session === "a").listeners.pointerenter();
  assert.equal(badge("core"), null);
  assert.equal(list().matches(":popover-open"), true, "spotlighting from the list keeps it open");
  assert.deepEqual([anchors().length, anchors()[0]?.contains(plate("core").querySelector(".spot-chip"))], [1, true], "the chip in the badge's place");
  hoverAgents(null);
  // The sessions leave core: its badge is gone, and so is the list.
  live = [session("b", "running", ["h/hook.rs"])];
  await refreshAgents();
  assert.equal(badge("core"), null);
  assert.equal(list().matches(":popover-open"), false, "the list closes with its badge");
  assert.equal(anchors().length, 0, "nothing is left anchored");
});
