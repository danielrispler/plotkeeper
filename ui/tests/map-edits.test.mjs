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
    [{ kind: "rename", part: "core", name: "Engine" }, "Renamed Core to Engine"],
    [{ kind: "merge", part: "shell", into: "core" }, "Merged Shell into Core"],
    [{ kind: "split", part: "core" }, "Split Core by its subfolders"],
    [{ kind: "leave-off", part: "shell" }, "Took Shell off the map"],
  ];
  for (const [edit, words] of rows) assert.equal(editedWords(edit, parts), words);
});

test("the pending bar counts the edits, and says when a draft PR holds them", () => {
  /** @type {[any, string][]} */
  const rows = [
    [{ count: 1, notes: [], pr: null }, "1 edit not in the repo"],
    [{ count: 3, notes: [], pr: null }, "3 edits not in the repo"],
    [{ count: 2, notes: [], pr: 41 }, "2 edits not in the repo, proposed on PR #41"],
  ];
  for (const [edits, words] of rows) assert.equal(pendingWords(edits), words);
});
