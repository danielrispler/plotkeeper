// Update map's chip and panel (spec danielrispler/plotkeeper#1092, "Update map"; tickets #1104 and #1105), run on the `tsc` output: the
// chip and the panel are patched, so their buttons act on what they show now. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument, tauri } from "./dom.mjs";
import { usagePlans } from "./usage-plans.mjs";

globalThis.document = fakeDocument({ body: new El("body") });
const calls = [];
// The run the server holds, which `map_draft` answers.
/** @type {any} */
let held = null;
const reason = "Background runs need Claude Code's OS sandbox, which native Windows does not have. Inside WSL2 they can run as on Linux.";
const scope = { parts: [{ id: "a", new: false, files: 2 }], estimate: null, plan: "unknown", run_unavailable: reason, prompt: "Update a", leftover: false };
tauri(calls, (command) => command === "map_update_scope" ? scope : command === "map_draft" ? held : null);
const { drawUpdate, updateLanded } = await import("../../dist/map-update.js");
const { hintOf } = await import("../../dist/dom.js");
/** @type {string[]} */
const clipboard = [];
Object.defineProperty(globalThis, "navigator", { configurable: true, value: { clipboard: { writeText: async (words) => void clipboard.push(words) } } });
Object.assign(globalThis.window, { dispatchEvent: () => true });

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

test("the estimate of one of a project's maps closes when the other shows, and Start names the map it is for", async () => {
  held = null;
  const before = { ...scope };
  Object.assign(scope, { run_unavailable: null });
  const chip = /** @type {any} */ (document.createElement("div"));
  const panel = /** @type {any} */ (document.createElement("div"));
  const draw = (personal) => drawUpdate(chip, panel, { ...stateOf("/w/both", ["a"]), personal }, true, () => {});
  draw(true);
  await settled();
  button(chip, "Update map").click();
  await settled();
  assert.equal(panel.hidden, false);
  // A read of the same map leaves it open.
  draw(true);
  assert.equal(panel.hidden, false);
  draw(false);
  assert.equal(panel.hidden, true);
  for (const [personal, which] of [[false, "team"], [true, "mine"]]) {
    draw(personal);
    button(chip, "Update map").click();
    await settled();
    button(panel, "Start Update map").click();
    assert.deepEqual(calls.at(-1), ["map_update_start", { project: "/w/both", which }]);
    await settled();
  }
  // A run shows whichever map does: it keeps the map it writes.
  held = runOf("checking");
  updateLanded("/w/both");
  await settled();
  draw(false);
  assert.ok(button(panel, "Stop the run"));
  Object.assign(scope, before);
});

// The panel with the estimate open for `project`, by the chip's press.
const opened = async (project) => {
  const chip = /** @type {any} */ (document.createElement("div"));
  const panel = /** @type {any} */ (document.createElement("div"));
  drawUpdate(chip, panel, stateOf(project, ["a"]), true, () => {});
  await settled();
  button(chip, "Update map").click();
  await settled();
  return panel;
};

test("Update map's one usage line follows the plan, warns above 15 parts, and stays with no recorded run (#1272)", async () => {
  const [subscription, api, unknown] = usagePlans;
  const sub = subscription.line, login = unknown.line;
  const warning = " Large update: may use a large share of your plan's limit";
  const none = "No estimate yet: no Update map run is recorded.";
  /** @type {[string, string, any, number, string, string | null][]} */
  const rows = [
    ["a subscription", "max", subscription.figure, 15, sub, subscription.hover],
    ["a subscription, large", "max", subscription.figure, 16, sub + warning, subscription.hover],
    ["an API key", "api", api.figure, 15, api.line, api.hover],
    ["an API key, large", "api", api.figure, 16, `${api.line} · Large update`, api.hover],
    ["an unknown plan", "unknown", unknown.figure, 15, login, null],
    ["an unknown plan, large", "unknown", unknown.figure, 16, login + warning, null],
    ["a subscription with no run", "pro", null, 1, sub, none],
    ["Ultra with no run", "ultra", null, 16, sub + warning, none],
    ["an API key with no run", "api", null, 1, "No cost estimate yet", null],
    ["an API key with no run, large", "api", null, 16, "No cost estimate yet · Large update", null],
    ["an unknown plan with no run", "unknown", null, 1, login, null],
  ];
  held = null;
  const before = { ...scope };
  for (const [at, [name, plan, estimate, count, words, hover]] of rows.entries()) {
    const parts = Array.from({ length: count }, (_, i) => ({ id: `p${i}`, new: false, files: 2 }));
    Object.assign(scope, before, { run_unavailable: null, plan, estimate, parts });
    const panel = await opened(`/w/usage-${at}`);
    const line = panel.querySelector(".map-update-line");
    assert.match(line.text, /^\d+ parts? · about [^·]+ · /, name);
    assert.equal(line.text.split(" · ").slice(2).join(" · "), words, name);
    assert.equal(hintOf(line)?.textContent ?? null, hover, name);
    assert.equal(line.getAttribute("tabindex"), hover && "0", `${name}: its hover opens on focus`);
    assert.equal(panel.querySelector(".run-cost"), null, `${name}: one usage line`);
    assert.doesNotMatch(hintOf(button(panel, "Start Update map"))?.textContent ?? "", /plan/, name);
  }
  Object.assign(scope, before, { run_unavailable: null, parts: [] });
  const panel = await opened("/w/usage-none");
  assert.equal(panel.querySelector(".map-update-line"), null, "nothing to update");
  assert.equal(button(panel, "Start Update map"), undefined);
  Object.assign(scope, before);
});

test("a plan found while Update map's estimate is open gives its line a hover that opens (#1272)", async () => {
  const [subscription] = usagePlans;
  held = null;
  const before = { ...scope };
  Object.assign(scope, before, { run_unavailable: null });
  const open = await opened("/w/usage-found");
  Object.assign(scope, { plan: "max", estimate: subscription.figure });
  drawUpdate(/** @type {any} */ (document.createElement("div")), open, stateOf("/w/usage-found", ["a"]), true, () => {});
  const found = open.querySelector(".map-update-line");
  assert.equal(hintOf(found)?.textContent, subscription.hover);
  assert.ok(found.listeners.focus && found.listeners.pointerenter, "the redrawn line opens its hover");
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

test("Update map's Copy makes the folder the agent writes in for a Personal map, and starts nothing for a Shared one", async () => {
  held = null;
  const before = { ...scope };
  Object.assign(scope, before, { run_unavailable: reason });
  for (const [i, personal] of [true, false].entries()) {
    const project = `/w/copy-${i}`;
    const chip = /** @type {any} */ (document.createElement("div"));
    const panel = /** @type {any} */ (document.createElement("div"));
    drawUpdate(chip, panel, /** @type {any} */ ({ ...stateOf(project, ["a"]), personal }), true, () => {});
    await settled();
    button(chip, "Update map").click();
    await settled();
    calls.length = clipboard.length = 0;
    all(panel).find((node) => node.tag === "button" && node.getAttribute("aria-label") === "Copy the prompt").click();
    assert.deepEqual(clipboard, [scope.prompt], "the server's prompt, in the press");
    await settled();
    assert.deepEqual(calls.filter(([command]) => command === "map_import_start"), personal ? [["map_import_start", { project, update: true }]] : []);
  }
  Object.assign(scope, before);
});
