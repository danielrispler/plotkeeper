// The agents on whichever map shows (spec #1556, ticket #1562): the free map, the draft and the live map are each a surface (`map-surface.ts`),
// and `map-agents.ts` places the sessions on it, asks `map_place` only for what it has no answer to, and says when an agent's place, look
// or files change. The surfaces are built by hand on the tests' small DOM (`dom.mjs`); the maps' own draws are the snap fixtures'.
import { beforeEach, test } from "node:test";
import assert from "node:assert/strict";
import { connect, fakeDocument, Live, tauri } from "./dom.mjs";

const els = new Map();
const get = (id) => {
  if (!els.has(id)) els.set(id, connect(Object.assign(new Live("div"), { hidden: false })));
  return els.get(id);
};
const body = { classList: { contains: () => true, add() {}, remove() {}, toggle() {} } };
globalThis.document = fakeDocument({ getElementById: get, body, createElementNS: (_ns, tag) => new Live(tag) }, Live);
globalThis.matchMedia = /** @type {any} */ (() => ({ matches: false }));

/** @type {[string, any][]} */
const calls = [];
// `map_place` as the server answers it: each path under a part's folder is that part's; a map with
// `refused` in it fails, as one the server cannot read.
/** @type {((map: string) => Promise<void> | void)} */
let before = () => {};
const answer = async (command, args) => {
  if (command !== "map_place") return null;
  await before(args.map);
  if (args.map.includes("refused")) throw new Error("the map does not parse");
  const parts = JSON.parse(args.map).parts;
  return Object.fromEntries(Object.entries(args.groups).map(([key, [path]]) => [key, parts.filter((part) => part.paths.some((at) => path.startsWith(at))).map((part) => part.id).slice(-1)]));
};
tauri(calls, answer);
Object.assign(/** @type {any} */ (globalThis.window), { addEventListener() {} });

const { firstSurface, showSurface } = await import("../../dist/map-surface.js");
const { parseMap } = await import("../../dist/map-model.js");
const { agentsHere, onAgents, refreshAgents, startMapAgents } = await import("../../dist/map-agents.js");

/** @type {any[]} */
let live = [];
let told = 0;
startMapAgents({ sessions: () => live, select() {}, briefOpen: () => false, name: (s) => s.name, line: () => null, placed() {} });
onAgents(() => told++);

const part = (id, ...paths) => ({ id, name: id, caption: "", purpose: "", holds: [], tier: "core", paths });
const mapOf = (parts, extra = {}) => JSON.stringify({ version: 2, zones: [], parts, actors: [], links: [], laws: [], ...extra });
const scan = mapOf([part("core", "core/"), part("ui", "ui/")]);
/** A map drawn: its canvas, a plate a part, each with its slot. */
const drawn = (kind, text, project = "/z", extra = {}) => {
  const doc = parseMap(text);
  if (!doc.ok) throw new Error("the map does not read");
  const canvas = connect(new Live("div"));
  for (const { id } of doc.parts) {
    const [plate, slot] = [new Live("div"), new Live("div")];
    plate.className = "plate";
    plate.dataset.id = id;
    slot.className = "plate-chips";
    plate.append(slot);
    canvas.append(plate);
  }
  return { ...firstSurface(kind, project, text, doc, canvas), ...extra };
};
const session = (id, state, path, extra = {}) => ({
  id, state, name: `session ${id}`, cwd: "/z", project: "/z", asker: null, agents: [], turns: [], last_step: null, capabilities: {}, unseen: false,
  last_touch: path === null ? null : { path: `/z/${path}`, changed: false, at: 1 }, ...extra,
});
const settle = () => new Promise((done) => setTimeout(done, 5));
const show = async (surface) => {
  showSurface(surface);
  await settle();
};
const update = async (...sessions) => {
  live = sessions;
  await refreshAgents();
};
const badges = (surface) => Object.fromEntries(surface.canvas.querySelectorAll(".plate").flatMap((plate) => {
  const badge = plate.querySelector(".session-badge");
  return badge ? [[plate.dataset.id, badge.textContent]] : [];
}));
const asks = () => calls.filter(([command]) => command === "map_place").map(([, args]) => args);

beforeEach(async () => {
  before = () => {};
  live = [];
  // Another project's map drops the answers the test before got.
  await show(drawn("scan", scan, "/elsewhere"));
  await show(null);
  calls.length = 0;
  told = 0;
});

test("on the free map a session's first read puts a badge on its part, placed by the map on screen, with nothing pressed or run", async () => {
  const surface = drawn("scan", scan);
  await show(surface);
  await update(session("a", "running", null));
  assert.deepEqual(badges(surface), {});
  await update(session("a", "running", "core/x.rs"));
  assert.deepEqual(badges(surface), { core: "1" });
  assert.deepEqual(agentsHere(["core"]).map((one) => [one.key, one.look, one.files]), [["a", "reading", []]]);
  assert.deepEqual(calls, [["map_place", { project: "/z", map: scan, groups: { "core/x.rs": ["core/x.rs"] } }]], "the one call the page made");
});

test("the badges go from the free map to the draft and into the live map, by the path that placed each agent", async () => {
  await show(drawn("scan", scan));
  await update(session("a", "running", "core/x.rs"), session("b", "running", "ui/w.ts"));
  // The same parts, with the texts of a landed group: nothing to ask again.
  const draft = drawn("draft", mapOf([{ ...part("core", "core/"), caption: "The rules" }, part("ui", "ui/")]));
  await show(draft);
  assert.deepEqual(badges(draft), { core: "1", ui: "1" });
  assert.equal(asks().length, 1, "the draft's words alone ask nothing");
  // A part moved to another id, and one merged into it.
  const map = drawn("live", mapOf([part("engine", "core/", "ui/")]));
  await show(map);
  assert.deepEqual(badges(map), { engine: "2" });
  // Split in two, with b's next file one no part owns: each is on the part that has the path that placed it.
  live = [live[0], session("b", "running", "stray.txt")];
  const split = drawn("live", mapOf([part("rules", "core/"), part("page", "ui/")]));
  await show(split);
  assert.deepEqual(badges(split), { rules: "1", page: "1" });
});

test("map_place is asked only for the paths it has not answered for this map's parts", async () => {
  await show(drawn("scan", scan));
  await update(session("a", "running", "core/x.rs"));
  await update(session("a", "running", "core/x.rs"), session("b", "running", "ui/w.ts"));
  await update(session("a", "running", "core/x.rs"), session("b", "your_turn", "ui/w.ts"));
  assert.deepEqual(asks().map((args) => Object.keys(args.groups)), [["core/x.rs"], ["ui/w.ts"]]);
});

test("a map whose text map_place refuses places nobody new and keeps who stands, and is asked again at the next update", async () => {
  await show(drawn("scan", scan));
  await update(session("a", "running", "core/x.rs"));
  const draft = drawn("draft", mapOf([part("core", "core/", "lib/"), part("ui", "ui/")], { refused: true }));
  live.push(session("b", "running", "ui/w.ts"));
  await show(draft);
  assert.deepEqual(badges(draft), { core: "1" }, "a stays where it stood, b waits");
  assert.equal(asks().every((args) => args.map), true, "never asked without the text, which would answer for the project's own map");
  const whole = drawn("draft", mapOf([part("core", "core/", "lib/"), part("ui", "ui/")]));
  await show(whole);
  assert.deepEqual(badges(whole), { core: "1", ui: "1" });
});

test("a late answer for a map that no longer shows places nobody", async () => {
  /** @type {() => void} */
  let release = () => {};
  const first = drawn("scan", scan);
  before = (map) => (map === scan ? new Promise((done) => (release = () => done())) : undefined);
  showSurface(first);
  live = [session("a", "running", "core/x.rs")];
  void refreshAgents();
  await settle();
  const other = drawn("scan", mapOf([part("core", "lib/"), part("ui", "ui/")]), "/other");
  await show(other);
  release();
  await settle();
  assert.deepEqual([badges(first), badges(other), agentsHere(["core"])], [{}, {}, []]);
  // Another map of the same project, whose core no longer has the file: the late answer does not put it there.
  before = () => {};
  live = [];
  await show(null);
  before = (map) => (map === scan ? new Promise((done) => (release = () => done())) : undefined);
  live = [session("a", "running", "core/y.rs")];
  showSurface(drawn("scan", scan));
  await settle();
  const next = drawn("draft", mapOf([part("core", "lib/"), part("ui", "core/")]));
  await show(next);
  release();
  await settle();
  assert.deepEqual(badges(next), { ui: "1" });
});

test("the agents' hook tells of a new place, look or file, and of nothing else", async () => {
  await show(drawn("scan", scan));
  const file = (path) => ({ root: "/z", path, from: null, added: 1, removed: 0, agent: null });
  const turns = (...paths) => [{ started_at: Date.now(), ended_at: null, files: { files: paths.map(file), merged: 0 } }];
  const edits = (path, ...changed) => session("a", "running", path, { last_touch: { path: `/z/${path}`, changed: true, at: 1 }, turns: turns(...changed) });
  /** @type {{ name: string, sessions: any[], fires: number }[]} */
  const steps = [
    { name: "an agent arrives", sessions: [session("a", "running", "core/x.rs")], fires: 1 },
    { name: "the same again", sessions: [session("a", "running", "core/x.rs")], fires: 0 },
    { name: "a step, a name and another file read in the part", sessions: [session("a", "running", "core/y.rs", { name: "Renamed", last_step: { tool: "Read", detail: "/z/core/y.rs" } })], fires: 0 },
    { name: "a session on no part joins", sessions: [session("a", "running", "core/y.rs"), session("b", "running", null)], fires: 0 },
    { name: "it edits", sessions: [edits("core/x.rs", "core/x.rs")], fires: 1 },
    { name: "a second file", sessions: [edits("core/y.rs", "core/x.rs", "core/y.rs")], fires: 1 },
    { name: "it moves", sessions: [edits("ui/w.ts", "core/x.rs", "core/y.rs", "ui/w.ts")], fires: 1 },
    { name: "it needs you", sessions: [{ ...edits("ui/w.ts", "core/x.rs", "core/y.rs", "ui/w.ts"), state: "needs_you" }], fires: 1 },
    { name: "it leaves", sessions: [], fires: 1 },
  ];
  for (const { name, sessions, fires } of steps) {
    told = 0;
    await update(...sessions);
    assert.equal(told, fires, name);
  }
  // A redraw of the same map, and one with the same parts, tell the surface's hook alone.
  await update(session("a", "running", "core/x.rs"));
  told = 0;
  await show(drawn("scan", scan));
  await show(drawn("draft", scan));
  assert.equal(told, 0);
});

test("an agent whose file no part owns is on no part; one that needs you is counted beside the free map", async () => {
  const surface = drawn("scan", scan);
  await show(surface);
  await update(session("a", "needs_you", "README.md"), session("b", "running", "README.md"));
  assert.deepEqual(badges(surface), {});
  assert.equal(get("map-not-placed").textContent, "1 needs you \u00B7 not on the map");
  await update(session("a", "needs_you", "ui/w.ts"));
  assert.equal(get("map-not-placed").textContent, "");
  assert.deepEqual(badges(surface), { ui: "1" });
});

test("no agent shows where the map does not show now, and all are back when it does", async () => {
  const text = scan;
  await show(drawn("live", text));
  await update(session("a", "running", "core/x.rs"), session("b", "needs_you", "README.md"));
  const then = drawn("live", text, "/z", { now: false });
  await show(then);
  assert.deepEqual([badges(then), agentsHere(["core"]), get("map-not-placed").textContent], [{}, [], ""]);
  const back = drawn("live", text);
  await show(back);
  assert.deepEqual([badges(back), agentsHere(["core"]).length], [{ core: "1" }, 1]);
});
