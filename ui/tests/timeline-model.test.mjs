// Timeline mode's rules (spec #1085, tickets #1087 and #1088): the entry turn, the cleaned reply, the turn marks, the strip, and a turn's steps:
// their grouping by map part, their counts, their command labels and their marks.
// Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { callCount, callsOf, cleanReply, commandLabel, entryTurn, ledgerAsk, stepMarks, stepsCount, stepsOf, gapLabel, pushed, relPath, stripOf, turnMarks, turnTitle } from "../../dist/timeline-model.js";

/** @param {any[][]} table */
const rows = (table) => table;

test("entering starts at the asked turn when the session has it, else the first unseen turn, else the latest; a session with no turn has none", () => {
  // Turn i's id is `t<i>`; the last one is still running, with no id yet.
  const turnsOf = (count) => Array.from({ length: count }, (_, i) => ({ id: i === count - 1 && count > 1 ? null : `t${i}` }));
  for (const [name, count, seen, want, at = null] of rows([
    ["3 of 9 seen: the 4th", 9, 3, 3],
    ["none seen: the first", 9, 0, 0],
    ["all seen: the latest", 9, 9, 8],
    ["a read point past the turns (cleared): the latest", 4, 6, 3],
    ["one turn, unseen", 1, 0, 0],
    ["no turns", 0, 0, null],
    ["an Open turn: that turn, before the first unseen", 9, 3, 1, "t1"],
    ["an Open turn: that turn, past the first unseen", 9, 3, 6, "t6"],
    ["an Open turn at a turn the session no longer has: the first unseen", 9, 3, 3, "t42"],
    ["an Open turn with no turns", 0, 0, null, "t0"],
  ])) assert.equal(entryTurn(turnsOf(count), seen, at), want, name);
});

test("the reply as prose: rule lines and lone ellipses go, runs of blank lines fold to one, the ends are trimmed", () => {
  for (const [name, said, want] of rows([
    ["plain prose stays", "Fixed the loop.\nAll 12 pass.", "Fixed the loop.\nAll 12 pass."],
    ["rules of dashes, stars and underscores", "One.\n\n---\n\nTwo.\n***\n___\n- - -\nThree.", "One.\n\nTwo.\nThree."],
    ["lone ellipses, either kind, with spaces", "One.\n\n…\n\n  ...  \nTwo.", "One.\n\nTwo."],
    ["an ellipsis inside a line stays", "Then … it worked...", "Then … it worked..."],
    ["a list's dash stays", "- one\n- two", "- one\n- two"],
    ["blank runs fold", "\n\nOne.\n\n\n\nTwo.\n\n", "One.\n\nTwo."],
    ["nothing left", "---\n…", ""],
  ])) assert.equal(cleanReply(said), want, name);
});

const where = { cwd: "/w/repo/sub", project: "/w/repo" };
/** @returns {any} */
const call = (n, fields = {}) => ({ call: `c${n}`, tool: "Edit", kind: "Edit", file: null, command: null, turn: 0, agent: null, at: 1000 + n, duration_ms: 10, failed: false, ...fields });

test("a call's file as the map places it: relative to a worktree's root, else the project (a session folder inside it too), else the session's folder; else none", () => {
  for (const [name, file, want, at = where] of rows([
    ["in a worktree", "/w/repo/.claude/worktrees/issue-9/core/lib.rs", "core/lib.rs"],
    ["in the session's folder, inside the project: relative to the project", "/w/repo/sub/x.ts", "sub/x.ts"],
    ["the agent cd'd into a part's folder: still relative to the project", "/w/repo/ui/map.ts", "ui/map.ts", { cwd: "/w/repo/ui", project: "/w/repo" }],
    ["in a worktree, the agent cd'd inside it: relative to the worktree", "/w/repo/.claude/worktrees/issue-9/ui/map.ts", "ui/map.ts", { cwd: "/w/repo/.claude/worktrees/issue-9/ui", project: "/w/repo" }],
    ["in a session folder outside the project: relative to that folder", "/elsewhere/x.ts", "x.ts", { cwd: "/elsewhere", project: "/w/repo" }],
    ["in the project", "/w/repo/ui/map.ts", "ui/map.ts"],
    ["already relative", "ui/map.ts", "ui/map.ts"],
    ["outside", "/etc/hosts", null],
    ["a folder that only starts like the project", "/w/repository/a.ts", null],
    ["no file", null, null],
  ])) assert.equal(relPath(file, at), want, name);
});

test("the ledger is asked again as turns come or end, as subagents end, and while something runs or after a failed ask, 3 s after the last", () => {
  const ended = (at) => ({ ended_at: at });
  const sub = (end) => ({ ended_at: end });
  const at0 = 10_000;
  // The session as last read: 2 turns, the last ended at 500, one subagent still running.
  const before = { turns: [ended(100), ended(500)], agents: [sub(null)] };
  const read = (failed = false) => ({ key: /** @type {string} */ (ledgerAsk(before, undefined, at0)), at: at0, failed });
  for (const [name, session, last, now, asks] of rows([
    ["never read: asked", before, undefined, at0, true],
    ["a subagent still runs, 1 s on: the last read holds", before, read(), at0 + 1000, false],
    ["a subagent still runs, 3 s on: asked", before, read(), at0 + 3000, true],
    ["the subagent ended since, 1 s on: asked for its last calls", { ...before, agents: [sub(at0 + 500)] }, read(), at0 + 1000, true],
    ["a turn came: asked", { ...before, turns: [...before.turns, ended(null)] }, read(), at0 + 1, true],
    ["a failed ask, 1 s on: holds", { ...before, agents: [sub(400)] }, { ...read(true), key: /** @type {string} */ (ledgerAsk({ ...before, agents: [sub(400)] }, undefined, at0)) }, at0 + 1000, false],
    ["a failed ask, 3 s on: asked", { ...before, agents: [sub(400)] }, { ...read(true), key: /** @type {string} */ (ledgerAsk({ ...before, agents: [sub(400)] }, undefined, at0)) }, at0 + 3000, true],
    ["all ended and read: holds, however late", { ...before, agents: [sub(400)] }, { ...read(), key: /** @type {string} */ (ledgerAsk({ ...before, agents: [sub(400)] }, undefined, at0)) }, at0 + 600_000, false],
  ])) assert.equal(ledgerAsk(session, last, now) !== null, asks, name);
});

test("a turn's calls, in time order: its own agent's and its subagents' (a subagent's turn is the one that spawned it)", () => {
  const calls = [call(3, { turn: 1 }), call(1, { turn: 1, agent: "a1" }), call(2, { turn: 0 }), call(0, { turn: 1 }), call(4, { turn: null })];
  assert.deepEqual(callsOf(calls, 1).map((c) => c.call), ["c0", "c1", "c3"]);
  assert.deepEqual(callsOf(calls, 5), []);
});

test("the turn's marks: each part its files and edits touched gets ✓, ✗ where an edit on it failed; reads and off-map files mark nothing", () => {
  const placed = { "core/lib.rs": ["core"], "core/x.rs": ["core"], "ui/map.ts": ["ui"], "hook/h.rs": ["hook"], "docs/d.md": [] };
  const files = (...paths) => ({ files: { files: paths.map((path) => ({ root: "/w/repo", path, from: null, added: 1, removed: 0, agent: null })), merged: 0 } });
  const marks = (turn, calls) => turnMarks(where, turn, calls, placed).map((m) => `${m.part}${m.failed ? " ✗" : " ✓"}`);
  for (const [name, turn, calls, want] of rows([
    ["the turn's files", files("ui/map.ts", "core/lib.rs"), [], ["ui ✓", "core ✓"]],
    ["an edit with no turn files (no turn trees)", { files: null }, [call(0, { file: "/w/repo/hook/h.rs" })], ["hook ✓"]],
    ["a read marks nothing", { files: null }, [call(0, { kind: "Other", tool: "Read", file: "/w/repo/ui/map.ts" })], []],
    ["a failed edit marks its part ✗, over a ✓ from another file", files("core/x.rs"), [call(0, { file: "/w/repo/core/lib.rs", failed: true })], ["core ✗"]],
    ["a failed command with no file marks nothing", files("ui/map.ts"), [call(0, { kind: "Command", tool: "Bash", command: "cargo test", failed: true })], ["ui ✓"]],
    ["an unplaced or off-map file marks nothing", files("docs/d.md", "new/z.rs"), [call(0, { file: "/etc/hosts" })], []],
    ["no ledger, no trees: nothing", { files: null }, [], []],
  ])) assert.deepEqual(marks(turn, calls), want, name);
});

// ---- The strip: a lane for the agent and up to 5 subagents, turns on a clock whose idle gaps over 5 minutes fold.
const MIN = 60_000;
const span = (from, to) => ({ started_at: from * MIN, ended_at: to === null ? null : to * MIN });
const agent = (n, from, to, turn = 0) => ({ id: `a${n}`, name: `worker ${n}`, ...span(from, to), turn });
const one = (n) => Math.round(n * 10) / 10;
const strip = (given) => stripOf({ agents: [], current: 0, now: 200 * MIN, failed: new Set(), ...given });

test("the strip's lanes: the agent's, then the 5 subagents that started last, in start order, and +N more for the rest", () => {
  const lanes = (agents) => {
    const s = strip({ turns: [span(0, 10)], agents });
    return [s.lanes.map((lane) => lane.name), s.more];
  };
  const many = (n) => Array.from({ length: n }, (_, i) => agent(i, i, i + 1));
  for (const [name, agents, want] of rows([
    ["no subagents", [], [["Agent"], 0]],
    ["two", many(2), [["Agent", "worker 0", "worker 1"], 0]],
    ["five", many(5), [["Agent", "worker 0", "worker 1", "worker 2", "worker 3", "worker 4"], 0]],
    ["eight: the last 5, +3 more", many(8), [["Agent", "worker 3", "worker 4", "worker 5", "worker 6", "worker 7"], 3]],
    ["thirty: +25 more", many(30), [["Agent", "worker 25", "worker 26", "worker 27", "worker 28", "worker 29"], 25]],
    ["listed out of start order", [agent(2, 5, 6), agent(1, 1, 2)], [["Agent", "worker 1", "worker 2"], 0]],
  ])) assert.deepEqual(lanes(agents), want, name);
});

test("the strip's clock: idle gaps over 5 minutes fold to a labelled 3%, the rest of the width shared by time; the playhead is the turn's middle", () => {
  // Turns 0-10, 12-20 and 80-90 minutes: the 2-minute gap stays, the hour folds. 30 minutes share 97%.
  const s = strip({ turns: [span(0, 10), span(12, 20), span(80, 90)], current: 1, failed: new Set([2]) });
  const main = s.lanes[0];
  assert.deepEqual(main.segs.map((seg) => [one(seg.x), one(seg.w), seg.turn, seg.on, seg.failed]), [[0, 32.3, 0, false, false], [38.8, 25.9, 1, true, false], [67.7, 32.3, 2, false, true]]);
  assert.deepEqual(s.gaps.map((gap) => [one(gap.x), gap.w, gap.label]), [[64.7, 3, "1h"]]);
  assert.equal(one(s.at), 51.7);
  assert.deepEqual([s.from, s.to, s.live], [0, 90 * MIN, false]);
  // A subagent running into the gap is not idle time: only its last 10 minutes fold.
  const busy = strip({ turns: [span(0, 10), span(12, 20), span(80, 90)], agents: [agent(1, 15, 70, 1)], current: 1 });
  assert.deepEqual(busy.gaps.map((gap) => gap.label), ["10m"]);
  assert.deepEqual(busy.lanes[1].segs.map((seg) => [seg.turn, seg.on]), [[1, true]]);
  // A subagent whose end was recorded before its start lasts no time: the idle stretch around it still folds.
  const skewed = strip({ turns: [span(0, 10), span(80, 90)], agents: [agent(1, 40, 20)] });
  assert.deepEqual(skewed.gaps.map((gap) => gap.label), ["30m", "40m"]);
  // No gap over 5 minutes: the clock is linear.
  const flat = strip({ turns: [span(0, 10), span(14, 20)] });
  assert.deepEqual([flat.gaps, one(flat.x(10 * MIN)), one(flat.x(20 * MIN))], [[], 50, 100]);
  // A running last turn runs to now, and so does the clock.
  const live = strip({ turns: [span(0, 10), span(12, null)], now: 20 * MIN, current: 1 });
  assert.deepEqual([live.to, live.live, live.lanes[0].segs[1].live, one(live.lanes[0].segs[1].w)], [20 * MIN, true, true, 40]);
});

test("a folded gap's label: minutes under an hour, hours under a day, then days", () => {
  for (const [minutes, want] of rows([
    [6, "6m"],
    [59, "59m"],
    [90, "2h"],
    [23 * 60, "23h"],
    [30 * 60, "1d"],
    [3 * 24 * 60, "3d"],
  ])) assert.equal(gapLabel(minutes * MIN), want, String(minutes));
});

test("a turn's title: the writer's headline, a wake-up's came back, else the prompt's first line", () => {
  const base = { headline: null, prompt: "Fix the parser\nand more", wake: false, back: [] };
  for (const [name, given, want] of rows([
    ["the headline, plain", { ...base, headline: "**Fixed** the `parser`." }, "Fixed the parser."],
    ["the prompt's first line", base, "Fix the parser"],
    ["a wake-up", { ...base, wake: true, prompt: "worker Fix it returned", back: ["Fix it"] }, "Fix it came back"],
    ["no prompt", { ...base, prompt: "  " }, "No prompt"],
  ])) assert.equal(turnTitle(given), want, name);
});

// A wheel gesture past the panel's edge, as events: [deltaY, at the top, at the end, ms]. Only a firm push of one gesture moves a turn.
test("the wheel past an edge: a firm push of about 220 px moves one turn; small scrolls, a scroll inside, and the rest of the gesture never do", () => {
  const run = (events) => {
    let state;
    const moves = [];
    for (const [dy, top, end, t] of events) {
      const got = pushed(state, { dy, top, end, t });
      state = got.state;
      if (got.by) moves.push(got.by);
    }
    return moves;
  };
  const gesture = (dy, n, top, end, from = 0, every = 16) => Array.from({ length: n }, (_, i) => [dy, top, end, from + i * every]);
  for (const [name, events, want] of rows([
    ["a firm push up at the top: the earlier turn", gesture(-60, 4, true, false), [-1]],
    ["a firm push down at the end: the later turn", gesture(60, 4, false, true), [1]],
    ["a small push stays", gesture(-40, 3, true, false), []],
    ["a push inside the scroll stays", gesture(-60, 10, false, false), []],
    ["up at the end, down at the top: nothing", [...gesture(-60, 5, false, true), ...gesture(60, 5, true, false, 1000)], []],
    ["small pushes apart never add up", [[-100, true, false, 0], [-100, true, false, 400], [-100, true, false, 800]], []],
    ["the gesture's momentum after a move never moves again", gesture(-60, 60, true, true), [-1]],
    ["a new gesture after a pause moves again", [...gesture(-60, 4, true, true), ...gesture(-60, 4, true, true, 1100)], [-1, -1]],
    ["a turn back mid-push starts the count again", [[-150, true, true, 0], [150, true, true, 16], [-150, true, true, 32]], []],
  ])) assert.deepEqual(run(events), want, name);
});

test("a command as one line: `cd … &&` and env prefixes go, a heredoc reads as its program's script and its lines", () => {
  for (const [name, command, want] of rows([
    ["plain", "cargo test -p core", "cargo test -p core"],
    ["cd … && goes", "cd /w/repo/.claude/worktrees/x && npm run check", "npm run check"],
    ["cd …; goes", "cd ui; npx tsc", "npx tsc"],
    ["env prefixes go", "RUST_LOG=debug CARGO_TERM_COLOR=never cargo test", "cargo test"],
    ["cd, then an env prefix", "cd /w && FOO=1 make", "make"],
    ["a heredoc", "python3 - <<'EOF'\n" + "print(1)\n".repeat(12) + "EOF", "python3 script · 12 lines"],
    ["a heredoc of one line, after cd", 'cd /w && node <<"JS"\nconsole.log(1)\nJS', "node script · 1 line"],
    ["a multi-line command: its first line", "git commit -m one \\\n  -m two", "git commit -m one \\"],
    ["a && inside stays", "cargo fmt && cargo test", "cargo fmt && cargo test"],
    ["no command", null, ""],
  ])) assert.equal(commandLabel(command), want, name);
});

// A turn's calls as steps by map part (variant B, spec #1085, "Steps by map part"): a part's calls are one step, files off the map another,
// fileless commands another, and each failed fileless command a step of its own, in the order each first appeared.
const NAMES = { core: "Core", ui: "Window" };
const stepsPlaced = { "core/lib.rs": ["core"], "core/x.rs": ["core"], "core/sub/y.rs": ["core"], "ui/map.ts": ["ui"], "docs/d.md": [] };
const steps = (calls) => stepsOf(calls, where, stepsPlaced, (part) => NAMES[part] ?? part).map((s) => `${s.title}${s.failed ? " ✗" : ""} | ${s.sub} | ${s.calls.map((c) => c.call).join(" ")}`);
const read = (n, file, fields = {}) => call(n, { tool: "Read", kind: "Other", file: `/w/repo/${file}`, ...fields });
const edit = (n, file, fields = {}) => call(n, { file: `/w/repo/${file}`, ...fields });
const run = (n, command, fields = {}) => call(n, { tool: "Bash", kind: "Command", command, ...fields });

test("a turn's steps by map part: reads and edits by kind, off-map files, commands, a failed command alone; in first-seen order", () => {
  for (const [name, calls, want] of rows([
    ["one read", [read(0, "core/lib.rs")], ["Core | read 1 · core/lib.rs | c0"]],
    [
      "a mix: a part's reads and edits, a part's files by their common folder, off-map files, commands, a failed command",
      [read(0, "core/lib.rs"), edit(1, "core/lib.rs"), run(2, "cargo test -p core", { failed: true }), edit(3, "core/sub/y.rs"), read(4, "docs/d.md"), run(5, "git status"), edit(6, "ui/map.ts"), run(7, "cd /w && npm run lint"), call(8, { tool: "Read", kind: "Other", file: "/etc/hosts" })],
      [
        "Core | read 1, edited 2 · 2 files in core/ | c0 c1 c3",
        "Command ✗ | cargo test -p core | c2",
        "Files outside the map | read 2 · 2 files | c4 c8",
        "Commands | 2 commands: git, npm | c5 c7",
        "Window | edited 1 · ui/map.ts | c6",
      ],
    ],
    ["edits only, the same file twice", [edit(0, "core/lib.rs"), edit(1, "core/lib.rs")], ["Core | edited 2 · core/lib.rs | c0 c1"]],
    ["a failed edit stays in its part's step, which fails", [edit(0, "core/lib.rs", { failed: true }), read(1, "core/x.rs")], ["Core ✗ | read 1, edited 1 · 2 files in core/ | c0 c1"]],
    ["one command: Ran, its label", [run(0, "cd /w && RUST_LOG=1 cargo test")], ["Ran | cargo test | c0"]],
    ["two failed commands: two steps", [run(0, "cargo test", { failed: true }), run(1, "cargo test", { failed: true })], ["Command ✗ | cargo test | c0", "Command ✗ | cargo test | c1"]],
    ["two agents' failed commands with the same call id (Agy numbers per agent): two steps", [run(0, "cargo test", { failed: true }), run(0, "npm run lint", { failed: true, agent: "a1" })], ["Command ✗ | cargo test | c0", "Command ✗ | npm run lint | c0"]],
    ["a fileless call that is no command: its tool", [call(0, { tool: "Agent", kind: "Spawn" }), run(1, "ls")], ["Commands | 2 calls: Agent, ls | c0 c1"]],
    ["a failed fileless call that is no command: its tool", [call(0, { tool: "WebFetch", kind: "Other", failed: true })], ["WebFetch ✗ |  | c0"]],
    ["an unplaced file in the repo is off the map", [edit(0, "new/z.rs")], ["Files outside the map | edited 1 · new/z.rs | c0"]],
    ["a subagent's calls join the part's step", [read(0, "core/lib.rs", { agent: "a1" }), edit(1, "core/lib.rs")], ["Core | read 1, edited 1 · core/lib.rs | c0 c1"]],
    ["no calls, no steps", [], []],
  ])) assert.deepEqual(steps(calls), want, name);
});

test("\"What it did\" counts its steps and calls in plain words; a step per call says only the calls", () => {
  for (const [steps, calls, want] of rows([
    [1, 1, "1 call"],
    [2, 2, "2 calls"],
    [1, 4, "1 step · 4 calls"],
    [3, 7, "3 steps · 7 calls"],
    [0, 0, "0 calls"],
  ])) assert.equal(stepsCount(steps, calls), want, `${steps} ${calls}`);
  // A patch of two files comes once for each (#1784); Agy numbers calls per agent, so two agents' ids can be the same.
  const calls = [edit(0, "core/lib.rs"), edit(0, "ui/map.ts"), edit(0, "ui/map.ts", { agent: "a1" }), run(1, "ls")];
  assert.equal(callCount(calls), 3);
});

// A step's marks on the map: its part solid ("now", ✗ when the step failed), the parts of the turn's earlier steps dashed where they were
// edited and faint where only read, and each subagent running at the step's start named on the part of its latest placed file.
test("a step's marks: its part solid, earlier edits dashed, earlier reads faint, running subagents named on their parts", () => {
  const marks = (calls, at, extra = {}) => {
    const list = stepsOf(calls, where, stepsPlaced, (part) => part);
    return stepMarks({ where, steps: list, at, calls: extra.all ?? calls, agents: extra.agents ?? [], placed: stepsPlaced, now: 5000 }).map((m) => `${m.part} ${m.look ?? "-"}${m.failed ? " ✗" : ""}${m.agents.length ? ` [${m.agents.join(", ")}]` : ""}`);
  };
  // Steps: core (read, edit), a failed command, ui (read), docs off the map.
  const turn = [read(0, "core/lib.rs"), edit(1, "core/x.rs"), run(2, "cargo test", { failed: true }), read(3, "ui/map.ts"), edit(4, "docs/d.md")];
  const worker = { id: "a1", name: "worker 1", started_at: 1000, ended_at: 1003 };
  const helper = { id: "a2", name: "helper", started_at: 1000, ended_at: null };
  for (const [name, calls, at, extra, want] of rows([
    ["the first step: its part solid", turn, 0, {}, ["core now"]],
    ["a fileless step: no solid part, earlier edits dashed", turn, 1, {}, ["core edited"]],
    ["a part only read before: faint", [read(0, "ui/map.ts"), edit(1, "core/lib.rs")], 1, {}, ["core now", "ui read"]],
    ["a part read before and edited only after the step began: faint", [read(0, "core/lib.rs"), run(1, "cargo test"), edit(2, "core/x.rs")], 1, {}, ["core read"]],
    ["a part edited before and again after the step began: dashed", [edit(0, "core/lib.rs"), read(1, "ui/map.ts"), edit(2, "core/x.rs")], 1, {}, ["ui now", "core edited"]],
    ["after a failed command, which marks nothing", turn, 2, {}, ["ui now", "core edited"]],
    ["the last step, off the map: no solid part", turn, 3, {}, ["core edited", "ui read"]],
    ["the second part of one patch (#1784): the first dashed", [edit(0, "core/lib.rs"), edit(0, "ui/map.ts")], 1, {}, ["ui now", "core edited"]],
    ["a failed edit's step: solid with ✗", [edit(0, "core/lib.rs", { failed: true })], 0, {}, ["core now ✗"]],
    [
      "a subagent running at the step's start: named on its latest placed file's part; one ended before, or with no placed file yet, is not",
      [read(0, "core/lib.rs"), edit(5, "ui/map.ts")],
      1,
      { agents: [worker, helper, { id: "a3", name: "late", started_at: 4000, ended_at: null }], all: [read(0, "core/lib.rs"), edit(5, "ui/map.ts"), read(1, "ui/map.ts", { agent: "a2" }), read(2, "core/x.rs", { agent: "a2" }), run(3, "ls", { agent: "a2" }), edit(2, "ui/map.ts", { agent: "a1" }), read(6, "ui/map.ts", { agent: "a3" })] },
      ["ui now", "core read [helper]"],
    ],
    [
      "a subagent's call after the step began does not count: named on its part by then",
      [read(0, "core/lib.rs"), edit(5, "ui/map.ts")],
      1,
      { agents: [helper], all: [read(0, "core/lib.rs"), edit(5, "ui/map.ts"), read(1, "ui/map.ts", { agent: "a2" }), read(7, "core/x.rs", { agent: "a2" })] },
      ["ui now [helper]", "core read"],
    ],
    ["a subagent on the step's own part", [edit(4, "core/lib.rs")], 0, { agents: [helper], all: [edit(4, "core/lib.rs"), read(2, "core/x.rs", { agent: "a2" })] }, ["core now [helper]"]],
    ["a step past the end: nothing", turn, 9, {}, []],
  ])) assert.deepEqual(marks(calls, at, extra), want, name);
});
