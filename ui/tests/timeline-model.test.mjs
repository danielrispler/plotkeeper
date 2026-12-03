// Timeline mode's rules (spec #1085, ticket #1087): the entry turn, the cleaned reply, the turn marks and the strip.
// Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { callsOf, cleanReply, entryTurn, gapLabel, pushed, relPath, stripOf, turnMarks, turnTitle } from "../../dist/timeline-model.js";

/** @param {any[][]} table */
const rows = (table) => table;

test("entering starts at the first unseen turn, else the latest; a session with no turn has none", () => {
  for (const [name, count, seen, want] of rows([
    ["3 of 9 seen: the 4th", 9, 3, 3],
    ["none seen: the first", 9, 0, 0],
    ["all seen: the latest", 9, 9, 8],
    ["a read point past the turns (cleared): the latest", 4, 6, 3],
    ["one turn, unseen", 1, 0, 0],
    ["no turns", 0, 0, null],
  ])) assert.equal(entryTurn(count, seen), want, name);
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

test("a call's file as the map places it: relative to a worktree's root, else the session's folder, else the project; else none", () => {
  for (const [name, file, want] of rows([
    ["in a worktree", "/w/repo/.claude/worktrees/issue-9/core/lib.rs", "core/lib.rs"],
    ["in the session's folder", "/w/repo/sub/x.ts", "x.ts"],
    ["in the project", "/w/repo/ui/map.ts", "ui/map.ts"],
    ["already relative", "ui/map.ts", "ui/map.ts"],
    ["outside", "/etc/hosts", null],
    ["a folder that only starts like the project", "/w/repository/a.ts", null],
    ["no file", null, null],
  ])) assert.equal(relPath(file, where), want, name);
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
