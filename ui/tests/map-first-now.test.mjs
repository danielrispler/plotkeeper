// The free map and the Map draft drawn by the page's own draw (`map.ts`), with the agents on them (spec #1556): where they do not show now, in
// Timeline mode or while a past commit is asked for, they show no agent and no not placed line, as the live map does. On the tests' small DOM.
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
globalThis.HTMLElement = /** @type {any} */ (Live);
globalThis.history = /** @type {any} */ ({ replaceState() {} });
globalThis.location = /** @type {any} */ ({ hash: "", pathname: "/", search: "" });
globalThis.matchMedia = /** @type {any} */ (() => ({ matches: false }));
Live.prototype.animate = () => ({ finished: Promise.resolve() });
Object.defineProperty(Live.prototype, "parentElement", { get() { return this.parentNode; } });

const part = (id) => ({ id, name: id, caption: "", purpose: "", holds: [], tier: "core", paths: [`${id}/`] });
const map = JSON.stringify({ version: 2, zones: [], parts: [part("core"), part("ui")], actors: [], links: [], laws: [] });
const scan = {
  choices: { placed: {}, own: [] }, map, files: { core: 2, ui: 3 }, read_languages: [], unread_languages: [], unrecognised: [], run_unavailable: null, ignore_candidates: [],
  loose_files: [], loose_tests: [], placements: [], splits: {}, dissolved: [],
};
// Every part written: a run still at work would leave the page's timer going.
const drafting = { map, groups: [{ parts: ["core", "ui"], zones: [], state: "done", why: null, redraft: false, undone: false }], verdicts: {}, rewritten: {}, settled: [], not_written: [], loose: [], ready: true, path: "/z/system-map.json" };
const state = {
  project: "/z", status: "none", source: null, from: null, pending: null, problems: [], reference: null, commit: null, note: null, user: { tiers: {}, positions: {} },
  fog: {}, ci: null, ready: [], ratify: [], runs: { paused: null, runs: [] }, stale: {}, stale_why: {}, catch_ups: {}, history: {},
};
const session = (id, path, state) => ({
  id, state, name: `session ${id}`, cwd: "/z", project: "/z", asker: null, agents: [], turns: [], last_step: null, capabilities: {}, unseen: false,
  last_touch: { path: `/z/${path}`, changed: false, at: 1 },
});
const sessions = [session("a", "core/x.rs", "running"), session("b", "stray.txt", "needs_you")];
/** @type {any} */
let draft = null;
tauri([], (command) => ({ map_state: state, map_scan: scan, map_draft: draft, map_place: { "core/x.rs": ["core"], "stray.txt": [] } })[command] ?? null);
Object.assign(/** @type {any} */ (globalThis.window), { addEventListener() {}, removeEventListener() {} });
/** @type {any} */ (globalThis.window).__TAURI__.event = { listen: async () => () => {} };

const { openMap, reloadMap, setScrub, setTimelineView, startMap } = await import("../../dist/map.js");
const { startMapAgents } = await import("../../dist/map-agents.js");
const { currentSurface } = await import("../../dist/map-surface.js");
startMap({ selectedProject: () => null, removeProject() {}, shown() {}, select() {}, history() {} });
startMapAgents({ sessions: () => /** @type {any} */ (sessions), select() {}, briefOpen: () => false, name: (s) => s.name ?? "", line: () => null, placed() {} });
const settle = () => new Promise((done) => setTimeout(done, 20));
// The map that shows, who stands on it and the line beside it.
const shows = () => [currentSurface()?.kind, get("map-body").querySelectorAll(".avatar").map((one) => one.dataset.agent).join(" "), get("map-not-placed").textContent];
const open = async (kind) => {
  draft = kind === "draft" ? drafting : null;
  openMap(null);
  openMap("/z");
  await settle();
};
const line = "1 needs you \u00B7 not on the map";
const past = { commit: "abc", short: "abc", label: "x", pr: null, placement: "own", parts: [], removed: 0, unowned: 0, source: map };

test("the free map and the draft show no agent and no not placed line in Timeline mode or at a past commit, and all are back after it", async () => {
  for (const kind of ["scan", "draft"]) {
    await open(kind);
    assert.deepEqual(shows(), [kind, "a", line], kind);
    for (const [what, enter, leave] of /** @type {const} */ ([
      ["Timeline mode", () => setTimelineView(true), () => setTimelineView(false)],
      ["a past commit", () => setScrub(/** @type {any} */ (past)), () => setScrub(null)],
    ])) {
      enter();
      await settle();
      assert.deepEqual(shows(), [kind, "", ""], `${kind}, ${what}`);
      leave();
      await settle();
      assert.deepEqual(shows(), [kind, "a", line], `${kind}, after ${what}`);
    }
  }
});

test("the not placed line keeps the focus through a draw of the free map and of the draft, and goes with the map", async () => {
  for (const kind of ["scan", "draft"]) {
    await open(kind);
    const button = get("map-not-placed").querySelector(".not-placed-line");
    button.focus();
    // An answer that differs draws again.
    state.history = { head: kind };
    await reloadMap();
    await settle();
    assert.deepEqual([shows(), document.activeElement === button], [[kind, "a", line], true], kind);
  }
  openMap(null);
  await settle();
  assert.deepEqual(shows(), [undefined, "", ""]);
});
