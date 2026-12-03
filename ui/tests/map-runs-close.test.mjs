// The Background runs area's × through the real map draw (`startMap`, `startMapRuns`): it hides the area at once, even when nothing it
// cancels changes the map state, which `load` would not draw again. Run on the `tsc` output.
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument } from "./dom.mjs";

const els = new Map();
const get = (id) => {
  if (!els.has(id)) els.set(id, Object.assign(new El("div"), { hidden: false }));
  return els.get(id);
};
const body = { classList: { contains: () => true, add() {}, remove() {}, toggle() {} } };
globalThis.document = fakeDocument({ getElementById: get, body, createElementNS: (_ns, tag) => new El(tag) });
globalThis.history = /** @type {any} */ ({ replaceState() {} });
globalThis.location = /** @type {any} */ ({ hash: "", pathname: "/", search: "" });
globalThis.matchMedia = /** @type {any} */ (() => ({ matches: false }));
El.prototype.animate = () => {};
/** @type {[string, unknown][]} */
const calls = [];
/** @type {Record<string, unknown>} */
const replies = {};
globalThis.window = /** @type {any} */ ({
  addEventListener() {},
  dispatchEvent() {},
  __TAURI__: {
    core: {
      invoke: (command, args) => {
        calls.push([command, args]);
        return Promise.resolve(replies[command] ?? null);
      },
    },
    event: { listen: async () => () => {} },
  },
});

const { startMapRuns } = await import("../../dist/map-runs.js");
const { startMap, openMap } = await import("../../dist/map.js");

const source = JSON.stringify({ version: 2, zones: [], parts: [{ id: "page", name: "page", caption: "", purpose: "", holds: [], tier: "core", paths: [] }], actors: [], links: [], laws: [] });
const state = (runs) => ({
  project: "/z", status: "loaded", source, from: "default-branch", pending: null, problems: [], reference: null, commit: null, note: null,
  user: { tiers: {}, positions: { page: [100, 100] } }, fog: {}, ci: null, runs: { paused: null, runs }, stale: {}, stale_why: {}, catch_ups: {},
  ratify: [], ready: [],
});
const run = (id, state) => ({ id, kind: "back-law", state, at: Date.UTC(2026, 11, 3, 12, 0), outcome: state === "ended" ? "done" : null, line: null, denials: [], prompt: null });
const settle = () => new Promise((done) => setTimeout(done, 30));
const close = () => get("map-runs").querySelectorAll("button").find((each) => each.getAttribute("aria-label") === "Close");

test("the × hides the area at once and cancels only the ended runs; a run it did not show opens it again", async () => {
  startMap({ selectedProject: () => null, removeProject() {}, shown() {}, select() {}, history() {} });
  startMapRuns();
  replies.map_state = state([run("a", "running")]);
  openMap("/z");
  await settle();
  assert.ok(close(), "a running run shows the area with its ×");
  close().click();
  await settle();
  assert.deepEqual(get("map-runs").childNodes, [], "hidden though the map state did not change");
  assert.deepEqual(calls.filter(([command]) => command === "run_cancel"), [], "a running run is not cancelled");
  replies.map_state = state([run("a", "running"), run("b", "ended")]);
  openMap("/z");
  await settle();
  assert.ok(close(), "a run the × did not show opens the area");
  close().click();
  await settle();
  assert.deepEqual(calls.filter(([command]) => command === "run_cancel").map(([, args]) => args), [{ id: "b" }], "only the ended run is dismissed");
  assert.deepEqual(get("map-runs").childNodes, []);
});
