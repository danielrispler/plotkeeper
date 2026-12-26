// The player's rules, as tables (spec #1608, "Testing Decisions"): which reply answers at a time, the recorded time from the played one and
// back, the pairs a longest wait gives and the ones that are refused, and what the playable leaves out of a reply.
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { writePlayer } from "./page.mjs";
import { answersOf, asPlayed, changesIn, cutLines, later, offeredIn, pairsFor, partsOf, playedAt, recordedAt, refusedExplanations, refusedPairs } from "./player/model.mjs";

const project = "/Users/Shared/demo/shop";
const reply = (name, args, asked, at, body, ok = true) => ({ kind: "reply", name, args: { project, ...args }, asked, at, ok, body });
const event = (name, at, data) => ({ kind: "event", name, at, data });

test("a question gets the newest reply that had arrived, never a later one", () => {
  const { answer } = answersOf([
    reply("map_history", { part: "cart" }, 90, 100, "cart, early"),
    reply("map_history", { part: "cart" }, 290, 300, "cart, late"),
    reply("map_history", { part: "mail" }, 190, 200, "no such part", false),
    reply("map_history", { part: "orders" }, 90, 100, "orders, early"),
    reply("map_history", { part: "orders" }, 900, 910, "orders, late"),
    reply("map_state", { fetch: true }, 90, 100, "state, early"),
    event("map-landed", 400, project),
    reply("map_state", { fetch: false }, 402, 480, "state, landed"),
    reply("map_place", { map: "{}", groups: { "a.ts": ["a.ts"], "b.ts": ["b.ts"] } }, 90, 100, { "a.ts": ["cart"], "b.ts": [] }),
    reply("map_place", { map: "{}", groups: { "c.ts": ["c.ts"] } }, 290, 300, { "c.ts": ["mail"] }),
    reply("sessions", {}, 90, 100, ["one"]),
    event("sessions", 200, ["one", "two"]),
  ]);
  const [cart, orders] = ["cart", "orders"].map((part) => ({ project, part }));
  for (const [what, name, args, now, told, expected] of [
    ["the moment it arrived", "map_history", cart, 100, 0, { ok: true, body: "cart, early" }],
    ["between two replies", "map_history", cart, 299, 0, { ok: true, body: "cart, early" }],
    ["after the second", "map_history", cart, 5000, 0, { ok: true, body: "cart, late" }],
    ["before the first: when it comes", "map_history", cart, 99, 0, { from: 100 }],
    ["a refusal", "map_history", { project, part: "mail" }, 250, 0, { ok: false, body: "no such part" }],
    ["never asked", "map_history", { project, part: "stock" }, 250, 0, null],
    ["whether it fetches first says nothing of what it shows", "map_state", { project, fetch: false }, 200, 0, { ok: true, body: "state, early" }],
    ["asked for by an event: the reply the recorded page got", "map_state", { project, fetch: false }, 401, 400, { from: 480 }],
    ["asked for half a second after it: by the event", "map_history", orders, 400, 400, { from: 910 }],
    ["asked for later than that: by something else", "map_history", orders, 399, 399, { ok: true, body: "orders, early" }],
    ["and once it is there", "map_state", { project, fetch: false }, 481, 400, { ok: true, body: "state, landed" }],
    ["a group of the page's own making", "map_place", { project, map: "{ }", groups: { "b.ts": ["b.ts"], "c.ts": ["c.ts"] } }, 300, 0, { ok: true, body: { "b.ts": [], "c.ts": ["mail"] } }],
    ["a path placed later", "map_place", { project, groups: { "a.ts": ["a.ts"], "c.ts": ["c.ts"] } }, 200, 0, { from: 300 }],
    ["a path never placed, beside one that is", "map_place", { project, groups: { "b.ts": ["b.ts"], "d.ts": ["d.ts"] } }, 300, 0, { ok: true, body: { "b.ts": [], "d.ts": [] }, missed: ["d.ts"] }],
    ["a list that an event brought since", "sessions", { }, 250, 0, { ok: true, body: ["one", "two"] }],
  ]) assert.deepEqual(answer(name, args, now, told), expected, what);
});

// Three agents' worth of nothing new but for what a row names, a line each time the page heard of them.
const agent = (more) => ({ id: "a1", state: "running", last_touch: { path: "cart/a.ts", changed: false, at: 1 }, last_step: null, asker: null, turns: [{ files: null }], agents: [], ...more });
const moved = { last_touch: { path: "mail/b.ts", changed: false, at: 2 } };
const tape = [
  event("sessions", 10_000, [agent({ last_event_at: 1 })]),
  event("sessions", 11_000, [agent({ ...moved, last_event_at: 2 })]),
  event("sessions", 20_000, [agent({ ...moved, last_event_at: 3 })]),
  event("sessions", 30_000, [agent({ ...moved, state: "needs_you" })]),
];

test("only a wait is shortened, from 2 s after the last thing an agent did", () => {
  const all = { from: 10_000, to: 40_000 };
  for (const [what, cut, longest, pairs] of [
    ["both waits", all, 4000, [[10_000, 0], [13_000, 3000], [30_000, 7000], [32_000, 9000], [40_000, 13_000]]],
    ["the longer one alone", all, 10_000, [[10_000, 0], [13_000, 3000], [30_000, 13_000], [40_000, 23_000]]],
    ["none that long", all, 60_000, [[10_000, 0], [40_000, 30_000]]],
    ["a cut that starts and ends within waits", { from: 20_000, to: 38_000 }, 1000, [[20_000, 0], [30_000, 1000], [32_000, 3000], [38_000, 4000]]],
  ]) {
    assert.deepEqual(pairsFor(tape, cut, longest), pairs, what);
    assert.deepEqual(refusedPairs(tape, { ...cut, pairs }), [], what);
  }
});

test("an agent that moves, changes its state or changes a file ends a wait", () => {
  const edited = (tool) => ({ last_step: { tool, detail: "cart/a.ts" } });
  const writer = { id: "w1", status: "running", last_touch: null, last_step: null };
  const files = [{ files: { files: [{ path: "cart/a.ts", added: 1, removed: 0 }] } }];
  for (const [what, before, after, ends] of [
    ["a move", {}, moved, true],
    ["a state", {}, { state: "your_turn" }, true],
    ["a turn nobody has looked at", {}, { unseen: true }, true],
    ["a subagent that asks", { asker: { agent: null } }, { asker: { agent: "w1" } }, true],
    ["a subagent's edit under way", { agents: [writer] }, { agents: [{ ...writer, ...edited("Edit") }] }, true],
    ...["Edit", "Write", "MultiEdit", "NotebookEdit"].map((tool) => [`${tool} under way`, {}, edited(tool), true]),
    ["the same file changed again", { last_touch: { path: "cart/a.ts", changed: true, at: 1 } }, { last_touch: { path: "cart/a.ts", changed: true, at: 2 } }, true],
    ["a turn's files", {}, { turns: files }, true],
    ["a subagent", {}, { agents: [writer] }, true],
    ["a subagent that is done", { agents: [writer] }, { agents: [{ ...writer, status: "done" }] }, true],
    ["the same file read again", {}, { last_touch: { path: "cart/a.ts", changed: false, at: 2 } }, false],
    ["a command that ran", {}, { last_step: { tool: "Bash", detail: null } }, false],
  ]) {
    const heard = [event("sessions", 0, [agent(before)]), event("sessions", 20_000, [agent(after)])];
    assert.equal(pairsFor(heard, { from: 0, to: 20_000 }, 1000).length, 3, what);
    assert.equal(pairsFor(heard, { from: 0, to: 30_000 }, 1000).length, ends ? 5 : 3, what);
  }
});

test("a time is played and found again", () => {
  const pairs = [[10_000, 0], [13_000, 3000], [30_000, 7000], [40_000, 17_000]];
  for (const [recorded, played] of [[10_000, 0], [11_500, 1500], [13_000, 3000], [21_500, 5000], [30_000, 7000], [35_000, 12_000], [40_000, 17_000]]) {
    assert.equal(playedAt(pairs, recorded), played);
    assert.equal(recordedAt(pairs, played), recorded);
  }
  assert.deepEqual([playedAt(pairs, 9000), playedAt(pairs, 50_000), recordedAt(pairs, -5), recordedAt(pairs, 99_000)], [0, 17_000, 10_000, 40_000]);
});

test("pairs that break the cut's rule are refused, with what and where", () => {
  const cut = { from: 10_000, to: 40_000 };
  for (const [what, pairs, said] of [
    ["work shortened", [[10_000, 0], [12_000, 1000], [40_000, 29_000]], [/10000 to 12000 .*only a wait/]],
    ["a wait and the work after it", [[10_000, 0], [13_000, 3000], [31_000, 7000], [40_000, 16_000]], [/13000 to 31000 .*only a wait/]],
    ["the first 2 s after a move", [[10_000, 0], [12_500, 2500], [30_000, 7000], [40_000, 17_000]], [/12500 to 30000 .*only a wait/]],
    ["a wait made longer", [[10_000, 0], [13_000, 3000], [30_000, 30_000], [40_000, 40_000]], [/13000 to 30000 .*slower/]],
    ["back in time", [[10_000, 0], [30_000, 20_000], [20_000, 21_000], [40_000, 41_000]], [/30000 to 20000 .*order/]],
    ["a jump", [[10_000, 0], [13_000, 3000], [30_000, 3000], [40_000, 13_000]], [/13000 to 30000 .*order/]],
    ["another start", [[11_000, 0], [40_000, 29_000]], [/start.* 10000/]],
    ["another end", [[10_000, 0], [39_000, 29_000]], [/end.* 40000/]],
    ["none", [], [/no pairs/]],
    ["no numbers", [[10_000, 0], ["40000", 30_000]], [/no pairs/]],
  ]) {
    const refused = refusedPairs(tape, { ...cut, pairs });
    assert.equal(refused.length, said.length, `${what}: ${refused.join("; ")}`);
    said.forEach((words, i) => assert.match(refused[i], words, what));
  }
});

test("two replies go on without what the playable leaves out", () => {
  const source = JSON.stringify({ parts: [{ id: "cart" }, { id: "mail" }], zones: [{ id: "back" }], actors: [{ id: "buyer" }], laws: [] });
  const user = { positions: { cart: [1, 1] }, inside: { back: { stock: [5, 5] } }, tiers: { cart: "core" }, view: { x: 1, y: 2, scale: 1 }, widths: { cart: 300 } };
  const state = (more) => ({ project, source, user: { ...user, ...more } });
  const layout = { positions: { cart: [0, 0], buyer: [9, 9], gone: [7, 7] }, widths: { cart: 204, gone: 204 }, heights: { cart: 76 } };
  const week = { parts: { cart: { lines: 3, commits: [{ sha: "c1", subject: "Empty it", url: "https://example.com/c1", pr: 5 }] } }, areas_changed: 1 };
  for (const [what, name, body, given, expected] of [
    ["commits as plain text", "map_week", week, null, { parts: { cart: { lines: 3, commits: [{ sha: "c1", subject: "Empty it", url: null, pr: null }] } }, areas_changed: 1 }],
    ["no saved camera, and its own arrangement", "map_state", state(), null, state({ view: null })],
    ["a layout's arrangement, of what is on the map and seen whole", "map_state", state(), layout, state({ view: { scale: 1, x: 0, y: 0, mode: "fitted" }, positions: { cart: [0, 0], buyer: [9, 9] }, inside: {}, widths: { cart: 204 }, heights: { cart: 76 } })],
    ["a layout made for another map", "map_state", state(), { positions: { math: [0, 0] } }, state({ view: null })],
    ["any other reply", "map_history", { entries: [{ url: "https://example.com" }] }, layout, { entries: [{ url: "https://example.com" }] }],
  ]) assert.deepEqual(asPlayed(name, body, given), expected, what);
});

// Safari before 27 can run a second script of the player's before `player.mjs`, which waits for the recording, is done (#1691).
test("the page starts the player by one script, and preloads each module it brings", (t) => {
  const folder = mkdtempSync(join(tmpdir(), "plotkeeper-player-"));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  writeFileSync(join(folder, "index.html"), '<head><script type="module" src="main.js"></script></head>');
  writeFileSync(join(folder, "main.js"), "");
  writePlayer(folder, {});
  const page = readFileSync(join(folder, "index.html"), "utf8");
  const all = (tag) => [...page.matchAll(tag)].map(([, name]) => name).sort();
  assert.deepEqual(all(/<script type="module" src="([^"]+)"/g), ["player/strip.mjs"]);
  assert.deepEqual(all(/<link rel="modulepreload" href="([^"]+)"/g), ["main.js", ...["clock", "input", "lights", "model", "player", "replies", "strip"].map((name) => `player/${name}.mjs`)]);
});

test("a round is the same recording with every time later", () => {
  const was = { at: 1_798_152_600_000, turns: [{ started_at: 1_798_152_000_500.5, prompt: "1798152600000" }], lines: 40, pr: 7, day: 1_798_152_600, none: null };
  assert.deepEqual(later(was, 1000), { ...was, at: 1_798_152_601_000, turns: [{ started_at: 1_798_152_001_500.5, prompt: "1798152600000" }] });
});

test("a cut keeps what it plays, and what was true at its start", () => {
  const [early, start, same, inside, after] = [["cart", 50, "a"], ["cart", 90, "b"], ["cart", 120, "b"], ["cart", 150, "c"], ["cart", 250, "d"]].map(([part, at, body]) => reply("map_history", { part }, at - 5, at, body));
  const lines = [{ kind: "start", at: 0, version: "1", project }, event("sessions", 40, ["old"]), early, event("sessions", 60, ["one"]), start, event("sessions", 110, ["two"]), same, inside, { kind: "left-out", name: "cards", at: 160 }, event("sessions", 210, ["late"]), after];
  assert.deepEqual(new Set(cutLines(lines, { from: 100, to: 200 })), new Set([event("sessions", 60, ["one"]), start, event("sessions", 110, ["two"]), inside]));
  // The walking tab hears of a landing first, and asks before the tab that everything is timed by has heard.
  const [walked, own] = [[129, 140], [131, 142]].map(([asked, at]) => reply("map_state", {}, asked, at, "landed"));
  const landed = cutLines([reply("map_state", {}, 50, 60, "before"), event("map-landed", 130, project), walked, own], { from: 100, to: 200 });
  assert.deepEqual(answersOf(landed).answer("map_state", { project }, 132, 130), { from: 140 }, "asked for by both tabs");
  // The player tells the page of a list by its event alone.
  const [listed, heard] = [reply("sessions", {}, 127, 130, ["b"]), event("sessions", 140, ["b"])];
  assert.deepEqual(new Set(cutLines([event("sessions", 50, ["a"]), listed, heard, reply("sessions", {}, 150, 155, ["b"])], { from: 100, to: 200 })), new Set([event("sessions", 50, ["a"]), listed, heard]), "a list that a reply told first");
  const placed = reply("map_place", { map: "{}", groups: { "a.ts": ["a.ts"] } }, 100, 105, { "a.ts": [] });
  assert.deepEqual(cutLines([placed], { from: 100, to: 200 }), [{ ...placed, args: { project } }], "without the map in its question");
});

const step = (k) => ({ k, h: "", b: "" });
const story = (steps, more) => ({ ...more, brief: { pr: 7, head: "h1", ...more?.stored, brief: { overview: [], chapters: [{ steps }] } } });
const ready = (brief, more) => ({ project, source: JSON.stringify({ laws: [] }), ready: [{ number: 7, brief }], ...more });
const read = { chapters: [{}], stale: false, writing: false };

test("the change is ready once its explanation is there", () => {
  for (const [what, brief, expected] of [
    ["ready", read, [7]], ["none yet", null, []], ["being written", { ...read, chapters: [], writing: true }, []],
    ["an older head's", { ...read, stale: true }, []], ["none was worth writing", { ...read, quiet: true }, []], ["it could not be written", { ...read, failed: "why" }, []],
  ]) assert.deepEqual(offeredIn(ready(brief)), expected, what);
});

const ends = [step("Now"), step("Could break")];
const diff = (at, ok = true, number = 7) => reply("pr_map_diff", { number }, at - 5, at, null, ok);
const told = (at, got = story(ends), number = 7) => reply("pr_brief", { number, full: true }, at - 5, at, got);
const twoReady = (at) => reply("map_state", {}, at - 5, at, { ...ready(read), ready: [8, 7].map((number) => ({ number, brief: read })) });

test("a change is ready from when a press on it has its answer", () => {
  const [offered, stale] = [[200, read], [500, { ...read, stale: true }]].map(([at, brief]) => reply("map_state", {}, at - 5, at, ready(brief)));
  for (const [what, lines, expected] of [
    ["its explanation came first", [told(100), diff(110), offered], [{ at: 200, number: 7 }]],
    ["its explanation comes later", [offered, told(300), diff(340)], [{ at: 340, number: 7 }]],
    ["its explanation comes last", [offered, diff(300), told(340)], [{ at: 340, number: 7 }]],
    ["one that is listed before it, until that can be read too", [told(100), diff(110), offered, twoReady(300), told(400, story(ends), 8), diff(410, true, 8)], [{ at: 200, number: 7 }, { at: 410, number: 8 }]],
    ["until it is stale", [told(100), diff(110), offered, stale], [{ at: 200, number: 7 }, { at: 500, number: null }]],
    ["its explanation is still being written", [offered, told(300, { writing: true }), diff(310)], []],
    ["its explanation was refused", [offered, reply("pr_brief", { number: 7, full: true }, 295, 300, "why", false), diff(310)], []],
    ["what it did to the map was refused", [offered, told(300), diff(310, false)], []],
    ["another change's explanation", [offered, reply("pr_brief", { number: 5, full: true }, 295, 300, story(ends)), diff(310)], []],
  ]) assert.deepEqual(changesIn(lines), expected, what);
});

test("an explanation that doesn't end on Could break is refused", () => {
  const guard = { stored: { guard: { parts: ["cart"] } } };
  const lawful = { source: JSON.stringify({ laws: [{ id: "l1" }] }) };
  for (const [what, got, state, said] of [
    ["ends on it", story(ends), {}, null],
    ["another last step", story([step("Now"), step("After")]), {}, /#7 .*ends on "After"/],
    ["a law to offer, on a map with laws", story(ends, guard), lawful, /#7 .*law/],
    ["a law to offer, on a map with none", story(ends, guard), {}, null],
    ["a law to offer that was begun", story(ends, guard), { law_patches: [{ guards: 7, text: "Carts empty" }] }, /#7 .*law/],
    ["a map that fails its check", story(ends, { stored: { map_problems: ["no such part"] } }), {}, /#7 .*map check/],
    ["a map change that loosens the check", story(ends, { stored: { loosenings: [{ problem: "gone", owners: [] }] } }), {}, /#7 .*map check/],
    ["several chapters", { brief: { pr: 7, brief: { overview: [], chapters: [{ steps: ends }, { steps: ends }] } } }, {}, /#7 .*2 chapters/],
  ]) {
    // The same change as it landed is read elsewhere.
    const landed = reply("pr_brief", { number: 7, landed: "c1" }, 30, 35, story([step("Now")]));
    const lines = [reply("map_state", {}, 0, 5, ready(read, state)), told(20, got), diff(30), landed];
    const refused = refusedExplanations(lines);
    assert.equal(refused.length, said ? 1 : 0, `${what}: ${refused}`);
    if (said) assert.match(refused[0], said, what);
  }
  assert.match(refusedExplanations([reply("map_state", {}, 0, 5, ready(null))])[0], /no change/);
  // A refusal that came last is what a press would get.
  for (const lines of [[], [told(20)], [diff(20)], [told(1), diff(2), diff(4, false)], [told(1), reply("pr_brief", { number: 7, full: true }, 2, 3, "why", false), diff(4)]]) assert.match(refusedExplanations([reply("map_state", {}, 0, 5, ready(read)), ...lines])[0], /#7 .*never read/);
  // Each that the playable offers in its time is looked at, wherever the map lists it.
  const both = [told(1), diff(2), twoReady(5), told(20, story([step("Now")]), 8), diff(30, true, 8)];
  assert.match(refusedExplanations(both).join(), /^the explanation of #8 ends on "Now"[^,]*$/);
  assert.match(refusedExplanations([told(1, story([step("Now")])), ...both.slice(1)]).join(), /#7 ends on "Now"/);
});

test("the page around a frame points at the parts of a kind", () => {
  const steps = [
    { k: "Now", on: ["cart", "mail"], hops: [] },
    // The orders are linked to the risky part, and the step names only that one.
    { k: "Could break", on: ["mail", "buyer"], hops: [["orders-mail", false]] },
  ];
  const moment = {
    parts: ["cart", "orders", "mail", "stock"],
    agents: [{ part: "orders", files: ["cart/a.ts", "docs/notes.md"] }, { part: "cart", files: [] }, { part: "orders", files: ["stock/b.ts"] }],
    placed: { "cart/a.ts": ["cart"], "stock/b.ts": ["back", "stock"], "docs/notes.md": [], "mail/read.ts": ["mail"] },
    fog: { stock: "thin", mail: "thick", gone: "thin" },
    steps,
  };
  for (const [what, kind, more, expected] of [
    ["the parts with an agent on them, each once", "working", {}, ["cart", "orders"]],
    ["the parts whose files changed, whoever stands there now", "changed", {}, ["cart", "stock"]],
    ["the part that could break, and none it is linked to", "risk", {}, ["mail"]],
    ["the parts with an unread change", "unread", {}, ["mail", "stock"]],
    ["nothing works", "working", { agents: [] }, []],
    ["nothing changed", "changed", { agents: [] }, []],
    ["no change is explained", "risk", { steps: [] }, []],
    ["all is read", "unread", { fog: {} }, []],
  ]) assert.deepEqual(partsOf(kind, { ...moment, ...more }), expected, what);
});
