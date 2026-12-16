// Update map's chip and panel (spec danielrispler/plotkeeper#1092, "Update map"; tickets #1104 and #1105), run on the `tsc` output: the
// chip and the panel are patched, so their buttons act on what they show now. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument, tauri } from "./dom.mjs";

globalThis.document = fakeDocument({ body: new El("body") });
const calls = [];
// The run the server holds, which `map_draft` answers.
/** @type {any} */
let held = null;
const reason = "Background runs need Claude Code's OS sandbox, which native Windows does not have. Inside WSL2 they can run as on Linux.";
const scope = { parts: [{ id: "a", new: false, files: 2 }], estimate: null, run_unavailable: reason, prompt: "Update a", leftover: false };
tauri(calls, (command) => command === "map_update_scope" ? scope : command === "map_draft" ? held : null);
const { drawUpdate, updateLanded } = await import("../../dist/map-update.js");

const all = (node) => [node, ...node.childNodes.filter((child) => child instanceof El).flatMap(all)];
const button = (box, words) => all(box).find((node) => node.tag === "button" && node.text.includes(words));
const settled = () => new Promise((resolve) => setTimeout(resolve, 0));
const stateOf = (project, drifted) => /** @type {any} */ ({ project, status: "loaded", from: "default-branch", source: null, drifted });
const runOf = (state) => ({
  update: true, map: "{}", groups: [{ parts: ["a"], zones: [], state, why: null, redraft: false, undone: false, check: true }],
  proposals: [], verdicts: {}, rewritten: {}, settled: [], not_written: [], loose: [], ready: state === "done", path: "/w/three/system-map.json", pr_muted: null,
});

test("the chip and the run's Stop or Done act on the project and the run they show now", async () => {
  const chip = /** @type {any} */ (document.createElement("div"));
  const panel = /** @type {any} */ (document.createElement("div"));
  // The same chip drawn for one project, then another: its press reads what the other would cover.
  drawUpdate(chip, panel, stateOf("/w/one", ["a"]), true, () => {});
  drawUpdate(chip, panel, stateOf("/w/two", ["a", "b"]), true, () => {});
  await settled();
  button(chip, "Update map").click();
  assert.deepEqual(calls.at(-1), ["map_update_scope", { project: "/w/two" }]);
  await settled();

  assert.ok(all(panel).some((node) => node.text === reason + " Give this to your own agent, in the project:"), panel.text);
  assert.ok(all(panel).some((node) => node.tag === "pre" && node.text === scope.prompt));
  assert.equal(button(panel, "Start Update map"), undefined);

  // A run still checking offers Stop the run; once it ends with nothing left, the same button is Done, which asks nothing.
  held = runOf("checking");
  drawUpdate(chip, panel, stateOf("/w/three", ["a"]), true, () => {});
  await settled();
  assert.ok(button(panel, "Stop the run"));
  held = runOf("done");
  updateLanded("/w/three");
  await settled();
  button(panel, "Done").click();
  await settled();
  assert.deepEqual(calls.at(-1), ["map_draft_discard", { project: "/w/three" }]);
});

test("with parts to update and no recorded run, the panel says there is no cost estimate yet, and Start stays", async () => {
  const none = "No cost estimate yet: no Update map run recorded";
  const rows = [
    { name: "no history", over: {}, line: none },
    { name: "a recorded run", over: { estimate: { text: "$1.20", measured: null } }, line: "Costs $1.20" },
    { name: "nothing to update", over: { parts: [] }, line: undefined },
  ];
  held = null;
  const before = { ...scope };
  for (const [at, { name, over, line }] of rows.entries()) {
    Object.assign(scope, before, { run_unavailable: null }, over);
    const chip = /** @type {any} */ (document.createElement("div"));
    const panel = /** @type {any} */ (document.createElement("div"));
    drawUpdate(chip, panel, stateOf(`/w/cost-${at}`, ["a"]), true, () => {});
    await settled();
    button(chip, "Update map").click();
    await settled();
    assert.equal(panel.querySelector(".map-update-cost")?.text, line, name);
    assert.equal(Boolean(button(panel, "Start Update map")), scope.parts.length > 0, name);
  }
  Object.assign(scope, before);
});

test("Update map lists each flag it cannot rewrite and reports all clear only with no flags", async () => {
  const chip = /** @type {any} */ (document.createElement("div"));
  const panel = /** @type {any} */ (document.createElement("div"));
  const project = "/w/flags";
  const law = { part: "a", item: "law:atomic/text", name: "atomic", summary: "Writes can overlap.", changed: false };
  const link = { part: "a", item: "link:reads/reason", name: "Store → Reader", summary: "The reader uses a snapshot.", changed: true };
  const purpose = { part: "a", item: "part:a/purpose", name: "Store purpose", summary: "It also keeps backups.", changed: false };
  const caption = { part: "a", item: "part:a/caption", name: "Store caption", summary: "It omits backups.", changed: false };
  const rows = [
    { name: "law only", flags: [law], lines: ["atomic · Writes can overlap."] },
    { name: "shared link", flags: [law, link, { ...link, part: "b" }], lines: ["atomic · Writes can overlap.", "Store → Reader · The reader uses a snapshot. · changed, not checked yet"] },
    { name: "rewritable text", flags: [purpose, caption], lines: [] },
    { name: "no flags", flags: undefined, lines: [] },
  ];
  held = runOf("done");
  drawUpdate(chip, panel, stateOf(project, ["a", "b"]), true, () => {});
  await settled();
  for (const { name, flags, lines } of rows) {
    held = { ...runOf("done"), drift_flags: flags };
    updateLanded(project);
    await settled();
    const status = all(panel).find((node) => node.getAttribute("role") === "status");
    assert.equal(status?.text, flags ? "Some map text is still flagged" : "Everything checked is still true", name);
    const flagList = panel.querySelector(".map-drift-flags");
    assert.deepEqual(flagList ? all(flagList).filter((node) => node.tag === "li").map((node) => node.text) : [], lines, name);
  }
});
