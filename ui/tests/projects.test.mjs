// The projects the page groups its sessions by (#97, #326): a session's project folder, the core's (spec #659), never derived from its
// folder on the page. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { holdGroups, knownProjects, listedProjects, projectGone, projectGroups, selectedProject, sessionProjectName, sidebarOrder } from "../../dist/projects.js";
import { studio } from "../../dist/state.js";

// A session with only the fields the projects read: its project, the core's, and its folder, which a `cd` moves. The project of a
// task's worktree is its main checkout, as the core sets it.
const at = (id, state, cwd, project = cwd.replace(/\/\.claude\/worktrees\/.*/, "")) => /** @type {import("../../dist/types.js").Session} */ ({ id, state, cwd, project });

test("a session's project name is its project's last segment, else ~", () => {
  assert.equal(sessionProjectName(at("a", "idle", "/r/plotkeeper/.claude/worktrees/x")), "plotkeeper");
  assert.equal(sessionProjectName(at("a", "idle", "/")), "~");
});

test("a session whose folder changed stays in the project it started in", () => {
  const groups = projectGroups([at("a", "running", "/r/plotkeeper/ui", "/r/plotkeeper"), at("b", "idle", "/r/other", "/r/plotkeeper"), at("c", "idle", "/r/plotkeeper")]);
  assert.deepEqual(groups.map((g) => [g.key, g.states.flatMap((s) => s.sessions.map((x) => x.id))]), [["/r/plotkeeper", ["a", "b", "c"]]]);
  assert.equal(sessionProjectName(at("a", "idle", "/r/plotkeeper/ui", "/r/plotkeeper")), "plotkeeper");
});

test("one group per repository in listing order, its sessions by state, ended ones left out", () => {
  const groups = projectGroups([
    at("a", "idle", "/r/plotkeeper"),
    at("b", "running", "/r/plotkeeper/.claude/worktrees/x"),
    at("c", "needs_you", "/r/api"),
    at("d", "ended", "/r/api"),
    at("e", "ended", "/r/old"),
  ]);
  assert.deepEqual(groups.map((g) => [g.key, g.name, g.rollup]), [["/r/plotkeeper", "plotkeeper", "running"], ["/r/api", "api", "needs_you"]]);
  assert.deepEqual(groups[0].states.map((s) => [s.state, s.sessions.map((x) => x.id)]), [["running", ["b"]], ["idle", ["a"]]]);
  // An agent that waits for its usage limit to reset works on nothing, so its project's header has no spinner (#1672).
  const waits = Object.assign(at("f", "running", "/r/web"), { transcript: { limit_wait: true } });
  assert.deepEqual([[waits], [waits, at("g", "running", "/r/web")]].map((sessions) => projectGroups(sessions)[0].rollup), [null, "running"]);
});

test("the sidebar's order is project by project, by state", () => {
  const sessions = [at("a", "idle", "/r/p"), at("b", "running", "/r/q"), at("c", "running", "/r/p"), at("d", "ended", "/r/p")];
  assert.deepEqual(sidebarOrder(sessions).map((s) => s.id), ["c", "a", "b"]);
});

test("a saved project with no live session keeps its header, after the projects with sessions", () => {
  const saved = [
    { path: "/r/quiet", gone: false, temporary: false },
    { path: "/r/p", gone: false, temporary: false },
  ];
  const groups = projectGroups([at("a", "running", "/r/p"), at("b", "ended", "/r/quiet"), at("c", "idle", "/r/q")], saved);
  assert.deepEqual(
    groups.map((g) => [g.key, g.states.length, g.gone]),
    [["/r/p", 1, false], ["/r/q", 1, false], ["/r/quiet", 0, false]],
  );
});

// Spec #659: a gone or temporary saved project shows only while it has a live session, and the server still lists it, so a gone one
// comes back with its folder.
test("a gone or temporary saved project is left out unless it has a live session, and a gone one with one says so", () => {
  const saved = [
    { path: "/r/moved", gone: true, temporary: false },
    { path: "/private/tmp/tmp.x1", gone: false, temporary: true },
    { path: "/r/gone-live", gone: true, temporary: false },
    { path: "/tmp/trial", gone: false, temporary: true },
    { path: "/r/quiet", gone: false, temporary: false },
  ];
  const sessions = [at("a", "running", "/r/gone-live"), at("b", "idle", "/tmp/trial"), at("c", "ended", "/r/moved"), at("d", "ended", "/private/tmp/tmp.x1")];
  assert.deepEqual(
    projectGroups(sessions, saved).map((g) => [g.key, g.gone]),
    [["/r/gone-live", true], ["/tmp/trial", false], ["/r/quiet", false]],
  );
  // A session Clear landed hid still makes its project live, so a gone one keeps its header.
  assert.deepEqual(projectGroups([at("a", "idle", "/r/moved")], saved, new Set(["a"])).map((g) => g.key), ["/r/moved", "/r/quiet"]);
  // Its folder back, the gone project shows again.
  assert.deepEqual(projectGroups([], [{ path: "/r/moved", gone: false, temporary: false }]).map((g) => g.key), ["/r/moved"]);
});

// #380's review: Clear landed hides a project's last live sessions from the list, but they are still live, and the server saves the project
// again on their next event, so the project still counts as live: its header offers no Remove project.
test("a project whose only live sessions Clear landed hid shows no sessions and is still live; a saved one with none is not", () => {
  const saved = [{ path: "/r/p", gone: false, temporary: false }, { path: "/r/quiet", gone: false, temporary: false }];
  const groups = projectGroups([at("a", "idle", "/r/p"), at("b", "running", "/r/p/.claude/worktrees/x"), at("c", "ended", "/r/quiet")], saved, new Set(["a", "b"]));
  assert.deepEqual(
    groups.map((g) => [g.key, g.states.length, g.live]),
    [["/r/p", 0, true], ["/r/quiet", 0, false]],
  );
  assert.equal(projectGroups([at("a", "idle", "/r/p")])[0].live, true);
  // Once the clear is written the session itself says so (#1524), and the map's badges, which read this order, leave it out too.
  const cleared = { ...at("a", "needs_you", "/r/p"), off_list: true };
  assert.deepEqual(projectGroups([cleared], saved).map((g) => [g.key, g.states.length, g.rollup, g.live]), [["/r/p", 0, null, true], ["/r/quiet", 0, null, false]]);
  assert.deepEqual(sidebarOrder([cleared, at("b", "idle", "/r/p")]).map((s) => s.id), ["b"]);
});

test("the Map view's projects are the saved ones, and the selected session's is its own", () => {
  studio.projects = [{ path: "/r/p", gone: false, temporary: false }, { path: "/r/gone", gone: true, temporary: false }];
  studio.listed = [at("a", "idle", "/r/p/.claude/worktrees/x"), at("b", "ended", "/r/q")];
  assert.deepEqual(knownProjects(), ["/r/p", "/r/gone"]);
  studio.selection = null;
  assert.equal(selectedProject(), null);
  studio.selection = { session: studio.listed[0], agent: null };
  assert.equal(selectedProject(), "/r/p");
  // A selected session that moved to another folder still opens its project's map.
  studio.selection = { session: at("c", "idle", "/r/q/ui", "/r/p"), agent: null };
  assert.equal(selectedProject(), "/r/p");
});

test("the projects the list shows leave out a gone or temporary one, but for one with a live session", () => {
  studio.projects = [
    { path: "/tmp/a", gone: false, temporary: true },
    { path: "/r/gone", gone: true, temporary: false },
    { path: "/r/p", gone: false, temporary: false },
    { path: "/tmp/b", gone: false, temporary: true },
    { path: "/tmp/c", gone: false, temporary: true },
  ];
  studio.listed = [at("a", "idle", "/tmp/b"), at("b", "ended", "/tmp/c")];
  assert.deepEqual(listedProjects(), ["/r/p", "/tmp/b"]);
});

// #936's review: a Windows folder is one project whichever case each source spelled it in (NTFS ignores it, and the core keeps the case the
// agent's folder had); the saved project's spelling, the server's, names it. A POSIX path keeps its case.
test("one Windows folder is one header and one project whichever case its sessions and saved project used", () => {
  const ids = (groups) => groups.map((g) => [g.key, g.states.flatMap((s) => s.sessions.map((x) => x.id)), g.gone, g.live]);
  const notes = (path, gone = false) => [{ path, gone, temporary: false }];
  const rows = [
    // Two live sessions in a folder with no git, typed in two cases.
    { sessions: [at("a", "idle", "C:/Users/D/notes"), at("b", "running", "C:/users/d/notes")], saved: [], expected: [["C:/Users/D/notes", ["b", "a"], false, true]] },
    // A saved project spelled differently from its live session's.
    { sessions: [at("a", "idle", "C:/users/d/notes")], saved: notes("C:/Users/D/notes"), expected: [["C:/Users/D/notes", ["a"], false, true]] },
    // A gone saved project whose live session spells it differently still says it is gone.
    { sessions: [at("a", "idle", "C:/users/d/notes")], saved: notes("C:/Users/D/notes", true), expected: [["C:/Users/D/notes", ["a"], true, true]] },
    // A POSIX path's case is its own.
    {
      sessions: [at("a", "idle", "/r/Notes"), at("b", "idle", "/r/notes")],
      saved: notes("/r/NOTES"),
      expected: [["/r/Notes", ["a"], false, true], ["/r/notes", ["b"], false, true], ["/r/NOTES", [], false, false]],
    },
  ];
  for (const { sessions, saved, expected } of rows) assert.deepEqual(ids(projectGroups(sessions, saved)), expected, JSON.stringify(sessions));
  studio.projects = notes("C:/Users/D/notes", true);
  studio.listed = [at("a", "idle", "C:/users/d/notes")];
  assert.deepEqual(listedProjects(), ["C:/Users/D/notes"]);
  studio.selection = { session: studio.listed[0], agent: null };
  assert.equal(selectedProject(), "C:/Users/D/notes");
  assert.equal(projectGone("c:/users/d/NOTES"), true);
  studio.projects = notes("/r/Notes", true);
  studio.selection = { session: at("a", "idle", "/r/notes"), agent: null };
  assert.equal(selectedProject(), "/r/notes");
  assert.equal(projectGone("/r/notes"), false);
});

// The held order (spec #659): while the pointer is in the list, the groups and the rows in each keep the last draw's places.
const shown = (groups) => groups.map((g) => [g.key, g.states.map((s) => [s.state, s.sessions.map((x) => [x.id, x.state])])]);

test("while held, a session whose state changed keeps its place, and so does its group, with its new state", () => {
  const last = projectGroups([at("a", "needs_you", "/r/p"), at("b", "running", "/r/p"), at("c", "running", "/r/q"), at("d", "idle", "/r/q")]);
  // a's question was answered and c now needs you: unheld, q's group would go first and c before d's idle group's row.
  const now = projectGroups([at("c", "needs_you", "/r/q"), at("b", "running", "/r/p"), at("a", "running", "/r/p"), at("d", "your_turn", "/r/q")]);
  assert.deepEqual(shown(holdGroups(last, now)), [
    ["/r/p", [["needs_you", [["a", "running"]]], ["running", [["b", "running"]]]]],
    ["/r/q", [["running", [["c", "needs_you"]]], ["idle", [["d", "your_turn"]]]]],
  ]);
});

test("while held, a session no longer listed leaves, and a group with nothing left goes unless it is a saved header", () => {
  const saved = [{ path: "/r/s", gone: false, temporary: false }];
  const last = projectGroups([at("a", "running", "/r/p"), at("b", "running", "/r/p"), at("c", "idle", "/r/q")], saved);
  // b was hidden, c ended: q's group has no live session and is not saved, so it goes; the saved header stays.
  const now = projectGroups([at("a", "running", "/r/p"), at("c", "ended", "/r/q")], saved);
  assert.deepEqual(shown(holdGroups(last, now)), [["/r/p", [["running", [["a", "running"]]]]], ["/r/s", []]]);
});

test("while held, a new session joins the end of its project's group, and a new project the end of the groups", () => {
  const last = projectGroups([at("a", "running", "/r/p"), at("b", "idle", "/r/p"), at("c", "running", "/r/q")]);
  // d and e start in p, needing you and idle; f starts the new project n, which unheld would go first. The new rows come after the
  // held ones in the order they are listed, each in its own state group unless it shares the last one's state.
  const now = projectGroups([at("f", "needs_you", "/r/n"), at("d", "needs_you", "/r/p"), at("a", "running", "/r/p"), at("c", "running", "/r/q"), at("b", "idle", "/r/p"), at("e", "idle", "/r/p")]);
  assert.deepEqual(shown(holdGroups(last, now)), [
    ["/r/p", [["running", [["a", "running"]]], ["idle", [["b", "idle"]]], ["needs_you", [["d", "needs_you"]]], ["idle", [["e", "idle"]]]]],
    ["/r/q", [["running", [["c", "running"]]]]],
    ["/r/n", [["needs_you", [["f", "needs_you"]]]]],
  ]);
});
