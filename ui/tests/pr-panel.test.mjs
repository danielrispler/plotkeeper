// The PR panel (spec #957, ticket #961), run on the `tsc` output: the sections its pure function builds from `pr_panel`'s answer, the
// stored brief and its Ratify rows, and its one open, which plays a chapter when given one.
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument, tauri } from "./dom.mjs";

const { prPanelView } = await import("../../dist/pr-panel-model.js");

const step = (k, on = []) => ({ k, h: k, b: "", on, hops: [], law: null, covered_by: null, list: [], risks: [], fig: null, check: null, cites: [], flags: [] });
const chapter = (title, ...steps) => ({ behaviour: title, parts: [], title, steps, flags: [] });
const three = [chapter("Hook reads names as text", step("Where", ["hook"]), step("Now", ["hook", "server"])), chapter("Linux code named Linux", step("Before", ["platform"])), chapter("Keys over rustls", step("Where", ["keys"]), step("Could break", ["keys", "platform"]), step("Your turn"))];
const stored = (brief = {}, extra = {}) => ({
  partial: false,
  brief: { version: 1, pr: 955, head: "h2", written_at: 1, stale: false, model: "opus", brief: { title: "T", overview: [], chapters: three, also: [], unseen: [], decisions: [], flags: [], ...brief }, ...extra },
});
const answer = (extra = {}) => ({ number: 955, title: "Windows prep", branch: "issue-937-windows", head: "abcdef0123456789", merged: false, brief_head: "h2", chapters_read: [], since_chapters: [], map_counts: null, files: [], ...extra });
const names = { hook: "Hook", server: "Server", platform: "Platform", keys: "API keys" };
const nameOf = (id) => names[id] ?? id;
const counts = (extra = {}) => ({ parts_added: 0, parts_removed: 0, parts_edited: 0, zones_added: 0, zones_removed: 0, zones_edited: 0, actors_added: 0, actors_removed: 0, links_added: 0, links_removed: 0, laws_added: 0, laws_removed: 0, unmarked: 0, lit: [], ...extra });
const decided = (id, status) => ({ pr: 955, kind: "decision", id, text: id, change: "added", status, detail: null });
const view = ({ panel = answer(), brief = stored(), rows = [], playing = null } = {}) => prPanelView({ panel, brief, rows, playing, nameOf });
const chapters = (got) => got.chapters.map((c) => [c.title, c.read, c.playing]);

/** @type {[string, Parameters<typeof view>[0], (got: ReturnType<typeof view>) => unknown, unknown][]} */
const cases = [
  ["an open PR's header: its number, title, branch and short head", {}, (got) => got.header, { number: 955, title: "Windows prep", line: "issue-937-windows · head abcdef0", merged: false }],
  ["a merged PR's header says merged, with its squash commit", { panel: answer({ merged: true, branch: null }) }, (got) => got.header, { number: 955, title: "Windows prep", line: "merged · abcdef0", merged: true }],
  ["each chapter's steps and the parts its steps light, by name, in order", {}, (got) => got.chapters.map((c) => [c.index, c.steps, c.lights]), [[0, "2 steps", "Hook, Server"], [1, "1 step", "Platform"], [2, "3 steps", "API keys, Platform"]]],
  ["none read: no read mark, Continue reading from the first", {}, (got) => [chapters(got), got.read, got.next], [[["Hook reads names as text", false, false], ["Linux code named Linux", false, false], ["Keys over rustls", false, false]], "0 of 3 read", { chapter: 0, label: "Continue reading" }]],
  ["some read: their marks, and Continue reading from the first unread", { panel: answer({ chapters_read: [0, 2] }) }, (got) => [got.chapters.map((c) => c.read), got.read, got.next], [[true, false, true], "2 of 3 read", { chapter: 1, label: "Continue reading" }]],
  ["all read: Read again from the first", { panel: answer({ chapters_read: [0, 1, 2] }) }, (got) => [got.read, got.next], ["3 of 3 read", { chapter: 0, label: "Read again" }]],
  ["reads at another head than the stored brief's count none", { panel: answer({ chapters_read: [0], brief_head: "h1" }) }, (got) => [got.chapters.map((c) => c.read), got.read], [[false, false, false], "0 of 3 read"]],
  ["the chapter playing is marked, and no What's new entry", { panel: answer({ since_chapters: ["The new push"] }), playing: { chapter: 1, since: false } }, (got) => [got.chapters.map((c) => c.playing), got.whatsNew.map((n) => n.playing)], [[false, true, false], [false]]],
  ["no since story: no What's new", {}, (got) => got.whatsNew, []],
  ["a since story of one chapter: one What's new entry", { panel: answer({ since_chapters: ["Keys now go over rustls"] }) }, (got) => got.whatsNew, [{ index: 0, title: "Keys now go over rustls", playing: false }]],
  ["a since story of two chapters: one entry each, the one playing marked", { panel: answer({ since_chapters: ["Names", "Keys"] }), playing: { chapter: 1, since: true } }, (got) => [got.whatsNew, got.chapters.some((c) => c.playing)], [[{ index: 0, title: "Names", playing: false }, { index: 1, title: "Keys", playing: true }], false]],
  ["a short brief: its one chapter of one step, and the Map changes line", { brief: stored({ chapters: [chapter("The map in this PR", step("Now", ["hook"]))] }, { short: true }), panel: answer({ map_counts: counts({ parts_edited: 2, links_added: 1, unmarked: 1, lit: ["hook"] }) }) }, (got) => [got.chapters.map((c) => [c.title, c.steps]), got.read, got.map], [[["The map in this PR", "1 step"]], "0 of 1 read", "2 parts edited, 1 link added, 1 other change"]],
  ["a PR that changed no map says so", {}, (got) => got.map, "The map did not change."],
  ["each map count by kind, the ones at zero left out", { panel: answer({ map_counts: counts({ parts_added: 1, parts_removed: 2, zones_added: 1, zones_edited: 1, actors_removed: 1, links_removed: 3, laws_added: 1, laws_removed: 1 }) }) }, (got) => got.map, "1 part added, 2 parts removed, 1 zone added, 1 zone edited, 1 actor removed, 3 links removed, 1 law added, 1 law removed"],
  ["no Also touched: none", {}, (got) => got.also, { groups: [], lines: [] }],
  ["Also touched: the groups by kind, and an older brief's lines", { brief: stored({ also: [{ part: "hook", line: "A wording change.", flags: [] }], also_groups: [{ kind: "docs", files: [{ path: "docs/a.md", lines: 3 }], lines: 3 }] }) }, (got) => [got.also.groups.map((g) => [g.name, g.counts, g.paths]), got.also.lines], [[["Docs", "1 file · 3 lines", ["docs/a.md"]]], ["A wording change."]]],
  ["decisions: ratified, not yet, and flagged; one Ratify does not offer shows no status", { brief: stored({ decisions: [{ id: "d1", text: "Read names lossily", flags: [] }, { id: "d2", text: "rustls everywhere", flags: ["claim check: no quote", "not confirmed from the facts"] }, { id: null, text: "Kept the old gate", flags: [] }] }), rows: [decided("d1", "ratified"), decided("d2", "not-yet")] }, (got) => got.decisions, [
    { text: "Read names lossily", status: "Ratified", flags: [] },
    { text: "rustls everywhere", status: "Not yet ratified", flags: ["claim check: no quote", "not confirmed from the facts"] },
    { text: "Kept the old gate", status: null, flags: [] },
  ]],
  ["All files: each with its lines, a binary one says so, and the total", { panel: answer({ files: [{ path: "server/src/hook.rs", added: 18, removed: 6 }, { path: "docs/logo.png", added: null, removed: null }, { path: "ui/map.ts", added: 0, removed: 4 }] }) }, (got) => got.files, { total: "3 files · +18 −10", rows: [{ path: "server/src/hook.rs", lines: "+18 −6" }, { path: "docs/logo.png", lines: "binary" }, { path: "ui/map.ts", lines: "+0 −4" }] }],
  ["no stored brief: no chapters and nothing to continue, its files and map still shown", { brief: null, panel: answer({ brief_head: null, files: [{ path: "a.rs", added: 1, removed: 0 }] }) }, (got) => [got.chapters, got.read, got.next, got.decisions, got.files.total], [[], null, null, [], "1 file · +1 −0"]],
];

for (const [name, input, pick, want] of cases) test(`the PR panel: ${name}`, () => assert.deepEqual(pick(view(input)), want));

// The one open (#961): the panel shows once the project's map is drawn, and a chapter given plays through the brief's own open. Drawn on
// the tests' small DOM (`dom.mjs`), as `map-zone-hooks.test.mjs` draws a map.
/** The tests' small DOM, the commands answered, the map and the panel started: once, shared by the tests below. */
async function setup() {
  const els = new Map();
  const get = (id) => {
    if (!els.has(id)) els.set(id, Object.assign(new El("div"), { hidden: false }));
    return els.get(id);
  };
  const rail = new El("aside");
  const body = Object.assign(new El("body"), { dataset: {} });
  body.classList.add("map-open");
  globalThis.document = fakeDocument({ getElementById: get, body, querySelector: (selector) => (selector === ".rail" ? rail : null), createElementNS: (_ns, tag) => new El(tag) });
  globalThis.history = /** @type {any} */ ({ replaceState() {} });
  globalThis.location = /** @type {any} */ ({ hash: "", pathname: "/", search: "" });
  globalThis.matchMedia = /** @type {any} */ (() => ({ matches: false }));
  globalThis.requestAnimationFrame = /** @type {any} */ (() => 0);
  globalThis.CSS = /** @type {any} */ ({ escape: (/** @type {string} */ id) => id });
  const source = JSON.stringify({ version: 2, zones: [], parts: [{ id: "hook", name: "Hook", caption: "", purpose: "", holds: [], tier: "core", paths: [] }], actors: [], links: [], laws: [] });
  /** The PRs the tray lists; a test sets them. @type {any[]} */
  const ready = [];
  const state = (project) => ({ project, status: "loaded", source, from: "default-branch", pending: null, problems: [], reference: null, commit: null, note: null, user: { tiers: {}, positions: { hook: [300, 200] } }, fog: {}, ci: null, ready, ratify: [], runs: { paused: null, runs: [] }, stale: {}, stale_why: {}, catch_ups: {} });
  /** @type {any[][]} */
  const calls = [];
  tauri(calls, (command, args) => (command === "map_state" ? state(args.project) : command === "pr_panel" ? answer({ number: args.number }) : command === "pr_ratify" ? [] : command === "map_history" ? [{ commit: "2".repeat(40), short: "2222222", label: "Merge #8", fogged: false, brief: 8 }] : null));
  const page = /** @type {any} */ (globalThis.window);
  Object.assign(page, { addEventListener() {}, innerWidth: 1900, setTimeout, clearTimeout });
  page.__TAURI__.event = { listen: async () => () => {} };
  const { startMap } = await import("../../dist/map.js");
  const { startPanel } = await import("../../dist/panel.js");
  const { prPanelIn } = await import("../../dist/pr-panel.js");
  startPanel({ history() {}, diff() {}, log: async () => {}, deselect() {}, pr: prPanelIn });
  startMap({ selectedProject: () => null, removeProject() {}, shown() {}, select() {}, history() {} });
  const later = () => new Promise((done) => setTimeout(done, 20));
  const asked = (command) => calls.filter(([name]) => name === command).map(([, args]) => args);

  const { startMapTray } = await import("../../dist/map-tray.js");
  startMapTray();
  return { calls, later, asked, els, ready };
}
let env;
const find = (node) => [node, ...(node.childNodes ?? []).flatMap(find)];
const environment = () => (env ??= setup());

test("openPrPanel opens the PR panel once the project's map is drawn, and plays the chapter it is given, and none without", async () => {
  const { calls, later, asked } = await environment();
  const { openMap } = await import("../../dist/map.js");
  const { panelShown } = await import("../../dist/panel.js");
  const { openPrPanel } = await import("../../dist/pr-panel.js");
  openMap("/p");
  await later();
  openPrPanel("/p", 7);
  await later();
  assert.deepEqual(panelShown(), { kind: "pr", project: "/p", number: 7 });
  assert.deepEqual(asked("pr_panel"), [{ project: "/p", number: 7 }], "the panel reads the PR");
  assert.deepEqual(asked("pr_brief"), [], "nothing plays without a chapter");

  openPrPanel("/p", 7, 2);
  await later();
  assert.deepEqual(asked("pr_brief"), [{ project: "/p", number: 7, full: true }], "the chapter plays through the brief's own open, past a since story");

  // Another project's PR waits for its map: it opens, and its chapter plays, once that map is drawn.
  calls.length = 0;
  openPrPanel("/q", 9, 0);
  await later();
  assert.deepEqual(asked("pr_brief"), [], "nothing plays before /q's map is drawn");
  openMap("/q");
  await later();
  assert.deepEqual(panelShown(), { kind: "pr", project: "/q", number: 9 });
  assert.deepEqual(asked("pr_brief"), [{ project: "/q", number: 9, full: true }]);
});

// Every way into a PR opens its panel (#964): the rail's row and the session row's mark, after a project switch, wait for the map's draw; a
// tray row opens it; a part sheet's chapter opens it and plays that chapter.
test("each way into a brief opens the PR panel: the rail's after the map's draw, a tray row and a part sheet's chapter playing", async () => {
  const { calls, later, asked, els, ready } = await environment();
  const { openMap, currentMap } = await import("../../dist/map.js");
  const { panelShown, showPanel } = await import("../../dist/panel.js");
  const { openBriefOnMap } = await import("../../dist/rail-brief.js");
  openMap("/p");
  await later();
  showPanel(null);

  // The rail: the other project's map is not drawn yet, so nothing is open until it is.
  calls.length = 0;
  openBriefOnMap("/r", 5);
  assert.equal(panelShown(), null, "nothing opens before the map is drawn");
  await later();
  assert.deepEqual(panelShown(), { kind: "pr", project: "/r", number: 5 });
  assert.deepEqual(asked("pr_brief"), [], "the rail plays no chapter");

  // The tray's row.
  showPanel(null);
  ready.push({ number: 6, title: "Fog", head: "a".repeat(40), brief: { stale: false, writing: false, chapters: ["Fog"], quiet: false } });
  calls.length = 0;
  openMap("/r");
  await later();
  /** @type {any} */ (els.get("map-tray").querySelectorAll(".tray-row")[0]).listeners.click();
  await later();
  assert.deepEqual(panelShown(), { kind: "pr", project: "/r", number: 6 });

  // A part sheet's chapter: the panel opens and the chapter plays, past a since story.
  showPanel(null);
  calls.length = 0;
  const { sheetCard, startMapSheet } = await import("../../dist/map-sheet.js");
  const { openPrPanel } = await import("../../dist/pr-panel.js");
  startMapSheet({ besideSheet() {}, panelShown, headline: () => null, show() {}, openPrPanel });
  const now = /** @type {any} */ (currentMap());
  const hook = now.doc.parts[0];
  const withFog = { ...now, state: { ...now.state, catch_ups: { hook: { kind: "chapter", pr: 7, chapter: 2 } }, user: { ...now.state.user, fog: { parts: { hook: [{ commit: "1".repeat(40), strength: "thin", pr: 7, why: ["paths"] }] } } }, fog: { hook: "thin" } } };
  const { card } = sheetCard(withFog, hook);
  /** @type {any} */ (find(card).find((each) => (each.className ?? "").split(" ").includes("sheet-catch-up"))).listeners.click();
  await later();
  assert.deepEqual(panelShown(), { kind: "pr", project: "/r", number: 7 });
  assert.deepEqual(asked("pr_brief"), [{ project: "/r", number: 7, full: true }]);
});

test("the history strip's Brief on a merged PR opens its PR panel, playing no chapter", async () => {
  const { calls, later, asked } = await environment();
  const { currentMap } = await import("../../dist/map.js");
  const { panelShown, showPanel } = await import("../../dist/panel.js");
  // The history strip's Brief, on a merged PR: the panel opens, and no chapter plays.
  showPanel(null);
  calls.length = 0;
  const { startMapHistory, drawStrip } = await import("../../dist/map-history.js");
  const { openPrPanel: open } = await import("../../dist/pr-panel.js");
  startMapHistory({ openPrPanel: open });
  const slot = new El("div");
  // The first draw reads the history and keeps it; the second draws its rows.
  drawStrip(/** @type {any} */ (currentMap()), "hook", slot);
  await later();
  drawStrip(/** @type {any} */ (currentMap()), "hook", slot);
  /** @type {any} */ (find(slot).find((each) => (each.className ?? "").split(" ").includes("hist-brief"))).listeners.click();
  await later();
  assert.deepEqual(panelShown(), { kind: "pr", project: "/r", number: 8 });
  assert.deepEqual(asked("pr_brief"), [], "the strip plays no chapter");
});
