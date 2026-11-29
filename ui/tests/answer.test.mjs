// Answering from the card (danielrispler/Falinks#461, decision 16): the server sends the shown session's open asks, and a
// card gets its buttons from the ask that is its call's. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { askFor, cardShown, openDecisions, startWatching, timedOutPlans } from "../../dist/answer.js";
import { answerKey, decisionElement, questionElement, timedOutElement } from "../../dist/questions.js";
import { studio } from "../../dist/state.js";
import { askKind } from "../../dist/types.js";
import { fakeDocument } from "./dom.mjs";

const ask = (tool_name, agent_id = null, tool_input = {}, nonce = "n") => ({
  nonce,
  hook_event_name: "PermissionRequest",
  tool_name,
  tool_input,
  agent_id,
  asked_ms: 1,
});

test("a question's card shows only in its asker's view; a plan's or a permission's in every view", () => {
  assert.equal(cardShown(ask("AskUserQuestion"), null), true);
  assert.equal(cardShown(ask("AskUserQuestion", "a-7"), null), false);
  assert.equal(cardShown(ask("AskUserQuestion", "a-7"), "a-7"), true);
  assert.equal(cardShown(ask("AskUserQuestion"), "a-7"), false);
  assert.equal(cardShown(ask("ExitPlanMode", "a-7"), null), true);
  assert.equal(cardShown(ask("Bash", "a-7"), null), true);
});

test("a call asks a question, a plan or a permission, by its tool", () => {
  assert.equal(askKind("AskUserQuestion"), "question");
  assert.equal(askKind("ExitPlanMode"), "plan");
  assert.equal(askKind("Bash"), "permission");
});

// danielrispler/Falinks#569: the shell pushes the open request as an `ask` event in its read loop; no timer polls for it.
// The one timer only tells the shell the window is alive.
test("the window takes open requests from the shell's ask event, with no poll", () => {
  const source = readFileSync(new URL("../answer.ts", import.meta.url), "utf8");
  const timers = source.split("setInterval(").slice(1);
  assert.equal(timers.length, 1);
  const timer = timers[0].slice(0, timers[0].indexOf("}, 1000)"));
  assert.match(timer, /invoke\("alive"\)/);
  assert.doesNotMatch(timer, /watch/);
  assert.match(source, /listen<Ask\[\]>\("ask"/);
});

// #892: an ask made at the permission request names no call id, so a question card takes the ask of its tool, its
// questions and its agent; a session's every ask is open at once, the plans and permissions among them docked as
// decisions.
test("a question card gets its buttons by tool, input and agent, with no tool_use_id", async () => {
  const questions = [{ question: "Which base?", header: "Base", multiSelect: false, options: [{ label: "main", description: null }] }];
  const asked = ask("AskUserQuestion", null, { questions }, "n1");
  const plan = ask("ExitPlanMode", null, { plan: "## Step", planFilePath: "/p.md" }, "n2");
  const theirs = ask("AskUserQuestion", "a-7", { questions }, "n3");
  globalThis.document = fakeDocument({ visibilityState: "visible", addEventListener() {} });
  globalThis.window = /** @type {any} */ ({
    __TAURI__: {
      core: { invoke: (command) => Promise.resolve(command === "watch" ? [asked, plan, theirs] : null) },
      event: { listen: () => Promise.resolve(() => {}) },
    },
  });
  globalThis.setInterval = /** @type {any} */ (() => 0);
  studio.selection = /** @type {any} */ ({ session: { id: "s", resume_id: "s", capabilities: { agent: "claude" } }, agent: null });
  startWatching(() => {});
  await new Promise((done) => setTimeout(done, 5));

  const question = { tool_use_id: "toolu_q", agent: null, answer: "open", turn: 0, questions };
  assert.equal(askFor(question), asked);
  // The same questions with their keys in another order.
  const reordered = [{ options: questions[0].options, multiSelect: false, header: "Base", question: "Which base?" }];
  assert.equal(askFor({ ...question, questions: reordered }), asked);
  assert.equal(askFor({ ...question, questions: [{ ...questions[0], question: "Which head?" }] }), null);
  // A subagent's question docks only in its own view, which is not shown.
  assert.equal(askFor({ ...question, agent: "a-7" }), null);
  assert.deepEqual(openDecisions(), [plan]);
});

// The page as these tests play it: every `invoke` recorded, the server's `ask` event sent by `asks(...)`, and session `session`
// selected. Returns the calls.
async function served(session, asked = []) {
  /** @type {unknown[][]} */
  const calls = [];
  /** @type {(asks: unknown[]) => void} */
  let send = () => {};
  globalThis.document = fakeDocument({ visibilityState: "visible", addEventListener() {} });
  globalThis.window = /** @type {any} */ ({
    __TAURI__: {
      core: {
        invoke: (command, args) => {
          calls.push([command, args]);
          return Promise.resolve(command === "watch" ? asked : null);
        },
      },
      event: {
        listen: (name, run) => {
          if (name === "ask") send = (asks) => run({ payload: asks });
          return Promise.resolve(() => {});
        },
      },
    },
  });
  globalThis.setInterval = /** @type {any} */ (() => 0);
  studio.selection = /** @type {any} */ ({ session, agent: null });
  startWatching(() => {});
  await new Promise((done) => setTimeout(done, 5));
  return { calls, asks: (/** @type {unknown[]} */ asks) => send(asks) };
}

const claude = (fields = {}) => ({ id: "s", resume_id: "s", capabilities: { agent: "claude" }, terminal: null, stopped_waiting: [], ...fields });
const answers = (calls) => calls.filter(([command]) => command === "answer").map(([, args]) => args);
const labels = (card) => card.find("button").map((button) => button.text);
const later = () => new Promise((done) => setTimeout(done, 1));
const questions = [{ question: "Which base?", header: "Base", multiSelect: false, options: [{ label: "main", description: null }] }];

// #892: a plan's card answers as the terminal's dialog does: approve in auto mode, approve and review each edit, or tell
// Claude what to change in a box; keys 1-3 press them. No card hands the answer back to the terminal any more, since its
// dialog stays open the whole time.
test("a plan's card has the terminal's three answers, each sent with its mode or message, by click or key", async () => {
  const page = await served(claude());
  const plan = (nonce) => ask("ExitPlanMode", null, { plan: "## Step\nDo it." }, nonce);
  const sent = (nonce, rest) => ({ session: "s", nonce, answers: null, decision: null, mode: null, message: null, ...rest });
  // Each case: the key pressed, what is typed in the Change box, if anything, and the answer sent.
  const rows = [
    { key: 1, typed: null, want: { decision: "allow", mode: "auto" } },
    { key: 2, typed: null, want: { decision: "allow", mode: "review" } },
    { key: 3, typed: "Split the step in two.", want: { decision: "deny", message: "Split the step in two." } },
  ];
  for (const [n, { key, typed, want }] of rows.entries()) {
    const nonce = `p${n}`;
    page.asks([plan(nonce)]);
    const dock = /** @type {any} */ (document.createElement("div"));
    dock.append(decisionElement(plan(nonce)));
    const row = dock.querySelector(".answer-buttons");
    assert.deepEqual(labels(row), ["Approve · auto mode", "Approve · I review edits", "Change…"], `key ${key}`);
    page.calls.length = 0;
    answerKey(dock, key);
    if (typed !== null) {
      const box = dock.querySelector(".change");
      assert.equal(box.hidden, false, "Change… opens its box");
      const send = box.querySelector(".send-change");
      assert.equal(send.text, "Send to Claude");
      assert.equal(send.getAttribute("aria-disabled"), "true", "nothing to send yet");
      send.listeners.click();
      assert.deepEqual(answers(page.calls), [], "an empty change is not sent");
      const field = box.querySelector("textarea");
      field.value = typed;
      field.listeners.input();
      assert.equal(send.getAttribute("aria-disabled"), null);
      send.listeners.click();
    }
    await later();
    assert.deepEqual(answers(page.calls), [sent(nonce, want)], `key ${key}`);
  }

  // Cancel closes the box and sends nothing.
  page.asks([plan("p9")]);
  page.calls.length = 0;
  const card = /** @type {any} */ (decisionElement(plan("p9")));
  const change = card.find("button").find((button) => button.text === "Change…");
  assert.equal(change.getAttribute("aria-expanded"), "false");
  change.listeners.click();
  assert.equal(change.getAttribute("aria-expanded"), "true");
  card.find("button").find((button) => button.text === "Cancel").listeners.click();
  assert.equal(card.querySelector(".change").hidden, true);
  assert.equal(change.getAttribute("aria-expanded"), "false");
  await later();
  assert.deepEqual(answers(page.calls), []);
});

test("no card has an Answer in the terminal button", async () => {
  const asked = ask("AskUserQuestion", null, { questions }, "q1");
  const permission = ask("Bash", null, { command: "ls" }, "b1");
  const page = await served(claude());
  page.asks([asked, permission]);
  const question = { tool_use_id: "toolu_q", agent: null, answer: "open", turn: 0, questions };
  /** @type {any[]} */
  const cards = [questionElement(/** @type {any} */ (question)), decisionElement(permission)];
  for (const card of cards) assert.ok(!labels(card).includes("Answer in the terminal"), labels(card).join());
  assert.deepEqual(labels(cards[1]), ["Allow", "Deny"]);
});

// #892: "Timed out" only for a block the answer hook marked as stopped waiting, with the Jump to the session's terminal; a block
// with neither an ask nor that mark shows "Needs you" with no buttons.
test("a plan or a question whose wait ended says it timed out and offers the Jump; one never asked has no buttons", async () => {
  const herdr = { bundle: "dev.herdr.app", program: null, herdr: "t1", app: "Herdr" };
  const stopped = [
    { tool: "ExitPlanMode", input: { plan: "## Step" }, agent: null },
    { tool: "AskUserQuestion", input: { questions }, agent: null },
  ];
  const page = await served(claude({ id: "s1", terminal: herdr, stopped_waiting: stopped }));
  page.asks([]);
  const line = "Timed out: plotkeeper stopped waiting. Answer in the terminal.";

  assert.deepEqual(timedOutPlans(), [stopped[0]]);
  const plan = /** @type {any} */ (timedOutElement(timedOutPlans()[0]));
  assert.match(plan.text, /Step/);
  assert.equal(plan.querySelector(".timed-out")?.querySelector("span")?.text, line);
  assert.equal(plan.querySelector(".answer-buttons"), null, "no answers: the keys pass it by");
  const jump = plan.find("button").find((button) => button.text === "Open in Herdr");
  assert.ok(jump, "the Jump");
  jump.listeners.click();
  await later();
  assert.deepEqual(page.calls.filter(([command]) => command === "jump"), [["jump", { session: "s1" }]]);

  const question = { tool_use_id: "toolu_q", agent: null, answer: "open", turn: 0, questions };
  const timedOut = /** @type {any} */ (questionElement(/** @type {any} */ (question)));
  assert.equal(timedOut.querySelector(".timed-out")?.querySelector("span")?.text, line);
  assert.deepEqual(labels(timedOut), ["Open in Herdr"], "the Jump, and no choices to press");

  const other = { ...question, questions: [{ ...questions[0], question: "Which head?" }] };
  const unasked = /** @type {any} */ (questionElement(/** @type {any} */ (other)));
  assert.equal(unasked.querySelector(".state")?.text, "Needs you");
  assert.equal(unasked.querySelector(".timed-out"), null);
  assert.deepEqual(labels(unasked), []);
});

// #892, D24: only Claude Code's answer hook waits for the page, so another agent's session shows no answer controls, whatever
// asks or marks it seems to hold.
test("a non-Claude session's plans and questions show no controls", async () => {
  const asked = ask("AskUserQuestion", null, { questions }, "q2");
  const plan = ask("ExitPlanMode", null, { plan: "## Step" }, "p2");
  const stopped = [{ tool: "AskUserQuestion", input: { questions }, agent: null }];
  const page = await served(claude({ capabilities: { agent: "codex" }, stopped_waiting: stopped }), [asked, plan]);
  page.asks([asked, plan]);
  const question = { tool_use_id: "toolu_q", agent: null, answer: "open", turn: 0, questions };
  assert.equal(askFor(question), null);
  assert.deepEqual(openDecisions(), []);
  assert.deepEqual(timedOutPlans(), []);
  const card = /** @type {any} */ (questionElement(/** @type {any} */ (question)));
  assert.deepEqual(labels(card), []);
  assert.equal(card.querySelector(".timed-out"), null);
  assert.deepEqual(page.calls.find(([command]) => command === "watch"), ["watch", { session: null }]);
});
