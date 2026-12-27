// The part sheet's Decide card follows the description. It gives the change count, title, Must stay true and actions, with the
// fog source under Details. A clear part has Caught up and the Refresher in its place. Run: npm test.
import { test, mock } from "node:test";
import assert from "node:assert/strict";
import { El, Live, connect, fakeDocument, flipFold, tauri } from "./dom.mjs";

tauri([]);
globalThis.document = fakeDocument({ body: new El("body") });
// The seen watcher's observers (`seen.ts`), each with the node it watches; covering one reports it in full view.
const observers = [];
globalThis.IntersectionObserver = /** @type {any} */ (
  class {
    constructor(run) {
      this.run = run;
      observers.push(this);
    }
    observe(node) {
      this.node = node;
    }
    disconnect() {}
  }
);
const covering = (observer) =>
  observer.run([{ intersectionRatio: 1, intersectionRect: { width: 100, height: 100 }, rootBounds: { width: 100, height: 100 } }]);
// The stand-in media query: never reduced motion.
globalThis.matchMedia = () => /** @type {any} */ ({ matches: false, addEventListener() {} });
const { closeSheet, sheetCard } = await import("../../dist/map-sheet.js");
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
    user: { tiers: {} },
    unread: fogged ? { store: { commits: entries, lines: 0 } } : {},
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

test("a drifted part shows its note and open flags below its purpose with Details closed, only in the live map", () => {
  const flags = [
    { part: "store", item: "law:atomic/text", name: "atomic", summary: "Writes can overlap.", changed: false },
    { part: "store", item: "part:store/purpose", name: "Store purpose", summary: "It also keeps backups.", changed: true },
    { part: "server", item: "law:elsewhere/text", name: "elsewhere", summary: "Belongs to Server.", changed: false },
  ];
  const note = "Drifted: its text may be out of date. Update map re-checks it.";
  const rows = [
    { name: "open and changed flags", flags, scrub: null, words: note, lines: ["atomic · Writes can overlap.", "Store purpose · It also keeps backups. · changed, not checked yet"] },
    { name: "no flags on this part", flags: flags.slice(2), scrub: null, words: note, lines: [] },
    { name: "older state without flags", flags: undefined, scrub: null, words: note, lines: [] },
    { name: "past commit", flags, scrub: { commit: "abc" }, words: undefined, lines: [] },
  ];
  for (const row of rows) {
    const live = view({ scrub: row.scrub });
    Object.assign(live.state, { drifted: ["store"], drift_flags: row.flags });
    const { sheet } = cardOf(live);
    const purpose = classed(sheet, "sheet-purpose")[0];
    // Here now comes first under it (#1564), empty while no agent is on the part.
    const [here, below] = kids(sheet).slice(kids(sheet).indexOf(purpose) + 1);
    assert.deepEqual([here.className, here.dataset.part, kids(here)], ["here-slot", "store", []], row.name);
    assert.equal(classed(sheet, "sheet-details")[0].getAttribute("aria-expanded"), "false", row.name);
    assert.equal(classed(sheet, "sheet-drifted")[0]?.text, row.words, row.name);
    if (row.words) assert.equal(below, classed(sheet, "sheet-drifted")[0], row.name);
    assert.deepEqual(classed(sheet, "map-drift-flags").flatMap(kids).map((line) => line.text), row.lines, row.name);
  }
});

test("a fogged part leads with its purpose and changes, keeping the source under Details", () => {
  explanations(false);
  const { sheet, card, count } = cardOf(view());
  assert.equal(count, 1);
  const order = kids(sheet).map((each) => each.className.split(" ")[0]);
  assert.deepEqual(order.slice(0, 4), ["sheet-header", "sheet-purpose", "here-slot", "catch-up-card"]);
  assert.equal(order[4], "sheet-status");
  assert.equal(classed(sheet, "sheet-name")[0].text, "Store");
  assert.equal(classed(sheet, "sheet-caption").length, 0);
  assert.equal(classed(sheet, "sheet-marks").length, 0);
  assert.deepEqual(kids(card).map((each) => each.className.split(" ")[0]), ["catch-up-eyebrow", "catch-up-title", "catch-up-law", "catch-up-actions"]);
  assert.equal(classed(card, "catch-up-eyebrow")[0].text, "3 changes since you caught up");
  assert.equal(classed(sheet, "sheet-details-content")[0].hidden, true);
  assert.deepEqual(classed(sheet, "catch-up-source").map((row) => row.textContent), [
    "Change: #601 · paths", "Thick change: #602 · the Must stay true law, paths", "Change: #603 · paths",
  ]);
  assert.equal(classed(card, "catch-up-title")[0].text, "Store writes go atomic");
  assert.deepEqual(buttons(card), ["Catch up · 4 steps", "Mark as caught up"]);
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
    ["fog from the step's law", fogEntries, [...steps, must("atomic")], "Thick change: #602 · the Must stay true law, paths", "Must stay true", "Backed by a check: A write is atomic"],
    ["fog from another law", fromAnother, [...steps, must("atomic")], "Thick change: #601 · law other", "Must stay true", "Backed by a check: A write is atomic"],
    ["no law changed", noLawFog, [...steps, must("trusted")], "Thick change: #601 · paths", "Must stay true", "On trust: Reads see one state"],
    ["the step names no law", noLawFog, [...steps, must()], "Thick change: #601 · paths", "Must stay true", null],
    ["no Must stay true step", noLawFog, steps, "Thick change: #601 · paths", null, null],
    ["a law of another part", noLawFog, [...steps, must("elsewhere")], "Thick change: #601 · paths", "Must stay true", null],
  ];
  for (const [name, entries, given, source, label, marked] of cases) {
    const { card, sheet } = cardOf(view({ entries, offer: stored(given) }));
    assert.equal(classed(sheet, "catch-up-source").find((row) => row.textContent.startsWith("Thick change:"))?.textContent, source, name);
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
  const { card: writing, sheet: writingSheet } = cardOf(view({ offer: { kind: "catch-up", ready: false, writing: true, failed: false, stage: { kind: "checking" } } }));
  assert.equal(classed(writing, "catch-up-eyebrow")[0].text, "3 changes since you caught up");
  assert.equal(classed(writingSheet, "catch-up-source")[1].textContent, "Thick change: #602 · law atomic, paths");
  assert.equal(classed(writing, "sheet-catch-up-note")[0].text, "Checking claims…");
  assert.equal(classed(writing, "catch-up-title").length + classed(writing, "catch-up-law").length, 0);
  assert.deepEqual(buttons(writing), ["Catch up", "Mark as caught up"]);
  const failed = cardOf(view({ offer: { kind: "catch-up", ready: false, writing: false, failed: true } })).card;
  assert.equal(classed(failed, "sheet-catch-up-note")[0].text, "The last write failed; press to try again");
  assert.deepEqual(buttons(failed), ["Catch up", "Mark as caught up"]);
});

test("while a newer catch-up is written, the card offers the one Daniel has, saying what it covers, and pressing it asks for that one", async () => {
  explanations(false);
  const older = { outline, fog: [entry(1).commit, entry(2).commit] };
  const writing = { kind: "catch-up", ready: false, writing: true, failed: false, older };
  const { card } = cardOf(view({ offer: writing }));
  assert.deepEqual(buttons(card), ["Catch up", "Mark as caught up", "Read the one you have"]);
  const read = all(card).find((each) => each.tag === "button" && each.text === "Read the one you have");
  const line = byId(card, read.getAttribute("aria-describedby"));
  assert.equal(line?.text, "Covers 2 of 3 changes: #601, #602");
  // The older one's title is the ready one's place.
  assert.equal(classed(card, "catch-up-title").length, 0);
  const calls = [];
  tauri(calls);
  // The open's slow timer; the answer is no catch-up, so nothing plays.
  globalThis.window.setTimeout = setTimeout;
  // It hears the drafts of the writes that run.
  globalThis.window.__TAURI__.event = /** @type {any} */ ({ listen: () => Promise.resolve(() => {}), connection: () => {} });
  read.listeners.click();
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.deepEqual(calls[0], ["part_catch_up", { project: "/w/app", which: "team", part: "store", older: true, writer: null }]);
  tauri([]);
  // No older one stored: no such button.
  const alone = cardOf(view({ offer: { ...writing, older: undefined } })).card;
  assert.deepEqual(buttons(alone), ["Catch up", "Mark as caught up"]);
});

test("with no claude, Catch up is muted with its reason and asks for nothing, while the older one and Mark as caught up stay", async () => {
  explanations(false);
  const muted = "Catch up needs Claude Code, which was not found. Install it, then restart plotkeeper.";
  const older = { outline, fog: [entry(1).commit] };
  // A project of its own: an offer is logged once per part, and the stop rules count only one that can be pressed.
  const offers = [];
  tauri(offers);
  const { card } = cardOf({ ...view({ offer: { kind: "catch-up", ready: false, writing: false, failed: false, muted, older } }), project: "/w/muted" });
  assert.deepEqual(offers.filter(([command]) => command === "stop_log"), []);
  assert.deepEqual(buttons(card), ["Catch up", "Mark as caught up", "Read the one you have"]);
  const [main, clear, read] = all(card).filter((each) => each.tag === "button");
  assert.deepEqual([main, clear, read].map((each) => each.getAttribute("aria-disabled")), ["true", null, null]);
  assert.equal(hintOf(main)?.textContent, muted);
  assert.deepEqual(classed(card, "sheet-catch-up-note").map((line) => line.text), [muted]);
  const calls = [];
  tauri(calls);
  main.listeners.click();
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.deepEqual(calls.filter(([command]) => command === "part_catch_up"), []);
  tauri([]);
});

test("a press on Catch up that fails says so in the error toast, with the server's reason", async () => {
  explanations(false);
  const { card } = cardOf(view({ offer: { kind: "catch-up", ready: false, writing: false, failed: false } }));
  // The page keeps its elements, so the toast that shows is the one read.
  const kept = new Map();
  const make = globalThis.document.getElementById;
  globalThis.document.getElementById = /** @type {any} */ ((id) => kept.get(id) ?? kept.set(id, Object.assign(new Live("div"), { id, hidden: true })).get(id));
  tauri([], (command) => {
    if (command === "part_catch_up") throw new Error("no data folder");
    return null;
  });
  globalThis.window.setTimeout = setTimeout;
  globalThis.window.__TAURI__.event = /** @type {any} */ ({ listen: () => Promise.resolve(() => {}), connection: () => {} });
  try {
    all(card).find((each) => each.text === "Catch up").listeners.click();
    await new Promise((resolve) => setTimeout(resolve, 10));
    const toast = kept.get("error-toast");
    assert.equal(toast?.hidden, false);
    assert.ok(toast.textContent.includes("Catch up did not open: no data folder"), toast.textContent);
  } finally {
    globalThis.document.getElementById = make;
    tauri([]);
  }
});

test("a part fogged by one PR whose brief lights it opens that chapter from the card, with the count but no title and the source under Details", () => {
  explanations(false);
  const { card, sheet } = cardOf(view({ entries: [entry(12)], offer: { kind: "chapter", pr: 612, chapter: 1 } }));
  assert.deepEqual(buttons(card), ["Read #612's brief", "Mark as caught up"]);
  assert.equal(classed(card, "catch-up-eyebrow").length, 1);
  assert.equal(classed(classed(sheet, "sheet-details-content")[0], "catch-up-source").length, 1);
  assert.equal(classed(card, "catch-up-title").length + classed(card, "catch-up-law").length, 0);
});

test("the unwritten catch-up card gives the time estimate and the Mark as caught up hint works with explanations on or off", () => {
  /** @type {[string, any, string?][]} */
  const offers = [
    ["ready", ready],
    ["not written yet", { kind: "catch-up", ready: false, writing: false, failed: false }, "the story starts in a few seconds"],
    ["writing", { kind: "catch-up", ready: false, writing: true, failed: false }, "Writing…"],
    ["failed", { kind: "catch-up", ready: false, writing: false, failed: true }, "The last write failed; press to try again"],
    ["older stored", { kind: "catch-up", ready: false, writing: false, failed: false, older: { outline, fog: ["c1"] } }],
    ["a chapter", { kind: "chapter", pr: 612, chapter: 1 }],
    ["none", null],
  ];
  for (const on of [true, false]) {
    explanations(on);
    for (const [name, offer, note] of offers) {
      const { card } = cardOf(view({ offer }));
      assert.deepEqual(classed(card, "sheet-catch-up-note").map((line) => line.text), note ? [note] : [], name);
      const clear = classed(card, "sheet-know")[0];
      assert.equal(clear.text, "Mark as caught up", name);
      assert.equal(hintOf(clear)?.textContent, "Takes the mist off without reading what changed. Your code is untouched.", name);
      assert.equal(classed(card, "explain").length, 0, `${name}: no explanation line in the card`);
      assert.deepEqual(all(card).filter(explainedBy).map((each) => each.text), offer?.older ? ["Read the one you have"] : [], name);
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
  const v = view({ fogged: false });
  const none = "Doesn't show changes while you have a Personal map.";
  for (const [personal, other_map, words] of [
    [false, null, "Shows only when its laws, links or flows change"],
    [true, null, none],
    [true, "team", none],
    // A team's map beside a Personal one gets thin mist only (#1747).
    [false, "mine", none],
  ]) {
    const { card } = cardOf({ ...v, state: { ...v.state, personal: personal === true, other_map, user: { ...v.state.user, tiers: { store: "interface" } } } });
    assert.equal(classed(card, "catch-up-caught")[0].textContent, "Caught up");
    assert.equal(classed(card, "catch-up-line")[0].text, words);
  }
});

// A page for the Refresher's seen watcher: its nodes know whether they are on it, the map shows in a visible, focused tab, and the shell's
// calls are kept. `opened` draws a clear part's card on the page and presses Refresher; `redrawn` draws it again, as the sheet's redraw does.
const refresherPage = (t) => {
  mock.timers.enable({ apis: ["setTimeout"] });
  const page = globalThis.document;
  globalThis.document = fakeDocument({ body: new Live("body"), visibilityState: "visible", hasFocus: () => true }, Live);
  document.body.classList.add("map-open");
  const calls = [];
  // How many of the next records fail, as the shell's write failing would.
  let failing = 0;
  tauri(calls, (command) => {
    if (command === "map_refresher" && failing > 0) {
      failing -= 1;
      throw new Error("the state file cannot be written");
    }
    return null;
  });
  t.after(() => {
    mock.timers.reset();
    globalThis.document = page;
    tauri([]);
  });
  const server = { id: "server", name: "Server", caption: "", purpose: "", tier: "core", paths: ["server/"], holds: [] };
  const hop = (text) => ({ link: "server-store", text });
  const source = JSON.stringify({
    parts: [store, server],
    links: [{ id: "server-store", from: "server", to: "store" }],
    flows: [{ id: "save", name: "Save", hops: [hop("The server saves.")] }, { id: "load", name: "Load", hops: [hop("The server loads.")] }],
  });
  const v = view({ fogged: false, source, stale: 1 });
  const redrawn = () => connect(cardOf(v).card);
  return {
    recorded: () => calls.filter(([command]) => command === "map_refresher"),
    failNext: () => (failing = 1),
    // The newest watcher's node shows for `ms`, then the shell's answer to what that recorded has come in.
    shown: async (ms) => {
      covering(observers.at(-1));
      mock.timers.tick(ms);
      await new Promise((resolve) => setImmediate(resolve));
    },
    redrawn,
    opened: () => {
      const card = redrawn();
      classed(card, "sheet-refresher")[0].listeners.click();
      return card;
    },
  };
};
const lastRow = (card) => classed(card, "refresher-flow").at(-1);

// Spec #1371: entering it records nothing; its activity is recorded once, when its last row has been seen, through the seen watcher
// as a brief chapter's last step, across the redraws that rebuild it.
test("the Refresher opens in the row's place, a redraw keeps it open, and it records its activity once, only after its last row was seen", async (t) => {
  explanations(false);
  const { recorded, failNext, shown, opened, redrawn } = refresherPage(t);

  // Opened and closed before its end: nothing, even when its last row shows afterwards.
  const closed = opened();
  assert.equal(classed(closed, "refresher").length, 1, "the refresher is in the card");
  assert.equal(classed(closed, "catch-up-row").length + classed(closed, "sheet-refresher").length, 0, "the row goes while it shows");
  assert.equal(observers.at(-1).node, lastRow(closed), "the watcher is on its last row");
  closeSheet();
  covering(observers.at(-1));
  mock.timers.tick(5000);
  assert.deepEqual(recorded(), [], "entering and closing records nothing");

  // Opened again and redrawn before its end: the new node is watched, the old one no longer.
  const card = opened();
  const before = observers.at(-1);
  const again = redrawn();
  assert.equal(classed(again, "refresher").length, 1);
  assert.equal(classed(again, "catch-up-caught").length, 0);
  assert.equal(observers.at(-1).node, lastRow(again));
  assert.notEqual(lastRow(again), lastRow(card));
  covering(before);
  mock.timers.tick(5000);
  assert.deepEqual(recorded(), [], "the node a redraw replaced counts for nothing");
  await shown(500);
  assert.deepEqual(recorded(), [["map_refresher", { project: "/w/app", part: "store" }]], "its end seen: recorded once");

  // Redrawn after its end, the same opening records no second time.
  redrawn();
  await shown(5000);
  assert.equal(recorded().length, 1, "never twice");

  // A new reading whose record fails: the next sight of its end records again, and once that succeeds, never again.
  closeSheet();
  failNext();
  opened();
  await shown(500);
  assert.equal(recorded().length, 2, "its end seen: recorded, and the record failed");
  redrawn();
  await shown(500);
  assert.equal(recorded().length, 3, "seen again after the failure: recorded again");
  redrawn();
  await shown(5000);
  assert.equal(recorded().length, 3, "recorded, it never records again");
});

test("a past commit's sheet has no card", () => {
  explanations(false);
  assert.equal(cardOf(view({ scrub: { commit: "abc" } })).count, 0);
  assert.equal(cardOf(view({ fogged: false, scrub: { commit: "abc" } })).count, 0);
});

test("a part's link opens for its reason or decision, and keeps its own open state across draws", async () => {
  explanations(false);
  const v = view({ fogged: false });
  const reason = "The Shell passes every queued write to the Store before it reports success.";
  v.doc.links.push(
    { id: "reads", from: "store", to: "shell", kind: "file" },
    { id: "writes", from: "shell", to: "store", kind: "file", reason },
    { id: "starts", from: "store", to: "shell", kind: "spawn" },
  );
  v.state.ratify.push({ pr: 1170, kind: "link", id: "starts" });
  const draw = (on = v) => classed(cardOf(on).sheet, "sheet-link");
  const rows = draw();
  assert.deepEqual(rows.map((row) => kids(row)[0].tag), ["div", "details", "details"]);
  const [plain, why, pending] = rows.map((row) => kids(row)[0]);
  assert.equal(plain.textContent, "→shellfile");
  assert.deepEqual([why.open, pending.open], [false, false]);
  assert.equal(kids(why)[0].tag, "summary");
  assert.equal(kids(why)[0].textContent, "←shellfile");
  assert.equal(classed(why, "sheet-link-reason")[0].text, reason);
  assert.equal(classed(kids(pending)[0], "ratify-mark")[0].textContent, "Not yet ratified");
  assert.deepEqual(buttons(kids(pending)[0]), []);
  assert.deepEqual(buttons(pending), ["Accept", "Overturn"]);
  flipFold(why, true);
  const [, redrawn, stillClosed] = draw().map((row) => kids(row)[0]);
  assert.deepEqual([redrawn.open, stillClosed.open], [true, false]);
  assert.equal(kids(draw({ ...v, project: "/w/another" })[1])[0].open, false);
  flipFold(redrawn, false);
  assert.equal(kids(draw()[1])[0].open, false);

  const calls = [];
  tauri(calls);
  try {
    for (const choice of ["Accept", "Overturn"]) {
      const decision = kids(draw()[2])[0];
      flipFold(decision, true);
      all(decision).find((node) => node.tag === "button" && node.text === choice).listeners.click();
      await new Promise((resolve) => setTimeout(resolve, 0));
    }
    assert.deepEqual(calls.filter(([command]) => command === "ratify_set").map(([, args]) => [args.pr, args.kind, args.id, args.state]), [
      [1170, "link", "starts", "accepted"],
      [1170, "link", "starts", "overturned"],
    ]);
  } finally {
    tauri([]);
  }
});

// The zone's sheet (spec #834, ticket #842; spec #1029, ticket #1032): the part sheet's twin. Under its name and caption the purpose whole and
// muted, then four folds with a value each: Parts, Laws, Talks to and Inside; no card, status row, tier or History fold. Engine holds Core and
// Store; Shell is a part outside, Cloud an actor.
const { zoneSheetCard } = await import("../../dist/map-zone-sheet.js");
const { ZONE_FOLDS } = await import("../../dist/explanations.js");
const part = (id, name) => ({ id, name, caption: `${name} caption`, purpose: "p", tier: "core", paths: [], holds: [] });
const zoned = /** @type {any} */ ({
  project: "/w/app",
  scrub: null,
  slots: {},
  state: { fog: {}, user: { tiers: {}, fog: { parts: {} } }, ci: null },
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
/** A zone view with `given`'s fog (`fog`: part to strength; `entries`: part to its fog entries), CI, scrub and laws. */
const zview = ({ fog = {}, entries = {}, ci = null, scrub = null, laws = zoned.doc.laws } = {}) => ({
  ...zoned,
  scrub,
  state: { fog, user: { tiers: {} }, unread: Object.fromEntries(Object.entries(entries).map(([id, commits]) => [id, { commits, lines: 0 }])), ci },
  doc: { ...zoned.doc, laws },
});
/** @type {(view?: any, zone?: any, shown?: string[], opened?: Set<string>, flipped?: (key: string, open: boolean) => void) => any} */
const zoneCard = (view = zoned, zone = view.doc.zones[0], shown = [], opened = new Set(), flipped = () => {}) =>
  zoneSheetCard(view, zone, { show: (p) => shown.push(p.id), close() {}, opened, flipped });
const zfold = (card, key) => {
  const found = classed(card, "sheet-fold").find((each) => each.dataset.fold === key);
  assert.ok(found, `the zone's sheet has no ${key} fold`);
  return found;
};
const zvalue = (card, key) => classed(zfold(card, key), "sheet-fold-value")[0];

test("the zone's sheet: name, caption, the purpose whole and muted, then Parts, Laws, Talks to and Inside, each with its value and hover line", () => {
  const card = zoneCard();
  assert.equal(card.dataset.zone, "engine");
  assert.equal(card.dataset.part, undefined);
  assert.equal(classed(card, "sheet-name")[0].text, "Engine");
  assert.equal(classed(card, "sheet-caption")[0].text, "Turns events into state");
  const purpose = classed(card, "sheet-purpose");
  assert.deepEqual(purpose.map((p) => [p.text, p.className]), [["Reads events and writes the state you read.", "sheet-purpose whole"]]);
  assert.equal(classed(card, "sheet-more").length, 0, "no More");
  const folds = classed(card, "sheet-fold");
  assert.deepEqual(folds.map((f) => [f.dataset.fold, classed(f, "sheet-fold-title")[0].text, classed(f, "sheet-fold-value")[0].text]), [
    ["parts", "Parts", "2"],
    ["laws", "Laws", "1 · 0 tested"],
    ["talks", "Talks to", "5 links"],
    ["inside", "Inside", "1 link"],
  ]);
  // Parts is open the first time; the others are folded.
  assert.deepEqual(folds.map((f) => f.open), [true, false, false, false]);
  for (const f of folds) assert.equal(hintOf(classed(f, "sheet-fold-summary")[0])?.textContent, ZONE_FOLDS[f.dataset.fold]);
  for (const gone of ["sheet-tiers", "sheet-laws-card", "sheet-catch-up", "catch-up-card", "sheet-status", "sheet-extra"]) assert.equal(classed(card, gone).length, 0, gone);
});

test("Parts: each row its name, caption and fog, \"N changes\" or \"Caught up\", no state on a past commit, and a press opens the part's sheet", () => {
  const three = [entry(1), entry(2), entry(3)];
  const rows = [
    { name: "fogged thick", view: zview({ fog: { core: "thick" }, entries: { core: three } }), states: ["3 changes", "Caught up"], value: "1 part has changes · 2" },
    { name: "fogged thin", view: zview({ fog: { store: "thin" }, entries: { store: [entry(1)] } }), states: ["Caught up", "1 change"], value: "1 part has changes · 2" },
    { name: "fogged with no entries counts one", view: zview({ fog: { core: "thin" } }), states: ["1 change", "Caught up"], value: "1 part has changes · 2" },
    { name: "caught up", view: zview(), states: ["Caught up", "Caught up"], value: "2" },
    { name: "a past commit", view: zview({ fog: { core: "thick" }, entries: { core: three }, scrub: { commit: "abc" } }), states: [undefined, undefined], value: "2" },
  ];
  for (const { name, view, states, value } of rows) {
    const card = zoneCard(view);
    const list = classed(card, "sheet-zone-part");
    assert.deepEqual(list.map((row) => classed(row, "sheet-zone-state")[0]?.text), states, name);
    assert.deepEqual(list.map((row) => [classed(row, "sheet-zone-name")[0].text, classed(row, "sheet-zone-caption")[0].text]), [["Core", "Core caption"], ["Store", "Store caption"]], name);
    assert.equal(zvalue(card, "parts").text, value, name);
    // The changes themselves are listed on the part's own sheet.
    assert.deepEqual(list.map((row) => kids(row).map((n) => n.tag)), [["button"], ["button"]], `${name}: one button a row`);
  }
  const shown = [];
  const list = classed(zoneCard(zoned, zoned.doc.zones[0], shown), "sheet-zone-part");
  kids(list[1])[0].listeners.click();
  assert.deepEqual(shown, ["store"]);
});

test("Laws: those on its parts, on links inside it and on links out of it, in the map's order under where each is on, with a mark each and \"N · M tested\", red when a run broke one", () => {
  const law = (id, on, backing = "trust") => ({ id, on, backing, text: `${id} text` });
  const broken = { status: "broken", parts: ["store", "writer"], earlier: false, tail: null, run_url: "", at: "" };
  const rows = [
    { name: "on a part", laws: [law("a", "core", "check")], groups: [["Core", ["a"]]], value: "1 · 1 tested" },
    { name: "on an inside link", laws: [law("a", "core-store")], groups: [["Core · Store", ["a"]]], value: "1 · 0 tested" },
    { name: "on a link out", laws: [law("a", "core-shell"), law("b", "shell-core", "check")], groups: [["Core · Shell", ["a"]], ["Shell · Core", ["b"]]], value: "2 · 1 tested" },
    { name: "the map's order, one group per place, and none for another zone", laws: [law("a", "store-notes"), law("b", "core"), law("c", "writer"), law("d", "notes-writer"), law("e", "store-notes")], groups: [["Store · Notes", ["a", "e"]], ["Core", ["b"]]], value: "3 · 0 tested" },
    { name: "broken", laws: [law("a", "store", "check")], ci: broken, groups: [["Store", ["a"]]], value: "✕ 1 · 1 tested", red: "A law's test failed on main: Store" },
    { name: "broken on a past commit", laws: [law("a", "store", "check")], ci: broken, scrub: { commit: "abc" }, groups: [["Store", ["a"]]], value: "1 · 1 tested" },
    { name: "broken only elsewhere", laws: [law("a", "core", "check")], ci: { ...broken, parts: ["writer"] }, groups: [["Core", ["a"]]], value: "1 · 1 tested" },
    { name: "none", laws: [], groups: [], value: "None", empty: "No laws on this zone" },
  ];
  for (const { name, laws, ci = null, scrub = null, groups, value, red, empty } of rows) {
    const card = zoneCard(zview({ laws, ci, scrub }));
    const body = classed(zfold(card, "laws"), "sheet-fold-body")[0];
    assert.deepEqual(classed(body, "sheet-law-group").map((g) => [kids(g)[0].text, classed(g, "sheet-law").map((l) => l.dataset.law)]), groups, name);
    assert.deepEqual(classed(body, "sheet-law").map((l) => classed(l, "law-mark").length), groups.flatMap(([, ids]) => ids.map(() => 1)), `${name}: a mark each`);
    assert.equal(zvalue(card, "laws").text, value, name);
    assert.equal(zvalue(card, "laws").className.includes("broken"), red !== undefined, `${name}: red`);
    const summary = classed(zfold(card, "laws"), "sheet-fold-summary")[0];
    assert.equal(hintOf(summary)?.textContent, red ? `${ZONE_FOLDS.laws} ${red}` : ZONE_FOLDS.laws, `${name}: hover`);
    assert.deepEqual(classed(body, "empty").map((n) => n.text), empty ? [empty] : [], name);
  }
});

// A zone's sentence rows (spec #1029, ticket #1033), as Daniel reads them: the key (a verb, or Inside's part), the rest of the sentence,
// whether it opens, and its reasons' lines, with the summary's hover when it opens.
const sentences = (card, key) =>
  classed(zfold(card, key), "sheet-sentence").map((row) => {
    const said = [classed(row, "sheet-sentence-key")[0].text, classed(row, "sheet-sentence-ends")[0].text];
    if (row.tag !== "details") return said;
    assert.equal(row.getAttribute("name"), null, "no sentence is exclusive");
    assert.equal(hintOf(kids(row)[0])?.textContent, "Why these links exist");
    return [...said, classed(row, "sheet-sentence-reason").map((line) => line.text)];
  });
const linksOf = (...links) => ({ ...zview(), doc: { ...zoned.doc, links: links.map(([from, to, kind, reason], i) => ({ id: `l${i}`, from, to, ...(kind ? { kind } : {}), ...(reason ? { reason } : {}) })) } });

test("Talks to: one sentence per verb, in its order, naming each other end once as drawn, opening to its reasons when its links give any", () => {
  const rows = [
    { name: "each verb out", links: [["core", "shell", "import"], ["core", "shell", "spawn"], ["core", "shell", "file"], ["core", "shell", "http"]], said: [["Serves", "Shell"], ["Starts", "Shell"], ["Writes for", "Shell"], ["Imports", "Shell"]], value: "4 links" },
    { name: "each verb in", links: [["shell", "core", "import"], ["shell", "core", "spawn"], ["shell", "core", "file"], ["shell", "core", "http"]], said: [["Started by", "Shell"], ["Reads from", "Shell"], ["Imported by", "Shell"], ["Served by", "Shell"]], value: "4 links" },
    { name: "a link with no kind reads Linked with, last", links: [["shell", "core"], ["core", "cloud", "import"]], said: [["Imports", "Cloud"], ["Linked with", "Shell"]], value: "2 links" },
    { name: "an end in another zone is named by its zone", links: [["store", "writer", "import"]], said: [["Imports", "Docs"]], value: "1 link" },
    { name: "a repeated end named once, in the map's link order, with commas and a last and", links: [["store", "writer", "import"], ["core", "shell", "import"], ["store", "notes", "import"], ["core", "cloud", "import"], ["store", "shell", "import"]], said: [["Imports", "Docs, Shell and Cloud"]], value: "5 links" },
    { name: "two ends joined by and", links: [["core", "shell", "import"], ["core", "cloud", "import"]], said: [["Imports", "Shell and Cloud"]], value: "2 links" },
    {
      name: "a group with reasons opens to one line per such link, one without is a plain row",
      links: [["core", "shell", "http", "asks for a summary"], ["store", "notes", "import", "keeps notes"], ["store", "writer", "import"], ["shell", "core", "import"]],
      said: [["Serves", "Shell", ["Core → Shell · asks for a summary"]], ["Imports", "Docs", ["Store → Notes · keeps notes"]], ["Imported by", "Shell"]],
      value: "4 links",
    },
    { name: "links inside the zone or elsewhere are not Talks to's", links: [["core", "store", "import"], ["notes", "writer", "import"]], said: [], value: "None", empty: "No link out of this zone" },
    { name: "none", links: [], said: [], value: "None", empty: "No link out of this zone" },
  ];
  for (const { name, links, said, value, empty } of rows) {
    const card = zoneCard(linksOf(...links));
    assert.deepEqual(sentences(card, "talks"), said, name);
    assert.equal(zvalue(card, "talks").text, value, name);
    assert.deepEqual(classed(zfold(card, "talks"), "empty").map((n) => n.text), empty ? [empty] : [], name);
  }
  // A reason's code is code, as in the purpose; the ends are plain text, not buttons.
  const card = zoneCard(linksOf(["core", "shell", "spawn", "runs `claude plugin` once"]));
  assert.deepEqual(all(classed(zfold(card, "talks"), "sheet-sentence-reason")[0]).filter((n) => n.tag === "code").map((n) => n.text), ["claude plugin"]);
  assert.deepEqual(buttons(zfold(card, "talks")), []);
  // A sentence the sheet kept open draws open; Daniel's closing it is heard, the drawn state's own toggle is not.
  const flips = [];
  const kept = zoneCard(linksOf(["core", "shell", "spawn", "why"], ["shell", "core", "import", "why not"]), undefined, [], new Set(["talks:Starts"]), (key, open) => {
    flips.push([key, open]);
  });
  const [starts, imported] = classed(zfold(kept, "talks"), "sheet-sentence");
  assert.deepEqual([starts.open, imported.open], [true, false]);
  flipFold(starts, starts.open);
  flipFold(starts, false);
  assert.deepEqual(flips, [["talks:Starts", false]]);
});

test("Inside: one sentence per part and verb, its links between the zone's own parts, opening to reasons as Talks to's, with no law marks", () => {
  const rows = [
    {
      name: "a group",
      links: [["core", "store", "import", "reads the state"], ["core", "store", "file"], ["store", "core", "import"], ["core", "notes", "import"], ["core", "store", "import"]],
      said: [["Core", "writes for Store"], ["Core", "imports Store", ["Core → Store · reads the state"]], ["Store", "imports Core"]],
      value: "4 links",
    },
    { name: "parts in the order first seen, before the verb's order", links: [["store", "core", "import"], ["core", "store", "file"]], said: [["Store", "imports Core"], ["Core", "writes for Store"]], value: "2 links" },
    { name: "none", links: [["core", "shell", "import"]], said: [], value: "None", empty: "No link between its parts" },
  ];
  for (const { name, links, said, value, empty } of rows) {
    const view = linksOf(...links);
    view.doc.laws = [{ id: "reads-once", on: "l0", backing: "trust", text: "Core reads once." }];
    const card = zoneCard(view);
    assert.deepEqual(sentences(card, "inside"), said, name);
    assert.equal(zvalue(card, "inside").text, value, name);
    assert.equal(classed(zfold(card, "inside"), "law-mark").length, 0, `${name}: its laws are in Laws`);
    assert.deepEqual(classed(zfold(card, "inside"), "empty").map((n) => n.text), empty ? [empty] : [], name);
  }
});
