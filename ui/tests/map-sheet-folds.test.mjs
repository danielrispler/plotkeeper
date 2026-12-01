// The part sheet's folds under the catch-up card (spec #633, ticket #637), run on the `tsc` output through `sheetCard` on the stand-in DOM:
// the purpose whole, the status row (the tier in place, the CI chip; spec #1011, ticket #1014), and the sections folded,
// each on its own, ordered Laws, Talks to, This session here, Holds, History. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument, tauri } from "./dom.mjs";

tauri([], (command) => (command === "map_history" ? [] : null));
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
    // The chip sits in the status row, after the tier.
    assert.deepEqual(classed(card, "sheet-status")[0].childNodes.filter((child) => child instanceof El).map((each) => each.className.split(" ").at(-1)), ["sheet-tier", "sheet-ci-chip"], name);
  }
  // The CI fold and the broken-law line above the card are gone.
  const { card } = sheetCard(view({ ci: ciOf("broken") }), store);
  assert.ok(!titles(card).includes("CI on main"));
  assert.equal(classed(card, "sheet-mark-broken").length, 0);
  assert.equal(classed(card, "sheet-ci").length, 0);
});

test("a run that breaks one of this part's laws makes the chip one red row, \"✕ A law's test failed on main\" with a quiet Log, beside the tier", () => {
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
  assert.deepEqual(classed(card, "sheet-status")[0].childNodes.filter((child) => child instanceof El).map((each) => each.className.split(" ").at(-1)), ["sheet-tier", "sheet-ci-fail"]);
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

test("the part's purpose sits under the card whole and muted, with no More, and a backtick span is code", () => {
  explanations(false);
  const rows = [
    { part: store, words: "Reads and writes each project's state.", code: "" },
    { part: { ...store, purpose: "Serves the page that `plotkeeper` starts." }, words: "Serves the page that plotkeeper starts.", code: "plotkeeper" },
  ];
  for (const { part, words, code } of rows) {
    const { card } = sheetCard(view(), part);
    const order = /** @type {any[]} */ (/** @type {unknown} */ (card.childNodes)).filter((child) => child instanceof El).map((each) => each.className.split(" ")[0]);
    assert.deepEqual(order.slice(3), ["sheet-status", "sheet-tier-panel", "catch-up-card", "sheet-purpose", "sheet-folds"]);
    const purpose = classed(card, "sheet-purpose")[0];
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
