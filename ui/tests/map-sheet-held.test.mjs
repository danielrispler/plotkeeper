// A part's held items on its sheet (spec #520, ticket #525), run on the `tsc` output: an item with no paths is drawn as a note, so it never
// reads as a section heading; an item with paths is unchanged.
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument, tauri } from "./dom.mjs";

const calls = [];
let reply = "worktree";
tauri(calls, (command) => (command === "open_in_editor" ? reply : null));
globalThis.document = fakeDocument({ body: new El("body") });
// The stand-in media query: never reduced motion.
globalThis.matchMedia = () => /** @type {any} */ ({ matches: false, addEventListener() {} });
const { heldList } = await import("../../dist/map-sheet.js");
const { MAIN_CHECKOUT, pathLink } = await import("../../dist/editor-link.js");
const later = () => new Promise((done) => setTimeout(done, 10));

const all = (node) => [node, ...node.childNodes.filter((child) => child instanceof El).flatMap(all)];
const words = (node) => node.childNodes.map((child) => (child instanceof El ? words(child) : child.text)).join("");
const classed = (node, name) => all(node).filter((each) => each.className.split(" ").includes(name));

test("a held item with no paths is drawn as a note: its name in italics, then \"· note\", then its text; one with paths is unchanged", () => {
  const list = /** @type {any} */ (heldList("/p", [
    { name: "Plugins", text: "One per agent.", files: ["agents/claude/plugin.json"] },
    { name: "Rendering", text: "How a plugin's output is drawn.", files: [] },
  ]));
  const [withPaths, without] = list.childNodes.filter((child) => child instanceof El);
  assert.deepEqual(classed(list, "sheet-held-note"), [without], "only the item without paths is a note");
  assert.equal(classed(withPaths, "sheet-held-kind").length, 0, "an item with paths has no \"· note\"");
  assert.deepEqual(classed(withPaths, "sheet-held-name").map(words), ["Plugins"]);
  assert.deepEqual(classed(withPaths, "sheet-held-files").length, 1);
  assert.deepEqual(classed(without, "sheet-held-name").map(words), ["Rendering"], "the name stands alone, for the italics");
  assert.deepEqual(classed(without, "sheet-held-kind").map(words), ["· note"]);
  assert.equal(words(without), "Rendering · noteHow a plugin's output is drawn.");
  assert.equal(classed(without, "sheet-held-files").length, 0);
});

test("a part sheet's held file is a link that opens the main checkout's copy (project, no root); a folder stays plain text", async () => {
  calls.length = 0;
  const list = /** @type {any} */ (heldList("/p", [{ name: "Plugins", text: "One per agent.", files: ["agents/claude/plugin.json", "ui/tests/"] }]));
  const [file, folder] = classed(list, "sheet-held-files")[0].childNodes.filter((child) => child instanceof El);
  assert.equal(words(file), "agents/claude/plugin.json↗");
  assert.equal(file.getAttribute("aria-label"), "Open in editor: agents/claude/plugin.json");
  assert.equal(folder.tag, "code", "a folder is plain text");
  assert.equal(words(folder), "ui/tests/");
  reply = "main";
  file.listeners.click();
  await later();
  assert.deepEqual(calls, [["open_in_editor", { project: "/p", path: "agents/claude/plugin.json" }]]);
  // A part's file always opens the main checkout's copy, and has no PR whose branch could be missing: nothing is said.
  await new Promise((done) => setTimeout(done, 150));
  const region = [.../** @type {any} */ (globalThis.document.body).childNodes].find((child) => child instanceof El && child.getAttribute("role") === "status");
  assert.equal(region?.text ?? "", "", "a part's file says nothing of a PR's branch");
});

test("a brief's file link sends the PR's branch and commit as head, and says the main checkout was used only when the reply says so", async () => {
  const said = [];
  const head = { branch: "feature", commit: "a".repeat(40) };
  calls.length = 0;
  reply = "worktree";
  const link = /** @type {any} */ (pathLink("/p", "ui/a.ts", { head, said: (line) => said.push(line) }));
  link.listeners.click();
  await later();
  assert.deepEqual(calls, [["open_in_editor", { project: "/p", head, path: "ui/a.ts" }]]);
  assert.deepEqual(said, [null], "the line is cleared when a worktree opened");
  reply = "main";
  link.listeners.click();
  await later();
  assert.deepEqual(said, [null, MAIN_CHECKOUT]);
  reply = "head";
  link.listeners.click();
  await later();
  assert.deepEqual(said, [null, MAIN_CHECKOUT, null], "the main checkout on the PR's head says nothing");
  // The line itself is redrawn with the brief, so it is not live: the click says it once in the page's status region.
  await new Promise((done) => setTimeout(done, 150));
  const region = [.../** @type {any} */ (globalThis.document.body).childNodes].find((child) => child instanceof El && child.getAttribute("role") === "status");
  assert.equal(region?.text, MAIN_CHECKOUT, "a reply of main is announced");
  assert.equal(MAIN_CHECKOUT, "Opened the main checkout's copy: the PR's branch isn't checked out");
});
