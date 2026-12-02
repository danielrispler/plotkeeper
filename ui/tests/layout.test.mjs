// The page's frame (spec #380, ticket #386): Treatment C's top bar, the map and the session list at the right, run on the `tsc` output.
// Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { openPage } from "./address-page.mjs";
import { arrange, listOverlaid } from "../../dist/layout.js";
import { addressedSession, askedAddress, startProject, wasRemoved } from "../../dist/map-model.js";

test("from 1,007 pixels up the list shows in full, 252 pixels wide, beside the map", () => {
  for (const window of [2560, 1920, 1512, 1007]) assert.deepEqual(arrange(window), { mode: "full", list: 252 });
});

test("below 1,007 pixels the list is its strip, as before the map became the base", () => {
  for (const window of [1006, 1000, 864]) assert.deepEqual(arrange(window), { mode: "strip", list: 56 });
});

test("focus mode folds the list, and the same key restores it", () => {
  for (const window of [1000, 1512, 1920]) {
    assert.deepEqual(arrange(window, { focus: true }), { mode: "focus", list: 0 });
    assert.deepEqual(arrange(window, { focus: false }), arrange(window));
  }
});

// Toggle list in a wide window (spec #658, user stories 29–31): the strip in the full list's place, and the same key restores it.
test("a folded list in a wide window is its strip, and unfolded it is the full list again", () => {
  for (const window of [2560, 1512, 1007]) {
    assert.deepEqual(arrange(window, { folded: true }), { mode: "strip", list: 56 });
    assert.deepEqual(arrange(window, { folded: false }), { mode: "full", list: 252 });
  }
  // Narrow, the list is its strip either way; focus mode still folds it whole.
  assert.deepEqual(arrange(1000, { folded: true }), { mode: "strip", list: 56 });
  assert.deepEqual(arrange(1512, { folded: true, focus: true }), { mode: "focus", list: 0 });
});

// Esc closes the list first only when it is drawn over the map (#1047): the stylesheet draws the overlay for `list-open` or `list-peek`
// on a body whose layout is not the full one, so in the full layout the peek class (which hover sets at every width) shows nothing.
test("the list counts as overlaid for Esc only when its overlay class is on the body and the layout is not the full one", () => {
  for (const [classes, mode, overlaid] of /** @type {[string[], import("../../dist/layout.js").LayoutMode, boolean][]} */ ([
    [["list-peek"], "full", false],
    [["list-open"], "full", false],
    [["list-open", "list-peek"], "full", false],
    [["list-peek"], "strip", true],
    [["list-open"], "strip", true],
    [["list-open"], "focus", true],
    [["list-peek", "map-open"], "focus", true],
    [[], "strip", false],
    [["map-open"], "strip", false],
    [[], "full", false],
  ])) assert.equal(listOverlaid(classes, mode), overlaid, `${classes} in ${mode}`);
});

test("the page opens on the project its address asks for, else the last viewed project's map, else the first project's", () => {
  const saved = ["/w/falinks", "/w/plotkeeper", "/w/pokedex"];
  assert.equal(startProject([null, "/w/plotkeeper"], saved, saved), "/w/plotkeeper");
  // A start in a repository asks for its map (#756), over the last viewed; one not saved, a temporary one, gives way to it.
  assert.equal(startProject(["/w/pokedex", "/w/plotkeeper"], saved, saved), "/w/pokedex");
  assert.equal(startProject(["/tmp/scratch", "/w/plotkeeper"], saved, saved), "/w/plotkeeper");
  // Never viewed, or since removed: the first project.
  assert.equal(startProject([null, null], saved, saved), "/w/falinks");
  assert.equal(startProject([null, "/w/removed"], saved, saved), "/w/falinks");
  // A fresh install has none.
  assert.equal(startProject([null, "/w/plotkeeper"], [], []), null);
});

test("the address names the project and the session to open as its fragment's project and session, spelled as the server encodes them", () => {
  for (const [hash, asked] of /** @type {[string, { project: string | null; session: string | null }][]} */ ([
    ["#project=/Users/d/my%20repo%2Bplus", { project: "/Users/d/my repo+plus", session: null }],
    // The status line's link (#879), and both at once.
    ["#session=abc-123", { project: null, session: "abc-123" }],
    ["#project=/w/a&session=s1", { project: "/w/a", session: "s1" }],
    ["", { project: null, session: null }],
    ["#other=1", { project: null, session: null }],
  ])) assert.deepEqual(askedAddress(hash), asked, hash);
});

test("the address's session is the live row whose id or latest conversation it names; an ended or unknown one is none", () => {
  const sessions = [
    { id: "s1", resume_id: "s1", state: "running" },
    // Cleared once: its row keeps its first id, its latest conversation is c2 (`resume_id`).
    { id: "s2", resume_id: "c2", state: "needs_you" },
    { id: "s3", resume_id: "c3", state: "ended" },
  ];
  for (const [id, row] of [["s1", "s1"], ["s2", "s2"], ["c2", "s2"], ["s3", null], ["c3", null], ["gone", null]])
    assert.equal(addressedSession(id, sessions)?.id ?? null, row, id);
});

test("the page falls back to the first project the list shows, while a last viewed project the list hides still opens", () => {
  const saved = ["/tmp/scratch", "/w/gone", "/w/plotkeeper"];
  const listed = ["/w/plotkeeper"];
  assert.equal(startProject([null, null], saved, listed), "/w/plotkeeper");
  assert.equal(startProject([null, "/w/removed"], saved, listed), "/w/plotkeeper");
  // Its "gone, Remove project" view is unchanged.
  assert.equal(startProject([null, "/w/gone"], saved, listed), "/w/gone");
  // With every saved project hidden (or the sessions not yet read), the first saved one, rather than the fresh install's words.
  assert.equal(startProject([null, null], saved, []), "/tmp/scratch");
});

test("the shown project gives way only when it was saved and is removed, not when it was never saved", () => {
  assert.equal(wasRemoved("/w/a", ["/w/a", "/w/b"], ["/w/b"]), true);
  assert.equal(wasRemoved("/w/a", ["/w/a"], ["/w/a", "/w/b"]), false);
  // A temporary project, never saved, or a live session's unsaved one, stays shown through another project's change.
  assert.equal(wasRemoved("/tmp/t", ["/w/a"], ["/w/a", "/w/b"]), false);
  assert.equal(wasRemoved("/tmp/t", [], ["/w/a"]), false);
});

// The address read on load and on each `hashchange` (#879): the status line's link selects its session and shows its project's map as a
// press on its row does, and the fragment then leaves the address.
test("the address's project and session open on load and on each hashchange, an ended one says so, and a row's press then behaves as before", async (t) => {
  // The page's modules tick the shown times on an interval, which would keep this test's process alive.
  t.mock.timers.enable({ apis: ["setInterval"] });
  // A start in a repository asks for its project; the link asks for s2 by its latest conversation, c2.
  const page = await openPage("#project=%2Fw%2Fa&session=c2");

  // On load: the saved list's first arrival opens the asked project; the session waits for the list and the selection to be read.
  page.map.projectsChanged();
  assert.deepEqual(page.shows(), ["/w/a", null]);
  page.map.listRead();
  await page.settle();
  assert.deepEqual(page.shows(), ["/w/b", "s2"], "c2 is s2's latest conversation");
  assert.deepEqual(page.replaced, ["/"], "the fragment left the address");
  // A press on its row closes its story, as a second press on a row does.
  await page.pressSession("s2");
  assert.deepEqual(page.shows(), ["/w/b", null]);

  // While the page is open: a link by the row's id, then by its latest conversation; a press on another row then selects it.
  await page.hashed("#session=s1");
  assert.deepEqual(page.shows(), ["/w/a", "s1"]);
  await page.hashed("#session=c2");
  assert.deepEqual(page.shows(), ["/w/b", "s2"]);
  await page.pressSession("s1");
  assert.deepEqual(page.shows(), ["/w/a", "s1"]);

  // An ended or unknown session: the map stays, with the line and History's link.
  for (const id of ["c3", "gone"]) {
    await page.hashed(`#session=${id}`);
    assert.deepEqual([...page.shows(), page.ended.hidden], ["/w/a", "s1", false], id);
    assert.match(page.ended.textContent, /^That session has ended/);
  }
  page.ended.querySelector("button").listeners.click({ stopPropagation() {}, detail: 1 });
  assert.equal(page.pressed.history, 1);

  // A project's link while the page is open opens its map, and the line goes with the next address.
  await page.hashed("#project=%2Fw%2Fb");
  assert.deepEqual([page.shows()[0], page.ended.hidden], ["/w/b", true]);
  assert.equal(page.replaced.length, 6, "each address left the address bar");
});
