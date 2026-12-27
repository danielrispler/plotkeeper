// The map's head over a checkout map (spec danielrispler/plotkeeper#1092, "After writing", story 40), run on the `tsc` output: what it says of
// where the map stands in git, so the label tells the truth. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument, tauri } from "./dom.mjs";

let git = null;
tauri([], (command) => (command === "map_git" ? git : null));
globalThis.document = fakeDocument({ body: new El("body") });
const { askGit, checkoutWords, drawCommit } = await import("../../dist/map-finish.js");

test("the head says where the checkout map stands in git, including Personal maps and an exclude failure", async () => {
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
    assert.equal(checkoutWords({ project, personal: false })[0], words, name);
  }
  const personalHint = "system-map.json is in your checkout and out of Git's view. Share with the team in the map's ⋯ menu to commit it.";
  // Each row uses a fresh checkout state with no prior draft in the page.
  /** @type {[string, string, boolean, boolean, string[]][]} */
  const personalRows = [
    ["fresh Personal map state after restart", "/w/personal", true, false, ["Kept on this machine", personalHint]],
    ["exclude write failed", "/w/personal", false, true, ["Map is not kept out of Git", "system-map.json was saved, but plotkeeper could not tell Git to ignore it."]],
    // Committed since: where it stands in git wins.
    ["exclude write failed, then committed", "/w/app3", false, true, ["Map committed on feature", "The map's commit is pushed to feature's upstream; it reaches the default branch once that branch merges"]],
  ];
  for (const [name, project, personal, excludeFailed, words] of personalRows) {
    assert.deepEqual(checkoutWords({ project, personal }, excludeFailed), words, name);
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
    drawCommit(box, /** @type {any} */ ({ project, status: "loaded", from: "checkout" }), () => {}, () => {});
    const said = all(box).filter((node) => ["button", "p", "span"].includes(node.tag) && node.text).map((node) => node.text);
    assert.deepEqual(said, words, `changed ${changed}`);
  }
});

test("the map is read again once a Commit map press is over, committed or refused", async () => {
  for (const [i, refused] of [false, true].entries()) {
    git = { in_head: true, changed: true, branch: "feature", pushed: false, left_out: [] };
    const project = `/w/again${i}`;
    tauri([], (command) => {
      if (command === "map_git_commit" && refused) throw new Error("lint: 2 problems");
      return git;
    });
    await new Promise((drawn) => askGit(project, () => drawn(undefined)));
    const box = /** @type {any} */ (document.createElement("div"));
    const read = await new Promise((done) => {
      drawCommit(box, /** @type {any} */ ({ project, status: "loaded", from: "checkout" }), () => {}, done);
      box.childNodes.find((node) => node.tag === "button").listeners.click();
    });
    assert.equal(read, project, `refused ${refused}`);
  }
});

test("a failed save explains why and offers Retry without a Finish or draft PR action", async () => {
  const { Live, connect } = await import("./dom.mjs");
  globalThis.document = fakeDocument({ createElementNS: (_ns, tag) => new Live(tag), getElementById: () => new Live("div") }, Live);
  globalThis.HTMLElement = Live;
  // The canvas watches its size, which the stand-in page never changes.
  globalThis.ResizeObserver = /** @type {any} */ (
    class {
      observe() {}
      disconnect() {}
    }
  );
  globalThis.setInterval = /** @type {any} */ (() => 0);
  tauri([], () => new Promise(() => {}));
  globalThis.clearInterval = () => {};
  const { drawDraft } = await import("../../dist/map-draft.js");
  const part = (id) => ({ id, name: id, caption: "", purpose: "", holds: [], tier: "interface", paths: [`${id}/`] });
  const map = JSON.stringify({ version: 2, parts: [part("app")], actors: [], links: [], laws: [], zones: [] });
  const draft = /** @type {any} */ ({ map, groups: [{ parts: ["app"], zones: [], state: "done", why: null, redraft: false, undone: false }], verdicts: {}, rewritten: {}, settled: [], not_written: [], loose: [], ready: true, path: "/w/app/system-map.json" });
  const state = /** @type {any} */ ({ project: "/w/app", status: "none", source: null, from: null, pending: null });
  const acts = { reveal() {}, edit() {}, retry() {}, retrySave() {}, saving: false, undo() {}, keep() {}, stop() {}, stopping: false, note: null };
  const body = connect(new Live("div"));
  // The stand-in reads no descendant selector; the one the draw asks, for the fields to say the draft's text again, finds none here.
  const all = body.querySelectorAll.bind(body);
  body.querySelectorAll = (selector) => (selector.includes(" ") ? [] : all(selector));
  drawDraft(body, state, { ...draft, save: { state: "failed", why: "The checkout is read-only." } }, acts, {});
  assert.match(body.textContent, /Could not save your map\. The checkout is read-only\./);
  assert.match(body.textContent, /Retry/);
  assert.equal(Boolean(body.querySelector(".map-drafting-finish")), false);
  assert.ok(!body.textContent.includes("Open a draft PR"));
});
