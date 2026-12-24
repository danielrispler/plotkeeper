// The live link's rules (spec danielrispler/plotkeeper#549, ticket #559): per-path placement, the 7-day cut, the footprint, the marked rule and
// the spotlit session, run on the `tsc` output.
import { test } from "node:test";
import assert from "node:assert/strict";
import { footprint, footprintNote, homePart, spotlightView, marked, notPlacedLine, notPlacedTarget, placeGroups, agentsOn, badgeOf, standing, sessionHere, spotlit, turnLight, oldTurn, OLD_TURN } from "../../dist/map-live.js";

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
  assert.deepEqual(got, standingCases.map(({ name, want, unplaced }, i) => [name, want, unplaced ?? got[i][2]]));
  for (const { name, sessions, kept = {}, keeps } of standingCases) if (keeps) assert.deepEqual(standing(sessions, placed, kept, now, order, here).kept, keeps, name);
});

test("a session that left the map comes back at its next prompt where it stood", () => {
  const at = (kept, state, extra) => standing([session("a", state, extra)], placed, kept, now, order, here);
  const stood = at({}, "running", edited("core/x.rs"));
  const seen = at(stood.kept, "your_turn", edited("stray.txt"));
  assert.deepEqual(seen.agents, []);
  assert.deepEqual(at(seen.kept, "running", read("stray.txt")).agents.map((one) => [one.part, one.look]), [["core", "reading"]]);
});

// What a plate shows: a part's agents, or a closed zone's, whose parts' agents all stand on its plate (#1562), and the count badge they make.
test("a plate has the agents of its parts, each with its files there, and its badge counts their sessions once", () => {
  const { agents } = standing([
    session("a", "running", { ...edited("core/x.rs"), agents: [worker("w1", read("ui/w.ts")), worker("w2", read("core/y.rs"))], turns: [turn(["ui/w.ts", "core/x.rs"])] }),
    session("b", "running", read("core/y.rs")),
    session("c", "needs_you", { ...read("hook/h.rs"), asker: { agent: "w3", since: 1 }, agents: [worker("w3", read("ui/w.ts"))] }),
  ], placed, {}, now, order, here);
  /** @type {{ name: string, parts: string[], want: [string, string, string[]][], badge: [string, string[], boolean][] | undefined }[]} */
  const cases = [
    { name: "a part", parts: ["core"], want: [["a", "editing", ["core/x.rs"]], ["a w2", "reading", []], ["b", "reading", []]], badge: [["a", ["w2"], false], ["b", [], false]] },
    { name: "a part with only subagents, one of them asking", parts: ["window"], want: [["c w3", "needs-you", []], ["a w1", "reading", []]], badge: [["c", ["w3"], true], ["a", ["w1"], false]] },
    { name: "the asking subagent's session carries no accent", parts: ["hook"], want: [["c", "reading", []]], badge: [["c", [], false]] },
    { name: "a closed zone", parts: ["core", "window"], want: [["c w3", "needs-you", []], ["a", "editing", ["ui/w.ts", "core/x.rs"]], ["a w1", "reading", []], ["a w2", "reading", []], ["b", "reading", []]],
      badge: [["c", ["w3"], true], ["a", ["w1", "w2"], false], ["b", [], false]] },
    { name: "nobody there", parts: ["server"], want: [], badge: undefined },
  ];
  for (const { name, parts, want, badge } of cases) {
    const on = agentsOn(agents, parts);
    assert.deepEqual(on.map((one) => [one.key, one.look, one.files]), want, name);
    const made = badgeOf(on);
    assert.deepEqual(made?.rows.map((row) => [row.session.id, row.subagents.map((each) => each.id), row.asks]), badge, name);
    if (made) assert.equal(made.accent, badge?.some(([, , asking]) => asking), name);
  }
});

// The home part (#562): where the spotlit session's line sits. Each row: the session, the map's reading order, the home part it gets, and
// the chips' parts where the row says them (the home is always one of them).
test("the home part is a Running session's in-flight edit's part, else the part with most counted files, a tie to reading order", () => {
  const turns = [turn(["core/x.rs", "core/y.rs", "server/s.rs"])];
  const tie = [turn(["core/x.rs", ["ui/w.ts", "w1"], "server/s.rs"])];
  const done = [turn(["core/x.rs", ["server/s.rs", "w2"]])];
  /** @type {{ name: string, s: import("../../dist/types.js").Session, order?: string[], want: string | null, chips?: string[] }[]} */
  const cases = [
    { name: "Running with an edit in flight in a part: that part, though core holds more files", want: "hook",
      s: session("a", "running", { turns, last_step: { tool: "Edit", detail: "/w/p/hook/h.rs" } }) },
    { name: "an in-flight file no part owns falls through to most files", want: "core",
      s: session("a", "running", { turns, last_step: { tool: "Write", detail: "/w/p/stray.txt" } }) },
    { name: "a stale last edit of a session that is not Running falls through too", want: "core",
      s: session("a", "needs_you", { turns, last_step: { tool: "Edit", detail: "/w/p/hook/h.rs" } }) },
    { name: "a tie goes to the map's reading order", want: "window", s: session("a", "running", { agents: [worker("w1")], turns: tie }) },
    { name: "a tie goes to the map's reading order, another order", want: "server", order: ["server", "core", "window"], s: session("a", "running", { agents: [worker("w1")], turns: tie }) },
    // A finished Worker's files count no more than they do for the chips, so the home is always one of the chips' parts (outside review).
    { name: "a finished Worker's files do not count", want: "core", chips: ["core"], s: session("a", "running", { agents: [worker("w2", { status: "completed" })], turns: done }) },
    { name: "no part: no home", want: null, s: session("a", "running", { turns: [turn(["stray.txt"])] }) },
    // The new row (spec #999): the home follows the files of every now turn, not the latest turn's alone.
    { name: "the home follows the now turns' files, a wake-up turn's included", want: "core", chips: ["core", "server", "hook"],
      s: session("a", "your_turn", { agents: [worker("w1", { turn: 0 })], turns: [turn(["core/x.rs", "core/y.rs", ["server/s.rs", "w1"]], day), turn(["hook/h.rs"])] }) },
    { name: "a path in two now turns counts once", want: "core", order: ["core", "window"],
      s: session("a", "your_turn", { agents: [worker("w1", { turn: 0 })], turns: [turn([["ui/w.ts", "w1"], ["core/x.rs", "w1"]], day), turn(["ui/w.ts"])] }) },
  ];
  assert.deepEqual(cases.map(({ name, s, order: given }) => [name, homePart(s, placed, now, given ?? order)]), cases.map(({ name, want }) => [name, want]));
  for (const { name, s, chips } of cases) if (chips) assert.deepEqual(spotlightView({}, s, placed, now, order).chips.sort(), chips.sort(), name);
});

// The spotlight's view (#562): each row a spotlit session (null for none), the badges' sessions the others make, and what the view says.
test("a spotlit session's chips replace its badges on its now parts; the other badges dim, a Needs-you one stays full", () => {
  const others = [session("b", "running", read("core/x.rs")), session("d", "running", read("hook/h.rs")), session("c", "needs_you", read("server/s.rs"))];
  const hookOnly = [session("b", "running", read("hook/h.rs"))];
  /** @type {{ name: string, spot: import("../../dist/types.js").Session | null, others: import("../../dist/types.js").Session[], want: { chips: string[], home: string | null, dimmed: string[] } }[]} */
  const cases = [
    // Core's badge gives way to the chip; hook dims; server needs you and stays full.
    { name: "the latest turn's parts get chips, the badges of the rest dim but a Needs-you one", others, want: { chips: ["core", "window"], home: "core", dimmed: ["hook"] },
      spot: session("a", "idle", { turns: [turn(["server/s.rs"], 2 * day), turn(["core/x.rs", "core/y.rs", "ui/w.ts"])] }) },
    { name: "with no spotlit session nothing changes", spot: null, others, want: { chips: [], home: null, dimmed: [] } },
    { name: "a session with no part in its latest turn has no chip and no home, and still dims the badges", others: hookOnly, want: { chips: [], home: null, dimmed: ["hook"] },
      spot: session("a", "ended", { turns: [turn(["core/x.rs"], 3 * day), turn([])] }) },
    // The new row (spec #999): the chips follow the now turns.
    { name: "the chips follow the now turns, a spawning turn that is not the latest included", others: hookOnly, want: { chips: ["core", "window"], home: "window", dimmed: ["hook"] },
      spot: session("a", "your_turn", { agents: [worker("w1", { turn: 0 })], turns: [turn(["core/x.rs", ["ui/w.ts", "w1"]], day), turn([])] }) },
  ];
  const got = cases.map(({ name, spot, others: rest }) => {
    const { agents } = standing(rest, placed, {}, now, order, here);
    const byPart = Object.fromEntries(order.flatMap((part) => { const badge = badgeOf(agentsOn(agents, [part])); return badge ? [[part, badge]] : []; }));
    const view = spotlightView(byPart, spot, placed, now, order);
    return [name, { ...view, chips: view.chips.sort() }];
  });
  assert.deepEqual(got, cases.map(({ name, want }) => [name, want]));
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
