// Context mode (spec #967, "The rail (page)"; ticket #977): the header's chip, and what the mode shows of a session, from facts and the
// Brief's Goal. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { chipOf, contextOf, decisionsMarkdown } from "../../dist/context.js";

const MIN = 60_000;
const NOW = 1_800_000_000_000;

test("the chip is the planning or triage state while there is one, else the kind of work, mapped", () => {
  for (const [kind, planning, chip] of [
    ["implement", null, "implement"],
    ["implement-spec", null, "implement"],
    ["mattpocock-skills:implement", null, "implement"],
    ["diagnose", null, "diagnose"],
    ["diagnosing-bugs", null, "diagnose"],
    ["research", null, "research"],
    ["wayfinder", null, "wayfinder"],
    // A session started as `/implement` that later triages reads "triage" (Q41).
    ["implement", "triage", "triage"],
    [null, "planning", "planning"],
    [null, null, null],
  ]) assert.equal(chipOf(/** @type {any} */ ({ kind, planning })), chip, `${kind} ${planning}`);
});

/** @returns {any} */
const turn = (n, fields = {}) => ({ started_at: NOW - (60 - n) * MIN, ended_at: NOW - (50 - n) * MIN, prompt: `Prompt ${n}\nmore`, id: `t${n}`, message: `Reply ${n}`, checks: [], listed: [], files: null, ...fields });
const check = (suite, status) => ({ suite, worktree: "/w", foreign: false, status, retries: 0, runs: [] });
const file = (path) => ({ root: "/w", path, from: null, added: 1, removed: 0, agent: null });
/** @returns {any} */
const session = (fields = {}) => ({
  state: "idle", capabilities: { turn_trees: true }, transcript: { intention: "Reading the parser" },
  turns: [turn(1, { files: { files: [file("a.rs"), file("b.rs")], merged: 0 }, checks: [check("cargo test", "passed")] }), turn(2)],
  identity: { issue: 935 },
  ...fields,
});
/** @returns {any} */
const cards = (fields = {}) => ({ brief: null, goal: "Decide #935's depth fill.", answers: [], open: [{ kind: "open", text: "Nobody looked." }], design: [], decisions: [], risk_notes: [], decision_notes: [], ...fields });
const summaries = { t1: { headline: "Fixed the parser.", body: [{ kind: "reported", text: "The lexer reads tabs." }, { kind: "why", text: "Tabs broke it." }] }, t2: { headline: "Waiting on CI.", body: [] } };
const read = (t) => summaries[t.id] ?? { headline: t.message, body: [] };
/** @returns {any} */
const question = (at, q, a, source = "card") => ({ call: `c${at}`, agent: null, tool: "AskUserQuestion", input: { questions: [{ question: q, options: [] }] }, answer: { [q]: a }, at, source, mode: null, message: null });
/** @returns {any} */
const round = (added_at, fields = {}) => ({
  session_id: "s", turn: `s@${added_at}`, added_at, accept_all: true, copied: null, copied_form: null, status: "answered",
  questions: [
    { label: "Q6", question: "Plan the depth fill now, later or never?", recommendation: "Later, with a reopen condition.", recommended: 0, options: [{ name: "Later", hint: "", quote: "" }, { name: "Now", hint: "", quote: "" }], terminal: false, dropped: 0 },
    { label: "Q7", question: "Close #935 now?", recommendation: null, recommended: null, options: [], terminal: false, dropped: 0 },
  ],
  answer: { source: "form", picks: [{ kind: "option", option: 0 }, { kind: "skipped" }], raw: null, note: null },
  ...fields,
});

test("Now is the Intention while running, else the last Headline with its age", () => {
  assert.deepEqual(contextOf({ session: session({ state: "running" }), cards: cards(), rounds: [], read, now: NOW }).now, { text: "Reading the parser", age: null });
  assert.deepEqual(contextOf({ session: session(), cards: cards(), rounds: [], read, now: NOW }).now, { text: "Waiting on CI.", age: "48m" });
  assert.equal(contextOf({ session: session({ turns: [] }), cards: cards(), rounds: [], read, now: NOW }).now, null);
});

test("Decisions are the history's questions and plans and the answered rounds, oldest first; the last is Daniel's last decision", () => {
  const plan = { ...question(NOW - 40 * MIN, "", ""), tool: "ExitPlanMode", input: { plan: "# Row controls\nAdd it." }, answer: "allow", mode: "auto" };
  const permission = { ...question(NOW - 5 * MIN, "", ""), tool: "Bash", input: { command: "git push" }, answer: "allow" };
  const given = contextOf({
    session: session(),
    cards: cards({ decisions: [question(NOW - 50 * MIN, "Display or visibility?", "visibility"), plan, permission] }),
    rounds: [
      round(NOW - 20 * MIN),
      round(NOW - 10 * MIN, { status: "open", answer: null }),
      round(NOW - 15 * MIN, { status: "closed", answer: { source: "terminal-raw", picks: [], raw: "Do both.", note: null } }),
      round(NOW - 12 * MIN, { answer: { source: "terminal-rules", picks: [{ kind: "recommended" }, { kind: "skipped" }], raw: null, note: null } }),
    ],
    read,
    now: NOW,
  });
  assert.deepEqual(given.decisions.map(({ question, answer, where }) => [question, answer, where]), [
    ["Display or visibility?", "visibility", "on the card"],
    ["Plan: Row controls", "Approved · auto mode", "on the card"],
    ["Q6 Plan the depth fill now, later or never?", "Later", "on the page"],
    ["The round's 2 questions", "Do both.", "in the terminal"],
    // The recommendation by the name of the option it names.
    ["Q6 Plan the depth fill now, later or never?", "Later", "in the terminal"],
  ]);
  assert.deepEqual(given.last, given.decisions.at(-1));
});

test("each file and check result of the evidence line is a checked fact, and each reported Body line the agent's claim", () => {
  const { facts } = contextOf({ session: session(), cards: cards(), rounds: [], read, now: NOW });
  assert.deepEqual(facts, [
    { kind: "checked", text: "a.rs +1 −0", source: "Prompt 1" },
    { kind: "checked", text: "b.rs +1 −0", source: "Prompt 1" },
    { kind: "checked", text: "cargo test passed", source: "Prompt 1" },
    { kind: "claim", text: "The lexer reads tabs.", source: "Prompt 1" },
  ]);
  // An agent that reports no trees has no evidence line, so no checked fact.
  assert.deepEqual(contextOf({ session: session({ capabilities: { turn_trees: false } }), cards: cards(), rounds: [], read, now: NOW }).facts.map((f) => f.kind), ["claim"]);
});

test("the fold's title counts the decisions and facts and names the issue; the Goal and Open come from the Brief", () => {
  const given = contextOf({ session: session(), cards: cards({ decisions: [question(NOW - MIN, "A?", "a")] }), rounds: [], read, now: NOW });
  assert.equal(given.fold, "1 decided · 4 facts · #935");
  assert.equal(given.goal, "Decide #935's depth fill.");
  assert.deepEqual(given.open, ["Nobody looked."]);
  const none = contextOf({ session: session({ identity: { issue: null }, turns: [] }), cards: cards({ goal: null, brief: "A brief stored as prose." }), rounds: [], read, now: NOW });
  assert.equal(none.fold, "0 decided · 0 facts");
  assert.equal(none.goal, "A brief stored as prose.");
  // A brief stored as prose shows until the session has a Goal.
  assert.equal(contextOf({ session: session(), cards: cards({ brief: "A brief stored as prose." }), rounds: [], read, now: NOW }).goal, "Decide #935's depth fill.");
});

test("Copy as Markdown writes one line per decision, with its answer and where it was given", () => {
  const { decisions } = contextOf({ session: session(), cards: cards({ decisions: [question(NOW - 50 * MIN, "Display or visibility?", "visibility", "terminal")] }), rounds: [round(NOW - 20 * MIN)], read, now: NOW });
  assert.equal(
    decisionsMarkdown(decisions),
    "## Decisions\n\n- Display or visibility?: **visibility** (in the terminal)\n- Q6 Plan the depth fill now, later or never?: **Later** (on the page)\n",
  );
});
