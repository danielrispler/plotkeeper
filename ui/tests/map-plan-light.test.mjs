// The plan's light on the map (spec #892, ticket #900): the plan view's current step lit with the brief's ring and the links between its
// parts, the plan's other parts dashed, every other plate dimmed, each planned part with its steps' numbers and "+N new", rolled up onto
// a closed zone; the session's footprint and badges kept; a hovered step number previews its parts, a press on a planned part goes to a
// step, and a playing PR brief makes the light step aside. Drawn whole on the tests' small DOM (`dom.mjs`).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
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

// The window: the server's replies by command, and the window's events, which reach their listeners.
/** @type {Record<string, unknown>} */
const replies = {};
/** @type {Record<string, (() => void)[]>} */
const heard = {};
globalThis.window = /** @type {any} */ ({
  addEventListener: (name, run) => {
    heard[name] = [...(heard[name] ?? []), run];
  },
  dispatchEvent: (event) => (heard[event.type] ?? []).forEach((run) => run()),
  __TAURI__: {
    core: { invoke: (command) => Promise.resolve(replies[command] ?? null) },
    event: { listen: async () => () => {} },
  },
});

const part = (id, zone) => ({ id, name: id, caption: "", purpose: "", holds: [], tier: "core", paths: [], ...(zone ? { zone } : {}) });
// srv, a zone, holds server and install; page, hook and sheet stand alone. page and hook are linked, and hook and server.
const source = JSON.stringify({
  version: 2,
  zones: [{ id: "srv", name: "Server crate", caption: "The Rust server", purpose: "Serves the page." }],
  parts: [part("server", "srv"), part("install", "srv"), part("page"), part("hook"), part("sheet")],
  actors: [{ id: "daniel", name: "Daniel", caption: "" }],
  links: [
    { id: "page-hook", from: "page", to: "hook", label: "", kind: "calls" },
    { id: "hook-server", from: "hook", to: "server", label: "", kind: "calls" },
  ],
  laws: [],
});
const now = Date.now();
const file = (path) => ({ root: "/z", path, from: null, added: 1, removed: 0, agent: null });
const turn = (paths) => ({ started_at: now - 1000, ended_at: now - 500, prompt: "", id: null, message: null, checks: [], listed: [], files: { files: paths.map(file), merged: 0 } });
// The plan's session, whose latest turn touched the sheet, a part no step names.
const session = /** @type {any} */ ({
  id: "a", state: "running", name: "session a", cwd: "/z", project: "/z", asker: null, agents: [], turns: [turn(["w/sheet.ts"])], last_step: null,
  capabilities: { turn_trees: true }, identity: { name: "identity a" }, unseen: false,
});
replies.map_place = { "w/sheet.ts": ["sheet"] };
const state = (extra = {}) => ({
  project: "/z", status: "loaded", source, from: "default-branch", pending: null, problems: [], reference: null, commit: null, note: null,
  user: { tiers: {}, positions: { srv: [500, 200], page: [100, 600], hook: [500, 600], sheet: [900, 600], daniel: [100, 100] } },
  fog: {}, ci: null, ready: [], ratify: [], runs: { paused: null, runs: [] }, stale: {}, stale_why: {}, catch_ups: {}, ...extra,
});

const { startMap, openMap, setBrief } = await import("../../dist/map.js");
const { startMapAgents, hoverAgents } = await import("../../dist/map-agents.js");
const { startPlanLight } = await import("../../dist/map-plan-light.js");
const { setPlan, setPlanPreview } = await import("../../dist/state.js");
startMap({ selectedProject: () => null, removeProject() {}, shown() {}, select() {}, history() {} });
startMapAgents({ sessions: () => [session], select() {}, briefOpen: () => briefing, name: (s) => s.name, line: () => null, placed() {} });
let briefing = false;
/** @type {number[]} */
const went = [];
startPlanLight({ briefOpen: () => briefing, goTo: (step) => went.push(step) });

// The plan view's plan as the map reads it: step 1 on page (one new file) and hook, step 2 on the zone's two parts (a new file on each),
// step 3 on hook again.
const plan = (step, project = "/z") => ({
  session: "a",
  project,
  step,
  steps: [
    { title: "Draw it", parts: [{ id: "page", fresh: ["p/new.ts"] }, { id: "hook", fresh: [] }] },
    { title: "Serve it", parts: [{ id: "server", fresh: ["s/new.rs"] }, { id: "install", fresh: ["s/i.rs"] }] },
    { title: "Hook again", parts: [{ id: "hook", fresh: [] }] },
  ],
});

const settle = () => new Promise((done) => setTimeout(done, 30));
async function show(extra) {
  replies.map_state = state(extra);
  openMap("/z");
  await settle();
}
const canvas = () => get("map-body");
const plate = (id) => canvas().querySelectorAll(".plate").find((p) => p.getAttribute("data-id") === id);
const actor = (id) => canvas().querySelectorAll(".actor").find((p) => p.getAttribute("data-id") === id);
const classes = (node) => (node?.className ?? "").split(/\s+/);
// A plate's plan light, its badges' numbers (the current one starred) and its new files' count.
const lightOf = (id) => {
  const node = plate(id);
  const mark = ["plan-lit", "plan-planned", "plan-preview", "plan-dim"].filter((c) => classes(node).includes(c)).join(" ");
  const badges = node?.querySelector(".plan-badges");
  const numbers = (badges?.querySelectorAll(".plan-num") ?? []).map((b) => `${b.textContent}${classes(b).includes("on") ? "*" : ""}`);
  return [mark, numbers.join(" "), badges?.querySelector(".plan-new")?.textContent ?? ""];
};
const lights = () => Object.fromEntries(["page", "hook", "srv", "sheet"].map((id) => [id, lightOf(id)]));
const litLines = () => canvas().querySelectorAll(".link.plan-lit").map((line) => line.getAttribute("data-link"));

test("a step's light: its parts lit and the links between them, the plan's other parts dashed, every other plate dimmed, each planned part with its steps and new files, the zone's rolled up", async () => {
  await show();
  for (const { step, expected, lines } of [
    { step: 0, expected: { page: ["plan-lit", "1*", "+1 new"], hook: ["plan-lit", "1* 3", ""], srv: ["plan-planned", "2", "+2 new"], sheet: ["plan-dim", "", ""] }, lines: ["page-hook"] },
    { step: 1, expected: { page: ["plan-planned", "1", "+1 new"], hook: ["plan-planned", "1 3", ""], srv: ["plan-lit", "2*", "+2 new"], sheet: ["plan-dim", "", ""] }, lines: [] },
    { step: 2, expected: { page: ["plan-planned", "1", "+1 new"], hook: ["plan-lit", "1 3*", ""], srv: ["plan-planned", "2", "+2 new"], sheet: ["plan-dim", "", ""] }, lines: [] },
  ]) {
    setPlan(plan(step));
    assert.deepEqual(lights(), expected, `step ${step + 1}`);
    assert.deepEqual(litLines(), lines, `step ${step + 1}'s links`);
  }
  assert.deepEqual(["hook", "srv"].map((id) => plate(id).querySelector(".plan-badges").getAttribute("aria-label")), ["Steps 1, 3 of the plan", "Step 2 of the plan, 2 new files"]);
  assert.ok(classes(actor("daniel")).includes("plan-dim"), "an actor dims with the other plates");
  // Opened, the zone's parts carry their own marks and the frame none.
  setPlan(plan(1));
  plate("srv").querySelector(".zone-toggle").listeners.click({ stopPropagation() {}, detail: 1 });
  await settle();
  assert.deepEqual([lightOf("server"), lightOf("install")], [["plan-lit", "2*", "+1 new"], ["plan-lit", "2*", "+1 new"]]);
  assert.equal(canvas().querySelector(".zone-frame").querySelector(".plan-badges"), null);
  canvas().querySelector(".zone-frame").querySelector(".zone-toggle").listeners.click({ stopPropagation() {}, detail: 1 });
  await settle();
  // No plan view, another project's plan, or a past commit's map: no light at all.
  for (const shown of [null, plan(0, "/elsewhere")]) {
    setPlan(shown);
    assert.deepEqual(lights(), { page: ["", "", ""], hook: ["", "", ""], srv: ["", "", ""], sheet: ["", "", ""] });
    assert.deepEqual(litLines(), []);
  }
});

test("the session's footprint brackets, session badge and fog stay on a dimmed plate, and only the plate's body dims", async () => {
  await show({ fog: { sheet: "thick" } });
  setPlan(plan(0));
  await settle();
  // Its session's badge, undimmed; spotlit, its chip and its footprint's brackets.
  const badge = plate("sheet").querySelector(".session-badge");
  assert.deepEqual([classes(plate("sheet")).includes("plan-dim"), badge?.textContent, classes(badge).includes("dim")], [true, "1", false]);
  hoverAgents("a");
  await settle();
  const sheet = plate("sheet");
  assert.deepEqual(["plan-dim", "foot-firm", "fog-thick"].map((c) => classes(sheet).includes(c)), [true, true, true]);
  assert.ok(sheet.querySelector(".spot-chip"));
  // The page's rules dim a plate's body only: never the plate itself, its chips (the session's badge or chip) or its brackets (::after).
  const rules = readFileSync(new URL("../style.css", import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "").match(/[^{}]*plan-dim[^{}]*\{[^}]*\}/g) ?? [];
  assert.ok(rules.length > 0);
  for (const rule of rules) {
    const selectors = rule.slice(0, rule.indexOf("{")).split(",").map((one) => one.trim());
    for (const selector of selectors) {
      if (!/\bopacity\b|\bfilter\b/.test(rule)) continue;
      assert.doesNotMatch(selector, /\.plate\.plan-dim$|plate-chips|::after/, `${selector} dims what stays`);
    }
  }
  hoverAgents(null);
});

test("the plan's classes and badges survive the map's redraws: a new payload, and a plate pointed at drawing its own links", async () => {
  await show();
  setPlan(plan(0));
  const before = lights();
  await show({ fog: { page: "thin" } });
  assert.ok(classes(plate("page")).includes("fog-thin"), "the map drew again");
  assert.deepEqual(lights(), before);
  assert.deepEqual(litLines(), ["page-hook"]);
  // Pointing at page draws its own links alone, which take the light too.
  plate("page").listeners.pointerenter();
  assert.deepEqual(canvas().querySelectorAll(".link.focus.plan-lit").map((line) => line.getAttribute("data-link")), ["page-hook"]);
  plate("page").listeners.pointerleave();
  assert.deepEqual(litLines(), ["page-hook"]);
});

test("hovering a step's number previews its parts; a press on a planned part goes to the next step that touches it, else the first", async () => {
  await show();
  setPlan(plan(0));
  setPlanPreview(1);
  assert.deepEqual([lightOf("srv")[0], lightOf("page")[0]], ["plan-planned plan-preview", "plan-lit"]);
  setPlanPreview(null);
  assert.equal(lightOf("srv")[0], "plan-planned");
  // hook is on steps 1 and 3, srv on step 2; the sheet is on none.
  went.length = 0;
  const press = (id) => plate(id).listeners.click({ stopPropagation() {}, detail: 1 });
  for (const [step, id] of [[0, "hook"], [2, "hook"], [0, "srv"], [1, "srv"], [0, "sheet"]]) {
    setPlan(plan(step));
    press(id);
  }
  assert.deepEqual(went, [2, 0, 1, 1]);
});

test("a playing PR brief makes the plan's light step aside, and it comes back when the brief closes", async () => {
  await show();
  setPlan(plan(0));
  const lit = lights();
  assert.deepEqual(lit.page, ["plan-lit", "1*", "+1 new"]);
  // The brief opens: the player says so, then the map draws for it.
  briefing = true;
  setBrief(null, { parts: ["sheet"], links: [], marks: [] });
  assert.deepEqual(lights(), { page: ["", "", ""], hook: ["", "", ""], srv: ["", "", ""], sheet: ["", "", ""] });
  assert.deepEqual(litLines(), []);
  went.length = 0;
  plate("hook").listeners.click({ stopPropagation() {}, detail: 1 });
  assert.deepEqual(went, [], "a press while the brief plays is the brief's");
  setPlan(plan(1));
  assert.equal(lightOf("srv")[0], "", "a step changed under the brief stays dark");
  setPlan(plan(0));
  // The brief closes: the player is done, then the map draws without it.
  briefing = false;
  setBrief(null, null);
  assert.deepEqual(lights(), lit);
});
