// A closed zone's marks (spec #834, ticket #843): the mist, one session badge or the spotlit session's chip, the footprint brackets, the
// broken-law dot and rim, a story turn's light and pre-flight's frame roll up from its parts; opening the zone moves each to the parts and
// the frame carries none, folding it brings them back. Drawn whole on the tests' small DOM (`dom.mjs`).
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument, tauri } from "./dom.mjs";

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

const part = (id, zone) => ({ id, name: id, caption: "", purpose: "", holds: [], tier: "core", paths: [], ...(zone ? { zone } : {}) });
// srv holds server and install, win holds sheet and hook; page stands alone.
const source = JSON.stringify({
  version: 2,
  zones: [
    { id: "srv", name: "Server crate", caption: "The Rust server", purpose: "Serves the page." },
    { id: "win", name: "Window", caption: "The page", purpose: "Draws the map." },
  ],
  parts: [part("server", "srv"), part("install", "srv"), part("sheet", "win"), part("hook", "win"), part("page")],
  actors: [],
  links: [],
  laws: [],
});
const now = Date.now();
const file = (path) => ({ root: "/z", path, from: null, added: 1, removed: 0, agent: null });
const turn = (paths) => ({ started_at: now - 1000, ended_at: now - 500, prompt: "", id: null, message: null, checks: [], listed: [], files: { files: paths.map(file), merged: 0 } });
const session = (id, state, paths) => /** @type {any} */ ({
  id, state, name: `session ${id}`, cwd: "/z", project: "/z", asker: null, agents: [], turns: [turn(paths)], last_step: null,
  capabilities: { turn_trees: true }, identity: { name: `identity ${id}` }, unseen: false,
});
// The file a session last read, which is where it stands (#1562).
const touching = (path) => ({ last_touch: { path: `/z/${path}`, changed: false, at: now } });
// Two sessions on the zones' parts: `a` (running) on server and page, `b` (needs you) on server and sheet, `c` (running) on hook only.
const sessions = [session("a", "running", ["s/server.rs", "p/page.ts"]), session("b", "needs_you", ["s/server.rs", "w/sheet.ts"])];
const placement = { "s/server.rs": ["server"], "p/page.ts": ["page"], "w/sheet.ts": ["sheet"], "w/hook.ts": ["hook"], "s/install.rs": ["install"] };

/** @type {any} */
let shown;
const states = (user, extra = {}) => ({
  project: "/z", status: "loaded", source, from: "default-branch", pending: null, problems: [], reference: null, commit: null, note: null,
  user: { tiers: {}, positions: { srv: [500, 200], win: [1200, 200], page: [500, 600] }, ...user },
  fog: {}, ci: null, ready: [], ratify: [], runs: { paused: null, runs: [] }, stale: {}, stale_why: {}, catch_ups: {}, ...extra,
});
const press = (button) => button.listeners.click({ stopPropagation() {}, detail: 1 });
const { startMap, openMap } = await import("../../dist/map.js");
await import("../../dist/map-pre-flight.js");
const { startMapAgents, hoverAgents, lightTurn, paint, spotlitParts } = await import("../../dist/map-agents.js");
let liveSessions = sessions;
const placed = placement;
tauri([], () => null);
/** @type {any} */ (globalThis.window).__TAURI__.event = { listen: async () => () => {} };
const page = /** @type {any} */ (globalThis.window);
Object.assign(page, { addEventListener() {} });
startMap({ selectedProject: () => null, removeProject() {}, shown() {}, select() {}, history() {} });
startMapAgents({ sessions: () => liveSessions, select() {}, briefOpen: () => false, name: (s) => s.name, line: () => "editing", placed() {} });

// Draws the map with the state, and settles the placement; gives the canvas.
async function show(user, extra, sessionsNow = sessions) {
  liveSessions = sessionsNow;
  shown = states(user, extra);
  tauri([], (command) => (command === "map_state" ? shown : command === "map_place" ? placed : null));
  page.__TAURI__.event = { listen: async () => () => {} };
  openMap("/z");
  await settle();
  return get("map-body").querySelector(".map-canvas") ?? get("map-body");
}
const settle = () => new Promise((done) => setTimeout(done, 30));
const canvas = () => get("map-body");
const zonePlate = (id) => canvas().querySelectorAll(".plate.zone").find((p) => p.getAttribute("data-id") === id);
const plate = (id) => canvas().querySelectorAll(".plate").find((p) => p.getAttribute("data-id") === id);
const frame = (id) => canvas().querySelectorAll(".zone-frame").find((p) => p.getAttribute("data-id") === id);
const classes = (node) => (node?.className ?? "").split(/\s+/);
const toggle = (node) => node.querySelector(".zone-toggle");
// Opens srv, then folds it, with the marks read at each step.
async function cycle(read) {
  const closed = read();
  press(toggle(zonePlate("srv")));
  await settle();
  const open = read();
  press(toggle(frame("srv")));
  await settle();
  return { closed, open, folded: read() };
}

test("the mist rolls up to a closed zone and follows the next part to read when its zone opens", async (t) => {
  const rows = [
    { name: "opening a different zone keeps the strong mist where it is", fog: { server: "thin", sheet: "thick", hook: "thin" }, part: "sheet",
      closed: [["fog-thin", "fog-thick,fog-next"], "", ""], open: [["frame", "fog-thick,fog-next"], "fog-thin", ""] },
    { name: "opening the next part's zone gives it the strong mist", fog: { server: "thick", sheet: "thick", hook: "thin" }, part: "server",
      closed: [["fog-thick,fog-next", "fog-thick"], "", ""], open: [["frame", "fog-thick"], "fog-thick,fog-next", ""] },
  ];
  for (const { name, fog, part, closed, open } of rows) {
    await t.test(name, async () => {
      await show({}, { fog, next: { part, why: "a law, link or flow changed here" } });
      const mist = (node) => classes(node).filter((c) => c.startsWith("fog-")).join();
      const zones = () => ["srv", "win"].map((id) => (frame(id) ? "frame" : mist(zonePlate(id))));
      const marks = await cycle(() => [zones(), mist(plate("server")), mist(frame("srv"))]);
      assert.deepEqual(marks.closed, closed);
      assert.deepEqual(marks.open, open);
      assert.deepEqual(marks.folded, closed);
    });
  }
});

test("the broken-law dot and rim: a closed zone with a part whose law broke carries both; open, the part does and the frame does not", async () => {
  await show({}, { ci: { status: "broken", run_url: null, commit: null, earlier: false, parts: ["install"] } });
  const read = () => [classes(zonePlate("srv")).includes("broken"), Boolean(zonePlate("srv")?.querySelector(".law-broken")), classes(zonePlate("win")).includes("broken"), classes(plate("install")).includes("broken"), classes(frame("srv")).includes("broken")];
  const marks = await cycle(read);
  assert.deepEqual(marks.closed, [true, true, false, false, false]);
  assert.deepEqual(marks.open, [false, false, false, true, false]);
  assert.deepEqual(marks.folded, marks.closed);
});

test("pre-flight's dashed frame and word: a closed zone holding a predicted or picked part carries them, and the part once it is open", async () => {
  await show({}, { pre_flight: { issue: 1, title: "t", parts: ["hook"], predicted: false, at: 1 } });
  const read = () => [classes(zonePlate("win")).includes("predicted"), zonePlate("win")?.querySelector(".plate-predicted")?.textContent ?? null, classes(zonePlate("srv")).includes("predicted")];
  const closed = read();
  assert.deepEqual(closed, [true, "picked", false]);
  press(toggle(zonePlate("win")));
  await settle();
  assert.deepEqual([frame("win") !== undefined, classes(frame("win")).includes("predicted"), classes(plate("hook")).includes("predicted"), classes(plate("sheet")).includes("predicted")], [true, false, true, false]);
  press(toggle(frame("win")));
  await settle();
  assert.deepEqual(read(), closed);
});

test("one session badge: the count of distinct sessions on any part, accented when one needs Daniel, on the closed zone only; Tab reaches it after the +/−", async () => {
  // a stands on server, b on install, c on hook.
  await show({}, {}, [sessions[0], { ...sessions[1], ...touching("s/install.rs") }, session("c", "running", ["w/hook.ts"])]);
  const badge = (node) => node?.querySelector(".session-badge");
  const read = () => [badge(zonePlate("srv"))?.textContent ?? null, classes(badge(zonePlate("srv"))).includes("needs-you"), badge(zonePlate("win"))?.textContent ?? null, badge(plate("server"))?.textContent ?? null, badge(frame("srv")) ?? null];
  const marks = await cycle(read);
  // One badge counting the two sessions on srv's parts; win holds c's hook. A session is on one part, however many its turn changed.
  assert.deepEqual(marks.closed, ["2", true, "1", null, null]);
  assert.deepEqual(marks.open, [null, false, "1", "1", null]);
  assert.deepEqual(marks.folded, marks.closed);
  const order = zonePlate("srv").querySelectorAll("button").map((b) => b.getAttribute("data-key") ?? (b.className.includes("session-badge") ? "badge" : ""));
  assert.deepEqual(order, ["zone srv", "zone-toggle srv", "badge", "resize srv"]);
  // Its press opens the list a part's badge opens, of the zone's sessions.
  press(badge(zonePlate("srv")));
  assert.deepEqual(get("map-badge-list").querySelectorAll(".session-pick").map((row) => row.dataset.session), ["b", "a"]);
});

test("the footprint brackets: a closed zone shows firm when any of its parts is in the spotlit session's latest turn, faint when it holds only older ones", async () => {
  const older = session("a", "running", ["s/server.rs"]);
  older.turns = [turn(["s/install.rs"]), turn(["w/sheet.ts"])];
  await show({}, {}, [older]);
  hoverAgents("a");
  const read = () => [classes(zonePlate("srv")).filter((c) => c.startsWith("foot-")).join(), classes(zonePlate("win")).filter((c) => c.startsWith("foot-")).join(), classes(frame("win")).filter((c) => c.startsWith("foot-")).join(), classes(plate("install")).filter((c) => c.startsWith("foot-")).join()];
  const marks = await cycle(read);
  assert.deepEqual(marks.closed, ["foot-faint", "foot-firm", "", ""]);
  assert.deepEqual(marks.open, ["", "foot-firm", "", "foot-faint"]);
  assert.deepEqual(marks.folded, marks.closed);
  hoverAgents(null);
});

test("the spotlight: a closed zone holding a part of the spotlit session's latest turn shows its chip in place of its badge, with its line when the home part is inside; other badges dim", async () => {
  await show({}, {}, [sessions[0], { ...sessions[1], ...touching("w/sheet.ts") }]);
  hoverAgents("a");
  await settle();
  const chip = (node) => node?.querySelector(".spot-chip") ?? null;
  const read = () => [Boolean(chip(zonePlate("srv"))), chip(zonePlate("srv"))?.querySelector(".spot-chip-line")?.textContent ?? null, zonePlate("srv")?.querySelector(".session-badge") ?? null, zonePlate("win")?.querySelector(".session-badge")?.className.includes("dim") ?? null, Boolean(chip(plate("server"))), chip(plate("server"))?.querySelector(".spot-chip-line")?.textContent ?? null, chip(plate("page"))?.querySelector(".spot-chip-line")?.textContent ?? null, Boolean(chip(frame("srv")))];
  const marks = await cycle(read);
  // a's latest turn is server (inside srv) and page; srv comes first in reading order, so its home part, server, holds the line. win's badge
  // needs Daniel (b) and is not dimmed.
  assert.deepEqual(marks.closed, [true, "editing", null, false, false, null, null, false]);
  assert.deepEqual(marks.open, [false, null, null, false, true, "editing", null, false]);
  assert.deepEqual(marks.folded, marks.closed);
  hoverAgents(null);
});

test("a story turn's light: a closed zone takes turn-lit when the turn lit any of its parts, and the part once open, never the frame", async () => {
  await show({});
  lightTurn(sessions[1].turns[0]);
  const read = () => [classes(zonePlate("srv")).includes("turn-lit"), classes(zonePlate("win")).includes("turn-lit"), classes(plate("server")).includes("turn-lit"), classes(frame("srv")).includes("turn-lit")];
  const marks = await cycle(read);
  assert.deepEqual(marks.closed, [true, true, false, false]);
  assert.deepEqual(marks.open, [false, true, true, false]);
  assert.deepEqual(marks.folded, marks.closed);
  lightTurn(null);
});

test("no law diamonds, staleness band or tier on a closed zone", async () => {
  await show({}, { stale: { server: 2 }, stale_why: { server: "x" } });
  const plateNode = zonePlate("srv");
  assert.equal(classes(plateNode).some((c) => c.startsWith("tier-") || c.startsWith("stale")), false);
  assert.equal(plateNode.querySelector(".law-mark"), null);
});

// Spec #999: an orchestrator at Your turn, seen, whose first turn spawned two implementers (w1 on server, w2 on install) and whose wake-up turn
// edited sheet. A subagent is credited with its files as the server sends them.
const sub = (id, status = "running") => ({ id, parent: "session", kind: "worker", name: `worker ${id}`, status, started_at: now - 1000, turn: 0 });
const orchestrator = (status2 = "running") => {
  const credited = (path, agent) => ({ ...file(path), agent });
  const spawning = { ...turn([]), files: { files: [credited("s/server.rs", "w1"), credited("s/install.rs", "w2")], merged: 0 } };
  return { ...session("o", "your_turn", []), agents: [sub("w1"), sub("w2", status2)], turns: [spawning, turn(["w/sheet.ts"])] };
};

test("a badge's open list loses a subagent that finishes, with the list open and the map not redrawn", async () => {
  await show({}, {}, [orchestrator()]);
  const closedZone = zonePlate("srv");
  const badge = closedZone.querySelector(".session-badge");
  assert.equal(badge?.textContent, "1", "the seen Your-turn session is badged for its running subagents");
  assert.equal(classes(badge).includes("needs-you"), false);
  press(badge);
  const list = get("map-badge-list");
  const rows = () => list.querySelectorAll(".session-pick").map((row) => (row.dataset.session ? "session" : row.querySelector(".session-pick-name")?.textContent));
  assert.deepEqual(rows(), ["session", "worker w1", "worker w2"]);
  liveSessions = [orchestrator("completed")];
  paint();
  assert.deepEqual(rows(), ["session", "worker w1"]);
  assert.equal(list.matches(":popover-open"), true, "the list stays open");
  assert.equal(zonePlate("srv"), closedZone, "the plate was not redrawn");
  list.hidePopover();
});

test("the left panel's pan keeps the spotlit session's now parts clear, the spawning turn's included, until its subagents finish", async () => {
  await show({}, {}, [orchestrator()]);
  hoverAgents("o");
  assert.deepEqual(spotlitParts().sort(), ["install", "server", "sheet"]);
  liveSessions = [{ ...orchestrator(), agents: [sub("w1", "completed"), sub("w2", "completed")] }];
  assert.deepEqual(spotlitParts(), ["sheet"]);
  hoverAgents(null);
});
