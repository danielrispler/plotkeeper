// The Map view's pure logic (spec danielrispler/plotkeeper#306, ticket #309), run on the `tsc` output. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import { actorSize, autoPlace, buildTime, draftPrompt, draftProgress, draftTime, partStage, draftWords, stripWords, described, languagesLine, unrecognisedLine, looseAreas, ignoredFolders, scanPrompt, dragMove, dragStart, dragThreshold, effectiveTier, startWith, escapeMap, layerOrder, parseMap, plateSize, plateTitle, rimPoint, scrubTickets, sheetOf, fogSource, narrowBelow, withPanel, withSheet, pressRow, pressClosesPanel, panelSession, switchProject, talksTo, linkLines, readingOrder, markPoints, placement, arrangement, crossings, lineTag, tagWord, zoneOf, rolledLines, focusLines, zoneGrid, frameSize, insideSpots, openSpots, openAt, flights, arrangeInside, resizeInside } from "../../dist/map-model.js";
import { progressRun } from "../../dist/map-progress.js";
import { cameraRig, firstCamera, fitCamera, revealPan, zoomAt, zoomBand } from "../../dist/map-camera.js";
import { agentsOn, standing } from "../../dist/map-live.js";
import { liveWeekParts } from "../../dist/map-week.js";
import { El, fakeDocument, tauri } from "./dom.mjs";
import { usagePlans } from "./usage-plans.mjs";
// The sheet reads its part's ruled-out notes (spec #1134): the server says none.
tauri([], () => []);

// The map's lines are drawn on the tests' small DOM (`dom.mjs`).
globalThis.document = fakeDocument({ createElementNS: (_ns, tag) => new El(tag) });
const { drawLinks } = await import("../../dist/map.js");
// The part sheet, for the zone lookups' sheet rows; its media query never asks for reduced motion.
globalThis.matchMedia = () => /** @type {any} */ ({ matches: false, addEventListener() {} });
const { sheetCard } = await import("../../dist/map-sheet.js");

/** @returns {import("../../dist/map-model.js").Part} */
const part = (id, extra = {}) => ({ id, name: id, caption: "", purpose: "", holds: [], tier: "core", paths: [], ...extra });
const overlaps = (a, b) => Math.abs(a.x - b.x) < plateSize.w && Math.abs(a.y - b.y) < plateSize.h;

test("auto-placement puts each part beside what it links to and clear of every other plate", () => {
  const items = [{ id: "core" }, { id: "hook" }, { id: "shell" }];
  const links = [{ from: "hook", to: "core" }, { from: "shell", to: "core" }];
  const placed = autoPlace(items, links, {});
  assert.deepEqual(Object.keys(placed).sort(), ["core", "hook", "shell"]);
  const [a, b, c] = [placed.core, placed.hook, placed.shell];
  assert.ok(!overlaps(a, b) && !overlaps(a, c) && !overlaps(b, c));
  // Linked parts sit near each other, not at the far edge of the world.
  assert.ok(Math.hypot(a.x - b.x, a.y - b.y) < 3 * plateSize.w);
});

test("Arrange untangles a map that auto-placement crosses, keeps every item 52 px clear, and gives the same places twice", () => {
  const items = ["p0", "p1", "p2", "p3", "p4", "p5", "srv"].map((id) => ({ id }));
  const links = ["p4-p1", "p0-p5", "p5-p3", "p3-p0", "p5-p1", "p0-p1", "p5-p2", "p2-p4", "p2-inside"].map((pair) => {
    const [from, to] = pair.split("-");
    return { from, to };
  });
  const zones = [{ id: "srv", parts: ["inside"] }];
  const rolled = links.map(({ from, to }) => ({ from, to: to === "inside" ? "srv" : to }));
  const greedy = placement([...items.slice(0, 6), { id: "inside" }], links, {}, [], zones).save;
  const { at, save } = arrangement([...items.slice(0, 6), { id: "inside" }], links, zones);
  assert.ok(crossings(greedy, rolled) >= 3, "the fixture must start tangled");
  assert.ok(crossings(save, rolled) < crossings(greedy, rolled));
  assert.deepEqual(Object.keys(save).sort(), Object.keys(greedy).sort(), "Arrange places exactly the top level");
  assert.deepEqual(at.inside, save.srv, "a closed zone's part is drawn at its zone");
  const ids = Object.keys(save);
  for (const [i, a] of ids.entries()) for (const b of ids.slice(i + 1)) {
    const clear = Math.abs(save[a].x - save[b].x) >= plateSize.w + 52 || Math.abs(save[a].y - save[b].y) >= plateSize.h + 52;
    assert.ok(clear, `${a} and ${b} overlap`);
  }
  assert.deepEqual(arrangement([...items.slice(0, 6), { id: "inside" }], links, zones), { at, save });
});

test("auto-placement is stable: a part with a saved position never moves, and a new one is placed beside its link", () => {
  const items = [{ id: "core" }, { id: "hook" }];
  for (const core of [{ x: 500, y: 400 }, { x: -800, y: -700 }]) {
    const saved = { core, hook: { x: 100, y: 100 } };
    const links = [{ from: "new", to: "core" }];
    const added = autoPlace([...items, { id: "new" }], links, saved);
    assert.deepEqual(Object.keys(added), ["new"]);
    assert.ok(Math.hypot(added.new.x - core.x, added.new.y - core.y) < 2 * plateSize.w, JSON.stringify(added.new));
    assert.ok(!overlaps(added.new, core));
    assert.deepEqual(autoPlace([...items, { id: "new" }], links, { ...saved, ...added }), {});
    assert.deepEqual(autoPlace([...items, { id: "new" }], links, saved), added);
  }
});

test("a part with no link goes near the parts of its zone, and never on top of a plate", () => {
  const saved = { a: { x: 300, y: 300 }, b: { x: 1200, y: 800 } };
  const items = [{ id: "a", zone: "left" }, { id: "b", zone: "right" }, { id: "n", zone: "right" }];
  const { n } = autoPlace(items, [], saved);
  assert.ok(Math.hypot(n.x - 1200, n.y - 800) < Math.hypot(n.x - 300, n.y - 300));
  assert.ok(!overlaps(n, saved.a) && !overlaps(n, saved.b));
});

test("many unlinked parts spread without overlapping", () => {
  const items = Array.from({ length: 12 }, (_, i) => ({ id: `p${i}` }));
  const placed = autoPlace(items, [], {});
  const all = Object.values(placed);
  assert.equal(all.length, 12);
  for (const [i, a] of all.entries()) {
    for (const b of all.slice(i + 1)) assert.ok(!overlaps(a, b));
  }
});

test("a click that moves under the threshold never drags; past it the plate follows the pointer", () => {
  const start = dragStart("core", { x: 100, y: 100 }, { x: 500, y: 400 });
  const small = dragMove(start, { x: 100 + dragThreshold - 1, y: 100 });
  assert.equal(small.to, null);
  assert.equal(small.drag.moved, false);
  const big = dragMove(small.drag, { x: 100 + dragThreshold, y: 100 });
  assert.deepEqual(big.to, { x: 500 + dragThreshold, y: 400 });
  assert.equal(big.drag.moved, true);
  // Once dragging, returning near the start still moves it: the plate follows the pointer exactly.
  assert.deepEqual(dragMove(big.drag, { x: 101, y: 100 }).to, { x: 501, y: 400 });
  assert.ok(dragThreshold >= 5 && dragThreshold <= 6);
});

test("a link runs from rim to rim, not centre to centre", () => {
  const a = { x: 0, y: 0 };
  const b = { x: 1000, y: 0 };
  assert.deepEqual(rimPoint(a, plateSize, b), { x: plateSize.w / 2, y: 0 });
  assert.deepEqual(rimPoint(b, plateSize, a), { x: 1000 - plateSize.w / 2, y: 0 });
  // Straight down hits the bottom edge; a diagonal hits the nearer edge.
  assert.deepEqual(rimPoint(a, plateSize, { x: 0, y: 500 }), { x: 0, y: plateSize.h / 2 });
  const diagonal = rimPoint(a, plateSize, { x: 500, y: 500 });
  assert.ok(Math.abs(diagonal.y) <= plateSize.h / 2 + 0.001 && Math.abs(diagonal.x) <= plateSize.w / 2 + 0.001);
  assert.deepEqual(rimPoint(a, actorSize, { x: 0, y: -500 }), { x: 0, y: -actorSize.h / 2 });
  // Two plates at the same spot have nowhere to leave from; the centre is returned, not NaN.
  assert.deepEqual(rimPoint(a, plateSize, a), a);
});

// Esc peels one layer a press, in `layerOrder`, then does nothing. A chapter played from the PR panel (spec #957) is the brief over the left
// panel: Esc closes the brief and leaves the panel, then a part sheet if one is open, then the panel.
/** @type {[string, string[], string[]][]} */
const escapes = [
  ["the overlays (a micro-world, the pre-flight, the patch review), then the list of a part's agents, the drawer, the brief, a scrubbed commit back to now, Timeline mode, the sheet, the left panel (#386, #394, #398, #399, #562, #1087)",
    ["scrubbed", "drawer", "brief", "sheet", "panel", "timeline", "pre-flight", "patch-review", "micro-world", "badges"],
    ["micro-world", "pre-flight", "patch-review", "badges", "drawer", "brief", "scrubbed", "timeline", "sheet", "panel"]],
  ["Timeline mode from the session panel: the mode leaves, then the panel closes (#1087)", ["timeline", "panel"], ["timeline", "panel"]],
  ["Timeline mode and a part sheet: the mode leaves before the sheet, as a scrub does (#1087)", ["timeline", "sheet", "panel"], ["timeline", "sheet", "panel"]],
  ["a chapter playing beside the PR panel: the brief, then the panel (#961)", ["brief", "panel"], ["brief", "panel"]],
  ["a chapter playing beside the PR panel and a part sheet: the brief, the sheet, then the panel (#961)", ["brief", "sheet", "panel"], ["brief", "sheet", "panel"]],
  ["its not-confirmed popover over a chapter beside the PR panel: the popover, the brief, then the panel (#961)", ["popover", "brief", "panel"], ["popover", "brief", "panel"]],
];
for (const [name, opened, order] of escapes) {
  test(`Esc closes ${name}, then does nothing`, () => {
    const open = Object.fromEntries(opened.map((layer) => [layer, true]));
    const closed = [];
    const layers = Object.fromEntries(layerOrder.map((layer) => [layer, { open: () => open[layer] === true, close: () => { open[layer] = false; closed.push(layer); } }]));
    const presses = [];
    for (let i = 0; i <= order.length; i++) presses.push(escapeMap(layers));
    assert.deepEqual(closed, order);
    assert.deepEqual(presses, [...order, null]);
  });
}

// Once overlays take the focus (spec #1035, Q14), Esc closes the open layer that holds it first, then follows `layerOrder`. A layer with no
// box of its own to hold the focus (the list of a part's agents, the brief's popover, a scrub, Timeline mode: the ones registered without `holdsFocus`) lives
// in or comes from a layer that has one, so it is never passed over: open and earlier in the order, it still closes first.
const focusBoxes = ["micro-world", "pre-flight", "patch-review", "drawer", "brief", "sheet", "panel"];
/** @type {[string, string[], string | null, string[]][]} */
const focusedEscapes = [
  ["Timeline mode, the focus in the session panel: the mode leaves, then the panel (#1087)", ["timeline", "panel"], "panel", ["timeline", "panel"]],
  ["the brief's not-confirmed popover, the focus in the brief: the popover, then the brief", ["popover", "brief"], "brief", ["popover", "brief"]],
  ["a commit scrubbed from the sheet, the focus in the sheet: back to now, then the sheet", ["scrubbed", "sheet"], "sheet", ["scrubbed", "sheet"]],
  ["the list of a part's agents, the focus in the drawer: the list, then the drawer", ["badges", "drawer"], "drawer", ["badges", "drawer"]],
  ["Timeline mode and a part sheet, the focus in the panel: the mode, the panel, then the sheet", ["sheet", "timeline", "panel"], "panel", ["timeline", "panel", "sheet"]],
  ["the focus in the left panel, a part sheet open: the panel, then the sheet", ["sheet", "panel"], "panel", ["panel", "sheet"]],
  ["the focus in the sheet, the drawer open: the sheet, then the drawer", ["drawer", "sheet"], "sheet", ["sheet", "drawer"]],
  ["the focus in a pre-flight, a sheet open: the order, the pre-flight first", ["pre-flight", "sheet"], "pre-flight", ["pre-flight", "sheet"]],
  ["the focus in no layer: the order", ["drawer", "sheet", "panel"], null, ["drawer", "sheet", "panel"]],
  ["the focus left in a closed layer: the order", ["sheet", "panel"], "drawer", ["sheet", "panel"]],
];
for (const [name, opened, focused, order] of focusedEscapes) {
  test(`Esc with ${name}`, () => {
    const open = Object.fromEntries(opened.map((layer) => [layer, true]));
    const closed = [];
    const layers = Object.fromEntries(layerOrder.map((layer) => [layer, { open: () => open[layer] === true, close: () => { open[layer] = false; closed.push(layer); }, ...(focusBoxes.includes(layer) ? { holdsFocus: () => layer === focused } : {}) }]));
    for (let i = 0; i <= order.length; i++) escapeMap(layers);
    assert.deepEqual(closed, order);
  });
}

test("a project switch closes the expanded tray, the PR brief and its popover, the pre-flight, the patch review, a micro-world and the list of a part's agents, and leaves the other layers, Timeline mode among them", () => {
  const open = Object.fromEntries(layerOrder.map((name) => [name, true]));
  const layers = Object.fromEntries(layerOrder.map((name) => [name, { open: () => open[name], close: () => {
    open[name] = false;
  } }]));
  switchProject(layers);
  assert.deepEqual(open, { "micro-world": false, "pre-flight": false, "patch-review": false, badges: false, drawer: true, popover: false, brief: false, scrubbed: true, timeline: true, sheet: true, panel: true, tray: false });
});

// The left panel and the part's sheet (#385): what opens where.
/** @returns {import("../../dist/map-model.js").PanelContent} */
const story = (session) => ({ kind: "story", session });
const wide = 1900;
const narrow = 1000;

test("the window is narrow below 1007 px", () => {
  assert.equal(narrowBelow, 1007);
});

test("in a wide window the panel and the sheet stay open together", () => {
  const both = withPanel({ panel: null, sheet: "core" }, story("s1"), wide);
  assert.deepEqual(both, { panel: story("s1"), sheet: "core" });
  assert.deepEqual(withSheet({ panel: { kind: "history" }, sheet: null }, "hook", wide), { panel: { kind: "history" }, sheet: "hook" });
  assert.deepEqual(withPanel({ panel: story("s1"), sheet: "core" }, { kind: "settings" }, 1007), { panel: { kind: "settings" }, sheet: "core" });
});

test("below 1007 px only one overlay is open: the panel closes the sheet, and the sheet the panel", () => {
  assert.deepEqual(withPanel({ panel: null, sheet: "core" }, story("s1"), narrow), { panel: story("s1"), sheet: null });
  assert.deepEqual(withPanel({ panel: null, sheet: "core" }, { kind: "history" }, 1006), { panel: { kind: "history" }, sheet: null });
  // The PR panel follows the story's rule (#961).
  assert.deepEqual(withPanel({ panel: null, sheet: "core" }, { kind: "pr", project: "/p", number: 7 }, narrow), { panel: { kind: "pr", project: "/p", number: 7 }, sheet: null });
  assert.deepEqual(withSheet({ panel: { kind: "pr", project: "/p", number: 7 }, sheet: null }, "core", narrow), { panel: null, sheet: "core" });
  assert.deepEqual(withPanel({ panel: null, sheet: "core" }, { kind: "pr", project: "/p", number: 7 }, wide), { panel: { kind: "pr", project: "/p", number: 7 }, sheet: "core" });
  assert.deepEqual(withSheet({ panel: story("s1"), sheet: null }, "core", narrow), { panel: null, sheet: "core" });
  // Closing one never opens the other.
  assert.deepEqual(withPanel({ panel: story("s1"), sheet: null }, null, narrow), { panel: null, sheet: null });
});

test("the widened diff closes the part's sheet, and a sheet opened over it closes the diff", () => {
  /** @type {import("../../dist/map-model.js").PanelContent} */
  const diff = { kind: "diff", session: "s1", turn: 2 };
  assert.deepEqual(withPanel({ panel: story("s1"), sheet: "core" }, diff, wide), { panel: diff, sheet: null });
  assert.deepEqual(withSheet({ panel: diff, sheet: null }, "hook", wide), { panel: null, sheet: "hook" });
});

test("a row's press opens its session's story in the panel, and a second press on the same row closes it", () => {
  assert.deepEqual(pressRow(null, "s1"), story("s1"));
  assert.equal(pressRow(story("s1"), "s1"), null);
  assert.deepEqual(pressRow(story("s1"), "s2"), story("s2"));
  // From History, the diff or Settings, a row's press shows its story.
  assert.deepEqual(pressRow({ kind: "history" }, "s1"), story("s1"));
  assert.deepEqual(pressRow({ kind: "diff", session: "s1", turn: 0 }, "s1"), story("s1"));
});

test("the session spotlit while the panel is open is the one the panel shows", () => {
  assert.equal(panelSession(story("s1")), "s1");
  assert.equal(panelSession({ kind: "diff", session: "s2", turn: 0 }), "s2");
  assert.equal(panelSession({ kind: "history" }), null);
  assert.equal(panelSession(null), null);
});

test("Esc skips a layer that is not open, and a layer nobody registered", () => {
  const open = { drawer: false, sheet: true };
  const layers = { drawer: { open: () => open.drawer, close: () => assert.fail("closed a layer that was not open") }, sheet: { open: () => open.sheet, close: () => (open.sheet = false) } };
  assert.equal(escapeMap(layers), "sheet");
  assert.equal(escapeMap(layers), null);
  assert.equal(escapeMap({}), null);
});

test("Daniel's tier beats the map's, and a part with no choice keeps the map's", () => {
  assert.equal(effectiveTier(part("core"), { core: "black-box" }), "black-box");
  assert.equal(effectiveTier(part("hook", { tier: "interface" }), { core: "black-box" }), "interface");
  assert.equal(effectiveTier(part("x"), { x: "not-a-tier" }), "core");
});

test("Start with follows Next to read as mist appears and clears, even with an empty week", () => {
  const parts = [part("first", { name: "First" }), part("second", { name: "Second" })];
  const week = { part: "first", lines: 10, dependents: 1 };
  const next = { part: "second", why: "a law, link or flow changed here" };
  /** @type {[string, typeof week | undefined, typeof next | null, string | undefined][]} */
  const rows = [
    ["clear", week, null, "Start with First: most of this week's changes, and 1 part depends on it"],
    ["mist appears", week, next, "Start with Second: a law, link or flow changed here"],
    ["week is empty", undefined, next, "Start with Second: a law, link or flow changed here"],
    ["mist clears", week, null, "Start with First: most of this week's changes, and 1 part depends on it"],
    ["clear and empty", undefined, null, undefined],
    // No dependents: the count is left out (#1500).
    ["no dependents", { ...week, dependents: 0 }, null, "Start with First: most of this week's changes"],
    ["two dependents", { ...week, dependents: 2 }, null, "Start with First: most of this week's changes, and 2 parts depend on it"],
    ["dependents alone", { ...week, lines: 0 }, null, "Start with First: 1 part depends on it"],
    // A pending edit removed the misted part from the drawn map: the week's part, not no Start with.
    ["mist on a part not drawn", week, { ...next, part: "gone" }, "Start with First: most of this week's changes, and 1 part depends on it"],
  ];
  for (const [name, start, mist, label] of rows) {
    assert.equal(startWith(parts, start, mist)?.label, label, name);
  }
});

test("a map that reads gives its parts, actors, links and laws; one that does not gives a reason", () => {
  const text = JSON.stringify({ version: 1, parts: [part("core")], actors: [{ id: "w", name: "Writer" }], links: [{ id: "l", from: "core", to: "w" }], ignored: [], laws: [{ id: "x", on: "core", backing: "check", text: "t" }], future: 1 });
  const map = parseMap(text);
  assert.equal(map.ok, true);
  assert.deepEqual([map.parts.length, map.actors.length, map.links.length, map.laws.length], [1, 1, 1, 1]);
  assert.equal(parseMap("{ nope").ok, false);
  assert.equal(parseMap('{"version":1}').ok, false);
  // #548: a file that is JSON but no object is a broken map with its reason, never a throw.
  for (const text of ["null", "[]", "3", '"parts"', "true"]) {
    const read = parseMap(text);
    assert.equal(read.ok, false, text);
    assert.equal(read.why, "the map is not a JSON object", text);
  }
  // #554: an entry that is not what its list holds, such as a part with no id or a link with no end, is a broken map, never drawn.
  const good = { parts: [part("core")], actors: [], links: [], laws: [] };
  for (const bad of [{ parts: [null] }, { parts: [{ name: "No id" }] }, { links: [{ id: "l", from: "core" }] }, { actors: ["w"] }, { laws: [{ id: "x" }] }]) {
    const read = parseMap(JSON.stringify({ ...good, ...bad }));
    assert.equal(read.ok, false, JSON.stringify(bad));
    assert.equal(read.why, "the map lacks its parts, actors, links or laws", JSON.stringify(bad));
  }
});

test("the plate's size here is the stylesheet's, so rim points land on the drawn edge", () => {
  const tokens = fs.readFileSync(new URL("../tokens.css", import.meta.url), "utf8");
  for (const [name, value] of [["--plate-w", plateSize.w], ["--plate-h", plateSize.h], ["--actor-w", actorSize.w], ["--actor-h", actorSize.h]]) {
    assert.match(tokens, new RegExp(`${name}: ${value}px`));
  }
  assert.match(tokens, /--mist: #c4ccd6/);
});

test("Draft a map's prompt names the map file in the main checkout and the command that checks it", () => {
  const prompt = draftPrompt("/w/main");
  assert.ok(prompt.includes("`.plotkeeper/system-map.json` in this repository's main checkout, `/w/main`."), prompt);
  assert.ok(prompt.includes("run `plotkeeper map check --map .plotkeeper/system-map.json`, or `npx -y --fetch-retries=0 plotkeeper map check --map .plotkeeper/system-map.json` if plotkeeper is not installed, and fix what it reports until it passes."));
  assert.ok(prompt.includes("If neither can run in your sandbox, say so and ask the user to run it."));
  assert.match(prompt, /purpose/);
  assert.doesNotMatch(prompt, /\blaws?\b/i);
  assert.match(prompt, /holds/);
  assert.match(prompt, /Add the extractors its `note:` lines suggest to `extractors`\./);
});

test("a part's sheet gives its purpose, then each held item with its key files, and its plate's hover text the purpose", () => {
  const holds = [{ name: "Adapters", text: "One per agent.", paths: ["core/src/claude.rs", "core/src/agy.rs"] }, { name: "Rules", text: "What must hold." }];
  const core = part("core", { name: "Core", caption: "Events to state", purpose: "Plain Rust.", holds });
  const sheet = sheetOf(core, [], "core", undefined);
  assert.equal(sheet.purpose, "Plain Rust.");
  assert.deepEqual(sheet.holds, [
    { name: "Adapters", text: "One per agent.", files: ["core/src/claude.rs", "core/src/agy.rs"] },
    { name: "Rules", text: "What must hold.", files: [] },
  ]);
  assert.equal(plateTitle(core), "Core\n\nEvents to state\n\nPlain Rust.");
  assert.equal(plateTitle(part("x", { name: "`X`", caption: "A `c`", purpose: "Runs `plotkeeper`." })), "X\n\nA c\n\nRuns plotkeeper.");
});

test("a part's sheet names it, lists its laws by backing, and offers the three tiers with the effective one pressed", () => {
  /** @type {import("../../dist/map-model.js").Law[]} */
  const laws = [
    { id: "l1", on: "core", backing: "check", text: "Reads no file." },
    { id: "l2", on: "core", backing: "trust", text: "Applies in order." },
    { id: "l3", on: "hook", backing: "check", text: "Not this part's." },
  ];
  const sheet = sheetOf(part("core", { name: "Core", caption: "Events to state", purpose: "Plain Rust." }), laws, "interface", undefined);
  assert.deepEqual([sheet.name, sheet.caption, sheet.purpose], ["Core", "Events to state", "Plain Rust."]);
  assert.deepEqual(sheet.tiers, [
    { tier: "core", label: "Core", pressed: false },
    { tier: "interface", label: "Interface-only", pressed: true },
    { tier: "black-box", label: "Black box", pressed: false },
  ]);
  assert.deepEqual(sheet.laws.map((l) => [l.id, l.label]), [["l1", "Backed by a check"], ["l2", "On trust"]]);
});

test("a sheet says how the part's fog stands and offers to clear the fog only while it shows fog", () => {
  const core = part("core");
  const line = (tier, fog) => sheetOf(core, [], tier, fog);
  assert.equal(line("core", undefined).canClear, false);
  assert.match(line("core", undefined).fogLine, /^Clear/);
  assert.equal(line("core", "thin").canClear, true);
  assert.match(line("core", "thin").fogLine, /files/i);
  assert.match(line("core", "thick").fogLine, /laws, links or flows/);
  assert.notEqual(line("core", "thin").fogLine, line("core", "thick").fogLine);
  assert.match(line("black-box", undefined).fogLine, /never/i);
  assert.match(line("interface", undefined).fogLine, /only when/i);
});

test("unread change labels identify the PR or commit and explain what changed", () => {
  /** @type {import("../../dist/types.js").UnreadCommit} */
  const thick = { commit: "1".repeat(40), strength: "thick", pr: 410, why: ["paths", "law wire-types-agree", "link a-b"], lines: 3 };
  /** @type {[string, import("../../dist/types.js").UnreadCommit, string | undefined, string][]} */
  const cases = [
    ["thick change", thick, undefined, "Thick change: #410 · paths, law wire-types-agree, link a-b"],
    ["the step's changed law first", thick, "wire-types-agree", "Thick change: #410 · the Must stay true law, paths, link a-b"],
    ["another law keeps its id", thick, "other-law", "Thick change: #410 · paths, law wire-types-agree, link a-b"],
    ["thin change", { ...thick, strength: "thin", pr: 412, why: ["3 files"] }, undefined, "Change: #412 · 3 files"],
    ["thin commit without a PR or reason", { ...thick, strength: "thin", pr: null, why: [] }, undefined, "Change: 1111111"],
    ["thick commit without a PR", { ...thick, pr: null, why: ["law x"] }, undefined, "Thick change: 1111111 · law x"],
    ["thick change without a reason", { ...thick, why: [] }, "x", "Thick change: #410"],
  ];
  for (const [name, entry, law, line] of cases) assert.equal(fogSource(entry, law), line, name);
});

test("a scrub that reads slowly is dropped after Back to now or a later click", () => {
  const tickets = scrubTickets();
  const first = tickets.start();
  const second = tickets.start();
  assert.equal(tickets.live(first), false);
  assert.equal(tickets.live(second), true);
  tickets.cancel();
  assert.equal(tickets.live(second), false);
  assert.equal(tickets.live(tickets.start()), true);
});

test("the first frame floors a wide map at 50%, while Fit can frame it below 40%", () => {
  const wide = { x0: -2000, x1: 2000, y0: -100, y1: 100 };
  const area = { w: 864, h: 600 };
  const fitted = fitCamera(wide, area, 32);
  assert.deepEqual(firstCamera(wide, area, 32), { scale: 0.5, x: 1032, y: 82 });
  const small = { x0: 0, x1: 264, y0: 0, y1: 76 };
  assert.deepEqual(firstCamera(small, area, 32), { scale: 1.25, x: 267, y: 252.5 });
  assert.deepEqual(fitted, { scale: 0.2, x: 432, y: 300 });
  assert.deepEqual(zoomAt(fitted, 1.25, 432, 300), { scale: 0.25, x: 432, y: 300 });
});

test("the open live map retires its weekly brackets when the project has shown mist", () => {
  const week = {
    parts: {
      app: { lines: 2, dependents: 0, commits: [] },
      lib: { lines: 0, dependents: 0, commits: [] },
    },
    areas_changed: 1, commits_co_written: 0, session_parts_changed: 0, start: null,
  };
  const user = { positions: {}, tiers: {} };
  const fog = { first: null, processed: null, parts: {}, reads: {} };
  for (const { name, state, want } of [
    { name: "before tracking", state: { user }, want: ["app"] },
    { name: "before mist", state: { user: { ...user, fog } }, want: ["app"] },
    { name: "first mist", state: { user: { ...user, fog: { ...fog, misted: true } } }, want: [] },
  ]) {
    assert.deepEqual(liveWeekParts(state, week), want, name);
  }
});

test("map zoom crosses only the text thresholds and overview bands", () => {
  /** @type {[number, string, boolean?][]} */
  const bands = [
    [1, "detail"], [0.96, "detail"], [0.959, "captions"], [12 / 14, "captions"],
    [0.85, "overview-near"], [0.7, "overview-near"], [0.65, "overview-near"],
    [0.649, "overview-middle"], [0.5, "overview-middle"], [0.499, "overview-far"],
    [0.33, "overview-far"], [0.329, "overview-far-line"], [0.2, "overview-far-line"],
    [0.4, "overview-far", true], [0.399, "overview-far-line", true], [0.5, "overview-middle", true],
  ];
  for (const [scale, expected, zoneOpen = false] of bands) {
    assert.equal(zoomBand(scale, zoneOpen), expected, `at scale ${scale}, ${zoneOpen ? "a zone open" : "no zone open"}`);
  }
});

// Revealing never moves a part: `revealPan` is given no positions and returns only a camera.
test("revealing plates pans the camera just enough to bring them into the visible band", () => {
  const at = (x, scale = 1) => ({ scale, x, y: 40 });
  const band = { left: 0, right: 1300 };
  // Plates span 100..1300 in a 1300 wide band: panned left by the gutter that would be cut.
  assert.deepEqual(revealPan(at(0), 100, 1300, band, 32), at(-32));
  assert.deepEqual(revealPan(at(0), 100, 1000, band, 32), at(0), "already inside");
  assert.deepEqual(revealPan(at(-500), 100, 1000, band, 32), at(-68), "cut at the left");
  assert.deepEqual(revealPan(at(0), 83, 1350, band, 32), at(-66.5), "the gutter shrinks to the room there is");
  assert.deepEqual(revealPan(at(-500), 0, 1350, band, 32), at(-500), "wider than the band: left where it is");
  // Zoomed out to half, a span of 1000..2000 shows at 500..1000, cut by a sheet at 800.
  assert.deepEqual(revealPan(at(0, 0.5), 1000, 2000, { left: 0, right: 800 }, 32), at(-232, 0.5));
  // A panel over the left of the area: the part is panned right, clear of its edge.
  assert.deepEqual(revealPan(at(0), 100, 500, { left: 300, right: 1300 }, 32), at(232));
});

test("a PR brief takes the camera while it plays and closes back to the view it found", () => {
  const mine = { scale: 0.8, x: -120, y: 30 };
  const rig = cameraRig(mine);
  assert.equal(rig.move({ scale: 1.2, x: 10, y: 10 }), true, "Daniel moves his view");
  const found = rig.user();
  rig.lend({ scale: 1.35, x: 400, y: -90 });
  rig.lend({ scale: 1.1, x: 200, y: -40 });
  assert.deepEqual(rig.shown(), { scale: 1.1, x: 200, y: -40 }, "the brief's newest framing shows");
  assert.equal(rig.lent(), true);
  assert.equal(rig.move({ scale: 2, x: 0, y: 0 }), false, "a move during the brief is refused");
  assert.deepEqual(rig.giveBack(), found);
  assert.deepEqual(rig.shown(), { scale: 1.2, x: 10, y: 10, mode: "yours" });
  assert.equal(rig.lent(), false);
});

test("the parts' tab order reads the map top to bottom, then left to right, a row being plates within half a plate's height", () => {
  const at = {
    right: { x: 700, y: 210 },
    lower: { x: 100, y: 400 },
    left: { x: 100, y: 200 },
    // Dragged a little lower than "left", still on its row.
    middle: { x: 400, y: 200 + plateSize.h / 2 - 1 },
    top: { x: 900, y: 50 },
  };
  assert.deepEqual(readingOrder(at), ["top", "left", "middle", "right", "lower"]);
  // A plate a full half height lower starts the next row.
  assert.deepEqual(readingOrder({ a: { x: 500, y: 100 }, b: { x: 100, y: 100 + plateSize.h / 2 } }), ["a", "b"]);
  // The open frame and the shorter plate beside it share a row.
  const level = { zone: { x: 500, y: 100 }, part: { x: 100, y: 160 } };
  assert.deepEqual(readingOrder(level, { zone: frameSize(zoneGrid(["a", "b"])) }), ["part", "zone"]);
  assert.deepEqual(readingOrder({}), []);
});

// Spec #473, "The sheet's links and the drawing": one list of links on the sheet, one line per pair on the map.
/** @type {import("../../dist/map-model.js").MapLink[]} */
const pairLinks = [
  { id: "hook-server", from: "hook", to: "server", kind: "import" },
  { id: "server-hook", from: "server", to: "hook", kind: "http", reason: "The server asks the hook for its log." },
  { id: "server-window", from: "server", to: "window", kind: "file", reason: "The page reads the built bundle." },
  { id: "agents-hook", from: "agents", to: "hook" },
];

test("Talks to lists every link at either end of the part: the other end, the arrow's direction, the kind and the reason", () => {
  const names = { hook: "Hook", server: "Server", window: "Window", agents: "Agents" };
  assert.deepEqual(talksTo("server", pairLinks, (id) => names[id]), [
    { link: "hook-server", other: "Hook", out: false, kind: "import", reason: undefined },
    { link: "server-hook", other: "Hook", out: true, kind: "http", reason: "The server asks the hook for its log." },
    { link: "server-window", other: "Window", out: true, kind: "file", reason: "The page reads the built bundle." },
  ]);
  // A version 1 link has no kind; an actor is named like a part.
  assert.deepEqual(talksTo("hook", pairLinks, (id) => names[id]).at(-1), { link: "agents-hook", other: "Agents", out: false, kind: undefined, reason: undefined });
  assert.deepEqual(talksTo("gone", pairLinks, (id) => id), []);
});

test("a pair with an import link and a run-time link, in either direction, draws as one line holding both ids", () => {
  assert.deepEqual(linkLines(pairLinks), [
    { ids: ["hook-server", "server-hook"], from: "hook", to: "server" },
    { ids: ["server-window"], from: "server", to: "window" },
    { ids: ["agents-hook"], from: "agents", to: "hook" },
  ]);
  assert.deepEqual(linkLines([]), []);
});

test("the law marks on one line sit apart along it, 10px from one another, centred on its middle", () => {
  assert.deepEqual(markPoints({ x: 0, y: 0 }, { x: 100, y: 0 }, 1), [{ x: 50, y: 0 }]);
  assert.deepEqual(markPoints({ x: 0, y: 0 }, { x: 100, y: 0 }, 3), [{ x: 40, y: 0 }, { x: 50, y: 0 }, { x: 60, y: 0 }]);
  assert.deepEqual(markPoints({ x: 0, y: 100 }, { x: 0, y: 0 }, 2), [{ x: 0, y: 55 }, { x: 0, y: 45 }], "along the line's own direction");
  assert.deepEqual(markPoints({ x: 5, y: 5 }, { x: 5, y: 5 }, 2), [{ x: 5, y: 5 }, { x: 5, y: 5 }], "a line of no length keeps them at its point");
});

// The Map diff (#640): an added part is placed once and its spot saved, so it does not move after the merge; a ghost keeps the spot it had, and one
// that never had a spot is placed beside its links without saving it.
test("in a Map diff an added part's spot is saved on first draw, and a ghost uses its kept spot or an unsaved one", () => {
  const items = [{ id: "core" }, { id: "new" }, { id: "gone" }, { id: "never" }];
  const links = [{ from: "new", to: "core" }, { from: "never", to: "core" }];
  const saved = { core: { x: 500, y: 400 }, gone: { x: 900, y: 400 } };
  const { at, save } = placement(items, links, saved, ["gone", "never"]);
  assert.deepEqual(Object.keys(at).sort(), ["core", "gone", "never", "new"]);
  assert.deepEqual(at.gone, { x: 900, y: 400 }, "the ghost's kept spot");
  assert.deepEqual(Object.keys(save), ["new"], "only the added part is saved");
  assert.deepEqual(save.new, at.new);
  assert.ok(!overlaps(at.new, at.never) && !overlaps(at.never, at.core));
  // Drawn again with the added spot saved, nothing more is saved and the ghost lands where it did.
  const again = placement(items, links, { ...saved, ...save }, ["gone", "never"]);
  assert.deepEqual(again.save, {});
  assert.deepEqual(again.at.never, at.never);
});

test("a Map diff's line is found by its two ends either way round, and its parts' tags read as New, Gone and Edited", () => {
  /** @type {Pick<import("../../dist/types.js").MapDiff, "lines">} */
  const diff = { lines: [{ ends: ["core", "server"], change: "removed" }, { ends: ["a", "b"], change: "added" }] };
  assert.equal(lineTag(diff, "server", "core"), "removed");
  assert.equal(lineTag(diff, "a", "b"), "added");
  assert.equal(lineTag(diff, "a", "core"), undefined);
  assert.equal(lineTag(null, "a", "b"), undefined);
  assert.deepEqual(/** @type {const} */ (["added", "removed", "edited"]).map(tagWord), ["New", "Gone", "Edited"]);
});

// The scan screen's words (#753, "The free scan"; ticket #760).
test("the languages line names only unread languages that have imports", () => {
  /** @type {[string[], string | null][]} (unread, line) */
  const cases = [
    [["Kotlin"], "Kotlin: parts only, no links yet."],
    [["Kotlin", "Ruby"], "Kotlin and Ruby: parts only, no links yet."],
    [["HTML", "Shell"], null],
    [["CSS", "SQL", "Protobuf"], null],
    [["HTML", "Kotlin", "Shell"], "Kotlin: parts only, no links yet."],
    [[], null],
  ];
  for (const [unread, line] of cases) assert.equal(languagesLine(unread), line, JSON.stringify(unread));
});

test("a scan with no part names the folders it did not recognise, two at most", () => {
  const saw = (folder, extension, count) => ({ folder, extension, count });
  const lib = saw("lib/", "xyz", 42);
  /** @type {[ReturnType<typeof saw>[], string | null][]} (unrecognised, line) */
  const cases = [
    [[], null],
    [[lib], "The scan found no code it recognises: `lib/` holds 42 `.xyz` files"],
    [[lib, saw("", "abc", 1)], "The scan found no code it recognises: `lib/` holds 42 `.xyz` files and the root holds 1 `.abc` file"],
    [[lib, saw("src/", "abc", 3), saw("web/", "abc", 1)], "The scan found no code it recognises: `lib/` holds 42 `.xyz` files, `src/` holds 3 `.abc` files and 1 more folder holds others"],
    [[lib, saw("src/", "abc", 3), saw("web/", "abc", 1), saw("", "abc", 1)], "The scan found no code it recognises: `lib/` holds 42 `.xyz` files, `src/` holds 3 `.abc` files and 2 more folders hold others"],
  ];
  const wrong = cases.map(([seen, line]) => [unrecognisedLine(seen), line]).filter(([got, line]) => got !== line);
  assert.deepEqual(wrong, []);
});

test("whole durations round to minutes with a one-minute default for past stories", () => {
  /** @type {[number | null, string][]} */
  const cases = [[null, "about 1 min"], [65000, "about 1 min"], [120000, "about 2 min"], [30000, "about 30 s"]];
  for (const [ms, hint] of cases) assert.equal(draftTime(ms), hint);
});

test("a build's time is a range: 10 s and 4 s a part, or this machine's pace with the start as 2.5 parts, over and times 1.5", () => {
  // (parts, this machine's pace or none, what the head says). At 10 parts the ends are the pace times 8.33 and 18.75.
  /** @type {[number, number | null, string][]} */
  const cases = [
    [1, null, "about 10–30 s"],
    [4, null, "about 20–40 s"],
    [8, null, "about 30 s–2 min"],
    [15, null, "about 1–2 min"],
    [28, null, "about 1–4 min"],
    [60, null, "about 3–7 min"],
    // A pace learned from one build of 4 parts in 47 s.
    [15, 7231, "about 1–4 min"],
    // The upper end at 49.99 s and 50.01 s, then at 60 s and just past it.
    [10, 2666, "about 20–50 s"],
    [10, 2667, "about 20 s–1 min"],
    [10, 3200, "about 30 s–1 min"],
    [10, 3201, "about 30 s–2 min"],
    // The lower end just under 45 s, then at it.
    [10, 5399, "about 40 s–2 min"],
    [10, 5400, "about 1–2 min"],
    // The lower end at 60 s, and at 90 s.
    [10, 7200, "about 1–3 min"],
    [10, 10800, "about 2–4 min"],
    // So fast that an end falls under 10 s: the lower one, then both, said once.
    [10, 600, "about 10–20 s"],
    [10, 500, "about 10 s"],
  ];
  assert.deepEqual(cases.map(([parts, pace]) => [parts, pace, buildTime(parts, pace)]), cases);
});

test("a Map draft's part stands where its latest group not set aside does, a zone where the zone group does, and the progress line counts the parts and adds the zones' item", () => {
  const group = (parts, state, redraft = false, zones = [], undone = false) => ({ parts, zones, state, why: null, redraft, undone });
  const verdict = (id, flag) => ({ id: `part:${id}/purpose`, verdict: flag, why: "", summary: null, cites: [], flagged: flag !== "supported" });
  // (groups, verdicts, each part's stage, the progress line, zone web's stage): a redraft is the part's latest group, so it stands as that
  // group does; the zone group (#855) holds no part, so a part never stands as it does, and while it is not done the line adds its item.
  /** @type {[ReturnType<typeof group>[], Record<string, ReturnType<typeof verdict>>, string[], string, string?][]} */
  const cases = [
    [[group(["a", "b"], "writing"), group(["c"], "writing")], {}, ["writing", "writing", "writing"], "0 of 3 parts checked · 3 being written"],
    [[group(["a"], "done"), group(["b"], "checking"), group(["c"], "writer-failed")], { a: verdict("a", "supported") }, ["checked", "checking", "writer-failed"], "1 of 3 parts checked · 1 being checked · 1 failed"],
    [[group(["a", "b"], "done"), group(["c"], "reviewer-failed")], { a: verdict("a", "overreach"), b: verdict("b", "supported") }, ["flagged", "checked", "reviewer-failed"], "2 of 3 parts checked · 1 failed"],
    [[group(["a", "b", "c"], "done"), group(["b"], "writing", true)], { a: verdict("a", "supported"), c: verdict("c", "supported") }, ["checked", "redrafting", "checked"], "2 of 3 parts checked · 1 being written"],
    [[group(["a", "b", "c"], "done")], { a: verdict("a", "supported"), b: verdict("b", "supported"), c: verdict("c", "contradicted") }, ["checked", "checked", "flagged"], "3 of 3 parts checked"],
    // A redraft being checked, and a purpose its reviewer gave no verdict on.
    [[group(["a", "b", "c"], "done"), group(["b"], "checking", true)], { a: verdict("a", "supported"), b: verdict("b", "overreach") }, ["checked", "rechecking", "unchecked"], "1 of 3 parts checked · 1 being checked"],
    // A redraft that failed is set aside: c stands as its first group does, flagged.
    [[group(["a", "b", "c"], "done"), group(["c"], "writer-failed", true, [], true)], { a: verdict("a", "supported"), b: verdict("b", "supported"), c: verdict("c", "contradicted") }, ["checked", "checked", "flagged"], "3 of 3 parts checked"],
    [[group(["a", "b"], "done"), group(["c"], "writing"), group([], "waiting", false, ["web"])], { a: verdict("a", "supported"), b: verdict("b", "supported") }, ["checked", "checked", "writing"], "2 of 3 parts checked · 1 being written · zones wait for their parts", "waiting"],
    [[group(["a", "b"], "done"), group(["c"], "writer-failed"), group([], "waiting", false, ["web"])], { a: verdict("a", "supported"), b: verdict("b", "supported") }, ["checked", "checked", "writer-failed"], "2 of 3 parts checked · 1 failed · zones wait for their parts", "waiting"],
    [[group(["a", "b", "c"], "checking"), group([], "writing", false, ["web"])], {}, ["checking", "checking", "checking"], "0 of 3 parts checked · 3 being checked · zones being written", "writing"],
    [[group(["a", "b", "c"], "done"), group([], "checking", false, ["web"])], { a: verdict("a", "supported"), b: verdict("b", "supported"), c: verdict("c", "supported") }, ["checked", "checked", "checked"], "3 of 3 parts checked · zones being checked", "checking"],
    [[group(["a", "b", "c"], "done"), group([], "writer-failed", false, ["web"])], { a: verdict("a", "supported"), b: verdict("b", "supported"), c: verdict("c", "supported") }, ["checked", "checked", "checked"], "3 of 3 parts checked · zones failed", "writer-failed"],
    [[group(["a", "b", "c"], "done"), group([], "reviewer-failed", false, ["web"])], { a: verdict("a", "supported"), b: verdict("b", "supported"), c: verdict("c", "supported") }, ["checked", "checked", "checked"], "3 of 3 parts checked · zones failed", "reviewer-failed"],
    [[group(["a", "b", "c"], "done"), group([], "done", false, ["web"])], { a: verdict("a", "supported"), b: verdict("b", "supported"), c: verdict("c", "supported"), web: verdict("web", "supported") }, ["checked", "checked", "checked"], "3 of 3 parts checked", "checked"],
    [[group(["a", "b", "c"], "done"), group([], "done", false, ["web"])], { a: verdict("a", "supported"), b: verdict("b", "supported"), c: verdict("c", "supported"), web: { ...verdict("web", "overreach"), id: "zone:web/purpose" } }, ["checked", "checked", "checked"], "3 of 3 parts checked", "flagged"],
  ];
  for (const [groups, verdicts, stages, line, zone] of cases) {
    const draft = { map: "", groups, verdicts, rewritten: {}, settled: [], not_written: [], loose: [], ready: false, path: "/w/app/system-map.json", pr_muted: null };
    assert.deepEqual(["a", "b", "c"].map((id) => partStage(draft, id)), stages, JSON.stringify(groups));
    assert.equal(draftProgress(draft, ["a", "b", "c"]), line, JSON.stringify(groups));
    if (zone) assert.equal(partStage(draft, "web"), zone, JSON.stringify(groups));
  }
});

// The words a plate and its row say, and the strip's full and short words (#1474): `landed` are the parts whose own purpose is in the map.
test("what a Map draft's plates and rows say of each part, and the build strip's words", () => {
  const group = (parts, state, redraft = false, zones = [], undone = false) => ({ parts, zones, state, why: null, redraft, undone });
  const verdict = (id, flag) => ({ id: `part:${id}/purpose`, verdict: flag, why: "", summary: null, cites: [], flagged: flag !== "supported" });
  const flagged = verdict("a", "overreach");
  const checked = { a: verdict("a", "supported"), b: verdict("b", "supported"), c: verdict("c", "supported") };
  const first = (state, redraft = false) => group(["a", "b", "c"], state, redraft);
  // (groups, verdicts, settled, landed, each part's words, the strip); a settled part not in `landed` was emptied by the person.
  /** @type {[ReturnType<typeof group>[], Record<string, ReturnType<typeof verdict>>, string[], string[], string[], string[]][]} */
  const words = [
    [[first("writing")], {}, [], [], ["Being written…", "Being written…", "Being written…"], ["Reading your code", "Reading"]],
    [[group(["a", "b"], "checking"), group(["c"], "writing")], {}, [], ["a"], ["Being checked", "Not described", "Being written…"], ["Explore now · 1 of 3 described", "1/3"]],
    [[group(["a"], "writer-failed"), group(["b"], "reviewer-failed"), group(["c"], "writing")], {}, [], ["b"], ["Writing failed", "Checking failed", "Being written…"], ["Explore now · 1 of 3 described", "1/3"]],
    [[first("checking"), group([], "waiting", false, ["web"])], {}, ["a"], ["a", "b", "c"], ["Reviewed by you", "Being checked", "Being checked"], ["Explore now · checking in the background", "Checking"]],
    [[first("done")], { b: checked.b }, [], ["a", "b"], ["Not checked", "Checked", "Not described"], ["Explore now · checking in the background", "Checking"]],
    [[first("done"), group(["a"], "writing", true)], { ...checked, a: flagged }, [], ["a", "b", "c"], ["Being corrected", "Checked", "Checked"], ["Explore now · checking in the background", "Checking"]],
    [[first("done"), group(["a"], "checking", true)], { ...checked, a: flagged }, [], ["a", "b", "c"], ["Being corrected", "Checked", "Checked"], ["Explore now · checking in the background", "Checking"]],
    [[first("done"), group(["a"], "checking", true)], { b: checked.b, c: checked.c }, [], ["a", "b", "c"], ["Being shortened", "Checked", "Checked"], ["Explore now · checking in the background", "Checking"]],
    [[first("done"), group(["a"], "checking", true)], { ...checked, a: flagged }, ["a"], ["a", "b", "c"], ["Reviewed by you", "Checked", "Checked"], ["Explore now · checking in the background", "Checking"]],
    [[first("done")], { ...checked, a: flagged }, [], ["a", "b", "c"], ["Flagged: overreach", "Checked", "Checked"], ["Explore now · checking in the background", "Checking"]],
    // The person's edit emptied a's flagged purpose: it is theirs all the same.
    [[first("done")], { ...checked, a: flagged }, ["a"], ["b", "c"], ["Reviewed by you", "Checked", "Checked"], ["Explore now · checking in the background", "Checking"]],
    // Their writer left c out, and the check of the two it wrote failed.
    [[first("reviewer-failed")], {}, [], ["a", "b"], ["Checking failed", "Checking failed", "Not described"], ["Explore now · checking in the background", "Checking"]],
    // A correction while c's first writer still runs takes nothing off the count.
    [[group(["a", "b"], "done"), group(["a"], "writing", true), group(["c"], "writing")], { ...checked, a: flagged }, [], ["a", "b"], ["Being corrected", "Checked", "Being written…"], ["Explore now · 2 of 3 described", "2/3"]],
    // Every writer failed: nothing is described, so nothing can be explored yet.
    [[first("writer-failed")], {}, [], [], ["Writing failed", "Writing failed", "Writing failed"], ["Reading your code", "Reading"]],
  ];
  for (const [groups, verdicts, settled, landed, said, strip] of words) {
    const draft = { map: "", groups, verdicts, rewritten: {}, settled, not_written: [], loose: [], ready: false, path: "/w/app/system-map.json", pr_muted: null };
    const parts = ["a", "b", "c"].map((id) => part(id, { purpose: landed.includes(id) ? "Does it." : settled.includes(id) ? "" : "Not yet described." }));
    assert.deepEqual(parts.map((each) => draftWords(draft, each.id, described(each))[1]), said, JSON.stringify(groups));
    assert.deepEqual(stripWords(draft, parts), strip, JSON.stringify(groups));
  }
});

test("First map keeps rewrites and zones in Double-checking and finishes even with loose files", () => {
  const group = (parts, state, redraft = false, zones = [], undone = false) => ({ parts, zones, state, why: null, redraft, undone });
  // (groups, loose files, ready, the step line).
  /** @type {[ReturnType<typeof group>[], string[], boolean, string | null][]} */
  const cases = [
    [[group(["a", "b"], "writing"), group(["c"], "writing")], [], false, "Reading your code"],
    [[group(["a", "b", "c"], "checking")], [], false, "Double-checking"],
    [[group(["a", "b"], "checking"), group(["c"], "writing")], [], false, "Writing"],
    [[group(["a", "b", "c"], "done"), group(["b"], "writing", true)], [], false, "Double-checking"],
    [[group(["a", "b", "c"], "done"), group(["b"], "checking", true)], [], false, "Double-checking"],
    [[group(["a", "b", "c"], "done"), group([], "writing", false, ["web"])], [], false, "Double-checking"],
    [[group(["a", "b", "c"], "done"), group([], "checking", false, ["web"])], [], false, "Double-checking"],
    // A redraft set aside no longer runs.
    [[group(["a", "b", "c"], "done"), group(["b"], "writing", true, [], true)], [], true, "Saving your map"],
    [[group(["a", "b"], "done"), group(["c"], "writer-failed")], [], false, "Double-checking"],
    [[group(["a", "b", "c"], "done")], ["README.md", "docs/x.md"], true, "Saving your map"],
    [[group(["a", "b", "c"], "done")], ["README.md"], true, "Saving your map"],
    [[group(["a", "b", "c"], "done")], [], true, "Saving your map"],
  ];
  for (const [groups, loose, ready, line] of cases) {
    const draft = { map: "", groups, verdicts: {}, rewritten: {}, settled: [], not_written: [], loose, ready, path: "/w/app/system-map.json", pr_muted: null };
    assert.equal(progressRun()(draft.groups, {}, 0).phase, line, JSON.stringify(groups));
  }
});

test("the loose files are offered by top-level folder, a folder with no code suggested to leave out, and leaving out muted where it would take a part's files", () => {
  const parts = [{ name: "App", paths: ["src/app/"] }, { name: "Lib", paths: ["src/lib/"] }, { name: "Docs", paths: ["docs/guide.md"] }];
  const root = "Leaving out the root would leave out the whole repository";
  /** @type {[string[], { name: string, paths: string[] }[], [string, number, string | null, boolean][]][]} */
  const cases = [
    // One row a top-level folder, however deep its files sit; the root's own files are one row too.
    [["src/index.ts", "src/x/deep/y.ts", "README.md"], [], [["Root files", 0, root, false], ["src", 2, null, false]]],
    // A folder with no code is suggested to leave out, hidden ones too; one code file keeps a folder among the code.
    [[".claude/settings.json", ".claude/skills/a/s.md", "assets/icon.png", "tool/run.sh", "tool/notes.md"], [], [[".claude", 0, null, true], ["assets", 0, null, true], ["tool", 1, null, false]]],
    // Code is what the scan counts as code: an .html folder is code, and a script in a hidden folder is not, as the scan does not read it.
    [[".github/scripts/x.sh", "web/index.html"], [], [[".github", 0, null, true], ["web", 1, null, false]]],
    // Leaving out a folder that holds a part's path is muted, and never suggested; the server refuses it too.
    [["src/index.ts", "docs/api.md", "wiki/a.md"], parts, [["docs", 0, "Leaving out docs/ would leave out the files of Docs", false], ["src", 1, "Leaving out src/ would leave out the files of App and Lib", false], ["wiki", 0, null, true]]],
  ];
  for (const [files, held, rows] of cases) {
    const areas = looseAreas(files, held);
    assert.deepEqual(areas.map((a) => [a.label, a.code, a.muted, a.leave]), rows, JSON.stringify(files));
    assert.deepEqual(areas.flatMap((a) => a.files).sort(), [...files].sort(), "every file is in one row");
  }
  // The folders Ignore left out are the skeleton's ignored ones that are not the copies the scan asks about, which keep their checkboxes.
  const scan = { map: JSON.stringify({ ignored: ["vendor/", "wiki/", ".claude/"] }), ignore_candidates: [{ path: "vendor/", ticked: true }, { path: "copy/", ticked: false }] };
  assert.deepEqual(ignoredFolders(scan), [".claude/", "wiki/"]);
  assert.deepEqual(ignoredFolders({ map: JSON.stringify({ parts: [] }), ignore_candidates: [] }), []);
});

test("the copy-prompt carries the skeleton, asks for zone text when zoned without asking for laws, and requires a passing map check", () => {
  const flat = { version: 2, parts: [{ id: "app", paths: ["src/app/"] }], links: [] };
  // A Split made a zone (spec #855): its caption and purpose are the placeholders, written from its parts.
  const zoned = { ...flat, parts: [{ id: "core", paths: ["src/lib/core/"], zone: "lib" }, { id: "net", paths: ["src/lib/net/"], zone: "lib" }], zones: [{ id: "lib", name: "Lib", caption: "Not yet described", purpose: "Not yet described." }] };
  const zoneAsk = /For each zone, write a caption of a few words and a purpose of one or two sentences from its parts' names and purposes/;
  /** @type {[string, object, boolean][]} (case, skeleton, asks for the zones' text) */
  const cases = [
    ["no zones", flat, false],
    ["a zone", zoned, true],
  ];
  for (const [name, file, asks] of cases) {
    const skeleton = JSON.stringify(file);
    const prompt = scanPrompt(skeleton, "/w/main");
    assert.ok(prompt.includes(JSON.stringify(JSON.parse(skeleton), null, 2)), name);
    assert.ok(prompt.includes("`.plotkeeper/system-map.json` in this repository's main checkout, `/w/main`."), `${name}: ${prompt}`);
    assert.ok(prompt.includes("run `plotkeeper map check --map .plotkeeper/system-map.json`, or `npx -y --fetch-retries=0 plotkeeper map check --map .plotkeeper/system-map.json` if plotkeeper is not installed, and fix what it reports until it passes."), name);
    assert.ok(prompt.includes("If neither can run in your sandbox, say so and ask the user to run it."), name);
    assert.equal(zoneAsk.test(prompt), asks, `${name}: ${prompt}`);
    assert.doesNotMatch(prompt.split("\n\n")[0], /\blaws?\b/i, name);
  }
});

// Zones (spec #834, ticket #839): a part names its zone by id; the map's `zones` list says which zones there are.
test("a part is in a zone only when the map's zones list holds it, so a free-text zone with no list groups nothing", () => {
  const zoned = { version: 2, parts: [part("a", { zone: "srv" }), part("b", { zone: "srv" }), part("c", { zone: "nowhere" }), part("d")], actors: [], links: [], laws: [] };
  /** @type {[string, object, string[], Record<string, string>][]} (case, file, zone ids, each part's zone) */
  const cases = [
    ["a zones list", { ...zoned, zones: [{ id: "srv", name: "Server crate", caption: "The Rust server", purpose: "Serves the page." }] }, ["srv"], { a: "srv", b: "srv" }],
    ["free-text zones and no list (the chery maps)", zoned, [], {}],
  ];
  for (const [name, file, ids, of] of cases) {
    const map = parseMap(JSON.stringify(file));
    assert.equal(map.ok, true, name);
    assert.deepEqual(map.zones.map((zone) => zone.id), ids, name);
    assert.deepEqual({ ...zoneOf(map) }, of, name);
  }
});

test("the zone lookups hold only part ids, so a part named like an Object member is never read as zoned", () => {
  const ids = ["constructor", "toString", "__proto__"];
  const map = parseMap(JSON.stringify({ version: 2, parts: ids.map((id) => part(id)), actors: [], links: [], laws: [], zones: [] }));
  assert.equal(map.ok, true);
  const layout = placement(ids.map((id) => ({ id })), [], {}, [], [{ id: "srv", parts: ["server"] }]);
  const spot = (at, id) => Object.hasOwn(at, id) && Number.isFinite(at[id].x) && Number.isFinite(at[id].y);
  const running = { id: "s", state: "running", project: "/w/p", cwd: "/w/p", unseen: false, agents: [], last_step: null };
  /** @type {any} A session with only the fields the agents on the map read. */
  const touching = { ...running, turns: [{ started_at: 0, ended_at: 1, files: { files: [{ path: "x.rs", agent: null }], merged: 0 } }] };
  const here = (id) => agentsOn(standing([touching], { "x.rs": [id] }, {}, 2, [id]).agents, [id]);
  // A sheet of a part with no fog, on a map where another part is fogged and has a catch-up waiting: none of it is the part's.
  const all = (node) => [node, ...node.childNodes.filter((child) => child instanceof El).flatMap(all)];
  const classed = (node, name) => all(node).filter((each) => each.className.split(" ").includes(name));
  const entry = { commit: "a".repeat(40), strength: "thick", pr: 601, why: ["paths"] };
  const offer = { kind: "catch-up", ready: false, writing: true, failed: false, outline: null };
  const sheet = (id) => {
    /** @type {any} The view with only what the sheet reads. */
    const view = {
      project: "/w/p", scrub: null, positions: {}, slots: {}, zoneOf: {}, open: new Set(), inside: {}, diff: null,
      doc: { parts: [part(id), part("store")], actors: [], links: [], laws: [], zones: [] },
      state: { source: null, user: { tiers: {}, fog: { parts: { store: [entry] } } }, ratify: [], ci: null, fog: { store: "thick" }, stale: {}, stale_why: {}, catch_ups: { store: offer }, law_patches: [] },
    };
    return sheetCard(view, part(id)).card;
  };
  /** @type {[string, (id: string) => boolean][]} (case, whether the part `id` is misread through `Object.prototype`) */
  const cases = [
    ["zoneOf's lookup", (id) => id in zoneOf(map)],
    // A zoned part is drawn in its zone's place, so an unzoned one is placed on a spot of its own.
    ["placement's layout", (id) => !spot(layout.at, id)],
    // A part in a closed zone is drawn in its zone's place, and one in an open zone at its spot in the frame: each its own key, `at`'s
    // prototype untouched.
    ["a closed zone's part", (id) => {
      const { at } = placement([{ id }], [], {}, [], [{ id: "z", parts: [id] }]);
      return Object.getPrototypeOf(at) !== Object.prototype || !Object.hasOwn(at, id) || at[id] !== at.z;
    }],
    ["an open zone's part", (id) => {
      const at = { z: { x: 500, y: 300 } };
      openAt(at, ["z"], { z: zoneGrid([id]) });
      // A one-part frame is 320 by 152, its part 86 px below its top: 10 px below the zone's spot.
      return Object.getPrototypeOf(at) !== Object.prototype || !Object.hasOwn(at, id) || at[id].y !== 310;
    }],
    ["a zone's grid", (id) => !spot(insideSpots([id]).added, id)],
    ["the agents on a part", (id) => { try { return here(id).length !== 1; } catch { return true; } }],
    ["the catch-up card", (id) => { try { return classed(sheet(id), "catch-up-word")[0]?.text !== "Caught up"; } catch { return true; } }],
  ];
  for (const [name, misread] of cases) for (const id of ids) assert.equal(misread(id), false, `${name}: ${id}`);
});

// Two zones: srv holds server and install, win holds page and sheet; hook stands alone, and agents is an actor.
const zones = { server: "srv", install: "srv", page: "win", sheet: "win" };
/** @type {import("../../dist/map-model.js").MapLink[]} */
const zoneLinks = [
  { id: "page-server", from: "page", to: "server", kind: "http", reason: "The page asks the server." },
  { id: "server-sheet", from: "server", to: "sheet", kind: "file", reason: "The server serves the bundle." },
  { id: "install-page", from: "install", to: "page", kind: "import" },
  { id: "install-server", from: "install", to: "server", kind: "import" },
  { id: "hook-server", from: "hook", to: "server", kind: "http", reason: "The hook posts events." },
  { id: "agents-hook", from: "agents", to: "hook" },
];

test("at rest every part end is drawn as its zone: a pair of zones is one line holding every link of any kind and direction, and a link inside one zone draws none", () => {
  assert.deepEqual(rolledLines(zoneLinks, zones), [
    { ids: ["page-server", "server-sheet", "install-page"], from: "win", to: "srv" },
    { ids: ["hook-server"], from: "hook", to: "srv" },
    { ids: ["agents-hook"], from: "agents", to: "hook" },
  ]);
  // With no zones, the lines are today's, one per pair of parts.
  assert.deepEqual(rolledLines(pairLinks, {}), linkLines(pairLinks));
});

test("the focused plate's own links are drawn each alone, between the ends shown: a zone's are its parts' links that leave it, and an open zone's parts are ends of their own", () => {
  const drawn = (focus, open) => focusLines(zoneLinks, zones, focus, new Set(open)).map(({ link, from, to }) => [link.id, from, to]);
  /** @type {[string | null, string[], string[][]][]} (the plate in focus, the zones open, each focus line as [link, drawn from, drawn to]) */
  const cases = [
    ["srv", [], [["page-server", "win", "srv"], ["server-sheet", "srv", "win"], ["install-page", "srv", "win"], ["hook-server", "hook", "srv"]]],
    ["hook", [], [["hook-server", "hook", "srv"], ["agents-hook", "agents", "hook"]]],
    // A part inside a closed zone (its sheet opened from elsewhere): its links, drawn from its zone; the one inside the zone draws none.
    ["install", [], [["install-page", "srv", "win"]]],
    [null, [], []],
    // srv open (ticket #840): its header's links run from its parts; a part in it draws its links to the parts beside it too.
    ["srv", ["srv"], [["page-server", "win", "server"], ["server-sheet", "server", "win"], ["install-page", "install", "win"], ["hook-server", "hook", "server"]]],
    ["install", ["srv"], [["install-page", "install", "win"], ["install-server", "install", "server"]]],
    ["install", ["srv", "win"], [["install-page", "install", "page"], ["install-server", "install", "server"]]],
  ];
  for (const [focus, open, lines] of cases) assert.deepEqual(drawn(focus, open), lines, `${focus} with ${open.join() || "none"} open`);
});

test("a zone's parts sit on its grid, 32 px across and 40 px down inside its padding and header, and its open frame's size is theirs", () => {
  // Each part's centre, relative to the frame's corner: 28 px of padding at the sides and foot, a 48 px header.
  assert.deepEqual(zoneGrid(["a", "b", "c"]), { a: { x: 160, y: 86 }, b: { x: 456, y: 86 }, c: { x: 160, y: 202 } });
  /** @type {[string[], { w: number, h: number }][]} (the zone's parts, its open frame's size) */
  const cases = [
    [["a", "b", "c"], { w: 616, h: 268 }],
    [["a", "b"], { w: 616, h: 152 }],
    [["a", "b", "c", "d", "e"], { w: 912, h: 268 }],
    [["a"], { w: 320, h: 152 }],
  ];
  for (const [parts, size] of cases) assert.deepEqual(frameSize(zoneGrid(parts)), size, parts.join());
});

test("a part with no spot inside its zone goes on the zone's grid, on the first slot clear of the spots kept, and the frame reaches its farthest part", () => {
  /** @type {[string, string[], Record<string, { x: number, y: number }>, Record<string, { x: number, y: number }>, string[], { w: number, h: number }][]} */
  const cases = [
    // (case, the zone's parts, the spots kept inside it, each part's spot, the spots placed, the open frame's size)
    ["none kept: the grid", ["a", "b", "c"], {}, { a: { x: 160, y: 86 }, b: { x: 456, y: 86 }, c: { x: 160, y: 202 } }, ["a", "b", "c"], { w: 616, h: 268 }],
    ["all kept, one moved far inside", ["a", "b"], { a: { x: 900, y: 400 }, b: { x: 160, y: 86 } }, { a: { x: 900, y: 400 }, b: { x: 160, y: 86 } }, [], { w: 1060, h: 466 }],
    ["a new part takes the first free slot", ["a", "b", "c"], { a: { x: 160, y: 86 }, b: { x: 456, y: 86 } }, { a: { x: 160, y: 86 }, b: { x: 456, y: 86 }, c: { x: 160, y: 202 } }, ["c"], { w: 616, h: 268 }],
    ["its own slot taken by a moved part", ["a", "b"], { a: { x: 456, y: 86 } }, { a: { x: 456, y: 86 }, b: { x: 160, y: 86 } }, ["b"], { w: 616, h: 152 }],
  ];
  for (const [name, parts, kept, spots, placed, size] of cases) {
    const { at, added } = insideSpots(parts, kept);
    assert.deepEqual(at, spots, name);
    assert.deepEqual(Object.keys(added), placed, name);
    assert.deepEqual(frameSize(at), size, name);
  }
});

test("an open zone's parts sit in the world at its frame's corner plus their spots inside it, the frame centred on the zone's spot", () => {
  const inside = zoneGrid(["a", "b"]);
  // The frame is 616 by 152, so its corner is 308 left of and 76 above the zone's spot.
  const spot = { x: 700, y: 400 };
  const centers = { a: { x: 552, y: 410 }, b: { x: 848, y: 410 } };
  assert.deepEqual(openSpots(spot, inside), centers);
});

test("a part resized inside an open zone from any side: the opposite side stays still, the frame follows and the other part keeps its place", () => {
  const inside = zoneGrid(["a", "b"]);
  // The frame is 616 by 152, centred on (700, 400): a's box is 420 to 684 across and 372 to 448 down, and b's centre is (848, 410).
  /** @type {[string, { x: number, y: number }, { w: number, h: number }, { x: number, y: number }, { x: number, y: number }, { x: number, y: number }, { w: number, h: number }][]} */
  const cases = [
    // (the side dragged, how far a's centre moves, a's size then, the zone's spot then, a's and b's spots inside the frame, the frame's size)
    ["left", { x: -50, y: 0 }, { w: 364, h: 76 }, { x: 650, y: 400 }, { x: 210, y: 86 }, { x: 556, y: 86 }, { w: 716, h: 152 }],
    ["right", { x: 50, y: 0 }, { w: 364, h: 76 }, { x: 700, y: 400 }, { x: 210, y: 86 }, { x: 456, y: 86 }, { w: 616, h: 152 }],
    ["top", { x: 0, y: -20 }, { w: 264, h: 116 }, { x: 700, y: 380 }, { x: 160, y: 106 }, { x: 456, y: 126 }, { w: 616, h: 192 }],
    ["bottom", { x: 0, y: 20 }, { w: 264, h: 116 }, { x: 700, y: 420 }, { x: 160, y: 106 }, { x: 456, y: 86 }, { w: 616, h: 192 }],
    ["top left", { x: -50, y: -20 }, { w: 364, h: 116 }, { x: 650, y: 380 }, { x: 210, y: 106 }, { x: 556, y: 126 }, { w: 716, h: 192 }],
    ["left, narrower", { x: 25, y: 0 }, { w: 214, h: 76 }, { x: 700, y: 400 }, { x: 185, y: 86 }, { x: 456, y: 86 }, { w: 616, h: 152 }],
  ];
  for (const [side, shift, a, spot, aInside, bInside, frame] of cases) {
    const resized = resizeInside({ x: 700, y: 400 }, inside, "a", shift, {}, { a });
    assert.deepEqual(resized, { spot, inside: { a: aInside, b: bInside } }, side);
    assert.deepEqual(frameSize(resized.inside, { a }), frame, side);
    assert.deepEqual(openSpots(resized.spot, resized.inside, { a }), { a: { x: 552 + shift.x, y: 410 + shift.y }, b: { x: 848, y: 410 } }, side);
  }
});

test("dragging a part inside an open zone: the frame grows past its right and bottom edge, holds the part at its left and top, and its corner stays still", () => {
  const inside = zoneGrid(["a", "b"]);
  // The frame is 616 by 152, centred on (700, 400): its corner is (392, 324), and a's centre is (552, 410) in the world.
  /** @type {[string, { x: number, y: number }, { x: number, y: number }, { w: number, h: number }][]} */
  const cases = [
    // (edge, where the pointer puts a's centre in the world, a's spot then inside the frame, the frame's size then)
    ["inside the frame", { x: 600, y: 420 }, { x: 208, y: 96 }, { w: 616, h: 162 }],
    ["past the right edge", { x: 1100, y: 410 }, { x: 708, y: 86 }, { w: 868, h: 152 }],
    ["past the bottom edge", { x: 552, y: 700 }, { x: 160, y: 376 }, { w: 616, h: 442 }],
    ["past the left edge", { x: 100, y: 410 }, { x: 160, y: 86 }, { w: 616, h: 152 }],
    ["past the top edge", { x: 552, y: 100 }, { x: 160, y: 86 }, { w: 616, h: 152 }],
  ];
  for (const [edge, to, spot, size] of cases) {
    const moved = arrangeInside({ x: 700, y: 400 }, inside, "a", to);
    assert.deepEqual(moved.inside.a, spot, edge);
    assert.deepEqual(moved.inside.b, inside.b, `${edge}: the other part stays`);
    assert.deepEqual(frameSize(moved.inside), size, edge);
    // The frame grows from its right and bottom: its corner does not move.
    assert.deepEqual({ x: moved.spot.x - size.w / 2, y: moved.spot.y - size.h / 2 }, { x: 392, y: 324 }, `${edge}: the corner`);
    assert.deepEqual(openSpots(moved.spot, moved.inside).a.x - spot.x, 392, edge);
  }
  // The leftmost child and the taller child impose different limits on a shared delta.
  const children = { a: { x: 220, y: 150 }, b: { x: 510, y: 115 } };
  const sizes = { b: { w: 300, h: 114 } };
  const frame = frameSize(children, sizes);
  const moved = arrangeInside({ x: frame.w / 2, y: frame.h / 2 }, children, "b", { x: 0, y: 0 }, sizes, ["a", "b"]);
  assert.deepEqual(moved.inside, { a: { x: 160, y: 140 }, b: { x: 450, y: 105 } });
});

test("a zone's reserved rectangle follows the spots saved inside it", () => {
  const items = [{ id: "server", zone: "srv" }, { id: "install", zone: "srv" }, { id: "hook" }];
  const grown = { server: { x: 160, y: 86 }, install: { x: 1500, y: 86 } };
  const saved = { srv: { x: 700, y: 400 } };
  const size = frameSize(grown);
  assert.equal(size.w, 1660);
  const { at } = placement(items, [], saved, [], [{ id: "srv", parts: ["server", "install"], inside: grown }]);
  assert.ok(Math.abs(at.hook.x - 700) >= (size.w + plateSize.w) / 2 + 52 || Math.abs(at.hook.y - 400) >= (size.h + plateSize.h) / 2 + 52, JSON.stringify(at.hook));
});

test("opening flies the frame and each part out of the closed plate's rectangle, and folding flies the plate in from the frame's", () => {
  const inside = zoneGrid(["a", "b"]);
  const plate = { x: 700, y: 400, w: 264, h: 76 };
  const frame = { x: 700, y: 400, w: 616, h: 152 };
  assert.deepEqual(flights("srv", { x: 700, y: 400 }, inside, true), [
    { id: "srv", from: plate, to: frame },
    { id: "a", from: plate, to: { x: 552, y: 410, w: 264, h: 76 } },
    { id: "b", from: plate, to: { x: 848, y: 410, w: 264, h: 76 } },
  ]);
  assert.deepEqual(flights("srv", { x: 700, y: 400 }, inside, false), [{ id: "srv", from: frame, to: plate }]);
});

test("a zone starts at the centre of its parts' saved spots; what has no spot is placed clear of every plate and every zone's reserved rectangle, 52 px apart", () => {
  // The actor agents names srv as its zone, which an actor cannot be in: a zone holds the parts it lists only.
  const items = ["server", "install", "page", "sheet", "hook", "agents", "loose"].map((id) => ({ id, ...(zones[id] ? { zone: zones[id] } : id === "agents" ? { zone: "srv" } : {}) }));
  const zoneList = [{ id: "srv", parts: ["server", "install"] }, { id: "win", parts: ["page", "sheet"] }];
  const saved = { server: { x: 500, y: 400 }, install: { x: 900, y: 400 }, hook: { x: 700, y: 700 } };
  const { at, save } = placement(items, zoneLinks, saved, [], zoneList);
  assert.deepEqual(at.srv, { x: 700, y: 400 }, "the centre of its parts' old spots");
  assert.deepEqual(Object.keys(save).sort(), ["agents", "loose", "srv", "win"], "a zone's parts are never saved by the map's placement");
  // A part in a closed zone is drawn as its zone.
  assert.deepEqual([at.server, at.install, at.page, at.sheet], [at.srv, at.srv, at.win, at.win]);
  // Every two top-level items keep 52 px between them, a zone reserving its open frame.
  const size = { srv: frameSize(zoneGrid(["server", "install"])), win: frameSize(zoneGrid(["page", "sheet"])) };
  const box = (id) => size[id] ?? plateSize;
  const top = ["srv", "win", "hook", "agents", "loose"];
  for (const [i, a] of top.entries()) {
    for (const b of top.slice(i + 1)) {
      const clear = Math.abs(at[a].x - at[b].x) >= (box(a).w + box(b).w) / 2 + 52 || Math.abs(at[a].y - at[b].y) >= (box(a).h + box(b).h) / 2 + 52;
      assert.ok(clear, `${a} at ${JSON.stringify(at[a])} and ${b} at ${JSON.stringify(at[b])}`);
    }
  }
  // A past commit's map (a scrub) is read-only: its zones are drawn closed, where they would be, and nothing is saved.
  const past = placement(items, zoneLinks, saved, [...items.map((item) => item.id), "srv", "win"], zoneList);
  assert.deepEqual(past.save, {});
  assert.deepEqual([past.at.srv, past.at.win], [at.srv, at.win]);
});

// The zones' map drawn on an svg layer: srv and win closed, hook and the actor agents alone, and a law on install-page (across the zones)
// and one on install-server (inside srv). `lines` draws it with a focus and gives each line as [its links, drawn from, its mark, its
// class]; `diamonds` gives each law diamond's mark and transform.
function zoneDrawing() {
  /** @type {import("../../dist/map-model.js").Law[]} */
  const laws = [
    { id: "pages-installed", on: "install-page", backing: "check", text: "The installer writes the page." },
    { id: "install-first", on: "install-server", backing: "trust", text: "Installed before it serves." },
  ];
  const parts = ["server", "install", "page", "sheet", "hook"].map((id) => part(id));
  const positions = { srv: { x: 700, y: 400 }, win: { x: 300, y: 400 }, hook: { x: 700, y: 700 }, agents: { x: 1100, y: 700 } };
  for (const [id, zone] of Object.entries(zones)) positions[id] = positions[zone];
  const view = /** @type {import("../../dist/map.js").MapView} */ (/** @type {unknown} */ ({
    doc: { parts, actors: [{ id: "agents", name: "Agents" }], links: zoneLinks, laws, zones: [] }, positions, diff: null, zoneOf: zones, open: new Set(), inside: {}, exact: new Set(),
  }));
  const layer = new El("svg");
  /** @type {(focus: string | null) => string[][]} */
  const lines = (focus) => {
    drawLinks(layer, view, focus);
    return layer.childNodes.filter((node) => node.tag === "line").map((line) => ["data-link", "data-from", "data-mark", "class"].map((name) => line.getAttribute(name)));
  };
  const diamonds = () => layer.childNodes.filter((node) => node.tag === "rect").map((node) => [node.getAttribute("data-mark"), node.getAttribute("transform")]);
  return { view, positions, layer, lines, diamonds };
}

test("the lines at rest end at the zones and carry their member links' ids and law diamonds; a focused plate's own links are drawn exactly and the rest dim", () => {
  const { view, positions, layer, lines, diamonds } = zoneDrawing();
  const rest = [
    ["page-server server-sheet install-page", "win", "line:srv|win"],
    ["hook-server", "hook", "line:hook|srv"],
    ["agents-hook", "agents", "line:agents|hook"],
  ];
  assert.deepEqual(lines(null), rest.map((line) => [...line, "link"]));
  // The rolled line carries the diamond of the law on its member link; the law on the link inside srv shows none at rest.
  assert.deepEqual(diamonds().map(([id]) => id), ["law:pages-installed"]);
  // Pointing at srv: its own links, each alone with its own id, its part ends' `data-from` and `data-mark`, brighter; the rest dim.
  assert.deepEqual(lines("srv"), [
    ...rest.map((line) => [...line, "link dim"]),
    ["page-server", "page", "line:page|server", "link focus"],
    ["server-sheet", "server", "line:server|sheet", "link focus"],
    ["install-page", "install", "line:install|page", "link focus"],
    ["hook-server", "hook", "line:hook|server", "link focus"],
  ]);
  // A focus line runs rim to rim between the plates drawn: page-server from win's right edge to srv's left one.
  const exact = layer.childNodes.find((node) => node.getAttribute("data-link") === "page-server");
  assert.deepEqual(["x1", "y1", "x2", "y2"].map((name) => exact.getAttribute(name)), ["432", "400", "568", "400"]);
  // While a brief plays (spec #834, "PR briefs and the Map diff"), srv and win opened for it: each link it draws exactly that has an end in a
  // zone is a line of its own between its parts, its own id, its first end's `data-from`, the diff's tag and its part-keyed mark. A link
  // with no end in a zone is drawn exactly by its line at rest already.
  Object.assign(view, {
    open: new Set(["srv", "win"]),
    positions: { ...positions, server: { x: 600, y: 400 }, install: { x: 900, y: 400 }, page: { x: 200, y: 400 }, sheet: { x: 400, y: 600 } },
    diff: { parts: {}, zones: {}, actors: {}, laws: {}, lines: [{ ends: ["install", "server"], change: "added" }] },
    exact: new Set(["install-server", "page-server", "agents-hook"]),
  });
  assert.deepEqual(lines(null), [
    ...rest.map((line) => [...line, "link"]),
    ["page-server", "page", "line:page|server", "link exact"],
    ["install-server", "install", "line:install|server", "link exact d-added"],
  ]);
  const inside = layer.childNodes.find((node) => node.getAttribute("data-link") === "install-server");
  assert.deepEqual(["x1", "y1", "x2", "y2"].map((name) => inside.getAttribute(name)), ["768", "400", "732", "400"], "install's left rim to server's right one");
  // The law on install-server, a link inside srv, has no line at rest: it shows on that exact line, about its middle, and the rolled line
  // keeps its own law's.
  const marked = () => [diamonds().map(([id]) => id), diamonds()[1]];
  const onInside = [["law:pages-installed", "law:install-first"], ["law:install-first", "translate(750 400) rotate(45)"]];
  assert.deepEqual(marked(), onInside);
  // Focusing install while the brief plays draws install-server as its focus line too: its law keeps one diamond, the exact line's.
  lines("install");
  assert.deepEqual(marked(), onInside);
  // And on a focused plate's exact line once the brief is gone.
  Object.assign(view, { diff: null, exact: new Set() });
  assert.deepEqual(lines("install").slice(rest.length), [
    ["install-page", "install", "line:install|page", "link focus"],
    ["install-server", "install", "line:install|server", "link focus"],
  ]);
  assert.deepEqual(marked(), onInside);
});

// The panel closes as the part sheet does (spec #1035): on a click, a press that moved 4 px or less, outside it and what works beside it.
test("a click closes the open panel unless it lands in the panel or in what works beside it; a drag never does", () => {
  const press = (panel, moved, ...inside) => pressClosesPanel(panel, (selector) => inside.includes(selector), moved);
  /** @type {[string, any, number, string[], boolean][]} */
  const rows = [
    ["a click on the map's background, or any other place", story("s1"), 0, [], true],
    ["a click that moved 4 px", story("s1"), 4, [], true],
    ["nothing to close", null, 0, [], false],
    ["a drag of the empty map, which pans it", story("s1"), 5, [], false],
    ["a drag of a part", story("s1"), 40, [], false],
    ["a press on what stands on a plate, such as an avatar or a count", story("s1"), 0, ["button[data-on-plate]"], false],
    ...["#map-panel", "#map-side", "#map-tray", "#map-brief", "#map-pre-flight", "#map-micro-world", "#map-patch-review", "#map-timeline", "#map-timeline-banner", "#map-legend-button", ".toasts", ".list", "#hints", "[popover]", "dialog", "header"]
      .map((kept) => /** @type {[string, any, number, string[], boolean]} */ ([`a click in ${kept}`, story("s1"), 0, [kept], false])),
  ];
  for (const [name, panel, moved, inside, closes] of rows) assert.equal(press(panel, moved, ...inside), closes, name);
});

test("Explain my map shows usage by plan and warns above 15 non-copy parts, or the server’s reason when the run is unavailable (#1056, #1156)", async () => {
  const { draftBlock } = await import("../../dist/map-scan.js");
  const figure = (words) => ({ text: words, measured: "2026-12-01" });
  const costWords = (node) => node.find("p").filter((each) => /\brun-cost\b/.test(each.className)).map((each) => each.text);
  const acts = { edit() {}, redraw() {}, note: null, draft() {}, refused: null, placed: [], targets: [], choose() {} };
  const { hintOf } = await import("../../dist/dom.js");
  const subscription = "Uses your Claude subscription · about 1–2 min";
  const login = "Uses your Claude Code login · about 1–2 min";
  const high = "about 20–26% of the 5-hour window";
  const warning = "Large map: may use a large share of your plan's limit";
  /** @type {[any, number, boolean, string][]} */
  const cases = [
    [figure(high), 15, false, "Uses your Claude subscription · about 1–2 min"],
    [figure("about 2% of the week"), 16, false, subscription + " " + warning],
    [figure(high), 16, true, subscription],
    [{ text: "$0.50 API price", measured: null }, 16, false, login + " " + warning],
    [null, 6, false, "Uses your Claude Code login · about 20 s–1 min"],
    [null, 157, false, "Uses your Claude Code login · about 7–16 min " + warning],
    [{ text: "$0.50–$1.20", api: true, measured: null }, 16, false, "about $0.50–$1.20 · Large map · about 1–2 min"],
  ];
  for (const [cost, count, copy, line] of cases) {
    const parts = Array.from({ length: count }, (_, i) => ({ paths: [`src/${i}/`] }));
    const block = draftBlock({ estimate: cost, ignore_candidates: copy ? [{ path: "src/0/", ticked: false }] : [] }, parts, null, acts);
    assert.deepEqual(costWords(block), [line]);
    const hover = hintOf(block.querySelector("button"))?.textContent ?? "";
    if (cost?.measured) assert.ok(hover.includes(cost.text), hover);
    else assert.ok(!hover.includes("$"), hover);
  }
  for (const reason of ["Needs the claude CLI, which is not on your PATH.", "Background runs need Claude Code's OS sandbox, which native Windows does not have. Inside WSL2 they can run as on Linux."]) {
    const block = draftBlock({ estimate: figure("about 2–4%"), ignore_candidates: [] }, [], reason, acts);
    assert.deepEqual(Array.from(block.querySelectorAll("p"), (node) => node.textContent), [reason], "the reason replaces the estimate");
  }
});

test("a failed Map draft group shows its Retry's usage by plan, and the ready draft's status line what its runs took (#1056, #1272)", async () => {
  const { failedOf, headOf } = await import("../../dist/map-draft.js");
  const figure = (words) => ({ text: words, measured: "2026-12-01" });
  const costWords = (nodes) => nodes.flatMap((node) => [node, ...node.find("p"), ...node.find("span")]).filter((each) => /\brun-cost\b/.test(each.className)).map((each) => each.text);
  const doc = parseMap(JSON.stringify({ version: 2, parts: ["a", "b"].map((id) => part(id)), actors: [], links: [], laws: [], zones: [] }));
  assert.ok(doc.ok);
  const group = (state, estimate) => ({ parts: ["a"], zones: [], state, why: "timed out", redraft: false, undone: false, estimate });
  const draft = (groups, ready, cost) => ({ map: "", groups, verdicts: {}, rewritten: {}, settled: [], not_written: [], loose: [], ready, path: "/w/app/.git/plotkeeper/system-map.json", pr_muted: null, cost });
  const acts = /** @type {any} */ ({ retry() {} });
  const { hintOf } = await import("../../dist/dom.js");
  for (const { plan, figure: estimate, line, hover } of usagePlans) {
    const nodes = failedOf(draft([group("writer-failed", estimate), group("reviewer-failed", null), group("done", figure("about 9%"))], false, null), doc, acts);
    assert.deepEqual(costWords(nodes), [line], "only a failed group with an estimate");
    const usage = /** @type {any} */ (nodes[0]).querySelector(".run-cost");
    assert.equal(hintOf(usage)?.textContent ?? null, hover, plan);
    assert.equal(usage.getAttribute("tabindex"), hover && "0", `${plan}: its hover opens on focus`);
  }
  // The plan is found between two draws: the line drawn without a hover gets one that opens.
  const { patch } = await import("../../dist/dom.js");
  const { draftBlock } = await import("../../dist/map-scan.js");
  /** @type {[string, (estimate: any) => HTMLElement[]][]} */
  const lines = [
    ["Retry", (estimate) => failedOf(draft([group("writer-failed", estimate)], false, null), doc, acts)],
    ["Explain my map", (estimate) => [draftBlock({ estimate, ignore_candidates: [] }, [], null, /** @type {any} */ ({ draft() {}, refused: null }))]],
  ];
  for (const [name, nodesOf] of lines) {
    const box = /** @type {any} */ (document.createElement("div"));
    patch(box, nodesOf(usagePlans[2].figure));
    patch(box, nodesOf(usagePlans[0].figure));
    const { listeners } = box.querySelector(".run-cost");
    assert.ok(listeners.focus && listeners.pointerenter, `${name}: the redrawn line opens its hover`);
  }
  const took = figure("about 3% of the 5-hour window");
  assert.deepEqual(costWords(headOf(draft([], true, took), doc, "/w/app", 0)), ["Took about 3% of the 5-hour window"]);
  assert.deepEqual(costWords(headOf(draft([], false, took), doc, "/w/app", 0)), [], "not until the draft is ready");
  assert.deepEqual(costWords(headOf(draft([], true, null), doc, "/w/app", 0)), [], "none recorded, none shown");
  assert.equal(headOf(draft([], true, took), doc, "/w/app", 0)[0].querySelector(".pr-title")?.textContent, "app", "the project's name, wherever its map is saved");
});

test("Try again requires the same project, target and original field, whatever else in the map changed (#1367)", async () => {
  const { retryProblem } = await import("../../dist/map-unsaved.js");
  const app = part("app", { name: "App", paths: ["app/"], caption: "Old" });
  const source = (parts = [app]) => JSON.stringify({ parts, actors: [], laws: [], links: [] });
  const edit = { project: "/p", part: "app", name: "App", paths: ["app/"],
    field: /** @type {const} */ ("caption"), before: "Old", value: "New" };
  const state = { project: "/p", from: /** @type {const} */ ("checkout"), source: source(), user: { tiers: {}, positions: {} } };
  // Two edits held on one part: the first one's Try again leaves the second's field as it was.
  const purpose = { ...edit, field: /** @type {const} */ ("purpose"), before: "", value: "Why" };
  const afterFirst = { ...state, source: source([{ ...app, caption: "New" }]) };
  const rename = { ...edit, field: /** @type {const} */ ("name"), before: "App", value: "App shell" };
  const afterRename = { ...state, source: source([{ ...app, name: rename.value }]) };
  const problems = [
    retryProblem(edit, state),
    retryProblem(edit, { ...state, project: "/other" }),
    retryProblem(edit, { ...state, source: source([]) }),
    retryProblem(rename, { ...state, source: source([{ ...app, name: "Another" }]) }),
    retryProblem(edit, { ...state, source: source([{ ...app, paths: ["other/"] }]) }),
    retryProblem(edit, { ...state, source: source([{ ...app, caption: "Someone else's" }]) }),
    retryProblem(edit, { ...state, source: source([app, part("elsewhere")]) }),
    retryProblem(edit, { ...state, from: "default-branch" }),
    retryProblem(edit, { ...state, source: null }),
    retryProblem({ ...edit, field: "tier", before: "core", value: "interface" }, { ...state, user: { ...state.user, tiers: { app: "black-box" } } }),
    retryProblem(purpose, afterFirst),
    retryProblem(edit, afterFirst),
    // Journey step 15: the purpose was already being edited when the queued rename landed.
    [retryProblem(rename, state), retryProblem(purpose, afterRename)],
  ];
  assert.deepEqual(problems, [null, "Different project", "Part removed", "The name changed", "Part replaced", "The caption changed",
    null, "Map changed or replaced", "Map changed or replaced", "The tier changed", null, "The caption changed", [null, null]]);
});

test("unsaved edits held in two tabs share one stored list, and one dismissed elsewhere stays dismissed (#1367)", async () => {
  const stored = new Map();
  globalThis.localStorage = /** @type {any} */ ({ getItem: (k) => stored.get(k) ?? null, setItem: (k, v) => stored.set(k, String(v)), removeItem: (k) => stored.delete(k) });
  const tab = async (name) => new (await import(`../../dist/map-unsaved.js?tab=${name}`)).BuildEdits();
  const [a, b] = [await tab("a"), await tab("b")];
  const key = "plotkeeper.map.unsaved./tabs";
  const edit = (value) => ({ project: "/tabs", part: "app", name: "App", paths: ["app/"], field: /** @type {const} */ ("caption"), before: "", value });
  const values = () => JSON.parse(stored.get(key) ?? "[]").map((each) => each.value);
  a.hold(edit("one"), "refused");
  b.hold(edit("two"), "refused");
  a.hold(edit("three"), "refused");
  assert.deepEqual(values(), ["one", "two", "three"]);
  // Another tab dismisses "one": its write leaves the rest.
  stored.set(key, JSON.stringify(JSON.parse(stored.get(key)).filter((each) => each.value !== "one")));
  b.hold(edit("four"), "refused");
  assert.deepEqual(values(), ["two", "three", "four"]);
  delete globalThis.localStorage;
});
