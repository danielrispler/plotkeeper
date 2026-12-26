// History (#94, spec #90): the ended and cleared sessions newest first, the search over name, project and branch, idle staying
// in the list and those leaving it. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { branchOf, drawHistory, hiddenUnread, historyRows, matches, projectName, showHidden } from "../../dist/history.js";
import { CLEAR_WINDOW_MS, sidebarSessions } from "../../dist/list-model.js";
import { listOrder, showSessions, startList } from "../../dist/list.js";
import { hintOf } from "../../dist/dom.js";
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

// The page's one status region (`sayAction`) stays in the body it was first put in, so every page here has this one.
const body = new El("body");
// The page's own list, link and History over one session, s1, its agent still open; `fails` makes a clear and an unhide fail.
function clearPage() {
  const calls = [];
  const page = { calls, fails: false };
  tauri(calls, (command) => {
    if (page.fails && ["clear_session", "unhide_session"].includes(command)) throw new Error("no");
    return null;
  });
  Object.assign(window, { addEventListener() {} });
  const elements = new Map();
  globalThis.document = fakeDocument({
    getElementById: (id) => elements.get(id) ?? elements.set(id, connect(Object.assign(new El("div"), { id, hidden: true }))).get(id),
    body,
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
      drawHistory(history);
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
  assert.deepEqual(page.written(), [["clear_session", { id: "s1", lastEventAt: 1 }]]);
  const cleared = { list: [], link: "History · 1", history: 1, chip: "" };
  page.sent("idle", { off_list: true });
  assert.deepEqual(page.shows(), cleared);
  assert.equal(page.button(), null, "a cleared session is not offered again");
  page.sent("needs_you", { off_list: true });
  assert.deepEqual(page.shows(), cleared, "nothing says it needs you");
  page.sent("running", { landed: false });
  assert.deepEqual(page.shows(), listed, "its next prompt");
});

// What the server read in one pass (#1521): the clear and a start after it, or a prompt and its turn's end, which the clear came too late
// for. Neither is ever sent as cleared.
test("a cleared row stays hidden until a later event of its session, which puts it back in the list", (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const page = clearPage();
  page.sent("idle");
  page.button().click();
  t.mock.timers.tick(CLEAR_WINDOW_MS);
  page.sent("idle");
  assert.deepEqual(page.shows().list, [], "the clear is on its way");
  page.sent("idle", { last_event_at: 2 });
  assert.deepEqual(page.shows(), listed);
  // Cleared again: an event inside the window does not end it, and the call names the session as the page last saw it.
  page.button().click();
  page.sent("idle", { last_event_at: 3 });
  assert.deepEqual(page.shows().list, [], "an event inside the window");
  t.mock.timers.tick(CLEAR_WINDOW_MS);
  assert.deepEqual(page.written().at(-1), ["clear_session", { id: "s1", lastEventAt: 3 }]);
});

test("a landed session that ended is in History already, so Clear landed is not offered for it (#1521)", () => {
  const page = clearPage();
  page.sent("ended");
  assert.deepEqual(page.shows(), { list: [], link: "History · 1", history: 1, chip: "" });
  assert.equal(page.button(), null);
});

// A hidden session as the server sends it (#1536).
/** @returns {import("../../dist/types.js").HiddenSession} */
const hidden = (id, name, extra = {}) => ({
  id, agent: "claude", name, prompt_name: null, identity: { issue: null, branch: null, pr: null, worktree: "", name: "" }, folder_name: "ui", project: "/w/plotkeeper",
  turns: [], transcript: { branch: null }, last_event_at: 1, state: "ended", off_list: false, ...extra,
});

// The open History with `listed` in the list and `gone` hidden, and what it and the list's link show. The page asks nothing of the server at a draw.
function historyPage(listed, gone) {
  const page = clearPage();
  const box = /** @type {any} */ (connect(new El("div")));
  const draw = () => drawHistory(box);
  if (gone) showHidden(gone);
  showSessions(listed);
  draw();
  const view = (name) => box.querySelector(`[data-key="view ${name}"]`);
  return Object.assign(page, {
    box, draw, view,
    // Another tab's hide or unhide, or a hidden session that started again: what the server sends then.
    sent(gone) {
      showHidden(gone);
      draw();
    },
    open(name) {
      view(name).focus();
      view(name).click();
    },
    type(words) {
      const search = box.querySelector("input");
      search.value = words;
      search.oninput();
    },
    link: () => /** @type {any} */ (document.getElementById("history-link")).querySelector(".history-link")?.textContent ?? null,
    names: () => box.querySelectorAll(".name").map((/** @type {any} */ node) => node.textContent),
    unhide: (id) => box.querySelector(`[data-key="${id} unhide"]`),
    empty: () => box.querySelector(".empty")?.textContent ?? null,
    pressed: () => box.querySelectorAll("[aria-pressed]").filter((/** @type {any} */ node) => node.dataset.key.startsWith("view ")).map((/** @type {any} */ node) => [node.textContent, node.getAttribute("aria-pressed")]),
  });
}
const full = { agents: [], questions: [], turns: [], blocked_commands: [], unseen: false, landed: false, capabilities: { agent: "claude" } };

test("History says nothing of the hidden sessions but their count, and its search finds none; the Hidden view has them (#1536)", () => {
  const page = historyPage([session("a", "ended", 1, { ...full, name: "Fix the parser" })], [
    hidden("h1", "Parser rewrite", { transcript: { branch: "feature/login" } }),
    hidden("h2", null, { turns: [{ prompt: "Stop sending the deleted shapes to everyone in the room" }] }),
  ]);
  assert.deepEqual([page.link(), page.pressed(), page.names()], ["History · 1", [["History", "true"], ["Hidden · 2", "false"]], ["Fix the parser"]]);
  page.type("parser");
  assert.deepEqual(page.names(), ["Fix the parser"]);
  page.type("rewrite");
  assert.deepEqual([page.names(), page.empty()], [[], "No session matches"]);
  page.type("");

  page.open("hidden");
  assert.deepEqual([page.pressed(), page.names()], [[["History", "false"], ["Hidden · 2", "true"]], ["Parser rewrite", "Stop sending the deleted shapes to"]]);
  assert.equal(page.box.querySelector(".l2").textContent, "plotkeeper · feature/login");
  page.type("LOGIN");
  assert.deepEqual(page.names(), ["Parser rewrite"]);
  page.type("");
});

test("a press on the switch keeps the keyboard on it, over the list's updates too, and each view keeps its own query (#1536)", () => {
  const page = historyPage([session("a", "ended", 1, { ...full, name: "Fix the parser" })], [hidden("h1", "Parser rewrite"), hidden("h2", "Login")]);
  page.type("fix");
  for (const [to, query, names] of /** @type {const} */ ([["hidden", "", ["Parser rewrite", "Login"]], ["history", "fix", ["Fix the parser"]], ["hidden", "log", ["Login"]]])) {
    const button = page.view(to);
    page.open(to);
    if (query === "log") page.type("log");
    page.draw();
    assert.equal(/** @type {any} */ (document.activeElement), button, `${to}: the focus`);
    assert.ok(button.isConnected, to);
    assert.deepEqual([page.box.querySelector("input").value, page.names()], [query, names], to);
  }
  page.type("");
  page.open("history");
  page.type("");
});

test("Unhide asks the server, and the keyboard goes to the row that takes its place, else to the switch (#1536)", async () => {
  const rows = [hidden("h1", "One"), hidden("h2", "Two"), hidden("h3", "Three")];
  const page = historyPage([], rows);
  page.open("hidden");
  assert.equal(page.unhide("h2")?.getAttribute("aria-label"), "Unhide Two");
  const press = async (id) => {
    page.unhide(id).focus();
    page.unhide(id).click();
    await new Promise((done) => setImmediate(done));
  };
  // The row goes once the server says so, as another tab's unhide or a start of the session does.
  for (const [id, left, focus] of /** @type {const} */ ([["h2", ["h1", "h3"], "h3 unhide"], ["h3", ["h1"], "h1 unhide"], ["h1", [], "view hidden"]])) {
    await press(id);
    assert.deepEqual(page.calls.at(-1), ["unhide_session", { id }]);
    page.sent(rows.filter((row) => /** @type {readonly string[]} */ (left).includes(row.id)));
    assert.equal(/** @type {any} */ (document.activeElement).dataset.key, focus, id);
  }
  assert.deepEqual([page.pressed()[1], page.empty()], [["Hidden", "true"], "No hidden sessions"]);
  // A row that goes with the keyboard elsewhere, in History or outside it, leaves it there.
  const outside = connect(new El("button"));
  for (const elsewhere of [page.view("history"), outside]) {
    page.sent(rows);
    elsewhere.focus();
    page.sent(rows.slice(1));
    page.sent([]);
    assert.equal(/** @type {any} */ (document.activeElement), elsewhere);
  }
});

// Safari on macOS and an assistive `click()` press the switch without moving the focus to it.
test("a switch to History whose press moves no focus does not focus the Hidden button (#1536)", () => {
  const page = historyPage([session("a", "ended", 1, { ...full, name: "Fix the parser" })], [hidden("h1", "One")]);
  page.open("hidden");
  page.unhide("h1").focus();
  page.view("history").click();
  assert.deepEqual(page.names(), ["Fix the parser"]);
  assert.equal(/** @type {any} */ (document.activeElement), null);
});

test("Unhide's hint and its spoken line say where the session goes, as it is at the press, and a failed one is reported (#1536)", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const page = historyPage([], [hidden("h1", "One"), hidden("h2", "Two", { state: "idle" }), hidden("h3", "Three", { state: "idle", off_list: true })]);
  page.open("hidden");
  const hints = () => ["h1", "h2", "h3"].map((id) => hintOf(page.unhide(id))?.textContent);
  const [history, list] = ["Put this session back in History", "Put this session back in the list"];
  assert.deepEqual(hints(), [history, list, history]);
  const press = async (id) => {
    page.unhide(id).click();
    await new Promise((done) => setImmediate(done));
    t.mock.timers.tick(100);
    return /** @type {any} */ (body.querySelector(".visually-hidden")).textContent;
  };
  assert.deepEqual([await press("h1"), await press("h2")], ["One is back in History", "Two is back in the list"]);
  // Renamed, and a prompt while it was hidden lifted its clear: the row keeps the button of its first draw.
  const button = page.unhide("h3");
  page.sent([hidden("h3", "Third", { state: "running" })]);
  assert.equal(page.unhide("h3"), button);
  assert.equal(hintOf(button)?.textContent, list);
  assert.equal(await press("h3"), "Third is back in the list");

  page.fails = true;
  await press("h3");
  assert.match(/** @type {any} */ (document.getElementById("reply-toast")).textContent, /unhide_session: no/);
});

test("the list's link opens History while there is a hidden session alone, and says no count (#1536)", () => {
  const page = historyPage([], []);
  assert.equal(page.link(), null);
  page.sent([hidden("h1", "One")]);
  assert.equal(page.link(), "History");
  page.sent([]);
  assert.equal(page.link(), null);
});

test("hidden sessions that did not read say so with Try again, never that there are none (#1536)", () => {
  studio.hidden = null;
  const page = historyPage([], null);
  page.open("hidden");
  assert.deepEqual([page.pressed()[1], page.empty()], [["Hidden", "true"], null], "not read yet");
  let asked = 0;
  hiddenUnread(() => asked++);
  page.draw();
  assert.match(page.empty(), /^The hidden sessions could not be read\./);
  page.box.querySelector(".status-again").click();
  assert.equal(asked, 1);
  page.sent([]);
  assert.equal(page.empty(), "No hidden sessions");
  // A later read that fails leaves what is known.
  page.sent([hidden("h1", "One")]);
  hiddenUnread(() => {});
  page.draw();
  assert.deepEqual([page.names(), page.empty()], [["One"], null]);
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

test("the rows are the ended and cleared sessions that match, newest first", () => {
  const all = [
    session("a", "ended", 10, { name: "alpha" }),
    session("b", "ended", 30, { name: "alpha two" }),
    session("c", "idle", 40, { name: "alpha idle" }),
    session("d", "ended", 20, { name: "beta" }),
    session("e", "idle", 25, { name: "alpha cleared", off_list: true }),
  ];
  assert.deepEqual(ids(historyRows(all, "ALPHA")), ["b", "e", "a"]);
  assert.deepEqual(ids(historyRows(all, "")), ["b", "e", "d", "a"]);
});

test("Show history is a palette action with no default key", () => {
  assert.equal([...initial.keymap.get("Workspace").values()].some((b) => b === "studio::ShowHistory"), false);
  assert.equal(windowBinding(initial.keymap, { key: "y", code: "KeyY", metaKey: true, ctrlKey: false, altKey: false, shiftKey: true }, false), undefined);
});
