import assert from "node:assert/strict";
import { test } from "node:test";
import { connect, fakeDocument, Live, tauri } from "./dom.mjs";
import { usagePlans } from "./usage-plans.mjs";

const slots = new Map();
const get = (id) => {
  if (!slots.has(id)) slots.set(id, connect(new Live("div")));
  return slots.get(id);
};
const body = get("body");
body.classList.add("map-open");
const page = fakeDocument({ getElementById: get, body, createElementNS: (_ns, tag) => new Live(tag) }, Live);
globalThis.document = page;
globalThis.HTMLElement = Live;
globalThis.CSS = /** @type {any} */ ({ escape: (value) => value });
globalThis.history = /** @type {any} */ ({ replaceState() {} });
globalThis.location = /** @type {any} */ ({ hash: "", pathname: "/", search: "" });
globalThis.matchMedia = /** @type {any} */ (() => ({ matches: false }));
Live.prototype.animate = () => {};

const part = (id) => ({ id, name: id, caption: "", purpose: "", holds: [], tier: "core", paths: [] });
const source = JSON.stringify({
  version: 2, zones: [], parts: [part("core"), part("hook")], actors: [], laws: [],
  links: [{ id: "core-hook", from: "core", to: "hook", kind: "import" }],
});
let state = {
  project: "/p", status: "loaded", source, from: "checkout", personal: false, other_map: null, pending: null, problems: [], reference: null, commit: null, note: null,
  user: { tiers: {}, positions: { core: [300, 200], hook: [700, 200] } }, fog: {}, ci: null, ready: [], ratify: [],
  runs: { paused: null, runs: [] }, stale: {}, stale_why: {}, catch_ups: {},
};
const draft = { fills: /** @type {import("../../dist/types.js").LawFill[]} */ ([]), laws: /** @type {import("../../dist/types.js").DraftedLaw[]} */ ([]),
  muted: /** @type {string | null} */ (null), dropped: 0, gone: 0, all_failed: false, opens_pr: false, estimate: usagePlans[0].figure };
const heard = new Map();
const calls = [];
/** @type {((error: Error) => void) | undefined} */
let refuse;
/** @type {import("../../dist/types.js").MapPrOpened | null} */
let opened = null;
let holdKeepAll = false;
// What `map_show` changes: the next read of the map gives the other one.
let onShow = () => {};
tauri(calls, (command) => {
  if (command === "map_state") return state;
  if (command === "map_show") return onShow();
  // A copy, as over the wire: a change of the draft shows only once it is read again.
  if (command === "law_draft") return structuredClone(draft);
  if (opened && ["law_draft_keep", "law_draft_keep_all"].includes(command)) {
    draft.laws = [];
    return opened;
  }
  if (["law_draft_start", "law_draft_keep", "law_draft_edit"].includes(command) || (holdKeepAll && command === "law_draft_keep_all")) {
    return new Promise((_resolve, reject) => { refuse = reject; });
  }
  return null;
});
const win = /** @type {any} */ (window);
win.addEventListener = () => {};
win.__TAURI__.event = { listen: (/** @type {string} */ name, /** @type {Function} */ handler) => {
  heard.set(name, [...(heard.get(name) ?? []), handler]);
  return Promise.resolve(() => {});
} };
const { hintOf } = await import("../../dist/dom.js");
const { startMap, openMap } = await import("../../dist/map.js");
const { startMapSheet } = await import("../../dist/map-sheet.js");
startMap({ selectedProject: () => null, removeProject() {}, shown() {}, select() {}, history() {} });
startMapSheet({ besideSheet() {}, panelShown: () => null, headline: () => null, show() {}, openPrPanel() {} });
const settle = () => new Promise((done) => setImmediate(done));
const openPart = (id) => get("map-body").querySelector(`.plate[data-id="${id}"]`).listeners.click();
const sheet = get("map-sheet");
const button = (label) => sheet.querySelectorAll("button").find((b) => b.textContent === label);
async function landed() {
  for (const run of heard.get("map-landed") ?? []) run({ payload: "/p" });
  await settle();
}

// The press on the bar that shows the other map: no `map-landed` comes with it here, only a read of the map.
async function showOther(words, change) {
  onShow = () => {
    state = { ...state, ...change };
    return null;
  };
  get("map-waits").querySelectorAll("button").find((b) => b.textContent === words).listeners.click();
  await settle();
  await settle();
}

openMap("/p");
await settle();

async function showCore(laws = /** @type {import("../../dist/types.js").DraftedLaw[]} */ ([])) {
  Object.assign(draft, { muted: null, fills: [], laws, dropped: 0, gone: 0, opens_pr: false });
  openPart("core");
  await landed();
}

test("Draft laws shows its usage by plan and each fill state for the open part", async () => {
  await showCore();
  const part = { id: "fill", part: "core" };
  const url = "https://github.com/example/project/pull/42";
  /** @type {any[]} */
  const rows = [
    ...usagePlans.map(({ figure, line }) => ({ muted: null, fills: [], estimate: figure, disabled: null, words: `Draft laws${line}`, href: null })),
    { muted: null, muted_parts: { core: "Open the pending edits’ PR first." }, fills: [], disabled: "true", words: "Open the pending edits’ PR first.", href: null },
    { muted: "Waiting for the map PR", fills: [], disabled: "true", words: "Waiting for the map PR", href: null },
    { muted: null, fills: [{ ...part, state: "running" }], disabled: "true", words: "Drafting laws…", href: null },
    { muted: null, fills: [{ ...part, state: "failed", why: "Writer stopped" }], disabled: null, words: "Writer stopped", href: null },
    { muted: null, fills: [{ ...part, state: "ready" }], disabled: null, words: "Draft laws", href: null },
    { muted: null, fills: [{ ...part, state: "opened", number: 42, url }], disabled: null, words: "Draft PR #42", href: url },
  ];
  const actual = [];
  for (const { muted, muted_parts = {}, fills, estimate = usagePlans[0].figure, words, href } of rows) {
    Object.assign(draft, { muted, muted_parts, fills, estimate });
    await landed();
    if (fills[0]?.state === "running") assert.equal(hintOf(button("Draft laws"))?.textContent, "Already drafting laws for this part");
    actual.push([button("Draft laws")?.getAttribute("aria-disabled"), sheet.textContent.includes(words),
      href ? sheet.querySelector(`a[href="${href}"]`)?.getAttribute("href") : null]);
  }
  assert.deepEqual(actual, rows.map(({ disabled, href }) => [disabled, true, href]));
});

const ownLaw = { id: "law-core", target: "part:core", sentence: "Core holds records.", files: ["core/store.rs"], flag: null, why: null };
const linkLaw = { id: "law-link", target: "link:core-hook", sentence: "Core calls Hook.", files: ["hook/input.rs"], flag: "overreach", why: "The call is optional." };
const hookLaw = { ...ownLaw, id: "law-hook", target: "part:hook", sentence: "Hook reads input." };

test("the sheet shows its own and outgoing link drafts with evidence, review and decisions", async () => {
  await showCore([ownLaw, linkLaw, hookLaw]);
  const rows = sheet.querySelectorAll(".drafted-law");
  assert.deepEqual(rows.map((row) => row.querySelector(".drafted-law-sentence")?.textContent), [ownLaw.sentence, linkLaw.sentence]);
  assert.deepEqual(rows.map((row) => row.querySelector(".drafted-law-files")?.textContent), ["core/store.rs", "hook/input.rs"]);
  assert.match(rows[1].textContent, /overreach.*The call is optional\./);
  for (const row of rows) assert.deepEqual(row.querySelectorAll("button").map((b) => b.textContent), ["Keep", "Edit", "Drop"]);
});

test("an edited sentence keeps its words and focus on a map redraw and stays on its own part", async () => {
  await showCore([ownLaw, linkLaw, hookLaw]);
  button("Edit").listeners.click?.();
  const field = sheet.querySelector("textarea");
  assert.ok(field, "Edit opens a sentence field");
  field.value = "Core keeps records in order.";
  field.focus();
  const before = sheet.querySelector(".sheet");
  state = { ...state, note: "Map read again" };
  await landed();
  assert.notEqual(sheet.querySelector(".sheet"), before);
  assert.equal(sheet.querySelector("textarea")?.value, "Core keeps records in order.");
  assert.equal(page.activeElement, sheet.querySelector("textarea"));
  openPart("hook");
  await settle();
  assert.equal(sheet.querySelector("textarea"), null);
  assert.equal(sheet.querySelector(".drafted-law-sentence")?.textContent, hookLaw.sentence);
});

test("refused start and decisions report at the pressed control and each request is sent once", async () => {
  await showCore([ownLaw, linkLaw]);
  for (const [label, command, why] of [
    ["Draft laws", "law_draft_start", "Claude is unavailable."],
    ["Keep", "law_draft_keep", "The map file changed."],
    ["Save sentence", "law_draft_edit", "The sentence duplicates another law."],
  ]) {
    if (label === "Save sentence") {
      button("Edit").listeners.click();
      sheet.querySelector("textarea").value = "My revised sentence.";
    }
    const control = button(label);
    control.listeners.click();
    // Another control for the same action can be drawn while the original request is still in flight.
    if (label === "Draft laws") {
      openPart("hook");
      openPart("core");
      await settle();
    }
    button(label).listeners.click();
    assert.equal(calls.filter(([name]) => name === command).length, 1, `${label} was sent once`);
    refuse?.(new Error(why));
    await settle();
    assert.ok(button(label)?.parentNode?.parentNode?.textContent.includes(why), `${label} shows its refusal`);
  }
  assert.equal(sheet.querySelector("textarea")?.value, "My revised sentence.");
});

const panel = get("map-law-draft");

test("Keep says that it opens a draft PR on a Shared map, and the laws are read again when the other map shows", async () => {
  await showCore([{ ...ownLaw, id: "law-shared" }]);
  const shown = () => {
    const [keep] = sheet.querySelectorAll(".drafted-law button");
    const all = panel.querySelectorAll("button").at(-1);
    return [keep, all].map((button) => [button.textContent, hintOf(button)?.textContent])
      .concat([[sheet, panel].map((surface) => surface.textContent.includes("Checked once the PR is open"))]);
  };
  const kept = [["Keep", "Keep this proposed law on trust"], ["Keep all", "Keep all remaining proposals on trust"], [false, false]];
  const opens = [
    ["Open a draft PR", "Push a branch with this law on trust and open a draft PR for it"],
    ["Open a draft PR with all", "Push a branch with every law left here on trust and open one draft PR for them"],
    [true, true],
  ];
  assert.deepEqual(shown(), kept, "on a Personal or checkout map");
  draft.opens_pr = true;
  state = { ...state, from: "default-branch", personal: false, other_map: "mine" };
  await landed();
  assert.deepEqual(shown(), opens, "on a map of the default branch");
  draft.opens_pr = false;
  await showOther("Show mine", { from: "checkout", personal: true, other_map: "team" });
  assert.deepEqual(shown(), kept, "on the Personal map beside it");
});

test("a Keep all refused while the other map shows says why once its map is back", async () => {
  const why = "The map changed: keep again";
  await showCore([{ ...ownLaw, id: "law-left" }]);
  const keepAll = () => panel.querySelectorAll("button").at(-1);
  holdKeepAll = true;
  keepAll().listeners.click();
  assert.equal(keepAll().textContent, "Keeping laws…");
  await showOther("Show it", { from: "default-branch", personal: false, other_map: "mine" });
  assert.equal(keepAll().textContent, "Keep all", "the team's map has no press on its way");
  refuse?.(new Error(why));
  await settle();
  assert.ok(!panel.textContent.includes(why), "it is of the Personal map's laws");
  await showOther("Show mine", { from: "checkout", personal: true, other_map: "team" });
  assert.ok(panel.textContent.includes(why), panel.textContent);
  assert.equal(keepAll().textContent, "Keep all");
  assert.equal(keepAll().getAttribute("aria-disabled"), null);
  holdKeepAll = false;
  state = { ...state, other_map: null };
  await landed();
});

test("the Law draft groups proposals by part and puts link laws under the source part", async () => {
  await showCore([ownLaw, linkLaw]);
  for (const from of ["checkout", "default-branch"]) {
    state = { ...state, from };
    await landed();
    assert.equal(panel.querySelectorAll(".drafted-law").length, 2, from + " panel proposals");
    assert.equal(sheet.querySelectorAll(".drafted-law").length, 2, from + " sheet proposals");
  }
  const groups = panel.querySelectorAll(".law-draft-part");
  assert.deepEqual(groups.map((group) => [
    group.querySelector("h3")?.textContent,
    group.querySelectorAll(".drafted-law-sentence").map((law) => law.textContent),
  ]), [["core", [ownLaw.sentence, linkLaw.sentence]]]);
  for (const [index, surface] of [sheet, panel].entries()) {
    await showCore([ownLaw]);
    const number = 41 + index;
    opened = { number, url: `https://github.com/example/project/pull/${number}` };
    const label = surface === sheet ? "Keep" : "Keep all";
    surface.querySelectorAll("button").find((b) => b.textContent === label).listeners.click();
    await landed();
    assert.equal(panel.hidden, true);
    const link = get("pr-toast").querySelector("a");
    assert.equal(link?.textContent, `Opened draft PR #${number}`, label);
    assert.equal(link?.getAttribute("href"), opened.url);
  }
  opened = null;
});

test("the Law draft comes, fills and goes while a sheet edit keeps its words and focus", async () => {
  await showCore();
  draft.fills = [{ id: "batch", part: "core", state: "running" }, { id: "old", part: "hook", state: "ready" }];
  await landed();
  assert.equal(panel.hidden, false, "the panel appears while a group is running");
  assert.equal(panel.querySelector(".law-draft-count").textContent, "Drafting laws: 1 group left");

  draft.laws = [ownLaw];
  await landed();
  button("Edit").listeners.click();
  const sheetField = sheet.querySelector("textarea");
  sheetField.value = "Core keeps records in order.";

  draft.fills = [
    { id: "batch", part: "writer", state: "ready" },
    { id: "failure", part: "core", state: "failed", why: "Writer stopped" },
    { id: "failure", part: "hook", state: "failed", why: "Writer stopped" },
  ];
  draft.laws = [ownLaw, linkLaw];
  draft.gone = 2;
  draft.dropped = 5;
  state = { ...state, note: "Draft has filled" };
  await landed();
  assert.equal(panel.querySelector(".law-draft-count").hidden, true);
  assert.equal(panel.textContent.split("Writer stopped").length, 2);
  assert.match(panel.textContent, /core, hook.*Writer stopped/);
  assert.match(panel.textContent, /2 laws dropped because their targets are gone/);
  assert.equal(page.activeElement, sheetField);
  assert.equal(sheetField.value, "Core keeps records in order.");

  panel.querySelectorAll("button").find((b) => b.textContent === "Edit").listeners.click();
  const panelField = panel.querySelector("textarea");
  panelField.value = "Core stores the records in order.";
  draft.laws = [ownLaw];
  state = { ...state, note: "Link law kept" };
  await landed();
  assert.equal(page.activeElement, panelField);
  assert.equal(panelField.value, "Core stores the records in order.");
  assert.equal(sheet.querySelector("textarea"), sheetField);
  assert.equal(sheetField.value, "Core keeps records in order.");
  assert.equal(sheet.querySelectorAll(".drafted-law").length, 1);

  panel.querySelectorAll("button").find((b) => b.textContent === "Keep all").listeners.click();
  assert.deepEqual(calls.at(-1), ["law_draft_keep_all", { project: "/p", which: "mine" }]);
  draft.laws = [];
  await landed();
  assert.equal(panel.hidden, true);
  assert.equal(sheet.querySelectorAll(".drafted-law").length, 0);
  assert.match(sheet.textContent, /Writer stopped/);
});

test("the Law draft stays and says why while every group of the accepted map's drafting failed", async () => {
  await showCore();
  draft.fills = ["core", "hook"].map((part) => ({ id: "failure", part, state: "failed", why: "Writer stopped" }));
  draft.all_failed = true;
  await landed();
  assert.equal(panel.hidden, false, "the panel says why when every group failed");
  assert.match(panel.textContent, /core, hook.*Writer stopped/);
  assert.equal(panel.querySelectorAll("button").at(-1).parentNode.hidden, true, "Keep all has nothing to keep");
  draft.all_failed = false;
});
