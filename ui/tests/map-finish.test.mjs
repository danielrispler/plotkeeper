// The map's head over a checkout map (spec danielrispler/plotkeeper#1092, "After writing", story 40), run on the `tsc` output: what it says of
// where the map stands in git, so the label tells the truth. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument, tauri } from "./dom.mjs";

let git = null;
tauri([], (command) => (command === "map_git" ? git : null));
globalThis.document = fakeDocument({ body: new El("body") });
const { askGit, checkoutWords } = await import("../../dist/map-finish.js");

test("the head says where the checkout map stands in git, and says not pushed only when its upstream lacks the map's commit", async () => {
  const state = (in_head, changed, pushed) => ({ in_head, changed, branch: "feature", pushed });
  // (the case, the git state, the head's words)
  /** @type {[string, any, string][]} */
  const rows = [
    ["in no commit", state(false, true, false), "Map not committed yet"],
    ["changed since its commit", state(true, true, false), "Map has uncommitted changes"],
    ["committed, not pushed", state(true, false, false), "Map committed on feature, not pushed yet"],
    ["committed and pushed", state(true, false, true), "Map committed on feature"],
  ];
  for (const [i, [name, given, words]] of rows.entries()) {
    git = given;
    const project = `/w/app${i}`;
    await new Promise((drawn) => askGit(project, () => drawn(undefined)));
    assert.equal(checkoutWords(project)[0], words, name);
  }
});
