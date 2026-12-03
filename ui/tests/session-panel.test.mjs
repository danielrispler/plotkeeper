// The session panel's rules (spec #1019, ticket #1021): grouping, wake-up names, the snapshot, part rows and the row line.
// Run: `npm test`.
import { mock, test } from "node:test";
import assert from "node:assert/strict";
import { cameBack, groupsOf, litOf, partAnchor, partRows, replaySteps, rowLine, snapshotOf, turnCardOf, wakeNames } from "../../dist/session-panel-model.js";

/** @param {any[][]} table */
const rows = (table) => table;
const DAY = 86_400_000;
const NOW = Date.now();
const agents = [
  { id: "abcdefgh", name: "Check the parser" },
  { id: "bv498xyz", name: "bv498" },
  { id: "kkkkkzzz", name: "Fix it" },
  { id: "mmmmmnnn", name: "Read and fix" },
];
const wake = (prompt) => ({ prompt, wake_up: true });

test("groups: a turn of Daniel's leads and the wake-ups after it fold under it; the first shown turn leads even as a wake-up", () => {
  const turns = [{}, wake("a"), wake("b"), {}, wake("c")];
  for (const [indexes, want] of rows([
    [[0, 1, 2, 3, 4], [{ lead: 0, wakes: [1, 2] }, { lead: 3, wakes: [4] }]],
    [[1, 2, 3, 4], [{ lead: 1, wakes: [2] }, { lead: 3, wakes: [4] }]],
    [[4, 3, 1, 0], [{ lead: 0, wakes: [1] }, { lead: 3, wakes: [4] }]],
    [[], []],
  ])) assert.deepEqual(groupsOf(turns, indexes), want, JSON.stringify(indexes));
});

test("wake-up names: each sender by its whole name; an id's first 5 characters or no agent is a background command", () => {
  const bg = "a background command";
  for (const [prompt, want] of rows([
    ["worker Check the parser returned", ["Check the parser"]],
    ["worker Check returned", [bg]],
    ["worker Check the parser and more returned", [bg]],
    ["worker bv498 returned", [bg]],
    ["worker nobody returned", [bg]],
    ["background job returned", [bg]],
    ["workers Fix it and Check the parser returned", ["Fix it", "Check the parser"]],
    ["workers Fix it, bv498 and Check the parser returned", ["Fix it", bg, "Check the parser"]],
    ["workers Read and fix and Fix it returned", ["Read and fix", "Fix it"]],
    ["workers gone and nobody returned", [bg, bg]],
  ])) assert.deepEqual(wakeNames(agents, { prompt }), want, prompt);
});

test("what came back is listed once each: names with ×N, then background commands counted", () => {
  const p = (...names) => names.map((n) => ({ prompt: `worker ${n} returned` }));
  for (const [turns, want] of rows([
    [p("Fix it"), ["Fix it"]],
    [p("Fix it", "Fix it", "Check the parser"), ["Fix it ×2", "Check the parser"]],
    [p("bv498"), ["1 background command"]],
    [p("Fix it", "bv498", "gone", "Fix it"), ["Fix it ×2", "2 background commands"]],
    [[{ prompt: "workers Fix it and bv498 returned" }, ...p("Fix it")], ["Fix it ×2", "1 background command"]],
    [[], []],
  ])) assert.deepEqual(cameBack(agents, turns), want);
});

test("the snapshot is the turns from seen_at_selection, with the earlier ones before; 0 is Recent, the last 5", () => {
  for (const [count, seen, shown, earlier, recent] of rows([
    [10, 7, [7, 8, 9], [0, 1, 2, 3, 4, 5, 6], false],
    [10, 10, [], [0, 1, 2, 3, 4, 5, 6, 7, 8, 9], false],
    [10, 0, [5, 6, 7, 8, 9], [0, 1, 2, 3, 4], true],
    [3, 0, [0, 1, 2], [], true],
    [0, 0, [], [], true],
  ])) assert.deepEqual(snapshotOf(count, seen), { shown, earlier, recent }, `${count} ${seen}`);
});

test("the earlier count is in groups: its wake-ups fold", () => {
  const turns = [{}, wake("a"), wake("b"), {}, wake("c"), {}, {}];
  const { earlier } = snapshotOf(turns.length, 5);
  assert.equal(groupsOf(turns, earlier).length, 2);
});

const file = (path) => ({ root: "/w", path, from: null, added: 1, removed: 0, agent: null });
const turn = (n, paths, fields = {}) => ({ started_at: NOW - (20 - n) * 60_000, ended_at: NOW - (20 - n) * 60_000 + 1000, prompt: `p${n}`, id: `t${n}`, message: null, checks: [], listed: [], files: paths ? { files: paths.map(file), merged: 0 } : null, ...fields });
// The map's placement by folder, cut at 7 days, as `turnLit` does.
const lit = (t) => (t.ended_at ?? t.started_at) + 7 * DAY < NOW ? [] : [...new Set((t.files?.files ?? []).map((f) => f.path.split("/")[0]))];

test("part rows: changed since the read point first, then the latest change; ◆ only when new since, ● otherwise", () => {
  const turns = [turn(0, ["core/a.rs"]), turn(1, ["ui/x.ts"]), turn(2, ["core/b.rs"]), turn(3, ["docs/d.md"]), turn(4, ["server/s.rs"])];
  const { rows: shown, more } = partRows(turns, 3, lit, []);
  assert.deepEqual(shown.map((r) => [r.part, r.mark, r.recent]), [["server", "◆", true], ["docs", "◆", true], ["core", "●", false]]);
  assert.equal(more, 1);
  // Without a read point nothing is ◆ or recent, and the latest change leads.
  const bare = partRows(turns, 0, lit, []);
  assert.deepEqual(bare.rows.map((r) => [r.part, r.mark, r.recent]), [["server", "●", false], ["docs", "●", false], ["core", "●", false]]);
  // A part older than 7 days is not placed, so it has no row.
  const old = turn(9, ["old/z"], { started_at: NOW - 9 * DAY, ended_at: NOW - 9 * DAY });
  assert.equal(partRows([old], 0, lit, []).rows.length, 0);
});

test("a part's line is its behaviour line, stale once a later turn changed the part, else N files changed: a, b, …", () => {
  const turns = [turn(0, ["core/a.rs", "core/sub/b.rs", "core/c.rs"]), turn(1, ["ui/x.ts"]), turn(2, ["ui/x.ts"])];
  const lines = [{ part: "ui", line: "**Draws** the `row`.", turn: 2 }, { part: "core", line: "Keeps each line.", turn: 0 }];
  const by = (rows) => Object.fromEntries(rows.map((r) => [r.part, r]));
  const fresh = by(partRows(turns, 0, lit, lines).rows);
  assert.deepEqual([fresh.ui.line, fresh.ui.made, fresh.ui.stale], ["Draws the row.", false, false]);
  assert.deepEqual([fresh.core.line, fresh.core.made, fresh.core.stale], ["Keeps each line.", false, false]);
  // A later turn changes core: its line is stale until the next Your turn writes a fresh one; ui's stays fresh.
  const later = by(partRows([...turns, turn(3, ["core/a.rs"])], 0, lit, lines).rows);
  assert.deepEqual([later.core.line, later.core.made, later.core.stale], ["Keeps each line.", false, true]);
  assert.equal(later.ui.stale, false);
  // With none, the files' fallback, in italics.
  const none = by(partRows(turns, 0, lit, []).rows);
  assert.deepEqual([none.core.line, none.core.made, none.core.stale], ["3 files changed: a.rs, b.rs, …", true, false]);
  assert.deepEqual(none.core.files, ["core/a.rs", "core/sub/b.rs", "core/c.rs"]);
  assert.equal(partRows([turn(0, ["core/a.rs"])], 0, lit, []).rows[0].line, "1 file changed: a.rs");
});

test("a part's [why?] anchor covers its turns from the first to the last that changed it; a later change moves `to`", () => {
  const turns = [turn(0, ["core/a.rs"]), turn(1, ["ui/x.ts"]), turn(2, ["core/b.rs", "ui/y.ts"])];
  const anchors = (all) => Object.fromEntries(partRows(all, 0, lit, []).rows.map((r) => [r.part, partAnchor(r)]));
  const before = anchors(turns);
  assert.deepEqual(before, { core: { kind: "part", part: "core", from: 0, to: 2 }, ui: { kind: "part", part: "ui", from: 1, to: 2 } });
  const after = anchors([...turns, turn(3, ["core/a.rs"])]);
  assert.deepEqual(after.core, { kind: "part", part: "core", from: 0, to: 3 });
  assert.deepEqual(after.ui, before.ui, "a part the later turn left alone keeps its anchor");
});

test("turns lit together are dated by the last: a running last turn lights them however long ago the first started", () => {
  const at = (n, started, ended) => turn(n, [`core/${n}.rs`], { started_at: NOW - started, ended_at: ended === null ? null : NOW - ended });
  const parts = (turns) => lit(litOf(turns));
  for (const [name, turns, want] of rows([
    ["the first ended 10 days ago, the last runs", [at(0, 10 * DAY, 10 * DAY), at(1, 60_000, null)], ["core"]],
    ["the first started 8 days ago and ended 6 days ago, the last runs", [at(0, 8 * DAY, 6 * DAY), at(1, 60_000, null)], ["core"]],
    ["the last ended within the cut", [at(0, 10 * DAY, 10 * DAY), at(1, 60_000, 1000)], ["core"]],
    ["all past the cut", [at(0, 10 * DAY, 10 * DAY), at(1, 9 * DAY, 9 * DAY)], []],
  ])) assert.deepEqual(parts(turns), want, name);
});

test("replay's steps: the shown groups whose last turn ended and that changed parts, oldest first, each lighting its whole group; none under 2 or on a first open", () => {
  const open = (t) => ({ ...t, ended_at: null });
  const wakeOf = (n, paths) => turn(n, paths, { wake_up: true, prompt: "worker bv498 returned" });
  const turns = [turn(0, ["core/a.rs"]), turn(1, null), wakeOf(2, ["ui/x.ts"]), turn(3, ["docs/d.md"]), turn(4, null), turn(5, ["core/b.rs"]), wakeOf(6, null), open(turn(7, ["server/s.rs"]))];
  const leads = (shown, all = turns, recent = false) => replaySteps(all, { shown, recent }, lit).map((step) => [step.lead, step.lit.files.files.map((f) => f.path)]);
  for (const [name, shown, want] of rows([
    // 1 changed no files itself, but its wake-up 2 did: the group plays its whole set. 4 changed none; 7 hasn't ended.
    ["the shown groups with parts, oldest first", [0, 1, 2, 3, 4, 5, 6, 7], [[0, ["core/a.rs"]], [1, ["ui/x.ts"]], [3, ["docs/d.md"]], [5, ["core/b.rs"]]]],
    ["only the shown ones", [3, 4, 5, 6, 7], [[3, ["docs/d.md"]], [5, ["core/b.rs"]]]],
    ["one playable step is no replay", [4, 5, 6, 7], []],
    ["none", [], []],
  ])) assert.deepEqual(leads(shown), want, name);
  // A first open ("Recent", no read point) has nothing unseen to replay.
  assert.deepEqual(leads([0, 1, 2, 3, 4, 5, 6, 7], turns, true), [], "first open");
  // A group whose wake-up still runs has not ended.
  assert.deepEqual(leads([3, 4, 5, 6], [...turns.slice(0, 6), open(wakeOf(6, null))]), [], "5's wake-up runs");
  // A turn past the 7-day cut lights no part, so it is no step.
  const old = (t) => ({ ...t, started_at: NOW - 8 * DAY, ended_at: NOW - 8 * DAY });
  assert.deepEqual(leads([0, 3, 5], [old(turns[0]), ...turns.slice(1)]), [[3, ["docs/d.md"]], [5, ["core/b.rs"]]]);
});

test("the row line: headline, a wake-up's came back, Changed parts, then the prompt, the last made", () => {
  const base = { headline: null, prompt: "Fix\nmore", wake: false, back: [], parts: [], files: 0 };
  for (const [given, want] of rows([
    [{ ...base, headline: "**Fixed** the `parser`." , parts: ["core"], files: 2 }, { words: "Fixed the parser.", made: false }],
    [{ ...base, wake: true, back: ["Fix it ×2", "1 background command"] }, { words: "Fix it ×2, 1 background command came back", made: true }],
    [{ ...base, wake: true, back: ["Fix it"], parts: ["core", "ui"], files: 3 }, { words: "Fix it came back · changed core, ui", made: true }],
    [{ ...base, parts: ["core", "ui"], files: 3 }, { words: "Changed core, ui · 3 files", made: true }],
    [{ ...base, parts: ["core"], files: 1 }, { words: "Changed core · 1 file", made: true }],
    [base, { words: "You: “Fix”", made: true }],
    [{ ...base, prompt: "" }, { words: "No changes", made: true }],
  ])) assert.deepEqual(rowLine(given), want, JSON.stringify(given));
});

// ---- The panel on the page (ticket #1023): drawn through the story's own redraw (`showView`) on the tests' small DOM (`dom.mjs`), the
// server played by `replies`, as `rounds.test.mjs` does.
import { connect, fakeDocument, Live } from "./dom.mjs";
import { createRequire } from "node:module";

// The story counts its times once a second from load: held still, so the run ends.
mock.timers.enable({ apis: ["setInterval"] });
const page = new Map();
const byId = (id) => page.get(id) ?? page.set(id, connect(document.createElement("div"))).get(id);
globalThis.document = fakeDocument(
  { getElementById: byId, body: { dataset: { panel: "story" }, classList: { contains: () => true, add() {}, remove() {}, toggle() {} } }, visibilityState: "visible", addEventListener() {} },
  Live,
);
globalThis.marked = createRequire(import.meta.url)("marked");
/** @type {Record<string, (args: any) => unknown>} */
const replies = {};
// The window's listeners by event, so a test can count replay's key handler and press keys through it.
/** @type {Record<string, Function[]>} */
const on = {};
globalThis.window = /** @type {any} */ ({
  addEventListener(type, run) {
    on[type] = [...(on[type] ?? []), run];
  },
  removeEventListener(type, run) {
    on[type] = (on[type] ?? []).filter((one) => one !== run);
  },
  dispatchEvent() {},
  __TAURI__: {
    core: { invoke: (command, args) => Promise.resolve(replies[command]?.(args) ?? null) },
    event: { listen: () => Promise.resolve(() => {}) },
  },
});
const { showCards, showView, startStory } = await import("../../dist/story.js");
const { startWatching } = await import("../../dist/answer.js");
const { startPlanView } = await import("../../dist/plan-view.js");
const { setSelection, studio } = await import("../../dist/state.js");
startStory(() => {});
startWatching(() => showView(studio.selection));
startPlanView({ mapOf: () => null });
const later = () => new Promise((done) => setImmediate(done));

/** @returns {any} */
const sessionOf = (fields = {}) => ({
  id: "p1", capabilities: { agent: "claude", asks: true, replies: true, turn_trees: true, permission_mode: true }, model: null, cwd: "/w/p", folder_name: "p",
  project: "/w/p", name: "Panel", prompt_name: null, resume_id: "p1", permission_mode: null, cleared: [],
  landed: false, last_step: null, started_at: NOW - 3600e3, last_event_at: NOW, turn_span: null, step_span: null, state: "your_turn",
  agents: [], asker: null, prompts: [], turns: [turn(1, null), turn(2, null), turn(3, null), turn(4, null)], questions: [], blocked_commands: [], returned: null,
  transcript: { intention: null, steps_ago: 0, unavailable: null, responses: ["Done."], effort: null, context: null },
  identity: { issue: null, pr: null, name: "p" }, work: { kind: null, phases: [], agent_ms: 0, estimate: { range: null, depends_on_you: false } },
  seen: 2, seen_at_selection: 2, since_looked: { turns: 0 }, terminal: null, stopped_waiting: [],
  ...fields,
});
const draw = async (session, rounds = []) => {
  replies.rounds = () => rounds;
  const selected = { session, agent: null };
  setSelection(selected);
  showView(selected);
  await later();
  await later();
};
const panel = () => byId("context-slot").querySelector(".session-panel");
const lead = () => panel()?.querySelector(".since-lead")?.text ?? null;
const since = () => panel().querySelector(".since-turns").querySelectorAll(".since-line").map((line) => line.querySelector(".since-n").text);

test("the snapshot's base is kept for the panel's life: a redraw with a new turn and a moved read point adds the turn at the top; Mark unseen moves it", async () => {
  const session = sessionOf();
  await draw(session);
  assert.equal(lead(), "Since you looked · 2");
  assert.deepEqual(since(), ["4", "3"]);
  // The read point moves (`see_session`, which leaves `seen_at_selection`) and a new turn comes: the base stays, the new turn is added at the top.
  await draw({ ...session, seen: 5, turns: [...session.turns, turn(5, null)] });
  assert.equal(lead(), "Since you looked · 3");
  assert.deepEqual(since(), ["5", "4", "3"]);
  // Daniel leaves and comes back: the base is the selection's again.
  await draw(sessionOf({ id: "p2", resume_id: "p2" }));
  const back = { ...session, seen: 5, seen_at_selection: 5, turns: [...session.turns, turn(5, null)] };
  await draw(back);
  assert.equal(lead(), "Since you looked · 0");
  // Daniel marks it unseen, which moves `seen_at_selection` to its last turn: the base moves with it at once, and the read point moving
  // again after leaves it there.
  await draw({ ...back, seen: 4, seen_at_selection: 4 });
  assert.equal(lead(), "Since you looked · 1");
  assert.deepEqual(since(), ["5"]);
  await draw({ ...back, seen: 5, seen_at_selection: 4 });
  assert.equal(lead(), "Since you looked · 1");
});

test("Needs you's ↑ opens the round, as the dock's row does", async () => {
  const memory = { label: "Q1", question: "Memory or disk?", recommendation: null, recommended: null, terminal: false, dropped: 0, options: [] };
  const round = { session_id: "n1", turn: "t4", status: "open", questions: [memory, { ...memory, label: "Q2" }], accept_all: true, answer: null, copied: null, copied_form: null, added_at: NOW - 60e3 };
  // Context mode is held while the session comes to need Daniel.
  await draw(sessionOf({ id: "n1", resume_id: "n1", state: "running" }));
  setSelection({ session: sessionOf({ id: "n1", resume_id: "n1", state: "needs_you" }), agent: null });
  // The round's turn ends: the store tells the page, which asks for the rounds again.
  replies.rounds = () => [round];
  showCards({ brief: null, goal: null, answers: [], open: [], design: [], decisions: [], risk_notes: [], decision_notes: [] });
  await later();
  await later();
  const state = panel()?.querySelector(".card-state");
  assert.equal(state?.text, "Needs you · 2 questions ↑");
  assert.equal(byId("plan-view").hidden, true, "the round waits");
  state.querySelector(".card-up").click();
  assert.equal(byId("plan-view").hidden, false, "↑ opens the planning view");
  assert.equal(byId("round-full").open, true, "full size, as the dock's row opens it");
  byId("round-full").close();
});

test("[why?] asks once per anchor and keeps its answer in page memory; a later turn's anchor asks afresh, never showing the old answer", async () => {
  const { whyAnswer } = await import("../../dist/ask.js");
  /** @type {any[]} */
  const asked = [];
  let answer = (/** @type {number} */ to) => `It went in at turn ${to}.`;
  replies.ask_anchor = ({ anchor, question }) => {
    asked.push([anchor.to, question]);
    return answer(anchor.to);
  };
  const part = (/** @type {number} */ to) => partAnchor({ part: "core", from: 0, to });
  const said = (node) => node.querySelector(".why-answer").text;
  const first = whyAnswer("p1", part(2), "Core");
  await later();
  assert.match(said(first), /It went in at turn 2\./);
  assert.deepEqual(asked, [[2, "Why did the session go into this part?"]]);
  // Closed and opened again: the same answer, with no second call.
  const again = whyAnswer("p1", part(2), "Core");
  await later();
  assert.match(said(again), /It went in at turn 2\./);
  assert.equal(asked.length, 1);
  // A later turn changed the part: a new key, a fresh ask, and the old answer is not shown while it waits.
  let reply = () => {};
  replies.ask_anchor = ({ anchor }) => {
    asked.push([anchor.to]);
    return new Promise((done) => {
      reply = () => done(answer(anchor.to));
    });
  };
  const fresh = whyAnswer("p1", part(3), "Core");
  await later();
  assert.equal(asked.length, 2);
  assert.doesNotMatch(said(fresh), /turn 2/);
  reply();
  await later();
  assert.match(said(fresh), /It went in at turn 3\./);
  // A failed ask says why, with a retry that asks again.
  replies.ask_anchor = () => Promise.reject(new Error("the writer is off"));
  const failed = whyAnswer("p1", part(4), "Core");
  await later();
  assert.match(said(failed), /No answer: the writer is off/);
  answer = () => "Now it answers.";
  replies.ask_anchor = () => answer(4);
  /** @type {any} */ (failed.querySelector(".why-retry")).click();
  await later();
  assert.match(said(failed), /Now it answers\./);
});

test("a part row's [why?] after a later turn changed the part asks with the new anchor, as the rail's patch keeps the row", async () => {
  const { forgetPanel, panelElement } = await import("../../dist/session-panel.js");
  const { patch } = await import("../../dist/dom.js");
  /** @type {number[]} */
  const asked = [];
  replies.ask_anchor = ({ anchor }) => {
    asked.push(anchor.to);
    return `It went in at turn ${anchor.to}.`;
  };
  forgetPanel();
  const box = connect(document.createElement("div"));
  let session = sessionOf({ id: "w1", resume_id: "w1", seen: 1, seen_at_selection: 1, turns: [turn(0, ["core/a.rs"])] });
  const input = () => ({
    session, read: () => ({ headline: null, body: [] }), purpose: "Why", opened: [], up: { questions: null, open() {} }, lit, name: (part) => part,
    lights() {}, reveal() {}, hold() {}, select() {}, foot: [], turn: null, flash: null, redraw, now: NOW,
  });
  const redraw = () => patch(box, [panelElement(input())]);
  const part = () => box.querySelector(".card-part");
  redraw();
  part().click();
  await later();
  // A later turn changes the same file: the row keeps its files, and a close and an open ask afresh, with nothing said to be earlier.
  session = { ...session, turns: [...session.turns, turn(1, ["core/a.rs"])] };
  redraw();
  part().click();
  part().click();
  await later();
  assert.deepEqual(asked, [0, 1]);
  assert.equal(box.querySelector(".why-earlier"), null);
  delete replies.ask_anchor;
  forgetPanel();
});

// ---- ▶ replay (ticket #1026): the panel drawn on its own, its map calls recorded: `hold` is the step's light, `reveal` its pan.
const { forgetPanel, panelElement } = await import("../../dist/session-panel.js");
const { hintOf } = await import("../../dist/dom.js");
const { mapEscape, registerLayer } = await import("../../dist/map.js");
const keys = () => (on.keydown ?? []).length;
const press = (key, target = {}) => {
  const event = { key, target, defaultPrevented: false, altKey: false, ctrlKey: false, metaKey: false, shiftKey: false, preventDefault() {
    event.defaultPrevented = true;
  } };
  for (const run of [...(on.keydown ?? [])]) run(event);
};
// Turns 3 to 7 since the read point: 3, 5, 6 and 7 changed parts, 4 none.
const played = () => sessionOf({ id: "y1", resume_id: "y1", seen: 2, seen_at_selection: 2, turns: [turn(0, ["core/a.rs"]), turn(1, ["ui/x.ts"]), turn(2, ["core/b.rs"]), turn(3, null), turn(4, ["ui/y.ts"]), turn(5, ["docs/d.md"]), turn(6, ["server/s.rs"])] });
const player = (first) => {
  const out = { node: /** @type {any} */ (null), held: /** @type {any[]} */ ([]), revealed: /** @type {any[]} */ ([]), session: first };
  const input = () => ({
    session: out.session, read: () => ({ headline: null, body: [] }), purpose: "Play", opened: [], up: { questions: null, open() {} }, lit, name: (part) => part,
    lights() {}, reveal: (l) => out.revealed.push(l.files.files.map((f) => f.path)), hold: (l) => out.held.push(l?.files.files.map((f) => f.path) ?? null),
    select() {}, foot: [], turn: null, flash: null, redraw: () => {
      out.node = panelElement(input());
    }, now: NOW,
  });
  out.draw = (session = out.session) => {
    out.session = session;
    out.node = panelElement(input());
  };
  out.draw();
  out.button = (name) => out.node.querySelector(`.${name}`);
  out.at = () => out.node.querySelector(".replay-n")?.text ?? null;
  out.row = () => out.node.querySelectorAll(".since-turn.replayed").map((row) => row.dataset.turn);
  return out;
};

test("▶ replay steps the map through the since rows that changed parts, oldest first; a new turn leaves the steps; the last step sends see_session, Stop doesn't", async () => {
  /** @type {string[]} */
  const seen = [];
  replies.see_session = ({ id }) => void seen.push(id);
  forgetPanel();
  // Under 2 steps there is no ▶: the session with only turn 7 since.
  assert.equal(player(sessionOf({ id: "y0", resume_id: "y0", seen: 6, seen_at_selection: 6, turns: played().turns })).button("since-replay"), null, "one step, no ▶");
  forgetPanel();
  // On a session's first open (no read point) nothing is unseen, so there is nothing to replay (#1019, D2).
  assert.equal(player({ ...played(), seen: 0, seen_at_selection: 0 }).button("since-replay"), null, "first open, no ▶");
  forgetPanel();
  const p = player(played());
  assert.equal(p.at(), null);
  assert.ok(p.button("since-replay"), "four steps show ▶");
  // ▶ replay (#1019, D1), named for what it does: what Daniel missed, said in its words, its hint and its controls.
  assert.equal(p.button("since-replay").text, "▶ replay");
  assert.equal(/** @type {any} */ (hintOf(p.button("since-replay")))?.text, "Replay what you missed on the map: 4 turns, oldest first; ← → step, Esc stops");
  p.button("since-replay").click();
  assert.equal(p.at(), "1/4");
  assert.deepEqual([p.node.querySelector(".since-replayer").getAttribute("aria-label"), p.button("replay-stop").getAttribute("aria-label")], ["Replay", "Stop replaying (Esc)"]);
  assert.deepEqual(p.row(), ["2"], "the oldest playable row is highlighted");
  assert.deepEqual(p.node.querySelector(".since-turns").querySelectorAll(".since-n").map((n) => n.text), ["7", "6", "5", "4", "3"], "the list keeps its newest-first order");
  assert.deepEqual([p.held.at(-1), p.revealed.at(-1)], [["core/b.rs"], ["core/b.rs"]], "the step lights and reveals its files");
  // A new turn with parts arrives: the steps stay the four of the press.
  p.draw({ ...p.session, turns: [...p.session.turns, turn(7, ["hook/h.rs"])] });
  p.button("replay-next").click();
  assert.deepEqual([p.at(), p.row()], ["2/4", ["4"]]);
  p.button("replay-next").click();
  assert.deepEqual(seen, [], "not yet at the last step");
  p.button("replay-next").click();
  assert.deepEqual([p.at(), p.row(), p.held.at(-1)], ["4/4", ["6"], ["server/s.rs"]]);
  await later();
  assert.deepEqual(seen, ["y1"], "the last step is read");
  p.button("replay-next").click();
  assert.equal(p.at(), "4/4", "› at the last step does nothing");
  p.button("replay-back").click();
  p.button("replay-next").click();
  await later();
  assert.deepEqual(seen, ["y1"], "sent once a replay");
  p.button("replay-stop").click();
  assert.deepEqual([p.at(), p.row(), p.held.at(-1)], [null, [], null], "Stop clears the step's light");
  // Stop before the last step leaves the read point.
  p.button("since-replay").click();
  p.button("replay-next").click();
  p.button("replay-stop").click();
  await later();
  assert.deepEqual(seen, ["y1"], "Stop sends nothing");
  delete replies.see_session;
});

// The left panel (`panel.ts`) on the tests' page, its `.rail` found by id; says its `showPanel`.
const leftPanel = async () => {
  const { showPanel, startPanel } = await import("../../dist/panel.js");
  document.querySelector = /** @type {any} */ ((selector) => byId(selector));
  globalThis.requestAnimationFrame = /** @type {any} */ (() => 0);
  startPanel({ history() {}, diff() {}, log: async () => {}, pr() {}, deselect() {} });
  return showPanel;
};

test("← → step only while replay is on and its key handler outlives redraws; Esc stops replay before it closes the panel, and leaving the session or its panel unbinds the keys", async () => {
  forgetPanel();
  const before = keys();
  const p = player(played());
  press("ArrowRight");
  assert.equal(p.at(), null, "→ does nothing while replay is off");
  assert.equal(keys(), before, "nothing binds the arrows while replay is off");
  assert.ok(p.button("since-replay"), "four steps show ▶");
  p.button("since-replay").click();
  p.draw();
  p.draw();
  assert.equal(keys(), before + 1, "one handler across redraws");
  press("ArrowRight");
  press("ArrowRight");
  press("ArrowLeft");
  assert.equal(p.at(), "2/4");
  press("ArrowRight", { matches: (selector) => selector.includes("input") });
  assert.equal(p.at(), "2/4", "an arrow in a text field is the field's");
  // Esc peels replay first and leaves the panel open; a second Esc closes the panel.
  let panelOpen = true;
  registerLayer("panel", { open: () => panelOpen, close: () => {
    panelOpen = false;
  } });
  mapEscape();
  assert.deepEqual([p.at(), panelOpen, keys()], [null, true, before], "Esc stops replay, unbinding the keys");
  press("ArrowRight");
  assert.equal(p.at(), null);
  mapEscape();
  assert.equal(panelOpen, false, "a second Esc closes the panel");
  // Leaving the session ends replay and its keys.
  p.button("since-replay").click();
  assert.equal(keys(), before + 1);
  forgetPanel();
  assert.deepEqual([keys(), p.held.at(-1)], [before, null]);
  // The left panel turning away from the story (History, Settings, a diff, a log, a PR) or closing with `]` hides the panel: replay
  // stops with it, its keys and its light, and Esc has no hidden layer to peel.
  const lookUp = document.querySelector;
  const showPanel = await leftPanel();
  for (const [name, content] of rows([
    ["History", { kind: "history" }],
    ["a diff", { kind: "diff", session: "y1", turn: 3 }],
    ["closed with ]", null],
  ])) {
    showPanel({ kind: "story", session: "y1" });
    forgetPanel();
    const q = player(played());
    q.button("since-replay").click();
    showPanel(content, true);
    assert.deepEqual([keys(), q.held.at(-1), q.at()], [before, null, null], name);
  }
  document.querySelector = lookUp;
});

// Spec #1062, ticket #1068: the turn card leads the panel at Your turn and Idle, read-only, from the newest turn's summary.
const card = () => panel()?.querySelector(".turn-card") ?? null;
const items = (node, list) => node.querySelector(list)?.querySelectorAll("li").map((li) => li.text) ?? null;
const labels = (node) => node.querySelectorAll(".turn-card-label").map((label) => label.text);
const written = (fields) => ({ summary: { summary: "x", quiz: null, lines: [], ...fields } });
const pills = (node = card()) => node.querySelectorAll(".turn-pill");
const box = (node = card()) => node?.querySelector("textarea.turn-reply") ?? null;

test("the turn card: the Headline, the numbered lists, Not done lines, the reply's pills and box, and the Full reply fold; an empty next, an old summary and a turn with no summary", async () => {
  for (const [name, summary, want] of rows([
    ["both lists", written({ headline: "Filed #7.", next: ["Choose A or B", "Implement #7"], did: ["Filed #7", "Fixed the name"], prompts: [{ text: "Go with A", from: "agent", quote: "q" }, { text: "Implement #7 in a worktree", from: "suggested", quote: "" }, { text: "Go with B", from: "agent", quote: "q2" }], lines: [{ kind: "open", text: "Docs not updated" }, { kind: "reported", text: "It works" }] }),
      { line: "Filed #7.", labels: ["You next", "Agent did", "Reply"], next: ["Choose A or B", "Implement #7"], did: ["Filed #7", "Fixed the name"], notDone: "Not done: Docs not updated",
        // The agent's pills solid, the suggested one dashed with ✦, each hover naming who wrote it and holding the whole text.
        pills: [["Go with A", false, "Proposed in the agent's reply: Go with A"], ["Go with B", false, "Proposed in the agent's reply: Go with B"],
          ["✦ Implement #7 in a worktree", true, "Suggested by plotkeeper, not in the agent's reply: Implement #7 in a worktree"]] }],
    ["an empty next", written({ headline: "PR opened.", next: [], did: ["Opened the PR"], prompts: [] }),
      { line: "PR opened.", labels: ["You next", "Agent did", "Reply"], nothing: "Nothing waiting on you", next: null, did: ["Opened the PR"], notDone: null, pills: [] }],
    ["an old summary", { summary: { summary: "Old headline\nsome body", quiz: null } },
      { line: "Old headline", labels: ["Reply"], next: null, did: null, notDone: null, pills: [] }],
    ["no summary", null, { line: "Filed #7. Tell me more.", labels: ["Reply"], next: null, did: null, notDone: null, pills: [] }],
  ])) {
    replies.turn_summary = () => summary;
    const id = `tc${name.replace(/\W/g, "")}`;
    await draw(sessionOf({ id, resume_id: id, turns: [turn(1, null), turn(2, null, { id: `${id}-t`, message: "Filed #7. Tell me more." })], transcript: { ...sessionOf().transcript, responses: ["Filed #7. Tell me more.\n\nThe notes box is open."] } }));
    const node = card();
    assert.ok(node, name);
    assert.equal(node.querySelector(".turn-card-line").text, want.line, name);
    assert.deepEqual(labels(node), want.labels, name);
    assert.deepEqual(items(node, ".turn-card-next"), want.next, name);
    assert.equal(node.querySelector(".turn-card-nothing")?.text ?? undefined, want.nothing, name);
    assert.deepEqual(items(node, ".turn-card-did"), want.did, name);
    assert.equal(node.querySelector(".turn-card-open")?.text ?? null, want.notDone, name);
    assert.deepEqual(pills(node).map((pill) => [pill.text, pill.classList.contains("suggested"), hintOf(pill)?.textContent]), want.pills, name);
    assert.ok(box(node), `${name}: the reply box`);
    const fold = node.querySelector("details.fold");
    assert.equal(fold?.querySelector("summary").text, "Full reply", name);
    assert.ok(fold.querySelector("div.response"), `${name}: the fold holds the reply`);
    // The card leads: it is the panel's first child, above the session card.
    assert.equal(panel().childNodes[0], node, name);
  }
  delete replies.turn_summary;
});

test("the turn card comes at Your turn and Idle only: none while Running or in Decision mode, and it appears and leaves on the keyed patch", async () => {
  replies.turn_summary = () => written({ headline: "Filed #7.", next: [], did: [] });
  const base = sessionOf({ id: "tg", resume_id: "tg", turns: [turn(1, null), turn(2, null, { id: "tg-t" })] });
  await draw(base);
  const first = card();
  assert.ok(first, "Your turn");
  await draw({ ...base, state: "running" });
  assert.equal(card(), null, "Running");
  await draw({ ...base, state: "your_turn", last_event_at: base.last_event_at + 1 });
  assert.ok(card(), "Your turn again");
  await draw({ ...base, state: "idle" });
  assert.ok(card(), "Idle");
  await draw({ ...base, state: "needs_you", questions: [] });
  assert.equal(card(), null, "Decision mode");
  // The kept node is the same on a draw that changes nothing in the card.
  await draw(base);
  const kept = card();
  await draw({ ...base, last_event_at: base.last_event_at + 5 });
  assert.equal(card(), kept, "an unchanged card is the node it was");
  delete replies.turn_summary;
});

test("the turn card's content passes the summary's prompts through whole, and null where a summary has none; Not done lines are the open ones, plain", () => {
  const prompts = [{ text: "Go on", from: "agent", quote: "q" }];
  for (const [summary, said, want] of rows([
    [written({ next: ["a"], did: [], prompts }), { headline: "H.", body: [{ kind: "open", text: "`x` not done" }, { kind: "ask", text: "?" }] }, { headline: "H.", next: ["a"], did: [], notDone: ["x not done"], prompts }],
    [{ summary: { summary: "old", quiz: null } }, { headline: "old", body: [] }, { headline: "old", next: null, did: null, notDone: [], prompts: null }],
    // A Headline the guards marked keeps its "Agent says:", as the card's `did` items do (outside review of spec #1062).
    [written({ next: [], did: [] }), { headline: "Agent says: Fixed the `overlay`", body: [] }, { headline: "Agent says: Fixed the overlay", next: [], did: [], notDone: [], prompts: null }],
    [null, { headline: null, body: [] }, { headline: null, next: null, did: null, notDone: [], prompts: null }],
  ])) assert.deepEqual(turnCardOf(summary, said), want);
});

// Ticket #1069: the turn card's reply. A pill fills the box; Enter sends it past the guard, after `see_session`; where Send can't type, the
// box shows Copy & Jump or Copy reply and Enter only says why; the draft and its focus outlast the card being drawn anew.
/** @type {unknown[][]} */
const acts = [];
const clipboard = [];
/** @type {any} */ (globalThis.navigator).clipboard = { writeText: async (words) => void clipboard.push(words) };
const herdr = { bundle: null, program: null, herdr: "t7", app: "Herdr" };
const ghostty = { bundle: "com.mitchellh.ghostty", program: "ghostty", herdr: null, app: "Ghostty" };
const unknownTerminal = { bundle: null, program: "xterm", herdr: null, app: null };
/** @param {string} command @param {(args: any) => unknown} [reply] */
const record = (command, reply = () => null) => (replies[command] = (args) => {
  acts.push([command, args]);
  return reply(args);
});
const enter = (field, fields = {}) => {
  const event = { key: "Enter", shiftKey: false, isComposing: false, keyCode: 13, defaultPrevented: false, preventDefault() {
    event.defaultPrevented = true;
  }, ...fields };
  field.listeners.keydown(event);
  return event;
};
const type = (field, words) => {
  field.value = words;
  field.listeners.input?.();
};
const replyButtons = () => card().querySelector(".turn-reply-foot").querySelectorAll("button").map((b) => [b.text, b.classList.contains("primary"), b.getAttribute("aria-disabled") === "true"]);
const replyStatus = () => card().querySelector(".turn-reply-status")?.text ?? null;
const replySession = (id, terminal = herdr) => sessionOf({ id, resume_id: id, terminal, turns: [turn(1, null), turn(2, null, { id: `${id}-t` })] });

test("a pill puts its text in the box and focuses it, replacing what the box held", async () => {
  replies.turn_summary = () => written({ headline: "Filed #7.", next: [], did: [], prompts: [{ text: "Go with A", from: "agent", quote: "q" }, { text: "Implement #7", from: "suggested", quote: "" }] });
  await draw(replySession("rp", ghostty));
  type(box(), "half a thought");
  pills()[1].click();
  assert.equal(box().value, "Implement #7");
  assert.equal(document.activeElement, box(), "the box has the focus");
  pills()[0].click();
  assert.equal(box().value, "Go with A");
  delete replies.turn_summary;
});

test("Enter sends the box's text after see_session and empties the box; Shift+Enter and an input method's Enter send nothing; a failed send keeps the text and says why", async () => {
  replies.turn_summary = () => written({ headline: "Filed #7.", next: [], did: [], prompts: [] });
  replies.send_guard = () => ({ passes: true, reason: null });
  for (const [name, keys, send, want] of rows([
    ["Enter", {}, () => null, { acts: ["see_session", "send"], value: "", status: "Sent", prevented: true }],
    ["Shift+Enter", { shiftKey: true }, () => null, { acts: [], value: "Go with A", status: "Enter sends · Shift+Enter new line", prevented: false }],
    ["an input method's Enter", { isComposing: true }, () => null, { acts: [], value: "Go with A", status: "Enter sends · Shift+Enter new line", prevented: true }],
    ["Safari's input method Enter", { keyCode: 229 }, () => null, { acts: [], value: "Go with A", status: "Enter sends · Shift+Enter new line", prevented: true }],
    ["a failed send", {}, () => Promise.reject(new Error("The agent is busy")), { acts: ["see_session", "send"], value: "Go with A", status: "Not sent: The agent is busy", prevented: true }],
  ])) {
    const id = `rs${name.replace(/\W/g, "")}`;
    await draw(replySession(id));
    assert.deepEqual(replyButtons(), [["Copy & Jump", false, false], ["Send in Herdr", true, false]], `${name}: Send past the guard`);
    acts.length = 0;
    record("see_session");
    record("send", send);
    type(box(), "Go with A");
    const event = enter(box(), keys);
    await later();
    await later();
    assert.deepEqual(acts.map(([command]) => command), want.acts, name);
    if (want.acts.length) assert.deepEqual(acts, [["see_session", { id }], ["send", { session: id, text: "Go with A" }]], name);
    assert.equal(event.defaultPrevented, want.prevented, `${name}: Shift+Enter adds its line`);
    assert.equal(box().value, want.value, name);
    assert.equal(replyStatus(), want.status, name);
  }
  delete replies.send;
  delete replies.see_session;
  delete replies.send_guard;
  delete replies.turn_summary;
});

test("where Send can't type, the box shows Copy & Jump or Copy reply with the reason; Enter only says why, sending, copying and jumping nothing; the copy copies the box", async () => {
  replies.turn_summary = () => written({ headline: "Filed #7.", next: [], did: [], prompts: [] });
  replies.send_guard = () => ({ passes: false, reason: "The agent is busy" });
  for (const [name, terminal, want] of rows([
    ["the guard refuses", herdr, { buttons: [["Copy & Jump", true, false], ["Send in Herdr", false, true]], status: "Send is off: The agent is busy", enter: "Not sent: The agent is busy; use Copy & Jump", jumps: true }],
    ["a terminal the Jump knows", ghostty, { buttons: [["Copy & Jump", true, false]], status: "Send is off: This session doesn't run in Herdr.app", enter: "Not sent: This session doesn't run in Herdr.app; use Copy & Jump", jumps: true }],
    ["a terminal it doesn't", unknownTerminal, { buttons: [["Copy reply", true, false]], status: "No jump: plotkeeper doesn't know this session's terminal", enter: "Not sent: This session doesn't run in Herdr.app; use Copy reply", jumps: false }],
  ])) {
    const id = `ro${name.replace(/\W/g, "")}`;
    await draw(replySession(id, terminal));
    assert.deepEqual(replyButtons(), want.buttons, name);
    assert.equal(replyStatus(), want.status, name);
    acts.length = 0;
    clipboard.length = 0;
    for (const command of ["see_session", "send", "jump"]) record(command);
    type(box(), "Go with A");
    enter(box());
    await later();
    assert.deepEqual([acts, clipboard], [[], []], `${name}: Enter sends, copies and jumps nothing`);
    assert.equal(replyStatus(), want.enter, name);
    card().querySelector(".turn-reply-foot").querySelector("button").click();
    await later();
    assert.deepEqual(clipboard, ["Go with A"], `${name}: the box's text is copied`);
    assert.deepEqual(acts, want.jumps ? [["jump", { session: id }]] : [], name);
    assert.equal(box().value, "Go with A", `${name}: the copy keeps the box`);
  }
  for (const command of ["see_session", "send", "jump", "send_guard", "turn_summary"]) delete replies[command];
});

test("a turn's guard answer that lands after the next turn ended is dropped: the newer turn's answer stands", async () => {
  replies.turn_summary = () => written({ headline: "Filed #7.", next: [], did: [], prompts: [] });
  /** @type {((guard: unknown) => void)[]} */
  const answers = [];
  replies.send_guard = () => new Promise((done) => void answers.push(done));
  const session = replySession("rg");
  await draw(session);
  await draw({ ...session, turns: [...session.turns, turn(3, null, { id: "rg-t3" })] });
  assert.equal(answers.length, 2, "the guard is asked again for the new turn");
  answers[1]({ passes: false, reason: "The agent is busy" });
  await later();
  answers[0]({ passes: true, reason: null });
  await later();
  await later();
  assert.equal(replyStatus(), "Send is off: The agent is busy");
  delete replies.send_guard;
  delete replies.turn_summary;
});

test("the draft and its focus outlast the card drawn anew as its summary arrives", async () => {
  let arrive = () => {};
  replies.turn_summary = () => new Promise((done) => {
    arrive = () => done(written({ headline: "Filed #7.", next: ["Choose A or B"], did: [], prompts: [{ text: "Go with A", from: "agent", quote: "q" }] }));
  });
  await draw(replySession("rd", ghostty));
  const before = card();
  const field = box();
  assert.equal(pills().length, 0, "no pills before the summary");
  type(field, "Half written");
  field.focus();
  arrive();
  await later();
  await later();
  assert.notEqual(card(), before, "the card is drawn anew");
  assert.equal(pills().length, 1, "the pills came with the summary");
  assert.equal(box(), field, "the same box");
  assert.equal(box().value, "Half written");
  assert.equal(document.activeElement, field, "the box keeps the focus");
  delete replies.turn_summary;
});
