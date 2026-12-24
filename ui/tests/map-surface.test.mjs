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
const { agentsHere, hoverAgents, isFound, onAgents, refreshAgents, startMapAgents } = await import("../../dist/map-agents.js");

/** @type {any[]} */
let live = [];
let told = 0;
let brief = false;
startMapAgents({ sessions: () => live, select() {}, briefOpen: () => brief, name: (s) => s.name, line: () => null, placed() {} });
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
    // Room for three avatars and a count at the map's own scale.
    plate.offsetWidth = 160;
    plate.dataset.id = id;
    slot.className = "plate-chips";
    const open = new Live("button");
    open.className = "plate-open";
    open.dataset.key = id;
    plate.append(open, slot);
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
// Who stands on each plate, from left to right as the keyboard goes: the count's words, then the avatars' agents.
const stands = (surface) => Object.fromEntries(surface.canvas.querySelectorAll(".plate").flatMap((plate) => {
  const on = plate.querySelectorAll("button[data-on-plate]").map((one) => one.dataset.agent ?? one.textContent);
  return on.length ? [[plate.dataset.id, on.join(" ")]] : [];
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

test("on the free map a session's first read puts its avatar on its part, placed by the map on screen, with nothing pressed or run", async () => {
  const surface = drawn("scan", scan);
  await show(surface);
  await update(session("a", "running", null));
  assert.deepEqual(stands(surface), {});
  await update(session("a", "running", "core/x.rs"));
  assert.deepEqual(stands(surface), { core: "a" });
  assert.deepEqual(agentsHere(["core"]).map((one) => [one.key, one.look, one.files]), [["a", "reading", []]]);
  assert.deepEqual(calls, [["map_place", { project: "/z", map: scan, groups: { "core/x.rs": ["core/x.rs"] } }]], "the one call the page made");
  // Its project, not its folder, puts a session on the project's map (spec #659).
  await update(session("a", "running", "core/x.rs", { cwd: "/elsewhere" }), session("b", "running", "core/x.rs", { project: "/elsewhere" }));
  assert.deepEqual(stands(surface), { core: "a" });
});

test("the avatars go from the free map to the draft and into the live map, by the path that placed each agent", async () => {
  await show(drawn("scan", scan));
  await update(session("a", "running", "core/x.rs"), session("b", "running", "ui/w.ts"));
  // The same parts, with the texts of a landed group: nothing to ask again.
  const draft = drawn("draft", mapOf([{ ...part("core", "core/"), caption: "The rules" }, part("ui", "ui/")]));
  await show(draft);
  assert.deepEqual(stands(draft), { core: "a", ui: "b" });
  assert.equal(asks().length, 1, "the draft's words alone ask nothing");
  // A part moved to another id, and one merged into it.
  const map = drawn("live", mapOf([part("engine", "core/", "ui/")]));
  await show(map);
  assert.deepEqual(stands(map), { engine: "b a" });
  // Split in two, with b's next file one no part owns: each is on the part that has the path that placed it.
  live = [live[0], session("b", "running", "stray.txt")];
  const split = drawn("live", mapOf([part("rules", "core/"), part("page", "ui/")]));
  await show(split);
  assert.deepEqual(stands(split), { rules: "a", page: "b" });
});

test("map_place is asked only for the paths it has not answered for this map's parts", async () => {
  await show(drawn("scan", scan));
  await update(session("a", "running", "core/x.rs"));
  await update(session("a", "running", "core/x.rs"), session("b", "running", "ui/w.ts"));
  await update(session("a", "running", "core/x.rs"), session("b", "your_turn", "ui/w.ts"));
  assert.deepEqual(asks().map((args) => Object.keys(args.groups)), [["core/x.rs"], ["ui/w.ts"]]);
});

test("a path on its way is not asked again, an update beside it draws at once, and an answer keeps only the paths still asked about", async () => {
  const { currentPlacement } = await import("../../dist/map-agents.js");
  /** @type {(() => void)[]} */
  const releases = [];
  const surface = drawn("scan", scan);
  await show(surface);
  await update(session("a", "running", "core/x.rs"));
  before = () => new Promise((done) => releases.push(() => done()));
  const next = async (/** @type {any[]} */ ...sessions) => {
    void update(...sessions);
    await settle();
  };
  await next(session("a", "running", "ui/w.ts"));
  await next(session("a", "needs_you", "ui/w.ts"), session("b", "running", "ui/v.ts"));
  assert.deepEqual(asks().map((args) => Object.keys(args.groups)), [["core/x.rs"], ["ui/w.ts"], ["ui/v.ts"]]);
  assert.deepEqual([stands(surface), agentsHere(["core"]).map((one) => one.look)], [{ core: "a" }, ["needs-you"]], "a asks where it stands");
  // The answers come in the other order.
  releases[1]?.();
  await settle();
  assert.deepEqual(stands(surface), { core: "a", ui: "b" });
  releases[0]?.();
  await settle();
  assert.deepEqual(stands(surface), { ui: "a b" });
  before = () => {};
  await update(session("a", "running", "ui/w.ts"), session("b", "running", "ui/u.ts"));
  await update(session("a", "running", "ui/w.ts"), session("b", "running", "ui/t.ts"));
  assert.deepEqual(Object.keys(currentPlacement()).sort(), ["ui/t.ts", "ui/u.ts", "ui/w.ts"], "the last one and the one that placed b, not every file read");
});

test("an answer for another map's new paths, back before the one for all the others, takes nobody off the map", async () => {
  await show(drawn("scan", scan));
  await update(session("a", "running", "core/x.rs"));
  /** @type {{ answer: () => void, fail: () => void }[]} */
  const held = [];
  before = () => new Promise((done, fail) => held.push({ answer: () => done(), fail: () => fail(new Error("no answer")) }));
  const next = drawn("draft", mapOf([part("core", "core/", "lib/"), part("ui", "ui/")]));
  await show(next);
  live = [session("a", "needs_you", "core/x.rs"), session("b", "running", "ui/w.ts")];
  void refreshAgents();
  await settle();
  assert.deepEqual(asks().slice(1).map((args) => Object.keys(args.groups)), [["core/x.rs"], ["ui/w.ts"]]);
  held[1]?.answer();
  await settle();
  assert.deepEqual([stands(next), get("map-not-placed").textContent], [{ core: "a", ui: "b" }, ""]);
  // The first one fails: its paths are asked about again with the next update, and only those.
  held[0]?.fail();
  await settle();
  before = () => {};
  await refreshAgents();
  await refreshAgents();
  assert.deepEqual(asks().slice(3).map((args) => Object.keys(args.groups)), [["core/x.rs"]]);
  assert.deepEqual(stands(next), { core: "a", ui: "b" });
});

test("a map swapped away and back while its paths are on their way asks them anew, and either answer places them", async () => {
  /** @type {(() => void)[]} */
  const releases = [];
  before = () => new Promise((done) => releases.push(() => done()));
  live = [session("a", "running", "core/x.rs")];
  await show(drawn("scan", scan));
  await show(drawn("draft", mapOf([part("core", "lib/"), part("ui", "core/")])));
  const back = drawn("scan", scan);
  await show(back);
  assert.deepEqual([asks().length, stands(back)], [3, {}]);
  releases[1]?.();
  await settle();
  assert.deepEqual(stands(back), {}, "the other map's answer");
  releases[0]?.();
  await settle();
  assert.deepEqual(stands(back), { core: "a" });
});

test("a session that needs you, whose file could not be asked about, is counted beside the map until an answer places it", async () => {
  const refused = drawn("draft", mapOf([part("core", "core/"), part("ui", "ui/")], { refused: true }));
  const line = () => get("map-not-placed").textContent;
  /** @type {() => void} */
  let release = () => {};
  before = () => new Promise((done) => (release = () => done()));
  await show(refused);
  live = [session("a", "needs_you", "ui/w.ts")];
  void refreshAgents();
  await settle();
  assert.equal(line(), "", "not answered yet");
  release();
  await settle();
  assert.equal(line(), "1 needs you \u00B7 not on the map", "asked, and failed");
  void refreshAgents();
  await settle();
  assert.deepEqual([asks().length, line()], [2, "1 needs you \u00B7 not on the map"], "while it is asked again");
  release();
  await settle();
  before = () => {};
  const whole = drawn("draft", mapOf([part("core", "core/"), part("ui", "ui/")]));
  await show(whole);
  assert.deepEqual([stands(whole), line()], [{ ui: "a" }, ""]);
  // A path that failed and was answered later has not failed: asked about again, once nobody had it, its session is not counted meanwhile.
  before = () => Promise.reject(new Error("no answer"));
  await update(session("b", "needs_you", "core/y.rs"));
  assert.equal(line(), "1 needs you \u00B7 not on the map");
  before = () => {};
  await update(session("b", "needs_you", "core/y.rs"));
  assert.deepEqual([stands(whole), line()], [{ core: "b" }, ""]);
  await update(session("a", "running", "ui/z.ts"));
  before = () => new Promise((done) => (release = () => done()));
  live = [session("c", "needs_you", "core/y.rs")];
  void refreshAgents();
  await settle();
  assert.equal(line(), "", "not answered yet");
  release();
  await settle();
  assert.deepEqual([stands(whole), line()], [{ core: "c" }, ""]);
});

test("a map whose text map_place refuses places nobody new and keeps who stands, and is asked again at the next update", async () => {
  await show(drawn("scan", scan));
  await update(session("a", "running", "core/x.rs"));
  const draft = drawn("draft", mapOf([part("core", "core/", "lib/"), part("ui", "ui/")], { refused: true }));
  live.push(session("b", "running", "ui/w.ts"));
  await show(draft);
  assert.deepEqual(stands(draft), { core: "a" }, "a stays where it stood, b waits");
  assert.equal(asks().every((args) => args.map), true, "never asked without the text, which would answer for the project's own map");
  const whole = drawn("draft", mapOf([part("core", "core/", "lib/"), part("ui", "ui/")]));
  await show(whole);
  assert.deepEqual(stands(whole), { core: "a", ui: "b" });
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
  assert.deepEqual([stands(first), stands(other), agentsHere(["core"])], [{}, {}, []]);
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
  assert.deepEqual(stands(next), { ui: "a" });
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
  assert.deepEqual(stands(surface), {});
  assert.equal(get("map-not-placed").textContent, "1 needs you \u00B7 not on the map");
  await update(session("a", "needs_you", "ui/w.ts"));
  assert.equal(get("map-not-placed").textContent, "");
  assert.deepEqual(stands(surface), { ui: "a" });
});

test("no agent shows where the map does not show now, and all are back when it does", async () => {
  const text = scan;
  await show(drawn("live", text));
  await update(session("a", "running", "core/x.rs"), session("b", "needs_you", "README.md"));
  const then = drawn("live", text, "/z", { now: false });
  await show(then);
  assert.deepEqual([stands(then), agentsHere(["core"]), get("map-not-placed").textContent], [{}, [], ""]);
  const back = drawn("live", text);
  await show(back);
  assert.deepEqual([stands(back), agentsHere(["core"]).length], [{ core: "a" }, 1]);
});

// An agent's avatar is one button for as long as it is seated (#1563): whatever draws, the map or an update, it is the same node, named by who
// it is and what it does, and the keyboard's focus stays with it, or goes to the count it now waits in, or to its part's own button.
test("an avatar is the same button, with the focus, through a redraw, an update and a change of seat, and hands the focus on when it goes", async () => {
  const at = (id, state, path = "core/x.rs", extra = {}) => session(id, state, path, extra);
  const avatar = (surface, key) => surface.canvas.querySelectorAll(".avatar").find((one) => one.dataset.agent === key);
  const count = (surface) => surface.canvas.querySelector(".crew-count");
  const partButton = (surface, id) => [...surface.canvas.querySelectorAll(".plate-open")].find((one) => /** @type {any} */ (one).dataset.key === id);
  const focus = () => globalThis.document.activeElement;
  const press = (node) => {
    node.focus();
    node.listeners.focus();
  };
  let surface = drawn("scan", scan);
  await show(surface);
  await update(at("a", "running"), at("b", "running"), at("c", "running"), at("d", "running"), at("e", "running"));
  assert.deepEqual(stands(surface), { core: "+2 c b a" });
  const [a, b, c] = ["a", "b", "c"].map((key) => avatar(surface, key));
  assert.deepEqual([a, count(surface)].map((one) => one.getAttribute("aria-label")), ["session a: reading", "2 more agents on this part"]);
  press(c);
  surface = drawn("scan", scan);
  await show(surface);
  assert.deepEqual([avatar(surface, "a") === a, avatar(surface, "c") === c, focus() === c], [true, true, true], "a redraw");
  await update(at("a", "running"), at("b", "running"), at("c", "needs_you"), at("d", "running"), at("e", "running"));
  assert.deepEqual([focus() === c, c.getAttribute("aria-label")], [true, "session c: needs you"], "an update");
  await update(at("a", "running"), at("c", "needs_you"), at("e", "running"));
  assert.deepEqual([stands(surface), focus() === c], [{ core: "c e a" }, true]);
  await update(at("a", "running"), at("c", "needs_you"));
  assert.deepEqual([stands(surface), focus() === c, b.isConnected], [{ core: "c a" }, true, false], "a change of seat");
  await update(at("a", "running"), at("c", "running", "ui/w.ts"));
  assert.deepEqual([stands(surface), focus() === c], [{ core: "a", ui: "c" }, true], "another part");
  await update(at("a", "running"));
  assert.equal(focus() === partButton(surface, "ui"), true, "gone from the part it moved to: that part's button");
  await update(at("a", "running"), at("c", "running", "ui/w.ts"));
  // Two that need the user take the seats beside the count: c, which had one, waits.
  await update(at("a", "running", "ui/x.ts"), at("b", "running", "ui/x.ts"), at("c", "running", "ui/w.ts"));
  assert.deepEqual(stands(surface), { ui: "b a c" });
  press(avatar(surface, "b"));
  await update(at("a", "running", "ui/x.ts"), at("b", "running", "ui/x.ts"), at("c", "running", "ui/w.ts"), at("d", "needs_you", "ui/w.ts"));
  assert.deepEqual([stands(surface), focus() === count(surface)], [{ ui: "+1 d a c" }, true], "displaced into the count");
  await update(at("a", "running", "ui/x.ts"), at("c", "running", "ui/w.ts"));
  assert.equal(focus() === partButton(surface, "ui"), true, "with the count gone, the part's button");
});

// A press on another avatar, or on a session's row, takes the focus from the avatar pressed before: what the pointer has found since stays (#1565).
test("an avatar that loses the focus takes back only what was found from it", async () => {
  const surface = drawn("scan", scan);
  await show(surface);
  await update(session("a", "running", "core/x.rs"), session("b", "running", "ui/w.ts"));
  const [a, b] = ["a", "b"].map((key) => /** @type {any} */ ([...surface.canvas.querySelectorAll(".avatar")]).find((one) => one.dataset.agent === key));
  const blur = async () => {
    a.listeners.blur();
    await settle();
  };
  a.listeners.pointerenter();
  a.focus();
  a.listeners.focus();
  a.listeners.pointerleave();
  b.listeners.pointerenter();
  b.focus();
  await blur();
  assert.deepEqual([isFound("a"), isFound("b")], [false, true], "the pointer is on another");
  b.listeners.pointerleave();
  hoverAgents("a", a);
  await blur();
  assert.deepEqual([isFound("a"), isFound("b")], [false, false], "found from itself");
});

// A file pixel has the colour of the agent that changed its file last (spec #1556, "File pixels"), also once that agent has gone on to another.
test("a file's pixel keeps the colour of its last change until another agent changes the file later, or its agent no longer has it", async () => {
  const surface = drawn("scan", scan);
  await show(surface);
  const by = (/** @type {string} */ agent, /** @type {string} */ path, /** @type {number} */ at, /** @type {string[]} */ ...changed) => session(agent, "running", path, {
    capabilities: { agent }, last_touch: { path: `/z/${path}`, changed: true, at },
    turns: [{ started_at: Date.now(), ended_at: null, files: { files: changed.map((one) => ({ root: "/z", path: one, from: null, added: 1, removed: 0, agent: null })), merged: 0 } }],
  });
  const x = "core/x.rs";
  const claude = by("claude", "ui/w.ts", 1, x);
  /** @type {{ name: string, sessions: any[], during?: boolean, want: string | null }[]} */
  const steps = [
    { name: "Codex changes it after Claude Code did", sessions: [claude, by("codex", x, 9, x)], want: "codex" },
    { name: "Codex goes on to another file", sessions: [claude, by("codex", "ui/v.ts", 12, x)], want: "codex" },
    { name: "Cline's change was before Codex's", sessions: [claude, by("cline", x, 5, x), by("codex", "ui/v.ts", 12, x)], want: "codex" },
    { name: "a brief plays", sessions: [claude, by("codex", "ui/v.ts", 12, x)], during: true, want: null },
    { name: "and is over", sessions: [claude, by("codex", "ui/v.ts", 12, x)], want: "codex" },
    { name: "Claude Code changes it later", sessions: [by("claude", x, 14, x), by("codex", "ui/v.ts", 12, x)], want: "claude" },
    { name: "Claude Code has a new prompt, and the file no more", sessions: [by("claude", "ui/w.ts", 20), by("codex", "ui/v.ts", 12, x)], want: "codex" },
  ];
  try {
    for (const { name, sessions, during = false, want } of steps) {
      brief = during;
      await update(...sessions);
      // w.ts is on the other part, and so are its pixels.
      const pixels = [...(surface.canvas.querySelector(".plate")?.querySelectorAll(".crew-pixel") ?? [])];
      assert.deepEqual(pixels.map((one) => /** @type {any} */ (one).style["--disc"]), want ? [`var(--agent-${want})`] : [], name);
    }
  } finally {
    brief = false;
  }
});

test("a change brightens its part once, also when map_place says only later where its file is (#1565)", async () => {
  /** @type {string[]} */
  let lit = [];
  Object.assign(Live.prototype, { animate(/** @type {any} */ _frames, /** @type {any} */ options) {
    if (options.pseudoElement) lit.push(`${/** @type {any} */ (this).className.split(" ")[0]}${options.pseudoElement}`);
    return { finished: Promise.resolve() };
  } });
  const edits = (/** @type {string} */ path, /** @type {number} */ at, /** @type {string[]} */ ...changed) => session("a", "running", path, {
    last_touch: { path: `/z/${path}`, changed: true, at },
    turns: [{ started_at: Date.now(), ended_at: null, files: { files: changed.map((one) => ({ root: "/z", path: one, from: null, added: 1, removed: 0, agent: null })), merged: 0 } }],
  });
  const once = ["plate-chips::before", "avatar::before", "crew-pixel::after"];
  try {
    await show(drawn("scan", scan));
    await update(edits("core/x.rs", 1, "core/x.rs"));
    lit = [];
    /** @type {{ name: string, one: any, lights: string[] }[]} */
    const steps = [
      { name: "nothing new", one: edits("core/x.rs", 1, "core/x.rs"), lights: [] },
      { name: "the same file again", one: edits("core/x.rs", 2, "core/x.rs"), lights: once },
      { name: "a file with no answer yet", one: edits("core/y.rs", 3, "core/x.rs", "core/y.rs"), lights: once },
      { name: "done and looked at, off the map", one: { ...edits("core/y.rs", 3, "core/x.rs", "core/y.rs"), state: "your_turn" }, lights: [] },
      { name: "back with the change it had", one: { ...edits("core/y.rs", 3, "core/x.rs", "core/y.rs"), state: "needs_you" }, lights: [] },
      { name: "a file no part owns", one: edits("README.md", 4, "core/x.rs", "core/y.rs", "README.md"), lights: [] },
    ];
    for (const { name, one, lights } of steps) {
      await update(one);
      assert.deepEqual(lit, lights, name);
      lit = [];
    }
  } finally {
    delete (/** @type {any} */ (Live.prototype).animate);
  }
});
