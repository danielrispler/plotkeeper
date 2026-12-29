// The light edits on a part's card and the pending edits bar (spec danielrispler/plotkeeper#1092, "Light edits" and "Pending edits"; ticket
// #1103), run on the `tsc` output: what the Undo toast says of each edit, and the bar's line. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument, tauri } from "./dom.mjs";

tauri([]);
globalThis.document = fakeDocument({ body: new El("body") });
const { editedWords, pendingWords } = await import("../../dist/map-edits.js");

const parts = [
  { id: "core", name: "Core" },
  { id: "shell", name: "Shell" },
];

test("each edit says what it did, by the names the person sees", () => {
  /** @type {[any, string][]} */
  const rows = [
    [{ kind: "set-text", part: "core", caption: "A new caption" }, "Updated the caption for Core"],
    [{ kind: "rename", part: "core", name: "Engine" }, "Renamed Core to Engine"],
    [{ kind: "merge", part: "shell", into: "core" }, "Merged Shell into Core"],
    [{ kind: "split", part: "core" }, "Split Core by its subfolders"],
    [{ kind: "leave-off", part: "shell" }, "Took Shell off the map"],
  ];
  for (const [edit, words] of rows) assert.equal(editedWords(edit, parts), words);
});

test("the pending bar counts the edits, and says when a draft PR holds them or the checkout's file does", () => {
  const bar = (count, pr, written = false, committed = false) => ({ count, notes: [], pr, written, committed });
  /** @type {[any, string][]} */
  const rows = [
    [bar(1, null), "1 edit not in the repo"],
    [bar(3, null), "3 edits not in the repo"],
    [bar(2, 41), "2 edits not in the repo, proposed on PR #41"],
    [bar(2, null, true), "2 edits written to your checkout, not committed"],
    [bar(1, null, true, true), "1 edit committed in your checkout, not on the default branch yet"],
  ];
  for (const [edits, words] of rows) assert.equal(pendingWords(edits), words);
});

test("the bar's buttons follow where the edits are: Write to checkout before, Commit map while the written file is not committed", async () => {
  const { drawEdits } = await import("../../dist/map-edits.js");
  const all = (node) => [node, ...node.childNodes.filter((child) => child instanceof El).flatMap(all)];
  const buttons = (written, committed) => {
    const box = /** @type {any} */ (document.createElement("div"));
    const state = /** @type {any} */ ({ project: "/w/app", status: "loaded", from: "default-branch", edits: { count: 1, notes: [], pr: null, written, committed } });
    drawEdits(box, state, () => {});
    return all(box).filter((node) => node.tag === "button").map((node) => node.text);
  };
  // (written, committed, the buttons)
  /** @type {[boolean, boolean, string[]][]} */
  const rows = [
    [false, false, ["Open a PR", "Write to checkout", "Discard"]],
    [true, false, ["Commit map", "Open a PR", "Discard"]],
    [true, true, ["Open a PR", "Discard"]],
  ];
  for (const [written, committed, names] of rows) assert.deepEqual(buttons(written, committed), names, `written ${written}, committed ${committed}`);
});

test("the bar's presses act on the project and edits it shows now, and dropped edits' notes show with Discard though no edit is left", async () => {
  const { drawEdits } = await import("../../dist/map-edits.js");
  const all = (node) => [node, ...node.childNodes.filter((child) => child instanceof El).flatMap(all)];
  const calls = [];
  tauri(calls);
  const box = /** @type {any} */ (document.createElement("div"));
  const stateOf = (project, edits) => /** @type {any} */ ({ project, status: "loaded", from: "default-branch", edits: { notes: [], pr: null, written: false, committed: false, ...edits } });
  // The same box drawn for one project, then another: the kept button writes the project shown now.
  drawEdits(box, stateOf("/w/one", { count: 1 }), () => {});
  drawEdits(box, stateOf("/w/two", { count: 2 }), () => {});
  all(box).find((node) => node.text === "Write to checkout").click();
  assert.deepEqual(calls.at(-1), ["map_edits_write", { project: "/w/two", which: "team" }]);
  // Every edit dropped as the default branch moved: the notes still show, with Discard to clear them.
  const dropped = stateOf("/w/three", { count: 0, notes: ["Renaming core to Engine no longer applies: no part core"] });
  drawEdits(box, dropped, () => {});
  assert.equal(box.hidden, false);
  const texts = all(box).map((node) => node.text);
  assert.ok(texts.includes("An edit was dropped: Renaming core to Engine no longer applies: no part core"), String(texts));
  assert.deepEqual(all(box).filter((node) => node.tag === "button").map((node) => node.text), ["Discard"]);
});

test("the bar names the path of each older map that Write to checkout replaced", async () => {
  const { drawEdits } = await import("../../dist/map-edits.js");
  const all = (node) => [node, ...node.childNodes.filter((child) => child instanceof El).flatMap(all)];
  const lines = (kept) => {
    const box = /** @type {any} */ (document.createElement("div"));
    const edits = { count: 1, notes: [], pr: null, written: true, committed: false, kept };
    drawEdits(box, /** @type {any} */ ({ project: "/w/app", status: "loaded", from: "default-branch", edits }), () => {});
    return all(box).filter((node) => node.tag === "p").map((node) => node.text).filter((words) => words.includes("is kept"));
  };
  assert.deepEqual(lines(["/data/one.json", "/data/two.json"]), [
    "The system-map.json that was in your checkout is kept at /data/one.json",
    "The system-map.json that was in your checkout is kept at /data/two.json",
  ]);
  // With nothing replaced, and from a payload that says nothing of it, there is no line.
  for (const none of [[], undefined]) assert.deepEqual(lines(none), []);
});

test("Discard deletes the edits of the project the bar showed when it was pressed, whatever it shows once the ask is answered", async () => {
  const { drawEdits } = await import("../../dist/map-edits.js");
  const all = (node) => [node, ...node.childNodes.filter((child) => child instanceof El).flatMap(all)];
  const calls = [];
  tauri(calls);
  // The confirm dialog, answered by the test.
  /** @type {any} */
  const Dialog = class Dialog extends El {};
  globalThis.HTMLDialogElement = Dialog;
  const form = /** @type {any} */ ({ onsubmit: null });
  const dialog = Object.assign(new Dialog("dialog"), { open: false, querySelector: () => form, showModal: () => (dialog.open = true) });
  const was = document.getElementById;
  document.getElementById = /** @type {any} */ ((id) => (id === "confirm-dialog" ? dialog : new El("div")));
  try {
    const box = /** @type {any} */ (document.createElement("div"));
    const stateOf = (project) => /** @type {any} */ ({ project, status: "loaded", from: "default-branch", edits: { count: 1, notes: [], pr: null, written: false, committed: false } });
    drawEdits(box, stateOf("/w/one"), () => {});
    all(box).find((node) => node.text === "Discard").click();
    // While the ask is open, the bar comes to show another project.
    drawEdits(box, stateOf("/w/two"), () => {});
    form.onsubmit({ submitter: { value: "confirm" } });
    await new Promise((resolve) => setTimeout(resolve, 0));
    assert.deepEqual(calls.at(-1), ["map_edits_discard", { project: "/w/one", which: "team" }]);
  } finally {
    document.getElementById = was;
  }
});
