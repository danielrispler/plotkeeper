// The planning view (spec #967, "The rail (page)"; ticket #978): an extracted round of questions opens in the plan view's place, one
// question per step on the stepper, each step a D2 block, and the bar answers the whole round. Drawn through the story's own redraw
// (`showView`) on the tests' small DOM (`dom.mjs`), the server played by `replies`. Run: `npm test`.
import { test, mock } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { connect, fakeDocument, Live } from "./dom.mjs";

mock.timers.enable({ apis: ["setInterval", "Date"], now: 1_800_000_000_000 });
const page = new Map();
// The page's document-level listeners, by event, for the tests that press and release a pointer.
const listeners = new Map();
const byId = (id) => page.get(id) ?? page.set(id, connect(document.createElement("div"))).get(id);
globalThis.document = fakeDocument(
  {
    getElementById: byId,
    body: { dataset: {}, classList: { contains: () => true, add() {}, remove() {}, toggle() {} } },
    visibilityState: "visible",
    addEventListener: (name, run) => void listeners.set(name, run),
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
/** @type {any} */ (globalThis.navigator).clipboard = { writeText: async (text) => void clipboard.push(text) };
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
  label: "Q6", question: "Keep it in memory or on disk?", recommendation: "On disk, so a restart keeps it.", recommended: 1, terminal: false, dropped: 0,
  options: [
    { name: "In memory", hint: "Fast, lost on restart", quote: "In memory: fast, but a restart loses it." },
    { name: "On disk", hint: "Survives a restart", quote: "On disk, so a restart keeps it." },
  ],
};
const name = { label: "Q7", question: "What name?", recommendation: null, recommended: null, terminal: false, dropped: 0, options: [] };
/** @returns {any} */
const roundOf = (fields = {}) => ({
  session_id: "s1", turn: "s1@5", status: "open", questions: [memory, name], accept_all: true, answer: null, copied: null, copied_form: null, added_at: NOW - 60e3,
  ...fields,
});
// The reply the server makes of the form's picks: one line per answered question, as `Round::reply` writes it, the recommendation by the
// name of the option it names.
replies.round_reply = ({ picks }) =>
  picks
    .map((pick, i) => [i, pick])
    .filter(([, pick]) => pick.kind !== "skipped")
    .map(([i, pick]) => `${["Q6", "Q7"][i]}: ${pick.kind === "own" ? pick.text : ["In memory", "On disk"][pick.kind === "recommended" ? 1 : pick.option]}`)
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

// The full-size view (spec #998, ticket #1005): a modal dialog over the map, opened only by Daniel (⤢, a line of the minimized view, the
// dock's row); the panel keeps the minimized view, one line per question.
const dialog = () => byId("round-full");
const lines = () => view().querySelectorAll(".round-line").map((line) => [line.querySelector(".round-line-n")?.text, line.querySelector(".round-line-title")?.text, line.querySelector(".round-line-answer")?.text]);
const openFull = () => named(view(), "Open the questions full size").click();

test("an open round arriving in Decision mode shows the minimized view, one line per question; ⤢ or a line opens it full size", async () => {
  await draw(sessionOf(), [roundOf()]);
  assert.equal(view().hidden, false, "the minimized view shows in place of the story");
  assert.equal(dialog().open, false, "nothing opens full size by itself");
  assert.equal(view().querySelector(".plan-steps"), null, "no stepper in the minimized view");
  assert.deepEqual(lines(), [["6", "Keep it in memory or on disk?", "On disk ★"], ["7", "What name?", "No answer"]]);
  assert.ok(view().querySelector(".plan-bar"), "the footer answers from the minimized view");
  openFull();
  assert.equal(dialog().open, true, "⤢ opens it full size");
  const numbers = buttons(dialog().querySelector(".plan-steps"));
  assert.deepEqual(numbers.map((b) => b.text), ["6", "7"]);
  assert.equal(numbers[0].getAttribute("aria-current"), "step");
  assert.match(dialog().querySelector(".plan-title")?.text ?? "", /Keep it in memory or on disk\?/);
  dialog().close();
  assert.equal(dialog().open, false);
  assert.deepEqual(lines().length, 2, "closed, the minimized view is back");
  view().querySelectorAll(".round-line")[1].click();
  assert.equal(dialog().open, true, "a line opens it full size");
  assert.equal(buttons(dialog().querySelector(".plan-steps"))[1].getAttribute("aria-current"), "step", "at its question");
  dialog().close();
});

// Selecting on a row's `pointerdown` opens the round while the button is still down; a release outside the dialog then light-dismisses
// (`closedby="any"`) the dialog it has just opened. So the dialog waits for the release.
test("a round that opens while a pointer press is down opens after its release, not under it", async () => {
  await draw(sessionOf(), [roundOf()]);
  listeners.get("pointerdown")?.({ button: 0 });
  openFull();
  assert.equal(dialog().open, false, "not opened under the press");
  listeners.get("pointerup")?.({ button: 0 });
  await new Promise((done) => setTimeout(done, 5));
  assert.equal(dialog().open, true, "opened once the press is over");
  dialog().close();
});

// A waiting plan takes the plan view's element from the minimized round: none of the minimized view's layout stays on it.
test("a waiting plan that takes the view from a minimized round drops the minimized layout", async () => {
  await draw(sessionOf({ id: "m1", resume_id: "m1" }), [roundOf({ session_id: "m1" })]);
  assert.equal(view().classList.contains("round-mini"), true, "the minimized round's layout");
  sendAsks([{ nonce: "p1", hook_event_name: "PermissionRequest", tool_name: "ExitPlanMode", tool_input: { plan: "# Rows\n\n## Fold\nFold them." }, agent_id: null, asked_ms: 1 }]);
  await later();
  assert.equal(view().getAttribute("aria-label"), "Plan", "the plan view shows");
  assert.equal(view().classList.contains("round-mini"), false, "the plan view has none of the minimized round's layout");
  sendAsks([]);
});

// The terminals a session may run in: Herdr.app (Send's), another the Jump knows, and one it doesn't.
const herdr = { bundle: null, program: null, herdr: "t7", app: "Herdr" };
const ghostty = { bundle: "com.mitchellh.ghostty", program: "ghostty", herdr: null, app: "Ghostty" };
const unknown = { bundle: null, program: "xterm", herdr: null, app: null };
const barButtons = () => buttons(view().querySelector(".plan-bar")).map((b) => [b.text, b.classList.contains("primary"), b.getAttribute("aria-disabled") === "true"]);
const status = () => view().querySelector(".plan-status")?.text ?? null;

test("the footer is one status line, then Copy & Jump and Send in Herdr past the guard (disabled, the status saying why), or Copy reply", async () => {
  /** @type {[string, any, any, (string | boolean)[][], string][]} */
  const cases = [
    ["Herdr, the guard passes", herdr, { passes: true, reason: null }, [["Copy & Jump", false, false], ["Send in Herdr", true, false], ["Accept all", false, false]], "Waiting for your answers"],
    ["Herdr, the guard refuses", herdr, { passes: false, reason: "The agent is busy" }, [["Copy & Jump", true, false], ["Send in Herdr", false, true], ["Accept all", false, false]], "Send is off: The agent is busy"],
    ["a terminal the Jump knows", ghostty, null, [["Copy & Jump", true, false], ["Accept all", false, false]], "Waiting for your answers"],
    ["a terminal it doesn't", unknown, null, [["Copy reply", true, false], ["Accept all", false, false]], "No jump: plotkeeper doesn't know this session's terminal"],
  ];
  for (const [where, terminal, guard, want, reason] of cases) {
    const id = `b-${where}`;
    replies.send_guard = () => guard;
    await draw(sessionOf({ id, resume_id: id, terminal }), [roundOf({ session_id: id, turn: "s1@5" })]);
    assert.deepEqual(barButtons(), want, where);
    assert.equal(status(), reason, where);
  }
});

const rows = () => dialog().querySelectorAll(".round-option").map((row) => [row.querySelector(".nm")?.text, row.querySelector(".round-pill")?.text ?? null, row.querySelector(".round-hint")?.text ?? null, row.className.replace("round-option", "").trim()]);
const ringed = () => buttons(dialog().querySelector(".plan-steps")).map((b) => b.classList.contains("answered"));

test("each step is a D2 block: the recommendation pre-selected and styled apart from a pick, a + that opens the agent's words, the number ringed once touched", async () => {
  await draw(sessionOf({ id: "d2", resume_id: "d2" }), [roundOf({ session_id: "d2" })]);
  openFull();
  assert.deepEqual(rows(), [["In memory", null, "Fast, lost on restart", ""], ["On disk", "recommended", "Survives a restart", "on default"]]);
  assert.deepEqual(ringed(), [false, false], "no number is ringed while every answer is the default");
  const more = dialog().querySelectorAll(".round-more")[0];
  assert.equal(more.getAttribute("aria-expanded"), "false");
  more.click();
  assert.equal(dialog().querySelectorAll(".round-more")[0].getAttribute("aria-expanded"), "true");
  assert.match(dialog().querySelector(".round-quote")?.text ?? "", /In memory: fast, but a restart loses it\./);
  dialog().querySelectorAll(".round-pick")[0].click();
  assert.deepEqual(rows().map((row) => row[3]), ["on mine", ""], "the picked option is Daniel's");
  assert.deepEqual(ringed(), [true, false], "and its number is ringed");
  dialog().querySelectorAll(".round-pick")[1].click();
  assert.deepEqual(rows().map((row) => row[3]), ["", "on mine"], "the recommendation, confirmed, is his too");
  named(dialog(), "Next: Q7").click();
  assert.equal(buttons(dialog().querySelector(".plan-steps"))[1].getAttribute("aria-current"), "step");
  assert.deepEqual(ringed(), [true, false]);

  // The option the recommendation names is the server's (`recommended`): with none, the recommendation is no row, one row per option.
  await draw(sessionOf({ id: "d3", resume_id: "d3" }), [roundOf({ session_id: "d3", questions: [{ ...memory, recommended: null }, name] })]);
  openFull();
  assert.deepEqual(rows(), [["In memory", null, "Fast, lost on restart", ""], ["On disk", null, "Survives a restart", ""]]);
});

// Card B (#998, ticket #1004): the writer's new fields, set directly.
const full = {
  ...memory, title: "Where the store lives", kind: "technical", added: true, why: "A restart keeps the picks.",
  dilemma: "Keep the round store in memory or on disk?", example: "Daniel restarts plotkeeper mid-round.",
  options: [{ ...memory.options[0], outcome: "The picks are gone." }, { ...memory.options[1], outcome: "The picks are still there." }],
};
const text = (selector) => dialog().querySelector(selector)?.text ?? null;

test("card B: the label line, the title, the dilemma and the example, one column per option with its outcome, and why; empty new fields add no empty line", async () => {
  await draw(sessionOf({ id: "b1", resume_id: "b1" }), [roundOf({ session_id: "b1", questions: [full, name] })]);
  openFull();
  assert.deepEqual(dialog().querySelectorAll(".tag").map((tag) => tag.text), ["planning", "Q6", "Technical", "new"]);
  assert.equal(text(".plan-title"), "Where the store lives");
  assert.equal(text(".round-dilemma"), "Keep the round store in memory or on disk?");
  assert.match(text(".round-example") ?? "", /Daniel restarts plotkeeper mid-round\./);
  assert.deepEqual(dialog().querySelectorAll(".round-option").map((col) => col.querySelector(".round-outcome")?.text.replace("In the example", "")), ["The picks are gone.", "The picks are still there."]);
  assert.deepEqual(dialog().querySelectorAll(".round-pick").map((pick) => pick.text), ["Pick", "Pick"]);
  assert.equal(dialog().querySelector(".round-hover"), null, "no Pre-selected hint element");
  // The issue number shows once in the header: in the title, which leads with it, not on its second line too.
  await draw(sessionOf({ id: "b3", resume_id: "b3", name: null, prompt_name: "Grill", identity: { issue: 989, pr: null, name: "p" } }), [roundOf({ session_id: "b3", questions: [full, name] })]);
  openFull();
  assert.equal(byId("session-name").text, "#989 · Grill");
  assert.equal(byId("issue").text, "", "line 2 leaves the number to the title");
  // A round stored before the fields: the question text for the title, the hints for the options, and nothing empty.
  await draw(sessionOf({ id: "b2", resume_id: "b2" }), [roundOf({ session_id: "b2" })]);
  openFull();
  assert.equal(text(".plan-title"), "Keep it in memory or on disk?");
  for (const empty of [".round-dilemma", ".round-example", ".round-outcome", ".round-why-line", ".round-context-box"]) assert.equal(dialog().querySelector(empty), null, empty);
  assert.deepEqual(dialog().querySelectorAll(".tag").map((tag) => tag.text), ["planning", "Q6"]);
  // Why shows only beside a recommendation: the recommended option's, else the agent's recommendation no option holds; none when the
  // question recommends nothing, though the writer gave a why.
  /** @type {[string, any, string | null][]} */
  const whys = [
    ["a recommended option", full, "Why On disk: A restart keeps the picks."],
    ["a recommendation no option holds", { ...full, recommended: null, recommendation: "Both: keep it on disk and cache it." }, "Why: A restart keeps the picks."],
    ["nothing recommended", { ...full, recommended: null, recommendation: null }, null],
  ];
  for (const [what, question, why] of whys) {
    const id = `why-${what}`;
    await draw(sessionOf({ id, resume_id: id }), [roundOf({ session_id: id, questions: [question, name] })]);
    openFull();
    assert.equal(text(".round-why-line"), why, what);
    dialog().close();
  }
});

// Ticket #1054: the quoted context above the options, folded to two lines, and the line that says the agent made no recommendation.
const quoted = "I propose the follow-up goes out as soon as Daniel presses the button, with no draft step, so the agent can answer in its very next turn, and the round stays open until that turn ends and its new round replaces this one.";

test("a question's quoted context shows above the options, folded to two lines with a toggle when it is long; none adds nothing", async () => {
  /** @type {[string, string][]} */
  const cases = [["short", "Rounds are kept per session."], ["long", quoted]];
  for (const [what, context] of cases) {
    const id = `ctx-${what}`;
    await draw(sessionOf({ id, resume_id: id }), [roundOf({ session_id: id, questions: [{ ...memory, context }, name] })]);
    openFull();
    const step = dialog().querySelector(".round-step");
    assert.equal(step.querySelector(".round-context")?.text.trim(), context, what);
    const order = step.querySelectorAll("*").filter((node) => node.classList.contains("round-context") || node.classList.contains("round-rows"));
    assert.deepEqual(order.map((node) => node.classList.contains("round-context")), [true, false], `${what}: above the options`);
    const toggle = named(step, "Show more");
    assert.equal(toggle !== undefined, what === "long", `${what}: a toggle only for a long one`);
    if (toggle) {
      assert.equal(step.querySelector(".round-context").classList.contains("whole"), false, "folded");
      // An answer typed since the last draw survives the toggle's redraw.
      named(dialog(), "write my own").click();
      const field = dialog().querySelector(".round-own");
      field.value = "Both";
      field.listeners.input?.();
      named(dialog(), "Show more").click();
      assert.equal(dialog().querySelector(".round-own")?.value, "Both", "the typed answer is kept");
      assert.equal(dialog().querySelector(".round-context").classList.contains("whole"), true, "unfolded");
      assert.ok(named(dialog(), "Show less"));
    }
    dialog().close();
  }
});

test("a question with no recommendation says so and asks for one: Send in Herdr, else copy and jump; the round stays open", async () => {
  /** @type {[string, any, any][]} */
  const cases = [
    ["Herdr", herdr, { passes: true, reason: null }],
    ["a terminal the Jump knows", ghostty, null],
  ];
  for (const [where, terminal, guard] of cases) {
    const id = `ask-${where}`;
    replies.send_guard = () => guard;
    replies.round_follow_up = ({ question }) => `What do you recommend for ${["Q6", "Q7"][question]}?`;
    clipboard.length = 0;
    calls.length = 0;
    await draw(sessionOf({ id, resume_id: id, terminal }), [roundOf({ session_id: id })]);
    openFull();
    const lines = () => dialog().querySelectorAll(".round-no-recommendation").map((line) => line.querySelector("span")?.text);
    assert.deepEqual(lines(), [], `${where}: Q6 has a recommendation, so no line`);
    assert.equal(named(dialog(), "Ask for a recommendation"), undefined);
    named(dialog(), "Next: Q7").click();
    assert.deepEqual(lines(), ["The agent gave no recommendation"], where);
    await later();
    named(dialog(), "Ask for a recommendation").click();
    await later();
    await later();
    assert.deepEqual(calls.filter(([command]) => ["round_send", "round_copied"].includes(String(command))), [], `${where}: no answer is sent or kept`);
    assert.equal(dialog().open, true, `${where}: the view stays open`);
    if (guard) {
      assert.deepEqual(calls.filter(([command]) => command === "send"), [["send", { session: id, text: "What do you recommend for Q7?" }]]);
      assert.equal(status(), "Asked the agent for a recommendation on Q7");
    } else {
      assert.deepEqual(clipboard, ["What do you recommend for Q7?"]);
      assert.deepEqual(calls.filter(([command]) => command === "jump"), [["jump", { session: id }]]);
      assert.equal(dialog().querySelector(".plan-status")?.text, "Copied the request for a recommendation on Q7: paste it in the terminal");
    }
    dialog().close();
  }
});

test("a recommendation no option holds is one line with its own Pick; that Pick and an untouched question both answer 'recommended'", async () => {
  const unmatched = { ...memory, recommended: null, recommendation: "Both: keep it on disk and cache it." };
  /** @type {[string, boolean][]} */
  const cases = [["untouched", false], ["its own Pick", true]];
  for (const [what, press] of cases) {
    const id = `u-${what}`;
    replies.send_guard = () => ({ passes: true, reason: null });
    calls.length = 0;
    await draw(sessionOf({ id, resume_id: id, terminal: herdr }), [roundOf({ session_id: id, questions: [unmatched, name] })]);
    openFull();
    assert.equal(dialog().querySelectorAll(".round-option").length, 2, `${what}: one column per option`);
    assert.match(text(".round-agent-says") ?? "", /Agent recommends: Both: keep it on disk and cache it\./);
    if (press) {
      dialog().querySelectorAll(".round-pick")[0].click();
      assert.deepEqual(ringed(), [true, false], "an option picked: the number rings");
      dialog().querySelectorAll(".round-pick")[2].click();
    }
    named(dialog(), "Send in Herdr").click();
    await later();
    await later();
    /** @type {any} */
    const sent = calls.find(([command]) => command === "round_send");
    assert.deepEqual(sent?.[1].picks[0], { kind: "recommended" }, what);
  }
});

test("write my own and skip answer a question; the reply the server makes is copied inside the click, Copy & Jump jumps and says Copied", async () => {
  clipboard.length = 0;
  calls.length = 0;
  await draw(sessionOf({ id: "c1", resume_id: "c1", terminal: ghostty }), [roundOf({ session_id: "c1" })]);
  openFull();
  named(dialog(), "skip").click();
  named(dialog(), "Next: Q7").click();
  named(dialog(), "write my own").click();
  const field = dialog().querySelector(".round-own");
  field.value = "plotkeeper\nor \"pk\"";
  field.listeners.input?.();
  await later();
  assert.deepEqual(ringed(), [true, true]);
  named(dialog(), "Copy & Jump").click();
  assert.deepEqual(clipboard, ['Q7: plotkeeper\nor "pk"'], "the held reply, written inside the click");
  await later();
  const sent = calls.filter(([command]) => ["round_copied", "jump"].includes(String(command)));
  assert.deepEqual(sent, [
    ["round_copied", { session: "c1", turn: "s1@5", picks: [{ kind: "skipped" }, { kind: "own", text: 'plotkeeper\nor "pk"' }], note: null }],
    ["jump", { session: "c1" }],
  ]);
  assert.equal(dialog().querySelector(".plan-status")?.text, "Copied: paste it in the terminal");
});

const context = () => byId("context-slot").querySelector(".session-panel");

test("Accept all hands a copied reply back to the terminal and returns to the story", async () => {
  const waiting = () => named(byId("dock"), "1 question waiting: open the planning view");
  const cases = [{ id: "accept-copy", terminal: unknown, large: true }, { id: "accept-jump", terminal: ghostty, large: false }];
  for (const { id, terminal, large } of cases) {
    clipboard.length = 0;
    calls.length = 0;
    const session = sessionOf({ id, resume_id: id, terminal, state: "your_turn" });
    const round = roundOf({ session_id: id, questions: [memory] });
    if (large) {
      await draw(session, []);
      await storeChanged([round]);
      waiting().click();
      await later();
    } else {
      await draw(session, [round]);
    }
    const accept = named(large ? dialog() : view(), "Accept all");
    accept.focus();
    accept.click();
    assert.deepEqual(clipboard, ["Q6: On disk"], "the recommendation was copied inside the click");
    await later();
    assert.equal(dialog().open, false, "the full-size view closes after copying");
    assert.equal(view().hidden, true, "the story replaces the minimized form");
    assert.equal(waiting().hidden, false, "the round still waits for the reply in the terminal");
    assert.equal(document.activeElement, waiting(), "focus returns to the waiting round");
    assert.deepEqual(calls.filter(([command]) => ["round_copied", "round_send", "jump"].includes(String(command))), [
      ["round_copied", { session: id, turn: "s1@5", picks: [{ kind: "recommended" }], note: null }],
      ...(large ? [] : [["jump", { session: id }]]),
    ]);
    await storeChanged([{ ...round, copied: "Q6: On disk" }]);
    assert.equal(view().hidden, true, "the store's copy update keeps the story");
    waiting().click();
    assert.equal(dialog().open, true, "the dock can reopen the round");
    assert.deepEqual(lines().map((line) => line[2]), ["On disk"], "the confirmed recommendation is kept");
    dialog().close();
  }
});

test("Accept all keeps the round open if the reply could not be prepared", async (t) => {
  const id = "accept-reply-error";
  const pending = new Promise(() => {});
  const reply = t.mock.method(replies, "round_reply", () => pending);
  await draw(sessionOf({ id, resume_id: id, terminal: unknown }), [roundOf({ session_id: id, questions: [memory] })]);
  openFull();
  reply.mock.mockImplementation(() => Promise.reject(new Error("Cannot prepare the reply")));
  clipboard.length = 0;
  calls.length = 0;
  named(dialog(), "Accept all").click();
  await later();
  assert.equal(dialog().open, true, "the dialog stays open for a retry");
  assert.equal(dialog().querySelector(".plan-status")?.text, "Not copied: Cannot prepare the reply");
  assert.deepEqual(clipboard, []);
  assert.equal(calls.some(([command]) => command === "round_copied"), false, "a missing reply isn't recorded as copied");
  dialog().close();
});

test("Send and Accept all answer the whole round, from the minimized view or full size, see the session and release the hold: Context mode, no form left", async () => {
  /** @type {[string, boolean][]} */
  const cases = [["Send in Herdr", false], ["Accept all", false], ["Send in Herdr", true], ["Accept all", true]];
  for (const [press, large] of cases) {
    const id = `send-${press}-${large}`;
    replies.send_guard = () => ({ passes: true, reason: null });
    calls.length = 0;
    const session = sessionOf({ id, resume_id: id, terminal: herdr });
    await draw(session, [roundOf({ session_id: id })]);
    assert.equal(context(), null, "Decision mode draws no Context block");
    if (large) openFull();
    named(large ? dialog() : view(), press).click();
    await later();
    await later();
    assert.equal(dialog().open, false, `${press}: sent, the full-size view is closed`);
    assert.deepEqual(calls.filter(([command]) => command === "round_send"), [["round_send", { session: id, turn: "s1@5", picks: [{ kind: "recommended" }, { kind: "skipped" }], note: null }]], press);
    // An answer sees its session (#1019, "The read point").
    assert.deepEqual(calls.filter(([command]) => command === "see_session"), [["see_session", { id }]], `${press}: seen`);
    // The server moves the session on; its turns are the same until the sent prompt lands.
    const moved = { ...session, state: "running" };
    setSelection({ session: moved, agent: null });
    showView(studio.selection);
    assert.equal(view().hidden, true, `${press}: no form left`);
    assert.ok(context(), `${press}: Context mode`);
    assert.equal(named(byId("dock"), "2 questions waiting: open the planning view"), undefined, `${press}: no round in the dock`);
  }
});

test("a redraw while the full-size view is open keeps it open, its form, the focus in a typed answer, and its one close listener", async () => {
  const session = sessionOf({ id: "k1", resume_id: "k1", terminal: ghostty });
  await draw(session, [roundOf({ session_id: "k1" })]);
  openFull();
  dialog().querySelectorAll(".round-pick")[0].click();
  named(dialog(), "Next: Q7").click();
  named(dialog(), "write my own").click();
  const field = dialog().querySelector(".round-own");
  field.focus();
  field.value = "pk";
  field.listeners.input?.();
  // The store changes, the session moves on, the cards come: each draws the selected session again.
  setSelection({ session: { ...session, last_event_at: NOW + 1e3 }, agent: null });
  showView(studio.selection);
  await storeChanged([roundOf({ session_id: "k1", added_at: NOW - 59e3 })]);
  assert.equal(dialog().open, true, "still open");
  assert.equal(dialog().querySelector(".round-own")?.value, "pk", "the typed answer kept");
  assert.equal(document.activeElement?.getAttribute("data-key"), "round-own-1", "the focus kept in it");
  assert.deepEqual(lines().map((line) => line[2]), ["In memory", "pk"], "the minimized view under it follows the form");
  assert.equal(dialog().added.close?.length, 1, "the close is bound once, not per draw");
  dialog().close();
  assert.deepEqual(lines().map((line) => line[2]), ["In memory", "pk"], "closed, the form is the minimized view's");
});

test("while the full-size view is open, a refused send says why on its status line, not on the inert notice line", async () => {
  replies.send_guard = () => ({ passes: true, reason: null });
  replies.round_send = () => {
    throw new Error("The agent is busy");
  };
  const notice = byId("notice");
  notice.textContent = "";
  await draw(sessionOf({ id: "e1", resume_id: "e1", terminal: herdr }), [roundOf({ session_id: "e1" })]);
  openFull();
  named(dialog(), "Send in Herdr").click();
  await later();
  await later();
  assert.equal(dialog().open, true, "the round stays open");
  assert.equal(dialog().querySelector(".plan-status")?.text, "Not sent: The agent is busy");
  assert.equal(notice.text, "", "the notice line holds nothing");
  delete replies.round_send;
});

test("a round with a question that failed the check says what is missing and turns Accept all off", async () => {
  const partial = roundOf({ session_id: "p1", accept_all: false, questions: [{ ...memory, dropped: 1 }, { ...name, terminal: true }] });
  await draw(sessionOf({ id: "p1", resume_id: "p1", terminal: ghostty }), [partial]);
  openFull();
  assert.equal(dialog().querySelector(".round-notice")?.text, "1 question could not be checked against the message: answer it in the terminal; 1 option was left out. Accept all is off.");
  assert.deepEqual(barButtons(), [["Copy & Jump", true, false], ["Accept all", false, true]]);
  assert.deepEqual(lines().map((line) => line[2]), ["On disk ★", "In the terminal"], "the minimized view says which to answer in the terminal");
  openFull();
  assert.match(dialog().querySelector(".round-notice")?.text ?? "", /^1 question could not be checked/, "full size says it too");
  named(dialog(), "Next: Q7").click();
  assert.match(dialog().text, /answer it in the terminal/);
  assert.equal(dialog().querySelector(".round-rows"), null, "a question to answer in the terminal has no rows");

  // Only an option left out: Accept all stays on, and the notice says nothing of it.
  const dropped = roundOf({ session_id: "p2", questions: [{ ...memory, dropped: 1 }, name] });
  await draw(sessionOf({ id: "p2", resume_id: "p2", terminal: ghostty }), [dropped]);
  openFull();
  assert.equal(dialog().querySelector(".round-notice")?.text, "1 option was left out.");
  assert.deepEqual(barButtons(), [["Copy & Jump", true, false], ["Accept all", false, false]]);
});

test("while the questions are read, the message folds by its headings with the asking section open; a failed read says why", async () => {
  await draw(sessionOf({ id: "x1", resume_id: "x1", state: "your_turn", terminal: ghostty }), [roundOf({ session_id: "x1", status: "extracting", questions: [] })]);
  assert.equal(view().hidden, false, "the round there at the selection opens at once");
  const folds = view().querySelectorAll(".round-section").map((fold) => [fold.querySelector("summary")?.text, fold.open]);
  assert.deepEqual(folds, [["Where it stands", false], ["Q6: Memory", false], ["Q7: Name", true]]);
  assert.equal(view().querySelector(".status-loading")?.text, "Reading the questions…");
  assert.equal(view().querySelector(".plan-steps"), null, "no steps yet");

  await draw(sessionOf({ id: "x2", resume_id: "x2", state: "your_turn", terminal: ghostty }), [roundOf({ session_id: "x2", status: "failed", reason: "The writer timed out", questions: [] })]);
  assert.equal(view().querySelector(".round-notice")?.text, "The questions could not be read: The writer timed out");
  assert.deepEqual(barButtons(), [["Open in Ghostty", false, false]]);
});

test("a round that comes while Context mode is held waits in the dock beside a permission; its row opens the planning view", async () => {
  const id = "h1";
  sendAsks([]);
  await draw(sessionOf({ id, resume_id: id, state: "running", turns: [turn("s1@4")] }), []);
  assert.ok(context(), "Context mode, held");
  const bash = { nonce: "b1", hook_event_name: "PermissionRequest", tool_name: "Bash", tool_input: { command: "npm test" }, agent_id: null, asked_ms: 2 };
  replies.rounds = () => [roundOf({ session_id: id })];
  sendAsks([bash]);
  setSelection({ session: sessionOf({ id, resume_id: id, state: "needs_you", turns: [turn("s1@4")] }), agent: null });
  // The round's turn ends: the store tells the page, which asks for the rounds again.
  const { showCards } = await import("../../dist/story.js");
  setSelection({ session: sessionOf({ id, resume_id: id, state: "needs_you" }), agent: null });
  showCards({ brief: null, goal: null, answers: [], open: [], design: [], decisions: [], risk_notes: [], decision_notes: [] });
  await later();
  await later();
  assert.equal(view().hidden, true, "the story stays while Context mode is held");
  const dock = byId("dock");
  const row = named(dock, "2 questions waiting: open the planning view");
  assert.ok(row, "the round waits in the dock");
  assert.ok(dock.querySelector(".decision"), "beside the permission");
  row.click();
  assert.equal(view().hidden, false, "the row opens the planning view");
  assert.equal(dialog().open, true, "full size");
  dialog().close();
  assert.equal(named(byId("dock"), "2 questions waiting: open the planning view")?.hidden, true, "its row hides while the view shows it");
  sendAsks([]);
});

test("a round the view shows that is answered in the terminal or closed stays read-only, saying so", async () => {
  await draw(sessionOf({ id: "z1", resume_id: "z1" }), [roundOf({ session_id: "z1" })]);
  assert.equal(view().hidden, false);
  const { showCards } = await import("../../dist/story.js");
  replies.rounds = () => [roundOf({ session_id: "z1", status: "closed" })];
  showCards({ brief: null, goal: null, answers: [], open: [], design: [], decisions: [], risk_notes: [], decision_notes: [] });
  await later();
  await later();
  assert.equal(view().hidden, false, "the view keeps it");
  assert.equal(view().querySelector(".plan-answered")?.text, "Closed: a later prompt or round came first");
  assert.equal(view().querySelector(".answer-buttons"), null, "with no answers");
  replies.rounds = () => [roundOf({ session_id: "z1", status: "answered", answer: { source: "terminal-rules", picks: [{ kind: "option", option: 0 }, { kind: "skipped" }], raw: null, note: null } })];
  showCards({ brief: null, goal: null, answers: [], open: [], design: [], decisions: [], risk_notes: [], decision_notes: [] });
  await later();
  await later();
  assert.equal(view().querySelector(".plan-answered")?.text, "Answered in the terminal");
  const answered = () => lines().map((line) => line[2]);
  assert.deepEqual(answered(), ["In memory", "Not answered"], "an option by its name, on its line");
  view().querySelectorAll(".round-line")[0].click();
  assert.ok(dialog().querySelector(".round-step").querySelectorAll("p").map((p) => p.text).includes("In memory"), "and full size");
  dialog().close();
  replies.rounds = () => [roundOf({ session_id: "z1", status: "answered", answer: { source: "terminal-rules", picks: [{ kind: "recommended" }, { kind: "skipped" }], raw: null, note: null } })];
  showCards({ brief: null, goal: null, answers: [], open: [], design: [], decisions: [], risk_notes: [], decision_notes: [] });
  await later();
  await later();
  assert.deepEqual(answered(), ["On disk", "Not answered"], "the recommendation by the name of the option it names");
});

test("why? opens the message by its headings with this question's section unfolded; with no matching heading it reads full reply and opens the whole message", async () => {
  const folds = () => dialog().querySelector(".round-why-text").querySelectorAll(".round-section").map((fold) => [fold.querySelector("summary")?.text, fold.open]);
  const why = () => named(dialog(), "why?") ?? named(dialog(), "full reply");
  const lost = { ...name, label: "Q9", question: "Which port?" };
  await draw(sessionOf({ id: "w1", resume_id: "w1", terminal: ghostty }), [roundOf({ session_id: "w1", questions: [memory, name, lost] })]);
  openFull();
  assert.equal(why().text, "why?");
  why().click();
  assert.deepEqual(folds(), [["Where it stands", false], ["Q6: Memory", true], ["Q7: Name", false]], "Q6's section only");
  named(dialog(), "Next: Q7").click();
  assert.equal(why().text, "why?", "by the label");
  assert.deepEqual(folds(), [["Where it stands", false], ["Q6: Memory", false], ["Q7: Name", true]], "it stays open and follows the step");
  named(dialog(), "Next: Q9").click();
  assert.equal(why().text, "full reply");
  assert.equal(dialog().querySelector(".round-why-text").querySelectorAll(".round-section").length, 0, "no folds: the whole message");
  assert.match(dialog().querySelector(".round-why-text").text, /The fold is in\.[\s\S]*What name\?/);
});

test("the bar's notes box goes after the answers in the reply Send and Copy & Jump make; empty notes send none; an answered round shows them", async () => {
  clipboard.length = 0;
  calls.length = 0;
  await draw(sessionOf({ id: "n1", resume_id: "n1", terminal: ghostty }), [roundOf({ session_id: "n1" })]);
  openFull();
  const box = dialog().querySelector(".round-notes");
  box.value = "Ask me again\nabout Q7.";
  box.listeners.input?.();
  await later();
  const asked = /** @type {any} */ (calls.filter(([command]) => command === "round_reply").at(-1));
  assert.equal(asked[1].note, "Ask me again\nabout Q7.");
  dialog().close();
  await later();
  assert.equal(view().querySelector(".round-notes")?.value, "Ask me again\nabout Q7.", "the minimized bar shows what will be sent");
  openFull();
  named(dialog(), "Copy & Jump").click();
  await later();
  const copied = /** @type {any} */ (calls.find(([command]) => command === "round_copied"));
  assert.equal(copied[1].note, "Ask me again\nabout Q7.");
  box.value = "  ";
  box.listeners.input?.();
  await later();
  assert.equal(/** @type {any} */ (calls.filter(([command]) => command === "round_reply").at(-1))[1].note, null, "blank notes are none");

  replies.rounds = () => [roundOf({ session_id: "n1", status: "answered", answer: { source: "form", picks: [{ kind: "recommended" }, { kind: "skipped" }], raw: null, note: "Ask me again" } })];
  const { showCards } = await import("../../dist/story.js");
  showCards({ brief: null, goal: null, answers: [], open: [], design: [], decisions: [], risk_notes: [], decision_notes: [] });
  await later();
  await later();
  assert.equal(dialog().querySelector(".plan-notes")?.text ?? view().querySelector(".plan-notes")?.text, "Notes: Ask me again");
});

// The store changed: the page asks for the rounds again, which the server now answers with `rounds`.
const storeChanged = async (rounds) => {
  const { showCards } = await import("../../dist/story.js");
  replies.rounds = () => rounds;
  showCards({ brief: null, goal: null, answers: [], open: [], design: [], decisions: [], risk_notes: [], decision_notes: [] });
  await later();
  await later();
};

test("a round the view showed while it was read draws its questions once they come", async () => {
  const session = sessionOf({ id: "r1", resume_id: "r1", state: "your_turn", terminal: ghostty });
  await draw(session, [roundOf({ session_id: "r1", status: "extracting", questions: [] })]);
  assert.equal(view().querySelector(".status-loading")?.text, "Reading the questions…");
  await storeChanged([roundOf({ session_id: "r1" })]);
  assert.equal(lines().length, 2, "the minimized view, a line per question");
  openFull();
  assert.deepEqual(rows().map((row) => row[0]), ["In memory", "On disk"], "the first question's rows");
  named(dialog(), "Next: Q7").click();
  assert.match(dialog().querySelector(".plan-title")?.text ?? "", /What name\?/);
});

test("a round the view showed while it was read goes back to the story when it asks nothing", async () => {
  await draw(sessionOf({ id: "r2", resume_id: "r2", state: "your_turn", terminal: ghostty }), [roundOf({ session_id: "r2", status: "extracting", questions: [] })]);
  assert.equal(view().hidden, false);
  await storeChanged([roundOf({ session_id: "r2", status: "closed", questions: [] })]);
  assert.equal(view().hidden, true, "a round that asks nothing leaves the story on screen");
});

test("a round read again on coming back to a session opens at once, as one there at the selection does", async () => {
  await draw(sessionOf({ id: "v1", resume_id: "v1", state: "your_turn", turns: [turn("s1@4")] }), []);
  assert.equal(view().hidden, true);
  await draw(sessionOf({ id: "v2", resume_id: "v2", state: "idle" }), []);
  await draw(sessionOf({ id: "v1", resume_id: "v1", state: "your_turn", terminal: ghostty }), [roundOf({ session_id: "v1", status: "extracting", questions: [] })]);
  assert.equal(view().hidden, false, "the planning view opens at once");
  assert.equal(view().querySelector(".status-loading")?.text, "Reading the questions…");
});

// Wake-ups (spec #998): a worker's wake-up opens a turn that is not Daniel's, so the open round stays live through it, and the round
// that turn's questions join carries the form's picks over.
const wakeUp = (fields = {}) => turn(null, { prompt: "worker w1 returned", wake_up: true, ended_at: null, ...fields });

test("the open round stays live and answerable while a wake-up's turn runs; a turn of Daniel's ends it", async () => {
  /** @type {[string, any[], boolean][]} */
  const cases = [
    ["a wake-up's turn running", [turn("s1@5"), wakeUp()], true],
    ["a wake-up's turn ended, its round not yet joined", [turn("s1@5"), wakeUp({ id: "s1@6", ended_at: NOW - 1e3 })], true],
    ["a turn of Daniel's", [turn("s1@5"), turn(null, { prompt: "Q6: In memory", ended_at: null })], false],
  ];
  for (const [what, turns, live] of cases) {
    const id = `w-${what}`;
    await draw(sessionOf({ id, resume_id: id, state: "running", terminal: ghostty, turns }), [roundOf({ session_id: id })]);
    assert.equal(view().hidden, !live, what);
    if (!live) continue;
    openFull();
    dialog().querySelectorAll(".round-pick")[0].click();
    assert.deepEqual(rows().map((row) => row[3]), ["on mine", ""], `${what}: a pick still answers it`);
    assert.deepEqual(barButtons(), [["Copy & Jump", true, false], ["Accept all", false, false]], `${what}: Copy works`);
  }
});

// A row: the open round's Q6, the joined round's, which Pick Daniel pressed on Q6 (the options' in order, then the agent's own line), and
// Q6's answer on its minimized line after the join (★: the untouched default).
test("a pick survives the join, matched by label or text; an option pick, or a pick of the recommendation, whose option's name is gone, or whose recommendation now says another thing, goes back to untouched", async () => {
  const branch = { label: "Q8", question: "Which branch?", recommendation: null, recommended: null, terminal: false, dropped: 0, options: [], added: true };
  const renamed = { ...memory, options: [{ ...memory.options[0], name: "In RAM" }, memory.options[1]] };
  const unmatched = { ...memory, recommended: null, recommendation: "Both: keep it on disk and cache it." };
  /** @type {[string, any, any, number, string][]} */
  const cases = [
    ["carried as it was", memory, memory, 0, "In memory"],
    ["replaced by its label, its option kept", memory, { ...memory, question: "Memory or disk, for the round store?" }, 0, "In memory"],
    ["matched by its text", memory, { ...memory, label: null }, 0, "In memory"],
    ["matched by its text, its markdown set aside as the server does", memory, { ...memory, label: null, question: "**Keep it in `memory`** or on disk?" }, 0, "In memory"],
    ["replaced, its option renamed", memory, renamed, 0, "On disk ★"],
    ["the recommendation picked, still recommended", memory, memory, 1, "On disk"],
    ["the recommendation picked, the agent now recommends another option", memory, { ...memory, recommendation: "In memory: fast, but a restart loses it.", recommended: 0 }, 1, "On disk"],
    ["the recommendation picked, the agent now recommends nothing", memory, { ...memory, recommendation: null, recommended: null }, 1, "On disk"],
    ["the recommendation picked, its option renamed", memory, { ...memory, options: [memory.options[0], { ...memory.options[1], name: "On SSD" }] }, 1, "On SSD ★"],
    ["a recommendation no option holds picked, the agent saying the same", unmatched, unmatched, 2, "Both: keep it on disk and cache it."],
    ["a recommendation no option holds picked, the agent now saying another", unmatched, { ...unmatched, recommendation: "Disk only." }, 2, "Disk only. ★"],
  ];
  for (const [what, was, q6, at, answer] of cases) {
    const id = `j-${what}`;
    const session = sessionOf({ id, resume_id: id, state: "running", terminal: ghostty, turns: [turn("s1@5"), wakeUp()] });
    await draw(session, [roundOf({ session_id: id, questions: [was, name] })]);
    assert.equal(view().hidden, false, `${what}: the open round shows through the wake-up's turn`);
    openFull();
    dialog().querySelectorAll(".round-pick")[at].click();
    named(dialog(), "Next: Q7").click();
    named(dialog(), "write my own").click();
    const field = dialog().querySelector(".round-own");
    field.value = "plotkeeper";
    field.listeners.input?.();

    setSelection({ session: { ...session, state: "needs_you", turns: [turn("s1@5"), wakeUp({ id: "s1@6", ended_at: NOW - 1e3 })] }, agent: null });
    await storeChanged([
      roundOf({ session_id: id, status: "closed", joined: true, questions: [was, name] }),
      roundOf({ session_id: id, turn: "s1@6", questions: [q6, name, branch] }),
    ]);
    assert.equal(view().hidden, false, `${what}: the joined round shows`);
    assert.equal(dialog().open, true, `${what}: the full-size view stays open through the join`);
    assert.equal(buttons(dialog().querySelector(".plan-steps")).length, 3, what);
    assert.equal(lines()[0]?.[2], answer, what);
    buttons(dialog().querySelector(".plan-steps"))[0].click();
    named(dialog(), "Next: Q7").click();
    assert.equal(dialog().querySelector(".round-own")?.value, "plotkeeper", `${what}: own words carried`);
  }
});

// Daniel's press asks for a session's round full size (spec #998, user story 16, decision 4): it opens that session's open round once its
// rounds are known, under the rail's Context mode too, as the dock's row does; a press that finds no open round, or a session left before
// it was settled, asks nothing more, so no round opens full size later by itself.
test("a press asking for the round full size opens the session's open round, even under Context mode, and otherwise leaves no wish behind", async () => {
  const { wantRoundFull } = await import("../../dist/rounds.js");
  // Needs you for something else: no round, and the planning turn's round that comes later shows minimized.
  wantRoundFull("p-none");
  await draw(sessionOf({ id: "p-none", resume_id: "p-none" }), []);
  assert.equal(view().hidden, true, "no round: the story");
  await storeChanged([roundOf({ session_id: "p-none" })]);
  assert.equal(view().hidden, false, "the later round shows, minimized");
  assert.equal(dialog().open, false, "no round: nothing opens full size later by itself");
  // Another session shows before the press's session is drawn: the wish is dropped.
  wantRoundFull("p-left");
  await draw(sessionOf({ id: "p-other", resume_id: "p-other", state: "idle" }), []);
  await draw(sessionOf({ id: "p-left", resume_id: "p-left" }), [roundOf({ session_id: "p-left" })]);
  assert.equal(view().hidden, false, "its round shows, minimized");
  assert.equal(dialog().open, false, "another session showed first: nothing opens full size by itself");
  // The round is held in the dock under Context mode: the press opens it full size all the same.
  const id = "p-held";
  sendAsks([]);
  await draw(sessionOf({ id, resume_id: id, state: "running", turns: [turn("s1@4")] }), []);
  assert.ok(context(), "Context mode, held");
  setSelection({ session: sessionOf({ id, resume_id: id }), agent: null });
  await storeChanged([roundOf({ session_id: id })]);
  assert.equal(view().hidden, true, "the round waits in the dock");
  wantRoundFull(id);
  await draw(sessionOf({ id, resume_id: id }), [roundOf({ session_id: id })]);
  assert.equal(view().hidden, false, "the press shows the round");
  assert.equal(dialog().open, true, "full size");
  dialog().close();
});

test("a press on a session's row opens its open round full size; a redraw after does not open it again", async () => {
  // The page's map and panel, which a press opens, on stand-ins for the browser's address and frames.
  globalThis.location = /** @type {any} */ ({ hash: "", pathname: "/", search: "" });
  globalThis.history = /** @type {any} */ ({ replaceState() {} });
  globalThis.matchMedia = /** @type {any} */ (() => ({ matches: false, addEventListener() {} }));
  globalThis.requestAnimationFrame = /** @type {any} */ (() => 0);
  const lookUp = document.querySelector;
  document.querySelector = /** @type {any} */ ((selector) => byId(selector));
  const { deselect, pressSession, select } = await import("../../dist/selection.js");
  const { setListed } = await import("../../dist/state.js");
  const map = await import("../../dist/map.js");
  const { startPanel } = await import("../../dist/panel.js");
  map.startMap({ selectedProject: () => null, removeProject() {}, shown() {}, select, history() {} });
  startPanel({ history() {}, diff() {}, log: async () => {}, pr() {}, deselect: () => void deselect() });
  const id = "r-press";
  const session = sessionOf({ id, resume_id: id });
  await draw(sessionOf({ id: "r-before", resume_id: "r-before", state: "idle" }), []);
  setListed([session]);
  replies.select = () => ({ session, agent: null });
  replies.cards = () => ({ brief: null, goal: null, answers: [], open: [], design: [], decisions: [], risk_notes: [], decision_notes: [] });
  replies.rounds = () => [roundOf({ session_id: id })];
  await pressSession(id);
  await later();
  await later();
  assert.equal(view().hidden, false, "the round shows");
  assert.equal(dialog().open, true, "the press opens it full size");
  dialog().close();
  await storeChanged([roundOf({ session_id: id })]);
  assert.equal(dialog().open, false, "closed, it stays minimized");
  setListed([]);
  document.querySelector = lookUp;
});
