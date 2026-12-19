// The live link's rules (spec danielrispler/plotkeeper#549, ticket #559): per-path placement, the 7-day cut, the footprint, the marked rule and
// the spotlit session, run on the `tsc` output.
import { test } from "node:test";
import assert from "node:assert/strict";
import { footprint, footprintNote, homePart, spotlightView, marked, notPlacedLine, notPlacedTarget, placeGroups, rollBadge, sessionBadges, sessionHere, spotlit, turnLight, oldTurn, OLD_TURN } from "../../dist/map-live.js";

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

// Session badges (#562, spec #999): one badge per part, counting the sessions whose now touches it.
const here = () => true;
const counts = (byPart) => Object.fromEntries(Object.entries(byPart).map(([part, badge]) => [part, badge.rows.map((row) => row.session.id)]));

// Each row: the sessions (in the session list's order), what `sessionBadges` makes of them as the sessions on each part, the subagents listed
// under each session there (`rows`, keyed "part/session"), the parts whose badge carries the accent and the ids of the not placed sessions.
const on = () => turn(["core/x.rs"]);
const asks = { agent: "w1", since: 1 };
/** @type {{ name: string, sessions: import("../../dist/types.js").Session[], inProject?: (project: string) => boolean, parts: Record<string, string[]>, rows?: Record<string, string[]>, accent?: string[], notPlaced?: string[] }[]} */
const badgeCases = [
  { name: "a session counts once with its Workers, and a Worker-only part counts the Worker's session",
    sessions: [session("a", "running", { agents: [worker("w1"), worker("w2")], turns: [turn(["hook/h.rs"], 2 * day), turn(["core/x.rs", ["core/y.rs", "w1"], ["ui/w.ts", "w2"]])] })],
    parts: { core: ["a"], window: ["a"] }, rows: { "core/a": ["w1"], "window/a": ["w2"] } },
  { name: "its own files, credited to its agent's name or to no call, and its running Workers' count, never a finished Worker's",
    sessions: [session("a", "running", { agents: [worker("w1"), worker("w2", { status: "completed" })], turns: [turn(["core/x.rs", ["core/y.rs", null], ["ui/w.ts", "w1"], ["server/s.rs", "w2"]])] })],
    parts: { core: ["a"], window: ["a"] }, rows: { "core/a": [], "window/a": ["w1"] } },
  { name: "Running, Needs you and Unseen sessions count; a seen Your turn or Idle, an Ended and another project's do not",
    sessions: [
      session("run", "running", { turns: [on()] }), session("ask", "needs_you", { turns: [on()] }),
      session("new", "your_turn", { unseen: true, turns: [on()] }), session("rest", "idle", { unseen: true, turns: [on()] }),
      session("seen", "your_turn", { turns: [on()] }), session("calm", "idle", { turns: [on()] }),
      session("done", "ended", { unseen: true, turns: [on()] }), session("away", "running", { cwd: "/w/p", project: "/elsewhere", turns: [on()] }),
    ],
    inProject: (project) => project === "/w/p",
    // Needs you first, then the order given (the session list's).
    parts: { core: ["ask", "run", "new", "rest"] }, accent: ["core"], notPlaced: [] },
  { name: "a badge carries the accent when any of its sessions needs you, a Worker's ask included, on a Worker-only part too",
    sessions: [session("b", "running", { turns: [turn(["core/x.rs", "ui/w.ts"])] }), session("a", "needs_you", { agents: [worker("w1")], asker: asks, turns: [turn([["ui/w.ts", "w1"]])] })],
    parts: { core: ["b"], window: ["a", "b"] }, accent: ["window"] },
  { name: "a closed zone's parts' sessions in order, Needs you first, then the session list's",
    sessions: [
      session("a", "running", { agents: [worker("w1")], turns: [turn(["ui/w.ts", ["core/y.rs", "w1"]])] }),
      session("b", "running", { turns: [on()] }), session("c", "needs_you", { turns: [turn(["ui/w.ts"])] }),
    ],
    parts: { core: ["a", "b"], window: ["c", "a"] }, accent: ["window"] },
  { name: "the not placed sessions are the marked ones, Unseen included, whose now touches no part, once each; a placed one is on its badge",
    sessions: [
      session("none", "running", { turns: [turn([])] }),
      session("stray", "needs_you", { agents: [worker("w1")], turns: [turn(["stray.txt", ["docs/a.md", "w1"]])] }),
      session("unseen", "idle", { unseen: true, turns: [turn(["docs/a.md"])] }),
      session("codex", "running", { capabilities: { turn_trees: false } }),
      // An earlier turn's part does not place the session.
      session("before", "your_turn", { unseen: true, turns: [turn(["core/x.rs"], day), turn([])] }),
      session("placed", "running", { turns: [on()] }),
      // A Needs-you session whose latest turn places a part is on its badge, not on the line (#694).
      session("badged", "needs_you", { turns: [on()] }),
      session("seen", "idle", { turns: [turn([])] }),
    ],
    parts: { core: ["badged", "placed"] }, notPlaced: ["stray", "none", "unseen", "codex", "before"] },
  // The new rows (spec #999).
  { name: "a seen Your turn session with a running background subagent badges its spawning turn's parts, in normal colours",
    sessions: [session("a", "your_turn", { agents: [worker("w1", { turn: 0 })], turns: [turn(["core/x.rs", ["ui/w.ts", "w1"]])] })],
    parts: { core: ["a"], window: ["a"] }, rows: { "core/a": [], "window/a": ["w1"] }, accent: [], notPlaced: [] },
  { name: "a wake-up turn becoming the latest keeps the spawning turn's parts badged while another subagent runs, a finished sibling's included",
    sessions: [session("a", "your_turn", { agents: [worker("w1", { status: "completed", turn: 0 }), worker("w2", { turn: 0 })], turns: [turn([["core/x.rs", "w1"], ["ui/w.ts", "w2"]], day), turn(["server/s.rs"])] })],
    parts: { core: ["a"], window: ["a"], server: ["a"] }, rows: { "core/a": [], "window/a": ["w2"], "server/a": [] } },
  { name: "the latest turn spawned A and B and A finished: A's parts stay lit",
    sessions: [session("a", "your_turn", { agents: [worker("wa", { status: "completed", turn: 0 }), worker("wb", { turn: 0 })], turns: [turn([["core/x.rs", "wa"], ["ui/w.ts", "wb"]])] })],
    parts: { core: ["a"], window: ["a"] }, rows: { "core/a": [], "window/a": ["wb"] } },
  { name: "the latest turn spawned A and B and A finished: A's parts stay lit after a wake-up turn opens",
    sessions: [session("a", "your_turn", { agents: [worker("wa", { status: "completed", turn: 0 }), worker("wb", { turn: 0 })], turns: [turn([["core/x.rs", "wa"], ["ui/w.ts", "wb"]], day), turn([])] })],
    parts: { core: ["a"], window: ["a"] } },
  { name: "a seen Your turn session whose only running subagent has turn null shows no badge",
    sessions: [session("a", "your_turn", { agents: [worker("w1", { turn: null })], turns: [turn([["ui/w.ts", "w1"]])] })], parts: {} },
  { name: "a running subagent with no events for 2 hours stops counting",
    sessions: [session("a", "your_turn", { agents: [worker("w1", { turn: 0, last_event_at: now - 2 * hour - 1000 })], turns: [turn([["ui/w.ts", "w1"]])] })], parts: {} },
  { name: "a running subagent with no events for exactly 2 hours stops counting, as Idle starts",
    sessions: [session("a", "your_turn", { agents: [worker("w1", { turn: 0, last_event_at: now - 2 * hour })], turns: [turn([["ui/w.ts", "w1"]])] })], parts: {} },
  { name: "a running subagent with no events for just under 2 hours still counts",
    sessions: [session("a", "your_turn", { agents: [worker("w1", { turn: 0, last_event_at: now - 2 * hour + 60e3 })], turns: [turn([["ui/w.ts", "w1"]])] })], parts: { window: ["a"] } },
  { name: "a subagent that never had an event counts from its start",
    sessions: [session("a", "your_turn", { agents: [worker("w1", { turn: 0, started_at: now - 3 * hour })], turns: [turn([["ui/w.ts", "w1"]])] })], parts: {} },
  { name: "a Needs-you session whose latest turn touches no part, but whose spawning turn does, is badged and not on the line",
    sessions: [session("a", "needs_you", { agents: [worker("w1", { turn: 0 })], turns: [turn([["ui/w.ts", "w1"]], day), turn([])] })],
    parts: { window: ["a"] }, accent: ["window"], notPlaced: [] },
  { name: "once every subagent of a spawning turn that is not the latest has finished, its parts go out",
    sessions: [session("a", "running", { agents: [worker("w1", { status: "completed", turn: 0 })], turns: [turn([["ui/w.ts", "w1"]], day), turn(["core/x.rs"])] })],
    parts: { core: ["a"] } },
  { name: "a file credited to nobody in a now turn lights under the session row only",
    sessions: [session("a", "your_turn", { agents: [worker("w1", { turn: 0 })], turns: [turn([["core/x.rs", null], ["ui/w.ts", "w1"]])] })],
    parts: { core: ["a"], window: ["a"] }, rows: { "core/a": [], "window/a": ["w1"] } },
  { name: "a running Helper credited on the part gets its own row",
    sessions: [session("a", "your_turn", { agents: [helper("h1", { turn: 0 }), worker("w1", { turn: 0 })], turns: [turn([["core/x.rs", "h1"], ["ui/w.ts", "w1"]])] })],
    parts: { core: ["a"], window: ["a"] }, rows: { "core/a": ["h1"], "window/a": ["w1"] } },
  { name: "an Ended session with a subagent still running shows no badge",
    sessions: [session("a", "ended", { agents: [worker("w1", { turn: 0 })], turns: [turn([["ui/w.ts", "w1"]])] })], parts: {} },
  { name: "a spawning turn older than the cut stays out",
    sessions: [session("a", "your_turn", { agents: [worker("w1", { turn: 0 })], turns: [turn([["ui/w.ts", "w1"]], 8 * day), turn([])] })], parts: {} },
  { name: "Needs you still accents, with a background subagent running",
    sessions: [session("a", "needs_you", { agents: [worker("w1", { turn: 0 })], turns: [turn(["core/x.rs", ["ui/w.ts", "w1"]])] }), session("b", "your_turn", { agents: [worker("w2", { turn: 0 })], turns: [turn([["core/y.rs", "w2"]])] })],
    parts: { core: ["a", "b"], window: ["a"] }, accent: ["core", "window"] },
];

test("a badge counts the sessions whose now touched the part, each once with the subagents credited there", () => {
  const cases = badgeCases;
  const seen = cases.map(({ name, sessions, inProject }) => {
    const { byPart, notPlaced } = sessionBadges(sessions, placed, now, inProject ?? here);
    return { name, parts: counts(byPart), byPart, notPlaced: notPlaced.map((one) => one.id) };
  });
  assert.deepEqual(seen.map(({ name, parts }) => [name, parts]), cases.map(({ name, parts }) => [name, parts]));
  cases.forEach(({ name, rows, accent, notPlaced }, i) => {
    const { byPart } = seen[i];
    if (rows) assert.deepEqual(Object.fromEntries(Object.entries(byPart).flatMap(([part, badge]) => badge.rows.map((row) => [`${part}/${row.session.id}`, row.subagents.map((each) => each.id)]))), rows, name);
    if (accent) assert.deepEqual(Object.keys(byPart).filter((part) => byPart[part].accent), accent, name);
    if (notPlaced) assert.deepEqual(seen[i].notPlaced, notPlaced, name);
  });
  // A line follows: only the unplaced sessions that need Daniel are said (#694).
  assert.equal(notPlacedLine(seen[5].notPlaced.map((id) => cases[5].sessions.find((one) => one.id === id))), "1 needs you \u00B7 not on the map");
});

// A closed zone's badge (#843): the sessions of its parts' badges, each once, with their subagents on any of the parts.
test("a closed zone's badge holds each of its parts' sessions once, with their subagents there, Needs you first, then the session list's order", () => {
  const w = (id, extra) => worker(id, { turn: 0, ...extra });
  /** @type {{ name: string, sessions: import("../../dist/types.js").Session[], parts: string[], want: [string, string[]][] | undefined, accent?: boolean }[]} */
  const cases = [
    { name: "a session on two parts counts once, with its Worker on one of them",
      sessions: [
        session("a", "running", { agents: [worker("w1")], turns: [turn(["ui/w.ts", ["core/y.rs", "w1"]])] }),
        session("b", "running", { turns: [turn(["core/x.rs"])] }), session("c", "needs_you", { turns: [turn(["ui/w.ts"])] }),
      ],
      parts: ["core", "window"], want: [["c", []], ["a", ["w1"]], ["b", []]], accent: true },
    { name: "in either order of the parts",
      sessions: [
        session("a", "running", { agents: [worker("w1")], turns: [turn(["ui/w.ts", ["core/y.rs", "w1"]])] }),
        session("b", "running", { turns: [turn(["core/x.rs"])] }), session("c", "needs_you", { turns: [turn(["ui/w.ts"])] }),
      ],
      parts: ["window", "core"], want: [["c", []], ["a", ["w1"]], ["b", []]], accent: true },
    { name: "no part has a badge", sessions: [], parts: ["core", "window"], want: undefined },
    // The new rows (spec #999): a subagent on two parts of the zone is listed once, each of two on its own part both.
    { name: "a subagent credited on two parts is listed once, Worker and Helper alike",
      sessions: [session("a", "your_turn", { agents: [w("w1"), helper("h1", { turn: 0 })], turns: [turn([["core/x.rs", "w1"], ["ui/w.ts", "w1"], ["core/y.rs", "h1"]])] })],
      parts: ["core", "window"], want: [["a", ["w1", "h1"]]], accent: false },
  ];
  const got = cases.map(({ name, sessions, parts }) => {
    const { byPart } = sessionBadges(sessions, placed, now, here);
    const badge = rollBadge(parts.map((part) => byPart[part]));
    return [name, badge ? badge.rows.map((row) => [row.session.id, row.subagents.map((each) => each.id)]) : undefined, badge?.accent];
  });
  assert.deepEqual(got, cases.map(({ name, want, accent }) => [name, want, want ? accent : undefined]));
});

// The home part (#562): where the spotlit session's line sits. Each row: the session, the map's reading order, the home part it gets, and
// the chips' parts where the row says them (the home is always one of them).
test("the home part is a Running session's in-flight edit's part, else the part with most counted files, a tie to reading order", () => {
  const order = ["window", "server", "core", "hook"];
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
  const order = ["window", "server", "core", "hook"];
  const others = [
    session("b", "running", { turns: [turn(["core/x.rs", "hook/h.rs"])] }),
    session("c", "needs_you", { turns: [turn(["server/s.rs"])] }),
  ];
  const hookOnly = [session("b", "running", { turns: [turn(["hook/h.rs"])] })];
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
    const { byPart } = sessionBadges(rest, placed, now, here);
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
