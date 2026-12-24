// The live link's rules (spec danielrispler/plotkeeper#549, ticket #559): per-path placement, the 7-day cut, the footprint, the marked rule and
// the spotlit session, run on the `tsc` output.
import { test } from "node:test";
import assert from "node:assert/strict";
import { footprint, footprintNote, lastChangers, marked, notPlacedLine, notPlacedTarget, pixelsOn, placeGroups, agentsOn, seated, seatRoom, standing, sessionHere, spotlit, turnLight, oldTurn, OLD_TURN } from "../../dist/map-live.js";

const day = 24 * 60 * 60 * 1000;
const now = 100 * day;
// An own file is credited to the session's agent by name, as the server sends it (`null` only when no call named it).
const file = (path, agent = "claude") => ({ root: "/w/p", path, from: null, added: 1, removed: 0, agent });
// A turn of `paths` (a path, or [path, agent] for a Worker's) that ended `ago` ms before now; `open` leaves it unended, aged from its start.
const turn = (paths, ago = 0, open = false) => ({
  started_at: now - ago - 1000, ended_at: open ? null : now - ago, prompt: "", id: null, message: null, checks: [], listed: [],
  files: paths === null ? null : { files: paths.map((p) => (Array.isArray(p) ? file(...p) : file(p))), merged: 0 },
});
// A subagent: running unless `extra` says otherwise, started a second ago; `turn` is the index of the turn that spawned it.
const worker = (id, extra = {}) => ({ id, parent: "session", kind: "worker", name: `worker ${id}`, status: "running", started_at: now - 1000, turn: null, ...extra });
const helper = (id, extra = {}) => worker(id, { kind: "helper", name: `helper ${id}`, ...extra });
const hour = 60 * 60 * 1000;
// A session with the fields the live link reads.
const session = (id, state, extra = {}) => /** @type {import("../../dist/types.js").Session} */ ({
  id, state, name: `session ${id}`, cwd: "/w/p", project: "/w/p", asker: null, agents: [], turns: [], last_step: null,
  capabilities: { turn_trees: true }, identity: { name: `identity ${id}` }, unseen: false, ...extra,
});

test("map_place is asked one group per distinct path of every turn within the cut, and a Running session's in-flight edit", () => {
  for (const [project, prefix] of [["/w/p", "/w/p"], ["C:/w/p", "C:/W/P"]]) {
    const sessions = [
      session("a", "running", { cwd: project, project, turns: [turn(["core/x.rs"], 2 * day), turn(["core/x.rs", ["ui/w.ts", "w1"]])], last_step: { tool: "Edit", detail: `${prefix}/hook/h.rs` } }),
      session("b", "ended", { turns: [turn(["old/gone.rs"], 9 * day), turn(["server/s.rs"], 6 * day)] }),
      // A Needs you session's last edit is not in flight; a Bash step names no file.
      session("c", "needs_you", { turns: [turn(null)], last_step: { tool: "Write", detail: "/w/p/stale.rs" } }),
      session("d", "running", { turns: [turn([])], last_step: { tool: "Bash", detail: "ls" } }),
      // An agent that cd'd into a part's folder: its in-flight edit is still the repository's path.
      session("e", "running", { cwd: `${prefix}/plugins`, project, turns: [turn([])], last_step: { tool: "Edit", detail: `${prefix}/plugins/p.rs` } }),
    ];
    assert.deepEqual(placeGroups(sessions, now), {
      "core/x.rs": ["core/x.rs"], "ui/w.ts": ["ui/w.ts"], "hook/h.rs": ["hook/h.rs"], "plugins/p.rs": ["plugins/p.rs"], "server/s.rs": ["server/s.rs"],
    }, project);
  }
});

// The placement as `map_place` answers per path: core and ui are parts, docs is ignored and stray.txt is owned by no part.
const placed = { "core/x.rs": ["core"], "core/y.rs": ["core"], "ui/w.ts": ["window"], "server/s.rs": ["server"], "hook/h.rs": ["hook"], "docs/a.md": [], "stray.txt": [], "old/gone.rs": ["old"] };

// The footprint: firm on the now turns' parts, faint on the other parts within the cut, Workers' files included; the cut counts a turn from
// its end, or from its start if it never ended; a Running session's in-flight edit is on its latest turn before the turn's files are diffed.
test("a footprint is firm on the now turns' parts and faint on the other parts within the cut", () => {
  const w1done = worker("w1", { status: "completed" });
  const edit = (tool, detail) => ({ tool, detail });
  /** @type {{ name: string, s: import("../../dist/types.js").Session | null, want: { firm: string[], faint: string[] } }[]} */
  const cases = [
    { name: "with no spotlight, the week alone is faint", s: null, want: { firm: [], faint: ["hook", "window"] } },
    { name: "a spotlit session replaces the week, even with no footprint", s: session("a", "ended", { turns: [] }), want: { firm: [], faint: [] } },
    { name: "the latest turn firm, the rest within the cut faint, a finished Worker's files included", want: { firm: ["core", "window"], faint: ["server"] },
      s: session("a", "your_turn", { agents: [w1done], turns: [
        turn(["old/gone.rs"], 8 * day), turn(["server/s.rs", "core/y.rs"], 3 * day), turn(["core/x.rs", ["ui/w.ts", "w1"], "docs/a.md", "stray.txt"]),
      ] }) },
    // Ended 7 days less a minute ago: in. Ended 7 days and a minute ago: out, though its files are still there.
    { name: "a turn ended just inside the cut is in", want: { firm: ["core"], faint: [] }, s: session("a", "ended", { turns: [turn(["core/x.rs"], 7 * day - 60e3)] }) },
    { name: "a turn ended just past the cut is out", want: { firm: [], faint: [] }, s: session("a", "ended", { turns: [turn(["core/x.rs"], 7 * day + 60e3)] }) },
    // A turn that never ended (its session was killed) ages from its start: started 8 days ago, out; a day ago, in.
    { name: "a turn never ended, started 8 days ago, is out", want: { firm: [], faint: [] }, s: session("a", "ended", { turns: [turn(["core/x.rs"], 8 * day, true)] }) },
    { name: "a turn never ended, started a day ago, is in", want: { firm: ["core"], faint: [] }, s: session("a", "ended", { turns: [turn(["core/x.rs"], day, true)] }) },
    { name: "a Running session's in-flight edit is on its latest turn", want: { firm: ["hook"], faint: ["server"] },
      s: session("a", "running", { turns: [turn(["server/s.rs"], day), turn(null, 0, true)], last_step: edit("MultiEdit", "/w/p/hook/h.rs") }) },
    { name: "once it stops, its last edit no longer counts", want: { firm: [], faint: ["server"] },
      s: session("a", "needs_you", { turns: [turn(["server/s.rs"], day), turn(null, 0, true)], last_step: edit("MultiEdit", "/w/p/hook/h.rs") }) },
    // The new rows (spec #999): a now turn that is not the latest is firm.
    { name: "a turn whose subagent still runs is firm after a wake-up turn opens, its finished sibling's files included", want: { firm: ["core", "window", "server"], faint: [] },
      s: session("a", "your_turn", { agents: [worker("w1", { status: "completed", turn: 0 }), worker("w2", { turn: 0 })], turns: [turn([["core/x.rs", "w1"], ["ui/w.ts", "w2"]], day), turn(["server/s.rs"])] }) },
    { name: "once its subagents finished, a turn that is not the latest is faint", want: { firm: ["server"], faint: ["core", "window"] },
      s: session("a", "your_turn", { agents: [worker("w1", { status: "completed", turn: 0 })], turns: [turn([["core/x.rs", "w1"], ["ui/w.ts", "w1"]], day), turn(["server/s.rs"])] }) },
    { name: "a quiet subagent's turn is faint", want: { firm: ["server"], faint: ["core"] },
      s: session("a", "your_turn", { agents: [worker("w1", { turn: 0, last_event_at: now - 3 * hour })], turns: [turn([["core/x.rs", "w1"]], day), turn(["server/s.rs"])] }) },
  ];
  for (const { name, s, want } of cases) {
    assert.deepEqual(footprint(s, placed, now, ["hook", "window"]), want, name);
  }
});

test("Running and Needs you sessions are marked, and Your turn or Idle ones while unseen; Ended and other projects' never", () => {
  const here = (project) => project === "/w/p";
  /** @type {[import("../../dist/types.js").Session, boolean][]} */
  const cases = [
    [session("r", "running"), true], [session("n", "needs_you"), true],
    [session("y", "your_turn"), false], [session("yu", "your_turn", { unseen: true }), true],
    [session("i", "idle"), false], [session("iu", "idle", { unseen: true }), true],
    [session("e", "ended", { unseen: true }), false],
    [session("away", "running", { project: "/elsewhere" }), false],
    // Its project, not its folder, decides (spec #659).
    [session("moved", "running", { cwd: "/elsewhere/ui" }), true], [session("visiting", "running", { cwd: "/w/p", project: "/elsewhere" }), false],
  ];
  assert.deepEqual(cases.map(([s]) => [s.id, marked(s, here)]), cases.map(([s, want]) => [s.id, want]));
});

test("the spotlit session is the hovered one, else the open one; none while a brief plays or a past commit shows", () => {
  const at = (extra) => spotlit({ hovered: null, open: null, brief: false, past: false, shown: ["a", "b"], ...extra });
  assert.equal(at({ hovered: "a", open: "b" }), "a");
  assert.equal(at({ open: "b" }), "b");
  assert.equal(at({}), null);
  assert.equal(at({ hovered: "a", open: "b", brief: true }), null);
  assert.equal(at({ hovered: "a", open: "b", past: true }), null);
  // A hovered session that left the shown set (another project's, or gone) gives the open one back.
  assert.equal(at({ hovered: "gone", open: "b" }), "b");
  assert.equal(at({ hovered: "gone" }), null);
});

test("a session that touched no part within the cut says so; one whose placement is pending says nothing yet", () => {
  const note = (turns, given = placed) => footprintNote(session("a", "ended", { turns }), given, now);
  assert.equal(note([]), "Touched no part in the last 7 days");
  assert.equal(note([turn(["core/x.rs"], 9 * day), turn(["docs/a.md", "stray.txt"], day)]), "Touched no part in the last 7 days");
  assert.equal(note([turn(["core/x.rs"], day)]), null);
  assert.equal(note([turn(["new/file.rs"], day)]), null);
});

// "This session here" (#561): the open session's turns within the cut that changed a part, newest first, and whether it has older turns.
test("the sheet lists the open session's turns within the cut that changed the part, newest first, each by its number", () => {
  const s = session("a", "your_turn", { agents: [worker("w1", { status: "completed" })], turns: [
    turn(["core/x.rs"], 9 * day),
    turn(["core/y.rs", "server/s.rs"], 3 * day),
    turn(["server/s.rs"], 2 * day),
    turn(null, day),
    turn([["core/x.rs", "w1"], "docs/a.md"]),
  ] });
  const here = (part) => { const found = sessionHere(s, part, placed, now); return { rows: found.rows.map((row) => row.number), older: found.older }; };
  assert.deepEqual(here("core"), { rows: [5, 2], older: true });
  assert.deepEqual(here("server"), { rows: [3, 2], older: true });
  assert.deepEqual(here("old"), { rows: [], older: true });
});

test("the sheet's rows are pending while map_place has not answered for a path of the session's turns within the cut", () => {
  const s = session("a", "ended", { turns: [turn(["old/new.rs"], 9 * day), turn(["core/x.rs"], 2 * day), turn(["new/n.rs"])] });
  assert.equal(sessionHere(s, "server", placed, now).pending, true, "new/n.rs is not answered yet");
  assert.equal(sessionHere(s, "server", { ...placed, "new/n.rs": [] }, now).pending, false, "a path past the cut is never waited for");
});

test("the sheet's footer shows only when the open session has turns older than the cut", () => {
  const s = (turns) => sessionHere(session("a", "ended", { turns }), "core", placed, now).older;
  assert.equal(s([]), false);
  assert.equal(s([turn(["server/s.rs"], 6 * day), turn(["core/x.rs"])]), false);
  // An older turn counts whatever it changed, and a turn that never ended ages from its start.
  assert.equal(s([turn(["docs/a.md"], 8 * day), turn(["core/x.rs"])]), true);
  assert.equal(s([turn(null, 8 * day, true)]), true);
});

test("a turn lights the parts it changed, Workers' files included; nothing past the cut, without files or while a brief plays", () => {
  const recent = turn(["core/x.rs", ["ui/w.ts", "w1"], "core/y.rs", "stray.txt"], day);
  assert.deepEqual(turnLight(recent, placed, now, false), ["core", "window"]);
  assert.deepEqual(turnLight(recent, placed, now, true), []);
  // Older than the cut, its files still held: nothing lights.
  assert.deepEqual(turnLight(turn(["core/x.rs"], 8 * day), placed, now, false), []);
  assert.deepEqual(turnLight(turn([], day), placed, now, false), []);
  assert.deepEqual(turnLight(turn(null, 0, true), placed, now, false), []);
});

test("a turn past the cut says its files aren't shown, only for an agent that records turn files", () => {
  assert.equal(OLD_TURN, "Files older than 7 days aren't shown on the map");
  assert.equal(oldTurn(turn(["core/x.rs"], 8 * day), true, now), true);
  assert.equal(oldTurn(turn(null, 8 * day, true), true, now), true);
  assert.equal(oldTurn(turn(["core/x.rs"], 6 * day), true, now), false);
  // An agent without turn trees never records files: no line blames the cut.
  assert.equal(oldTurn(turn(null, 8 * day), false, now), false);
});

const here = () => true;

// Where each agent stands (spec #1556, "An agent on the map" and "Where an agent stands"). Each row: the sessions in the session list's
// order, the path that placed each agent last (`kept`), and what `standing` says: each agent (a session's id, or "session/subagent"), its
// part, its look and the files of its current work there; `unplaced` the sessions that need you with their mark on no part.
const order = ["window", "server", "core", "hook"];
const touch = (path, changed = false) => ({ path: `/w/p/${path}`, changed, at: now });
const read = (path) => ({ last_touch: touch(path) });
const edited = (path) => ({ last_touch: touch(path, true) });
/** @typedef {import("../../dist/types.js").Session} Session */
/** @type {{ name: string, sessions: Session[], kept?: Record<string, string>, placed?: Record<string, string[]>, inProject?: (project: string) => boolean, want: [string, string, string, string[]][], unplaced?: string[], keeps?: Record<string, string> }[]} */
const standingCases = [
  // Each state's look.
  { name: "a session that has only read stands on the part of its last read", want: [["a", "core", "reading", []]],
    sessions: [session("a", "running", { ...read("core/x.rs"), turns: [turn([])] })] },
  { name: "one that changed a file this turn edits, with its changed files there", want: [["a", "core", "editing", ["core/x.rs", "core/y.rs"]]],
    sessions: [session("a", "running", { ...edited("core/y.rs"), turns: [turn(["core/x.rs", "ui/w.ts", "core/y.rs"])] })] },
  { name: "a change the turn's files do not have yet is one of its files", want: [["a", "hook", "editing", ["hook/h.rs"]]],
    sessions: [session("a", "running", { ...edited("hook/h.rs"), turns: [turn(null, 0, true)] })] },
  { name: "one that needs you says so, and keeps its files", want: [["a", "core", "needs-you", ["core/x.rs"]]],
    sessions: [session("a", "needs_you", { ...edited("core/x.rs"), turns: [turn(["core/x.rs"])] })] },
  { name: "one that is done and not looked at, at Your turn or Idle, is finished", want: [["a", "core", "finished", ["core/x.rs"]], ["b", "window", "finished", []]],
    sessions: [session("a", "your_turn", { ...edited("core/x.rs"), unseen: true, turns: [turn(["core/x.rs"])] }), session("b", "idle", { ...read("ui/w.ts"), unseen: true })] },
  { name: "one done and looked at, an ended one and another project's are not on the map", want: [],
    sessions: [session("a", "your_turn", edited("core/x.rs")), session("b", "idle", edited("core/x.rs")), session("c", "ended", { ...edited("core/x.rs"), unseen: true }), session("d", "running", { ...edited("core/x.rs"), project: "/elsewhere" })],
    inProject: (project) => project === "/w/p" },
  { name: "those that need you come first, then the session list's order", want: [["c", "core", "needs-you", []], ["a", "core", "reading", []], ["b", "core", "reading", []]],
    sessions: [session("a", "running", read("core/x.rs")), session("b", "running", read("core/x.rs")), session("c", "needs_you", read("core/x.rs"))] },
  // A new prompt: the core clears `changed` and keeps the path.
  { name: "a change of an earlier turn is no change now: it reads, where it stood, with no files", want: [["a", "core", "reading", []]],
    sessions: [session("a", "running", { ...read("core/x.rs"), turns: [turn(["core/x.rs", "hook/h.rs"], hour), turn([], 0, true)] })] },
  { name: "a session in a worktree stands by the repository's path", want: [["a", "hook", "editing", ["hook/h.rs"]]],
    sessions: [session("a", "running", { cwd: "/w/p/.claude/worktrees/one", last_touch: { path: "/w/p/.claude/worktrees/one/hook/h.rs", changed: true, at: now }, turns: [turn(["hook/h.rs"])] })] },
  // A file no part owns moves nobody.
  { name: "a file no part owns, after one a part owns, leaves it where it stands", kept: { a: "hook/h.rs" }, want: [["a", "hook", "editing", []]], keeps: { a: "hook/h.rs" },
    sessions: [session("a", "running", { ...edited("stray.txt"), turns: [turn(["core/x.rs", "stray.txt"])] })] },
  { name: "so does a file outside the repository", kept: { a: "hook/h.rs" }, want: [["a", "hook", "reading", []]],
    sessions: [session("a", "running", { last_touch: { path: "/etc/hosts", changed: false, at: now } })] },
  { name: "on a fresh page it stands on the part with most of its changed files", want: [["a", "core", "editing", ["core/x.rs", "core/y.rs"]]], keeps: { a: "core/x.rs" },
    sessions: [session("a", "running", { ...edited("stray.txt"), turns: [turn(["ui/w.ts", "core/x.rs", "core/y.rs", "stray.txt"])] })] },
  { name: "with no part known it is on no part, and is counted when it needs you", want: [], unplaced: ["b"],
    sessions: [session("a", "running", edited("stray.txt")), session("b", "needs_you", { ...edited("docs/a.md"), turns: [turn(["docs/a.md"])] }), session("c", "your_turn", { ...read("stray.txt"), unseen: true })] },
  { name: "a file whose part is not known yet leaves it where it stands", kept: { a: "hook/h.rs" }, want: [["a", "hook", "editing", []]], keeps: { a: "hook/h.rs" },
    sessions: [session("a", "running", { ...edited("new/file.rs"), turns: [turn(["core/x.rs"])] })] },
  { name: "and puts a new one on no part, rather than on a guess", want: [], sessions: [session("a", "running", { ...edited("new/file.rs"), turns: [turn(["core/x.rs"])] })] },
  { name: "one that needs you is not counted as on no part before its file is answered for", want: [], unplaced: [], sessions: [session("a", "needs_you", read("new/file.rs"))] },
  // A state saved before the core kept the last touch.
  { name: "with no last touch, the part with most of its latest changed files; a tie goes to the map's order", want: [["a", "server", "editing", ["server/s.rs"]]],
    sessions: [session("a", "running", { turns: [turn(["hook/h.rs"], day), turn(["core/x.rs", "server/s.rs"])] })] },
  { name: "with no last touch and nothing changed this turn, the turn before places it", want: [["a", "hook", "reading", []]],
    sessions: [session("a", "running", { turns: [turn(["hook/h.rs"], day), turn(null, 0, true)] })] },
  { name: "a turn older than 7 days places nobody", want: [], sessions: [session("a", "running", { turns: [turn(["hook/h.rs"], 8 * day)] })] },
  // Subagents.
  { name: "a running subagent stands by its own last touch, with its own files of every turn", want: [["a", "core", "editing", ["core/x.rs"]], ["a/w1", "window", "editing", ["ui/w.ts"]]],
    sessions: [session("a", "running", { ...edited("core/x.rs"), agents: [worker("w1", edited("ui/w.ts")), worker("w2", { status: "completed", ...edited("server/s.rs") })], turns: [turn(["core/x.rs", ["ui/w.ts", "w1"]], hour), turn(["core/x.rs", ["server/s.rs", "w2"]])] })] },
  { name: "a done and seen session is off the map while its subagents, Helpers too, stay", want: [["a/w1", "window", "reading", []], ["a/h1", "hook", "reading", []]],
    sessions: [session("a", "your_turn", { ...edited("core/x.rs"), agents: [worker("w1", read("ui/w.ts")), helper("h1", read("hook/h.rs"))] })] },
  { name: "an ended session's subagents are off the map", want: [], sessions: [session("a", "ended", { agents: [worker("w1", read("ui/w.ts"))] })] },
  { name: "a subagent with no event for 2 hours is off the map, counted from its start when it had none", want: [["a/w3", "window", "reading", []]],
    sessions: [session("a", "your_turn", { agents: [
      worker("w1", { ...read("ui/w.ts"), last_event_at: now - 2 * hour }), worker("w2", { ...read("ui/w.ts"), started_at: now - 3 * hour }), worker("w3", { ...read("ui/w.ts"), last_event_at: now - 2 * hour + 60e3 }),
    ] })] },
  { name: "with no last touch, a subagent stands by its changed files", want: [["a/w1", "window", "editing", ["ui/w.ts"]]],
    sessions: [session("a", "your_turn", { agents: [worker("w1")], turns: [turn(["core/x.rs", ["ui/w.ts", "w1"]], hour), turn([])] })] },
  // Who carries the mark when a subagent asks.
  { name: "a subagent that asks carries the mark, by its id or its name, and its session does not", want: [["a/w1", "window", "needs-you", []], ["b/w2", "window", "needs-you", []], ["a", "core", "editing", ["core/x.rs"]]], unplaced: [],
    sessions: [
      session("a", "needs_you", { ...edited("core/x.rs"), asker: { agent: "w1", since: 1 }, agents: [worker("w1", read("ui/w.ts"))] }),
      session("b", "needs_you", { asker: { agent: "worker w2", since: 1 }, agents: [worker("w2", read("ui/w.ts"))] }),
    ] },
  { name: "one that is not on the map leaves the mark to its session", want: [["a", "core", "needs-you", []], ["b", "core", "needs-you", []]], unplaced: [],
    sessions: [
      session("a", "needs_you", { ...read("core/x.rs"), asker: { agent: "w1", since: 1 }, agents: [worker("w1", read("stray.txt"))] }),
      session("b", "needs_you", { ...read("core/x.rs"), asker: { agent: "w2", since: 1 }, agents: [worker("w2", { ...read("ui/w.ts"), last_event_at: now - 3 * hour })] }),
    ] },
  { name: "neither on the map: the session is counted as not on the map", want: [["a/w2", "hook", "reading", []]], unplaced: ["a"],
    sessions: [session("a", "needs_you", { asker: { agent: "w1", since: 1 }, agents: [worker("w1"), worker("w2", read("hook/h.rs"))] })] },
  // Another map: the path that placed an agent places it again.
  { name: "a part merged, split or moved takes its agents along, by the path that placed each", kept: { a: "core/x.rs" }, placed: { "core/x.rs": ["server"], "ui/w.ts": ["hook"], "stray.txt": [] },
    want: [["a", "server", "reading", []], ["b", "hook", "reading", []]], sessions: [session("a", "running", read("stray.txt")), session("b", "running", read("ui/w.ts"))] },
  { name: "a part the shown map does not have holds nobody", placed: { "core/x.rs": ["gone"] }, want: [], sessions: [session("a", "running", read("core/x.rs"))] },
  { name: "a path named like an Object member places by the answer alone", placed: { constructor: ["core"] }, want: [["a", "core", "reading", []]], sessions: [session("a", "running", read("constructor")), session("b", "running", read("toString"))] },
];

test("each agent at work stands on the part of its last change, else of its last read, with the look of its state", () => {
  const got = standingCases.map(({ name, sessions, kept = {}, placed: given = placed, inProject = here }) => {
    const { agents, unplaced } = standing(sessions, given, kept, now, order, inProject);
    const seen = agents.map((one) => [one.subagent ? `${one.session.id}/${one.subagent.id}` : one.session.id, one.part, one.look, one.files.filter((file) => file.part === one.part).map((file) => file.path)]);
    return [name, seen, unplaced.map((one) => one.id)];
  });
  assert.deepEqual(got, standingCases.map(({ name, want, unplaced = [] }) => [name, want, unplaced]));
  for (const { name, sessions, kept = {}, keeps } of standingCases) if (keeps) assert.deepEqual(standing(sessions, placed, kept, now, order, here).kept, keeps, name);
});

test("a session that left the map comes back at its next prompt where it stood", () => {
  const at = (kept, state, extra) => standing([session("a", state, extra)], placed, kept, now, order, here);
  const stood = at({}, "running", edited("core/x.rs"));
  const seen = at(stood.kept, "your_turn", edited("stray.txt"));
  assert.deepEqual(seen.agents, []);
  assert.deepEqual(at(seen.kept, "running", read("stray.txt")).agents.map((one) => [one.part, one.look]), [["core", "reading"]]);
});

// What a plate shows: a part's agents, or a closed zone's, whose parts' agents all stand on its plate (#1562).
test("a plate has the agents of its parts, each with its files there", () => {
  const { agents } = standing([
    session("a", "running", { ...edited("core/x.rs"), agents: [worker("w1", read("ui/w.ts")), worker("w2", read("core/y.rs"))], turns: [turn(["ui/w.ts", "core/x.rs"])] }),
    session("b", "running", read("core/y.rs")),
    session("c", "needs_you", { ...read("hook/h.rs"), asker: { agent: "w3", since: 1 }, agents: [worker("w3", read("ui/w.ts"))] }),
  ], placed, {}, now, order, here);
  /** @type {{ name: string, parts: string[], want: [string, string, string[]][] }[]} */
  const cases = [
    { name: "a part", parts: ["core"], want: [["a", "editing", ["core/x.rs"]], ["a w2", "reading", []], ["b", "reading", []]] },
    { name: "a part with only subagents, one of them asking", parts: ["window"], want: [["c w3", "needs-you", []], ["a w1", "reading", []]] },
    { name: "the asking subagent's session does not ask", parts: ["hook"], want: [["c", "reading", []]] },
    { name: "a closed zone", parts: ["core", "window"], want: [["c w3", "needs-you", []], ["a", "editing", ["ui/w.ts", "core/x.rs"]], ["a w1", "reading", []], ["a w2", "reading", []], ["b", "reading", []]] },
    { name: "nobody there", parts: ["server"], want: [] },
  ];
  for (const { name, parts, want } of cases) assert.deepEqual(agentsOn(agents, parts).map((one) => [one.key, one.look, one.files]), want, name);
});

// Who has which seat (spec #1556, "Several agents on one part"), as sequences: each step is who stands on the part, in `agentsOn`'s order
// ("b!" needs the user), and how many seats it has room for, and what it leaves: the seats from the right corner leftwards, then the count.
test("the first to come has the corner, a seat is kept until its agent leaves, and one that needs you does not wait while another could", () => {
  // A 92 px plate with 24 px avatars.
  const narrow = seatRoom(92, 24);
  /** @type {{ name: string, steps: [string, number, string][] }[]} */
  const cases = [
    { name: "arrivals take the next seat, then the count, and move nobody", steps: [["a", 3, "a"], ["a b", 3, "a b"], ["a b c", 3, "a b c"], ["a b c d", 3, "a b c +d"], ["a b c d e", 3, "a b c +d e"]] },
    { name: "one that arrives first in the session list's order is seated last all the same", steps: [["b", 3, "b"], ["a b", 3, "b a"], ["c! a b", 3, "b a c"]] },
    { name: "with nobody waiting the others close up", steps: [["a b c", 3, "a b c"], ["b c", 3, "b c"], ["c", 3, "c"]] },
    { name: "with somebody waiting the free seat is theirs, first come first, and nobody else moves", steps: [["a b c d e", 3, "a b c +d e"], ["b c d e", 3, "d b c +e"], ["b d e", 3, "d b e"]] },
    { name: "a leaver and an arriver in one update: the arriver takes the free seat", steps: [["a b c", 3, "a b c"], ["b c d", 3, "d b c"]] },
    { name: "the same with somebody waiting: the one who waits has it, and the arriver waits", steps: [["a b c d", 3, "a b c +d"], ["a c d e", 3, "a d c +e"]] },
    { name: "one in the count that comes to need you takes the seat beside the count, whose agent waits first", steps: [["a b c d e", 3, "a b c +d e"], ["e! a b c d", 3, "a b e +c d"], ["a b c d e", 3, "a b e +c d"], ["b c d e", 3, "c b e +d"]] },
    { name: "two at once take the two seats beside it", steps: [["a b c d e", 3, "a b c +d e"], ["d! e! a b c", 3, "a e d +b c"]] },
    { name: "one that has a seat keeps it when it needs you", steps: [["a b c d", 3, "a b c +d"], ["a! b c d", 3, "a b c +d"]] },
    { name: "it takes no seat from another that needs you", steps: [["a b c d", 3, "a b c +d"], ["c! d! a b", 3, "a d c +b"]] },
    { name: "when every seated agent needs you, one more waits, and has the next free seat before those who came first", steps: [["a! b! c!", 3, "a b c"], ["a! b! c! d e", 3, "a b c +d e"], ["a! b! c! e! d", 3, "a b c +d e"], ["a! c! e! d", 3, "a e c +d"]] },
    { name: "a free seat goes to one that needs you before those who came first", steps: [["a b c d e", 3, "a b c +d e"], ["e! a c d", 3, "a e c +d"]] },
    { name: "a part that gets narrower keeps the first seats, and wider again gives the others theirs back", steps: [["a b c", 3, "a b c"], ["a b c", 1, "a +b c"], ["a b c", 2, "a b +c"], ["a b c", 3, "a b c"]] },
    { name: "on a part too narrow for three and a count, an arrival that needs the count moves nobody", steps: [["a b", narrow, "a b"], ["a b c", narrow, "a b +c"], ["a b c d", narrow, "a b +c d"]] },
    { name: "one that needs you keeps a seat as the part gets narrower", steps: [["a b c", 3, "a b c"], ["c! a b", 2, "a c +b"], ["c! a b", 1, "c +a b"], ["c! a b", 3, "c a b"]] },
    { name: "one that ends while it waits is gone from the count, and comes back last", steps: [["a b c d e", 3, "a b c +d e"], ["a b c e", 3, "a b c +e"], ["a b c d e", 3, "a b c +e d"]] },
    { name: "everybody leaves, and the next one has the corner", steps: [["a b", 3, "a b"], ["", 3, ""], ["b a", 3, "b a"]] },
  ];
  for (const { name, steps } of cases) {
    /** @type {import("../../dist/map-live.js").Seats | undefined} */
    let seats;
    for (const [i, [who, room, want]] of steps.entries()) {
      seats = seated(seats, who.split(" ").filter(Boolean).map((one) => ({ key: one.replace("!", ""), look: one.endsWith("!") ? "needs-you" : "reading" })), room);
      assert.equal([...seats.seats, ...(seats.waiting.length ? [`+${seats.waiting.join(" ")}`] : [])].join(" "), want, `${name}, step ${i + 1}`);
    }
  }
});

// The prototype's measures: 33 px avatars 3 px apart, a count 28 px wide, on a plate 147 px wide on screen (1440 px wide), 129 at 1280 and
// 92 on a map of 28 parts, whose avatars are 24.
test("a part has room for three and a count, a narrow one for fewer, and any part for one", () => {
  const cases = [[147, 33, 3], [129, 29, 3], [92, 24, 2], [40, 24, 1], [0, 24, 1]];
  assert.deepEqual(cases.map(([width, size]) => [width, size, seatRoom(width, size)]), cases);
});

// The file pixels of a part: one a file its agents changed in their current work, wherever each stands now, in the colour of the one that
// changed it last, kept in the order they first showed.
test("a part has a pixel for each file changed there, by the agent that changed it last, and a finished agent's are done", () => {
  const at = (path, time) => ({ last_touch: { path: `/w/p/${path}`, changed: true, at: time } });
  const a = session("a", "running", { ...at("ui/w.ts", 5), agents: [worker("w1", at("core/y.rs", 3))], turns: [turn(["core/x.rs", "ui/w.ts", ["core/y.rs", "w1"]])] });
  const shows = (sessions, parts, before = []) => {
    const { agents } = standing(sessions, placed, {}, now, order, here);
    return pixelsOn(agents, parts, before, lastChangers(agents)).map((one) => [one.path, one.agent.key, one.done]);
  };
  assert.deepEqual(shows([a], ["core"]), [["core/x.rs", "a", false], ["core/y.rs", "a w1", false]], "a left core, and its file is still changed there");
  assert.deepEqual(shows([a], ["hook"]), []);
  assert.deepEqual(shows([a], ["core", "window"]).length, 3, "a closed zone has its parts'");
  // Another session changes core/x.rs after a did, and needs the user, so it is listed first: the colour changes, the order does not.
  const b = session("b", "needs_you", { ...at("core/x.rs", 9), turns: [turn(["core/x.rs", "core/y.rs"])] });
  assert.deepEqual(shows([a, b], ["core"], ["core/x.rs", "core/y.rs"]), [["core/x.rs", "b", false], ["core/y.rs", "a w1", false]]);
  assert.deepEqual(shows([a, b], ["core"], ["core/y.rs", "core/gone.rs"]), [["core/y.rs", "a w1", false], ["core/x.rs", "b", false]], "a file gone leaves no gap");
  assert.deepEqual(shows([{ ...b, state: "your_turn", unseen: true }], ["core"]).map(([, , done]) => done), [true, true]);
});

test("the not placed line counts only the unplaced sessions that need you, and is absent with none (#694)", () => {
  const of = (...states) => states.map((state) => ({ state }));
  assert.equal(notPlacedLine([]), null);
  // Unseen Your turn and Idle sessions, and Running ones, that place no part get no line.
  assert.equal(notPlacedLine(of("your_turn", "your_turn", "your_turn", "your_turn", "your_turn", "idle", "idle")), null);
  assert.equal(notPlacedLine(of("running")), null);
  assert.equal(notPlacedLine(of("needs_you")), "1 needs you \u00B7 not on the map");
  assert.equal(notPlacedLine(of("running", "needs_you", "needs_you")), "2 need you \u00B7 not on the map");
});

test("the not placed line's press opens the next unplaced needs-you session after the open one, wrapping (#694)", () => {
  const list = [session("a", "needs_you"), session("r", "running"), session("b", "needs_you"), session("c", "needs_you")];
  assert.equal(notPlacedTarget(list, null), "a");
  assert.equal(notPlacedTarget(list, "a"), "b");
  assert.equal(notPlacedTarget(list, "b"), "c");
  // Wraps past the last one.
  assert.equal(notPlacedTarget(list, "c"), "a");
  // An open session that is not one of them (a Running one, or one placed on a part) leaves no place to start from: the first.
  assert.equal(notPlacedTarget(list, "r"), "a");
  assert.equal(notPlacedTarget(list, "elsewhere"), "a");
  // With one, it opens that one even while it is open.
  assert.equal(notPlacedTarget([list[0]], "a"), "a");
  assert.equal(notPlacedTarget([], null), null);
});
