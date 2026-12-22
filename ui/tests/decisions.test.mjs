// The decision history's words (danielrispler/Falinks#479): what Daniel answered and where. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { answerText, kindText, planLine, riskText, showDecisions, sourceText } from "../../dist/decisions.js";
import { El, fakeDocument } from "./dom.mjs";

const at = 1793262013905;
/** @typedef {import("../../dist/types.js").Decision} Decision */
/** @typedef {import("../../dist/types.js").RiskView} RiskView */

test("a question's answer is its choices; a plan's and a permission's is their verdict", () => {
  /** @type {Decision} */
  const question = { call: "toolu_1", agent: null, tool: "AskUserQuestion", input: {}, answer: { "Which?": "Install", "Also?": "A, B" }, at, source: "terminal", mode: null, message: null };
  assert.equal(answerText(question), "Install · A, B");
  assert.equal(kindText(question), "Question");
  assert.equal(sourceText(question), "in the terminal");
  /** @type {Decision} */
  const plan = { call: "toolu_1", agent: null, tool: "ExitPlanMode", input: {}, answer: "deny", at, source: "card", mode: null, message: null };
  assert.equal(answerText(plan), "Sent back");
  assert.equal(sourceText(plan), "on the card");
  /** @type {Decision} */
  const permission = { call: "toolu_1", agent: null, tool: "Bash", input: {}, answer: "allow", at, source: "card", mode: null, message: null };
  assert.equal(answerText(permission), "Allowed");
  assert.equal(kindText(permission), "Permission · Bash");
});

// The quiet line an answered plan shows in the plan view and under "Earlier plans" (#892, #901): how it was approved, from the decision's
// mode and source, or the first line of the note it was sent back with.
test("an answered plan's line: approved in auto mode, reviewing edits or in the terminal; sent back with its note's first line", () => {
  /** @type {Decision} */
  const plan = { call: "toolu_1", agent: null, tool: "ExitPlanMode", input: { plan: "# Rows" }, answer: "allow", at, source: "card", mode: null, message: null };
  /** @type {(Pick<Decision, "answer" | "source" | "mode" | "message"> & { line: string })[]} */
  const rows = [
    { answer: "allow", source: "card", mode: "auto", message: null, line: "Approved · auto mode" },
    { answer: "allow", source: "card", mode: "review", message: null, line: "Approved · you review edits" },
    { answer: "allow", source: "terminal", mode: null, message: null, line: "Approved in the terminal" },
    // A card's approval stored before plans had modes.
    { answer: "allow", source: "card", mode: null, message: null, line: "Approved" },
    { answer: "deny", source: "card", mode: null, message: "Split the step in two.\nThen run the checks.", line: "Sent back: Split the step in two." },
    { answer: "deny", source: "card", mode: null, message: "\n  Keep the toggle grey.  ", line: "Sent back: Keep the toggle grey." },
    { answer: "deny", source: "terminal", mode: null, message: null, line: "Sent back in the terminal" },
  ];
  for (const { line, ...fields } of rows) assert.equal(planLine({ ...plan, ...fields }), line, JSON.stringify(fields));
});

// The risk note beside a blocked command's answer (danielrispler/plotkeeper#299).
/** @returns {Decision} */
const bash = (answer) => ({ call: "toolu_1", agent: null, tool: "Bash", input: { command: "git push" }, answer, at, source: "card", mode: null, message: null });
/**
 * @param {number} [arrived]
 * @returns {RiskView}
 */
const note = (arrived) => ({ call: "toolu_1", state: "arrived", level: "very_high", line: "Pushes to GitHub", ...(arrived === undefined ? {} : { at: arrived }) });

for (const answer of ["allow", "deny"]) {
  test(`a ${answer} shows the note that arrived before it, says so when it arrived after, and says when its entry has none`, () => {
    assert.equal(riskText(bash(answer), [note(at - 1)]), "Risk: Very high · Pushes to GitHub");
    assert.equal(riskText(bash(answer), [note(at + 1)]), "answered before the risk note arrived");
    assert.equal(riskText(bash(answer), [{ call: "toolu_1", state: "failed" }]), "no risk note");
  });
}

test("a note that arrived in the answer's millisecond, or with no time, is not claimed seen; another call's note is not this one's", () => {
  assert.equal(riskText(bash("allow"), [note(at)]), "answered before the risk note arrived");
  assert.equal(riskText(bash("allow"), [note()]), "answered before the risk note arrived");
  assert.equal(riskText(bash("allow"), [{ ...note(at - 1), call: "toolu_2" }]), null);
});

test("an ordinary Bash permission has no entry, so it shows no note line", () => {
  assert.equal(riskText(bash("allow"), []), null);
});

test("a question, a plan and a permission of another tool show no note line", () => {
  const notes = [{ ...note(at - 1), call: "toolu_9" }];
  for (const tool of ["AskUserQuestion", "ExitPlanMode", "Edit"]) {
    assert.equal(riskText({ ...bash("allow"), tool }, notes), null);
  }
});

test("decision history shows the file change that was allowed", () => {
  const list = new El("ul");
  globalThis.document = fakeDocument({ getElementById: (id) => id === "decisions-list" ? list : new El("div") });
  showDecisions([{
    call: "toolu_edit", agent: null, tool: "Edit",
    input: { file_path: "/repo/flags.txt", old_string: "draft", new_string: "ready", replace_all: true },
    answer: "allow", at, source: "card", mode: null, message: null,
  }], []);

  assert.equal(list.querySelector("code")?.textContent, "/repo/flags.txt");
  assert.match(list.textContent, /Replace every match/);
  assert.equal(list.querySelector(".diff-line.del")?.textContent, "-draft");
  assert.equal(list.querySelector(".diff-line.add")?.textContent, "+ready");
  assert.equal(list.querySelector(".answer")?.textContent, "Answer: Allowed");
});

// #1463's trial: a Codex answer is stored with its question alone, so opening its session failed on the choices.
test("decision history shows an answered question that came without its choices", () => {
  const list = new El("ul");
  globalThis.document = fakeDocument({ getElementById: (id) => id === "decisions-list" ? list : new El("div") });
  showDecisions([{
    call: "call-1", agent: null, tool: "AskUserQuestion", input: { questions: [{ question: "Metric or imperial?" }] },
    answer: { "Metric or imperial?": "Metric" }, at, source: "terminal", mode: null, message: null,
  }], []);
  assert.match(list.textContent, /Metric or imperial\?Answer: Metric/);
  assert.equal(list.querySelector(".options"), null);
});
