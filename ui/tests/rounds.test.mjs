// The planning view (spec #967, "The rail (page)"; ticket #978): an extracted round of questions opens in the plan view's place, one
// question per step on the stepper, each step a D2 block, and the bar answers the whole round. Drawn through the story's own redraw
// (`showView`) on the tests' small DOM (`dom.mjs`), the server played by `replies`. Run: `npm test`.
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
// What the page put on the clipboard, in order.
/** @type {string[]} */
const clipboard = [];
globalThis.navigator = /** @type {any} */ ({ clipboard: { writeText: async (text) => void clipboard.push(text) } });
globalThis.window = /** @type {any} */ ({
  addEventListener() {},
  dispatchEvent() {},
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

const { showView, startStory } = await import("../../dist/story.js");
const { startWatching } = await import("../../dist/answer.js");
const { startPlanView } = await import("../../dist/plan-view.js");
const { setSelection, studio } = await import("../../dist/state.js");
startStory(() => {});
startWatching(() => showView(studio.selection));
startPlanView({ mapOf: () => null });
const later = () => new Promise((done) => setImmediate(done));

const NOW = 1_800_000_000_000;
const MESSAGE = ["## Where it stands", "The fold is in.", "", "## Q6: Memory", "Keep it in memory or on disk?", "", "## Q7: Name", "What name?"].join("\n");
const turn = (id, fields = {}) => ({ started_at: NOW - 600e3, ended_at: NOW - 60e3, prompt: "/grilling 931", id, message: "Where it stands", checks: [], listed: [], files: null, ...fields });
/** @returns {any} */
const sessionOf = (fields = {}) => ({
  id: "s1", capabilities: { agent: "claude", asks: true, replies: true, turn_trees: true, permission_mode: true }, model: null, cwd: "/w/p", folder_name: "p",
  project: "/w/p", name: "Grill", prompt_name: null, resume_id: "s1", permission_mode: "auto", cleared: [],
  landed: false, last_step: null, started_at: NOW - 3600e3, last_event_at: NOW, turn_span: null, step_span: null, state: "needs_you",
  agents: [], asker: null, prompts: [], turns: [turn("s1@5")], questions: [], blocked_commands: [], returned: null,
  transcript: { intention: null, steps_ago: 0, unavailable: null, responses: [MESSAGE], effort: null, context: null },
  identity: { issue: null, pr: null, name: "p" }, work: { kind: null, phases: [], agent_ms: 0, estimate: { range: null, depends_on_you: false }, planning: "planning" },
  seen: 0, since_looked: { turns: 0 }, terminal: null, stopped_waiting: [],
  ...fields,
});
const memory = {
  label: "Q6", question: "Keep it in memory or on disk?", recommendation: "On disk, so a restart keeps it.", terminal: false, dropped: 0,
  options: [
    { name: "In memory", hint: "Fast, lost on restart", quote: "In memory: fast, but a restart loses it." },
    { name: "On disk", hint: "Survives a restart", quote: "On disk, so a restart keeps it." },
  ],
};
const name = { label: "Q7", question: "What name?", recommendation: null, terminal: false, dropped: 0, options: [] };
/** @returns {any} */
const roundOf = (fields = {}) => ({
  session_id: "s1", turn: "s1@5", status: "open", questions: [memory, name], accept_all: true, answer: null, copied: null, copied_form: null, added_at: NOW - 60e3,
  ...fields,
});
// The reply the server makes of the form's picks: one line per answered question, as `Round::reply` writes it.
replies.round_reply = ({ picks }) =>
  picks
    .map((pick, i) => [i, pick])
    .filter(([, pick]) => pick.kind !== "skipped")
    .map(([i, pick]) => `${["Q6", "Q7"][i]}: ${pick.kind === "own" ? pick.text : pick.kind === "recommended" ? "On disk, so a restart keeps it." : ["In memory", "On disk"][pick.option]}`)
    .join("\n");
// Selects `session` and draws the story, as the page does on a selection; the rounds come from the server after.
const draw = async (session, rounds) => {
  replies.rounds = () => rounds;
  const selected = { session, agent: null };
  setSelection(selected);
  showView(selected);
  await later();
  await later();
};
const buttons = (node) => node.find("button");
const named = (node, label) => buttons(node).find((button) => button.text === label || button.getAttribute("aria-label") === label);
const view = () => byId("plan-view");

test("an open round opens the planning view in place of the story: one step number per question, by the agent's labels", async () => {
  await draw(sessionOf(), [roundOf()]);
  assert.equal(view().hidden, false, "the planning view shows");
  const numbers = buttons(view().querySelector(".plan-steps"));
  assert.deepEqual(numbers.map((b) => b.text), ["6", "7"]);
  assert.equal(numbers[0].getAttribute("aria-current"), "step");
  assert.match(view().querySelector(".plan-title")?.text ?? "", /Keep it in memory or on disk\?/);
});
