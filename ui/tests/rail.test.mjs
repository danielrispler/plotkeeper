// The rail opens on "now", as a feed of turns (danielrispler/Falinks#574). Run: `npm test`.
import { test, mock } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import { createRequire } from "node:module";
import { connect, fakeDocument, Live, tauri } from "./dom.mjs";

// The page the story draws into (spec #661): live stand-ins by id, so a test reads which nodes a draw kept in the page. The clock is
// the test's, set before the story loads, as times.ts starts its once-a-second count at load when there is a document.
mock.timers.enable({ apis: ["setInterval", "Date"], now: 1_800_000_000_000 });
const page = new Map();
globalThis.document = fakeDocument(
  { getElementById: (id) => page.get(id) ?? page.set(id, connect(document.createElement("div"))).get(id), body: { dataset: {} } },
  Live,
);
globalThis.marked = createRequire(import.meta.url)("marked");
const replies = new Map();
tauri([], (command, args) => replies.get(command)?.(args) ?? null);
const { askedLabel, blockKind, cardTime, feedTurns, foldedLine, foldedTurn, headlineOf, nowOf, reportedText, oneAtATime, showCards, showTurn, showView, startStory, turnAt } = await import("../../dist/story.js");
const state = await import("../../dist/state.js");
const { setSelection, studio } = state;

test("summaries on open are written one at a time, in the order asked, newest first", async () => {
  const started = [];
  const done = [];
  const ask = oneAtATime((id) => {
    started.push(id);
    return new Promise((resolve) => done.push(resolve));
  });
  for (const id of ["newest", "older", "oldest"]) ask(id);
  assert.deepEqual(started, ["newest"]);
  done[0]();
  await new Promise((resolve) => setTimeout(resolve));
  assert.deepEqual(started, ["newest", "older"]);
  done[1]();
  await new Promise((resolve) => setTimeout(resolve));
  assert.deepEqual(started, ["newest", "older", "oldest"]);
});

// #548: a run that fails is caught, and the queue goes on to the next id.
test("a summary whose write throws leaves no unhandled rejection and the next one still runs", async () => {
  const unhandled = [];
  const note = (reason) => unhandled.push(String(reason));
  process.on("unhandledRejection", note);
  const started = [];
  const ask = oneAtATime((id) => {
    started.push(id);
    return id === "bad" ? Promise.reject(new Error("no writer")) : Promise.resolve();
  });
  ask("bad");
  ask("next");
  await new Promise((resolve) => setTimeout(resolve, 5));
  process.off("unhandledRejection", note);
  assert.deepEqual(started, ["bad", "next"]);
  assert.deepEqual(unhandled, []);
});

const html = fs.readFileSync(new URL("../index.html", import.meta.url), "utf8");
const rail = html.slice(html.indexOf('<aside class="rail"'), html.indexOf("</aside>"));
// A turn, a question and a summary as the core sends them, less the fields the feed never reads.
const turn = (started_at, prompt) => /** @type {import("../../dist/types.js").Turn} */ ({ started_at, ended_at: null, prompt, id: null, message: null });
/** @param {Partial<import("../../dist/types.js").Question>} fields */
const question = (fields) => /** @type {import("../../dist/types.js").Question} */ (fields);

test("the rail holds the dock, plan view and story in order", () => {
  const order = ["dock", "plan-view", "story", "now-asked", "intention", "feed"].map((id) => rail.indexOf(`id="${id}"`));
  assert.ok(order.every((at) => at > 0));
  assert.deepEqual([...order].sort((a, b) => a - b), order);
  assert.ok(!rail.includes('id="now-card"'));
});

test("an event id's time places it in a turn, as a design line's citation of an older card does", () => {
  const turns = [turn(10, "a"), turn(20, "b")];
  assert.equal(cardTime("477b6b89-5461@1793715833094"), 1793715833094);
  assert.equal(turnAt(turns, 5), null);
  assert.equal(turnAt(turns, 10), 0);
  assert.equal(turnAt(turns, 25), 1);
});

test("turns render newest first, each with its subagents and questions", () => {
  const turns = [turn(10, "Fix the parser"), turn(20, "worker w1 returned"), turn(30, "Open the PR")];
  const agents = [/** @type {import("../../dist/types.js").Subagent} */ ({ id: "w1", started_at: 11, turn: 0 })];
  const questions = [question({ tool_use_id: "q1", answer: "not_answered", turn: 1 })];
  const feed = feedTurns(turns, { agents, questions });
  assert.deepEqual(feed.map((b) => b.turn.prompt), ["Open the PR", "worker w1 returned", "Fix the parser"]);
  assert.deepEqual(feed[1].questions.map((q) => q.tool_use_id), ["q1"]);
  assert.deepEqual(feed[2].agents.map((a) => a.id), ["w1"]);
});

test("what started in no turn, such as a subagent's question, goes in one last block", () => {
  const feed = feedTurns([], { agents: [], questions: [question({ tool_use_id: "q1", answer: "not_answered", turn: null })] });
  assert.equal(feed.length, 1);
  assert.equal(feed[0].turn, null);
  assert.deepEqual(feed[0].questions.map((q) => q.tool_use_id), ["q1"]);
  assert.deepEqual(feedTurns([], { agents: [], questions: [] }), []);
});

const summary = /** @type {import("../../dist/types.js").TurnSummary} */ ({ summary: { summary: "Fixed the lint.\nThe test reads the token.\nNot checked: the strip.", quiz: null } });

test("a stored summary is a Headline and reported lines; with none, the final response's first line", () => {
  assert.deepEqual(headlineOf(summary, "Fixed it, mostly."), {
    headline: "Fixed the lint.",
    body: [
      { kind: "reported", text: "The test reads the token." },
      { kind: "reported", text: "Not checked: the strip." },
    ],
  });
  assert.deepEqual(headlineOf(null, "Fixed it, mostly."), { headline: "Fixed it, mostly.", body: [] });
  assert.deepEqual(headlineOf(null, null), { headline: null, body: [] });
});

test("a summary with a Headline and typed lines gives them as they are, and a stripped Headline gives the response's first line", () => {
  const typed = (headline) => /** @type {import("../../dist/types.js").TurnSummary} */ ({
    summary: { summary: "x", headline, lines: [{ kind: "open", text: "Nobody looked." }, { kind: "ask", text: "Merge it?" }], quiz: null },
  });
  assert.deepEqual(headlineOf(typed("Agent says: fixed the overlay."), "Done."), {
    headline: "Agent says: fixed the overlay.",
    body: [
      { kind: "open", text: "Nobody looked." },
      { kind: "ask", text: "Merge it?" },
    ],
  });
  assert.equal(headlineOf(typed(""), "Done.").headline, "Done.");
});

test("a reported line shows \"Agent says:\" once, however the writer phrased it", () => {
  for (const [text, shown] of [
    ["The test reads the token.", "Agent says: The test reads the token."],
    ["Agent says: depth grows.", "Agent says: depth grows."],
    ["Agent says depth grows.", "Agent says: depth grows."],
    ["agent says: depth grows.", "Agent says: depth grows."],
  ]) assert.equal(reportedText(text), shown, text);
});

test("what now holds in each state", () => {
  const turn = { prompt: "Fix it", message: "Done.", intention: "Reading the lint" };
  // Running: what was asked and the intention in its box; no Headline yet.
  assert.deepEqual(nowOf("running", turn, null), { asked: "Fix it", intention: "box", headline: null, body: [], soFar: false, fullResponse: false });
  // Needs you: the intention is small, as why it asks, and the turn's facts so far.
  assert.deepEqual(nowOf("needs_you", turn, null), { asked: null, intention: "why", headline: null, body: [], soFar: true, fullResponse: false });
  // Your turn: what was asked, the Headline and Body lines, and the full response; no intention box.
  const done = nowOf("your_turn", turn, summary);
  assert.equal(done.asked, "Fix it");
  assert.equal(done.intention, null);
  assert.equal(done.headline, "Fixed the lint.");
  assert.equal(done.body.length, 2);
  assert.ok(done.fullResponse);
  // Idle and ended read like your turn; with no summary, the response's first line is the Headline.
  for (const state of /** @type {const} */ (["idle", "ended"])) assert.equal(nowOf(state, turn, null).headline, "Done.");
});

test("the block a session needs Daniel for is named by its kind", () => {
  assert.equal(blockKind([], []), null);
  assert.equal(blockKind([{ answer: "open" }], []), "question");
  assert.equal(blockKind([{ answer: "not_answered" }], []), null);
  assert.equal(blockKind([], [{ tool_name: "ExitPlanMode" }]), "plan");
  assert.equal(blockKind([], [{ tool_name: "Bash" }]), "permission");
  // A session's every request is open (#892): the first one's kind names the block.
  assert.equal(blockKind([{ answer: "open" }], [{ tool_name: "ExitPlanMode" }, { tool_name: "Bash" }]), "plan");
});

// A folded turn's line (danielrispler/plotkeeper#117, #820 item E): the prompt's first line and the Headline, its Markdown drawn inline,
// code as code and bold as bold, and a link as its text, so pressing the line only unfolds the turn; and a mark for a check that ended failed.
test("a folded turn's line holds the prompt and Headline, drawn as Markdown with no link, and a mark for a failed check", () => {
  studio.selection = null;
  const run = (status, retries = 0) => /** @type {import("../../dist/types.js").Check} */ (/** @type {unknown} */ ({ suite: "check", status, retries, runs: [] }));
  const fixed = { prompt: "Fix the parser", headline: "Fixed the parser", failed: false };
  const rows = [
    { checks: [], line: fixed },
    { checks: [run("failed")], line: { ...fixed, failed: true } },
    // A failure the agent fixed ends as passed, with its retry: no mark.
    { checks: [run("passed", 1)], line: fixed },
    { checks: [run("ran")], headline: null, line: { ...fixed, headline: null } },
    { prompt: "", headline: null, line: { prompt: "No prompt", headline: null, failed: false } },
    { headline: "**#806** merged; `ui/story.ts` changed", words: "#806 merged; ui/story.ts changed", marks: ["<strong>#806</strong>", "<code>ui/story.ts</code>"] },
    { headline: "Opened [the PR](https://e.com/pr/1) for `a.rs`", words: "Opened the PR for a.rs", marks: ["<code>a.rs</code>"] },
    // A turn that ended on an error says so in place of its Headline, the agent's reason as it wrote it (#1672).
    { error: "API Error: 400 `x`", words: "Stopped on an error · API Error: 400 `x`" },
    { error: "", words: "Stopped on an error" },
  ];
  for (const { prompt = "  Fix the parser\nand the lexer", checks = [], headline = "Fixed the parser", error = null, line, words = headline ?? "", marks = [] } of rows) {
    const model = foldedLine({ prompt, checks }, headline);
    if (line) assert.deepEqual(model, line);
    const turn = { id: null, prompt, message: headline, checks, error };
    const node = foldedTurn(/** @type {import("../../dist/types.js").Session} */ (/** @type {unknown} */ ({ id: "s", state: "your_turn", turns: [turn] })), /** @type {import("../../dist/story.js").FeedTurn} */ (/** @type {unknown} */ ({ index: 0, turn, cards: [] })));
    const drawn = node.querySelector(".headline-text");
    const markup = every(drawn).map((each) => each.innerHTML ?? "").join("");
    assert.equal(drawn.textContent, words, String(headline));
    assert.equal(node.querySelectorAll(".turn-failed").length, error === null ? 0 : 1, words);
    for (const mark of marks) assert.ok(markup.includes(mark), `${headline} draws ${mark}`);
    assert.doesNotMatch(markup, /<a\b/, String(headline));
    assert.equal(!!node.querySelector(".check-failed"), model.failed, `${checks.map((check) => check.status)} marks a failure`);
  }
});

// A session as the server sends it, with two turns: an older one, folded, and the newest, at your turn.
const NOW = 1_800_000_000_000;
const ended = (n, fields = {}) => ({ started_at: NOW - (10 - n) * 60e3, ended_at: NOW - (9 - n) * 60e3, prompt: `Prompt ${n}`, id: `t${n}`, message: `Reply ${n}.\nMore of reply ${n}.`, checks: [], listed: [], files: { files: [], merged: 0 }, ...fields });
/** @returns {any} */
const sessionOf = (fields = {}) => ({
  id: "s1", capabilities: { agent: "claude", asks: true, replies: true, turn_trees: true, permission_mode: true }, model: null, cwd: "/w/p", folder_name: "p",
  name: "Story", prompt_name: null, resume_id: "r", permission_mode: null, cleared: [],
  landed: false, last_step: null, started_at: NOW - 3600e3, last_event_at: NOW, turn_span: null, step_span: null, state: "your_turn",
  agents: [], asker: null, prompts: [], turns: [ended(1), ended(2)], questions: [], blocked_commands: [], returned: null,
  transcript: { intention: null, steps_ago: 0, unavailable: null, responses: ["Reply 2.\nMore of reply 2."], effort: null, context: null },
  identity: { issue: null, pr: null, name: "p" }, work: { kind: null, phases: [], agent_ms: 0, estimate: { range: null, depends_on_you: false } }, seen: 2, seen_at_selection: 0, since_looked: { turns: 0 },
  ...fields,
});
// Decision mode, which keeps the feed; Context mode is the session panel (#1023).
const deciding = (fields = {}) => sessionOf({ state: "needs_you", ...fields });
const draw = (session) => {
  const selected = { session, agent: null };
  setSelection(selected);
  showView(selected);
};
/** @returns {any} */
const feed = () => document.getElementById("feed");
/** @returns {any} */
const panel = () => document.getElementById("context-slot");
const every = (node, out = []) => {
  out.push(node);
  for (const child of node.childNodes ?? []) if (child.nodeType === 1) every(child, out);
  return out;
};
const kept = (before, after) => before.filter((node, i) => node === after[i]).length;

test("two draws of the same payload leave the feed's, or the session panel's, turns, folds and buttons the same nodes", () => {
  for (const [mode, session, slot, tags] of /** @type {const} */ ([
    ["Decision mode's feed", deciding(), feed, ["details", "button", "li"]],
    ["Context mode's session panel, a row open", sessionOf({ id: "s0" }), panel, ["details", "button", "li"]],
  ])) {
    draw(session);
    panel().querySelector(".since-line")?.click();
    const before = every(slot());
    const turns = [...slot().childNodes];
    assert.ok(turns.length > 0, `${mode} draws`);
    draw(session);
    const after = every(slot());
    assert.deepEqual([...slot().childNodes], turns, mode);
    for (const tag of tags) {
      const was = before.filter((node) => node.tag === tag);
      assert.ok(was.length > 0, `${mode} draws a ${tag}`);
      assert.deepEqual(after.filter((node) => node.tag === tag), was, `${mode}: each ${tag} is the node it was`);
    }
    assert.equal(kept(before, after), before.length, mode);
  }
});

const settle = async () => {
  for (let n = 0; n < 5; n++) await new Promise((resolve) => setImmediate(resolve));
};

test("a draw after a turn's summary arrives swaps only that turn's row", async () => {
  /** @type {(value: unknown) => void} */
  let arrive = () => {};
  replies.set("turn_summary", ({ id }) => (id === "u2" ? new Promise((resolve) => (arrive = resolve)) : null));
  const session = sessionOf({ id: "s2", turns: [ended(1, { id: "u1" }), ended(2, { id: "u2" })] });
  draw(session);
  const rows = () => panel().querySelectorAll(".since-turn");
  assert.equal(rows().length, 1, "the earlier turn starts folded under Details");
  showTurn(0); // The part sheet's "This session here" action.
  const [newest, past] = rows();
  assert.ok(past.querySelector(".since-detail"));
  assert.equal(document.getElementById("session-details").getAttribute("aria-expanded"), "false");
  const pastButton = past.querySelector("button");
  await settle();
  arrive({ summary: { summary: "x", headline: "Fixed the parser.", lines: [], quiz: null } });
  await settle();
  draw(session);
  assert.notEqual(rows()[0], newest, "the turn whose summary arrived is drawn anew");
  assert.equal(rows()[0].querySelector(".since-h")?.textContent, "Fixed the parser.");
  assert.equal(rows()[1], past, "the other turn is the node it was");
  assert.equal(past.querySelector("button"), pastButton);
  replies.delete("turn_summary");
});

test("a counting time is the same node across draws, and keeps counting", () => {
  const running = (at) => ({ statement: "cargo test", status: "running", started_at: at, ended_at: null, typical_ms: null });
  const start = Date.now() - 30e3;
  const session = deciding({ id: "s3", turns: [ended(1, { id: "v1" }), ended(2, { id: "v2", ended_at: null, listed: [running(start)] })] });
  draw(session);
  const time = feed().querySelector("span.check-time");
  assert.equal(time?.textContent, "30s");
  draw(session);
  assert.equal(feed().querySelector("span.check-time"), time, "the draw keeps the counting node");
  mock.timers.tick(1000);
  assert.equal(time.textContent, "31s", "the kept node counts on");
});

test("the focus in an open row's Ask box and the purpose's open fold survive a draw; so does Decision mode's open Full response", () => {
  const { setCards } = /** @type {any} */ (state);
  setCards({ brief: null, goal: "Ship the story panel", answers: [], open: [{ kind: "open", text: "Nobody looked." }], design: [], decisions: [], risk_notes: [], decision_notes: [] });
  const session = sessionOf({ id: "s4", state: "idle", turns: [ended(1, { id: "w1" }), ended(2, { id: "w2" })] });
  draw(session);
  panel().querySelector(".since-line").click();
  const box = panel().querySelector("details.ask-about");
  assert.ok(box, "the open row has its Ask box");
  box.open = true;
  const field = box.querySelector("textarea");
  field.focus();
  assert.equal(document.activeElement, field);
  panel().querySelector(".card-purpose").click();
  const fold = panel().querySelector("details.context-fold");
  assert.ok(fold, "the purpose opens the facts' fold");
  fold.open = true;
  fold.listeners.toggle?.({});
  draw({ ...session, last_event_at: session.last_event_at + 1 });
  assert.equal(document.activeElement, field, "the focus stays in the question box");
  assert.ok(box.isConnected && box.open);
  assert.equal(panel().querySelector("details.context-fold"), fold);
  assert.ok(fold.open, "the fold stays open");
  const deciding4 = deciding({ id: "s4d", turns: session.turns });
  draw(deciding4);
  const response = feed().querySelector("details.fold");
  response.open = true;
  response.listeners.toggle?.({});
  draw({ ...deciding4, last_event_at: deciding4.last_event_at + 1 });
  assert.equal(feed().querySelector("details.fold"), response);
  assert.ok(response.open, "the open fold stays open");
});

// Spec #967, ticket #977; #1023: Context mode is the session panel, whose purpose opens the Goal, the last decision and one fold.
test("the session panel's purpose is the issue and its title, opening the Goal, the last decision and one fold; the page has no Brief fold or banner", async () => {
  const { setCards } = /** @type {any} */ (state);
  const asked = { call: "c1", agent: null, tool: "AskUserQuestion", input: { questions: [{ question: "Display or visibility?", options: [] }] }, answer: { "Display or visibility?": "visibility" }, at: NOW - 60e3, source: "card", mode: null, message: null };
  setCards({ brief: null, goal: "Give each row a delete.", answers: [], open: [{ kind: "open", text: "Nobody looked." }], design: [], decisions: [asked], risk_notes: [], decision_notes: [] });
  replies.set("rounds", () => []);
  replies.set("issue_title", ({ issue }) => ({ title: `Issue ${issue}'s title`, url: `https://github.com/o/r/issues/${issue}` }));
  const session = sessionOf({ id: "c1", state: "idle", project: "/w/p", identity: { issue: 935, pr: null, name: "p" }, work: { kind: "implement", planning: "triage", phases: [], agent_ms: 0, estimate: { range: null, depends_on_you: false } } });
  draw(session);
  await settle();
  draw(session);
  /** @type {any} */
  const context = panel().querySelector(".session-panel");
  assert.ok(context, "Context mode shows");
  const purpose = context.querySelector(".card-purpose");
  assert.equal(purpose.querySelector(".card-purpose-text").textContent, "#935 · Issue 935's title");
  assert.equal(context.querySelector(".context-fold"), null, "the purpose opens the rest");
  purpose.click();
  const lines = context.querySelector(".card-goal").querySelectorAll("p").map((p) => p.textContent);
  assert.deepEqual(lines.slice(0, 2), ["Goal Give each row a delete.", "You decided: visibility · Display or visibility?"]);
  assert.equal(context.querySelector(".card-state").textContent, "Idle · 7m ago");
  assert.equal(context.querySelector(".context-fold").querySelector("summary").textContent, "1 decided · 0 facts · #935");
  assert.ok(context.querySelector(".context-fold").textContent.includes("Issue 935's title"), "the fold holds the issue's title");
  assert.ok(!rail.includes('id="brief-fold"') && !rail.includes('id="banner-slot"'));
  // The header: the triage state over the kind of work, and the issue as a link to its page.
  assert.equal(document.getElementById("chip").textContent, "triage");
  /** @type {any} */
  const link = document.getElementById("issue").querySelector("a");
  assert.equal(link?.textContent, "#935");
  assert.equal(link?.getAttribute("href"), "https://github.com/o/r/issues/935");
  // A session with no issue has no link.
  draw(sessionOf({ id: "c1b", state: "idle" }));
  assert.equal(document.getElementById("issue").querySelector("a"), null);
});

// The hold (ticket #977): the mode decided at the selection stays while Daniel reads, both ways; another selection or an act decides again.
test("the mode is held while the state changes, and switches once Daniel selects the session again or acts in the view", async () => {
  const { releaseMode } = await import("../../dist/banner.js");
  const context = () => panel().querySelector(".session-panel");
  const idle = sessionOf({ id: "h1", state: "idle" });
  draw(idle);
  assert.ok(context(), "an idle session opens in Context mode");
  const header = (id) => document.getElementById(id);
  assert.equal(header("state").hidden, true, "the ordinary state is under Details");
  for (const [mode, label] of [["plan", "plan mode"], ["auto", "auto mode"], ["acceptEdits", "accept edits"], ["bypassPermissions", "bypass permissions"], ["default", ""]]) {
    draw({ ...idle, state: "running", permission_mode: mode });
    assert.equal(header("mode").textContent, label);
    assert.ok(!header("mode").hidden, "a reported mode stays in the header");
  }
  draw({ ...idle, state: "needs_you", questions: [{ tool_use_id: "q1", agent: null, questions: [], answer: "open", turn: 0 }] });
  assert.deepEqual(["state", "block"].map((id) => [header(id).hidden, header(id).textContent]), [[false, "Needs you"], [false, "question"]]);
  draw({ ...idle, state: "running" });
  assert.ok(header("state").hidden && header("block").hidden, "the block clears on the next draw");
  assert.ok(context(), "a change to Needs you keeps Context mode");
  draw(sessionOf({ id: "h2", state: "your_turn" }));
  draw({ ...idle, state: "needs_you" });
  assert.ok(header("session-disclosure").hidden && !header("state").hidden, "Decision mode has its full header");
  assert.equal(context(), null, "selected again, the session needs Daniel: Decision mode, with no Context left over");
  // The held layout never says an answered request still asks, nor shows its call as the step once the turn is over (#1463).
  const box = () => [header("intention-label").hidden, header("intention-label").textContent, header("step").hidden];
  assert.deepEqual(box(), [false, "Why it asks", false]);
  draw({ ...idle, state: "your_turn" });
  assert.deepEqual(box(), [false, "Latest from the agent", true]);
  assert.equal(header("intention").hidden, true, "no text from the agent and no step: no empty box");
  draw({ ...idle, state: "your_turn", transcript: { ...idle.transcript, intention: "Stored in a file." } });
  assert.equal(header("intention").hidden, false, "its text keeps the box");
  draw({ ...idle, state: "running" });
  assert.deepEqual(box(), [false, "Latest from the agent", false]);
  assert.equal(context(), null, "a change away from Needs you keeps Decision mode");
  releaseMode();
  draw({ ...idle, state: "running" });
  assert.ok(context(), "an act in the view decides again: Context mode");
});

// #675: a turn a wake-up opened is the returning task's, never Daniel's prompt; a turn stored before the flag reads as his.
test("a woken turn reads \"Woken by\" with the returning task; Daniel's turn reads \"You asked\"", () => {
  assert.equal(askedLabel({ wake_up: true }), "Woken by");
  assert.equal(askedLabel({ wake_up: false }), "You asked");
  assert.equal(askedLabel({}), "You asked");

  studio.selection = null;
  const past = (fields) => {
    const turn = { id: null, message: null, checks: [], ...fields };
    return foldedTurn(
      /** @type {import("../../dist/types.js").Session} */ (/** @type {unknown} */ ({ id: "s", state: "your_turn", turns: [turn] })),
      /** @type {import("../../dist/story.js").FeedTurn} */ (/** @type {unknown} */ ({ index: 0, turn, cards: [] })),
    );
  };
  // A past row's prompt column: the returning task, marked as a wake-up; Daniel's prompt as it is.
  const promptOf = (node) => node.querySelector(".prompt").textContent;
  assert.equal(promptOf(past({ prompt: "worker bqv59 returned", wake_up: true })), "Woken by worker bqv59 returned");
  assert.equal(promptOf(past({ prompt: "Fix the parser" })), "Fix the parser");
});

// Spec #661, Q7 and Q29: a side question's box and answer stay with their turn. When the session starts a new turn, the turn asked
// about is a past row, which starts unfolded with the same box under it.
const headlineBox = (row) => row.querySelector("details.ask-about");
// The answer under "Interpretation", rendered from Markdown.
const answerIn = (box) => box.querySelector("div.ask-reply").childNodes.map((node) => node.innerHTML ?? node.text).join(" ");
// The row's line, the button that folds it (the stand-in DOM keeps no classList).
const lineOf = (row) => row.querySelector("button[aria-expanded]");
const unfolded = (row) => lineOf(row).getAttribute("aria-expanded") === "true";
const nextTurn = (session) => ({ ...session, state: "running", turns: [...session.turns, { ...ended(3, { id: `${session.id}-3` }), ended_at: null }] });
const asking = (session) => sessionOf({ id: session, turns: [ended(1, { id: `${session}-1` }), ended(2, { id: `${session}-2` })] });

// In the session panel (#1023) a row's Ask is under its lead turn, so a new turn leaves the box, its question and its answer where they were.
test("a row's Ask box keeps its question being typed, its focus and an answer that arrives later when a new turn starts", async () => {
  /** @type {(value: unknown) => void} */
  let arrive = () => {};
  replies.set("ask_anchor", () => new Promise((resolve) => (arrive = resolve)));
  const session = asking("s5");
  draw(session);
  const row = () => panel().querySelector('.since-turn[data-turn="1"]');
  row().querySelector(".since-line").click();
  const box = headlineBox(row());
  box.querySelector("div.ask-suggestions").querySelector("button").listeners.click({});
  box.open = true;
  const field = box.querySelector("textarea");
  field.value = "Why the lexer?";
  field.focus();
  draw(nextTurn(session));
  assert.equal(headlineBox(row()), box, "the row keeps its box");
  assert.equal(row().querySelector(".since-line").getAttribute("aria-expanded"), "true", "the row stays open");
  assert.equal(box.querySelector("textarea").value, "Why the lexer?");
  assert.equal(document.activeElement, field, "the focus stays in the question box");
  arrive({ text: "It was slow." });
  await settle();
  assert.match(answerIn(headlineBox(row())), /It was slow\./);
  replies.delete("ask_anchor");
});

test("a past row of Decision mode's feed with no Ask stays folded, and unfolded draws its Headline's Ask box", () => {
  const session = { ...asking("s8"), state: "needs_you" };
  draw(session);
  draw({ ...nextTurn(session), state: "needs_you" });
  const row = feed().childNodes[1];
  assert.ok(!unfolded(row));
  assert.equal(headlineBox(row), null);
  lineOf(row).listeners.click({});
  assert.ok(headlineBox(feed().childNodes[1]), "an unfolded past row offers Ask on its Headline");
});

// Spec #661, Q32: a Headline taken from the reply's first line is not shown again at the top of Full response, in Decision mode's feed.
const responseOf = (turn) => [...turn.querySelectorAll("details.fold")].find((fold) => fold.querySelector("summary")?.textContent === "Full response") ?? null;
const responseText = (fold) => fold.querySelectorAll("div.response").map((div) => div.innerHTML).join("\n");

test("the newest turn's Full response leaves out the first line its Headline already shows", () => {
  const reply = "Fixed the parser.\n\nThe lexer now reads tabs.";
  const session = deciding({ id: "f1", turns: [ended(1, { id: "x1" }), ended(2, { id: "x2", message: "Fixed the parser." })], transcript: { ...sessionOf().transcript, responses: ["Looking at the lexer first.", reply] } });
  draw(session);
  const fold = responseOf(feed().childNodes[0]);
  assert.ok(fold, "the newest turn has its Full response");
  const shown = responseText(fold);
  assert.ok(!shown.includes("Fixed the parser."), "the Headline's line is left out");
  assert.ok(shown.includes("The lexer now reads tabs."));
  assert.ok(shown.includes("Looking at the lexer first."), "the turn's earlier texts stay");
});

test("the newest turn has no Full response when its reply was only its Headline", () => {
  const session = deciding({ id: "f2", turns: [ended(1, { id: "y1" }), ended(2, { id: "y2", message: "Done." })], transcript: { ...sessionOf().transcript, responses: ["Done."] } });
  draw(session);
  assert.equal(responseOf(feed().childNodes[0]), null);
});

test("an older turn's Full response, fetched on opening, leaves out the Headline's line, or says the reply was only that", async () => {
  const fetched = { 0: "Renamed the flag.\nIt reads wake_up now.", 1: "Only this." };
  replies.set("turn_reply", ({ index }) => fetched[index]);
  const turns = [ended(1, { id: "z1", message: "Renamed the flag." }), ended(2, { id: "z2", message: "Only this." }), ended(3, { id: "z3" })];
  const session = deciding({ id: "f3", turns, transcript: { ...sessionOf().transcript, responses: ["Reply 3."] } });
  draw(session);
  for (const row of [...feed().childNodes].slice(1)) row.querySelector("button").listeners.click?.({});
  const open = (row) => {
    const fold = responseOf(row);
    assert.ok(fold, "an older turn keeps its fold until its reply is fetched");
    fold.open = true;
    fold.listeners.toggle?.({});
    return fold;
  };
  const [, second, first] = feed().childNodes;
  const [only, renamed] = [open(second), open(first)];
  await settle();
  assert.ok(!responseText(renamed).includes("Renamed the flag."), "the Headline's line is left out");
  assert.ok(responseText(renamed).includes("It reads wake_up now."));
  assert.equal(only.querySelector("p.response-only")?.textContent, "The reply was only its Headline.");
  replies.delete("turn_reply");
});

test("a stored Headline leaves Full response whole", async () => {
  replies.set("turn_summary", ({ id }) => (id === "h2" ? { summary: { summary: "x", headline: "Parser fixed.", lines: [], quiz: null } } : null));
  const session = deciding({ id: "f4", turns: [ended(1, { id: "h1" }), ended(2, { id: "h2", message: "Fixed the parser." })], transcript: { ...sessionOf().transcript, responses: ["Fixed the parser.\nThe lexer reads tabs."] } });
  draw(session);
  await settle();
  draw(session);
  const shown = responseText(responseOf(feed().childNodes[0]));
  assert.ok(shown.includes("Fixed the parser."), "the reply's first line stays");
  assert.ok(shown.includes("The lexer reads tabs."));
  replies.delete("turn_summary");
});

// Spec #661, Q33: Decisions sits at the panel's foot, so opening it brings it into view, to the nearest edge.
test("opening Decisions scrolls it into view, smoothly unless reduced motion is asked for", () => {
  let reduce = false;
  globalThis.matchMedia = (query) => /** @type {MediaQueryList} */ (/** @type {unknown} */ ({ matches: query.includes("no-preference") ? !reduce : reduce }));
  /** @type {any} */ (globalThis.window).addEventListener ??= () => {};
  startStory(() => {});
  for (const id of ["decisions"]) {
    /** @type {any} */
    const fold = document.getElementById(id);
    for (const [still, behavior] of /** @type {[boolean, string][]} */ ([[false, "smooth"], [true, "auto"]])) {
      reduce = still;
      fold.scrolledIntoView = null;
      fold.open = true;
      fold.listeners.toggle?.({});
      assert.deepEqual(fold.scrolledIntoView, { block: "nearest", behavior }, `${id} opened with reduced motion ${still}`);
      fold.open = false;
      fold.scrolledIntoView = null;
      fold.listeners.toggle?.({});
      assert.equal(fold.scrolledIntoView, null, `${id} closing does not scroll`);
    }
  }
  delete (/** @type {any} */ (globalThis).matchMedia);
});

// Spec #661: a turn's flash runs its 1 s whatever draws come meanwhile. A draw that keeps the flashing node leaves its animation as it
// is, so it does not jump ahead; a node drawn anew mid-flash picks the flash up where it is.
test("a draw during a turn's flash leaves a kept node's animation alone, and a new node resumes it", () => {
  const session = deciding({ id: "s9", turns: [ended(1, { id: "f1" }), ended(2, { id: "f2" })] });
  draw(session);
  showTurn(0);
  const row = feed().childNodes[1];
  const style = row.getAttribute("style");
  mock.timers.tick(400);
  draw({ ...session, last_event_at: session.last_event_at + 1 });
  assert.equal(feed().childNodes[1], row, "the draw keeps the flashing row");
  assert.equal(row.getAttribute("style"), style, "the kept row's animation is untouched");
  // The row's reply changed: the draw swaps it, and the new row starts 400 ms into the flash.
  draw({ ...session, last_event_at: session.last_event_at + 2, turns: [ended(1, { id: "f1", message: "Changed." }), ended(2, { id: "f2" })] });
  assert.notEqual(feed().childNodes[1], row);
  assert.equal(feed().childNodes[1].getAttribute("style"), "animationDelay: -400ms");
});

// Spec #661: the dock, the Brief and the Decisions list are drawn again only when what they show changed. A draw that failed
// part-way drew nothing, so the same content is drawn on the next try.
test("a dock or Decisions draw that throws is drawn again on the next call with the same content", () => {
  /** @param {string} id @param {() => void} run */
  const failOnce = (id, run) => {
    /** @type {any} */
    const slot = document.getElementById(id);
    slot.replaceChildren(); // the list as a draw before this one left it, empty
    const real = slot.replaceChildren;
    slot.replaceChildren = () => {
      throw new Error("draw failed");
    };
    assert.throws(run);
    slot.replaceChildren = real;
    run();
    assert.ok(slot.childNodes.length > 0, `${id} is drawn on the next call`);
  };
  const cards = { brief: null, goal: "A goal never drawn before", answers: [], open: [], design: [], decisions: [], risk_notes: [], decision_notes: [] };
  /** @type {import("../../dist/types.js").Decision} */
  const decision = { call: "toolu_9", agent: null, tool: "Bash", input: {}, answer: "allow", at: NOW, source: "card", mode: null, message: null };
  failOnce("decisions-list", () => showCards({ ...cards, decisions: [decision] }));
  const open = question({ tool_use_id: "toolu_q9", agent: null, answer: "open", questions: [{ question: "Which?", header: "Which", options: [{ label: "A", description: "" }], multiSelect: false }] });
  failOnce("dock", () => draw(sessionOf({ id: "s10", questions: [open] })));
});

// The read point (#1019): a session's story with turns ended past its read point, in any state, on screen about 5 s while Daniel interacts
// with it, sees the session. The rail's redraws keep the one watch, which fires once; once its see has settled, a draw that still shows
// ended turns past the read point (the see refused, or the session marked unseen and selected again) arms a new one. A glance, or a
// session with no ended turn past it, sends nothing. Last in the file: it mocks `setTimeout` too.
function watchHarness() {
  /** @type {{ run: (entries: unknown[]) => void }[]} */
  const observers = [];
  globalThis.IntersectionObserver = /** @type {any} */ (
    class {
      constructor(run) {
        this.run = run;
        observers.push(this);
      }
      observe() {}
      disconnect() {}
    }
  );
  Object.assign(document, { visibilityState: "visible", hasFocus: () => true });
  document.body.dataset.panel = "story";
  const seen = [];
  replies.set("see_session", ({ id }) => void seen.push(id));
  mock.timers.reset();
  mock.timers.enable({ apis: ["setInterval", "Date", "setTimeout"], now: NOW });
  /** @type {any} */
  const story = document.getElementById("story");
  const settled = () => new Promise((done) => setImmediate(done));
  const inView = () => observers.at(-1)?.run([{ intersectionRatio: 1, intersectionRect: { width: 100, height: 100 }, rootBounds: { width: 100, height: 100 } }]);

  return { seen, story, settled, inView };
}

test("the story sees a session with ended turns past its read point after 5 s of interaction on it, once per watch, whatever the redraws", async () => {
  const { seen, story, settled, inView } = watchHarness();
  const read = sessionOf({ id: "r0", unseen: false });
  draw(read);
  inView();
  story.listeners.pointermove?.();
  mock.timers.tick(60_000);
  assert.deepEqual(seen, [], "nothing unseen: nothing to see");

  const unseen = sessionOf({ id: "r1", unseen: true, seen: 1 });
  draw(unseen);
  inView();
  mock.timers.tick(60_000);
  assert.deepEqual(seen, [], "a glance: on screen with no interaction sees nothing");
  story.listeners.pointermove?.();
  mock.timers.tick(3000);
  draw({ ...unseen, last_event_at: NOW + 1 });
  mock.timers.tick(1999);
  assert.deepEqual(seen, [], "not before 5 s");
  mock.timers.tick(1);
  assert.deepEqual(seen, ["r1"], "a redraw in the hold keeps the watch");
  draw({ ...unseen, last_event_at: NOW + 2 });
  inView();
  story.listeners.pointermove?.();
  mock.timers.tick(4999);
  assert.deepEqual(seen, ["r1"], "once per watch");
  await settled();
  // The see settled and the session still shows an ended turn past its read point (the studio refused it): a new watch.
  draw({ ...unseen, last_event_at: NOW + 3 });
  inView();
  story.listeners.pointermove?.();
  mock.timers.tick(5000);
  assert.deepEqual(seen, ["r1", "r1"], "re-armed after the see settled");
  await settled();
  draw({ ...unseen, unseen: false, seen: 2, last_event_at: NOW + 4 });
  inView();
  story.listeners.pointermove?.();
  mock.timers.tick(60_000);
  assert.deepEqual(seen, ["r1", "r1"], "seen: nothing more to watch");
  replies.delete("see_session");
});

test("the story sees a session that needs Daniel over its ended turns, whatever its state, and not one whose turn still runs", () => {
  const { seen, story, inView } = watchHarness();
  // Any state (D3): a session that needs Daniel, never unseen, is seen over its ended turns; one whose only turn past the read point still
  // runs is not watched.
  const running = { ...ended(3), ended_at: null };
  draw(sessionOf({ id: "r3", state: "running", seen: 2, turns: [ended(1), ended(2), running] }));
  inView();
  story.listeners.pointermove?.();
  mock.timers.tick(60_000);
  assert.deepEqual(seen, [], "a running turn is not seen");
  draw(sessionOf({ id: "r2", state: "needs_you", seen: 1, turns: [ended(1), ended(2), running] }));
  inView();
  story.listeners.pointermove?.();
  mock.timers.tick(5000);
  assert.deepEqual(seen, ["r2"], "needs you: its ended turns are seen");
  replies.delete("see_session");
});

test("what the secret check took out of a turn's summary request is said under it, on the card, in an opened row and in the feed", async () => {
  replies.set("turn_summary", ({ id }) => (id.startsWith("x") ? { summary: { summary: "x", headline: "Fixed the parser.", lines: [], quiz: null }, removed: [{ kind: "npm key", count: 1 }] } : null));
  const line = "1 secret removed before sending: npm key";
  const session = sessionOf({ id: "s9", turns: [ended(1, { id: "x1" }), ended(2, { id: "x2" })] });
  draw(session);
  await settle();
  draw(session);
  assert.equal(panel().querySelector(".turn-card .removed-line")?.textContent, line);
  showTurn(0);
  assert.equal(panel().querySelector(".since-detail .removed-line")?.textContent, line);
  draw(deciding({ id: "s10", turns: [ended(1, { id: "x3" }), ended(2, { id: "x4" })] }));
  await settle();
  draw(deciding({ id: "s10", turns: [ended(1, { id: "x3" }), ended(2, { id: "x4" })] }));
  assert.equal(feed().querySelector(".removed-line")?.textContent, line);
  replies.delete("turn_summary");
});
