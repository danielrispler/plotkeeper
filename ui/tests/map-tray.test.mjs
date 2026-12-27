// The Map view's "Ready for review" tray (tickets #336, #339 and #960): one row per PR, once its brief can be read or opened.
// Run on the `tsc` output.
import { test } from "node:test";
import assert from "node:assert/strict";
import { writtenBy } from "./brief-writers.mjs";
import { Live as El, connect, fakeDocument } from "./dom.mjs";

const els = new Map();
const get = (id) => {
  if (!els.has(id)) els.set(id, connect(Object.assign(new El("div"), { hidden: false })));
  return els.get(id);
};
const body = { dataset: {}, classList: { contains: () => true, add() {}, remove() {}, toggle() {} } };
globalThis.document = fakeDocument({ getElementById: get, body, createElementNS: (_ns, tag) => new El(tag) }, El);
globalThis.history = /** @type {any} */ ({ replaceState() {} });
globalThis.location = /** @type {any} */ ({ hash: "", pathname: "/", search: "" });
globalThis.matchMedia = /** @type {any} */ (() => ({ matches: false }));
globalThis.requestAnimationFrame = () => 0;
El.prototype.animate = () => {};
/** @type {Record<string, unknown>} */
const replies = {};
/** @type {[string, any][]} */
const sent = [];
/** @type {Record<string, ((event: { payload: string }) => void)[]>} */
const heard = {};
const kept = new Map();
globalThis.localStorage = /** @type {any} */ ({ getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => kept.set(key, value), removeItem: (key) => kept.delete(key) });
globalThis.window = /** @type {any} */ ({
  addEventListener() {},
  dispatchEvent() {},
  __TAURI__: {
    core: {
      // A reply that is a function answers each call, so a test can hold one back.
      invoke: (command, args) => {
        sent.push([command, args]);
        const reply = replies[command];
        return Promise.resolve(typeof reply === "function" ? reply(args) : (reply ?? null));
      },
    },
    event: {
      listen: (name, handler) => {
        heard[name] = [...(heard[name] ?? []), handler];
        return Promise.resolve(() => {});
      },
    },
  },
});

const { trayRows, startMapTray } = await import("../../dist/map-tray.js");
const { startMap, openMap } = await import("../../dist/map.js");

const pr = (number, title, brief = null) => ({ number, title, head: "aaa", brief });
const info = (extra = {}) => ({ stale: false, writing: false, chapters: ["Fog"], quiet: false, ...extra });
const three = ["Fog", "Broken laws", "Ratify"];

// Each case: the ready PRs, who writes briefs, the project's answer to automatic briefs ("on" unless given), and the rows: [number, title, note]. Every row is a button.
/** @type {{ name: string, ready: any[], who?: any, consent?: "on" | "off" | "ask" | "again", rows: [number, string, string][] }[]} */
const cases = [
  { name: "no PR ready, no row", ready: [], rows: [] },
  { name: "not written: a row that writes the brief when opened (an untitled PR is named by its number)", ready: [pr(7, "Fog on the map"), pr(9, "")], rows: [[7, "Fog on the map", "#7 · the brief is written when you open it"], [9, "PR #9", "#9 · the brief is written when you open it"]] },
  { name: "written ahead with no brief stored: no row until it lands", ready: [pr(7, "Fog", info({ writing: true, chapters: [] }))], rows: [] },
  { name: "a write Daniel started keeps a row", ready: [pr(7, "Fog", info({ writing: true, asked: true, chapters: [] }))], rows: [[7, "Fog", "#7 · writing the brief…"]] },
  { name: "a single stored brief", ready: [pr(7, "Fog", info())], rows: [[7, "Fog", "#7 · brief ready"]] },
  { name: "a stale brief opens and is rewritten then", ready: [pr(7, "Fog", info({ stale: true }))], rows: [[7, "Fog", "#7 · a newer push; rewritten when opened"]] },
  { name: "a stale brief being rewritten keeps its row", ready: [pr(7, "Fog", info({ stale: true, writing: true }))], rows: [[7, "Fog", "#7 · writing it again…"]] },
  { name: "a chaptered brief is one row, titled by the PR", ready: [pr(7, "PR briefs", info({ chapters: three }))], rows: [[7, "PR briefs", "#7 · brief ready"]] },
  { name: "a chaptered brief counts the chapters read", ready: [pr(7, "PR briefs", info({ chapters: three, chapters_read: [0, 2] }))], rows: [[7, "PR briefs", "#7 · 2 of 3 chapters read"]] },
  { name: "every chapter read says read", ready: [pr(7, "PR briefs", info({ chapters: three, chapters_read: [0, 1, 2] }))], rows: [[7, "PR briefs", "#7 · read"]] },
  { name: "a brief read as a whole says read", ready: [pr(7, "Fog", info({ read: true }))], rows: [[7, "Fog", "#7 · read"]] },
  { name: "a PR that fogs nothing at the tiers has no row", ready: [pr(7, "Docs", info({ chapters: [], quiet: true }))], rows: [] },
  { name: "a push that left nothing to explain keeps the row of the older brief", ready: [pr(7, "Docs", info({ stale: true, quiet: true }))], rows: [[7, "Docs", "#7 · nothing to explain at the newest push"]] },
  { name: "a failed write opens to try again", ready: [pr(7, "Fog", info({ chapters: [], failed: true }))], rows: [[7, "Fog", "#7 · the brief could not be written; open it to try again"]] },
  { name: "a failed rewrite of a stale brief opens to try again", ready: [pr(7, "Fog", info({ stale: true, failed: true }))], rows: [[7, "Fog", "#7 · it could not be rewritten; open it to try again"]] },
  { name: "a write the secret check stopped says so", ready: [pr(7, "Fog", info({ chapters: [], failed: true, refused: "Not sent: the secret check failed." })), pr(8, "Laws", info({ stale: true, failed: true, refused: "Not sent: the secret check failed." }))], rows: [[7, "Fog", "#7 · Not sent: the secret check failed. Open it to try again"], [8, "Laws", "#8 · Not sent: the secret check failed. Open it to try again"]] },
  { name: "without claude, a PR with no stored brief says briefs need Claude and still opens", ready: [pr(7, "Fog")], who: writtenBy("claude", ["codex"]), rows: [[7, "Fog", "#7 · briefs need Claude Code"]] },
  { name: "Codex chosen and missing is the one named", ready: [pr(7, "Fog")], who: writtenBy("codex", ["claude"]), rows: [[7, "Fog", "#7 · briefs need Codex"]] },
  { name: "a writer that writes none asks for another", ready: [pr(7, "Fog")], who: writtenBy("agy"), rows: [[7, "Fog", "#7 · briefs need another writer"]] },
  { name: "without claude, a stored brief still opens", ready: [pr(8, "Fog", info())], who: writtenBy("claude", ["codex"]), rows: [[8, "Fog", "#8 · brief ready"]] },
  { name: "after a push the row says why: the read carried over", ready: [pr(7, "Fog", info({ read: true, note: "Rebased onto main, nothing new in the PR" }))], rows: [[7, "Fog", "#7 · Rebased onto main, nothing new in the PR"]] },
  { name: "after a push the row says why: a chaptered brief rewritten (#477, part B)", ready: [pr(7, "PR briefs", info({ chapters: ["Fog", "Ratify"], note: "Rewritten after a new push; you had read 1 of 2" }))], rows: [[7, "PR briefs", "#7 · Rewritten after a new push; you had read 1 of 2"]] },
  { name: "while the newer push is not yet rewritten, the row says that, not the note", ready: [pr(7, "Fog", info({ stale: true, note: "Rewritten: the branch was rebased" }))], rows: [[7, "Fog", "#7 · a newer push; rewritten when opened"]] },
  { name: "a Since you read story is one row (#497)", ready: [pr(7, "PR briefs", info({ chapters: ["Fog", "Ratify"], since: "The fix since you read", since_chapters: ["The read", "The fog"] }))], rows: [[7, "PR briefs", "#7 · brief ready"]] },
  { name: "a short brief says the map changed", ready: [pr(7, "Add beta", info({ chapters: ["Add beta"], short: true }))], rows: [[7, "Add beta", "#7 · map changed"]] },
  { name: "a short brief after a push says the note", ready: [pr(7, "Add beta", info({ chapters: ["Add beta"], short: true, note: "New push touched nothing on your map" }))], rows: [[7, "Add beta", "#7 · New push touched nothing on your map"]] },
  { name: "a stale short brief says it is rewritten", ready: [pr(7, "Add beta", info({ chapters: ["Add beta"], short: true, stale: true }))], rows: [[7, "Add beta", "#7 · a newer push; rewritten when opened"]] },
  { name: "two PRs, one row each, the quiet one left out", ready: [pr(7, "A", info({ chapters: three })), pr(8, "B", info({ chapters: [], quiet: true })), pr(9, "C")], rows: [[7, "A", "#7 · brief ready"], [9, "C", "#9 · the brief is written when you open it"]] },
  // Without "on" (#1487) nothing is written by itself: the notes say what was explained, and only his own press is said to write.
  ...(/** @type {const} */ (["ask", "again", "off"])).flatMap((consent) => [
    { name: `${consent}: not written`, consent, ready: [pr(7, "Fog"), pr(8, "Laws", info({ chapters: [] }))], rows: /** @type {[number, string, string][]} */ ([[7, "Fog", "#7 · not explained yet"], [8, "Laws", "#8 · not explained yet"]]) },
    { name: `${consent}: a stale brief`, consent, ready: [pr(7, "Fog", info({ stale: true }))], rows: /** @type {[number, string, string][]} */ ([[7, "Fog", "#7 · explained at an older push"]]) },
    { name: `${consent}: a write nobody pressed for is not said to run`, consent, ready: [pr(7, "Fog", info({ writing: true, chapters: [] })), pr(8, "Laws", info({ writing: true, stale: true }))], rows: /** @type {[number, string, string][]} */ ([[7, "Fog", "#7 · not explained yet"], [8, "Laws", "#8 · explained at an older push"]]) },
    { name: `${consent}: a write he pressed for shows as today`, consent, ready: [pr(7, "Fog", info({ writing: true, asked: true, chapters: [] })), pr(8, "Laws", info({ writing: true, asked: true, stale: true }))], rows: /** @type {[number, string, string][]} */ ([[7, "Fog", "#7 · writing the brief…"], [8, "Laws", "#8 · writing it again…"]]) },
    { name: `${consent}: without claude, a PR with no stored brief says briefs need Claude`, consent, who: writtenBy("claude", ["codex"]), ready: [pr(7, "Fog")], rows: /** @type {[number, string, string][]} */ ([[7, "Fog", "#7 · briefs need Claude Code"]]) },
    { name: `${consent}: a current brief`, consent, ready: [pr(7, "Fog", info())], rows: /** @type {[number, string, string][]} */ ([[7, "Fog", "#7 · brief ready"]]) },
  ]),
];

test("the tray's rows: one per PR, once its brief can be read or opened", () => {
  for (const c of cases) {
    assert.deepEqual(trayRows(c.ready, c.consent ?? "on", c.who ?? null).map((r) => [r.number, r.title, r.note]), c.rows, c.name);
  }
});

const text = (node) => node.textContent;
const source = JSON.stringify({ version: 2, zones: [], parts: [{ id: "page", name: "page", caption: "", purpose: "", holds: [], tier: "core", paths: [] }], actors: [], links: [], laws: [] });
const state = (brief) => ({
    project: "/z", status: "loaded", source, from: "default-branch", pending: null, problems: [], reference: null, commit: null, note: null,
    user: { tiers: {}, positions: { page: [100, 100] } }, fog: {}, ci: null, runs: { paused: null, runs: [] }, stale: {}, stale_why: {}, catch_ups: {}, pr_consent: "on", reviews_alone: true,
    ratify: [], ready: [{ number: 7, title: "Fog", head: "a".repeat(40), brief }],
  });
startMap({ selectedProject: () => null, removeProject() {}, shown() {}, select() {}, history() {} });
startMapTray();
const rows = () => get("map-tray").querySelectorAll(".tray-row");
const settle = () => new Promise((done) => setTimeout(done, 30));

test("a PR written ahead with no brief gets its row once the brief is stored, while the tray is drawn", async () => {
  replies.map_state = state({ stale: false, writing: true, chapters: [], quiet: false });
  openMap("/z");
  await settle();
  assert.equal(rows().length, 0, "being written ahead, it has no row");
  replies.map_state = state({ stale: false, writing: false, chapters: ["Fog", "Ratify"], quiet: false });
  openMap("/z");
  await settle();
  assert.deepEqual(rows().map((r) => [r.getAttribute("data-pr"), r.tag, text(r.querySelector(".tray-note"))]), [["7", "button", "#7 · brief ready"]]);
});

test("an answer given in the panel, Settings or another tab changes the drawn tray", async () => {
  const { reloadMap } = await import("../../dist/map.js");
  const note = () => rows()[0].querySelector(".tray-note").textContent;
  for (const [consent, want] of [["ask", "#7 · not explained yet"], ["on", "#7 · the brief is written when you open it"], ["off", "#7 · not explained yet"]]) {
    replies.map_state = { ...state(null), pr_consent: consent };
    if (consent === "ask") openMap("/z");
    else await reloadMap();
    await settle();
    assert.equal(note(), want, consent);
  }
});

test("a row names the program its brief needs, as soon as another writes or the first one is there", async () => {
  const { startBriefWriter } = await import("../../dist/brief-writer.js");
  replies.map_state = state(null);
  openMap("/writer");
  await settle();
  const note = () => rows()[0].querySelector(".tray-note").textContent;
  for (const [who, want] of [[writtenBy("claude", ["codex"]), "#7 · briefs need Claude Code"], [writtenBy("codex", ["codex"]), "#7 · the brief is written when you open it"], [writtenBy("codex", []), "#7 · briefs need Codex"]]) {
    replies.brief_writers = who;
    startBriefWriter();
    await settle();
    assert.equal(note(), want);
  }
  replies.brief_writers = writtenBy("claude");
  startBriefWriter();
  await settle();
});

const tray = get("map-tray");
const toggle = () => tray.querySelector(".tray-toggle");
const show = async (count, project = "/z") => {
  const ready = Array.from({ length: count }, (_, i) => ({ ...pr(i + 1, "Change"), branch: "work-" + (i + 1) }));
  replies.map_state = { ...state(null), project, ready: [...ready, pr(99, "Quiet", info({ chapters: [], quiet: true }))] };
  openMap(project);
  await settle();
};

test("the tray counts only visible PRs and offers Show all beyond two, on the heading's line", async () => {
  const { hintOf } = await import("../../dist/dom.js");
  for (const count of [0, 1, 2, 3, 98]) {
    await show(count);
    assert.equal(rows().length, Math.min(count, 2), `${count}`);
    assert.equal(toggle()?.textContent, count > 2 ? `Show all (${count})` : undefined, `${count}`);
    if (count > 2) assert.ok(toggle().parentNode === tray.querySelector("h3").parentNode && toggle().parentNode !== tray, "beside the heading");
  }
  toggle().click();
  assert.equal(hintOf(toggle())?.textContent, "Show only the first two PRs");
});

test("a row's hint has the PR's number, its whole title and its whole note, in the open list and for the merged PR alone too", async () => {
  const { hintOf } = await import("../../dist/dom.js");
  const title = "Keep the selected chapter in view while the map pans under an open panel";
  const note = "Rewritten after a new push; you had read 1 of 2";
  const ready = Array.from({ length: 3 }, (_, i) => pr(i + 1, title, info({ note })));
  replies.map_state = { ...state(null), project: "/hints", ready };
  openMap("/hints");
  await settle();
  for (const count of [2, 3]) {
    assert.deepEqual(rows().map((row) => hintOf(row)?.textContent), [3, 2, 1].slice(0, count).map((n) => `Open #${n}: ${title}\n#${n} · ${note}`));
    toggle().click();
  }
  replies.pr_to_try = { ...team, title };
  await live("/hints-alone");
  assert.equal(hintOf(offered())?.textContent, `Open #412: ${title}\n#412 · merged · changed 3 parts`);
  replies.pr_to_try = null;
});

test("project session branches lead both views, newest PR first in each group", async () => {
  const { studio } = await import("../../dist/state.js");
  const session = (project, branch) => /** @type {import("../../dist/types.js").Session} */ ({ project, identity: { branch } });
  studio.listed = [session("/z", "work-1"), session("/other", "work-2"), session("/z", "work-3")];
  await show(6);
  const numbers = () => rows().map((row) => Number(row.dataset.pr));
  assert.deepEqual(numbers(), [3, 1]);
  toggle().click();
  assert.deepEqual(numbers(), [3, 1, 6, 5, 4, 2]);
  toggle().click();
  studio.listed = [];
});

test("Show fewer and Escape return focus to Show all", async () => {
  const { mapEscape } = await import("../../dist/map.js");
  await show(98);
  for (const close of [() => toggle().click(), mapEscape]) {
    toggle().click();
    assert.equal(toggle().textContent, "Show fewer");
    assert.equal(rows().length, 98);
    rows()[5].focus();
    close();
    assert.equal(rows().length, 2);
    assert.equal(toggle().textContent, "Show all (98)");
    assert.ok(document.activeElement === toggle());
  }
});

test("a redraw keeps the open tray's scroll position until the project changes", async () => {
  const { reloadMap } = await import("../../dist/map.js");
  await show(98);
  toggle().click();
  rows()[0].parentNode.scrollTop = 420;
  replies.map_state = { .../** @type {object} */ (replies.map_state), ready: Array.from({ length: 97 }, (_, i) => pr(i + 1, "Updated")) };
  await reloadMap();
  assert.equal(rows().length, 97);
  assert.equal(rows()[0].parentNode.scrollTop, 420);
  await show(98, "/other");
  assert.equal(rows().length, 2);
  await show(98);
  assert.equal(rows().length, 2);
});

// The merged PR to try (spec #1485, #1489): what `pr_to_try` answers, and the map it is offered on.
const team = { number: 412, title: "Add team invites", landed: "c".repeat(40), parts: 3 };
const asks = () => sent.filter(([command]) => command === "pr_to_try").length;
const offer = () => tray.querySelector(".tray-offer");
const offered = () => offer()?.querySelector("button");
const cross = () => offer()?.querySelectorAll("button")[1];
const landed = async (project) => {
  heard["map-landed"].forEach((handler) => handler({ payload: project }));
  await settle();
};
/** Shows `project` with `count` open PRs; `head` and `map_hash` are the map's own. */
const live = async (project, count = 0, head = "h1", map_hash = "m1") => {
  replies.map_state = { ...state(null), project, history: { head, map_hash }, ready: Array.from({ length: count }, (_, i) => pr(i + 1, "Change")) };
  openMap(project);
  await settle();
};
const redraw = async (extra) => {
  const { reloadMap } = await import("../../dist/map.js");
  replies.map_state = { .../** @type {object} */ (replies.map_state), ...extra };
  await reloadMap();
  await settle();
};
/** A `pr_to_try` that answers when told: each call's `resolve`, in order. */
const held = () => {
  /** @type {((reply: unknown) => void)[]} */
  const calls = [];
  replies.pr_to_try = () => new Promise((resolve) => calls.push(resolve));
  return calls;
};

test("the offer stands alone as a row, or as one line under open PRs, and with nothing to offer nothing is drawn", async () => {
  const line = "Or merged: #412 Add team invites";
  for (const { name, reply, count, headings, title, note } of [
    { name: "nothing to offer", reply: null, count: 0, headings: [] },
    { name: "alone", reply: team, count: 0, headings: ["Try it on a PR you may know"], title: "Add team invites", note: "#412 · merged · changed 3 parts" },
    { name: "alone, one part", reply: { ...team, parts: 1 }, count: 0, headings: ["Try it on a PR you may know"], title: "Add team invites", note: "#412 · merged · changed 1 part" },
    { name: "under two", reply: team, count: 2, headings: ["Ready for review"], title: line },
    { name: "under more, not counted", reply: team, count: 5, headings: ["Ready for review"], title: line },
    { name: "open PRs, nothing to offer", reply: null, count: 3, headings: ["Ready for review"] },
  ]) {
    replies.pr_to_try = reply;
    await live("/shown", count, name);
    assert.deepEqual(tray.querySelectorAll("h3").map(text), headings, name);
    assert.equal(tray.querySelector(".tray-list")?.querySelectorAll(".tray-row").length ?? 0, Math.min(count, 2), name);
    assert.equal(toggle()?.textContent, count > 2 ? `Show all (${count})` : undefined, name);
    assert.equal(offered()?.textContent, title && title + (note ?? ""), name);
    assert.equal(tray.childNodes.length > 0, headings.length > 0, name);
  }
  const { hintOf } = await import("../../dist/dom.js");
  replies.pr_to_try = team;
  await live("/shown", 1);
  assert.match(text(hintOf(offered())), /Add team invites/, "the cut line's hint has the full title");
  assert.equal(cross().getAttribute("aria-label"), "Dismiss the merged PR");
});

test("the page asks once per project, head and map text, on the live map alone", async () => {
  const { setTimelineView } = await import("../../dist/map.js");
  replies.pr_to_try = null;
  await live("/once");
  const before = asks();
  await redraw({ note: "another draw" });
  assert.equal(asks(), before, "a redraw asks nothing");
  await redraw({ history: { head: "h2", map_hash: "m1" } });
  assert.equal(asks(), before + 1, "a new head");
  await redraw({ history: { head: "h2", map_hash: "m2" } });
  assert.equal(asks(), before + 2, "a new map text");
  await landed("/once");
  assert.equal(asks(), before + 2, "map-landed with no offer asks nothing");
  replies.pr_to_try = team;
  await redraw({ history: { head: "h3", map_hash: "m2" } });
  assert.ok(offer());
  setTimelineView(true);
  assert.equal(offer(), null, "not beside a past moment");
  const now = asks();
  await redraw({ history: { head: "h4", map_hash: "m2" } });
  assert.deepEqual([asks(), offer()], [now, null], "nor asked for there");
  setTimelineView(false);
  await settle();
  assert.ok(offer());
  assert.equal(asks(), now + 1);
});

test("a late answer is only for the project, head and map it was asked for", async () => {
  const calls = held();
  await live("/one");
  await live("/two");
  calls[1](null);
  await settle();
  calls[0](team);
  await settle();
  assert.equal(offer(), null, "another project's");
  await redraw({ history: { head: "h2", map_hash: "m1" } });
  await redraw({ history: { head: "h3", map_hash: "m1" } });
  calls[3]({ ...team, number: 3 });
  await settle();
  calls[2]({ ...team, number: 2 });
  await settle();
  assert.match(offered().textContent, /#3 /, "an older head's");
});

test("a story stored takes the offer away, one stored while the answer is on its way too", async () => {
  replies.pr_to_try = team;
  await live("/story");
  offered().focus();
  replies.pr_to_try = null;
  await landed("/elsewhere");
  assert.ok(offer());
  await landed("/story");
  assert.equal(offer(), null);
  assert.ok(document.activeElement === get("map-body").querySelector(".map-canvas"), "the focus goes to the canvas");
  const calls = held();
  await live("/story-early");
  await landed("/story-early");
  calls[0](team);
  await settle();
  assert.equal(offer(), null, "the first answer is from before the story");
  calls[1](null);
  await settle();
  assert.equal(offer(), null);
});

test("a failed question keeps what shows", async () => {
  replies.pr_to_try = team;
  await live("/fails");
  replies.pr_to_try = () => Promise.reject(new Error("git"));
  await landed("/fails");
  assert.ok(offer());
});

test("a redraw keeps the focus on the offer and on its ×, in either layout", async () => {
  replies.pr_to_try = team;
  for (const count of [0, 3]) {
    await live("/focus", count);
    for (const control of [offered, cross]) {
      control().focus();
      const was = control();
      await redraw({ note: `${count} ${control === cross}` });
      assert.ok(control() !== was && document.activeElement === control(), `${count}`);
      // A PR opened or closed meanwhile moves the offer from one layout to the other.
      await redraw({ ready: count ? [] : [pr(9, "New")] });
      assert.ok(document.activeElement === control(), `${count}, moved`);
      await redraw({ ready: Array.from({ length: count }, (_, i) => pr(i + 1, "Change")) });
    }
  }
});

test("× dismisses the offer for good in this project, and hands the focus on", async () => {
  for (const count of [0, 2, 5]) {
    const project = `/dismiss-${count}`;
    replies.pr_to_try = team;
    await live(project, count);
    const calls = held();
    // An answer on its way, and a redraw, bring nothing back.
    await landed(project);
    cross().click();
    assert.equal(offer(), null);
    const next = count ? rows().at(-1) : get("map-body").querySelector(".map-canvas");
    assert.ok(document.activeElement === next, `${count}: the focus`);
    calls[0](team);
    await settle();
    await redraw({ note: "again" });
    assert.equal(offer(), null);
    const before = asks();
    await live(project, count, "h2");
    assert.deepEqual([offer(), asks()], [null, before], "nor is it asked for again");
  }
  replies.pr_to_try = team;
  await live("/dismiss-not");
  assert.ok(offer(), "another project keeps its own");
});

test("a dismissal survives a reload, and holds for the page when the browser keeps nothing", async () => {
  replies.pr_to_try = team;
  const real = globalThis.localStorage;
  globalThis.localStorage = /** @type {any} */ ({ getItem() { throw new Error("blocked"); }, setItem() { throw new Error("blocked"); } });
  await live("/blocked");
  cross().click();
  await redraw({ note: "again" });
  assert.equal(offer(), null);
  globalThis.localStorage = real;
  // The page loaded again: a tray that remembers only what the browser kept draws last.
  const again = /** @type {typeof import("../../dist/map-tray.js")} */ (await import(/** @type {string} */ ("../../dist/map-tray.js?reload")));
  again.startMapTray();
  await live("/dismiss-0");
  assert.equal(offer(), null);
  await live("/reloaded");
  assert.ok(offer());
});

test("pressing the offer opens its panel at the landed commit and asks for no write", async () => {
  const { panelShown, showPanel, startPanel } = await import("../../dist/panel.js");
  const { prPanelIn } = await import("../../dist/pr-panel.js");
  document.querySelector = (selector) => (selector === ".rail" ? get("rail") : null);
  startPanel({ history() {}, diff() {}, log: async () => {}, deselect() {}, pr: prPanelIn });
  replies.pr_to_try = team;
  replies.pr_panel = { number: 412, title: team.title, branch: null, head: team.landed, merged: true, brief_head: null, chapters_read: [], since_chapters: [], map_changes: null, files: [], past: { reason: null, state: "ready", rewrite_with_gh: false, median_ms: null, estimate: { text: "$0.19–$0.34", measured: null } } };
  await live("/press");
  sent.length = 0;
  offered().click();
  await settle();
  assert.deepEqual(panelShown(), { kind: "pr", project: "/press", number: 412, landed: team.landed });
  assert.deepEqual([...new Set(sent.map(([command]) => command))].sort(), ["past_story_gh", "pr_brief_stored", "pr_panel", "pr_ratify"]);
  assert.equal(sent.find(([command]) => command === "pr_panel")[1].landed, team.landed);
  showPanel(null);
});

test("a brief being written, then why it did not open, takes the place of the row's note, in its hint too, and the why outlasts a redraw", async () => {
  const { openBriefOf } = await import("../../dist/map-brief.js");
  const { hintOf } = await import("../../dist/dom.js");
  replies.pr_to_try = null;
  await live("/why", 1);
  const inTray = "#map-tray ";
  document.querySelector = (selector) => (selector.startsWith(inTray) ? tray.querySelector(selector.slice(inTray.length)) : null);
  Object.assign(window, { setTimeout });
  /** @param {string} note @param {string} when */
  const says = (note, when) => {
    assert.equal(rows()[0].querySelector(".tray-note").textContent, note, when);
    assert.equal(hintOf(rows()[0])?.textContent, `Open #1: Change\n${note}`, when);
  };
  replies.pr_brief = { writing: true };
  await openBriefOf("/why", 1, 0);
  says("#1 · writing the brief…", "being written");
  const why = "gh pr diff 1: could not find the pull request, or its head was deleted";
  replies.pr_brief = () => Promise.reject(new Error(why));
  await openBriefOf("/why", 1, 0);
  says(why, "failed");
  await redraw({ note: "again" });
  says(why, "drawn again");
});
