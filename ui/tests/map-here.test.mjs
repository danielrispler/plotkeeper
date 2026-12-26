// Who is on a part (spec #1556, ticket #1564): the free map's panel, in the live sheet's place, and the Here now it shares with the live
// sheet. The surface is built by hand on the tests' small DOM and the sessions come as the page's own update brings them (`refreshAgents`);
// the press, the drawer and the map's own draws are the snap fixtures'.
import { beforeEach, test } from "node:test";
import assert from "node:assert/strict";
import { connect, fakeDocument, Live, tauri } from "./dom.mjs";

const els = new Map();
const get = (id) => {
  if (!els.has(id)) els.set(id, connect(Object.assign(new Live("div"), { hidden: false })));
  return els.get(id);
};
const body = { classList: { contains: () => true, add() {}, remove() {}, toggle() {} } };
globalThis.document = fakeDocument({ getElementById: get, body, createElementNS: (_ns, tag) => new Live(tag), createTextNode: (words) => words }, Live);
globalThis.matchMedia = /** @type {any} */ (() => ({ matches: false, addEventListener() {} }));
// `map_place` as the server answers it: each path under a part's folder is that part's.
tauri([], (command, args) => {
  if (command !== "map_place") return null;
  const parts = JSON.parse(args.map).parts;
  return Object.fromEntries(Object.entries(args.groups).map(([key, [path]]) => [key, parts.filter((part) => part.paths.some((at) => path.startsWith(at))).map((part) => part.id).slice(-1)]));
});
Object.assign(/** @type {any} */ (globalThis.window), { addEventListener() {} });

const { firstSurface, showSurface } = await import("../../dist/map-surface.js");
const { parseMap } = await import("../../dist/map-model.js");
const { refreshAgents, startMapAgents } = await import("../../dist/map-agents.js");
const { closeFreePart, freePart, hereSlot, openFreePart, refreshHereNow, startMapHere } = await import("../../dist/map-here.js");

/** @type {any[]} */
let live = [];
/** @type {import("../../dist/map-here.js").FreeFacts} */
let facts = { files: {}, week: null };
startMapAgents({ sessions: () => live, select() {}, briefOpen: () => false, name: (s) => s.name, line: () => null, placed() {} });
startMapHere({ facts: () => facts, besideSheet() {} });

const part = (id, name, ...paths) => ({ id, name, caption: "", purpose: "", holds: [], tier: "core", paths });
const link = (from, to) => ({ id: `${from}-${to}`, from, to, kind: "import", reason: "" });
const mapOf = (parts, links = []) => JSON.stringify({ version: 2, zones: [], parts, actors: [], links, laws: [] });
const parts = [part("math", "Math", "packages/math/", "packages/geometry/"), part("common", "Common", "packages/common/"), part("app", "App", "app/"), part("alone", "Alone", "alone/")];
const links = [link("math", "common"), link("app", "math"), link("common", "math")];
const scan = mapOf(parts, links);
/** A map drawn: its canvas, a plate a part, each with its button and its slot. */
const drawn = (kind, text = scan, project = "/z") => {
  const doc = parseMap(text);
  if (!doc.ok) throw new Error("the map does not read");
  const canvas = connect(new Live("div"));
  for (const { id } of doc.parts) {
    const [plate, press, slot] = [new Live("div"), new Live("button"), new Live("div")];
    plate.className = "plate";
    plate.dataset.id = id;
    press.className = "btn plate-open";
    slot.className = "plate-chips";
    plate.append(press, slot);
    canvas.append(plate);
  }
  return firstSurface(kind, project, text, doc, canvas);
};
const session = (id, state, path, extra = {}) => ({
  id, state, name: `session ${id}`, cwd: "/z", project: "/z", asker: null, agents: [], turns: [], last_step: null, capabilities: { agent: "claude" }, unseen: false, identity: { name: null, issue: null },
  last_touch: path === null ? null : { path: `/z/${path}`, changed: false, at: 1 }, ...extra,
});
// The latest turn changed `paths`, the first of them last.
const changing = (...paths) => ({ last_touch: { path: `/z/${paths[0]}`, changed: true, at: 1 }, turns: [{ started_at: Date.now() - 1000, ended_at: null, prompt: "", id: null, message: null, checks: [], listed: [], files: { files: paths.map((path) => ({ root: "/z", path, from: null, added: 1, removed: 0, agent: null })), merged: 0 } }] });
const commit = (sha, subject) => ({ sha, subject, at: 1_766_400_000, lines: 8, pr: null, url: `https://github.com/example/app/commit/${sha}`, files: [] });
const weekOf = (byPart) => /** @type {any} */ ({ areas_changed: 1, session_parts_changed: 0, commits_co_written: 0, start: null, parts: Object.fromEntries(Object.entries(byPart).map(([id, commits]) => [id, { lines: 8, commits }])) });
const settle = () => new Promise((done) => setTimeout(done, 5));
const show = async (surface) => {
  showSurface(surface);
  await settle();
};
// The sessions as the page's update brings them.
const update = async (...sessions) => {
  live = sessions;
  await refreshAgents();
};
const sheet = () => get("map-sheet");
const panel = () => sheet().querySelector(".free-part");
const words = (node) => node.textContent.replace(/\s+/g, " ").trim();
// What the panel says: its sections by heading, each with its rows' words.
const sections = () => Object.fromEntries((panel()?.querySelectorAll(".here-section") ?? []).map((node) => {
  const commits = node.querySelectorAll("a").map(words);
  return [node.querySelector(".here-heading").textContent, [...node.querySelectorAll(".here-line").map(words), ...commits]];
}));

beforeEach(async () => {
  closeFreePart();
  live = [];
  facts = { files: { math: 33, common: 1, app: 5, alone: 2 }, week: null };
  /** @type {any} */ (document).activeElement = null;
  // Another project's map drops the answers the test before got.
  await show(drawn("scan", scan, "/elsewhere"));
  await show(null);
});

test("a press on a free map's part says who is there, its week and, with nobody there, what it connects to", async () => {
  const [week, agents] = [weekOf({ math: [commit("a1", "Round the corners")] }), [session("a", "running", "packages/math/x.ts", changing("packages/math/x.ts", "app/main.ts")), session("b", "needs_you", "packages/math/y.ts")]];
  const here = ["session b Needs you", "session a Editing packages/math/x.ts"];
  for (const [when, id, given, sessions, name, where, expected] of /** @type {any[]} */ ([
    ["agents and commits", "math", week, agents, "Math", "packages/math/, packages/geometry/ · 33 files", { "Here now": here, "This week": ["Round the corners"] }],
    ["one that waits for its usage limit", "math", null, [session("a", "running", "packages/math/x.ts", { transcript: { limit_wait: true } })], "Math", "packages/math/, packages/geometry/ · 33 files", { "Here now": ["session a Waiting for the limit to reset"] }],
    ["agents and no commits", "math", null, agents, "Math", "packages/math/, packages/geometry/ · 33 files", { "Here now": here }],
    ["nobody, with commits", "math", week, [], "Math", "packages/math/, packages/geometry/ · 33 files", { "This week": ["Round the corners"], "Connected to": ["Uses Common", "Used by Common, App"] }],
    ["nobody and no commits", "common", week, [], "Common", "packages/common/ · 1 file", { "Connected to": ["Uses Math", "Used by Math"] }],
    ["none of them", "alone", week, [], "Alone", "alone/ · 2 files", {}],
  ])) {
    facts.week = given;
    await show(drawn("scan"));
    await update(...sessions);
    openFreePart(id);
    assert.equal(freePart(), id, when);
    assert.equal(panel()?.querySelector(".sheet-name").textContent, name, when);
    assert.equal(words(panel().querySelector(".here-where")), where, when);
    assert.deepEqual(sections(), expected, when);
    const buttons = panel().querySelectorAll("button").map((button) => button.getAttribute("aria-label") ?? button.textContent);
    assert.deepEqual(buttons, ["Close"], `${when}: nothing to run, no cost and no model`);
    closeFreePart();
    assert.equal(sheet().childElementCount, 0, when);
  }
});

test("a subagent is named with its session, whose logo and colour it carries", async () => {
  await show(drawn("scan"));
  const agent = { id: "w1", parent: { kind: "session" }, kind: "worker", name: "Read the tests", asked: null, agent_type: null, status: "running", started_at: Date.now(), ended_at: null, turn: 0, last_touch: { path: "/z/app/x.ts", changed: false, at: 1 } };
  await update(session("a", "running", "packages/math/x.ts", { capabilities: { agent: "codex" }, agents: [agent] }));
  openFreePart("app");
  assert.deepEqual(sections()["Here now"], ["Read the tests in session a Reading"]);
  const row = panel().querySelector(".here-agent");
  assert.equal(row.querySelector(".logo").dataset.logo, "codex");
  assert.match(row.getAttribute("style"), /--disc: var\(--agent-codex\)/);
});

test("an open panel follows its agents and its week, the focus and the scroll where they were", async () => {
  facts.week = weekOf({ math: [commit("a1", "Round the corners")] });
  await show(drawn("scan"));
  openFreePart("math");
  const [side, kept] = [get("map-side"), panel()];
  const commitLink = kept.querySelector("a");
  commitLink.focus();
  side.scrollTop = 40;
  const at = "packages/math/x.ts";
  for (const [when, sessions, here] of /** @type {any[]} */ ([
    ["one arrives", [session("a", "running", at)], ["session a Reading"]],
    ["it edits", [session("a", "running", at, changing(at))], [`session a Editing ${at}`]],
    ["another arrives, asking", [session("a", "running", at, changing(at)), session("b", "needs_you", at)], ["session b Needs you", `session a Editing ${at}`]],
    ["one is renamed", [session("a", "running", at, changing(at)), session("b", "needs_you", at, { name: "Round corners" })], ["Round corners Needs you", `session a Editing ${at}`]],
    ["one finishes", [session("b", "your_turn", at, { unseen: true })], ["session b Finished"]],
    ["the last one leaves", [], undefined],
  ])) {
    await update(...sessions);
    refreshHereNow();
    assert.deepEqual(sections()["Here now"], here, when);
    assert.equal(sections()["Connected to"] === undefined, !!here, when);
    assert.equal(panel(), kept, `${when}: the same panel`);
    assert.equal(document.activeElement, commitLink, `${when}: the focus stays`);
    assert.equal(side.scrollTop, 40, `${when}: the scroll stays`);
  }
  // The commit in focus drops out of the week: the focus stays in the panel, on its close button.
  facts.week = weekOf({ math: [commit("a2", "Fix the arcs")] });
  refreshHereNow();
  assert.deepEqual(sections()["This week"], ["Fix the arcs"]);
  assert.equal(document.activeElement, panel().querySelector(".sheet-close"));
});

test("the panel goes with its part or its map, and the focus in it goes to the map in its place", async () => {
  const merged = mapOf([part("common", "Common", "packages/common/", "packages/math/"), part("app", "App", "app/")]);
  for (const [when, next, stays] of /** @type {any[]} */ ([
    ["the map drawn again with the part", () => drawn("scan"), true],
    ["its part merged, split or gone at a rescan", () => drawn("scan", merged), false],
    ["the draft of the same parts", () => drawn("draft"), false],
    ["the live map of the same parts", () => drawn("live"), false],
    ["another project's free map", () => drawn("scan", scan, "/other"), false],
    ["no map", () => null, false],
  ])) {
    await show(drawn("scan"));
    openFreePart("math");
    const closer = panel().querySelector(".sheet-close");
    closer.focus();
    const surface = next();
    await show(surface);
    assert.equal(freePart(), stays ? "math" : null, when);
    assert.equal(!!panel(), stays, when);
    if (stays) assert.equal(document.activeElement, closer, when);
    else if (surface) assert.equal(document.activeElement, surface.canvas, when);
    assert.deepEqual(surface?.canvas.querySelectorAll(".plate").filter((plate) => plate.classList.contains("open")).map((plate) => plate.dataset.id) ?? [], stays ? ["math"] : [], `${when}: the plate marked open`);
    closeFreePart();
    await show(null);
  }
});

test("a panel opened on a part and closed gives the focus back to that part, and a live map's sheet in its place is left alone", async () => {
  const surface = drawn("scan");
  await show(surface);
  const press = (id) => /** @type {any} */ (surface.canvas).querySelectorAll(".plate").find((/** @type {any} */ plate) => plate.dataset.id === id).querySelector(".plate-open");
  press("math").focus();
  openFreePart("math");
  // From the panel to another part, whose panel replaces it: one panel, and the way back is to the part pressed last.
  press("app").focus();
  openFreePart("app");
  assert.equal(sheet().childElementCount, 1);
  const closer = panel().querySelector(".sheet-close");
  closer.focus();
  closer.click();
  assert.equal(document.activeElement, press("app"));
  assert.equal(surface.canvas.querySelectorAll(".open").length, 0);
  const live = new Live("div");
  live.className = "sheet";
  sheet().append(live);
  await show(drawn("live"));
  assert.equal(sheet().childNodes[0], live);
  live.remove();
});

test("Here now on the live map's sheet follows the agents in place, and is empty with nobody there", async () => {
  await show(drawn("live"));
  const slot = hereSlot("math");
  const said = () => [...slot.querySelectorAll(".here-line")].map(words);
  sheet().append(slot);
  assert.equal(slot.childElementCount, 0);
  await update(session("a", "running", "packages/math/x.ts"));
  assert.deepEqual(said(), ["session a Reading"]);
  const row = slot.querySelector(".here-agent");
  await update(session("a", "needs_you", "packages/math/x.ts"), session("b", "running", "app/x.ts"));
  assert.deepEqual(said(), ["session a Needs you"]);
  assert.equal(slot.querySelector(".here-agent"), row);
  await update();
  assert.equal(slot.childElementCount, 0);
  slot.remove();
});
