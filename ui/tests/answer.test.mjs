// Answering from the card (danielrispler/Falinks#461, decision 16): the server sends the shown session's open asks, and a
// card gets its buttons from the ask that is its call's. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { askFor, cardShown, openDecisions, startWatching } from "../../dist/answer.js";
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
  studio.selection = /** @type {any} */ ({ session: { id: "s", resume_id: "s" }, agent: null });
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
