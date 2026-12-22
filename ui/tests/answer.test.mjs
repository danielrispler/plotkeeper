// Answering from the card (danielrispler/Falinks#461, decision 16): the server sends the shown session's open asks, and a
// card gets its buttons from the ask that is its call's. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { askFor, cardShown, openDecisions, permissionInTerminal, sendAnswer, startWatching, timedOutPlans } from "../../dist/answer.js";
import { forgetMode, railMode } from "../../dist/banner.js";
import { decisionElement, questionElement } from "../../dist/questions.js";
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
const labels = (card) => card.find("button").map((button) => button.text);
const later = () => new Promise((done) => setTimeout(done, 1));
const questions = [{ question: "Which base?", header: "Base", multiSelect: false, options: [{ label: "main", description: null }] }];

test("another agent's ask and answer do not change where a permission is answered", async () => {
  const session = /** @type {any} */ (claude({ asker: { agent: null, since: 42, on: "permission" } }));
  const page = await served(session);
  const own = ask("Bash", null, { command: "ls" }, "own");
  const other = ask("Bash", "helper", { command: "pwd" }, "other");
  page.asks([other]);
  assert.equal(permissionInTerminal(session), true);
  page.asks([own, other]);
  assert.equal(permissionInTerminal(session), false);
  await sendAnswer(own, { decision: "allow" });
  await sendAnswer(other, { decision: "deny" });
  assert.equal(permissionInTerminal(session), false, "the page already answered this permission");
});

// B7 of the launch QA: an answer given while Context mode was held turned the rail to Decision mode, where the answered request stayed as
// "Why it asks" until the session was selected again.
test("an answer leaves Context mode as it is, and Decision mode once the session moves on", async () => {
  const at = (state) => railMode(/** @type {any} */ ({ id: "s", state, turns: [] })).mode;
  for (const [opened, waiting] of /** @type {const} */ ([["running", "context"], ["needs_you", "decision"]])) {
    const page = await served(claude());
    const asked = ask("Bash", null, { command: "ls" }, opened);
    page.asks([asked]);
    forgetMode();
    at(opened);
    assert.equal(at("needs_you"), waiting, opened);
    await sendAnswer(asked, { decision: "allow" });
    assert.equal(at("needs_you"), waiting, `${opened}: before the server moves the session on`);
    assert.equal(at("running"), "context", `${opened}: once it did`);
  }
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

  // A timed-out plan's line is the plan view's bar (`plan-view.test.mjs`).
  assert.deepEqual(timedOutPlans(), [stopped[0]]);
  const question = { tool_use_id: "toolu_q", agent: null, answer: "open", turn: 0, questions };
  const timedOut = /** @type {any} */ (questionElement(/** @type {any} */ (question)));
  assert.equal(timedOut.querySelector(".timed-out")?.querySelector("span")?.text, line);
  assert.deepEqual(labels(timedOut), ["Open in Herdr"], "the Jump, and no choices to press");
  const jump = timedOut.find("button").find((button) => button.text === "Open in Herdr");
  jump.listeners.click();
  await later();
  assert.deepEqual(page.calls.filter(([command]) => command === "jump"), [["jump", { session: "s1" }]]);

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

// The read point (#1019): an answer is Daniel's act on the session, so the page sees it, by its row's id, which a `/clear` keeps while the
// answer goes to the latest conversation.
test("sending an answer sees its session", async () => {
  const permission = ask("Bash", null, { command: "ls" }, "b2");
  const page = await served(claude({ id: "row", resume_id: "latest" }), [permission]);
  page.asks([permission]);
  await sendAnswer(permission, { decision: "allow" });
  assert.deepEqual(
    page.calls.filter(([command]) => command === "answer" || command === "see_session").map(([command, args]) => [command, /** @type {any} */ (args).session ?? /** @type {any} */ (args).id]),
    [
      ["see_session", "row"],
      ["answer", "latest"],
    ],
  );
});

test("the permission card shows the requested file change under its path", () => {
  globalThis.document = fakeDocument();
  const card = decisionElement(ask("Edit", null, {
    file_path: "/repo/flags.txt",
    old_string: "-- old\nkeep spacing  ",
    new_string: "++ new\n  <literal>",
  }));
  assert.equal(card.querySelector("code")?.textContent, "/repo/flags.txt");
  assert.deepEqual(Array.from(card.querySelectorAll(".diff-line.del"), (line) => line.textContent), ["--- old", "-keep spacing  "]);
  assert.deepEqual(Array.from(card.querySelectorAll(".diff-line.add"), (line) => line.textContent), ["+++ new", "+  <literal>"]);
});

test("a multi-edit shows every replacement in request order and identifies edits of every match", () => {
  globalThis.document = fakeDocument();
  const edits = [
    { old_string: "first", new_string: "updated", replace_all: true },
    { old_string: "delete me", new_string: "" },
    { old_string: "", new_string: "append me\n\n" },
  ];
  const unknownInput = { edits };
  const unknown = decisionElement(ask("Other", null, unknownInput));
  assert.equal(unknown.querySelector("code")?.textContent, JSON.stringify(unknownInput));
  const malformed = decisionElement(ask("MultiEdit", null, { file_path: "/repo/flags.txt", edits: [...edits, null] }));
  assert.equal(malformed.querySelector("code")?.textContent, "/repo/flags.txt");
  assert.equal(malformed.querySelector(".diff-line"), null);
  const card = decisionElement(ask("MultiEdit", null, { file_path: "/repo/flags.txt", edits }));
  assert.match(card.textContent, /Replace every match/);
  assert.deepEqual(Array.from(card.querySelectorAll(".diff-line"), (line) => line.textContent),
    ["-first", "+updated", "-delete me", "+append me", "+"]);
});

test("a whole-file write labels the replacement and shows the whole content", () => {
  globalThis.document = fakeDocument();
  const card = decisionElement(ask("Write", null, { file_path: "/repo/flags.txt", content: "new\n\nlast\n" }));
  assert.match(card.textContent, /Whole file: replaces it if it exists/);
  assert.deepEqual(Array.from(card.querySelectorAll(".diff-line.add"), (line) => line.textContent), ["+new", "+", "+last"]);
});
