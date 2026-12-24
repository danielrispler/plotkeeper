// The part sheet's folds under the catch-up card (spec #633, ticket #637), run on the `tsc` output through `sheetCard` on the stand-in DOM:
// the purpose whole, the status row (the tier in place, the CI chip; spec #1011, ticket #1014), and the sections folded,
// each on its own, ordered Laws, Talks to, This session here, Holds, History. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, Live, connect, fakeDocument, tauri } from "./dom.mjs";

// The part's ruled-out notes (spec #1134) as the server holds them: dismiss and restore flip `dismissed_at`.
/** @type {any[]} */
let ruledNotes = [];
const ruledCalls = [];
// While set, a dismiss or restore is saved only once it settles.
/** @type {Promise<void> | null} */
let held = null;
/** @type {import("../../dist/types.js").HistoryPage} */
let page = { history: null, entries: [], cursor: null, stop: "start", reached: null };
/** @type {((cursor?: number) => unknown) | null} */
let historyReply = null;
tauri(ruledCalls, (command, args) => {
  if (command === "map_history") return typeof historyReply === "function" ? historyReply(args.cursor) : page;
  if (command === "ruled_out") return ruledNotes.filter((note) => note.parts.includes(args.part)).map((note) => ({ ...note }));
  if (command === "ruled_out_dismiss" || command === "ruled_out_restore") {
    const save = () => {
      for (const note of ruledNotes.filter((each) => each.id === args.id)) {
        if (command === "ruled_out_dismiss") note.dismissed_at = Date.now();
        else delete note.dismissed_at;
      }
      return null;
    };
    return held === null ? save() : held.then(save);
  }
  return null;
});
globalThis.document = fakeDocument({ body: new El("body") });
// The stand-in media query: never reduced motion.
globalThis.matchMedia = () => /** @type {any} */ ({ matches: false, addEventListener() {} });
// The page store: a stand-in `localStorage` the tests fill and read.
const stored = new Map();
globalThis.localStorage = /** @type {any} */ ({
  getItem: (key) => stored.get(key) ?? null,
  setItem: (key, value) => void stored.set(key, String(value)),
  removeItem: (key) => void stored.delete(key),
});
const { sheetCard, startMapSheet } = await import("../../dist/map-sheet.js");
const { SHEET } = await import("../../dist/explanations.js");
const { hintOf } = await import("../../dist/dom.js");
const { drawStrip } = await import("../../dist/map-history.js");
const { studio } = await import("../../dist/state.js");

const all = (node) => [node, ...node.childNodes.filter((child) => child instanceof El).flatMap(all)];
const classed = (node, name) => all(node).filter((each) => each.className.split(" ").includes(name));
const byId = (node, id) => all(node).find((each) => each.id === id);

/** @type {import("../../dist/map-model.js").Part} */
const store = {
  id: "store",
  name: "Store",
  caption: "Keeps the map state",
  purpose: "Reads and writes each project's state.",
  tier: "core",
  paths: ["store/**"],
  holds: [{ name: "State file", text: "One per project.", paths: ["store/state.rs"] }],
};
const laws = [
  { id: "store-atomic", on: "store", text: "A write is atomic", backing: "check" },
  { id: "store-lazy", on: "store", text: "Reads are lazy", backing: "trust" },
];
const links = [{ id: "server-store", from: "server", to: "store", kind: "import" }];
const ciOf = (status) => ({ status, parts: status === "broken" ? ["store"] : [], earlier: false, tail: status === "broken" ? "test failed" : null, run_url: "https://example.test/run/1", at: "2026-11-25T10:00:00Z" });
// The view with only what the sheet reads; `ci` is main's last run, null for none read.
/**
 * @param {{ ci?: any, scrub?: any, project?: string }} [given]
 * @returns {import("../../dist/map.js").MapView}
 */
const view = ({ ci = null, scrub = null, project = "/w/app" } = {}) => /** @type {any} */ ({
  project,
  scrub,
  positions: {},
  slots: {},
  doc: { parts: [store, { id: "server", name: "Server", caption: "", purpose: "", holds: [], tier: "core", paths: [] }], actors: [], links, laws },
  state: { source: null, user: { tiers: {}, fog: { parts: {} } }, ratify: [], ci, fog: {}, catch_ups: {}, law_patches: [] },
});
const explanations = (on) => {
  studio.files = { ...studio.files, settings: { ...studio.files.settings, explanations: on } };
};
// The sheet's folds that show, each its title.
const folds = (card) => classed(card, "sheet-fold").filter((fold) => !fold.hidden);
const visible = (node) => node.hidden ? [] : [node, ...node.childNodes.filter((child) => child instanceof El).flatMap(visible)];
const detailsOf = (card) => all(card).find((each) => each.tag === "button" && each.text === "Details");
const titles = (card) => folds(card).map((fold) => classed(fold, "sheet-fold-title")[0].text);
// No fold kept open. An empty store is not used: a browser that keeps nothing reads as empty, and the page then keeps what was opened.
const fresh = () => void stored.set("map-sheet-folds", "[]");
const fold = (card, title) => folds(card).find((each) => classed(each, "sheet-fold-title")[0].text === title);

// "This session here" shows only with a session's story open beside the sheet: the page's deps say which panel shows.
let story = false;
const session = { id: "s1", turns: [] };
startMapSheet({ besideSheet() {}, panelShown: () => (story ? { kind: "story", session: "s1" } : null), headline: () => null, show() {}, openPrPanel() {} });

test("the folds run Laws, Talks to, Holds, History, with This session here third while a story is open, and no chips row", () => {
  explanations(false);
  story = false;
  const plain = sheetCard(view({ ci: ciOf("passed") }), store).card;
  assert.deepEqual(titles(plain), ["Laws", "Talks to", "Holds", "History"]);
  assert.equal(classed(plain, "sheet-chips").length, 0, "no chips row");
  story = true;
  studio.selection = /** @type {any} */ ({ session, agent: null });
  assert.deepEqual(titles(sheetCard(view({ ci: ciOf("passed") }), store).card), ["Laws", "Talks to", "This session here", "Holds", "History"]);
  story = false;
  studio.selection = null;
});

test("Details remembers its state across parts when the browser refuses writes", () => {
  const storage = globalThis.localStorage;
  stored.set("map-sheet-details", "false");
  globalThis.localStorage = { ...storage, setItem() { throw new Error("Storage quota exceeded"); } };
  try {
    const first = detailsOf(sheetCard(view(), store).card);
    assert.equal(first.getAttribute("aria-expanded"), "false");
    first.listeners.click();
    const other = { ...store, id: "server" };
    assert.equal(detailsOf(sheetCard(view(), other).card).getAttribute("aria-expanded"), "true");
    first.listeners.click();
    assert.equal(detailsOf(sheetCard(view(), other).card).getAttribute("aria-expanded"), "false");
  } finally {
    globalThis.localStorage = storage;
  }
});

// The status row's CI chip, one row per `sheetCi` state: its words, its hint (the run's `ciLine`) and whether pressing it can open the drawer.
test("the CI chip, by what main's last run said: its words, its hint the run's line, and a press only where there is something to show", () => {
  explanations(false);
  const earlier = { ...ciOf("passed"), earlier: true };
  const elsewhere = { ...ciOf("broken"), parts: ["server"] };
  const rows = [
    { name: "none: no check-backed law here", ci: ciOf("passed"), part: { ...store, id: "trusted" }, chip: null },
    { name: "passing", ci: ciOf("passed"), chip: "✓ CI passing", hint: "CI on main passed", press: true },
    { name: "failing elsewhere", ci: elsewhere, chip: "CI failing", hint: "A test that backs laws here failed on main", press: true },
    { name: "not run", ci: ciOf("not-run"), chip: "CI failed", hint: "CI on main failed, but the law tests did not run", press: true },
    { name: "unreadable", ci: ciOf("unreadable"), chip: "CI failed", hint: "CI on main failed and its log cannot be read", press: true },
    { name: "not read yet", ci: null, chip: "CI not read", hint: "CI on main has not been read", press: false },
    { name: "an earlier commit's", ci: earlier, chip: "✓ CI passing", hint: "CI on main passed (for an earlier commit; a newer run is going)", press: true },
  ];
  for (const { name, ci, part = store, chip, hint, press } of rows) {
    const { card } = sheetCard(view({ ci }), part);
    const found = classed(card, "sheet-ci-chip");
    if (chip === null) {
      assert.equal(found.length, 0, name);
      continue;
    }
    assert.equal(found.length, 1, name);
    assert.equal(found[0].text, chip, name);
    assert.equal(hintOf(found[0])?.textContent, hint, `${name}: hint`);
    assert.equal(found[0].tag === "button", press, `${name}: pressable`);
    assert.equal(classed(card, "sheet-ci-fail").length, 0, `${name}: not the red row`);
    assert.equal(visible(card).includes(found[0]), ci?.status !== "passed", `${name}: with Details closed`);
    detailsOf(card).listeners.click();
    assert.ok(visible(card).includes(found[0]), `${name}: with Details open`);
    detailsOf(card).listeners.click();
  }
  // The CI fold and the broken-law line above the card are gone.
  const { card } = sheetCard(view({ ci: ciOf("broken") }), store);
  assert.ok(!titles(card).includes("CI on main"));
  assert.equal(classed(card, "sheet-mark-broken").length, 0);
  assert.equal(classed(card, "sheet-ci").length, 0);
});

test("a run that breaks one of this part's laws makes the chip one red row, \"✕ A law's test failed on main\" with a quiet Log, outside Details", () => {
  explanations(false);
  fresh();
  const { card } = sheetCard(view({ ci: ciOf("broken") }), store);
  const row = classed(card, "sheet-ci-fail")[0];
  assert.ok(row, "the red row");
  assert.equal(row.getAttribute("role"), "status");
  assert.equal(classed(row, "sheet-ci-words")[0].text, "✕ A law's test failed on main");
  assert.deepEqual(all(row).filter((each) => each.tag === "button").map((each) => each.text), ["Log"]);
  assert.equal(hintOf(all(row).find((each) => each.tag === "button"))?.textContent, "A test that backs laws here failed on main");
  assert.equal(classed(card, "sheet-ci-chip").length, 0, "no second chip");
  assert.ok(visible(card).includes(row));
  assert.ok(!visible(card).includes(classed(card, "sheet-tier")[0]));
  // The folds stay folded: nothing leads, nothing is forced open.
  assert.deepEqual(titles(card), ["Laws", "Talks to", "Holds", "History"]);
  assert.ok(folds(card).every((each) => !each.open));
});

test("a past commit's sheet shows the tier as text, no tier buttons to press and no CI chip", () => {
  explanations(false);
  const { card } = sheetCard(view({ ci: ciOf("broken"), scrub: { commit: "abc" } }), store);
  const tier = classed(card, "sheet-tier")[0];
  assert.equal(tier.tag, "span");
  assert.equal(tier.text, "Core");
  assert.equal(classed(card, "sheet-tier-panel").length, 0);
  assert.equal(classed(card, "sheet-ci-chip").length + classed(card, "sheet-ci-fail").length, 0);
});

test("Core ▾ opens the tier buttons in place and closes them; they stay open after a tier press and a ? flip, and a part's sheet starts closed", () => {
  explanations(false);
  const open = (card) => classed(card, "sheet-tier")[0].getAttribute("aria-expanded");
  const panel = (card) => classed(card, "sheet-tier-panel")[0];
  const first = sheetCard(view(), store).card;
  const button = classed(first, "sheet-tier")[0];
  assert.equal(button.tag, "button");
  assert.equal(button.text, "Core");
  assert.equal(hintOf(button)?.textContent, SHEET.tier);
  assert.equal(open(first), "false");
  assert.equal(panel(first).hidden, true);
  button.listeners.click();
  assert.equal(open(first), "true");
  assert.equal(panel(first).hidden, false);
  assert.deepEqual(classed(panel(first), "btn").map((each) => each.text), ["Core", "Interface-only", "Black box"]);
  // A tier press, then a ? flip, each draw the sheet again: it stays open.
  classed(panel(first), "btn")[1].listeners.click();
  assert.equal(open(sheetCard(view(), store).card), "true", "after a tier press");
  explanations(true);
  const flipped = sheetCard(view(), store).card;
  assert.equal(open(flipped), "true", "after a ? flip");
  assert.equal(panel(flipped).hidden, false);
  // The selected tier's meaning shows under the buttons while the explanations are on.
  assert.equal(classed(panel(flipped), "explain-choice")[0].text, SHEET.tiers.core);
  explanations(false);
  // Another part's sheet starts closed, and so does another project's part of the same id; coming back does not find it still open.
  /** @type {import("../../dist/map-model.js").Part} */
  const server = { id: "server", name: "Server", caption: "", purpose: "", holds: [], tier: "core", paths: [] };
  const others = [
    { name: "another part", other: () => sheetCard(view(), server).card },
    { name: "another project's part of the same id", other: () => sheetCard(view({ project: "/w/other" }), store).card },
  ];
  for (const { name, other } of others) {
    const opened = sheetCard(view(), store).card;
    if (open(opened) === "false") classed(opened, "sheet-tier")[0].listeners.click();
    assert.equal(open(sheetCard(view(), store).card), "true", `${name}: open before`);
    assert.equal(open(other()), "false", name);
    assert.equal(open(sheetCard(view(), store).card), "false", `${name}: coming back`);
  }
  // Pressing again closes it.
  const again = sheetCard(view(), store).card;
  classed(again, "sheet-tier")[0].listeners.click();
  classed(again, "sheet-tier")[0].listeners.click();
  assert.equal(open(again), "false");
  assert.equal(panel(again).hidden, true);
  assert.equal(open(sheetCard(view(), store).card), "false");
});

// The two fold families (spec #1029, ticket #1031), each drawn by its sheet: the part sheet's and the zone sheet's, each its own titles,
// hover lines, first-open folds and page store.
const { zoneSheetCard } = await import("../../dist/map-zone-sheet.js");
const { SHEET_FOLDS, ZONE_FOLDS } = await import("../../dist/explanations.js");
const zone = { id: "z", name: "Z", caption: "c", purpose: "" };
const zoneView = { ...view(), zoneOf: { store: "z" }, doc: { ...view().doc, zones: [zone] } };
const sheets = [
  {
    name: "the part sheet",
    store: "map-sheet-folds",
    draw: () => folds(sheetCard(view({ ci: ciOf("passed") }), store).card),
    // Nothing kept is an empty store here: a browser that keeps nothing reads as empty, and the page then keeps what was opened.
    reset: fresh,
    titles: [["laws", "Laws"], ["talks", "Talks to"], ["holds", "Holds"], ["history", "History"]],
    hints: SHEET_FOLDS,
    first: [],
    opened: ["laws", "talks"],
  },
  {
    name: "the zone sheet",
    store: "map-zone-sheet-folds",
    draw: () => classed(zoneSheetCard(zoneView, zone, { show() {}, close() {}, opened: new Set(), flipped() {} }), "sheet-fold"),
    reset: () => void stored.delete("map-zone-sheet-folds"),
    titles: [["parts", "Parts"], ["laws", "Laws"], ["talks", "Talks to"], ["inside", "Inside"]],
    hints: ZONE_FOLDS,
    first: ["parts"],
    opened: ["parts", "laws", "talks"],
  },
];
const openKeys = (drawn) => drawn.filter((each) => each.open).map((each) => each.dataset.fold);

test("each sheet's folds open on their own, with its own titles and hover lines, and the ones Daniel opened open again from its own page store", () => {
  explanations(false);
  for (const sheet of sheets) {
    const other = sheets.find((each) => each !== sheet);
    sheet.reset();
    const first = sheet.draw();
    assert.deepEqual(first.map((each) => [each.dataset.fold, classed(each, "sheet-fold-title")[0].text]), sheet.titles, `${sheet.name}: titles`);
    for (const each of first) assert.equal(hintOf(classed(each, "sheet-fold-summary")[0])?.textContent, sheet.hints[each.dataset.fold], `${sheet.name}: ${each.dataset.fold}'s hover`);
    assert.deepEqual(openKeys(first), sheet.first, `${sheet.name}: open at first`);
    // No fold belongs to a group that closes the others.
    assert.ok(first.every((each) => !each.hasAttribute("name")), `${sheet.name}: no name`);
    const [otherStore, otherOpen] = [stored.get(other.store), openKeys(other.draw())];
    // He opens Laws, then Talks to: both stay open, kept in this sheet's store alone.
    for (const key of ["laws", "talks"]) {
      const each = first.find((fold) => fold.dataset.fold === key);
      each.open = true;
      each.listeners.toggle();
    }
    assert.deepEqual(openKeys(first), sheet.opened, `${sheet.name}: both open`);
    assert.deepEqual(JSON.parse(stored.get(sheet.store)), sheet.opened, `${sheet.name}: kept`);
    assert.equal(stored.get(other.store), otherStore, `${sheet.name}: ${other.name}'s store untouched`);
    // Another sheet, or a reload: the same folds open, and the other family's sheet opens as it did.
    const again = sheet.draw();
    assert.deepEqual(openKeys(again), sheet.opened, `${sheet.name}: open again`);
    assert.deepEqual(openKeys(other.draw()), otherOpen, `${sheet.name}: ${other.name} as it was`);
    // He closes Laws: it is no longer kept.
    const laws = again.find((fold) => fold.dataset.fold === "laws");
    laws.open = false;
    laws.listeners.toggle();
    assert.deepEqual(JSON.parse(stored.get(sheet.store)), sheet.opened.filter((key) => key !== "laws"), `${sheet.name}: closed`);
  }
  // What a page store holds from before is what opens: the part sheet's Tier and CI on main folds are gone, and their old keys open nothing.
  stored.set("map-sheet-folds", JSON.stringify(["history", "tier", "ci"]));
  assert.deepEqual(openKeys(sheets[0].draw()), ["history"]);
  fresh();
});

test("History and This session here draw only their body inside their fold: the fold's summary is the one heading", async () => {
  explanations(true);
  fresh();
  story = true;
  studio.selection = /** @type {any} */ ({ session, agent: null });
  const v = view({ ci: ciOf("passed") });
  const { card, extra } = sheetCard(v, store);
  drawStrip(v, "store", extra);
  await new Promise((done) => setTimeout(done, 0));
  const headings = all(card).filter((each) => /^h[1-6]$/.test(each.tag)).map((each) => each.text);
  assert.ok(!headings.includes("History"), "no History heading besides its fold's");
  assert.ok(!headings.includes("This session here"), "no This session here heading besides its fold's");
  assert.equal(classed(card, "sheet-heading").length, 0);
  // The strip and the session's turns sit in their folds' bodies.
  assert.equal(classed(fold(card, "History"), "hist").length, 1);
  assert.equal(classed(fold(card, "This session here"), "sheet-here").length, 1);
  story = false;
  studio.selection = null;
});

test("with explanations on, each fold's line is the first thing in its body, the summary described by it; off, there is none", () => {
  explanations(true);
  fresh();
  const { card } = sheetCard(view({ ci: ciOf("passed") }), store);
  const lines = { Laws: SHEET.laws, "Talks to": SHEET.talksTo, Holds: SHEET.holds, History: SHEET.history };
  for (const [title, words] of Object.entries(lines)) {
    const each = fold(card, title);
    const body = classed(each, "sheet-fold-body")[0];
    const first = body.childNodes.find((child) => child instanceof El);
    assert.equal(first?.text, words, `${title}'s line`);
    assert.equal(byId(card, classed(each, "sheet-fold-summary")[0].getAttribute("aria-describedby"))?.text, words);
  }
  explanations(false);
  const off = sheetCard(view({ ci: ciOf("passed") }), store).card;
  assert.ok(folds(off).every((each) => classed(each, "explain").length === 0));
  // Off, a summary is described only by its own hint.
  assert.ok(folds(off).every((each) => {
    const summary = classed(each, "sheet-fold-summary")[0];
    return summary.getAttribute("aria-describedby") === summary.getAttribute("data-hint");
  }));
});

test("the part's purpose or caption comes before the caught-up row, and a backtick span is code", () => {
  explanations(false);
  const rows = [
    { part: store, words: "Reads and writes each project's state.", code: "" },
    { part: { ...store, purpose: "" }, words: "Keeps the map state", code: "" },
    { part: { ...store, purpose: "Serves the page that `plotkeeper` starts." }, words: "Serves the page that plotkeeper starts.", code: "plotkeeper" },
  ];
  for (const { part, words, code } of rows) {
    const { card } = sheetCard(view(), part);
    const order = /** @type {any[]} */ (/** @type {unknown} */ (card.childNodes)).filter((child) => child instanceof El).map((each) => each.className.split(" ")[0]);
    const description = part.purpose ? "sheet-purpose" : "sheet-caption";
    assert.deepEqual(order.slice(0, 4), ["sheet-header", description, "here-slot", "catch-up-card"]);
    assert.equal(classed(card, part.purpose ? "sheet-caption" : "sheet-purpose").length, 0);
    const purpose = classed(card, description)[0];
    assert.equal(purpose.text, words);
    assert.equal(all(purpose).filter((each) => each.nodeName === "CODE").map((each) => each.text).join(), code);
    assert.equal(classed(card, "sheet-more").length, 0);
  }
});

// The fold module serves a fold family (spec #1029, ticket #1031): its page store, titles, hover lines and the keys open at first.
const { fold: drawFold } = await import("../../dist/map-sheet-folds.js");
const family = (store, open = []) => ({ store, titles: { a: "Alpha", b: "Beta" }, hints: { a: "About alpha", b: "About beta" }, open });
/** Opens or closes a drawn fold the way Daniel does: the node's own toggle. */
const flip = (drawn, open) => {
  drawn.node.open = open;
  /** @type {any} */ (drawn.node).listeners.toggle();
};
const isOpen = (fam, key) => drawFold(fam, key, "", false, []).node.open;
// A browser that keeps nothing: reads find nothing and writes are dropped.
const keepsNothing = (run) => {
  const real = globalThis.localStorage;
  globalThis.localStorage = /** @type {any} */ ({ getItem: () => null, setItem() {}, removeItem() {} });
  try {
    run();
  } finally {
    globalThis.localStorage = real;
  }
};

test("with no page store, each family keeps its own open state for the page's life", () => {
  keepsNothing(() => {
    const one = family("fam-one-fallback");
    const two = family("fam-two-fallback");
    flip(drawFold(one, "a", "", false, []), true);
    assert.equal(isOpen(one, "a"), true);
    assert.equal(isOpen(two, "a"), false);
    flip(drawFold(two, "b", "", false, []), true);
    assert.equal(isOpen(one, "b"), false);
    assert.equal(isOpen(two, "b"), true);
  });
});

test("a family's open-at-first key opens when nothing is kept, and a kept state overrides it", () => {
  keepsNothing(() => assert.equal(isOpen(family("fam-first-none", ["a"]), "a"), true));
  const fam = family("fam-first-store", ["a"]);
  assert.equal(isOpen(fam, "a"), true);
  assert.equal(isOpen(fam, "b"), false);
  stored.set("fam-first-store", "[]");
  assert.equal(isOpen(fam, "a"), false, "a kept empty set closes it");
  stored.set("fam-first-store", '["b"]');
  assert.deepEqual([isOpen(fam, "a"), isOpen(fam, "b")], [false, true]);
  // The toggle a fold drawn open fires keeps nothing: only Daniel's own flip is kept.
  const drawn = drawFold(family("fam-first-toggle", ["a"]), "a", "", false, []);
  /** @type {any} */ (drawn.node).listeners.toggle();
  assert.equal(stored.has("fam-first-toggle"), false, "the drawn state's toggle wrote the page store");
});

// The Ruled out fold (spec #1134, ticket #1139): its place, its count, its rows and what dismissing does.
const { ruledAge, ruledCopy, startRuledOut } = await import("../../dist/map-ruled-out.js");
const opened = [];
let kept = false;
startRuledOut({ kept: () => kept, open: (...args) => void opened.push(args) });
const day = 24 * 60 * 60 * 1000;
const later = () => new Promise((done) => setTimeout(done, 20));
/** @returns {import("../../dist/types.js").RuledOutNote} */
const noteAt = (id, ago, over = {}) => ({
  id, session: "s1", turn: "t1", at: Date.now() - ago * day, tag: "you", text: `Ruled out ${id}: no.`, quote: "q", source: "prompt",
  you: { said: `my words for ${id}` }, parts: ["store"], ...over,
});
const drawn = async (given = view()) => {
  const { card } = sheetCard(given, store);
  await later();
  return card;
};

test("the Ruled out fold is absent with no notes, sits after Holds (or after This session here) and before History, and its glance counts the live ones", async () => {
  explanations(false);
  fresh();
  const rows = [
    { name: "no notes", notes: [], titles: ["Laws", "Talks to", "Holds", "History"] },
    { name: "only a dismissed note", notes: [noteAt("a", 1, { dismissed_at: 1 })], titles: ["Laws", "Talks to", "Holds", "Ruled out", "History"], glance: "0" },
    { name: "two live, one dismissed", notes: [noteAt("a", 1), noteAt("b", 2), noteAt("c", 3, { dismissed_at: 1 })], titles: ["Laws", "Talks to", "Holds", "Ruled out", "History"], glance: "2" },
    { name: "with This session here", notes: [noteAt("a", 1)], story: true, titles: ["Laws", "Talks to", "This session here", "Holds", "Ruled out", "History"], glance: "1" },
    { name: "a part with no Holds", notes: [noteAt("a", 1)], part: { ...store, holds: [] }, titles: ["Laws", "Talks to", "Ruled out", "History"], glance: "1" },
    { name: "another part's notes", notes: [noteAt("a", 1, { parts: ["server"] })], titles: ["Laws", "Talks to", "Holds", "History"] },
  ];
  for (const { name, notes, story: beside = false, part = store, titles: expected, glance } of rows) {
    ruledNotes = notes;
    story = beside;
    studio.selection = beside ? /** @type {any} */ ({ session, agent: null }) : null;
    const { card } = sheetCard(view(), part);
    await later();
    assert.deepEqual(titles(card), expected, name);
    if (glance !== undefined) assert.equal(classed(fold(card, "Ruled out"), "sheet-fold-value")[0].text, glance, `${name}: glance`);
  }
  story = false;
  studio.selection = null;
  ruledNotes = [];
});

test("ruledAge counts days under a week, then weeks, then months", () => {
  const now = Date.UTC(2026, 11, 11);
  /** @type {[number, string][]} */
  const rows = [[0, "0d"], [5, "5d"], [6.9, "6d"], [7, "1w"], [28, "4w"], [29.9, "4w"], [30, "1mo"], [75, "2mo"]];
  for (const [days, words] of rows) assert.equal(ruledAge(now - days * day, now), words, `${days} days`);
});

test("a row is its text, then its tag and age; Agent said is the dotted one; a You picked row opens to Daniel's pick, the agent's reason and its actions, and agent wording never sits under You", async () => {
  explanations(false);
  fresh();
  ruledNotes = [
    noteAt("p", 2, { text: "Ruled out a counter.", you: { picked: "(b) a drop file", round: "Q16", raw: "b please" }, agent_quote: "processes share no counter", was: "Ruled out a lock." }),
    noteAt("s", 9, { text: "Ruled out a second machine.", you: { said: "no second machine" } }),
    noteAt("h", 20, { text: "Ruled out a helper.", tag: "agent", you: undefined, quote: "shared helper", agent_quote: "a shared helper is too much" }),
  ];
  const card = await drawn();
  const list = classed(card, "sheet-ruled-note");
  assert.deepEqual(list.map((row) => classed(row, "sheet-ruled-text")[0].text), ["Ruled out a counter.", "Ruled out a second machine.", "Ruled out a helper."]);
  assert.deepEqual(list.map((row) => classed(row, "sheet-ruled-meta")[0].childNodes.map((n) => n.text ?? "").join("")), ["You picked (b) a drop file · Q16 · 2d", "You said · 1w", "Agent said · 2w"]);
  assert.deepEqual(list.map((row) => classed(row, "sheet-ruled-who").map((who) => who.className.includes("agent"))), [[false], [false], [true]]);
  // Closed first: no quotes drawn.
  assert.ok(list.every((row) => classed(row, "sheet-ruled-detail").length === 0));
  const [picked, said, agent] = list;
  kept = true;
  classed(picked, "sheet-ruled-line")[0].listeners.click();
  const detail = classed(picked, "sheet-ruled-detail")[0];
  assert.equal(classed(picked, "sheet-ruled-line")[0].getAttribute("aria-expanded"), "true");
  const you = classed(detail, "sheet-ruled-you")[0];
  assert.ok(you.text.includes("(b) a drop file") && !you.text.includes("processes share no counter"), "Daniel's side holds only his pick");
  assert.equal(hintOf(classed(you, "sheet-ruled-pick")[0])?.textContent, "Your reply: \u201Cb please\u201D");
  const reason = classed(detail, "sheet-ruled-agent")[0];
  assert.ok(reason.text.includes("Agent's reason") && reason.text.includes("processes share no counter"));
  assert.ok(detail.text.includes("Replaced an earlier note: Ruled out a lock."));
  assert.deepEqual(classed(detail, "btn").map((b) => b.text), ["Open turn", "Dismiss"]);
  classed(detail, "sheet-ruled-open")[0].listeners.click();
  assert.deepEqual(opened, [["s1", "t1"]]);
  kept = false;
  // A said row quotes his words; an agent row says unverified and has no You block.
  classed(said, "sheet-ruled-line")[0].listeners.click();
  assert.ok(classed(said, "sheet-ruled-you")[0].text.includes("no second machine"));
  classed(agent, "sheet-ruled-line")[0].listeners.click();
  assert.equal(classed(agent, "sheet-ruled-you").length, 0);
  assert.ok(classed(agent, "sheet-ruled-agent")[0].text.includes("Agent said · unverified"));
  // A session the list no longer keeps: no Open turn, "(session no longer kept)", the quote shown in full.
  assert.ok(classed(agent, "sheet-ruled-gone")[0].text.includes("session no longer kept"));
  assert.equal(classed(agent, "sheet-ruled-open").length, 0);
  assert.ok(!classed(agent, "sheet-ruled-agent")[0].className.includes("clamp"));
  ruledNotes = [];
});

test("Dismiss hides a row at once and adds it to N dismissed, Restore brings it back, and another part's sheet opened after shows the change", async () => {
  explanations(false);
  fresh();
  ruledNotes = [noteAt("a", 1, { parts: ["store", "server"] }), noteAt("b", 2)];
  const card = await drawn();
  const rows = () => classed(card, "sheet-ruled-note").filter((row) => !row.className.includes("dismissed"));
  assert.equal(rows().length, 2);
  classed(rows()[0], "sheet-ruled-line")[0].listeners.click();
  const dismiss = classed(rows()[0], "btn").find((b) => b.text === "Dismiss");
  assert.ok(hintOf(dismiss)?.textContent);
  dismiss.listeners.click();
  await later();
  assert.deepEqual(ruledCalls.filter(([c]) => c === "ruled_out_dismiss").at(-1)[1], { id: "a" });
  assert.deepEqual(rows().map((row) => classed(row, "sheet-ruled-text")[0].text), ["Ruled out b: no."]);
  assert.equal(classed(fold(card, "Ruled out"), "sheet-fold-value")[0].text, "1");
  const more = classed(card, "sheet-ruled-more")[0];
  assert.equal(more.text, "1 dismissed");
  assert.ok(hintOf(more)?.textContent);
  // Another part's sheet, drawn after, has the note dismissed too.
  const other = sheetCard(view(), { ...store, id: "server", holds: [{ name: "x", text: "y", paths: [] }] }).card;
  await later();
  assert.equal(classed(other, "sheet-ruled-note").length, 0);
  assert.equal(classed(fold(other, "Ruled out"), "sheet-fold-value")[0].text, "0");
  assert.equal(classed(other, "sheet-ruled-more")[0].text, "1 dismissed");
  // N dismissed shows the dismissed row, dimmed, with Restore.
  more.listeners.click();
  const gone = classed(card, "sheet-ruled-note").find((row) => row.className.includes("dismissed"));
  // It stays open as he left it.
  classed(gone, "btn").find((b) => b.text === "Restore").listeners.click();
  await later();
  assert.equal(classed(fold(card, "Ruled out"), "sheet-fold-value")[0].text, "2");
  assert.equal(classed(card, "sheet-ruled-more").length, 0);
  ruledNotes = [];
});

test("the map drawing the sheet again keeps the rows he opened and N dismissed shown, and a row's age shows its date on hover", async () => {
  explanations(false);
  fresh();
  const at = Date.UTC(2026, 10, 14, 12);
  ruledNotes = [noteAt("r1", 0, { at }), noteAt("r2", 0, { at: at - day }), noteAt("r3", 0, { at, dismissed_at: 1 })];
  const given = view({ project: "/w/redraw" });
  const first = await drawn(given);
  const line = classed(first, "sheet-ruled-line")[0];
  assert.equal(hintOf(line)?.textContent, "Ruled out on 14 Nov 2026\nShow or hide what was said, and its actions");
  line.listeners.click();
  classed(first, "sheet-ruled-more")[0].listeners.click();
  const again = await drawn(given);
  const expanded = classed(again, "sheet-ruled-line").map((each) => each.getAttribute("aria-expanded"));
  assert.deepEqual(expanded, ["true", "false", "false"], "r1 open, r2 closed, r3 shown");
  assert.equal(classed(again, "sheet-ruled-more")[0].getAttribute("aria-expanded"), "true");
  ruledNotes = [];
});

test("a Dismiss whose read comes back after the map drew the sheet again fills the new sheet", async () => {
  explanations(false);
  fresh();
  ruledNotes = [noteAt("f1", 1), noteAt("f2", 2)];
  const given = view({ project: "/w/flight" });
  const first = await drawn(given);
  classed(first, "sheet-ruled-line")[0].listeners.click();
  /** @type {() => void} */
  let answer = () => {};
  held = new Promise((done) => {
    answer = done;
  });
  classed(first, "btn").find((b) => b.text === "Dismiss").listeners.click();
  const again = await drawn(given);
  assert.equal(classed(fold(again, "Ruled out"), "sheet-fold-value")[0].text, "2", "drawn before the dismissal is saved");
  answer();
  await later();
  held = null;
  assert.equal(classed(fold(again, "Ruled out"), "sheet-fold-value")[0].text, "1");
  assert.deepEqual(classed(again, "sheet-ruled-text").map((each) => each.text), ["Ruled out f2: no."]);
  ruledNotes = [];
});

test("Copy for agent copies the spec's text: live notes only, You said first, newest first, at most ten", () => {
  const at = Date.UTC(2026, 10, 14, 12);
  const mk = (id, over) => noteAt(id, 0, { at, ...over });
  const copied = ruledCopy("Hook", [
    mk("a", { text: "Ruled out an agent thing.", tag: "agent", you: undefined, at: at + 3 * day }),
    mk("b", { text: "Ruled out a sequence number.", you: { picked: "(a)", round: "Q1" } }),
    mk("c", { text: "Ruled out gone.", dismissed_at: 1 }),
    mk("d", { text: "Ruled out a second one.", you: { sent_back: "no" }, at: at + day }),
  ]);
  assert.equal(
    copied,
    [
      "Before changing Hook: earlier sessions ruled these out. Don't retry them without a new reason.",
      "- Ruled out a second one. (You sent back, 15 Nov)",
      "- Ruled out a sequence number. (You picked, 14 Nov)",
      "- Ruled out an agent thing. (Agent said, unverified, 17 Nov)",
    ].join("\n"),
  );
  const many = Array.from({ length: 12 }, (_, i) => mk(`n${i}`, { text: `Ruled out ${i}.`, at: at + i * day }));
  assert.equal(ruledCopy("Hook", many).split("\n").length, 11);
});

test("Talks to explains skipped test imports only for the named part on the current map", () => {
  explanations(false);
  fresh();
  stored.set("map-sheet-details", "false");
  const line = "Imports in test files aren't shown.";
  for (const { parts, scrub, linked, shown } of [
    { parts: ["store"], shown: true },
    { parts: ["store"], linked: true, shown: true },
    { parts: ["server"], shown: false },
    { parts: ["store"], scrub: { commit: "abc" }, shown: false },
    { shown: false },
  ]) {
    const current = view({ scrub });
    if (parts) Object.assign(current.state, { skipped_test_parts: parts });
    if (!linked) current.doc.links = [];
    const { card } = sheetCard(current, store);
    const talks = fold(card, "Talks to");
    assert.equal(Boolean(talks), shown);
    const body = classed(card, "sheet-fold").find((each) => each.dataset.fold === "talks");
    assert.equal(all(body).some((each) => each.text === line), shown);
    assert.equal(all(body).some((each) => each.text === "No link at this part"), !shown);
    assert.equal(classed(body, "sheet-links").length, linked ? 1 : 0);
  }
});

test("the strip shows newest first and follows a local commit and a Personal map edit", async () => {
  const v = view({ project: "/personal" });
  v.state.personal = true;
  const slot = connect(new Live("div"));
  const original = document;
  globalThis.document = fakeDocument({}, Live);
  for (const [head, hash, label] of [["one", "a", "First"], ["two", "a", "Local"], ["two", "b", "Edited"]]) {
    v.state.history = { head, map_hash: hash };
    page = {
      history: v.state.history, stop: "rows", cursor: 20, reached: 100,
      entries: [label, "Older"].map((name) => ({ commit: name, short: name, label: name, placement: "today", fogged: false, pr: null })),
    };
    drawStrip(v, "store", slot);
    await new Promise((done) => setTimeout(done, 0));
    assert.deepEqual(classed(slot, "hist-commit").map((button) => button.text), [label, "Older"]);
    assert.ok(slot.textContent.startsWith("Placed by today's parts"));
    assert.equal(classed(slot, "hist-divider").length, 0);
  }
  v.state.history = { head: "two", map_hash: "c" };
  page = { history: v.state.history, entries: [], cursor: 2000, stop: "limit", reached: 100 };
  drawStrip(v, "store", slot);
  await new Promise((done) => setTimeout(done, 0));
  assert.match(slot.textContent, /No commits for this part on this page/);
  assert.doesNotMatch(slot.textContent, /Track with Git/);
  globalThis.document = original;
});

const stripRow = (n, placement = "own") => ({
  commit: String(n), short: String(n), label: "Change " + n, placement, fogged: false, pr: null,
});
const settled = () => new Promise((done) => setTimeout(done, 0));

test("Show older and Look further keep the reader at the first new row, across the divider to the root", async (t) => {
  const original = document;
  t.after(() => { globalThis.document = original; historyReply = null; });
  globalThis.document = fakeDocument({}, Live);
  const slot = connect(new Live("div"));
  const v = view({ project: "/paged" });
  const history = { head: "one", map_hash: "a" };
  v.state.history = history;
  const cursors = [];
  historyReply = (cursor) => {
    cursors.push(cursor);
    if (cursor === 23) return { history, stop: "limit", cursor: 2023, reached: Date.UTC(2025, 2, 15) / 1000, entries: [stripRow(2, "today")] };
    if (cursor === 2023) return { history, stop: "start", cursor: null, reached: 1, entries: [stripRow(1, "today")] };
    return { history, stop: "rows", cursor: 23, reached: 1800000000, entries: Array.from({ length: 20 }, (_, i) => stripRow(22 - i)) };
  };
  drawStrip(v, "store", slot);
  await settled();
  const list = slot.querySelector(".hist");
  assert.equal(list.querySelectorAll(".hist-row").length, 20);
  assert.doesNotMatch(list.text, /Placed by/);
  for (const [words, first] of [["Show older", "Change 2"], ["Look further", "Change 1"]]) {
    const more = list.querySelector(".hist-more");
    assert.equal(more?.text, words);
    more.focus();
    list.scrollTop = 570;
    more.click();
    await settled();
    assert.equal(document.activeElement?.textContent, first);
    assert.equal(list.scrollTop, 570);
    if (first === "Change 2") assert.match(list.text, /Looked back to March 2025/);
  }
  assert.deepEqual(cursors, [undefined, 23, 2023]);
  assert.equal(list.querySelectorAll(".hist-divider").length, 1);
  assert.deepEqual(list.children.slice(-4).map((row) => row.querySelector(".hist-commit")?.text ?? row.text),
    ["Change 3", "Placed by today's parts", "Change 2", "Change 1"]);
  assert.deepEqual(list.querySelector(".hist-row").querySelectorAll("button").map((b) => b.text), ["Change 22", "Files"]);
  assert.doesNotMatch(list.text, /Show older|Look further|Looked back/);
});

for (const change of ["head", "map_hash", "expired cursor"]) {
  test(`a later page with a different version or expired cursor (${change}) restarts the strip without joining versions`, async (t) => {
    const original = document;
    t.after(() => { globalThis.document = original; historyReply = null; });
    globalThis.document = fakeDocument({}, Live);
    const slot = connect(new Live("div"));
    const v = view({ project: "/" + change });
    const history = { head: "one", map_hash: "a" };
    v.state.history = history;
    let moved = false;
    historyReply = (cursor) => {
      if (cursor === 20) {
        moved = true;
        if (change === "expired cursor") throw new Error("history cursor expired");
        return { history: { ...history, [change]: "new" }, entries: [stripRow(3)], cursor: null, stop: "start", reached: 1 };
      }
      return { history, entries: [stripRow(moved ? 30 : 20)], cursor: 20, stop: "rows", reached: 100 };
    };
    drawStrip(v, "store", slot);
    await settled();
    slot.querySelector(".hist-more").click();
    await settled();
    assert.deepEqual(classed(slot, "hist-commit").map((b) => b.text), ["Change 30"]);
  });
}
