// The map's head over a checkout map (spec danielrispler/plotkeeper#1092, "After writing", story 40), run on the `tsc` output: what it says of
// where the map stands in git, so the label tells the truth. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument, tauri } from "./dom.mjs";

let git = null;
tauri([], (command) => (command === "map_git" ? git : null));
globalThis.document = fakeDocument({ body: new El("body") });
const { askGit, checkoutWords, drawCommit } = await import("../../dist/map-finish.js");

test("the head says where the checkout map stands in git, and says not pushed only when its upstream lacks the map's commit", async () => {
  const state = (in_head, changed, pushed) => ({ in_head, changed, branch: "feature", pushed, left_out: [] });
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

test("Commit map says beside it why a setup file that changed stays out of the commit", async () => {
  const why = "CLAUDE.md has changes besides the map line, so Commit map leaves it out: commit it yourself";
  const all = (node) => [node, ...node.childNodes.filter((child) => child instanceof El).flatMap(all)];
  // (whether the map changed, the words beside the button or the line)
  /** @type {[boolean, string[]][]} */
  const rows = [
    [true, ["Commit map changes", why]],
    [false, ["Push it, or open a PR, to share it", why]],
  ];
  for (const [i, [changed, words]] of rows.entries()) {
    git = { in_head: true, changed, branch: "feature", pushed: false, left_out: [why] };
    const project = `/w/left${i}`;
    await new Promise((drawn) => askGit(project, () => drawn(undefined)));
    const box = /** @type {any} */ (document.createElement("div"));
    drawCommit(box, /** @type {any} */ ({ project, status: "loaded", from: "checkout" }), () => {});
    const said = all(box).filter((node) => ["button", "p", "span"].includes(node.tag) && node.text).map((node) => node.text);
    assert.deepEqual(said, words, `changed ${changed}`);
  }
});
