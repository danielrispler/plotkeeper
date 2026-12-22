// The plan view (spec #892, ticket #899): a waiting plan opens in the left panel in place of the story, one step at a time beside a rail
// of step numbers, with the decision bar at its foot; "Back to the story" leaves it for the story, whose dock keeps a row that opens it
// again. Drawn through the story's own redraw (`showView`) on the tests' small DOM (`dom.mjs`). Run: `npm test`.
import { test, mock } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { connect, fakeDocument, Live } from "./dom.mjs";

mock.timers.enable({ apis: ["setInterval", "Date"], now: 1_800_000_000_000 });
const page = new Map();
const byId = (id) => page.get(id) ?? page.set(id, connect(document.createElement("div"))).get(id);
globalThis.document = fakeDocument(
  {
    getElementById: byId,
    body: { dataset: {}, classList: { contains: () => true, add() {}, remove() {}, toggle() {} } },
    visibilityState: "visible",
    addEventListener() {},
  },
  Live,
);
globalThis.marked = createRequire(import.meta.url)("marked");

// The server as these tests play it: every `invoke` recorded, `replies[command]` answering, and the `ask` event sent by `asks(...)`.
/** @type {unknown[][]} */
const calls = [];
/** @type {Record<string, (args: any) => unknown>} */
const replies = {};
/** @type {(asks: unknown[]) => void} */
let sendAsks = () => {};
// The window's events the page sent, by name.
/** @type {string[]} */
const sentEvents = [];
globalThis.window = /** @type {any} */ ({
  addEventListener() {},
  dispatchEvent: (event) => sentEvents.push(event.type),
  __TAURI__: {
    core: {
      // biome-ignore lint/suspicious/useAwait: a stand-in for an async API
      invoke: async (command, args) => {
        calls.push([command, args]);
        return replies[command]?.(args) ?? null;
      },
    },
    event: {
      listen: (name, run) => {
        if (name === "ask") sendAsks = (asks) => run({ payload: asks });
        return Promise.resolve(() => {});
      },
    },
  },
});

const { showCards, showView, startStory } = await import("../../dist/story.js");
const { rewatch, startWatching } = await import("../../dist/answer.js");
const { answerPlace, startPlanView } = await import("../../dist/plan-view.js");
const { answerKey } = await import("../../dist/questions.js");
const { setSelection, studio } = await import("../../dist/state.js");
const { shownMode } = await import("../../dist/banner.js");
startStory(() => {});
startWatching(() => showView(studio.selection));
// The project's map as the plan view reads it: two parts, and laws on one of them.
const part = (id, name) => ({ id, name, caption: "", purpose: "", holds: [], tier: "core", paths: [] });
const law = (id, on, text, backing = "check") => ({ id, on, text, backing });
/** @type {any} */
const doc = {
  parts: [part("page", "The page"), part("server", "The server")],
  laws: [
    law("row-height", "page", "Every row keeps the same height when folded or open."),
    law("no-sideways", "page", "The list never scrolls sideways.", "trust"),
    law("server-law", "server", "The server answers on 127.0.0.1 only."),
  ],
};
startPlanView({ mapOf: (project) => (project === "/w/p" ? doc : null) });
const later = () => new Promise((done) => setImmediate(done));

const NOW = 1_800_000_000_000;
/** @returns {any} */
const sessionOf = (fields = {}) => ({
  id: "s1", capabilities: { agent: "claude", asks: true, replies: true, turn_trees: true, permission_mode: true }, model: null, cwd: "/w/p", folder_name: "p",
  project: "/w/p", name: "Plan", prompt_name: null, resume_id: "s1", permission_mode: "plan", cleared: [],
  landed: false, last_step: null, started_at: NOW - 3600e3, last_event_at: NOW, turn_span: null, step_span: null, state: "needs_you",
  agents: [], asker: null, prompts: [], turns: [], questions: [], blocked_commands: [], returned: null,
  transcript: { intention: null, steps_ago: 0, unavailable: null, responses: [], effort: null, context: null },
  identity: { issue: null, pr: null, name: "p" }, work: { kind: null, phases: [], agent_ms: 0, estimate: { range: null, depends_on_you: false } }, seen: 0, since_looked: { turns: 0 },
  terminal: null, stopped_waiting: [],
  ...fields,
});
const plan = [
  "# Row controls",
  "",
  "## Fold toggle",
  "Add a fold toggle to each row that has subagents.",
  "",
  "## Delete column",
  "Move the delete into its own column.",
].join("\n");
const planAsk = (nonce = "p1", text = plan) => ({ nonce, hook_event_name: "PermissionRequest", tool_name: "ExitPlanMode", tool_input: { plan: text }, agent_id: null, asked_ms: 1 });
// Selects `session` and draws the story, as the page does on a selection.
const draw = (session) => {
  const selected = { session, agent: null };
  setSelection(selected);
  showView(selected);
};
const buttons = (node) => node.find("button");
const named = (node, label) => buttons(node).find((button) => button.text === label || button.getAttribute("aria-label") === label);

test("a waiting plan opens the plan view in place of the story; Back to the story leaves it, and the dock's row opens it again", async () => {
  draw(sessionOf());
  sendAsks([planAsk()]);
  await later();
  const view = byId("plan-view");
  assert.equal(view.hidden, false, "the plan view shows");
  assert.match(view.text, /Fold toggle/);
  // The story's redraw, as each session update brings, keeps the view open and its nodes.
  const bar = view.querySelector(".plan-bar");
  draw(sessionOf());
  assert.equal(view.hidden, false, "a redraw keeps it open");
  assert.equal(view.querySelector(".plan-bar"), bar, "the same bar");

  named(view, "Back to the story").click();
  assert.equal(view.hidden, true, "back to the story");
  assert.equal(studio.plan, null, "no plan step for the map while the story shows");
  draw(sessionOf());
  assert.equal(view.hidden, true, "a redraw leaves the story shown");
  const dock = byId("dock");
  assert.equal(dock.hidden, false);
  assert.equal(dock.querySelector(".decision"), null, "the dock holds no plan card");
  const row = named(dock, "Plan waiting: open the plan view");
  assert.ok(row, "the dock's plan row");
  row.click();
  assert.equal(view.hidden, false, "the row opens the plan view");
  assert.equal(row.hidden, true, "the dock's row for the plan the view shows is hidden");
  assert.equal(dock.hidden, true, "and the dock with it, holding nothing else");
});

// Ticket #977: the mode is held while Daniel reads, so a plan that comes while Context mode shows docks as its row and leaves the story
// where it is; the row is an act in the view, which opens it.
test("a plan that comes while Context mode is held docks as its row and leaves the story; the row opens the plan view", async () => {
  draw(sessionOf({ id: "c9", resume_id: "c9", state: "running" }));
  draw(sessionOf({ id: "c9", resume_id: "c9", state: "needs_you" }));
  sendAsks([planAsk("c9p", "# Held\n\n## Step\nDo it.")]);
  await later();
  const view = byId("plan-view");
  assert.equal(view.hidden, true, "the story stays while Context mode is held");
  const row = named(byId("dock"), "Plan waiting: open the plan view");
  assert.ok(row, "the plan waits in the dock at once");
  row.click();
  assert.equal(view.hidden, false, "the row opens the plan view");
  draw(sessionOf({ id: "c9", resume_id: "c9", state: "needs_you" }));
  assert.equal(view.hidden, false, "and a redraw keeps it open");
});

// #1463: approved before the story redrew, the row's release was still pending, so the next draw held Decision mode over an answered plan.
test("a plan opened from its row and approved at once leaves Context mode once the session moves on", async () => {
  const at = (state) => draw(sessionOf({ id: "c10", resume_id: "c10", state }));
  at("running");
  at("needs_you");
  sendAsks([planAsk("c10p", "# Quick\n\n## Step\nDo it.")]);
  await later();
  named(byId("dock"), "Plan waiting: open the plan view").click();
  named(byId("plan-view"), "Approve · auto mode").click();
  await later();
  at("needs_you");
  at("running");
  assert.equal(shownMode("c10"), "context");
});

// The hint a button names (`dom.ts`, `hint`): the stand-in is a div, so it is named by data-hint or interestfor.
const hintOf = (button) => {
  const id = button.getAttribute("interestfor") ?? button.getAttribute("data-hint");
  return [...byId("hints").childNodes].find((node) => node.getAttribute?.("id") === id)?.textContent;
};
const threeSteps = ["# Rows", "", "## Fold toggle", "Add a fold toggle.", "", "## Delete column", "Move the delete.", "", "## Verification", "- Rows fold."].join("\n");

test("the step rail numbers the steps, titles each on hover, marks the current and the seen ones; Back and Next move through them", async () => {
  draw(sessionOf());
  sendAsks([planAsk("p2", threeSteps)]);
  await later();
  const view = byId("plan-view");
  const rail = () => view.querySelector(".plan-steps");
  const numbers = () => buttons(rail());
  const current = () => view.querySelector(".plan-title")?.text;
  assert.ok(rail(), "the step rail");
  assert.deepEqual(numbers().map((b) => b.text), ["1", "2", "3"]);
  assert.deepEqual(numbers().map((b) => b.getAttribute("aria-label")), ["Step 1: Fold toggle", "Step 2: Delete column", "Step 3: Verification"]);
  assert.deepEqual(numbers().map(hintOf), ["1. Fold toggle", "2. Delete column", "3. Verification"]);
  const marks = () => numbers().map((b) => [b.getAttribute("aria-current"), b.classList.contains("seen")]);
  assert.deepEqual(marks(), [["step", true], [null, false], [null, false]]);
  assert.equal(current(), "Fold toggle");
  assert.equal(named(view, "Back"), undefined, "no Back on the first step");

  named(view, "Next: Delete column").click();
  assert.equal(current(), "Delete column");
  assert.deepEqual(marks(), [[null, true], ["step", true], [null, false]]);
  // A redraw keeps the step.
  draw(sessionOf());
  assert.equal(current(), "Delete column");
  named(view, "Back").click();
  assert.equal(current(), "Fold toggle");
  numbers()[2].click();
  assert.equal(current(), "Verification");
  assert.equal(buttons(view).find((b) => b.text.startsWith("Next")), undefined, "no Next on the last step");
  assert.deepEqual(marks(), [[null, true], [null, true], ["step", true]]);
});

// The fixture plan of the sections: a step with points, a change of how it works, a new file and a law it names; one that runs commands
// and holds another code block; a checks step; and a "Files to modify" file no step names.
const sectioned = [
  "# Rows",
  "",
  "## Fold toggle",
  "Add a fold toggle to each row in `ui/list.ts`. Draw it in `ui/fold.ts` with CSS instead of a canvas. Every row keeps the same height when folded.",
  "- Keep the toggle beside the name.",
  "",
  "## Run it",
  "Run `npm run check` first.",
  "```bash",
  "cargo test -p studio-core",
  "```",
  "```json",
  '{ "fold": true }',
  "```",
  "",
  "## Verification",
  "- The toggle folds the row.",
  "",
  "## Files to modify",
  "- `docs/rows.md`",
].join("\n");
const placed = (path, fields) => ({ path, relative: path, place: "part", part: "page", exists: true, file: true, ...fields });
replies.plan_files = ({ paths }) => ({
  root: "/w/p",
  files: paths.map((path) =>
    path === "ui/fold.ts" ? placed(path, { exists: false }) : path === "docs/rows.md" ? placed(path, { place: "unowned", part: null }) : placed(path),
  ),
});
// Each section of the step shown: its label and its text, in order.
const sectionsOf = (view) => view.querySelectorAll(".plan-section").map((section) => [section.querySelector(".label")?.text, section.text]);

test("each section of a step, from a fixture plan: what changes, how it works, runs, checks, files by part and the laws on them", async () => {
  draw(sessionOf());
  calls.length = 0;
  sendAsks([planAsk("p3", sectioned)]);
  await later();
  const view = byId("plan-view");
  assert.deepEqual(calls.filter(([command]) => command === "plan_files"), [ ["plan_files", { session: "s1", paths: ["ui/list.ts", "ui/fold.ts", "docs/rows.md"] }]]);
  assert.equal(view.querySelector(".plan-tags")?.text, "Step 1 of 3The page");
  assert.equal(view.querySelector(".plan-title")?.text, "Fold toggle");
  assert.equal(view.querySelector(".plan-lead")?.text, "Add a fold toggle to each row in ui/list.ts.");
  const first = sectionsOf(view);
  assert.deepEqual(first.map(([label]) => label), ["What changes", "Files", "Laws on these parts"]);
  assert.equal(first[0][1], "What changesEvery row keeps the same height when folded.Keep the toggle beside the name.Changes how it worksDraw it in ui/fold.ts with CSS instead of a canvas.");
  assert.equal(first[1][1], "FilesThe pageui/list.ts↗ui/fold.tsnew");
  const laws = view.querySelectorAll(".plan-law");
  assert.deepEqual(laws.map((node) => [node.text, node.classList.contains("named")]), [
    ["Law on The page · checked · named in the planEvery row keeps the same height when folded or open.", true],
    ["Law on The page · trustedThe list never scrolls sideways.", false],
  ]);

  // The map's light reads which step is current and the parts of each, with the new files on each part (#900).
  const light = (step) => ({
    session: "s1",
    project: "/w/p",
    step,
    steps: [{ title: "Fold toggle", parts: [{ id: "page", fresh: ["ui/fold.ts"] }] }, { title: "Run it", parts: [] }, { title: "Verification", parts: [] }],
  });
  assert.deepEqual(studio.plan, light(0));
  sentEvents.length = 0;
  named(view, "Next: Run it").click();
  assert.deepEqual(studio.plan, light(1));
  assert.deepEqual(sentEvents, ["plan"], "the map is told");
  // The pointer on a step's number previews its parts on the map, and leaving it ends the preview.
  const third = named(view, "Step 3: Verification");
  third.listeners.pointerenter();
  assert.equal(studio.planPreview, 2);
  third.listeners.pointerleave();
  assert.equal(studio.planPreview, null);
  third.listeners.focus();
  assert.equal(studio.planPreview, 2, "the keyboard's focus previews too");
  third.listeners.blur();
  assert.deepEqual(sentEvents, ["plan", "plan", "plan", "plan", "plan"]);
  assert.deepEqual(sectionsOf(view), [
    ["What changes", 'What changes{ "fold": true }'],
    ["Runs", "Runs$ npm run check\n$ cargo test -p studio-core"],
  ]);
  named(view, "Next: Verification").click();
  assert.equal(view.querySelector(".plan-lead"), null, "a checks step has no lead");
  assert.deepEqual(sectionsOf(view), [
    ["Checks", "ChecksThe toggle folds the row."],
    ["Files", "FilesAlso nameddocs/rows.md↗"],
  ]);
});

// #882's Open in editor, in the session's checkout: the git top level the server names, which may hold the session's folder. A plan's
// absolute path inside it is read against it, so the server is asked again once it named a checkout other than the folder.
test("a file that is there opens in the editor in the session's checkout; a new one is text tagged new", async () => {
  const session = sessionOf({ id: "s2", resume_id: "s2", cwd: "/w/p/core" });
  const text = ["# Core", "", "## Edit", "Change `/w/p/core/src/a.rs` and add `ui/fold.ts`."].join("\n");
  const was = replies.plan_files;
  replies.plan_files = ({ paths }) => ({ root: "/w/p", files: paths.map((path) => placed(path, path === "ui/fold.ts" ? { exists: false } : {})) });
  sendAsks([]);
  draw(session);
  calls.length = 0;
  sendAsks([planAsk("p4", text)]);
  await later();
  await later();
  replies.plan_files = was;
  const asked = calls.filter(([command]) => command === "plan_files").map(([, args]) => /** @type {any} */ (args).paths);
  assert.deepEqual(asked, [["src/a.rs", "ui/fold.ts"], ["core/src/a.rs", "ui/fold.ts"]], "read against the folder, then asked again against the checkout");
  const view = byId("plan-view");
  const link = named(view, "Open in editor: core/src/a.rs");
  assert.ok(link, "the file that is there is a link");
  calls.length = 0;
  link.click();
  await later();
  assert.deepEqual(calls, [["open_in_editor", { project: "/w/p", path: "core/src/a.rs", root: "/w/p" }]]);
  const fresh = view.querySelector(".plan-new");
  assert.equal(fresh?.text, "ui/fold.tsnew");
  assert.deepEqual(buttons(fresh), [], "a new file is not pressable");
});

// Spec #1035, "Errors and loading": a plan whose files could not be read says so in its Files section, with Try again, and is not shown as
// having none; Try again asks again, and the files the server then gives take the error's place.
test("a plan whose files could not be read shows an error with Try again, not an empty plan, and Try again reads them again", async () => {
  const session = sessionOf({ id: "s3", resume_id: "s3" });
  const was = replies.plan_files;
  let refused = true;
  replies.plan_files = (args) => {
    if (refused) throw new Error("the checkout is locked");
    return was(args);
  };
  sendAsks([]);
  draw(session);
  sendAsks([planAsk("p5", sectioned)]);
  await later();
  const view = byId("plan-view");
  const files = () => view.querySelectorAll(".plan-section").find((one) => one.querySelector(".label")?.text === "Files");
  const alert = view.find("p").find((one) => one.getAttribute("role") === "alert");
  assert.match(alert?.text ?? "", /^The plan's files could not be read\./);
  assert.ok(files()?.text.includes("could not be read"), "the Files section holds the error");
  refused = false;
  calls.length = 0;
  buttons(alert).find((button) => button.text === "Try again").click();
  await later();
  replies.plan_files = was;
  assert.equal(calls.filter(([command]) => command === "plan_files").length, 1, "Try again asks the server again");
  assert.equal(view.find("p").some((one) => one.getAttribute("role") === "alert"), false);
  assert.ok(files()?.text.includes("ui/list.ts"), "the files take the error's place");
});

// #892: keys 1-3 answer the plan view's bar as the terminal's three answers do: approve in auto mode, approve and review each edit, or
// tell Claude what to change in a box. They act on the bar, not the dock under it, and still do after a redraw while the view is open.
const answers = () => calls.filter(([command]) => command === "answer").map(([, args]) => args);
test("keys 1-3 send the bar's three answers, with the mode or the typed change, across a redraw", async () => {
  const sent = (nonce, rest) => ({ session: "s1", nonce, answers: null, decision: null, mode: null, message: null, ...rest });
  // Each case: the key pressed, what is typed in the Change box, if anything, and the answer sent.
  const rows = [
    { key: 1, typed: null, want: { decision: "allow", mode: "auto" } },
    { key: 2, typed: null, want: { decision: "allow", mode: "review" } },
    { key: 3, typed: "Split the step in two.", want: { decision: "deny", message: "Split the step in two." } },
  ];
  sendAsks([]);
  draw(sessionOf());
  for (const [n, { key, typed, want }] of rows.entries()) {
    const nonce = `k${n}`;
    sendAsks([planAsk(nonce, `${plan}\n${n}`)]);
    await later();
    draw(sessionOf());
    const view = byId("plan-view");
    assert.equal(answerPlace?.(), view, `key ${key}: the keys answer the plan view`);
    const bar = view.querySelector(".plan-bar");
    assert.equal(bar.querySelector(".plan-status")?.text, "Waiting");
    assert.deepEqual(buttons(bar.querySelector(".answer-buttons")).map((b) => b.text), ["Approve · auto mode", "Approve · I review edits", "Change…"]);
    calls.length = 0;
    answerKey(answerPlace(), key);
    if (typed !== null) {
      const box = bar.querySelector(".change");
      assert.equal(box.hidden, false, "Change… opens its box");
      const send = box.querySelector(".send-change");
      assert.equal(send.getAttribute("aria-disabled"), "true", "nothing to send yet");
      send.listeners.click();
      assert.deepEqual(answers(), [], "an empty change is not sent");
      const field = box.querySelector("textarea");
      field.value = typed;
      field.listeners.input();
      // A redraw while the box is open keeps it, and what was typed.
      draw(sessionOf());
      assert.equal(view.querySelector(".plan-bar"), bar, "the same bar");
      send.listeners.click();
    }
    await later();
    assert.deepEqual(answers(), [sent(nonce, want)], `key ${key}`);
  }
});

test("Cancel closes the bar's Change box and sends nothing; back to the story, the keys act on the dock", async () => {
  sendAsks([planAsk("k9")]);
  await later();
  const bar = byId("plan-view").querySelector(".plan-bar");
  calls.length = 0;
  const change = named(bar, "Change…");
  assert.equal(change.getAttribute("aria-expanded"), "false");
  change.click();
  assert.equal(change.getAttribute("aria-expanded"), "true");
  named(bar, "Cancel").click();
  assert.equal(bar.querySelector(".change").hidden, true);
  assert.equal(change.getAttribute("aria-expanded"), "false");
  await later();
  assert.deepEqual(answers(), []);
  // Back to the story, the keys answer the dock again, where a plan has no answers.
  named(byId("plan-view"), "Back to the story").click();
  assert.equal(answerPlace(), byId("dock"));
});

// #892's states in the bar: "Waiting" with the three answers while the hook waits; "Timed out" with the Jump once it stopped waiting,
// and no answers for the keys. Answered, here or in the terminal, the plan no longer waits and the view goes (the first test).
test("each state's line in the bar: waiting with its answers, timed out with the Jump and no answers", async () => {
  const herdr = { bundle: "dev.herdr.app", program: null, herdr: "t1", app: "Herdr" };
  const text = `${plan}\nIn states.`;
  const rows = [
    { name: "waiting", asks: [planAsk("w1", text)], stopped: [], line: "Waiting", answers: ["Approve · auto mode", "Approve · I review edits", "Change…"], jump: false },
    { name: "timed out", asks: [], stopped: [{ tool: "ExitPlanMode", input: { plan: text }, agent: null }], line: "Timed out: plotkeeper stopped waiting. Answer in the terminal.", answers: [], jump: true },
  ];
  for (const { name, asks, stopped, line, answers, jump } of rows) {
    sendAsks([]);
    draw(sessionOf({ terminal: herdr, stopped_waiting: stopped }));
    sendAsks(asks);
    await later();
    const view = byId("plan-view");
    assert.equal(view.hidden, false, `${name}: the plan view shows`);
    const bar = view.querySelector(".plan-bar");
    const said = bar.querySelector(".plan-status") ?? bar.querySelector(".timed-out")?.querySelector("span");
    assert.equal(said?.text, line, name);
    assert.deepEqual(buttons(bar.querySelector(".answer-buttons") ?? bar).filter((b) => !b.text.startsWith("Open in")).map((b) => b.text).slice(0, 3), answers, name);
    assert.equal(Boolean(named(bar, "Open in Herdr")), jump, `${name}: the Jump`);
  }
  // The timed-out bar's Jump brings the terminal to the front.
  calls.length = 0;
  named(byId("plan-view").querySelector(".plan-bar"), "Open in Herdr").click();
  await later();
  assert.deepEqual(calls.filter(([command]) => command === "jump"), [["jump", { session: "s1" }]]);
});

// D24: only Claude Code's answer hook waits for the page, so another agent's session has no plan view and no plan row, whatever asks or
// marks it seems to hold.
test("a non-Claude session has no plan view and no plan row", async () => {
  const text = `${plan}\nFor codex.`;
  sendAsks([]);
  draw(sessionOf({ id: "x1", resume_id: "x1", capabilities: { agent: "codex", asks: true }, stopped_waiting: [{ tool: "ExitPlanMode", input: { plan: text }, agent: null }] }));
  sendAsks([planAsk("c1", text)]);
  await later();
  assert.equal(byId("plan-view").hidden, true);
  assert.equal(named(byId("dock"), "Plan waiting: open the plan view"), undefined);
  assert.equal(answerPlace(), byId("dock"));
});

// #901: an answered plan stays readable from the story. The session's latest plan decision is the header's "Plan" link and its earlier
// ones sit under "Earlier plans" in the decision history; each opens the plan view read-only, its bar one quiet line of how it was
// answered, with no answers for the keys, so it never looks like it still waits.
const cardsOf = (decisions) => ({ brief: null, goal: null, answers: [], open: [], design: [], decisions, risk_notes: [], decision_notes: [] });
const planDecision = (at, title, fields = {}) => ({
  call: `toolu_${at}`, agent: null, tool: "ExitPlanMode", input: { plan: `# ${title}\n\n## ${title} step\nDo the ${title} work.` }, answer: "allow", at, source: "card",
  mode: "auto", message: null, ...fields,
});
const lineOf = (view) => view.querySelector(".plan-bar")?.text;
const stepTitle = (view) => view.querySelector(".plan-title")?.text;

test("the Plan link opens the latest plan read-only, keeps it across a redraw, and follows a later plan decision", async () => {
  sendAsks([]);
  const session = sessionOf({ id: "s5", resume_id: "s5", state: "your_turn" });
  draw(session);
  const view = byId("plan-view");
  const link = byId("plan-link");
  const bash = { call: "toolu_b", agent: null, tool: "Bash", input: { command: "ls" }, answer: "allow", at: 5, source: "terminal", mode: null, message: null };
  showCards(cardsOf([planDecision(1, "Old", { answer: "deny", mode: null, message: "Split it." }), planDecision(2, "Rows"), bash]));
  assert.equal(link.hidden, false, "the latest plan decision gives the header a Plan link");
  assert.equal(view.hidden, true, "the story shows until the link is pressed");

  link.click();
  await later();
  assert.equal(view.hidden, false, "the link opens the plan view");
  assert.equal(stepTitle(view), "Rows step", "the latest plan");
  assert.equal(lineOf(view), "Approved · auto mode");
  assert.equal(view.querySelector(".plan-status"), null, "no Waiting");
  assert.equal(view.querySelector(".answer-buttons"), null, "no answers");
  assert.equal(link.hidden, true, "no Plan link beside the plan view");
  assert.equal(studio.plan?.session, "s5", "its parts still light the map beside the live footprint");
  calls.length = 0;
  answerKey(answerPlace(), 1);
  await later();
  assert.deepEqual(answers(), [], "the keys answer nothing");

  // A redraw, as each session update brings, keeps it and its nodes.
  const bar = view.querySelector(".plan-bar");
  draw(session);
  assert.equal(view.hidden, false);
  assert.equal(view.querySelector(".plan-bar"), bar, "the same bar");

  // A later plan, answered in the terminal, becomes the plan the link shows, while it is open.
  showCards(cardsOf([planDecision(1, "Old", { answer: "deny", mode: null, message: "Split it." }), planDecision(2, "Rows"), bash, planDecision(9, "Later", { source: "terminal", mode: null })]));
  assert.equal(stepTitle(view), "Later step");
  assert.equal(lineOf(view), "Approved in the terminal");

  named(view, "Back to the story").click();
  assert.equal(view.hidden, true, "back to the story");
  assert.equal(studio.plan, null);
  assert.equal(link.hidden, false, "the Plan link again");
  draw(session);
  assert.equal(view.hidden, true, "a redraw leaves the story shown");
});

test("Earlier plans list the earlier plan decisions, each opening its plan read-only; a waiting plan looks unlike an answered one", async () => {
  sendAsks([]);
  const session = sessionOf({ id: "s6", resume_id: "s6", state: "your_turn" });
  draw(session);
  const view = byId("plan-view");
  const decisions = [planDecision(1, "First", { answer: "deny", mode: null, message: "Split it.\nThen check." }), planDecision(2, "Second", { mode: "review" }), planDecision(3, "Third")];
  showCards(cardsOf(decisions));
  const earlier = byId("earlier-plans");
  assert.equal(earlier.hidden, false);
  const rows = buttons(byId("earlier-plans-list"));
  assert.deepEqual(rows.map((b) => b.text), ["Second", "First"], "the earlier ones, newest first; the latest is the Plan link");
  assert.match(byId("earlier-plans-list").text, /Sent back: Split it\./);
  assert.doesNotMatch(byId("decisions-list").text, /First|Second|Third/, "plans are not listed again among the decisions");

  rows[1].click();
  await later();
  assert.equal(view.hidden, false);
  assert.equal(stepTitle(view), "First step");
  assert.equal(lineOf(view), "Sent back: Split it.");
  // A later plan decision does not replace an earlier plan opened by name.
  showCards(cardsOf([...decisions, planDecision(4, "Fourth")]));
  assert.equal(stepTitle(view), "First step");

  // A plan that waits takes the view, with its bar's Waiting and answers; once answered, the view goes.
  sendAsks([planAsk("e1", "# Fifth\n\n## Fifth step\nDo it.")]);
  await later();
  assert.equal(stepTitle(view), "Fifth step");
  assert.equal(view.querySelector(".plan-status")?.text, "Waiting");
  assert.ok(view.querySelector(".answer-buttons"), "answers while it waits");
  assert.equal(view.querySelector(".plan-answered"), null, "no answered line while it waits");
  sendAsks([]);
  await later();
  assert.equal(lineOf(view), "Answered in the terminal", "answered, the view keeps it read-only");
  named(view, "Back to the story").click();
  assert.equal(view.hidden, true);
  assert.equal(byId("plan-link").hidden, false);
});

// #892, stories 4 and 36: a plan the view shows that stops waiting, answered on the page or in the terminal, stays in the view read-only:
// its bar says how it was answered and holds no answers, at once from the answer the page sent or "Answered in the terminal", then from
// its decision once the store has it. An answer the server refuses (the terminal answered first) says so. A focus in the bar moves to its
// line. A plan Daniel went back to the story from does not come back once answered.
test("a plan the view shows stays read-only once it is answered, here or in the terminal, its bar saying how", async () => {
  // Each case: how it is answered (a key on the bar, with what is typed for Change…, or the terminal), the bar's line at once, the
  // decision the store then gives, and the line after it.
  const rows = [
    { name: "approved here, refused by the server", key: 1, typed: null, refused: true, now: "Answered in the terminal", decision: { source: "terminal", mode: null }, decided: "Approved in the terminal" },
    { name: "approved here, auto mode", key: 1, typed: null, now: "Approved · auto mode", decision: { source: "card", mode: "auto" }, decided: "Approved · auto mode" },
    { name: "approved here, reviewing edits", key: 2, typed: null, now: "Approved · you review edits", decision: { source: "card", mode: "review" }, decided: "Approved · you review edits" },
    { name: "sent back here", key: 3, typed: "Split it.\nThen check.", now: "Sent back: Split it.", decision: { answer: "deny", source: "card", mode: null, message: "Split it.\nThen check." }, decided: "Sent back: Split it." },
    { name: "approved in the terminal", key: null, typed: null, now: "Answered in the terminal", decision: { source: "terminal", mode: null }, decided: "Approved in the terminal" },
    { name: "sent back in the terminal", key: null, typed: null, now: "Answered in the terminal", decision: { answer: "deny", source: "terminal", mode: null }, decided: "Sent back in the terminal" },
  ];
  for (const [n, { name, key, typed, refused = false, now, decision, decided }] of rows.entries()) {
    const session = sessionOf({ id: `a${n}`, resume_id: `a${n}` });
    sendAsks([]);
    showCards(cardsOf([]));
    draw(session);
    const text = `# Answered ${n}\n\n## Answered ${n} step\nDo it.`;
    sendAsks([planAsk(`a${n}`, text)]);
    await later();
    const view = byId("plan-view");
    assert.equal(view.querySelector(".plan-status")?.text, "Waiting", `${name}: it waits`);
    buttons(view.querySelector(".answer-buttons"))[0].focus();
    replies.answer = refused ? () => Promise.reject(new Error("Answered in the terminal")) : () => null;
    if (key !== null) {
      answerKey(answerPlace(), key);
      if (typed !== null) {
        const field = view.querySelector(".change").querySelector("textarea");
        field.value = typed;
        field.listeners.input();
        view.querySelector(".send-change").listeners.click();
      }
    }
    // The hook took the page's answer, or the server saw the terminal's: the ask is gone.
    sendAsks([]);
    await later();
    draw(session);
    assert.equal(view.hidden, false, `${name}: the view keeps the plan`);
    assert.equal(stepTitle(view), `Answered ${n} step`, name);
    assert.equal(lineOf(view), now, `${name}: at once`);
    assert.equal(view.querySelector(".answer-buttons"), null, `${name}: no answers`);
    assert.equal(document.activeElement, view.querySelector(".plan-answered"), `${name}: the focus is on the line`);
    if (refused) assert.match(byId("reply-toast").text, /Answered in the terminal/, `${name}: the refusal is in the reply toast`);
    showCards(cardsOf([planDecision(NOW + n, `Answered ${n}`, { input: { plan: text }, ...decision })]));
    assert.equal(lineOf(view), decided, `${name}: from its decision`);
  }

  // Back to the story from a waiting plan: once answered, the story stays.
  const session = sessionOf({ id: "a9", resume_id: "a9" });
  sendAsks([]);
  showCards(cardsOf([]));
  draw(session);
  sendAsks([planAsk("a9")]);
  await later();
  named(byId("plan-view"), "Back to the story").click();
  sendAsks([]);
  await later();
  draw(session);
  assert.equal(byId("plan-view").hidden, true, "the story stays");
  delete replies.answer;
});

// #892: the asks the page holds are the shown session's. Selecting another session draws its view before the server answers for it, so
// a plan waiting in the session left neither shows nor turns read-only there; and hiding the tab, which stops the watch, leaves a waiting
// plan waiting, not answered.
test("a waiting plan stays with its session, and stays waiting while the tab is hidden", async () => {
  const first = sessionOf({ id: "m1", resume_id: "m1" });
  const second = sessionOf({ id: "m2", resume_id: "m2" });
  sendAsks([]);
  showCards(cardsOf([]));
  draw(first);
  sendAsks([planAsk("m1")]);
  await later();
  const view = byId("plan-view");
  assert.equal(view.hidden, false, "the plan view shows in its session");
  draw(second);
  assert.equal(view.hidden, true, "no plan view in the other session");
  assert.equal(named(byId("dock"), "Plan waiting: open the plan view"), undefined, "no plan row there");
  draw(second);
  assert.equal(view.hidden, true, "nor after a redraw");

  draw(first);
  sendAsks([planAsk("m1")]);
  await later();
  replies.watch = () => [];
  /** @type {any} */ (document).visibilityState = "hidden";
  await rewatch();
  draw(first);
  /** @type {any} */ (document).visibilityState = "visible";
  delete replies.watch;
  assert.equal(view.querySelector(".plan-answered"), null, "not turned read-only by the hidden tab");
  assert.equal(view.querySelector(".plan-status")?.text, "Waiting");
});

// #892, story 7: a question or a permission that comes while a plan waits shows in the dock above the plan view, answerable by a press,
// while the keys stay on the plan's bar; the dock's row for the plan the view shows is hidden, as the view is that plan.
test("another ask in the same session docks above the plan view; the keys stay on the plan's bar", async () => {
  const session = sessionOf({ id: "d1", resume_id: "d1" });
  sendAsks([]);
  draw(session);
  const bash = { nonce: "b1", hook_event_name: "PermissionRequest", tool_name: "Bash", tool_input: { command: "npm test" }, agent_id: null, asked_ms: 2 };
  sendAsks([planAsk("d1"), bash]);
  await later();
  draw(session);
  const view = byId("plan-view");
  const dock = byId("dock");
  assert.equal(view.hidden, false, "the plan view shows");
  assert.equal(dock.hidden, false, "the dock shows beside it");
  assert.equal(named(dock, "Plan waiting: open the plan view")?.hidden, true, "no row for the plan the view shows");
  const allow = named(dock.querySelector(".decision"), "Allow");
  assert.ok(allow, "the permission's card, with its answers");
  assert.equal(answerPlace(), view, "the keys answer the plan's bar");
  calls.length = 0;
  allow.click();
  await later();
  assert.deepEqual(answers(), [{ session: "d1", nonce: "b1", answers: null, decision: "allow", mode: null, message: null }]);
});

test("only a permission without buttons says where to answer, as the open session and its asks change", async () => {
  const dock = byId("dock");
  const asker = { agent: null, since: NOW };
  const permission = { ...asker, on: "permission" };
  const line = "Answer in the terminal. Keep this session open to answer its next request here.";
  for (const [agent, expected] of [
    ["codex", "Answer in Codex's terminal."],
    ["agy", "Answer in the agent's terminal."],
    ["claude", line],
  ]) {
    draw(sessionOf({ id: agent, resume_id: agent, capabilities: { agent, asks: true }, asker: permission }));
    sendAsks([]);
    assert.equal(dock.hidden, false, agent);
    assert.equal(dock.text, expected, agent);
    assert.deepEqual(buttons(dock), [], agent);
  }
  const update = (asker) => draw(sessionOf({ id: "claude", resume_id: "claude", asker }));
  const bash = { nonce: "permission", hook_event_name: "PermissionRequest", tool_name: "Bash", tool_input: { command: "ls" }, agent_id: null, asked_ms: NOW };
  sendAsks([bash]);
  assert.ok(named(dock, "Allow"));
  assert.ok(named(dock, "Deny"));
  assert.doesNotMatch(dock.text, /Answer in/);
  sendAsks([]);
  assert.equal(dock.text, line, "the hook timed out");
  update(null);
  assert.equal(dock.hidden, true, "answered in the terminal");
  update(permission);
  assert.equal(dock.text, line, "another permission in the same session");
  for (const other of [asker, { ...asker, on: "other" }, { ...asker, on: "question", text: "Which base?" }]) {
    update(other);
    assert.equal(dock.hidden, true, JSON.stringify(other));
  }
  update(permission);
  sendAsks([{ ...bash, nonce: "answered" }]);
  named(dock, "Allow").click();
  await later();
  assert.equal(dock.hidden, true, "no terminal advice after answering on the page, even before the next session update");
  sendAsks([]);
  update({ ...permission, since: NOW + 1 });
  assert.equal(dock.text, line, "the next request has its own wait");
});

test("Codex's question docks its text and where to answer it, with no buttons, until it is answered", () => {
  const dock = byId("dock");
  const asker = { agent: null, since: NOW, on: "question", text: "Light or dark?\nWhich font?" };
  const codex = (asker) => sessionOf({ id: "codex", resume_id: "codex", capabilities: { agent: "codex", asks: true }, asker });
  draw(codex(asker));
  sendAsks([]);
  assert.equal(dock.hidden, false);
  assert.deepEqual(dock.find("div").filter((line) => line.find("div").length === 1).map((line) => line.text), ["Light or dark?", "Which font?", "Answer in Codex's terminal."]);
  assert.deepEqual(buttons(dock), []);
  draw(codex(null));
  assert.equal(dock.hidden, true, "answered");
});
