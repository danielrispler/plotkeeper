// The notice of the deletions that are not finished (#1542): what is left, with Retry, and Forget where only git refs are. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { Live, fakeDocument, tauri } from "./dom.mjs";
import { readDeletions } from "../../dist/erase.js";

const elements = new Map();
const get = (id) => elements.get(id) ?? elements.set(id, Object.assign(new Live("div"), { id, hidden: true })).get(id);
globalThis.document = fakeDocument({ getElementById: get, body: new Live("body") }, Live);
Object.assign(globalThis, { window: {} });
const settled = () => new Promise((done) => setImmediate(done));

test("the notice names what is left of each deletion, and Retry and Forget act on the one they stand by (#1542)", async () => {
  const calls = [];
  // Two deletions of one id, as a resumed session that was deleted again: only their times tell them apart.
  let list = [
    { id: "s1", at: 1_000, left: ["the git refs of its turns in /w/app"], can_forget: true },
    { id: "s1", at: 2_000, left: ["usage/s1.json: denied"], can_forget: false },
  ];
  /** @type {(error?: string) => void} */
  let answer = () => {};
  tauri(calls, (command) => {
    if (command === "unfinished_deletions") return structuredClone(list);
    return new Promise((resolve, reject) => (answer = (error) => (error ? reject(new Error(error)) : resolve(null))));
  });
  const toast = get("deletion-toast");
  const entries = () => toast.querySelectorAll(".deletion");
  const button = (at, verb) => toast.querySelector(`[data-key="s1 ${at} ${verb}"]`);
  const acts = () => calls.filter(([command]) => command !== "unfinished_deletions");

  readDeletions();
  await settled();
  assert.equal(toast.popoverOpen, true);
  assert.equal(entries().length, 2);
  assert.match(entries()[0].textContent, /the git refs of its turns in \/w\/app.*Forget: plotkeeper stops trying, and those refs stay in the repository/);
  assert.match(entries()[1].textContent, /usage\/s1\.json: denied/);
  assert.deepEqual([!!button(1_000, "forget"), !!button(2_000, "forget"), !!button(2_000, "retry")], [true, false, true]);

  const retry = button(2_000, "retry");
  retry.click();
  await settled();
  assert.deepEqual([retry.getAttribute("aria-disabled"), retry.textContent, button(1_000, "retry").getAttribute("aria-disabled")], ["true", "Retrying…", null]);
  retry.click();
  assert.deepEqual(acts(), [["retry_deletion", { id: "s1", at: 2_000 }]], "pressed twice, asked once");
  answer("Some of the deleted session could not be erased yet: usage/s1.json: denied");
  await settled();
  assert.match(entries()[1].textContent, /could not be erased yet/);
  assert.equal(retry.getAttribute("aria-disabled"), null);

  button(1_000, "forget").click();
  await settled();
  assert.deepEqual(acts().at(-1), ["forget_deletion", { id: "s1", at: 1_000 }]);
  list = [list[1]];
  answer();
  await settled();
  assert.equal(entries().length, 1);

  // Dismissed, it stays so until what is unfinished changes.
  toast.querySelector('[aria-label="Dismiss"]').click();
  readDeletions();
  await settled();
  assert.equal(toast.popoverOpen, false);
  list = [];
  readDeletions();
  await settled();
  assert.deepEqual([toast.popoverOpen, entries().length], [false, 0], "done, it goes by itself");
});
