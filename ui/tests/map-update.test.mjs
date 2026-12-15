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
  const group = (state) => ({ parts: ["a"], zones: [], state, why: null, redraft: false, undone: false, check: true });
  held = { update: true, map: "{}", groups: [group("checking")], proposals: [], verdicts: {}, rewritten: {}, settled: [], not_written: [], loose: [], ready: false, path: "/w/three/system-map.json", pr_muted: null };
  drawUpdate(chip, panel, stateOf("/w/three", ["a"]), true, () => {});
  await settled();
  assert.ok(button(panel, "Stop the run"));
  held = { ...held, groups: [group("done")], ready: true };
  updateLanded("/w/three");
  await settled();
  button(panel, "Done").click();
  await settled();
  assert.deepEqual(calls.at(-1), ["map_draft_discard", { project: "/w/three" }]);
});
