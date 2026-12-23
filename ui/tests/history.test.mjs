// History (#94, spec #90): the ended sessions newest first, the search over name, project and branch, idle staying
// in the list and ended leaving it. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { branchOf, drawHistory, historyRows, matches, projectName } from "../../dist/history.js";
import { CLEAR_WINDOW_MS, sidebarSessions } from "../../dist/list-model.js";
import { listOrder, showSessions, startList } from "../../dist/list.js";
import { studio } from "../../dist/state.js";
import { windowBinding } from "../../dist/keys.js";
import { initial } from "../../dist/settings.js";
import { connect, fakeDocument, Live as El, tauri } from "./dom.mjs";

// A session as the core sends it, less the fields History never reads.
/** @param {string} id @param {import("../../dist/types.js").SessionState} state @param {number} last_event_at */
const session = (id, state, last_event_at, extra = {}) => /** @type {import("../../dist/types.js").Session} */ ({
  id, state, last_event_at, name: null, prompt_name: null, cwd: `/w/plotkeeper`, project: "/w/plotkeeper", folder_name: "plotkeeper",
  identity: { issue: null, branch: null, pr: null, worktree: "", name: id }, transcript: { branch: null }, ...extra,
});
const ids = (list) => list.map((s) => s.id);

test("a session is in History, newest first, or in the list, never both: the ended and the cleared are in History", () => {
  const cleared = { off_list: true };
  const all = [
    session("a", "ended", 10), session("b", "idle", 50), session("c", "ended", 30), session("d", "your_turn", 40), session("e", "running", 60),
    session("f", "idle", 20, cleared), session("g", "needs_you", 70, cleared), session("h", "ended", 25, cleared),
  ];
  assert.deepEqual(ids(historyRows(all, "")), ["g", "c", "h", "f", "a"]);
  assert.deepEqual(ids(sidebarSessions(all)), ["b", "d", "e"]);
});

// The page's own list, link and History over one session, s1, its agent still open; `fails` makes a clear fail.
function clearPage() {
  const calls = [];
  const page = { calls, fails: false };
  tauri(calls, (command) => {
    if (page.fails && command === "clear_session") throw new Error("no");
    return null;
  });
  Object.assign(window, { addEventListener() {} });
  const elements = new Map();
  globalThis.document = fakeDocument({
    getElementById: (id) => elements.get(id) ?? elements.set(id, connect(Object.assign(new El("div"), { id, hidden: true }))).get(id),
    body: new El("body"),
  }, El);
  startList({ pressSession() {}, askHide: async () => {}, lastHeadline: () => null, forget() {}, drawn() {} });
  const links = /** @type {any} */ (document.getElementById("history-link"));
  const history = /** @type {any} */ (connect(new El("div")));
  return Object.assign(page, {
    // What the server sends, and the open History drawn from it.
    sent(state, extra = {}) {
      showSessions([session("s1", state, 1, {
        landed: true, off_list: false, unseen: false, agents: [], questions: [], turns: [], blocked_commands: [], transcript: {}, capabilities: { agent: "claude" }, ...extra,
      })]);
      drawHistory(history, studio.listed);
    },
    shows: () => ({ list: ids(listOrder()), link: links.querySelector(".history-link")?.textContent ?? null, history: history.querySelectorAll(".session-row").length, chip: document.getElementById("needs-you")?.textContent }),
    button: () => links.querySelector(".clear-landed"),
    undo: () => /** @type {any} */ (document.getElementById("clear-toast")).querySelector("button").click(),
    written: () => calls.filter(([command]) => command === "clear_session" || command === "delete_session"),
  });
}
const listed = { list: ["s1"], link: null, history: 0, chip: "" };

test("Undo of Clear landed writes nothing, and a commit that fails brings the row back (#1524)", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const page = clearPage();
  page.sent("idle");
  page.button().click();
  page.undo();
  t.mock.timers.tick(CLEAR_WINDOW_MS);
  assert.deepEqual([page.shows(), page.written()], [listed, []]);

  page.fails = true;
  page.button().click();
  t.mock.timers.tick(CLEAR_WINDOW_MS);
  assert.deepEqual(page.shows().list, []);
  await new Promise((done) => setImmediate(done));
  assert.deepEqual(page.shows(), listed);
});

test("Clear landed's commit calls clear_session and moves the row to the open History, until the next prompt (#1524)", (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const page = clearPage();
  page.sent("idle");
  page.button().click();
  t.mock.timers.tick(CLEAR_WINDOW_MS);
  assert.deepEqual(page.written(), [["clear_session", { id: "s1" }]]);
  const cleared = { list: [], link: "History · 1", history: 1, chip: "" };
  page.sent("idle", { off_list: true });
  assert.deepEqual(page.shows(), cleared);
  assert.equal(page.button(), null, "a cleared session is not offered again");
  page.sent("needs_you", { off_list: true });
  assert.deepEqual(page.shows(), cleared, "nothing says it needs you");
  page.sent("running", { landed: false });
  assert.deepEqual(page.shows(), listed, "its next prompt");
});

test("the project is the name of the session's project folder, not of the folder it ended in", () => {
  // The core's project folder names it (spec #659): a task's worktree's main checkout, and the repository a `cd` left.
  const task = { cwd: "/w/Falinks/.claude/worktrees/issue-9-x", project: "/w/Falinks", folder_name: "issue-9-x" };
  const moved = { cwd: "/w/plotkeeper/ui", project: "/w/plotkeeper", folder_name: "ui" };
  assert.equal(projectName(task), "Falinks");
  assert.equal(projectName(moved), "plotkeeper");
  assert.ok(matches(session("m", "ended", 1, moved), "plotkeeper"));
  assert.ok(!matches(session("m", "ended", 1, moved), "ui"));
});

test("the search matches name, project and branch, as a case-insensitive substring", () => {
  const a = session("a", "ended", 1, { name: "Fix the Parser", cwd: "/w/Falinks", project: "/w/Falinks", folder_name: "Falinks", transcript: { branch: "feature/Login" } });
  assert.equal(branchOf(a), "feature/Login");
  for (const q of ["parser", "FALINKS", "login", " fix "]) assert.equal(matches(a, q), true, q);
  for (const q of ["plotkeeper", "nothing"]) assert.equal(matches(a, q), false, q);
  assert.equal(matches(a, ""), true);
});

test("the rows are the ended sessions that match, newest first", () => {
  const all = [
    session("a", "ended", 10, { name: "alpha" }),
    session("b", "ended", 30, { name: "alpha two" }),
    session("c", "idle", 40, { name: "alpha idle" }),
    session("d", "ended", 20, { name: "beta" }),
  ];
  assert.deepEqual(ids(historyRows(all, "ALPHA")), ["b", "a"]);
  assert.deepEqual(ids(historyRows(all, "")), ["b", "d", "a"]);
});

test("Show history is a palette action with no default key", () => {
  assert.equal([...initial.keymap.get("Workspace").values()].some((b) => b === "studio::ShowHistory"), false);
  assert.equal(windowBinding(initial.keymap, { key: "y", code: "KeyY", metaKey: true, ctrlKey: false, altKey: false, shiftKey: true }, false), undefined);
});
