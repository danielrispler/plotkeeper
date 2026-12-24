// A zone on a drawn map (spec #834): closed (ticket #839), `onZone` hands the sheet and marks tickets its plate, parts and slots, and a press
// on it that is not a drag runs `onZoneClick`; its + opens it in place and the open frame's − folds it (ticket #840). Drawn whole, on the
// tests' small DOM (`dom.mjs`).
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument, tauri } from "./dom.mjs";

// The page's elements by id, made the first time they are asked for; the body carries `map-open`, as the page's always does.
const els = new Map();
const get = (id) => {
  if (!els.has(id)) els.set(id, Object.assign(new El("div"), { hidden: false }));
  return els.get(id);
};
const body = { classList: { contains: () => true, add() {}, remove() {}, toggle() {} } };
globalThis.document = fakeDocument({ getElementById: get, body, createElementNS: (_ns, tag) => new El(tag) });
globalThis.history = /** @type {any} */ ({ replaceState() {} });
globalThis.location = /** @type {any} */ ({ hash: "", pathname: "/", search: "" });

// The flights an opening or a fold plays, by the node's id, and whether the system asks for reduced motion.
/** @type {[string, Keyframe[], number][]} */
const flown = [];
El.prototype.animate = function (/** @type {Keyframe[]} */ keyframes, /** @type {{ duration: number }} */ options) {
  flown.push([this.getAttribute("data-id"), keyframes, options.duration]);
};
let reduce = false;
// The server's events the map listens to, by name, as `startMap` hooks them in the first test.
/** @type {Record<string, (event: { payload: unknown }) => void>} */
const heard = {};
globalThis.matchMedia = /** @type {any} */ ((/** @type {string} */ query) => ({ matches: reduce && query.includes("reduce") }));

test("a zone draws one closed plate in its parts' place, handed to onZone with its parts and slots, and a press on it runs onZoneClick", async () => {
  const part = (id, zone) => ({ id, name: id, caption: "", purpose: "", holds: [], tier: "core", paths: [], ...(zone ? { zone } : {}) });
  const source = JSON.stringify({
    version: 2,
    zones: [{ id: "srv", name: "Server crate", caption: "The Rust server", purpose: "Serves the page." }],
    parts: [part("server", "srv"), part("install", "srv"), part("page")],
    actors: [],
    links: [{ id: "page-server", from: "page", to: "server", kind: "http", reason: "The page asks." }],
    laws: [],
  });
  const state = { project: "/p", status: "loaded", source, from: "default-branch", pending: null, problems: [], reference: null, commit: null, note: null, user: { tiers: {}, positions: { server: [300, 200], install: [700, 200], page: [500, 600] } }, fog: {}, ci: null, ready: [], ratify: [], runs: { paused: null, runs: [] }, stale: {}, stale_why: {}, catch_ups: {} };
  /** @type {any[][]} */
  const calls = [];
  tauri(calls, (command) => (command === "map_state" ? state : null));
  const page = /** @type {any} */ (globalThis.window);
  Object.assign(page, { addEventListener() {} });
  page.__TAURI__.event = {
    listen: (name, handler) => {
      heard[name] = handler;
      return Promise.resolve(() => {});
    },
  };
  const { onZone, onZoneClick, openMap, startMap } = await import("../../dist/map.js");
  /** @type {import("../../dist/map.js").ZoneContext[]} */
  const drawn = [];
  /** @type {string[]} */
  const pressed = [];
  onZone((context) => drawn.push(context));
  onZoneClick(({ zone }) => pressed.push(zone.id));
  startMap({ selectedProject: () => null, removeProject() {}, shown() {}, select() {}, history() {} });
  openMap("/p");
  await new Promise((done) => setTimeout(done, 20));

  assert.equal(drawn.length, 1, "one closed plate for the zone");
  const [{ zone, parts, marks, chips, fog }] = drawn;
  // The stand-in DOM's node, as `dom.mjs` draws it.
  const plate = /** @type {any} */ (drawn[0].plate);
  assert.equal(zone.id, "srv");
  assert.deepEqual(parts.map((each) => each.id), ["server", "install"]);
  assert.equal(plate.className, "plate zone");
  assert.equal(plate.getAttribute("data-id"), "srv");
  assert.deepEqual([fog, marks, chips].map((slot) => plate.childNodes.includes(slot)), [true, true, true], "its slots are on the plate");
  assert.equal(plate.querySelector(".plate-open").text, "Server crateThe Rust server2 parts");
  // Its parts get no plate; the part outside it does, and the zone's spot is the centre of its parts' saved spots, saved once.
  const canvas = get("map-body");
  assert.deepEqual(canvas.querySelectorAll(".plate").map((node) => node.getAttribute("data-id")), ["srv", "page"]);
  assert.deepEqual([plate.style.left, plate.style.top], ["500px", "200px"]);
  assert.deepEqual(calls.filter(([command]) => command === "map_save_positions").map(([, args]) => args.positions), [{ srv: [500, 200] }]);
  plate.listeners.click();
  assert.deepEqual(pressed, ["srv"]);
});

// Two zones: srv holds server and install, win holds sheet and hook; page stands alone, agents is an actor.
const twoZones = (() => {
  const part = (id, zone) => ({ id, name: id, caption: "", purpose: "", holds: [], tier: "core", paths: [], ...(zone ? { zone } : {}) });
  return JSON.stringify({
    version: 2,
    zones: [
      { id: "srv", name: "Server crate", caption: "The Rust server", purpose: "Serves the page." },
      { id: "win", name: "Window", caption: "The page", purpose: "Draws the map." },
    ],
    parts: [part("server", "srv"), part("install", "srv"), part("sheet", "win"), part("hook", "win"), part("page")],
    actors: [{ id: "agents", name: "Agents" }],
    links: [{ id: "page-server", from: "page", to: "server", kind: "http", reason: "The page asks." }, { id: "agents-page", from: "agents", to: "page" }],
    laws: [],
  });
})();
const positions = { srv: [500, 200], win: [1200, 200], page: [500, 600], agents: [900, 600] };
/** @type {any} */
let shown;
/** @type {any[][]} */
let calls = [];
// Draws the two zones' map with Daniel's state `user`, and gives the map's body.
async function showZones(user) {
  shown = { project: "/z", status: "loaded", source: twoZones, from: "default-branch", pending: null, edits: { count: 1, notes: [], pr: null, written: false, committed: false }, problems: [], reference: null, commit: null, note: null, user: { tiers: {}, positions, ...user }, fog: {}, ci: null, ready: [], ratify: [], runs: { paused: null, runs: [] }, stale: {}, stale_why: {}, catch_ups: {} };
  calls = [];
  tauri(calls, (command) => (command === "map_state" ? shown : null));
  Object.assign(/** @type {any} */ (globalThis.window), { addEventListener() {} });
  /** @type {any} */ (globalThis.window).__TAURI__.event = { listen: async () => () => {} };
  const { openMap } = await import("../../dist/map.js");
  openMap("/z");
  await new Promise((done) => setTimeout(done, 20));
  return get("map-body");
}
const spot = (node) => [node.style.left, node.style.top];
const spotsOf = (canvas, ids) => ids.map((id) => spot(canvas.querySelector(`[data-id="${id}"]`)));
const press = (button) => button.listeners.click({ stopPropagation() {} });

test("+ opens a closed zone in place into a frame holding its parts, − folds it, and no other plate moves; each is saved, and neither runs onZoneClick", async () => {
  const { onZoneClick } = await import("../../dist/map.js");
  /** @type {string[]} */
  const pressed = [];
  onZoneClick(({ zone }) => pressed.push(zone.id));
  let canvas = await showZones({});
  // The parts' spots inside their zones are placed on the zones' grids, and saved once.
  assert.deepEqual(calls.filter(([command]) => command === "map_save_inside").map(([, args]) => args.inside), [
    { srv: { server: [160, 86], install: [456, 86] }, win: { sheet: [160, 86], hook: [456, 86] } },
  ]);
  const others = ["win", "page", "agents"];
  const before = spotsOf(canvas, others);
  press(canvas.querySelector(".plate.zone").querySelector(".zone-toggle"));
  canvas = get("map-body");
  const frame = canvas.querySelector(".zone-frame");
  assert.equal(frame?.getAttribute("data-id"), "srv");
  assert.equal(canvas.querySelector(".plate.zone")?.getAttribute("data-id"), "win", "only win is still closed");
  // The frame is centred on the zone's spot, 616 by 152, and its parts sit on its grid: the frame's corner is at (192, 124).
  assert.deepEqual([...spot(frame), frame.style.width, frame.style.height], ["500px", "200px", "616px", "152px"]);
  assert.deepEqual(spotsOf(canvas, ["server", "install"]), [["352px", "210px"], ["648px", "210px"]]);
  assert.deepEqual(spotsOf(canvas, others), before, "every other plate's drawn spot is the same");
  press(frame.querySelector(".zone-toggle"));
  canvas = get("map-body");
  assert.equal(canvas.querySelector(".zone-frame"), null);
  assert.deepEqual(canvas.querySelectorAll(".plate.zone").map((plate) => [plate.getAttribute("data-id"), ...spot(plate)]), [["srv", "500px", "200px"], ["win", "1200px", "200px"]]);
  assert.equal(canvas.querySelector('[data-id="server"]'), null, "a closed zone's parts get no plate");
  assert.deepEqual(spotsOf(canvas, others), before);
  assert.deepEqual(calls.filter(([command]) => command === "map_set_open").map(([, args]) => args), [{ project: "/z", zone: "srv", open: true }, { project: "/z", zone: "srv", open: false }]);
  assert.deepEqual(pressed, [], "the +/− press stops there");
});

test("the open set survives a reload: a zone saved open draws open with its parts where they were kept, one never opened is closed, past commits open only their changed parts' zones with no +/−, and openZone opens one", async () => {
  const { setScrub } = await import("../../dist/map.js");
  const growing = await showZones({ open: ["srv"], inside: { srv: { server: [160, 86] } } });
  assert.deepEqual(spotsOf(growing, ["server", "install"]), [["500px", "210px"], ["796px", "210px"]], "placing Install leaves Server at its saved world centre");
  const growth = calls.filter(([command]) => command === "map_save_layout").map(([, args]) => [args.layout.positions, args.layout.inside.srv]);
  assert.deepEqual(growth, [[{ srv: [648, 200] }, { install: [456, 86] }]], "the growing frame and new child are saved together");
  let canvas = await showZones({ open: ["srv", "gone"], inside: { srv: { server: [160, 86], install: [600, 200] } } });
  assert.deepEqual(canvas.querySelectorAll(".zone-frame").map((frame) => frame.getAttribute("data-id")), ["srv"]);
  assert.deepEqual(canvas.querySelectorAll(".plate.zone").map((plate) => plate.getAttribute("data-id")), ["win"]);
  // Install kept a spot far inside, so the frame reaches it: 760 by 266, its corner at (120, 67).
  const frame = canvas.querySelector(".zone-frame");
  assert.deepEqual([frame.style.width, frame.style.height], ["760px", "266px"]);
  assert.deepEqual(spotsOf(canvas, ["server", "install"]), [["280px", "153px"], ["720px", "267px"]]);
  assert.equal(get("map-edits").hidden, false);
  const ids = (selector) => canvas.querySelectorAll(selector).map((node) => node.getAttribute("data-id"));
  for (const [commit, placement, part, zone] of /** @type {const} */ ([
    ["abc1234", "own", "sheet", "win"],
    ["def1234", "today", "server", "srv"],
  ])) {
    setScrub({ commit, short: commit, label: "An older map", source: twoZones, placement, parts: [part], pr: null, unowned: 0, removed: 0 });
    canvas = get("map-body");
    assert.deepEqual(ids(".zone-frame"), [zone]);
    assert.deepEqual(ids(".plate.commit-bracket"), [part]);
    assert.equal(get("map-edits").hidden, true, "the pending edits actions are absent in a read-only view");
    assert.equal(canvas.querySelector(".zone-toggle"), null);
  }
  setScrub(null);
  canvas = get("map-body");
  assert.deepEqual(ids(".zone-frame"), ["srv"]);
  assert.deepEqual(ids(".plate.commit-bracket"), []);
  assert.equal(get("map-edits").hidden, false);
  // The sheet and the brief open a zone as its + does, and read which are open; a zone the map lacks opens nothing.
  const { openZone, openZones } = await import("../../dist/map.js");
  assert.deepEqual([...openZones()], ["srv"]);
  openZone("win");
  openZone("gone");
  assert.deepEqual(get("map-body").querySelectorAll(".zone-frame").map((frame) => frame.getAttribute("data-id")), ["srv", "win"]);
  assert.deepEqual([...openZones()].sort(), ["srv", "win"]);
  assert.deepEqual(calls.filter(([command]) => command === "map_set_open").map(([, args]) => args), [{ project: "/z", zone: "win", open: true }]);
});

test("a press on an open zone's header runs onZoneClick, and Tab reaches a zone's sheet button, then its +/−, an open zone's parts following its header", async () => {
  const { onZoneClick } = await import("../../dist/map.js");
  /** @type {[string, boolean][]} */
  const pressed = [];
  onZoneClick(({ zone, open }) => pressed.push([zone.id, open]));
  const canvas = await showZones({ open: ["srv"] });
  assert.deepEqual(canvas.querySelectorAll("button").map((button) => button.getAttribute("data-key")), [
    "zone srv", "zone-toggle srv", "plate server", "resize server", "plate install", "resize install", "zone win", "zone-toggle win", "resize win", "plate page", "resize page",
  ]);
  const toggles = canvas.querySelectorAll(".zone-toggle");
  assert.deepEqual(toggles.map((button) => [button.textContent, button.getAttribute("aria-label")]), [["−", "Fold Server crate"], ["+", "Open Window"]]);
  canvas.querySelector(".zone-head").listeners.click();
  assert.deepEqual(pressed, [["srv", true]]);
});

test("opening flies the frame and each part out of the closed plate for 200 ms, folding flies the plate in from the frame, a later draw flies nothing, and under reduced motion nothing flies", async () => {
  const { reloadMap } = await import("../../dist/map.js");
  let canvas = await showZones({});
  flown.length = 0;
  press(canvas.querySelector(".plate.zone").querySelector(".zone-toggle"));
  const first = (keyframes) => [keyframes[0].translate, keyframes[0].scale, keyframes[0].opacity, keyframes.at(-1).opacity];
  assert.deepEqual(flown.map(([id, keyframes, duration]) => [id, ...first(keyframes), duration]), [
    ["srv", "0px 0px", "0.42857142857142855 0.5", 0, 1, 200],
    ["server", "148px -10px", "1 1", 0, 1, 200],
    ["install", "-148px -10px", "1 1", 0, 1, 200],
  ]);
  flown.length = 0;
  canvas = get("map-body");
  press(canvas.querySelector(".zone-frame").querySelector(".zone-toggle"));
  assert.deepEqual(flown.map(([id, keyframes, duration]) => [id, ...first(keyframes), duration]), [["srv", "0px 0px", "2.3333333333333335 2", 0, 1, 200]]);
  flown.length = 0;
  shown = { ...shown, note: "read again" };
  await reloadMap();
  assert.deepEqual(flown, [], "a draw that opens or folds nothing flies nothing");
  reduce = true;
  press(get("map-body").querySelector(".plate.zone").querySelector(".zone-toggle"));
  assert.ok(get("map-body").querySelector(".zone-frame"), "it opened");
  assert.deepEqual(flown, [], "reduced motion");
  reduce = false;
});

// The two zones' map as a PR's Map diff draws it (spec #834, "PR briefs and the Map diff"): today's map with a link inside win and one from
// srv to win, a gone zone with no part left in it, and the diff's tags.
const diffOf = (tags) => {
  const file = JSON.parse(twoZones);
  file.zones.push({ id: "old", name: "Old zone", caption: "Gone now", purpose: "Held what moved." });
  file.links.push({ id: "sheet-hook", from: "sheet", to: "hook", kind: "import" }, { id: "install-sheet", from: "install", to: "sheet", kind: "import" });
  return { pr: 7, base: "a", head: "b", source: JSON.stringify(file), parts: {}, zones: { old: "removed" }, actors: {}, laws: {}, lines: [], ...tags };
};
const lineAt = (line) => ["x1", "y1", "x2", "y2"].map((name) => line.getAttribute(name));

test("a playing brief opens the zones it needs unsaved, draws its hops' and the diff's links exactly so its light and Ratify's rows find them, and gives the open set back", async () => {
  /** @type {any} */ (globalThis).CSS = { escape: (/** @type {string} */ id) => id };
  const { setBrief } = await import("../../dist/map.js");
  const { runLight } = await import("../../dist/map-brief-light.js");
  const { lightsMark } = await import("../../dist/map-ratify.js");
  await showZones({ open: ["win"] });
  const saved = () => calls.filter(([command]) => command === "map_set_open" || command === "map_save_positions");
  calls.length = 0;
  // Install moved zones (an edited part) and page-server is a new line; the brief hops along sheet-hook, inside win, and page-server,
  // across; a Ratify row names the link install-sheet.
  const diff = diffOf({ parts: { install: "edited" }, lines: [{ ends: ["page", "server"], change: "added" }] });
  setBrief(diff, { parts: ["page"], links: ["sheet-hook", "page-server"], marks: ["line:install|sheet"] });
  let canvas = get("map-body");
  assert.deepEqual(canvas.querySelectorAll(".zone-frame").map((frame) => frame.getAttribute("data-id")), ["srv", "win"], "srv opened for the brief");
  assert.equal(canvas.querySelector('.plate[data-id="install"]')?.className.includes("d-edited"), true, "a part whose zone changed is Edited");
  assert.deepEqual(saved(), [], "opening for the brief saves nothing");
  // Only the brief holds srv open, so its frame has no − to fold it; win, saved open, keeps its −.
  const toggles = () => canvas.querySelectorAll(".zone-frame").map((frame) => [frame.getAttribute("data-id"), frame.querySelector(".zone-toggle")?.text ?? null]);
  assert.deepEqual(toggles(), [["srv", null], ["win", "−"]]);
  const exact = canvas.querySelectorAll(".link.exact");
  assert.deepEqual(exact.map((line) => ["data-link", "data-from", "data-mark", "class"].map((name) => line.getAttribute(name))), [
    ["page-server", "page", "line:page|server", "link exact d-added"],
    ["sheet-hook", "sheet", "line:hook|sheet", "link exact"],
    ["install-sheet", "install", "line:install|sheet", "link exact"],
  ]);
  // The light runs each hop from its first end along its exact line: sheet-hook backwards from hook, page-server from page.
  reduce = true;
  const view = /** @type {any} */ ((await import("../../dist/map.js")).currentMap());
  await runLight(view, [["sheet-hook", true], ["page-server", false]]);
  reduce = false;
  const trails = canvas.querySelectorAll(".light-trail").map(lineAt);
  const [across, inside] = [lineAt(exact[0]), lineAt(exact[1])];
  assert.deepEqual(trails, [[inside[2], inside[3], inside[0], inside[1]], across]);
  // Ratify's rows light the part inside the opened zone, the link's exact line and a zone's frame.
  const lit = (mark) => {
    const row = /** @type {any} */ (new El("li"));
    lightsMark(row, mark, () => get("map-body"));
    row.listeners.pointerenter();
    const marks = get("map-body").querySelectorAll(".ratify-lit").map((node) => node.getAttribute("data-id") ?? node.getAttribute("data-link"));
    row.listeners.pointerleave();
    return marks;
  };
  assert.deepEqual([lit("part:install"), lit("line:install|sheet"), lit("zone:win")], [["install"], ["install-sheet"], ["win"]]);
  // Closing the brief gives back the open set it found.
  setBrief(null, null);
  canvas = get("map-body");
  assert.deepEqual(canvas.querySelectorAll(".zone-frame").map((frame) => frame.getAttribute("data-id")), ["win"]);
  assert.deepEqual(canvas.querySelectorAll(".link.exact"), []);
  assert.deepEqual(shown.user.open, ["win"]);
  assert.deepEqual(saved(), []);
});

// A frame's time can be earlier than the clock the light started on, far earlier where one Chrome draws several pages (#1571).
test("the light waits at the start of its link until a frame's time passes its start, then travels to the end and goes on to the next", async (t) => {
  /** @type {any} */ (globalThis).CSS = { escape: (/** @type {string} */ id) => id };
  const { runLight } = await import("../../dist/map-brief-light.js");
  const canvas = new El("div");
  const root = new El("div");
  const links = new El("svg");
  // 420 px at 420 px a second: each link takes the light 1000 ms.
  for (const [id, from, x1, x2] of [["ab", "a", 100, 520], ["bc", "b", 520, 940]]) {
    const line = new El("line");
    for (const [name, value] of Object.entries({ "data-link": id, "data-from": from, x1, y1: 50, x2, y2: 50 })) line.setAttribute(name, String(value));
    links.append(line);
  }
  links.setAttribute("class", "map-links");
  root.append(links);
  canvas.append(root);
  /** @type {((now: number) => void)[]} */
  const frames = [];
  const before = { frame: globalThis.requestAnimationFrame };
  t.after(() => Object.assign(globalThis, { requestAnimationFrame: before.frame }));
  globalThis.requestAnimationFrame = /** @type {any} */ ((run) => frames.push(run));
  let clock = 5000;
  t.mock.method(performance, "now", () => clock);
  const view = /** @type {any} */ ({ slots: { canvas }, doc: { links: [{ id: "ab", from: "a", to: "b" }, { id: "bc", from: "b", to: "c" }] } });
  const done = runLight(view, [["ab", false], ["bc", false]]);
  // Where the spark and the end of the last line are, once the frame given has run.
  const at = async (now) => {
    clock = Math.max(clock, now);
    frames.shift()?.(now);
    await new Promise(setImmediate);
    return [root.querySelector(".light-spark")?.getAttribute("cx") ?? null, root.querySelectorAll(".light-trail").at(-1)?.getAttribute("x2")];
  };
  for (const [now, x] of [[0, "100"], [4990, "100"], [5000, "100"], [5500, "310"]]) assert.deepEqual(await at(now), [x, x], `at ${now}`);
  // Past the end: the light is at the first link's end. The second link's line is there too, drawn whole until its own first frame.
  assert.equal((await at(6200))[0], "520");
  assert.equal(root.querySelectorAll(".light-trail")[0].getAttribute("x2"), "520");
  assert.deepEqual(await at(6100), ["520", "520"], "a frame before the second link's start");
  assert.deepEqual(await at(7300), [null, "940"], "the light ends");
  await done;
});

test("folding a zone saved open that a playing brief still holds open saves the fold and flies nothing; its frame folds when the brief closes", async () => {
  const { setBrief } = await import("../../dist/map.js");
  await showZones({ open: ["win"] });
  calls.length = 0;
  // The brief hops along sheet-hook, inside win.
  setBrief(diffOf({}), { parts: [], links: ["sheet-hook"], marks: [] });
  flown.length = 0;
  press(get("map-body").querySelector('.zone-frame[data-id="win"]').querySelector(".zone-toggle"));
  const frames = () => get("map-body").querySelectorAll(".zone-frame").map((frame) => frame.getAttribute("data-id"));
  const saved = calls.filter(([command]) => command === "map_set_open").map(([, args]) => args);
  assert.deepEqual([frames(), flown, saved], [["win"], [], [{ project: "/z", zone: "win", open: false }]]);
  setBrief(null, null);
  assert.deepEqual([frames(), shown.user.open], [[], []]);
});

test("the Map diff marks a zone New, Gone or Edited, closed or open, with its class and the word its button reads first; a gone zone's spot is not saved, and it has no +", async () => {
  const { setBrief } = await import("../../dist/map.js");
  await showZones({ open: ["srv"] });
  calls.length = 0;
  setBrief(diffOf({ zones: { srv: "edited", win: "added", old: "removed" } }), { parts: [], links: [], marks: [] });
  const canvas = get("map-body");
  const drawn = [...canvas.querySelectorAll(".plate.zone"), ...canvas.querySelectorAll(".zone-frame")];
  assert.deepEqual(drawn.map((node) => [node.getAttribute("data-id"), node.className, node.querySelector(".plate-open").text]), [
    ["win", "plate zone d-added", "NewWindowThe page2 parts"],
    ["old", "plate zone d-removed", "GoneOld zoneGone now0 parts"],
    ["srv", "zone-frame d-edited", "EditedServer crateThe Rust server2 parts"],
  ]);
  assert.deepEqual(calls.filter(([command]) => command === "map_save_positions"), [], "a ghost's spot is not saved");
  assert.equal(drawn[1].querySelector(".zone-toggle"), null, "a gone zone has no + to open");
  setBrief(null, null);
  assert.deepEqual(get("map-body").querySelectorAll(".plate-tag"), [], "closing the brief takes the marks away");
});

test("a zone's sheet stands among the overlays as a part's does: it takes the left panel's place, is reported open, marks only its plate or frame open, and is the zone's when a part's sheet is revealed from it", async () => {
  /** @type {any} */ (globalThis).CSS = { escape: (/** @type {string} */ id) => id };
  /** @type {any} */ (globalThis).HTMLElement ??= El;
  const sheet = await import("../../dist/map-sheet.js");
  /** @type {string[]} */
  const beside = [];
  sheet.startMapSheet({ besideSheet: (id) => beside.push(id), panelShown: () => null, headline: () => null, show() {}, openPrPanel() {} });
  await showZones({ open: ["srv"] });
  const frame = () => get("map-body").querySelector('.zone-frame[data-id="srv"]');
  // Below 1007 px, or over the widened diff, the panel gives way to it (`besideSheet`), and `showPanel` closes it as it closes a part's.
  frame().querySelector(".zone-head").listeners.click();
  assert.deepEqual([beside, sheet.sheetPlate(), frame().classList.contains("open")], [["srv"], "srv", true]);
  sheet.closeSheet();
  assert.deepEqual([sheet.sheetPlate(), frame().classList.contains("open")], [null, false], "closing it takes the frame's open mark too");
  // A part's sheet opened from it reveals the part, its first one too: the zone's sheet is the zone's, not its first part's. The map is
  // 1400 px wide, with the panel to 300 px and the sheet from 1000 px; srv closed sits inside that band, server once srv opens does not.
  const { onCamera, onPlate } = await import("../../dist/map.js");
  onPlate(({ plate }) => Object.defineProperty(plate, "offsetWidth", { value: 264 }));
  let moves = 0;
  onCamera(() => moves++);
  const sizes = { "map-canvas": { left: 0, right: 1400, width: 1400 }, "map-panel": { left: 0, right: 300, width: 300 }, "map-sheet": { left: 1000, right: 1400, width: 400 } };
  const { getBoundingClientRect } = El.prototype;
  El.prototype.getBoundingClientRect = function () {
    const box = sizes[this.className] ?? (this === get("map-panel") ? sizes["map-panel"] : this === get("map-sheet") ? sizes["map-sheet"] : null);
    return box ? { top: 0, bottom: 800, height: 800, ...box } : getBoundingClientRect.call(this);
  };
  Object.defineProperty(El.prototype, "clientWidth", { configurable: true, get() { return this.className === "map-canvas" ? 1400 : 0; } });
  await showZones({ view: { x: 0, y: 0, scale: 1 } });
  get("map-body").querySelector('.plate.zone[data-id="srv"]').listeners.click();
  assert.equal(moves, 0, "srv is in view");
  const server = get("map-sheet").querySelectorAll(".sheet-zone-part")[0].querySelector("button");
  server.listeners.click();
  assert.deepEqual([sheet.sheetPlate(), moves > 0], ["server", true], "server is brought into view");
  delete El.prototype.clientWidth;
  El.prototype.getBoundingClientRect = getBoundingClientRect;
});

test("an opened sentence on a zone's sheet stays open across the map's redraws at map-landed, and is closed on the next zone's sheet", async () => {
  // The sheet hooked in by the test above. srv is served by the page (with a reason) and win has no link: its sheet shows between.
  await showZones({});
  const press = (zone) => get("map-body").querySelector(`.plate.zone[data-id="${zone}"]`).listeners.click();
  const sentence = () => get("map-sheet").querySelectorAll("details.sheet-sentence")[0];
  const card = () => get("map-sheet").querySelectorAll(".zone-sheet")[0];
  const opened = () => sentence().open === true;
  press("srv");
  assert.equal(opened(), false, "closed at first");
  sentence().open = true;
  sentence().listeners.toggle?.();
  // A write lands: the map is read again and drawn with its new state, and the sheet with it.
  const drawn = card();
  shown = { ...shown, fog: { server: "thin" } };
  heard["map-landed"]({ payload: "/z" });
  await new Promise((done) => setTimeout(done, 20));
  assert.notEqual(card(), drawn, "the sheet was drawn again");
  assert.equal(card().dataset.zone, "srv");
  assert.equal(opened(), true, "open across the redraw");
  press("win");
  assert.equal(card().dataset.zone, "win");
  press("srv");
  assert.equal(opened(), false, "forgotten on another zone's sheet");
});

// A map redraw (a commit landing, spec #1035) keeps the keyboard's focus on the same control inside the open sheet or drawer: the control
// with its name at its place among the ones named alike, else, when the redraw renamed it, the one at its place among its kind, so a live
// update never throws the focus to the top of the page.
test("a map redraw at map-landed keeps the focus on the same control in an open part sheet, zone sheet or drawer", async () => {
  const sheet = await import("../../dist/map-sheet.js");
  const { openDrawer, closeDrawer } = await import("../../dist/map-drawer.js");
  const page = /** @type {any} */ (globalThis.document);
  const { focus } = El.prototype;
  El.prototype.focus = function () {
    page.activeElement = this;
  };
  const press = (id) => get("map-body").querySelector(`.plate[data-id="${id}"]`).listeners.click();
  const pick = (label) => ({ label, title: label, open() {} });
  const buttons = (slot) => slot.querySelectorAll("button");
  // The commit that lands: by default a new state no earlier draw had; or a new link at the page, which recounts its sheet's links.
  const landed = (name) => ({ ...shown, stale_why: { landed: name } });
  const linked = () => {
    const doc = JSON.parse(shown.source);
    return { ...shown, source: JSON.stringify({ ...doc, links: [...doc.links, { id: "page-hook", from: "page", to: "hook", kind: "import" }] }) };
  };
  /** @type {[string, () => void, string, (slot: any) => any, ((name: string) => any)?][]} */
  const rows = [
    ["a part's sheet: its tier button", () => press("page"), "map-sheet", (slot) => slot.querySelector(".sheet-tier")],
    ["a zone's sheet: its second part's button", () => press("srv"), "map-sheet", (slot) => slot.querySelectorAll(".sheet-zone-part")[1].querySelector("button")],
    ["the drawer: the second of two picks named alike", () => openDrawer({ title: "Files", blocks: [], jumps: [], picks: [pick("a.rs"), pick("a.rs")] }), "map-drawer", (slot) => buttons(slot).filter((b) => b.text === "a.rs")[1]],
    ["a part's sheet: its links fold, whose count the commit changes", () => press("page"), "map-sheet", (slot) => slot.querySelector(".sheet-fold-talks")?.querySelector("summary"), linked],
  ];
  for (const [name, open, slotId, control, land = landed] of rows) {
    await showZones({});
    sheet.closeSheet();
    closeDrawer();
    open();
    const slot = get(slotId);
    const held = control(slot);
    assert.ok(held, `${name}: the control is drawn`);
    held.focus();
    const was = held.text;
    // A write lands: the map is read again with a new state, and drawn with it.
    shown = land(name);
    heard["map-landed"]({ payload: "/z" });
    await new Promise((done) => setTimeout(done, 20));
    assert.ok(!slot.contains(held), `${name}: drawn again`);
    if (land === linked) assert.notEqual(control(slot).text, was, `${name}: the redraw renamed it`);
    assert.ok(slot.contains(page.activeElement), `${name}: the focus is in the slot`);
    assert.equal(page.activeElement, control(slot), `${name}: the focus is on the same control, drawn anew`);
  }
  sheet.closeSheet();
  closeDrawer();
  page.activeElement = null;
  El.prototype.focus = focus;
});

// A press that shows another subject in the sheet or the drawer (a zone's part, another drawer) is no redraw: the focus is never put on a
// control of the new subject that only sits where the pressed one sat (outside review of spec #1035). A pointer press leaves it alone.
test("showing another subject in the sheet or the drawer puts the focus on none of its controls", async () => {
  const sheet = await import("../../dist/map-sheet.js");
  const { openDrawer, closeDrawer } = await import("../../dist/map-drawer.js");
  const page = /** @type {any} */ (globalThis.document);
  const { focus } = El.prototype;
  El.prototype.focus = function () {
    page.activeElement = this;
  };
  const pick = (label, open = () => {}) => ({ label, title: label, open });
  /** @type {[string, () => void, string, (slot: any) => any][]} */
  const rows = [
    ["a zone's sheet, then its second part's sheet from it", () => get("map-body").querySelector('.plate[data-id="srv"]').listeners.click(), "map-sheet",
      (slot) => slot.querySelectorAll(".sheet-zone-part")[1].querySelector("button")],
    ["a drawer, then another from its second pick", () => openDrawer({ title: "Files", blocks: [], jumps: [], picks: [pick("a.rs"), pick("b.rs", () => openDrawer({ title: "b.rs", blocks: [], jumps: [], picks: [pick("c.rs"), pick("d.rs"), pick("e.rs")] }))] }), "map-drawer",
      (slot) => slot.querySelectorAll("button").find((b) => b.text === "b.rs")],
  ];
  for (const [name, open, slotId, control] of rows) {
    await showZones({});
    sheet.closeSheet();
    closeDrawer();
    open();
    const slot = get(slotId);
    const pressed = control(slot);
    assert.ok(pressed, `${name}: the control is drawn`);
    pressed.focus();
    pressed.listeners.click();
    await new Promise((done) => setTimeout(done, 20));
    assert.ok(!slot.contains(pressed), `${name}: the new subject is drawn`);
    assert.ok(!slot.contains(page.activeElement), `${name}: the focus is on none of the new subject's controls: ${page.activeElement?.text}`);
  }
  sheet.closeSheet();
  closeDrawer();
  page.activeElement = null;
  El.prototype.focus = focus;
});
