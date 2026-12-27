// The free map's first screen (spec #1556, ticket #1566): what its head holds, when the box over it shows, and what each is left with as the
// scan, the run and the edits change under it. Drawn on the tests' small DOM; the drawers, the menu and the focus in a browser are the snap
// fixtures'.
import { beforeEach, test } from "node:test";
import assert from "node:assert/strict";
import { connect, fakeDocument, Live, tauri } from "./dom.mjs";

const els = new Map();
const get = (id) => {
  if (!els.has(id)) els.set(id, connect(new Live("div")));
  return els.get(id);
};
globalThis.document = fakeDocument({ getElementById: get, createElementNS: (_ns, tag) => new Live(tag), createTextNode: (words) => words }, Live);
globalThis.HTMLElement = Live;
globalThis.matchMedia = /** @type {any} */ (() => ({ matches: false }));
tauri([], () => null);

const { drawScan } = await import("../../dist/map-scan.js");

const part = (id) => ({ id, name: id, caption: "Not yet described", purpose: "Not yet described.", holds: [], tier: "core", paths: [`${id}/`] });
const mapOf = (...ids) => JSON.stringify({ version: 2, zones: [], parts: ids.map(part), actors: [], links: [], laws: [], ignored: [] });
const scanOf = (extra = {}) => ({
  map: mapOf("app", "lib"), files: { app: 2, lib: 3 }, splits: {}, dissolved: [], ignore_candidates: [], unread_languages: [], unrecognised: [], placements: [],
  estimate: null, ms_per_part: null, run_unavailable: null, ...extra,
});
const stateOf = (extra = {}) => ({ project: "/w/app", status: "none", from: null, source: null, ...extra });

/** @type {string[]} */
let pressed = [];
const press = (name) => () => void pressed.push(name);
const actsOf = (extra = {}) => ({
  edit() {}, redraw() {}, note: null, draft: press("draft"), restore: press("restore"), refused: null, placed: [], targets: [], choose() {}, makeParts: press("make parts"), open() {}, week() {}, ...extra,
});

let body;
beforeEach(() => {
  pressed = [];
  body = connect(new Live("div"));
  get("map-explain").replaceChildren();
  Object.assign(document, { activeElement: null });
});
const draw = ({ state = {}, scan = {}, acts = {} } = {}) => drawScan(body, /** @type {any} */ (stateOf(state)), /** @type {any} */ (scanOf(scan)), /** @type {any} */ (actsOf(acts)));
const box = () => body.querySelector(".map-scan-box");
const words = (node) => (node ? node.querySelectorAll("*").filter((one) => ["p", "button"].includes(one.tag)).map((one) => `${one.tag === "button" ? "button: " : ""}${one.textContent}`) : null);
const button = (within, says) => within.querySelectorAll("button").find((one) => one.textContent === says);

const alone = "Saved for you alone, outside your project's files.";
const noClaude = "Needs the claude CLI, which is not on your PATH.";
const none = { map: mapOf(), files: {} };
const refusal = "a run is already going";
const failed = ["A change did not apply. Open Adjust parts to see why.", "button: Adjust parts"];

// Each case: what the scan screen is given, then the head's words and the box's, null where no box shows.
/** @type {[string, Parameters<typeof draw>[0], string[], string[] | null][]} */
const cases = [
  ["the free map", {}, ["button: Explain my map", "Uses your Claude Code login · about 10–30 s", alone], null],
  ["without Claude Code", { scan: { run_unavailable: noClaude } }, ["button: Use your own agent", noClaude, alone], null],
  ["a map set aside by Start over", { state: { backup: "set-aside" } }, ["button: Explain my map", "Uses your Claude Code login · about 10–30 s", alone], null],
  ["a zone the last edit took away, which Adjust parts says", { scan: { dissolved: [{ name: "Lib", left: 1 }] } }, ["button: Explain my map", "Uses your Claude Code login · about 10–30 s", alone], null],
  ["a lost map with a copy", { state: { backup: "available" } }, ["button: Explain my map", "Uses your Claude Code login · about 10–30 s", alone],
    ["Your map is missing", "Bring back the last saved copy, or explain this map.", "button: Restore your map"]],
  ["no part, and folders it did not know", { scan: { ...none, unrecognised: [{ folder: "lib/", extension: "xyz", count: 2 }] } }, ["button: Explain my map", "No parts yet"],
    ["No map yet", "The scan found no code it recognises: lib/ holds 2 .xyz files", "button: Make parts from these folders"]],
  ["no part and nothing seen", { scan: none }, ["button: Explain my map", "No parts yet"], ["No map yet", "The scan found no code to propose parts from"]],
  ["no part, without Claude Code", { scan: { ...none, run_unavailable: noClaude } }, ["button: Use your own agent", noClaude, alone], ["No map yet", "The scan found no code to propose parts from"]],
  ["a change that failed", { acts: { note: "tests/ has no part" } }, ["button: Explain my map", "Uses your Claude Code login · about 10–30 s", alone], failed],
  ["a start that failed", { acts: { refused: refusal } }, ["button: Explain my map", "Uses your Claude Code login · about 10–30 s", alone], [`It did not start: ${refusal}`]],
  ["all of it at once", { state: { backup: "available" }, scan: none, acts: { refused: refusal, note: "tests/ has no part" } }, ["button: Explain my map", "No parts yet"],
    ["Your map is missing", "Bring back the last saved copy, or explain this map.", "button: Restore your map", "The scan found no code to propose parts from", `It did not start: ${refusal}`, ...failed]],
];

test("the head holds the one way on with its reason, and the box shows only with something to act on", () => {
  for (const [name, given, head, shown] of cases) {
    body = connect(new Live("div"));
    draw(given);
    assert.deepEqual(words(get("map-explain")), head, name);
    assert.deepEqual(words(box()), shown, name);
  }
});

test("a case that ends takes the box away under the same screen, and the drawers stay the ones they were", () => {
  for (const [name, given, , shown] of cases.filter((one) => one[3] !== null)) {
    body = connect(new Live("div"));
    draw();
    const [screen, drawers] = [body.firstElementChild, body.querySelectorAll(".map-scan-drawer")];
    assert.equal(drawers.length, 2, name);
    draw(given);
    assert.deepEqual(words(box()), shown, name);
    draw();
    assert.equal(box(), null, name);
    assert.equal(body.firstElementChild, screen, name);
    assert.deepEqual(body.querySelectorAll(".map-scan-drawer").map((one, i) => one === drawers[i]), [true, true], name);
  }
});

test("a draw keeps the head's button and its focus, and Claude Code found swaps the button for Explain my map", () => {
  draw({ scan: { run_unavailable: noClaude } });
  const own = button(get("map-explain"), "Use your own agent");
  own.focus();
  draw({ scan: { run_unavailable: noClaude, map: mapOf("app") } });
  assert.equal(document.activeElement, own);
  draw();
  const explain = button(get("map-explain"), "Explain my map");
  assert.equal(document.activeElement, null, "the focus is not carried to a button that starts a run");
  assert.equal(button(get("map-explain"), "Use your own agent"), undefined);
  explain.click();
  explain.focus();
  draw({ acts: { refused: refusal } });
  assert.equal(document.activeElement, explain, "a start that failed leaves the focus on what was pressed");
  // Muted with no part, it starts nothing.
  draw({ scan: none });
  explain.click();
  assert.deepEqual(pressed, ["draft"]);
  button(box() ?? body, "Make parts from these folders")?.click();
  draw({ state: { backup: "available" } });
  button(box(), "Restore your map").click();
  assert.deepEqual(pressed, ["draft", "restore"]);
});

test("why a start or a change failed is said once, by a status that stays", () => {
  draw();
  const status = body.querySelectorAll('[role="status"]');
  assert.deepEqual(status.map((one) => one.textContent), [""]);
  draw({ acts: { refused: refusal } });
  assert.deepEqual(body.querySelectorAll('[role="status"]').map((one, i) => [one === status[i], one.textContent]), [[true, `It did not start: ${refusal}`]]);
  draw({ acts: { note: "tests/ has no part" } });
  assert.deepEqual(status.map((one) => one.textContent), ["That change did not apply because tests/ has no part. Try again, or explain the map as it is."]);
  draw();
  assert.deepEqual(status.map((one) => one.textContent), [""]);
});

test("Make parts from these folders gives the focus to the first part made; one that failed leaves it alone, also at the next change", () => {
  const unknown = { ...none, unrecognised: [{ folder: "lib/", extension: "xyz", count: 2 }] };
  const make = () => {
    button(box() ?? body, "Make parts from these folders").focus();
    button(box() ?? body, "Make parts from these folders").click();
  };
  const first = () => body.querySelector(".map-canvas .plate-open");
  draw({ scan: unknown });
  make();
  draw();
  assert.equal(document.activeElement, first());
  // The same scan again, with why it did not apply.
  body = connect(new Live("div"));
  const same = scanOf(unknown);
  const again = (note) => drawScan(body, /** @type {any} */ (stateOf()), /** @type {any} */ (same), /** @type {any} */ (actsOf({ note })));
  again(null);
  make();
  again("the disk is full");
  const adjust = button(box(), "Adjust parts");
  adjust.focus();
  draw();
  assert.notEqual(first(), null);
  assert.notEqual(document.activeElement, first());
});
