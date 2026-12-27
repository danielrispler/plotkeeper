// History (#94, spec #90, #1531): both views ask the server for their rows, 100 at a time, with the search, and follow what changes; idle
// stays in the list and those leaving it. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { drawHistory, historyChanged, readHistory } from "../../dist/history.js";
import { CLEAR_WINDOW_MS, inHistory, sessionName, sidebarSessions } from "../../dist/list-model.js";
import { listOrder, showSessions, startList } from "../../dist/list.js";
import { hintOf } from "../../dist/dom.js";
import { readDeletions } from "../../dist/erase.js";
import { studio } from "../../dist/state.js";
import { windowBinding } from "../../dist/keys.js";
import { initial } from "../../dist/settings.js";
import { connect, fakeDocument, Live as El, tauri } from "./dom.mjs";

// A session as the core sends it, less the fields the list and History never read.
/** @param {string} id @param {import("../../dist/types.js").SessionState} state @param {number} last_event_at */
const session = (id, state, last_event_at, extra = {}) => /** @type {import("../../dist/types.js").Session} */ (/** @type {unknown} */ ({
  id, state, last_event_at, name: null, prompt_name: null, cwd: `/w/plotkeeper`, project: "/w/plotkeeper", folder_name: "plotkeeper",
  identity: { issue: null, branch: null, pr: null, worktree: "", name: id }, transcript: { branch: null }, agents: [], questions: [], turns: [], blocked_commands: [],
  unseen: false, landed: false, off_list: false, capabilities: { agent: "claude" }, ...extra,
}));
const ids = (list) => list.map((s) => s.id);
// A row of History as the server sends it: a stored session's, but for one `row` was given for a listed one.
/** @returns {import("../../dist/types.js").HistoryRow} */
const stored = (id, name, extra = {}) => ({
  id, name, project: "/w/plotkeeper", folder: "/w/plotkeeper/ui", branch: null, agent: "claude", last_event_at: 1, turns: 0, hidden: false, in_history: true, ended: true, unreadable: false, ...extra,
});
const hidden = (id, name, extra = {}) => stored(id, name, { hidden: true, ...extra });

test("a session of the list that ended or was cleared leaves the list", () => {
  const cleared = { off_list: true };
  const all = [
    session("a", "ended", 10), session("b", "idle", 50), session("c", "ended", 30), session("d", "your_turn", 40), session("e", "running", 60),
    session("f", "idle", 20, cleared), session("g", "needs_you", 70, cleared), session("h", "ended", 25, cleared),
  ];
  assert.deepEqual(ids(sidebarSessions(all)), ["b", "d", "e"]);
});

const settled = () => new Promise((done) => setImmediate(done));
// The page's one status region (`sayAction`) stays in the body it was first put in, so every page here has this one.
const body = new El("body");
/**
 * The page's own list, link and History, and a server of `listed` and `kept`, which answers as `session_history` does (its own test is
 * `server/tests/session_files.rs`). `fails` names the calls that fail, and `held`, once a list, keeps each answer until it is called, with `true` to fail.
 */
function clearPage() {
  const calls = [];
  const server = { listed: /** @type {any[]} */ ([]), kept: /** @type {any[]} */ ([]), fails: new Set(), answers: /** @type {Record<string, (args: any) => unknown>} */ ({}), held: /** @type {null | ((fails?: boolean) => void)[]} */ (null) };
  const rows = () => [
    ...server.listed.filter(inHistory).map((s) => stored(s.id, sessionName(s), { project: s.project, branch: s.transcript.branch, last_event_at: s.last_event_at, turns: s.turns.length, ended: s.state === "ended" })),
    ...server.kept,
  ];
  const counts = () => ({ history: rows().filter((row) => !row.hidden).length, hidden: rows().filter((row) => row.hidden).length });
  const placed = (row) => [-row.last_event_at, row.id, Number(row.unreadable)];
  const after = (a, b) => {
    const [x, y] = [placed(a), placed(b)];
    const at = x.findIndex((part, i) => part !== y[i]);
    return at < 0 ? 0 : x[at] > y[at] ? 1 : -1;
  };
  const answer = ({ query, view, before }) => {
    const found = rows()
      .filter((row) => row.hidden === (view === "hidden") && [row.name, row.project.split("/").pop(), row.branch ?? ""].some((field) => field.toLowerCase().includes(query.trim().toLowerCase())))
      .sort(after)
      .filter((row) => !before || after(row, before) > 0);
    return { rows: found.slice(0, 100), more: found.length > 100, ...counts() };
  };
  tauri(calls, (command, args) => {
    if (server.answers[command]) return server.answers[command](args);
    if (server.fails.has(command)) throw new Error("no");
    if (command !== "history") return command === "unfinished_deletions" ? [] : null;
    const said = answer(args);
    return server.held ? new Promise((done, fail) => server.held?.push((fails) => (fails ? fail(new Error("no")) : done(said)))) : said;
  });
  Object.assign(window, { addEventListener() {} });
  const elements = new Map();
  globalThis.document = fakeDocument({
    getElementById: (id) => elements.get(id) ?? elements.set(id, connect(Object.assign(new El("div"), { id, hidden: true }))).get(id),
    body,
  }, El);
  const asks = /** @type {unknown[][]} */ ([]);
  startList({ pressSession: (...args) => void asks.push(["press", ...args]), askHide: async (/** @type {any} */ of) => void asks.push(["hide", of]), lastHeadline: () => null, forget() {}, drawn() {} });
  const links = /** @type {any} */ (document.getElementById("history-link"));
  const history = /** @type {any} */ (connect(new El("div")));
  return {
    calls, server, asks, box: history,
    // What the server sends: the list, then that History changed.
    async sent(state, extra = {}) {
      server.listed = [session("s1", state, 1, { landed: true, transcript: {}, ...extra })];
      showSessions(server.listed);
      drawHistory(history);
      await this.changed();
    },
    async changed() {
      historyChanged(counts());
      await settled();
    },
    link: () => links.querySelector(".history-link")?.textContent ?? null,
    shows: () => ({ list: ids(listOrder()), link: links.querySelector(".history-link")?.textContent ?? null, history: history.querySelectorAll(".session-row").length, chip: document.getElementById("needs-you")?.textContent }),
    button: () => links.querySelector(".clear-landed"),
    undo: () => /** @type {any} */ (document.getElementById("clear-toast")).querySelector("button").click(),
    written: () => calls.filter(([command]) => command === "clear_session" || command === "delete_session"),
  };
}
const listed = { list: ["s1"], link: null, history: 0, chip: "" };

test("Undo of Clear landed writes nothing, and a commit that fails brings the row back (#1524)", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const page = clearPage();
  await page.sent("idle");
  page.button().click();
  page.undo();
  t.mock.timers.tick(CLEAR_WINDOW_MS);
  assert.deepEqual([page.shows(), page.written()], [listed, []]);

  page.server.fails.add("clear_session");
  page.button().click();
  t.mock.timers.tick(CLEAR_WINDOW_MS);
  assert.deepEqual(page.shows().list, []);
  await new Promise((done) => setImmediate(done));
  assert.deepEqual(page.shows(), listed);
});

test("Clear landed's commit calls clear_session and moves the row to the open History, until the next prompt (#1524)", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const page = clearPage();
  await page.sent("idle");
  page.button().click();
  t.mock.timers.tick(CLEAR_WINDOW_MS);
  assert.deepEqual(page.written(), [["clear_session", { id: "s1", lastEventAt: 1 }]]);
  const cleared = { list: [], link: "History · 1", history: 1, chip: "" };
  await page.sent("idle", { off_list: true });
  assert.deepEqual(page.shows(), cleared);
  assert.equal(page.button(), null, "a cleared session is not offered again");
  await page.sent("needs_you", { off_list: true });
  assert.deepEqual(page.shows(), cleared, "nothing says it needs you");
  await page.sent("running", { landed: false });
  assert.deepEqual(page.shows(), listed, "its next prompt");
});

// What the server read in one pass (#1521): the clear and a start after it, or a prompt and its turn's end, which the clear came too late
// for. Neither is ever sent as cleared.
test("a cleared row stays hidden until a later event of its session, which puts it back in the list", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const page = clearPage();
  await page.sent("idle");
  page.button().click();
  t.mock.timers.tick(CLEAR_WINDOW_MS);
  await page.sent("idle");
  assert.deepEqual(page.shows().list, [], "the clear is on its way");
  await page.sent("idle", { last_event_at: 2 });
  assert.deepEqual(page.shows(), listed);
  // Cleared again: an event inside the window does not end it, and the call names the session as the page last saw it.
  page.button().click();
  await page.sent("idle", { last_event_at: 3 });
  assert.deepEqual(page.shows().list, [], "an event inside the window");
  t.mock.timers.tick(CLEAR_WINDOW_MS);
  assert.deepEqual(page.written().at(-1), ["clear_session", { id: "s1", lastEventAt: 3 }]);
});

test("a landed session that ended is in History already, so Clear landed is not offered for it (#1521)", async () => {
  const page = clearPage();
  await page.sent("ended");
  assert.deepEqual(page.shows(), { list: [], link: "History · 1", history: 1, chip: "" });
  assert.equal(page.button(), null);
});

// The open History over a server of `listed` in the list and `kept` stored or hidden, once its first rows came.
async function historyPage(listed, kept) {
  const page = clearPage();
  const { box, server } = page;
  Object.assign(server, { listed, kept });
  // What an earlier test left typed.
  Object.assign(studio, { history: null, selection: null, pending: null });
  showSessions(listed);
  drawHistory(box);
  await settled();
  const view = (name) => box.querySelector(`[data-key="view ${name}"]`);
  const type = async (words) => {
    const search = box.querySelector("input");
    search.value = words;
    search.oninput();
    await settled();
  };
  const open = async (name) => {
    view(name).focus();
    view(name).click();
    await settled();
  };
  for (const name of ["hidden", "history"]) {
    await open(name);
    await type("");
  }
  /** @type {any} */ (document).activeElement = null;
  page.calls.length = 0;
  return Object.assign(page, {
    view, type, open,
    // Another tab's change, or an event of a session: the list, then that History changed.
    async now(listed, kept) {
      Object.assign(server, { listed, kept });
      showSessions(listed);
      drawHistory(box);
      await page.changed();
    },
    at: (key) => box.querySelector(`[data-key="${key}"]`),
    names: () => box.querySelectorAll(".name").map((/** @type {any} */ node) => node.textContent),
    unhide: (id) => box.querySelector(`[data-key="${id} unhide"]`),
    empty: () => box.querySelector(".empty")?.textContent ?? null,
    focus: () => /** @type {any} */ (document.activeElement)?.dataset.key ?? null,
    asked: () => page.calls.filter(([command]) => command === "history").map(([, args]) => args),
    pressed: () => box.querySelectorAll("[aria-pressed]").filter((/** @type {any} */ node) => node.dataset.key.startsWith("view ")).map((/** @type {any} */ node) => [node.textContent, node.getAttribute("aria-pressed")]),
  });
}
/** Both views, each with a row of its own kind and the words that differ. */
const both = /** @type {const} */ ([
  { view: "history", make: stored, control: (id) => `${id} `, none: "No ended or cleared sessions", unread: "History could not be read." },
  { view: "hidden", make: hidden, control: (id) => `${id} unhide`, none: "No hidden sessions", unread: "The hidden sessions could not be read." },
]);
const names = (from, to) => Array.from({ length: to - from }, (_, i) => `Session ${from + i}`);

for (const { view, make, control, none, unread } of both) {
  const many = (count) => Array.from({ length: count }, (_, i) => make(`m${i}`, `Session ${i}`, { last_event_at: 1000 - i }));

  test(`${view}: the first 100 rows, then Show older for the rest, which hands the keyboard to the first row that came once it goes (#1531)`, async () => {
    const page = await historyPage([], many(230));
    await page.open(view);
    assert.deepEqual(page.names(), names(0, 100));
    const more = page.at(`older ${view}`);
    more.focus();
    more.click();
    await settled();
    assert.deepEqual(page.asked().at(-1).before, { last_event_at: 901, id: "m99", unreadable: false });
    assert.deepEqual([page.names(), page.focus()], [names(0, 200), `older ${view}`]);
    more.click();
    await settled();
    assert.deepEqual([page.names(), page.at(`older ${view}`), page.focus()], [names(0, 230), null, control("m200")]);
    // A change keeps every row shown.
    await page.now([], many(230).slice(1));
    assert.deepEqual(page.names(), names(1, 230));
  });

  test(`${view}: Show older pressed while a change is read shows that change too, and a page can end on a row that can't be opened (#1521)`, async () => {
    const page = await historyPage([], many(230));
    await page.open(view);
    const held = /** @type {((fails?: boolean) => void)[]} */ ([]);
    page.server.held = held;
    page.server.kept = many(230).slice(1);
    await page.changed();
    page.at(`older ${view}`).click();
    for (let i = 0; i < held.length; i++) {
      held[i]?.();
      await settled();
    }
    assert.deepEqual(page.names(), names(1, 201));
    page.server.held = null;

    // The file's row of a session comes after memory's, of the same id and time.
    const rows = many(150);
    rows.splice(99, 0, { ...rows[98], name: "Damaged", unreadable: true });
    await page.now([], rows.slice(0, 100));
    await page.type("");
    await page.now([], rows);
    assert.deepEqual(page.names().at(-1), "Damaged");
    page.at(`older ${view}`).click();
    await settled();
    assert.deepEqual(page.names(), [...names(0, 99), "Damaged", ...names(99, 150)]);
  });

  test(`${view}: the search finds a stored session, or says that none matches, and a late answer to an older query is dropped (#1531)`, async () => {
    const page = await historyPage([], [make("a", "Fix the parser", { branch: "feature/login" }), make("b", "Tidy")]);
    await page.open(view);
    await page.type("LOGIN");
    assert.deepEqual(page.names(), ["Fix the parser"]);
    assert.equal(page.box.querySelector(".l2").textContent, "plotkeeper · feature/login");
    await page.type("nothing");
    assert.deepEqual([page.names(), page.empty()], [[], "No session matches"]);
    const held = /** @type {((fails?: boolean) => void)[]} */ ([]);
    page.server.held = held;
    await page.type("pars");
    await page.type("tidy");
    held[1]?.();
    await settled();
    assert.deepEqual(page.names(), ["Tidy"]);
    held[0]?.();
    await settled();
    assert.deepEqual(page.names(), ["Tidy"], "the older answer came last");
    await page.type("fix");
    await page.type("parser");
    held[2]?.(true);
    await settled();
    assert.deepEqual([page.names(), page.empty()], [["Tidy"], null], "the older read failed, and the newer is on its way");
    held[3]?.();
    await settled();
    assert.deepEqual(page.names(), ["Fix the parser"]);
    page.server.held = null;
    await page.type("");
    await page.now([], []);
    assert.equal(page.empty(), none);
  });

  test(`${view}: a read that fails says so with Try again, and one after it leaves what is known (#1531)`, async () => {
    const page = await historyPage([], many(150));
    await page.open(view);
    page.server.fails.add("history");
    const retry = () => page.box.querySelector(".status-again");
    const fixed = async () => {
      page.server.fails.clear();
      retry().focus();
      retry().click();
      await settled();
    };
    await page.changed();
    assert.deepEqual([page.names(), page.empty()], [names(0, 100), null], "the rows it has");
    page.at(`older ${view}`).click();
    await settled();
    assert.deepEqual([page.names(), page.at(`older ${view}`)], [names(0, 100), null]);
    assert.match(page.empty(), /^The older sessions could not be read\./);
    await fixed();
    assert.deepEqual([page.names(), page.empty(), page.focus()], [names(0, 150), null, control("m100")]);
    page.server.fails.add("history");
    await page.type("session 14");
    assert.equal(page.empty(), `${unread} Try again`);
    assert.deepEqual(page.names(), [], "never the rows of another query");
    await fixed();
    assert.deepEqual([page.names(), page.empty(), page.focus()], [["Session 14", ...names(140, 150)], null, control("m14")]);
  });
}

test("a session that changes while History is open changes its row, and the query, the focus and the other rows stay (#1531)", async () => {
  const named = (id, state, at, name, extra = {}) => session(id, state, at, { name, ...extra });
  const other = stored("z", "Parser of old", { last_event_at: 2 });
  const live = named("a", "running", 9, "Parser");
  const last = named("y", "ended", 1, "Parser, the first");
  /** @type {[string, any[], any[], any[], any[], string[]][]} */
  const changes = [
    ["it ends", [live, last], [other], [named("a", "ended", 9, "Parser"), last], [other], ["Parser", "Parser of old", "Parser, the first"]],
    ["it resumes", [named("a", "ended", 9, "Parser"), last], [other], [live, last], [other], ["Parser of old", "Parser, the first"]],
    ["a stored one resumes", [last], [stored("a", "Parser", { last_event_at: 9 }), other], [live, last], [other], ["Parser of old", "Parser, the first"]],
    ["it is hidden", [named("a", "ended", 9, "Parser"), last], [other], [last], [hidden("a", "Parser"), other], ["Parser of old", "Parser, the first"]],
    ["it is unhidden", [last], [hidden("a", "Parser"), other], [named("a", "ended", 9, "Parser"), last], [other], ["Parser", "Parser of old", "Parser, the first"]],
    ["it is renamed, which changes no count", [named("a", "ended", 9, "Login"), last], [other], [named("a", "ended", 9, "Parser"), last], [other], ["Parser", "Parser of old", "Parser, the first"]],
    ["it is stored", [named("a", "ended", 9, "Parser"), last], [other], [last], [stored("a", "Parser", { last_event_at: 9 }), other], ["Parser", "Parser of old", "Parser, the first"]],
  ];
  for (const [what, listed, kept, thenListed, thenKept, want] of changes) {
    for (const held of ["search history", "z "]) {
      const page = await historyPage(listed, kept);
      await page.type("parser");
      const [row, search] = [page.at("z"), page.at("search history")];
      page.at(held).focus();
      await page.now(thenListed, thenKept);
      assert.deepEqual([page.names(), page.at("search history").value, page.focus()], [want, "parser", held], what);
      // The nodes themselves stay, and the browser keeps the scroll place by them.
      assert.ok(page.at("z") === row && page.at("search history") === search, what);
      await page.type("");
    }
  }
});

test("a row that goes hands its keyboard to the one that takes its place (#1531)", async () => {
  const rows = [stored("a", "One", { last_event_at: 3, turns: 1 }), stored("b", "Two", { last_event_at: 2, turns: 1 }), stored("c", "Three", { turns: 1 })];
  for (const control of ["", "hide", "play"]) {
    const page = await historyPage([], rows);
    page.at(`b ${control}`).focus();
    await page.now([], [rows[0], rows[2]]);
    assert.equal(page.focus(), `c ${control}`);
    await page.now([], [rows[0]]);
    assert.equal(page.focus(), `a ${control}`);
    await page.now([], []);
    assert.equal(page.focus(), "view history");
  }
});

test("a change that comes while a read is on its way asks again after it, and never in its place (#1531)", async () => {
  const page = await historyPage([], [stored("a", "One")]);
  const held = /** @type {((fails?: boolean) => void)[]} */ ([]);
  page.server.held = held;
  await page.changed();
  page.server.kept = [stored("a", "One"), stored("b", "Two")];
  await page.changed();
  await page.changed();
  assert.equal(held.length, 1);
  held[0]?.();
  await settled();
  assert.deepEqual([page.names(), held.length], [["One"], 2]);
  held[1]?.();
  await settled();
  assert.deepEqual([page.names(), page.link(), held.length], [["One", "Two"], "History · 2", 2]);

  // The read of the view he left counts the sessions too, so it is asked again as well, or its older count would stay.
  await page.open("hidden");
  await page.open("history");
  page.server.kept = [stored("a", "One")];
  await page.changed();
  for (const at of [3, 4, 2, 5]) {
    held[at]?.();
    await settled();
  }
  assert.deepEqual([page.link(), held.length], ["History · 1", 6]);
});

test("a row that can't be opened says so and holds no control, also beside what plotkeeper has of its session since (#1531)", async () => {
  const damaged = { unreadable: true, branch: "main", turns: 2 };
  const page = await historyPage([session("a", "ended", 5, { name: "Go on" })], [stored("a", "Fix it", damaged), hidden("b", "Old", damaged)]);
  const texts = () => page.box.querySelectorAll(".plain-item").map((/** @type {any} */ node) => [node.textContent, node.querySelectorAll("button").length]);
  assert.deepEqual(page.names(), ["Go on", "Fix it"]);
  assert.deepEqual(texts(), [["Fix itCan't be opened · plotkeeper · main", 0]]);
  const rows = [page.at("a"), page.at("a unreadable")];
  await page.changed();
  assert.ok(rows[0] && page.at("a") === rows[0] && rows[1] && page.at("a unreadable") === rows[1], "each keeps its node");
  await page.open("hidden");
  assert.deepEqual(texts(), [["OldCan't be opened · plotkeeper · main", 0]]);
});

test("a stored session's row opens it, and has its Hide and, with a turn, its ▶ (#1531)", async () => {
  const page = await historyPage([], [stored("a", "Fix it", { agent: "codex", turns: 2 }), stored("b", "Empty")]);
  const row = page.at("a ");
  assert.match(hintOf(row)?.textContent ?? "", /^Fix it · Ended$/);
  row.listeners.click({ detail: 0 });
  page.at("a hide").click();
  assert.deepEqual(page.asks, [["press", "a", null], ["hide", { id: "a", name: "Fix it" }]]);
  assert.deepEqual([page.at("a play")?.getAttribute("aria-label"), page.at("b play")], ["Timeline of Fix it", null]);
});

test("History says nothing of the hidden sessions but their count, and its search finds none; the Hidden view has them (#1536)", async () => {
  const page = await historyPage([session("a", "ended", 1, { name: "Fix the parser" })], [hidden("h1", "Parser rewrite", { last_event_at: 2 }), hidden("h2", "Login")]);
  assert.deepEqual([page.link(), page.pressed(), page.names()], ["History · 1", [["History", "true"], ["Hidden · 2", "false"]], ["Fix the parser"]]);
  await page.type("rewrite");
  assert.deepEqual([page.names(), page.empty()], [[], "No session matches"]);
  await page.type("");
  await page.open("hidden");
  assert.deepEqual([page.pressed(), page.names()], [[["History", "false"], ["Hidden · 2", "true"]], ["Parser rewrite", "Login"]]);
});

test("a press on the switch keeps the keyboard on it, over the list's updates too, and each view keeps its own query (#1536)", async () => {
  const page = await historyPage([session("a", "ended", 1, { name: "Fix the parser" })], [hidden("h1", "Parser rewrite", { last_event_at: 2 }), hidden("h2", "Login")]);
  await page.type("fix");
  for (const [to, query, names] of /** @type {const} */ ([["hidden", "", ["Parser rewrite", "Login"]], ["history", "fix", ["Fix the parser"]], ["hidden", "log", ["Login"]]])) {
    const button = page.view(to);
    await page.open(to);
    if (query === "log") await page.type("log");
    await page.changed();
    assert.equal(/** @type {any} */ (document.activeElement), button, `${to}: the focus`);
    assert.ok(button.isConnected, to);
    assert.deepEqual([page.box.querySelector("input").value, page.names()], [query, names], to);
  }
  await page.type("");
});

test("Unhide asks the server, and the keyboard goes to the row that takes its place, else to the switch (#1536)", async () => {
  const rows = [hidden("h1", "One", { last_event_at: 3 }), hidden("h2", "Two", { last_event_at: 2 }), hidden("h3", "Three")];
  const page = await historyPage([], rows);
  await page.open("hidden");
  assert.equal(page.unhide("h2")?.getAttribute("aria-label"), "Unhide Two");
  const press = async (id) => {
    page.unhide(id).focus();
    page.unhide(id).click();
    await settled();
  };
  // The row goes once the server says so, as another tab's unhide or a start of the session does.
  for (const [id, left, focus] of /** @type {const} */ ([["h2", ["h1", "h3"], "h3 unhide"], ["h3", ["h1"], "h1 unhide"], ["h1", [], "view hidden"]])) {
    await press(id);
    assert.deepEqual(page.calls.at(-1), ["unhide_session", { id }]);
    await page.now([], rows.filter((row) => /** @type {readonly string[]} */ (left).includes(row.id)));
    assert.equal(page.focus(), focus, id);
  }
  assert.deepEqual([page.pressed()[1], page.empty()], [["Hidden", "true"], "No hidden sessions"]);
  // A row that goes with the keyboard elsewhere, in History or outside it, leaves it there.
  const outside = connect(new El("button"));
  for (const elsewhere of [page.view("history"), outside]) {
    await page.now([], rows);
    elsewhere.focus();
    await page.now([], rows.slice(1));
    await page.now([], []);
    assert.equal(/** @type {any} */ (document.activeElement), elsewhere);
  }
});

// Safari on macOS and an assistive `click()` press the switch without moving the focus to it.
test("a switch to History whose press moves no focus does not focus the Hidden button (#1536)", async () => {
  const page = await historyPage([session("a", "ended", 1, { name: "Fix the parser" })], [hidden("h1", "One")]);
  await page.open("hidden");
  page.unhide("h1").focus();
  page.view("history").click();
  await settled();
  assert.deepEqual(page.names(), ["Fix the parser"]);
  assert.equal(/** @type {any} */ (document.activeElement), null);
});

test("Unhide's hint and its spoken line say where the session goes, as it is at the press, and a failed one is reported (#1536)", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const page = await historyPage([], [hidden("h1", "One", { last_event_at: 3 }), hidden("h2", "Two", { last_event_at: 2, in_history: false }), hidden("h3", "Three")]);
  await page.open("hidden");
  const hints = () => ["h1", "h2", "h3"].map((id) => hintOf(page.unhide(id))?.textContent);
  const [history, list] = ["Put this session back in History", "Put this session back in the list"];
  assert.deepEqual(hints(), [history, list, history]);
  const press = async (id) => {
    page.unhide(id).click();
    await settled();
    t.mock.timers.tick(100);
    return /** @type {any} */ (body.querySelector(".visually-hidden")).textContent;
  };
  assert.deepEqual([await press("h1"), await press("h2")], ["One is back in History", "Two is back in the list"]);
  // Renamed, and a prompt while it was hidden lifted its clear: the row keeps the button of its first draw.
  const button = page.unhide("h3");
  await page.now([], [hidden("h3", "Third", { in_history: false })]);
  assert.equal(page.unhide("h3"), button);
  assert.equal(hintOf(button)?.textContent, list);
  assert.equal(await press("h3"), "Third is back in the list");

  page.server.fails.add("unhide_session");
  await press("h3");
  assert.match(/** @type {any} */ (document.getElementById("reply-toast")).textContent, /unhide_session: no/);
});

test("the list's link counts the ended sessions the server has, and opens History for hidden ones alone, or counts that did not read (#1531)", async () => {
  const page = await historyPage([], []);
  assert.equal(page.link(), null);
  await page.now([], [hidden("h1", "One")]);
  assert.equal(page.link(), "History");
  await page.now([], [stored("a", "Stored"), hidden("h1", "One")]);
  assert.equal(page.link(), "History · 1");
  // A load, with History closed.
  page.box.remove();
  const closed = clearPage();
  studio.history = null;
  closed.server.fails.add("history");
  readHistory();
  await settled();
  assert.equal(closed.link(), "History");
  closed.server.fails.clear();
  closed.server.kept = [stored("a", "Stored"), stored("b", "Stored too")];
  readHistory();
  await settled();
  assert.equal(closed.link(), "History · 2");
});

// "Delete permanently" (#1542): the page's dialog, over a row of History or Hidden.
const dialog = () => /** @type {any} */ (document.getElementById("delete-dialog"));
const node = (id) => /** @type {any} */ (document.getElementById(id));
const off = () => node("delete-dialog-delete").getAttribute("aria-disabled") === "true";
// The press on one of the dialog's buttons, as its form hears it; "cancel" closes it natively.
const press = async (value) => {
  let kept = false;
  node("delete-form").onsubmit({ submitter: { value }, preventDefault: () => (kept = true) });
  if (!kept) dialog().close();
  await settled();
};
const said = () => node("reply-toast").textContent;
// The toast says one line once, whichever test put it there, so each case dismisses its own.
const dismiss = () => node("reply-toast").querySelector('[aria-label="Dismiss"]')?.click();
// Presses a row's "Delete permanently".
const ask = async (page, id) => {
  assert.ok(page.at(`${id} erase`), `${id} has no Delete permanently`);
  page.at(`${id} erase`).focus();
  page.at(`${id} erase`).click();
  await settled();
};

test("only a row of an ended session, which can be read, has Delete permanently (#1542)", async () => {
  const page = await historyPage(
    [session("a", "ended", 9, { name: "Ended one" }), session("c", "running", 8, { name: "Cleared, at work", off_list: true })],
    [stored("s", "Stored", { last_event_at: 3 }), stored("u", "Damaged", { unreadable: true }), hidden("h1", "Hidden, ended"), hidden("h2", "Hidden, at work", { ended: false })],
  );
  const has = (id) => page.at(`${id} erase`)?.getAttribute("aria-label") ?? null;
  assert.deepEqual(["a", "c", "s", "u"].map(has), ["Delete Ended one permanently…", null, "Delete Stored permanently…", null]);
  await page.open("hidden");
  assert.deepEqual(["h1", "h2"].map(has), ["Delete Hidden, ended permanently…", null]);
});

test("the dialog says what stays, and the lines that only sometimes apply once it knows; until then nothing can be deleted (#1542)", async () => {
  /** @type {[string, () => unknown, string[], boolean, RegExp][]} */
  const cases = [
    ["nothing more", () => ({ retired_cards: false, unreadable: [] }), [], false, /^$/],
    ["retired cards", () => ({ retired_cards: true, unreadable: [] }), ["This session’s retired cards, in cards-v2.json and cards-v1.json"], false, /^$/],
    [
      "both",
      () => ({ retired_cards: true, unreadable: ["briefs.unreadable-5.json", "sessions/x.session"] }),
      ["This session’s retired cards, in cards-v2.json and cards-v1.json", "Files plotkeeper can’t read that name it: briefs.unreadable-5.json, sessions/x.session"],
      false, /^$/,
    ],
    ["still looking", () => new Promise(() => {}), [], true, /^Checking what else stays…$/],
    ["it could not look", () => { throw new Error("no such folder"); }, [], true, /could not check what else stays: no such folder/],
  ];
  for (const [what, facts, lines, disabled, checking] of cases) {
    const page = await historyPage([], [stored("s", "Fix it")]);
    page.server.answers.erase_facts = facts;
    await ask(page, "s");
    assert.ok(dialog().open, what);
    assert.equal(node("delete-name").textContent, "Fix it", what);
    assert.deepEqual(node("delete-also").children.map((line) => line.textContent), lines, what);
    assert.equal(off(), disabled, what);
    assert.match(node("delete-checking").textContent, checking, what);
    if (disabled) {
      await press("delete");
      assert.ok(dialog().open, what);
    }
    await press("cancel");
    assert.deepEqual([page.calls.filter(([command]) => command === "erase_session"), page.names()], [[], ["Fix it"]], what);
  }
});

// How a deletion can end: its error, the rows after it, and what is said.
const gone = "The session is deleted, but some of it could not be erased yet. plotkeeper tries the rest again later: usage: denied";
/** @type {[string | null, string[], RegExp | null][]} */
const outcomes = [
  [null, ["Two"], null],
  ["plotkeeper is still reading its event log. Try again in a moment", ["One", "Two"], /One was not deleted: plotkeeper is still reading/],
  [gone, ["Two"], /The session is deleted, but .* usage: denied/],
];
// Where its row comes from.
/** @type {["history" | "hidden", string, (id: string, name: string, at: number) => any][]} */
const kinds = [
  ["history", "stored", (id, name, at) => stored(id, name, { last_event_at: at })],
  ["hidden", "hidden", (id, name, at) => hidden(id, name, { last_event_at: at })],
  ["history", "in the list", (id, name, at) => session(id, "ended", at, { name })],
];

test("confirming takes the row away at once, says so once it takes over a second, and only a failure that deleted nothing brings it back, with the reason (#1542)", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  for (const [view, kind, make] of kinds) {
    for (const [error, after, words] of outcomes) {
      const rows = [make("a", "One", 3), make("b", "Two", 2)];
      const inList = kind === "in the list";
      const page = await historyPage(inList ? rows : [], inList ? [] : rows);
      await page.open(view);
      /** @type {(value?: unknown) => void} */
      let done = () => {};
      page.server.answers.erase_facts = () => ({ retired_cards: false, unreadable: [] });
      // The server lists the deletion as unfinished while git still runs, which the notice must not flash.
      page.server.answers.unfinished_deletions = () => [{ id: "a", at: 5, left: ["the git refs of its turns in /w"], can_forget: true }];
      page.server.answers.erase_session = () =>
        new Promise((resolve, reject) => (done = () => (error ? reject(new Error(error)) : resolve(null))));
      await ask(page, "a");
      await press("delete");
      assert.deepEqual([dialog().open, page.names(), page.focus()], [false, ["Two"], "b erase"], `${kind} ${error}: at once`);
      t.mock.timers.tick(900);
      assert.doesNotMatch(said(), /Deleting/, `${kind} ${error}: a quick one says nothing`);
      t.mock.timers.tick(200);
      assert.match(said(), /Deleting One…/, `${kind} ${error}: a slow one says that it runs`);
      assert.equal(node("reply-toast").hidden, false);
      // Another event meanwhile reads the row again, and it stays away.
      await page.changed();
      readDeletions();
      await settled();
      assert.deepEqual(page.names(), ["Two"], `${kind} ${error}: while it runs`);
      assert.equal(node("deletion-toast").hidden, true, `${kind} ${error}: no notice while it runs`);
      if (!error || error === gone) {
        // The list comes before the answer.
        if (inList) await page.now([rows[1]], []);
        else page.server.kept = [rows[1]];
      }
      done();
      await settled();
      assert.doesNotMatch(said(), /Deleting/, `${kind} ${error}: it runs no more`);
      assert.equal(/One/.test(said()), !!words, `${kind} ${error}: only a failure has more to say`);
      assert.deepEqual(page.calls.filter(([command]) => command === "erase_session").at(-1), ["erase_session", { id: "a" }]);
      assert.deepEqual(page.names(), after, `${kind} ${error}`);
      assert.equal(node("deletion-toast").hidden, false, `${kind} ${error}: what is left shows once it answered`);
      if (words) assert.match(said(), words, kind);
      dismiss();
    }
  }
});

test("dismissing the notice while a deletion runs keeps it closed for what it showed, and what that deletion leaves shows later (#1521)", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const page = await historyPage([], [stored("a", "One")]);
  const old = { id: "old", at: 3, left: ["usage: denied"], can_forget: false };
  const its = { id: "a", at: 5, left: ["the git refs of its turns in /w"], can_forget: true };
  /** @type {(value?: unknown) => void} */
  let done = () => {};
  page.server.answers.erase_facts = () => ({ retired_cards: false, unreadable: [] });
  page.server.answers.erase_session = () => new Promise((resolve) => (done = resolve));
  page.server.answers.unfinished_deletions = () => [old, its];
  const notice = node("deletion-toast");
  await ask(page, "a");
  await press("delete");
  readDeletions();
  await settled();
  assert.deepEqual([notice.hidden, notice.querySelectorAll(".deletion").length], [false, 1], "the other one's");
  notice.querySelector('[aria-label="Dismiss"]').click();
  readDeletions();
  await settled();
  assert.equal(notice.hidden, true, "nothing new to show");
  done();
  await settled();
  assert.deepEqual([notice.hidden, notice.querySelectorAll(".deletion").length], [false, 2], "what the deletion left is new");
  t.mock.timers.tick(2000);
  assert.doesNotMatch(said(), /Deleting/, "it was done within a second");
});

test("of two deletions of sessions with one name, the first answer leaves the words of the other (#1521)", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const page = await historyPage([], [stored("a", "One"), stored("b", "One")]);
  /** @type {(() => void)[]} */
  const answers = [];
  page.server.answers.erase_facts = () => ({ retired_cards: false, unreadable: [] });
  page.server.answers.erase_session = () => new Promise((resolve) => answers.push(() => resolve(null)));
  for (const id of ["a", "b"]) {
    await ask(page, id);
    await press("delete");
  }
  t.mock.timers.tick(1100);
  const says = [/Deleting One…/.test(said())];
  for (const answer of answers) {
    answer();
    await settled();
    says.push(/Deleting One…/.test(said()));
  }
  assert.deepEqual(says, [true, true, false]);
});

test("a session that starts again while the dialog is open closes it, and nothing is deleted (#1542)", async () => {
  /** @type {[string, any[], any[], any[], any[], "history" | "hidden"][]} */
  const cases = [
    ["a listed one resumes", [session("a", "ended", 9, { name: "One" })], [], [session("a", "running", 10, { name: "One" })], [], "history"],
    ["a hidden one comes back", [], [hidden("a", "One")], [session("a", "running", 10, { name: "One" })], [], "hidden"],
    ["its row says it has not ended", [], [hidden("a", "One")], [], [hidden("a", "One", { ended: false })], "hidden"],
  ];
  for (const [what, listed, kept, thenListed, thenKept, view] of cases) {
    const page = await historyPage(listed, kept);
    await page.open(view);
    page.server.answers.erase_facts = () => ({ retired_cards: false, unreadable: [] });
    await ask(page, "a");
    assert.ok(dialog().open, what);
    await page.now(thenListed, thenKept);
    assert.equal(dialog().open, false, what);
    assert.match(said(), /One has started again, so it can’t be deleted/, what);
    dismiss();
    await press("delete");
    assert.deepEqual(page.calls.filter(([command]) => command === "erase_session"), [], what);
  }
});

test("Show history is a palette action with no default key", () => {
  assert.equal([...initial.keymap.get("Workspace").values()].some((b) => b === "studio::ShowHistory"), false);
  assert.equal(windowBinding(initial.keymap, { key: "y", code: "KeyY", metaKey: true, ctrlKey: false, altKey: false, shiftKey: true }, false), undefined);
});
