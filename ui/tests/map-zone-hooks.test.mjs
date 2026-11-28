// A zone's closed plate on a drawn map (spec #834, ticket #839): `onZone` hands the sheet and marks tickets its plate, parts and slots, and a
// press on it that is not a drag runs `onZoneClick`. Drawn whole, on the tests' small DOM (`dom.mjs`).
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
  page.__TAURI__.event = { listen: async () => () => {} };
  const { onZone, onZoneClick, openMap, startMap } = await import("../../dist/map.js");
  /** @type {import("../../dist/map.js").ZoneContext[]} */
  const drawn = [];
  /** @type {string[]} */
  const pressed = [];
  onZone((context) => drawn.push(context));
  onZoneClick(({ zone }) => pressed.push(zone.id));
  startMap({ selectedProject: () => null, removeProject() {}, shown() {} });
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
