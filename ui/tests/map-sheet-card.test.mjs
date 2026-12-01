// The catch-up card that leads the part sheet (spec #633, ticket #636; the Decide card, spec #1011, ticket #1015), run on the `tsc` output
// through `sheetCard` on the stand-in DOM: under the part's name, caption and status row, a fogged part's card says how many changes landed,
// where the fog came from, the waiting catch-up's title and its Must stay true row (never its gist), with "Catch up · N steps" and "Clear
// fog"; a part with no fog is one row, "Caught up", with the Refresher. The purpose is whole under it. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument, tauri } from "./dom.mjs";

tauri([]);
globalThis.document = fakeDocument({ body: new El("body") });
// The stand-in media query: never reduced motion.
globalThis.matchMedia = () => /** @type {any} */ ({ matches: false, addEventListener() {} });
const { sheetCard } = await import("../../dist/map-sheet.js");
const { studio } = await import("../../dist/state.js");
const { hintOf } = await import("../../dist/dom.js");

const all = (node) => [node, ...node.childNodes.filter((child) => child instanceof El).flatMap(all)];
const classed = (node, name) => all(node).filter((each) => each.className.split(" ").includes(name));
const byId = (node, id) => all(node).find((each) => each.id === id);
const kids = (node) => node.childNodes.filter((child) => child instanceof El);
const buttons = (node) => all(node).filter((each) => each.tag === "button").map((b) => b.text);
// What a node is described by besides its own hint (spec #582): an explanation line.
const explainedBy = (each) => {
  const described = each.getAttribute("aria-describedby");
  return described !== null && described !== each.getAttribute("interestfor") && described !== each.getAttribute("data-hint");
};

/** @type {import("../../dist/map-model.js").Part} */
const store = { id: "store", name: "Store", caption: "Keeps the map state", purpose: "Reads and writes each project's state.", tier: "core", paths: ["store/**"], holds: [] };
const entry = (n, extra = {}) => ({ commit: String(n).repeat(40), strength: "thin", pr: 600 + n, why: ["paths"], ...extra });
const steps = [
  { k: "Where", h: "The store keeps each project's map state" },
  { k: "Before", h: "Writes went straight to the state file" },
  { k: "Now", h: "Each write goes to a temp file, then a rename" },
];
const outline = { title: "Store writes go atomic", steps: [...steps, { k: "Must stay true", h: "A half-written file is never read", law: "atomic" }] };
/** @type {import("../../dist/types.js").CatchUpOffer} */
const ready = { kind: "catch-up", ready: true, writing: false, failed: false, outline };
// `elsewhere` is on the map but on another part: a Must stay true step naming it gets no mark.
const laws = [
  { id: "atomic", on: "store", text: "A write is atomic", backing: "check" },
  { id: "trusted", on: "store", text: "Reads see one state", backing: "trust" },
  { id: "elsewhere", on: "server", text: "A request is answered once", backing: "check" },
];
const fogEntries = [entry(1), entry(2, { strength: "thick", why: ["law atomic", "paths"] }), entry(3)];
// The view with only what the sheet reads; `fogged` gives the part three fog entries.
/**
 * @param {{ fogged?: boolean, offer?: any, scrub?: any, source?: string | null, entries?: any[], stale?: number }} [given]
 * @returns {import("../../dist/map.js").MapView}
 */
const view = ({ fogged = true, offer = ready, scrub = null, source = null, entries = fogEntries, stale } = {}) => /** @type {any} */ ({
  project: "/w/app",
  scrub,
  positions: {},
  slots: {},
  doc: { parts: [store], actors: [], links: [], laws },
  state: {
    source,
    user: { tiers: {}, fog: { parts: fogged ? { store: entries } : {} } },
    ratify: [],
    ci: null,
    fog: fogged ? { store: "thin" } : {},
    catch_ups: fogged && offer ? { store: offer } : {},
    law_patches: [],
    stale: stale ? { store: stale } : {},
    stale_why: stale ? { store: "3 weeks or more: not engaged since tracking began on 2026-10-01" } : {},
  },
});
const explanations = (on) => {
  studio.files = { ...studio.files, settings: { ...studio.files.settings, explanations: on } };
};
const cardOf = (v) => {
  const { card } = sheetCard(v, store);
  const found = classed(card, "catch-up-card");
  return { sheet: card, card: found[0], count: found.length };
};
const stored = (steps) => ({ ...ready, outline: { title: outline.title, steps } });

test("a fogged part's card comes after the status row, with no marks list, in order: count, source, title, Must stay true row, buttons", () => {
  explanations(false);
  const { sheet, card, count } = cardOf(view());
  assert.equal(count, 1);
  const order = kids(sheet).map((each) => each.className.split(" ")[0]);
  assert.deepEqual(order.slice(0, 6), ["sheet-header", "sheet-name", "sheet-caption", "sheet-status", "sheet-tier-panel", "catch-up-card"]);
  assert.equal(classed(sheet, "sheet-marks").length, 0);
  assert.deepEqual(kids(card).map((each) => each.className.split(" ")[0]), ["catch-up-eyebrow", "catch-up-source", "catch-up-title", "catch-up-law", "catch-up-actions"]);
  assert.equal(classed(card, "catch-up-eyebrow")[0].text, "3 changes since you caught up");
  assert.equal(classed(card, "catch-up-source")[0].text, "Latest thick change: #602 · the law below, paths");
  assert.equal(classed(card, "catch-up-title")[0].text, "Store writes go atomic");
  assert.deepEqual(buttons(card), ["Catch up · 4 steps", "Clear fog"]);
  assert.ok(classed(card, "sheet-catch-up")[0].className.includes("primary"), "the catch-up is the main button");
  // Before, Now and Where are the reader's, and the card shows no gist or step body.
  for (const left of ["The store keeps", "Writes went straight", "temp file"]) assert.ok(!card.textContent.includes(left), left);
});

test("the Must stay true row's words and mark, over the cases of the step's law and the fog's", () => {
  explanations(false);
  const fromAnother = [entry(1, { strength: "thick", why: ["law other"] })];
  const noLawFog = [entry(1, { strength: "thick", why: ["paths"] })];
  const must = (law) => ({ k: "Must stay true", h: "A half-written file is never read", ...(law ? { law } : {}) });
  /** @type {any[][]} */
  const cases = [
    ["fog from the step's law", fogEntries, [...steps, must("atomic")], "Latest thick change: #602 · the law below, paths", "Must stay true", "Backed by a check: A write is atomic"],
    ["fog from another law", fromAnother, [...steps, must("atomic")], "Latest thick change: #601 · law other", "Must stay true", "Backed by a check: A write is atomic"],
    ["no law changed", noLawFog, [...steps, must("trusted")], "Latest thick change: #601 · paths", "Must stay true", "On trust: Reads see one state"],
    ["the step names no law", noLawFog, [...steps, must()], "Latest thick change: #601 · paths", "Must stay true", null],
    ["no Must stay true step", noLawFog, steps, "Latest thick change: #601 · paths", null, null],
    ["a law of another part", noLawFog, [...steps, must("elsewhere")], "Latest thick change: #601 · paths", "Must stay true", null],
  ];
  for (const [name, entries, given, source, label, marked] of cases) {
    const { card } = cardOf(view({ entries, offer: stored(given) }));
    assert.equal(classed(card, "catch-up-source")[0].text, source, name);
    const row = classed(card, "catch-up-law")[0];
    assert.equal(row?.childNodes.find((n) => n.className === "catch-up-law-label")?.text, label ?? undefined, name);
    if (label) assert.equal(classed(row, "catch-up-law-text")[0].text, "A half-written file is never read", name);
    const mark = classed(row ?? card, "law-mark")[0];
    // The mark says its backing and the law's text to a screen reader and on hover.
    assert.equal(mark ? mark.getAttribute("aria-label") : null, marked, `${name}: the mark`);
  }
});

test("the card shows only the outline's title and its law row: no step body and no gist, which stays behind Explain-back", () => {
  explanations(false);
  const given = outline.steps.map((step) => ({ ...step, b: "the step's body" }));
  const { sheet } = cardOf(view({ offer: { ...ready, outline: { ...outline, steps: given, gist: "the whole story in one sentence" } } }));
  assert.ok(!sheet.textContent.includes("the whole story"), "no gist");
  assert.ok(!sheet.textContent.includes("the step's body"), "no step body");
});

test("a catch-up being written says the call that runs on its card, with no title or law row, and a failed one says to press again", () => {
  explanations(false);
  const writing = cardOf(view({ offer: { kind: "catch-up", ready: false, writing: true, failed: false, stage: { kind: "checking" } } })).card;
  assert.equal(classed(writing, "catch-up-eyebrow")[0].text, "3 changes since you caught up");
  assert.equal(classed(writing, "catch-up-source")[0].text, "Latest thick change: #602 · law atomic, paths");
  assert.equal(classed(writing, "sheet-catch-up-note")[0].text, "Checking claims…");
  assert.equal(classed(writing, "catch-up-title").length + classed(writing, "catch-up-law").length, 0);
  assert.deepEqual(buttons(writing), ["Catch up", "Clear fog"]);
  const failed = cardOf(view({ offer: { kind: "catch-up", ready: false, writing: false, failed: true } })).card;
  assert.equal(classed(failed, "sheet-catch-up-note")[0].text, "The last write failed; press to try again");
  assert.deepEqual(buttons(failed), ["Catch up", "Clear fog"]);
});

test("while a newer catch-up is written, the card offers the one Daniel has, saying what it covers, and pressing it asks for that one", async () => {
  explanations(false);
  const older = { outline, fog: [entry(1).commit, entry(2).commit] };
  const writing = { kind: "catch-up", ready: false, writing: true, failed: false, older };
  const { card } = cardOf(view({ offer: writing }));
  assert.deepEqual(buttons(card), ["Catch up", "Clear fog", "Read the one you have"]);
  const read = all(card).find((each) => each.tag === "button" && each.text === "Read the one you have");
  const line = byId(card, read.getAttribute("aria-describedby"));
  assert.equal(line?.text, "Covers 2 of 3 changes: #601, #602");
  // The older one's title is the ready one's place.
  assert.equal(classed(card, "catch-up-title").length, 0);
  const calls = [];
  tauri(calls);
  // The open's slow timer; the answer is no catch-up, so nothing plays.
  globalThis.window.setTimeout = setTimeout;
  read.listeners.click();
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.deepEqual(calls[0], ["part_catch_up", { project: "/w/app", part: "store", older: true }]);
  tauri([]);
  // No older one stored: no such button.
  const alone = cardOf(view({ offer: { ...writing, older: undefined } })).card;
  assert.deepEqual(buttons(alone), ["Catch up", "Clear fog"]);
});

test("a part fogged by one PR whose brief lights it opens that chapter from the card, with the count and source line but no title", () => {
  explanations(false);
  const { card } = cardOf(view({ offer: { kind: "chapter", pr: 612, chapter: 1 } }));
  assert.deepEqual(buttons(card), ["Read #612's brief", "Clear fog"]);
  assert.equal(classed(card, "catch-up-eyebrow").length + classed(card, "catch-up-source").length, 2);
  assert.equal(classed(card, "catch-up-title").length + classed(card, "catch-up-law").length, 0);
});

test("Clear fog says what it does on hover, and the card has no explanation line, with explanations on or off, whatever its buttons", () => {
  /** @type {[string, any][]} */
  const offers = [
    ["ready", ready],
    ["not written yet", { kind: "catch-up", ready: false, writing: false, failed: false }],
    ["a chapter", { kind: "chapter", pr: 612, chapter: 1 }],
    ["none", null],
  ];
  for (const on of [true, false]) {
    explanations(on);
    for (const [name, offer] of offers) {
      const { card } = cardOf(view({ offer }));
      const clear = classed(card, "sheet-know")[0];
      assert.equal(clear.text, "Clear fog", name);
      assert.equal(hintOf(clear)?.textContent, "Clears this part's fog without reading what changed", name);
      assert.equal(classed(card, "explain").length, 0, `${name}: no explanation line in the card`);
      // Nothing in the card points at a line besides its own hint: its labels speak for themselves.
      assert.deepEqual(all(card).filter(explainedBy).map((each) => each.text), [], name);
      assert.ok(!card.textContent.includes("just clears it"), name);
    }
  }
  explanations(false);
});

test("a part with no fog is one row: Caught up, the staleness words only when it has a band, and the Refresher", () => {
  explanations(false);
  const source = JSON.stringify({ parts: [store], links: [], flows: [] });
  const plain = cardOf(view({ fogged: false, source })).card;
  assert.equal(classed(plain, "catch-up-caught")[0].textContent, "Caught up");
  assert.deepEqual(buttons(plain), ["Refresher"]);
  const stale = cardOf(view({ fogged: false, source, stale: 2 })).card;
  assert.equal(classed(stale, "catch-up-caught")[0].textContent, "Caught up · 3 weeks or more: not engaged since tracking began on 2026-10-01");
  // A fogged part shows no staleness words: the catch-up clears the band.
  assert.ok(!cardOf(view({ stale: 2 })).sheet.textContent.includes("not engaged since"));
});

test("an Interface-only part's caught-up row keeps its one line", () => {
  explanations(false);
  const { card } = cardOf({ ...view({ fogged: false }), state: { ...view({ fogged: false }).state, user: { tiers: { store: "interface" }, fog: { parts: {} } } } });
  assert.equal(classed(card, "catch-up-line")[0].text, "Fogs only when its laws, links or flows change");
});

test("the Refresher opens in the row's place, and a redraw keeps it open", () => {
  explanations(false);
  const source = JSON.stringify({ parts: [store], links: [], flows: [] });
  const v = view({ fogged: false, source, stale: 1 });
  const { card } = cardOf(v);
  classed(card, "sheet-refresher")[0].listeners.click();
  assert.equal(classed(card, "refresher").length, 1, "the refresher is in the card");
  assert.equal(classed(card, "catch-up-row").length + classed(card, "sheet-refresher").length, 0, "the row goes while it shows");
  const again = cardOf(v).card;
  assert.equal(classed(again, "refresher").length, 1);
  assert.equal(classed(again, "catch-up-caught").length, 0);
});

test("a past commit's sheet has no card", () => {
  explanations(false);
  assert.equal(cardOf(view({ scrub: { commit: "abc" } })).count, 0);
  assert.equal(cardOf(view({ fogged: false, scrub: { commit: "abc" } })).count, 0);
});

// The zone's sheet (spec #834, ticket #842): name, caption and purpose, then Parts, Talks to (per other end as the top level draws it)
// and Inside; no tier, laws, fog card, catch-up or History fold. Engine holds Core and Store; Shell is a part outside, Cloud an actor.
const { zoneSheetCard, zoneTalks, zoneInside } = await import("../../dist/map-zone-sheet.js");
const part = (id, name) => ({ id, name, caption: `${name} caption`, purpose: "p", tier: "core", paths: [], holds: [] });
const zoned = /** @type {any} */ ({
  project: "/w/app",
  scrub: null,
  slots: {},
  zoneOf: { core: "engine", store: "engine", writer: "docs", notes: "docs" },
  doc: {
    parts: ["core", "store", "shell", "writer", "notes"].map((id) => part(id, id[0].toUpperCase() + id.slice(1))),
    actors: [{ id: "cloud", name: "Cloud" }],
    zones: [
      { id: "engine", name: "Engine", caption: "Turns events into state", purpose: "Reads events and writes the state you read." },
      { id: "docs", name: "Docs", caption: "Words", purpose: "Writes." },
    ],
    links: [
      { id: "shell-core", from: "shell", to: "core", kind: "import" },
      { id: "core-shell", from: "core", to: "shell", kind: "http", reason: "asks for a summary" },
      { id: "store-writer", from: "store", to: "writer", kind: "import" },
      { id: "store-notes", from: "store", to: "notes", kind: "import", reason: "keeps notes" },
      { id: "core-cloud", from: "core", to: "cloud", kind: "http" },
      { id: "core-store", from: "core", to: "store", kind: "import", reason: "reads the state" },
      { id: "notes-writer", from: "notes", to: "writer", kind: "import" },
    ],
    laws: [{ id: "reads-once", on: "core-store", backing: "trust", text: "Core reads once." }],
  },
});
const zoneCard = (view = zoned, zone = view.doc.zones[0], shown = []) => zoneSheetCard(view, zone, { show: (p) => shown.push(p.id), close() {}, whole: false, flipped() {} });

test("the zone's sheet: name, caption, purpose and its three lists, and no part's cards", () => {
  const card = zoneCard();
  assert.equal(card.dataset.zone, "engine");
  assert.equal(card.dataset.part, undefined);
  assert.equal(classed(card, "sheet-name")[0].text, "Engine");
  assert.equal(classed(card, "sheet-caption")[0].text, "Turns events into state");
  assert.equal(classed(card, "sheet-purpose")[0].text, "Reads events and writes the state you read.");
  // The zone's purpose keeps its two lines and More.
  const more = classed(card, "sheet-more");
  assert.deepEqual(more.map((each) => [each.text, each.getAttribute("aria-expanded")]), [["More", "false"]]);
  assert.deepEqual(all(card).filter((n) => n.tag === "h3").map((n) => n.text), ["Parts", "Talks to", "Inside"]);
  for (const gone of ["sheet-tiers", "sheet-laws", "sheet-catch-up", "sheet-folds", "sheet-extra"]) assert.equal(classed(card, gone).length, 0, gone);
});

test("Parts: each part opens its sheet", () => {
  const shown = [];
  const card = zoneCard(zoned, zoned.doc.zones[0], shown);
  const buttons = classed(card, "sheet-zone-part").map((row) => kids(row)[0]);
  assert.deepEqual(buttons.map((b) => b.text), ["Core", "Store"]);
  buttons[1].listeners.click();
  assert.deepEqual(shown, ["store"]);
});

test("Talks to: one group per other end as drawn, every link with its parts at both ends, kind and reason", () => {
  assert.deepEqual(
    zoneTalks(zoned, "engine").map((t) => [t.other, t.links.map((l) => [l.link, l.first, l.second, l.kind, l.reason])]),
    [
      ["Shell", [["shell-core", "Shell", "Core", "import", undefined], ["core-shell", "Core", "Shell", "http", "asks for a summary"]]],
      ["Docs", [["store-writer", "Store", "Writer", "import", undefined], ["store-notes", "Store", "Notes", "import", "keeps notes"]]],
      ["Cloud", [["core-cloud", "Core", "Cloud", "http", undefined]]],
    ],
  );
  const rows = classed(classed(zoneCard(), "sheet-zone-end")[1], "sheet-link");
  assert.deepEqual(rows.map((r) => r.dataset.link), ["store-writer", "store-notes"]);
  assert.equal(classed(rows[1], "sheet-link-text")[0].text, "Store · Notes");
  assert.equal(classed(rows[1], "sheet-link-dir")[0].text, "→");
  assert.equal(classed(rows[1], "sheet-link-kind")[0].text, "import");
  assert.equal(classed(rows[1], "sheet-link-reason")[0].text, "keeps notes");
});

test("Inside: the links between the zone's own parts, with the diamonds of their laws", () => {
  assert.deepEqual(zoneInside(zoned, "engine").map((l) => [l.link, l.laws.map((law) => law.id)]), [["core-store", ["reads-once"]]]);
  const inside = classed(zoneCard(), "sheet-zone-section").find((s) => kids(s)[0].text === "Inside");
  const row = classed(inside, "sheet-link")[0];
  assert.equal(row.dataset.link, "core-store");
  assert.equal(classed(row, "law-mark").length, 1);
  assert.equal(classed(row, "sheet-link-reason")[0].text, "reads the state");
  // A zone with no link between its parts and none out says so.
  const lonely = { ...zoned, doc: { ...zoned.doc, links: [] } };
  assert.match(all(zoneCard(lonely)).filter((n) => n.className.includes("empty")).map((n) => n.text).join("|"), /No link out of this zone\|No link between its parts/);
});
