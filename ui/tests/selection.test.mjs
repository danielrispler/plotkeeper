// One selection everywhere (danielrispler/Falinks#567): selecting a session over the map, which is the page's base (#386). Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

// The map is the page's base (#386): selecting a session shows its project's map, with its story, or a worker's log, in the left panel.
test("selecting a session shows its project's map and opens it in the panel", async () => {
  const { selectedView } = await import("../../dist/map-model.js");
  assert.deepEqual(selectedView("s2", "/w/falinks", null), { project: "/w/falinks", panel: { kind: "story", session: "s2" } });
  assert.deepEqual(selectedView("s1", "/w/plotkeeper", "w1"), { project: "/w/plotkeeper", panel: { kind: "log", session: "s1", agent: "w1" } });
});

// A press on a project's name (#386, #674): its map shows, the shown project's included; a move to another project closes a panel that is not
// the pressed project's, History and Settings included.
/** @type {[string, import("../../dist/map-model.js").PageView, string, import("../../dist/map-model.js").PageView][]} */
const headerPresses = [
  ["the bare map of another project", { project: "/w/plotkeeper", panel: null }, "/w/falinks", { project: "/w/falinks", panel: null }],
  ["the bare map of the shown project", { project: "/w/plotkeeper", panel: null }, "/w/plotkeeper", { project: "/w/plotkeeper", panel: null }],
  ["the shown project's name keeps a story of its own", { project: "/w/plotkeeper", panel: { kind: "story", session: "s1" } }, "/w/plotkeeper", { project: "/w/plotkeeper", panel: { kind: "story", session: "s1" } }],
  ["a story of another project closes", { project: "/w/plotkeeper", panel: { kind: "story", session: "s1" } }, "/w/falinks", { project: "/w/falinks", panel: null }],
  ["History, which belongs to no project, closes with the switch", { project: "/w/plotkeeper", panel: { kind: "history" } }, "/w/falinks", { project: "/w/falinks", panel: null }],
  ["Settings, which belong to no project, close with the switch", { project: "/w/plotkeeper", panel: { kind: "settings" } }, "/w/falinks", { project: "/w/falinks", panel: null }],
  ["the shown project's name keeps History", { project: "/w/plotkeeper", panel: { kind: "history" } }, "/w/plotkeeper", { project: "/w/plotkeeper", panel: { kind: "history" } }],
  ["a story of the project switched to stays", { project: "/w/plotkeeper", panel: { kind: "story", session: "s2" } }, "/w/falinks", { project: "/w/falinks", panel: { kind: "story", session: "s2" } }],
  ["a fresh page with no project shown", { project: null, panel: null }, "/w/falinks", { project: "/w/falinks", panel: null }],
  ["a PR panel of another project closes (#961)", { project: "/w/plotkeeper", panel: { kind: "pr", project: "/w/plotkeeper", number: 7 } }, "/w/falinks", { project: "/w/falinks", panel: null }],
  ["the shown project's name keeps its PR panel (#961)", { project: "/w/plotkeeper", panel: { kind: "pr", project: "/w/plotkeeper", number: 7 } }, "/w/plotkeeper", { project: "/w/plotkeeper", panel: { kind: "pr", project: "/w/plotkeeper", number: 7 } }],
];
for (const [name, page, pressed, want] of headerPresses) {
  test(`a press on a project's name: ${name}`, async () => {
    const { pressHeader } = await import("../../dist/map-model.js");
    const projectOf = (id) => ({ s1: "/w/plotkeeper", s2: "/w/falinks" })[id] ?? null;
    assert.deepEqual(pressHeader(page, pressed, projectOf), want);
  });
}

// #548: an event that came while a press waited is drawn by a read after the press settles. When that read fails, the event is still
// missed, so the next press reads again; and the failure is logged, not left as an unhandled rejection of the press.
test("a catch-up whose read fails keeps the missed event for the next press", async (t) => {
  const { fakeDocument, tauri } = await import("./dom.mjs");
  // The page's modules tick the shown times on an interval, which would keep this test's process alive.
  t.mock.timers.enable({ apis: ["setInterval"] });
  globalThis.document = fakeDocument();
  const calls = [];
  let down = true;
  let studio;
  tauri(calls, (command) => {
    // An event arrives while the press waits for the server.
    if (command === "select") studio.missed = true;
    if (command === "selected" && down) throw new Error("the server is gone");
    if (command === "cards") return { brief: null, goal: null, answers: [], open: [], design: [], decisions: [], risk_notes: [], decision_notes: [] };
    return null;
  });
  const logged = [];
  // Only `warn` is stood in for: an `error` line would fail to log, as no line here should be one.
  window.__TAURI__.log = /** @type {any} */ ({ warn: async (line) => void logged.push(line) });
  ({ studio } = await import("../../dist/state.js"));
  const { select } = await import("../../dist/selection.js");
  await select("s1");
  assert.equal(studio.missed, true, "the failed read left the event missed");
  assert.deepEqual(logged, ["catch up: the server is gone"]);
  // The server is back: the next press's catch-up reads, and nothing is missed any more.
  down = false;
  calls.length = 0;
  await select("s1");
  assert.equal(studio.missed, false);
  assert.deepEqual(calls.map(([command]) => command), ["select", "cards", "selected", "cards"]);
});

// A page with s1 selected and in the list, and a server that stores the rest in files (#1531): `replies` by command.
async function storedPage(t, replies) {
  const { fakeDocument, Live, tauri } = await import("./dom.mjs");
  t.mock.timers.enable({ apis: ["setInterval"] });
  const elements = new Map();
  globalThis.document = fakeDocument({
    getElementById: (id) => elements.get(id) ?? elements.set(id, new Live("div")).get(id),
    body: Object.assign(new Live("body"), { className: "map-open" }),
  }, Live);
  const calls = [];
  tauri(calls, (command, args) => replies[command]?.(args) ?? null);
  const logged = [];
  const log = async (line) => void logged.push(line);
  window.__TAURI__.log = /** @type {any} */ ({ warn: log, error: log });
  const { studio } = await import("../../dist/state.js");
  const { panelShown } = await import("../../dist/panel.js");
  const listed = /** @type {any} */ ({ id: "s1", project: "/w/plotkeeper", state: "ended", agents: [], questions: [], turns: [] });
  Object.assign(studio, { listed: [listed], selection: { session: listed, agent: null }, pending: null, missed: false });
  return { studio, logged, calls, panelShown };
}

test("a stored session whose file can't be read says why, and the panel and the selection stay (#1531)", async (t) => {
  const { studio, logged, panelShown } = await storedPage(t, {
    select: () => {
      throw new Error("This session can't be read from its file, /data/sessions/old.session: unexpected end of file");
    },
  });
  const { select } = await import("../../dist/selection.js");
  const panel = panelShown();
  await select("old");
  assert.deepEqual(logged, ["select: This session can't be read from its file, /data/sessions/old.session: unexpected end of file"]);
  assert.match(document.getElementById("reply-toast")?.textContent ?? "", /can't be read from its file/);
  assert.deepEqual([studio.selection?.session.id, studio.pending, panelShown()], ["s1", null, panel]);
});

test("a session is kept while the list or the server has it, and not once it is hidden (#1531)", async (t) => {
  const { studio, calls } = await storedPage(t, { history_row: ({ id }) => ({ stored: { hidden: false }, damaged: { hidden: false, unreadable: true }, hidden: { hidden: true } })[id] });
  const { sessionKept } = await import("../../dist/selection.js");
  const kept = {};
  for (const id of ["s1", "stored", "damaged", "hidden", "gone"]) kept[id] = await sessionKept(id);
  assert.deepEqual(kept, { s1: true, stored: true, damaged: true, hidden: false, gone: false });
  assert.equal(calls.length, 4, "the list's own is not asked for");
  const { heldSession } = await import("../../dist/state.js");
  const open = /** @type {any} */ ({ id: "stored", project: "/w/other" });
  studio.selection = { session: open, agent: null };
  assert.deepEqual([heldSession("stored"), heldSession("gone"), await sessionKept("stored")], [open, undefined, true]);
});
