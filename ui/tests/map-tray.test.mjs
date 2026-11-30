// The Map view's "Ready for review" tray (tickets #336, #339 and #960): one row per PR, once its brief can be read or opened.
// Run on the `tsc` output.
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
/** @type {Record<string, unknown>} */
const replies = {};
globalThis.window = /** @type {any} */ ({
  addEventListener() {},
  dispatchEvent() {},
  __TAURI__: { core: { invoke: (command) => Promise.resolve(replies[command] ?? null) }, event: { listen: async () => () => {} } },
});

const { trayRows, startMapTray } = await import("../../dist/map-tray.js");
const { startMap, openMap } = await import("../../dist/map.js");

const pr = (number, title, brief = null) => ({ number, title, head: "aaa", brief });
const info = (extra = {}) => ({ stale: false, writing: false, chapters: ["Fog"], quiet: false, ...extra });
const three = ["Fog", "Broken laws", "Ratify"];

// Each case: the ready PRs, whether claude can write briefs, and the rows: [number, title, note, full]. Every row is a button.
/** @type {{ name: string, ready: any[], briefs?: boolean, rows: [number, string, string, (boolean | undefined)?][] }[]} */
const cases = [
  { name: "no PR ready, no row", ready: [], rows: [] },
  { name: "not written: a row that writes the brief when opened (an untitled PR is named by its number)", ready: [pr(7, "Fog on the map"), pr(9, "")], rows: [[7, "Fog on the map", "#7 · the brief is written when you open it"], [9, "PR #9", "#9 · the brief is written when you open it"]] },
  { name: "written ahead with no brief stored: no row until it lands", ready: [pr(7, "Fog", info({ writing: true, chapters: [] }))], rows: [] },
  { name: "a write Daniel started keeps a row", ready: [pr(7, "Fog", info({ writing: true, asked: true, chapters: [] }))], rows: [[7, "Fog", "#7 · writing the brief…"]] },
  { name: "a single stored brief", ready: [pr(7, "Fog", info())], rows: [[7, "Fog", "#7 · brief ready"]] },
  { name: "a stale brief opens and is rewritten then", ready: [pr(7, "Fog", info({ stale: true }))], rows: [[7, "Fog", "#7 · a newer push; rewritten when opened"]] },
  { name: "a stale brief being rewritten keeps its row", ready: [pr(7, "Fog", info({ stale: true, writing: true }))], rows: [[7, "Fog", "#7 · writing it again…"]] },
  { name: "a chaptered brief is one row, titled by the PR", ready: [pr(7, "PR briefs", info({ chapters: three }))], rows: [[7, "PR briefs", "#7 · brief ready"]] },
  { name: "a chaptered brief counts the chapters read", ready: [pr(7, "PR briefs", info({ chapters: three, chapters_read: [0, 2] }))], rows: [[7, "PR briefs", "#7 · 2 of 3 chapters read"]] },
  { name: "every chapter read says read", ready: [pr(7, "PR briefs", info({ chapters: three, chapters_read: [0, 1, 2] }))], rows: [[7, "PR briefs", "#7 · read"]] },
  { name: "a brief read as a whole says read", ready: [pr(7, "Fog", info({ read: true }))], rows: [[7, "Fog", "#7 · read"]] },
  { name: "a PR that fogs nothing at the tiers has no row", ready: [pr(7, "Docs", info({ chapters: [], quiet: true }))], rows: [] },
  { name: "a failed write opens to try again", ready: [pr(7, "Fog", info({ chapters: [], failed: true }))], rows: [[7, "Fog", "#7 · the brief could not be written; open it to try again"]] },
  { name: "a failed rewrite of a stale brief opens to try again", ready: [pr(7, "Fog", info({ stale: true, failed: true }))], rows: [[7, "Fog", "#7 · it could not be rewritten; open it to try again"]] },
  { name: "without claude, a PR with no stored brief says briefs need Claude and still opens", ready: [pr(7, "Fog")], briefs: false, rows: [[7, "Fog", "#7 · briefs need Claude"]] },
  { name: "without claude, a stored brief still opens", ready: [pr(8, "Fog", info())], briefs: false, rows: [[8, "Fog", "#8 · brief ready"]] },
  { name: "after a push the row says why: the read carried over", ready: [pr(7, "Fog", info({ read: true, note: "Rebased onto main, nothing new in the PR" }))], rows: [[7, "Fog", "#7 · Rebased onto main, nothing new in the PR"]] },
  { name: "after a push the row says why: a chaptered brief rewritten (#477, part B)", ready: [pr(7, "PR briefs", info({ chapters: ["Fog", "Ratify"], note: "Rewritten after a new push; you had read 1 of 2" }))], rows: [[7, "PR briefs", "#7 · Rewritten after a new push; you had read 1 of 2"]] },
  { name: "while the newer push is not yet rewritten, the row says that, not the note", ready: [pr(7, "Fog", info({ stale: true, note: "Rewritten: the branch was rebased" }))], rows: [[7, "Fog", "#7 · a newer push; rewritten when opened"]] },
  { name: "a Since you read story is one row that opens the story first (#497)", ready: [pr(7, "PR briefs", info({ chapters: ["Fog", "Ratify"], since: "The fix since you read", since_chapters: ["The read", "The fog"] }))], rows: [[7, "PR briefs", "#7 · brief ready", false]] },
  { name: "a short brief says the map changed", ready: [pr(7, "Add beta", info({ chapters: ["Add beta"], short: true }))], rows: [[7, "Add beta", "#7 · map changed"]] },
  { name: "a short brief after a push says the note", ready: [pr(7, "Add beta", info({ chapters: ["Add beta"], short: true, note: "New push touched nothing on your map" }))], rows: [[7, "Add beta", "#7 · New push touched nothing on your map"]] },
  { name: "a stale short brief says it is rewritten", ready: [pr(7, "Add beta", info({ chapters: ["Add beta"], short: true, stale: true }))], rows: [[7, "Add beta", "#7 · a newer push; rewritten when opened"]] },
  { name: "two PRs, one row each, the quiet one left out", ready: [pr(7, "A", info({ chapters: three })), pr(8, "B", info({ chapters: [], quiet: true })), pr(9, "C")], rows: [[7, "A", "#7 · brief ready"], [9, "C", "#9 · the brief is written when you open it"]] },
];

test("the tray's rows: one per PR, once its brief can be read or opened", () => {
  for (const c of cases) {
    assert.deepEqual(trayRows(c.ready, c.briefs ?? true).map((r) => [r.number, r.title, r.note, r.full]), c.rows.map(([n, t, note, full]) => [n, t, note, full]), c.name);
  }
});

const text = (node) => node.textContent;
test("a PR written ahead with no brief gets its row once the brief is stored, while the tray is drawn", async () => {
  const source = JSON.stringify({ version: 2, zones: [], parts: [{ id: "page", name: "page", caption: "", purpose: "", holds: [], tier: "core", paths: [] }], actors: [], links: [], laws: [] });
  const state = (brief) => ({
    project: "/z", status: "loaded", source, from: "default-branch", pending: null, problems: [], reference: null, commit: null, note: null,
    user: { tiers: {}, positions: { page: [100, 100] } }, fog: {}, ci: null, runs: { paused: null, runs: [] }, stale: {}, stale_why: {}, catch_ups: {},
    ratify: [], ready: [{ number: 7, title: "Fog", head: "a".repeat(40), brief }],
  });
  startMap({ selectedProject: () => null, removeProject() {}, shown() {}, select() {}, history() {} });
  startMapTray();
  const rows = () => get("map-tray").querySelectorAll(".tray-row");
  const settle = () => new Promise((done) => setTimeout(done, 30));
  replies.map_state = state({ stale: false, writing: true, chapters: [], quiet: false });
  openMap("/z");
  await settle();
  assert.equal(rows().length, 0, "being written ahead, it has no row");
  replies.map_state = state({ stale: false, writing: false, chapters: ["Fog", "Ratify"], quiet: false });
  openMap("/z");
  await settle();
  assert.deepEqual(rows().map((r) => [r.getAttribute("data-pr"), r.tag, text(r.querySelector(".tray-note"))]), [["7", "button", "#7 · brief ready"]]);
});
