// What the marks on the map mean (spec #1556, ticket #1566): the "?" at the map's lower right, when it shows, and its rows on the live map and
// the free map. Opening it by keyboard, Esc and its place are the snap fixtures'.
import { beforeEach, test } from "node:test";
import assert from "node:assert/strict";
import { connect, fakeDocument, Live } from "./dom.mjs";

const els = new Map();
const get = (id) => {
  if (!els.has(id)) els.set(id, connect(Object.assign(new Live("div"), { hidden: true })));
  return els.get(id);
};
globalThis.document = fakeDocument({ getElementById: get, createElementNS: (_ns, tag) => new Live(tag), createTextNode: (words) => words }, Live);

const { showSurface } = await import("../../dist/map-surface.js");
const { startMapLegend } = await import("../../dist/map-legend.js");

/** @type {any} */
let live = null;
/** @type {string[]} */
let unread = [];
let agent = "claude";
startMapLegend({ live: () => live, unread: () => unread, agent: () => agent });

const [button, legend] = [get("map-legend-button"), get("map-legend")];
const canvas = connect(new Live("div"));
/** @type {(kind: "live" | "scan" | "draft", now?: boolean) => any} */
const surface = (kind, now = true) => ({ kind, project: "/w", text: "", doc: { parts: [{ id: "app" }] }, zoneOf: {}, open: new Set(), canvas, now });
const rows = () => legend.querySelectorAll("li").map((row) => row.textContent);
const liveOf = (extra = {}) => ({ timeline: false, scrub: null, state: { personal: false, fog: {} }, ...extra });

const agents = ["Editing, on the part where it last changed a file", "Reading, it has changed nothing this turn", "A file it changed", "Needs you", "Finished, and you haven't looked yet"];
const laws = ["A law, backed by a check", "A law, on trust", "A test that backs a law failed on main"];
const mist = "Mist: changes you haven't caught up on";
const thick = "Stronger mist: laws, links or flows changed";

beforeEach(() => {
  live = null;
  unread = [];
  showSurface(null);
  legend.hidePopover();
  legend.listeners.beforetoggle({ newState: "closed" });
  Object.assign(document, { activeElement: null });
});

test("the legend says the agents' marks first, then what only its map draws", () => {
  /** @type {[string, "live" | "scan", any, string[], boolean, string[]][]} */
  const cases = [
    ["the live map", "live", liveOf(), [], true, [...agents, ...laws, mist, thick]],
    ["a personal map with nothing misted", "live", liveOf({ state: { personal: true, fog: {} } }), [], true, [...agents, ...laws]],
    ["a personal map with a misted part", "live", liveOf({ state: { personal: true, fog: { app: {} } } }), [], true, [...agents, ...laws, mist]],
    ["a team's map beside a Personal one, which gets thin mist only", "live", liveOf({ state: { personal: false, other_map: "mine", fog: {} } }), [], true, [...agents, ...laws, mist]],
    ["a past commit, where no agent stands", "live", liveOf({ scrub: {} }), [], false, [...laws, mist, thick]],
    ["the free map", "scan", null, [], true, agents],
    ["the free map with a language it draws no links for", "scan", null, ["Ruby", "HTML"], true, [...agents, "Ruby: parts only, no links yet."]],
  ];
  for (const [name, kind, view, languages, now, wanted] of cases) {
    [live, unread] = [view, languages];
    showSurface(surface(kind, now));
    assert.equal(button.hidden, false, name);
    legend.showPopover();
    legend.listeners.beforetoggle({ newState: "open" });
    assert.deepEqual(rows(), wanted, name);
  }
});

test("each agent's mark is drawn as the map draws it, and closed the legend holds none", () => {
  showSurface(surface("scan"));
  assert.deepEqual(rows(), []);
  legend.showPopover();
  legend.listeners.beforetoggle({ newState: "open" });
  assert.deepEqual(legend.querySelectorAll(".avatar").map((one) => [one.dataset.look, one.querySelectorAll(".avatar-face").length, one.querySelectorAll(".logo").length]),
    [["editing", 1, 1], ["reading", 1, 1], ["needs-you", 1, 1], ["finished", 1, 1]]);
  assert.equal(legend.querySelectorAll(".crew-pixel").length, 1);
  // The marks are an agent's the user has (#1673).
  for (agent of ["codex", "agy", "claude"]) {
    legend.listeners.beforetoggle({ newState: "open" });
    assert.deepEqual([...new Set(legend.querySelectorAll(".logo").map((one) => one.getAttribute("data-logo")))], [agent]);
    const drawn = [...legend.querySelectorAll(".avatar"), ...legend.querySelectorAll(".crew-pixel")];
    assert.deepEqual(drawn.map((one) => /--disc: ([^;]+)/.exec(one.getAttribute("style") ?? "")?.[1]), Array(5).fill(`var(--agent-${agent})`));
  }
  legend.hidePopover();
  legend.listeners.beforetoggle({ newState: "closed" });
  assert.deepEqual(rows(), []);
});

test("an open legend follows its map, and goes with it, its focus to the map", () => {
  const show = (/** @type {any} */ next) => {
    showSurface(surface("scan"));
    legend.showPopover();
    legend.listeners.beforetoggle({ newState: "open" });
    button.focus();
    showSurface(next);
  };
  unread = [];
  show(surface("scan"));
  assert.equal(document.activeElement, button);
  unread = ["Ruby"];
  showSurface(surface("scan"));
  assert.equal(rows().at(-1), "Ruby: parts only, no links yet.");
  // Explained: the build has its own panel there.
  show(surface("draft"));
  assert.deepEqual([button.hidden, legend.popoverOpen, document.activeElement], [true, false, canvas]);
  // Timeline mode has its strip there.
  live = liveOf({ timeline: true });
  show(surface("live", false));
  assert.deepEqual([button.hidden, legend.popoverOpen, document.activeElement], [true, false, canvas]);
  live = null;
  show(surface("scan", false));
  assert.deepEqual([button.hidden, legend.popoverOpen, document.activeElement], [true, false, canvas], "over the free map too");
  show(null);
  assert.deepEqual([button.hidden, legend.popoverOpen, document.activeElement], [true, false, get("map")]);
  showSurface(surface("scan"));
  assert.equal(button.hidden, false);
});
