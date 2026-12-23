// The PR brief view's pure logic (spec danielrispler/plotkeeper#334, ticket #339), run on the `tsc` output.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { briefZones, escapeMap } from "../../dist/map-model.js";
import { alsoAt, alsoRows, awaitedWrite, chapterGate, storySteps, briefCamera, briefPlayer, latestReplies, latestRequest, figureShapes, figureSize, playlist, partialFactsLines, unconfirmed, unconfirmedReasons, agentPrompt, diffArgs } from "../../dist/map-brief-model.js";
import { trayRows } from "../../dist/map-tray.js";

const step = (k, extra = {}) => ({ k, h: k, b: "", on: [], hops: [], law: null, covered_by: null, list: [], risks: [], fig: null, check: null, cites: [], flags: [], ...extra });
const chapter = (title, ...kinds) => ({ behaviour: title, parts: [], title, steps: kinds.map((k) => step(k)), flags: [] });
const brief = (extra) => ({ title: "T", overview: [], chapters: [], also: [], unseen: [], decisions: [], flags: [], ...extra });

test("a single story plays its steps; a chaptered brief plays one chapter, the overview before the first", () => {
  const single = brief({ chapters: [chapter("Order", "Where", "Before", "Now")] });
  assert.deepEqual(playlist(single, 0, false).map((s) => s.k), ["Where", "Before", "Now"]);
  const chaptered = brief({ overview: [step("Where")], chapters: [chapter("Fog", "Before", "Now"), chapter("Laws", "Now", "Could break")] });
  assert.deepEqual(playlist(chaptered, 0, true).map((s) => s.k), ["Where", "Before", "Now"]);
  assert.deepEqual(playlist(chaptered, 1, false).map((s) => s.k), ["Now", "Could break"]);
  assert.deepEqual(playlist(chaptered, 0, false).map((s) => s.k), ["Before", "Now"], "an overview already played is not played again");
});

test("the overview plays before the first chapter opened, whichever it is, and once per brief", () => {
  const player = briefPlayer({ scrubbed: () => false, backToNow: () => {} });
  player.open("/p", 7, 1);
  assert.equal(player.current().overview, true, "the first chapter opened carries it");
  player.close();
  player.open("/p", 7, 0);
  assert.equal(player.current().overview, false, "another chapter does not");
  assert.equal(player.current().step, 0);
  player.close();
  player.open("/p", 7, 1);
  assert.equal(player.current().overview, true, "leaving mid-chapter keeps the overview in front of it");
  assert.equal(player.go(1, 5), "moved");
  assert.equal(player.go(1, 5), "moved");
  assert.equal(player.go(1, 5), "moved");
  assert.equal(player.go(1, 5), "moved");
  assert.equal(player.go(1, 5), "done");
  player.open("/p", 7, 1);
  assert.equal(player.current().overview, false, "finishing it used the overview up");
  player.open("/p", 8, 0);
  assert.equal(player.current().overview, true, "another brief has its own");
});

test("each chapter resumes at the step it was left on", () => {
  const player = briefPlayer({ scrubbed: () => false, backToNow: () => {} });
  player.open("/p", 7, 0);
  player.go(1, 4);
  player.close();
  player.open("/p", 7, 2);
  player.go(1, 4);
  player.go(1, 4);
  player.close();
  player.open("/p", 7, 0);
  assert.equal(player.current().step, 1);
  player.close();
  player.open("/p", 7, 2);
  assert.equal(player.current().step, 2);
});

const none = { lines: [], groups: [] };
const docs = { kind: "docs", files: [{ path: "docs/a.md", lines: 3 }], lines: 3 };

test("Also touched shows on the last step of the last chapter only: an older brief's lines, a newer one's groups", () => {
  const also = [{ part: "hook", line: "A wording change.", flags: [] }];
  const b = brief({ also, chapters: [chapter("Fog", "Before", "Now"), chapter("Laws", "Now", "Could break")] });
  assert.deepEqual(alsoAt(b, 1, 1, 2), { lines: also, groups: [] });
  assert.deepEqual(alsoAt(b, 1, 0, 2), none);
  assert.deepEqual(alsoAt(b, 0, 1, 2), none);
  assert.deepEqual(alsoAt(brief({ chapters: [chapter("Fog", "Now")] }), 0, 0, 1), none);
  const grouped = brief({ also_groups: [docs], chapters: [chapter("Fog", "Before", "Now")] });
  assert.deepEqual(alsoAt(grouped, 0, 1, 2).groups.map((g) => g.name), ["Docs"]);
  assert.deepEqual(alsoAt(grouped, 0, 0, 2), none);
});

test("each Also touched group shows its name, file and line counts and its files, each with its laws, the ignored tag only in tests, config/build and docs", () => {
  // The frozen sample #489 stored (`pr-brief-v8`): no part, tests (one ignored file), ignored, other.
  const stored = JSON.parse(readFileSync("understanding/tests/fixtures/stored/pr-brief-v8/stored-brief-also.json", "utf8"));
  const rows = alsoRows([...stored.brief.also_groups, { kind: "config", files: [{ path: "a.toml", lines: 1, ignored: true }], lines: 1 }, { kind: "docs", files: [], lines: 0 }]);
  assert.deepEqual(rows.map((r) => [r.name, r.counts]), [
    ["No part", "1 file · 3 lines"],
    ["Tests", "2 files · 6 lines"],
    ["Ignored", "1 file · 1 line"],
    ["Other", "1 file · 5 lines"],
    ["Config/build", "1 file · 1 line"],
  ], "an empty group is not shown");
  // A file holding a `@law:` tag names its law on its own row.
  assert.deepEqual(rows[1].files, [{ path: "beta/tests/order.rs", ignored: false, laws: ["seen-gate"] }, { path: "scripts/run.spec.ts", ignored: true, laws: [] }]);
  assert.deepEqual(rows[2].files, [{ path: "scripts/tool.sh", ignored: false, laws: [] }], "the Ignored group is a plain list");
  assert.deepEqual(rows[4].files, [{ path: "a.toml", ignored: true, laws: [] }]);
  assert.deepEqual(rows[1].paths, ["beta/tests/order.rs", "scripts/run.spec.ts"], "See the code asks for the group's files");
});

test("the stored v3 brief of #317 plays as three chapters of four steps, in order, with the overview none", () => {
  const raw = JSON.parse(readFileSync("understanding/tests/fixtures/stored/pr-brief-v3/317-reply.json", "utf8")).result;
  const writer = JSON.parse(raw.replace(/^\s*```json\s*/, "").replace(/\s*```\s*$/, ""));
  const full = brief({ ...writer, chapters: writer.chapters.map((c) => ({ ...c, flags: [], steps: c.steps.map((s) => step(s.k, s)) })) });
  assert.deepEqual(full.chapters.map((c) => c.behaviour), ["Fog", "Broken laws", "Seen gate"]);
  assert.deepEqual([0, 1, 2].map((i) => playlist(full, i, i === 0).length), [4, 4, 4]);
  const rows = trayRows([{ number: 317, title: "The Map view", head: "a", brief: /** @type {NonNullable<import("../../dist/types.js").ReadyPr["brief"]>} */ ({ stale: false, writing: false, chapters: full.chapters.map((c) => c.title) }) }], "on");
  assert.deepEqual(rows.map((r) => [r.number, r.title, r.note]), [[317, "The Map view", "#317 · brief ready"]], "one row for the PR, not one per chapter");
});

test("a brief reopens at the step left, and finishing it starts it over", () => {
  const player = briefPlayer({ scrubbed: () => false, backToNow: () => assert.fail("not scrubbed") });
  player.open("/p", 7, 0);
  assert.equal(player.go(1, 4), "moved");
  assert.equal(player.go(1, 4), "moved");
  assert.equal(player.current().step, 2);
  player.close();
  assert.equal(player.current(), null);
  player.open("/p", 7, 0);
  assert.equal(player.current().step, 2, "closing keeps the step");
  player.open("/p", 7, 1);
  assert.equal(player.current().step, 0, "another chapter has its own");
  assert.equal(player.go(-1, 4), "moved");
  assert.equal(player.current().step, 0, "Back stops at the first step");
  player.open("/p", 7, 0);
  assert.equal(player.go(1, 4), "moved");
  assert.equal(player.go(1, 4), "done");
  assert.equal(player.current(), null);
  player.open("/p", 7, 0);
  assert.equal(player.current().step, 0, "a finished brief starts over");
  player.go(1, 4);
  for (const story of ["a@1", "b@1", "a@2"]) {
    player.open("/p", 7, 0, "", story);
    assert.deepEqual([player.current().step, player.current().overview], [0, true], `${story} is a story of its own`);
    player.go(1, 4);
  }
  player.open("/p", 7, 0, "", "a@1");
  assert.equal(player.current().step, 1, "each story keeps its own place");
  player.forget("/p", 7);
  player.open("/p", 7, 0, "", "b@1");
  assert.equal(player.current().step, 0, "forgetting a PR forgets every story of it");
});

test("opening a brief while the map is scrubbed returns it to now first", () => {
  let scrubbed = true;
  let backs = 0;
  const player = briefPlayer({ scrubbed: () => scrubbed, backToNow: () => {
      backs++;
      scrubbed = false;
    },
  });
  player.open("/p", 7, 0);
  assert.equal(backs, 1);
  player.close();
  player.open("/p", 7, 0);
  assert.equal(backs, 1, "now already");
});

test("Esc closes the drawer, then the brief, then returns to now, then the sheet, then leaves", () => {
  const player = briefPlayer({ scrubbed: () => false, backToNow: () => {} });
  player.open("/p", 7, 0);
  player.go(1, 3);
  const open = { drawer: true, scrubbed: true, sheet: true };
  const layers = {
    drawer: { open: () => open.drawer, close: () => (open.drawer = false) },
    brief: { open: () => player.current() !== null, close: () => player.close() },
    scrubbed: { open: () => open.scrubbed, close: () => (open.scrubbed = false) },
    sheet: { open: () => open.sheet, close: () => (open.sheet = false) },
  };
  assert.deepEqual([1, 2, 3, 4, 5].map(() => escapeMap(layers)), ["drawer", "brief", "scrubbed", "sheet", null]);
  player.open("/p", 7, 0);
  assert.equal(player.current().step, 1, "closing with Esc kept the step");
});

// #491: a "not confirmed from the facts" popover is its own Esc layer, ahead of the brief, so Esc closes it and leaves the brief open.
test("Esc with a not-confirmed popover open closes only the popover, then the brief", () => {
  const player = briefPlayer({ scrubbed: () => false, backToNow: () => {} });
  player.open("/p", 7, 0);
  let popover = true;
  const layers = {
    popover: { open: () => popover, close: () => (popover = false) },
    brief: { open: () => player.current() !== null, close: () => player.close() },
  };
  assert.equal(escapeMap(layers), "popover");
  assert.equal(popover, false);
  assert.notEqual(player.current(), null, "the brief stays open");
  assert.equal(escapeMap(layers), "brief");
});

test("the camera fits the lit parts into the room the panel leaves, never past the largest scale", () => {
  const area = { w: 1000, h: 800 };
  const big = briefCamera({ x0: 0, y0: 0, x1: 2000, y1: 1000 }, area, { top: 20, bottom: 300 }, 1.35);
  assert.ok(big.scale > 0 && big.scale < 0.5, `scale ${big.scale}`);
  const small = briefCamera({ x0: 400, y0: 300, x1: 500, y1: 340 }, area, { top: 20, bottom: 300 }, 1.35);
  assert.equal(small.scale, 1.35);
  // The box's centre lands in the middle of the room above the panel.
  const cx = ((400 + 500) / 2) * small.scale + small.x;
  const cy = ((300 + 340) / 2) * small.scale + small.y;
  assert.ok(Math.abs(cx - 500) < 1, `cx ${cx}`);
  assert.ok(Math.abs(cy - (20 + (800 - 20 - 300) / 2)) < 1, `cy ${cy}`);
  // Beside the PR panel (#961) the box centres in the band right of the panel, and fits its width.
  const beside = briefCamera({ x0: 400, y0: 300, x1: 500, y1: 340 }, area, { top: 20, bottom: 300, left: 400 }, 1.35);
  assert.ok(Math.abs(((400 + 500) / 2) * beside.scale + beside.x - 700) < 1, `beside the panel: cx ${((400 + 500) / 2) * beside.scale + beside.x}`);
  const wideBox = briefCamera({ x0: 0, y0: 0, x1: 1200, y1: 100 }, area, { top: 20, bottom: 300, left: 400 }, 1.35);
  assert.ok(Math.abs(wideBox.scale - 600 / 1200) < 0.001, `fits the band's 600 px: scale ${wideBox.scale}`);
});

test("each figure kind is drawn from the writer's labels, inside its frame", () => {
  const items = [{ label: "old · deleted", tone: null, bad: null }, { label: "now · lost", tone: "lost", bad: true }, { label: "later", tone: "live", bad: null }];
  for (const kind of ["states", "sequence", "compare"]) {
    const fig = { kind, frame: "terminal t1", items, before: ["one", "two"], after: ["three"] };
    const shapes = figureShapes(fig);
    const words = shapes.map((s) => s.text);
    const wanted = kind === "compare" ? ["one", "two", "three"] : ["old · deleted", "now · lost", "later"];
    for (const word of wanted) assert.ok(words.includes(word), `${kind} lacks ${word}`);
    for (const s of shapes) assert.ok(s.x >= 0 && s.y >= 0 && s.x + s.w <= figureSize.w && s.y + s.h <= figureSize.h, `${kind} ${s.text} outside`);
  }
  const states = figureShapes({ kind: "states", frame: "terminal t1", items, before: [], after: [] });
  assert.equal(states.find((s) => s.text === "now · lost").tone, "lost");
  assert.equal(states.find((s) => s.text === "later").tone, "live");
  assert.ok(states.some((s) => s.kind === "frame" && s.text === "terminal t1"));
  assert.deepEqual(figureShapes({ kind: "unknown", frame: null, items, before: [], after: [] }), [], "a kind code does not know draws nothing");
});

test("a step with a flag left after the rewrite is unconfirmed", () => {
  assert.equal(unconfirmed(step("Now", { flags: ["a quote is not in the facts"] })), true);
  assert.equal(unconfirmed(step("Now")), false);
});

// #491: the popover lists why an item is not confirmed; the mark's own words, the sentinel the check adds, are not a reason.
test("a not-confirmed item's reasons are its flags without the sentinel", () => {
  assert.deepEqual(unconfirmedReasons(["claim check: the quote is not in the diff", "not confirmed from the facts"]), ["claim check: the quote is not in the diff"]);
  assert.deepEqual(unconfirmedReasons(["not confirmed from the facts"]), []);
});

// #491: the Partial facts chip has one line per missing input, from the facts stored with the brief; a brief from before them knows only
// that its diff was cut.
test("the Partial facts lines come from the stored facts, one per input, and none when nothing is missing", () => {
  assert.deepEqual(partialFactsLines(undefined, false), [], "nothing missing: no chip");
  assert.deepEqual(partialFactsLines({}, false), []);
  const cut = { files_cut: ["ui/a.ts", "ui/b.ts"], files_partial: ["server/src/c.rs"], bytes_sent: 65_536, bytes_cut: 20_480 };
  assert.deepEqual(partialFactsLines({ cut, claim_error: "the check timed out", no_extractor: [".go", ".py"] }, true), [
    { line: "The diff was cut: 64\u00a0KiB sent, 20\u00a0KiB not", files: ["ui/a.ts", "ui/b.ts", "server/src/c.rs (in part)"] },
    { line: "The claim check failed: the check timed out", files: [] },
    { line: "No extractor reads .go, .py files, so their imports are not on the map", files: [] },
  ]);
  assert.deepEqual(partialFactsLines(undefined, true), [{ line: "The diff was cut", files: [] }], "an older brief has only its flag");
  assert.deepEqual(partialFactsLines({ claim_error: "no answer" }, false), [{ line: "The claim check failed: no answer", files: [] }]);
});

test("the Partial facts chip says a story was written from the commit only, and why, first", () => {
  const lead = "Written from the commit and diff only";
  /** @type {[any, string, number?][]} */
  const kinds = [["no_gh", `${lead}, without the PR's description or linked issue`], ["no_account", `${lead}, without the PR's description or linked issue`], ["no_pr", `${lead}: GitHub has no PR #310 in this repository`, 310], ["different_pr", `${lead}: GitHub's #476 is another PR`, 476]];
  for (const [kind, line, pr] of kinds)
    assert.deepEqual(partialFactsLines({ commit_only: kind, claim_error: "x" }, false, pr).map((l) => l.line), [line, "The claim check failed: x"], kind);
});

test("See the code opens what the step quoted, with its source and no jump, as a quote has no file position", async () => {
  const { citeDrawer } = await import("../../dist/map-brief-model.js");
  const drawer = citeDrawer(step("Now", { h: "Delete keeps a live terminal", cites: [{ from: "ui/map.ts", quote: "const a = 1;" }, { from: "the PR body", quote: "Closes #5" }] }));
  assert.equal(drawer.title, "Delete keeps a live terminal");
  assert.deepEqual(drawer.blocks.map((b) => [b.label, b.code, b.jumps.length]), [["ui/map.ts", "const a = 1;", 0], ["the PR body", "Closes #5", 0]]);
});

test("a pick is chosen, taken back by tapping it again, and graded only when Check is pressed", async () => {
  const { pickRun } = await import("../../dist/map-brief-model.js");
  const run = pickRun(1);
  assert.equal(run.ready(), false, "nothing picked: Check is off");
  run.tap(0);
  assert.equal(run.picked(), 0);
  assert.equal(run.ready(), true);
  run.tap(1);
  assert.equal(run.picked(), 1, "another option replaces the pick");
  run.tap(1);
  assert.equal(run.picked(), null, "tapping it again takes it back");
  assert.equal(run.ready(), false);
  assert.equal(run.grade(), null, "no answer without a pick");
  run.tap(0);
  assert.deepEqual(run.grade(), { right: false, key: 1 });
  assert.equal(run.answered(), true);
  run.tap(1);
  assert.equal(run.picked(), 0, "an answered check is final");
  const right = pickRun(1);
  right.tap(1);
  assert.deepEqual(right.grade(), { right: true, key: 1 });
});

const links = [{ id: "a-b", from: "a", to: "b" }, { id: "c-b", from: "c", to: "b" }, { id: "a-x", from: "a", to: "x" }];

test("the order slots fill by tap in order, a tap on a filled part takes it back, and Check waits for every slot", async () => {
  const { orderRun } = await import("../../dist/map-brief-model.js");
  const run = orderRun(["a", "b", "c"], links);
  run.tap("b");
  run.tap("a");
  assert.deepEqual(run.picked(), ["b", "a"]);
  assert.equal(run.ready(), false);
  run.tap("b");
  assert.deepEqual(run.picked(), ["a"], "taking back leaves the others in their order");
  run.tap("b");
  run.tap("c");
  assert.deepEqual(run.picked(), ["a", "b", "c"]);
  assert.equal(run.ready(), true);
  run.tap("x");
  assert.deepEqual(run.picked(), ["a", "b", "c"], "no slot is left for a fourth");
});

test("a wrong order names the parts out of place; the right one replays the key along the links, a link backwards when it runs against the key", async () => {
  const { orderRun } = await import("../../dist/map-brief-model.js");
  const wrong = orderRun(["a", "b", "c"], links);
  assert.equal(wrong.grade(), null, "not graded before every slot is full");
  for (const id of ["a", "c", "b"]) wrong.tap(id);
  assert.deepEqual(wrong.grade(), { right: false, wrong: ["c", "b"] });
  assert.equal(wrong.answered(), true);
  wrong.tap("a");
  assert.deepEqual(wrong.picked(), ["a", "c", "b"], "an answered check is final");
  assert.deepEqual(wrong.replay(), [["a-b", false], ["c-b", true]]);
  const right = orderRun(["a", "b", "c"], links);
  for (const id of ["a", "b", "c"]) right.tap(id);
  assert.deepEqual(right.grade(), { right: true, wrong: [] });
});

test("a chapter is complete when its last step was seen and its check answered, right or wrong", () => {
  let fired = 0;
  const gate = chapterGate([step("Where"), step("Your turn", { check: { kind: "pick" } })], () => fired++);
  gate.sawLast();
  assert.equal(fired, 0, "the check is not answered yet");
  assert.equal(gate.done(), false);
  gate.answered();
  assert.equal(fired, 1);
  gate.answered();
  gate.sawLast();
  assert.equal(fired, 1, "it tells once");
  // Answered first, then seen: the same.
  let again = 0;
  const other = chapterGate([step("Your turn", { check: { kind: "order" } })], () => again++);
  other.answered();
  assert.equal(again, 0, "the last step was not seen");
  other.sawLast();
  assert.equal(again, 1);
});

test("a chapter with no check is complete once its last step is seen, and leaving earlier completes nothing", () => {
  let fired = 0;
  const gate = chapterGate([step("Where"), step("Now")], () => fired++);
  assert.equal(fired, 0);
  assert.equal(gate.done(), false);
  gate.sawLast();
  assert.equal(fired, 1);
  assert.equal(gate.done(), true);
});

test("the Ratify step that ends the last chapter is no part of the story: the gate and the also-touched lines key on the step before it", () => {
  const also = [{ part: "hook", line: "A wording change.", flags: [] }];
  const b = brief({ also, chapters: [chapter("Fog", "Before", "Now")] });
  const played = [...playlist(b, 0, false), step("Ratify")];
  const story = storySteps(played);
  assert.deepEqual(story.map((s) => s.k), ["Before", "Now"]);
  assert.deepEqual(alsoAt(b, 0, 1, story.length).lines, also, "the last story step carries them");
  assert.deepEqual(alsoAt(b, 0, 2, story.length), none, "the Ratify step does not");
  // Reading the last story step completes the chapter; the Ratify step is never needed.
  let fired = 0;
  const gate = chapterGate(story, () => fired++);
  gate.sawLast();
  assert.equal(fired, 1);
});

test("opening another chapter over an open one leaves the open one's step where it was", () => {
  const player = briefPlayer({ scrubbed: () => false, backToNow: () => {} });
  player.open("/p", 7, 0);
  player.go(1, 5);
  player.open("/p", 7, 1);
  assert.equal(player.current().step, 0);
  player.open("/p", 7, 0);
  assert.equal(player.current().step, 1, "the first chapter continues where it was left");
});

test("a step list that shrinks under the played step keeps the brief open on its new last step", () => {
  const player = briefPlayer({ scrubbed: () => false, backToNow: () => {} });
  player.open("/p", 7, 0);
  player.go(3, 5);
  player.clamp(5);
  assert.equal(player.current()?.step, 3, "a list as long leaves the step where it is");
  // The Ratify step, brought only by the review, goes once the review is done with nothing to say.
  player.clamp(3);
  assert.equal(player.current()?.step, 2);
  player.clamp(0);
  assert.equal(player.current()?.step, 2, "an empty list is no list to clamp to");
});

test("only the latest request is wanted: a later one, or a cancel, drops the earlier", () => {
  const request = latestRequest();
  const first = request.begin();
  assert.equal(first(), true);
  const second = request.begin();
  assert.equal(first(), false, "a later request supersedes it");
  assert.equal(second(), true);
  request.cancel();
  assert.equal(second(), false, "a close drops the one in flight");
});

test("only the latest request's reply applies: an earlier one that comes after it is dropped", async () => {
  const reply = latestReplies();
  const applied = [];
  /** @type {(got: string) => void} */
  let first = () => {};
  /** @type {(got: string) => void} */
  let second = () => {};
  const asked = (/** @type {(resolve: (got: string) => void) => void} */ keep) => new Promise(keep);
  const done = [
    reply(asked((resolve) => (first = resolve)), (got) => applied.push(got)),
    reply(asked((resolve) => (second = resolve)), (got) => applied.push(got)),
  ];
  second("done");
  first("reviewing");
  await Promise.all(done);
  assert.deepEqual(applied, ["done"], "the stale reply does not overwrite the newer one");
});

test("an open waiting on its write opens the brief once it is stored, stops on a failure, a quiet PR or one gone, and waits otherwise", () => {
  const pr = (brief) => ({ number: 7, title: "Fog", head: "aaa", brief });
  const info = (extra) => ({ stale: false, writing: false, chapters: [], quiet: false, ...extra });
  assert.equal(awaitedWrite(pr(info({ chapters: ["Fog"] }))), "open");
  assert.equal(awaitedWrite(pr(info({ writing: true }))), "wait");
  assert.equal(awaitedWrite(pr(info({ chapters: ["Fog"], writing: true }))), "wait", "rewritten");
  // The map drawn from before the write started: an older brief, or none yet.
  assert.equal(awaitedWrite(pr(info({ chapters: ["Fog"], stale: true }))), "wait");
  assert.equal(awaitedWrite(pr(null)), "wait");
  assert.equal(awaitedWrite(pr(info({ failed: true }))), "stop");
  assert.equal(awaitedWrite(pr(info({ chapters: ["Fog"], stale: true, failed: true }))), "stop");
  assert.equal(awaitedWrite(pr(info({ quiet: true }))), "stop");
  assert.equal(awaitedWrite(undefined), "stop", "no longer ready");
  // Without "on" (#1487) only a write he asked for is coming: one nobody runs ends the wait.
  for (const consent of /** @type {const} */ (["ask", "off"])) {
    assert.equal(awaitedWrite(pr(info({ chapters: ["Fog"], stale: true })), true, consent), "stop");
    assert.equal(awaitedWrite(pr(null), true, consent), "stop");
    assert.equal(awaitedWrite(pr(info({ writing: true, asked: true })), true, consent), "wait");
    assert.equal(awaitedWrite(pr(info({ chapters: ["Fog"] })), true, consent), "open");
  }
  // A Since you read story (#497) opens once it is stored, while the full brief is still of the older head; an open of the full brief waits for it.
  const story = info({ chapters: ["Fog"], stale: true, since: "Since" });
  assert.equal(awaitedWrite(pr(story)), "open");
  assert.equal(awaitedWrite(pr(story), true), "wait");
  // The full brief is written after the story: the story opens meanwhile.
  assert.equal(awaitedWrite(pr({ ...story, writing: true })), "open");
  assert.equal(awaitedWrite(pr({ ...story, writing: true }), true), "wait");
});

// Copy for the agent (#493): the prompt code writes for each item kind, which stands alone for any agent.
const risky = step("Could break", {
  h: "Fog could clear early",
  b: "A push with <b>no read</b> clears it.",
  on: ["fog"],
  risks: [{ part: "fog", trigger: "A second push lands before the read.", check: "Push twice and open the map." }],
  cites: [{ from: "DIFF", quote: "entries.clear()" }],
});
const fileLine = /[\w.-]+\.\w+:\d+/;

test("a Could break step copies as a prompt: the PR and its branch, the step, its risks, its citations and its lit parts' changed files", () => {
  const prompt = agentPrompt(12, "fog-fix", { of: "step", step: risky, files: ["server/src/fog.rs", "server/src/pr_briefs.rs"] });
  assert.equal(
    prompt,
    [
      "In PR #12 (branch fog-fix), the brief warns this could break. Check whether it does, fix it if so, and tell me what you changed.",
      "Could break: Fog could clear early",
      "A push with no read clears it.",
      "- fog: A second push lands before the read. To see it: Push twice and open the map.",
      "It rests on:",
      '- DIFF: "entries.clear()"',
      "Changed files of the parts it lights:",
      "- server/src/fog.rs",
      "- server/src/pr_briefs.rs",
    ].join("\n"),
  );
  assert.doesNotMatch(prompt, fileLine, "no file:line");
  assert.equal(agentPrompt(12, null, { of: "step", step: { ...risky, cites: [] }, files: [] }).split("\n")[0].startsWith("In PR #12, the brief"), true, "a merged PR has no branch");
  assert.doesNotMatch(agentPrompt(12, null, { of: "step", step: { ...risky, cites: [] }, files: [] }), /It rests on|Changed files/, "an empty section is left out");
});

// The step on the map and the copied prompt say a risk alike: its trigger ends before "To see it:" (#1500).
test("a risk's trigger ends with one end mark before To see it, on the map and in the copied prompt", async () => {
  const { El, fakeDocument } = await import("./dom.mjs");
  globalThis.document = fakeDocument({ body: new El("body") });
  const { stepNode } = await import("../../dist/map-brief.js");
  const view = /** @type {import("../../dist/map.js").MapView} */ (/** @type {unknown} */ ({ project: "/p", doc: { parts: [{ id: "fog", name: "Fog" }], laws: [] }, scrub: null }));
  const rows = [
    ["A second push lands", "A second push lands. To see it:"],
    ["A second push lands.", "A second push lands. To see it:"],
    ["Does a push land?", "Does a push land? To see it:"],
    ["A push lands!", "A push lands! To see it:"],
    ["It says “read.”", "It says “read.” To see it:"],
    ["A push lands. ", "A push lands. To see it:"],
    ["A push lands.\n", "A push lands. To see it:"],
    ["A push lands ", "A push lands. To see it:"],
    ["A push lands…", "A push lands… To see it:"],
    ['It says "read."', 'It says "read." To see it:'],
    ["It says 'read.'", "It says 'read.' To see it:"],
    ["It says ‘read.’", "It says ‘read.’ To see it:"],
    ["(A push lands.)", "(A push lands.) To see it:"],
    ["[A push lands.]", "[A push lands.] To see it:"],
    ["It runs `git add .`", "It runs `git add .` To see it:"],
    ["(It says “read.”)", "(It says “read.”) To see it:"],
    ["It runs `clear()`", "It runs `clear()`. To see it:"],
    ["", "To see it:"],
    [" \n", "To see it:"],
  ];
  for (const [trigger, said] of rows) {
    const at = { ...risky, risks: [{ part: "fog", trigger, check: "Push twice." }] };
    const drawn = /** @type {any} */ (stepNode(view, at, 7)).find("li").map((li) => li.textContent);
    assert.deepEqual(drawn, [`Fog: ${said} Push twice.`], trigger);
    const prompt = agentPrompt(12, null, { of: "step", step: at, files: [] });
    assert.ok(prompt.includes(`\n- fog: ${said} Push twice.\n`), prompt);
  }
});

test("a not-confirmed step adds its reasons, without the mark's own words", () => {
  const now = step("Now", { h: "Reads move to the new head", b: "The read carries over.", cites: [{ from: "PR", quote: "carries the read over" }], flags: ["claim check: the quote is not in the diff", "not confirmed from the facts"] });
  const prompt = agentPrompt(12, null, { of: "step", step: now, files: ["server/src/fog.rs"] });
  assert.equal(
    prompt,
    [
      "In PR #12, the brief says this, but its checks could not confirm it from the facts. Check it against the code, fix what is wrong, and tell me what you changed.",
      "Now: Reads move to the new head",
      "The read carries over.",
      "Why it is not confirmed:",
      "- claim check: the quote is not in the diff",
      "It rests on:",
      '- PR: "carries the read over"',
      "Changed files of the parts it lights:",
      "- server/src/fog.rs",
    ].join("\n"),
  );
  assert.doesNotMatch(prompt, /not confirmed from the facts/);
  assert.match(agentPrompt(12, null, { of: "step", step: { ...risky, flags: ["risk names no law"] }, files: [] }), /warns this could break[\s\S]*Why it is not confirmed:\n- risk names no law/, "a not-confirmed Could break step keeps its lead and adds its reasons");
});

test("a not-confirmed decision and the No part group copy as prompts too", () => {
  assert.equal(
    agentPrompt(12, "fog-fix", { of: "decision", text: "Briefs are kept per project.", flags: ["not confirmed from the facts", "the diff keeps one store"] }),
    [
      "In PR #12 (branch fog-fix), this PR declares a decision the checks could not confirm from the facts. Check it against the code, correct it or say why it holds, and tell me what you changed.",
      "Decided: Briefs are kept per project.",
      "Why it is not confirmed:",
      "- the diff keeps one store",
    ].join("\n"),
  );
  const prompt = agentPrompt(12, "fog-fix", { of: "no-part", files: ["scripts/new.sh", "tools/x.py"] });
  assert.equal(
    prompt,
    [
      "In PR #12 (branch fog-fix), these changed files belong to no part of the map (system-map.json). Assign these files to a part, or ignore them, and tell me what you changed.",
      "- scripts/new.sh",
      "- tools/x.py",
    ].join("\n"),
  );
  assert.doesNotMatch(prompt, fileLine, "no file:line");
});

test("See the code of a Since you read story asks for the diff from the head it was read at, the full brief's from the PR's base (#497)", () => {
  const brief = /** @type {import("../../dist/types.js").BriefView["brief"]} */ ({ version: 1, pr: 7, head: "bbb", written_at: 1, stale: false, model: "opus", brief: { title: "Fog", overview: [], chapters: [], also: [] } });
  assert.deepEqual(diffArgs("/p", { brief, partial: false }), { project: "/p", number: 7, head: "bbb", title: "Fog" });
  assert.deepEqual(diffArgs("/p", { brief, partial: false, landed: "ccc" }), { project: "/p", number: 7, head: "bbb", title: "Fog", landed: "ccc" });
  assert.deepEqual(diffArgs("/p", { brief, partial: false, since: "aaa" }), { project: "/p", number: 7, head: "bbb", title: "Fog", base: "aaa" });
});

// #548: the brief draws its step again on every map draw, resize and explanations toggle. Each draw stops watching the marks of the
// draw before, so a drag of the window's edge leaves one seen-watcher per mark, not one per draw.
test("drawing a step again, as a resize does, keeps one seen-watcher per not-confirmed mark", async () => {
  const { fakeDocument } = await import("./dom.mjs");
  const observers = [];
  // A stand-in for the browser's observer, typed as any at this boundary.
  globalThis.IntersectionObserver = /** @type {any} */ (
    class {
      constructor() {
        observers.push(this);
      }
      observe() {}
      disconnect() {
        this.gone = true;
      }
    }
  );
  globalThis.document = fakeDocument();
  const { stepNode } = await import("../../dist/map-brief.js");
  // A view with only what a step's words read: no map is drawn.
  const view = /** @type {import("../../dist/map.js").MapView} */ (/** @type {unknown} */ ({ project: "/p", doc: { parts: [], laws: [] }, scrub: null }));
  const flagged = step("Now", { flags: ["claim check: the quote is not in the diff", "not confirmed from the facts"] });
  const live = () => observers.filter((o) => !o.gone).length;
  stepNode(view, flagged, 7);
  assert.equal(live(), 1);
  for (let i = 0; i < 20; i++) stepNode(view, flagged, 7);
  assert.equal(live(), 1, "the watchers of the draws before are stopped");
  // The next step has no mark: the one before is not watched on.
  stepNode(view, step("Before"), 7);
  assert.equal(live(), 0);
});

// The Map text review in Ratify (#645, spec #634 "Ratify's display"): a flagged row carries the not-confirmed mark, an unflagged one shows
// nothing, Accept stays, and Ratify's head holds the review's line beside the map check's.
test("a flagged Ratify row carries the not-confirmed mark beside Accept, and Ratify's head says the review beside the map check (#645)", async () => {
  const { fakeDocument } = await import("./dom.mjs");
  globalThis.IntersectionObserver = /** @type {any} */ (class { observe() {} disconnect() {} });
  globalThis.document = fakeDocument();
  const { hintOf } = await import("../../dist/dom.js");
  const { stepNode } = await import("../../dist/map-brief.js");
  const { setPlaying, setReview, steps, player } = await import("../../dist/map-brief-player.js");
  const view = /** @type {import("../../dist/map.js").MapView} */ (/** @type {unknown} */ ({ project: "/p", doc: { parts: [], laws: [] }, scrub: null }));
  const stored = { version: 1, pr: 7, head: "bbb", written_at: 1, stale: false, model: "opus", map_problems: ["stray.ts is tracked but no part owns it"], brief: brief({ chapters: [chapter("Fog", "Now")] }) };
  const rows = [
    { pr: 7, kind: "part", id: "server", text: "Server", change: "edited", status: "not-yet", detail: null },
    { pr: 7, kind: "link", id: "server-ui", text: "Server to UI", change: "added", status: "not-yet", detail: null },
  ];
  const owned = (problem) => ({ problem, owners: [{ kind: "part", id: "server" }, { kind: "law", id: "server-ui" }] });
  const cases = [[], [
    owned("server/a.ts is tracked but no part owns it"),
    owned("server/b.ts is tracked but no part owns it"),
    { problem: "client/c.ts is tracked but no part owns it", owners: [] },
  ]];
  for (const loosenings of cases) {
    setPlaying(/** @type {any} */ ({ brief: { ...stored, loosenings }, partial: false }), null, /** @type {any} */ (rows));
    setReview({ head: "bbb", state: "done", checked: 2, flagged: 1, line: null, left_out: 0, still_true: [], changed: true, items: [
      { id: "part:server/purpose", verdict: "overreach", why: "It also writes the page.", summary: null, cites: ["server/src/lib.rs:41"], flagged: true },
      { id: "link:server-ui/reason", verdict: "supported", why: "", summary: null, cites: [], flagged: false },
    ] });
    player.open("/p", 7, 0);
    const ratify = steps().at(-1);
    assert.equal(ratify?.k, "Ratify");
    const node = /** @type {any} */ (stepNode(view, /** @type {any} */ (ratify), 7));
    const [head] = node.find("div").filter((each) => each.className === "ratify-head");
    assert.ok(head, "Ratify has a head");
    const lines = head.childNodes.filter((line) => line.tag);
    const [part, link] = node.find("li").filter((each) => each.className === "ratify-row");
    const marks = (row) => row.find("button").filter((button) => button.text === "not confirmed from the facts");
    assert.equal(marks(part).length, 1, "the flagged row carries the mark");
    assert.equal(marks(link).length, 0, "an unflagged row shows nothing");
    const accept = part.find("button").find((button) => button.text === "Accept");
    assert.equal(accept?.disabled ?? false, false, "Accept stays enabled on a flagged row");
    const loosened = (row) => row.find("button").find((button) => button.text === "made the check pass");
    assert.equal(loosened(link), undefined, "the same id with another kind does not own the loosening");
    if (loosenings.length) {
      const mark = loosened(part);
      assert.ok(mark, "the owning row has a mark beside the review flag");
      const hint = hintOf(mark);
      assert.equal(hint?.getAttribute("role"), "tooltip");
      assert.equal(hint?.textContent, "server/a.ts is tracked but no part owns it\nserver/b.ts is tracked but no part owns it");
    } else {
      assert.equal(loosened(part), undefined);
    }
    assert.deepEqual(lines.map((line) => line.className), ["ratify-review", "ratify-check", ...(loosenings.length ? ["ratify-loosening"] : [])], "the head lines in order");
    assert.equal(lines[0].text, "Map text review: 2 checked, 1 flagged");
    if (loosenings.length) assert.equal(lines[2]?.text, "The map change made the check pass: client/c.ts is tracked but no part owns it");
    player.close();
  }
});

test("the Ratify step shows while the review runs, with nothing to ratify (#645)", async () => {
  const { setPlaying, setReview, steps, player } = await import("../../dist/map-brief-player.js");
  const stored = { version: 1, pr: 7, head: "bbb", written_at: 1, stale: false, model: "opus", brief: brief({ chapters: [chapter("Fog", "Now")] }) };
  setPlaying(/** @type {any} */ ({ brief: stored, partial: false }), null, []);
  player.open("/p", 7, 0);
  setReview(null);
  assert.deepEqual(steps().map((s) => s.k), ["Now"]);
  setReview({ head: "bbb", state: "reviewing", checked: 0, flagged: 0, line: null, left_out: 0, still_true: [], changed: true, items: [] });
  assert.deepEqual(steps().map((s) => s.k), ["Now", "Ratify"]);
  player.close();
});

// #698: a review whose only items are still-true ones brings the Ratify step by a flag or a failure, and loses it when it runs again.
// Run again is pressed on the drawn step and its answer comes back through the page's own reply path (`startReview`, `reviewed`). The
// redraw it ends in, `show` with its clamp and dots, needs the drawn map (`currentMap`), which the stand-in DOM cannot draw, so the clamp is
// called here as `show` calls it first and the test checks the step list `steps()` it draws from; the dots are not drawn.
test("on a still-true-only PR the Ratify step follows the review's state while the brief is open, and the player's clamp keeps the brief on its new last step (#698)", async () => {
  const { El, fakeDocument, tauri } = await import("./dom.mjs");
  const calls = [];
  // The server's answer to Run again on a still-true-only head with no flag: its running review shows nothing.
  tauri(calls, () => null);
  globalThis.IntersectionObserver = /** @type {any} */ (class { observe() {} disconnect() {} });
  globalThis.document = fakeDocument({ body: new El("body") });
  const { stepNode } = await import("../../dist/map-brief.js");
  const { mapReview, setPlaying, setReview, steps, player } = await import("../../dist/map-brief-player.js");
  const view = /** @type {import("../../dist/map.js").MapView} */ (/** @type {unknown} */ ({ project: "/p", doc: { parts: [], laws: [] }, scrub: null }));
  const stored = { version: 1, pr: 7, head: "bbb", written_at: 1, stale: false, model: "opus", brief: brief({ chapters: [chapter("Fog", "Now")] }) };
  setPlaying(/** @type {any} */ ({ brief: stored, partial: false }), null, []);
  const only = (state, still_true = [], line = null) => ({ head: "bbb", state, checked: 0, flagged: 0, line, left_out: 0, still_true, items: [], changed: false });
  const flag = { id: "part:server/purpose", verdict: "overreach", why: "It writes.", cites: [], name: "Server purpose", text: "Serves.", ratify_id: "part:server/purpose@abc", decided: false };
  player.open("/p", 7, 0);
  // A failed review's Ratify step is the last step, and the brief is on it.
  setReview(/** @type {any} */ (only("failed", [], "the run timed out")));
  assert.deepEqual(steps().map((s) => s.k), ["Now", "Ratify"]);
  player.go(1, steps().length);
  assert.equal(player.current()?.step, 1);
  // Run again, pressed on the step as drawn.
  const node = /** @type {any} */ (stepNode(view, /** @type {any} */ (steps().at(-1)), 7));
  const again = node.find("button").find((button) => button.text === "Run again");
  assert.ok(again, "the failed review offers Run again");
  again.listeners.click();
  await new Promise((done) => setTimeout(done, 20));
  assert.deepEqual(calls.map(([command, args]) => [command, args?.number]), [["map_review_start", 7]]);
  assert.equal(mapReview(), null, "the answer was applied");
  // The step goes, and the brief stays open on its new last step.
  assert.deepEqual(steps().map((s) => s.k), ["Now"]);
  player.clamp(steps().length);
  assert.equal(player.current()?.step, 0);
  // It ends with a flag (read again on `map-landed`): the step comes back with the flag as its row.
  setReview(/** @type {any} */ (only("done", [flag])));
  assert.deepEqual(steps().map((s) => s.k), ["Now", "Ratify"]);
  // Running again with that flag kept, done with no flag, or with only a flag decided before: no step.
  setReview(/** @type {any} */ (only("reviewing", [{ ...flag, decided: true }])));
  assert.deepEqual(steps().map((s) => s.k), ["Now"]);
  setReview(/** @type {any} */ (only("done")));
  assert.deepEqual(steps().map((s) => s.k), ["Now"]);
  setReview(/** @type {any} */ (only("done", [{ ...flag, decided: true }])));
  assert.deepEqual(steps().map((s) => s.k), ["Now"]);
  player.close();
});

test("a Still true? row decided while the brief plays stays drawn, decided, with its overturn's note; one decided before is not shown (#698)", async () => {
  const { El, fakeDocument, tauri } = await import("./dom.mjs");
  const calls = [];
  tauri(calls);
  globalThis.IntersectionObserver = /** @type {any} */ (class { observe() {} disconnect() {} });
  globalThis.document = fakeDocument({ body: new El("body") });
  const { stepNode } = await import("../../dist/map-brief.js");
  const { setPlaying, setReview, steps, player } = await import("../../dist/map-brief-player.js");
  const view = /** @type {import("../../dist/map.js").MapView} */ (/** @type {unknown} */ ({ project: "/p", doc: { parts: [], laws: [] }, scrub: null }));
  const stored = { version: 1, pr: 7, head: "bbb", written_at: 1, stale: false, model: "opus", brief: brief({ chapters: [chapter("Fog", "Now")] }) };
  const flag = { id: "part:server/purpose", verdict: "overreach", why: "It writes.", cites: [], name: "Server purpose", text: "Serves.", ratify_id: "part:server/purpose@abc", decided: false };
  const review = { head: "bbb", state: "done", checked: 0, flagged: 0, line: null, left_out: 0, items: [], still_true: [flag], changed: false };
  const decided = { ...review, still_true: [{ ...flag, decided: true }] };
  const rows = (node) => node.find("li").filter((each) => each.className === "ratify-row");
  setPlaying(/** @type {any} */ ({ brief: stored, partial: false }), null, []);
  setReview(/** @type {any} */ (review));
  player.open("/p", 7, 0);
  // Its only row, overturned, with no clipboard to copy to.
  const [row] = rows(/** @type {any} */ (stepNode(view, /** @type {any} */ (steps().at(-1)), 7)));
  row.find("button").find((button) => button.text === "Overturn").listeners.click();
  await new Promise((done) => setTimeout(done, 20));
  assert.deepEqual(calls.filter(([command]) => command === "ratify_set").map(([, args]) => [args.kind, args.id, args.state]), [["still-true", flag.ratify_id, "overturned"]]);
  assert.equal(flag.decided, false, "the review as read is not changed");
  // The review read again says it is decided: the step stays, the row shows its decision, and the prompt waits to be copied by hand.
  setReview(/** @type {any} */ (decided));
  assert.deepEqual(steps().map((s) => s.k), ["Now", "Ratify"]);
  const node = /** @type {any} */ (stepNode(view, /** @type {any} */ (steps().at(-1)), 7));
  const [kept] = rows(node);
  assert.ok(kept, "the decided row is still drawn");
  assert.deepEqual(kept.find("span").filter((span) => span.className === "ratify-mark done").map((span) => span.text), ["Overturned"]);
  const [note] = node.find("div").filter((each) => each.className === "ratify-note");
  assert.ok(note, "the overturn's note is drawn");
  assert.match(note.find("textarea")[0]?.value ?? "", /I overturn the map text part:server\/purpose: “Serves\.”/);
  player.close();
  // Opened again, the flag decided before is not shown, and brings no step.
  setPlaying(/** @type {any} */ ({ brief: stored, partial: false }), null, []);
  setReview(/** @type {any} */ (decided));
  player.open("/p", 7, 0);
  assert.deepEqual(steps().map((s) => s.k), ["Now"]);
  player.close();
});

// Ratify on its own (#963): the PR panel's Map changes and a decision play the Ratify step alone, with its head's
// lines as at the end of the last chapter, which still ends with it. It lights the parts the whole brief lights and reads no chapter.
test("Ratify alone shows only the Ratify step, with the head's lines when the brief brings them; the last chapter still ends with Ratify", async () => {
  const { RATIFY_ALONE } = await import("../../dist/map-brief-model.js");
  const { gateOf, setPlaying, setReview, steps, player } = await import("../../dist/map-brief-player.js");
  const two = brief({ overview: [step("Where", { on: ["hook"] })], chapters: [chapter("Fog", "Now"), { ...chapter("Laws", "Before", "Could break"), steps: [step("Before", { on: ["server"] }), step("Could break", { on: ["server", "ui"] })] }] });
  const row = { pr: 9, kind: "part", id: "server", text: "Server", change: "edited", status: "not-yet", detail: null };
  const ratified = { ...row, id: "ui", status: "ratified" };
  const guard = { parts: ["server"], laws: [] };
  /** @type {[string, { chapter: number; rows?: any[]; guard?: any; problems?: string[]; mapLoosening?: string }, [string, string][]][]} */
  const cases = [
    ["alone, with a row to ratify", { chapter: RATIFY_ALONE, rows: [row] }, [["Ratify", "Accept or overturn"]]],
    // No map is drawn here, so nothing says the project uses laws (#1273); `pr-panel.test.mjs` plays it on a map.
    ["alone, with a Guard with a law no map lets show", { chapter: RATIFY_ALONE, rows: [ratified], guard }, []],
    ["alone, with the head's lines and nothing to ratify", { chapter: RATIFY_ALONE, problems: ["stray.ts is tracked but no part owns it"] }, [["Ratify", "The map at this head"]]],
    ["alone, with a map-level loosening and no rows", { chapter: RATIFY_ALONE, mapLoosening: "The src import has no link" }, [["Ratify", "The map at this head"]]],
    ["alone, with nothing to show", { chapter: RATIFY_ALONE, rows: [ratified] }, []],
    // Played after Ratify alone, the first chapter opened still carries the overview.
    ["the last chapter ends with Ratify", { chapter: 1, rows: [row], guard }, [["Where", "Where"], ["Before", "Before"], ["Could break", "Could break"], ["Ratify", "Accept or overturn"]]],
    ["another chapter has none", { chapter: 0, rows: [row] }, [["Now", "Now"]]],
  ];
  for (const [name, { chapter: at, rows = [], guard: offer = null, problems, mapLoosening }, want] of cases) {
    const stored = { version: 1, pr: 9, head: "bbb", written_at: 1, stale: false, model: "opus", guard: offer, ...(problems ? { map_problems: problems } : {}), loosenings: mapLoosening ? [{ problem: mapLoosening, owners: [] }] : [], brief: two };
    setPlaying(/** @type {any} */ ({ brief: stored, partial: false }), null, /** @type {any} */ (rows));
    setReview(null);
    player.open("/p", 9, at);
    const got = steps();
    assert.deepEqual(got.map((s) => [s.k, s.h]), want, name);
    if (at === RATIFY_ALONE && got.length) {
      assert.deepEqual(got[0].on, ["hook", "server", "ui"], `${name}: it lights the parts the brief lights`);
      assert.equal(gateOf(), null, `${name}: it reads no chapter`);
    }
    player.close();
  }
});

test("a flagged map text's copy for the agent names the item in system-map.json and gives the review's why (#645)", () => {
  const flags = ["Purpose (overreach): It also writes the page. See server/src/lib.rs:41."];
  const prompt = agentPrompt(7, "map-text", { of: "map-text", kind: "part", id: "server", flags });
  assert.match(prompt, /^In PR #7 \(branch map-text\), the map text review flagged the part server's text in system-map\.json/);
  assert.match(prompt, /Check it against the code, correct the map or say why it holds, and tell me what you changed\./);
  assert.match(prompt, /\nWhy it is not confirmed:\n- Purpose \(overreach\): It also writes the page\. See server\/src\/lib\.rs:41\.$/);
});

test("a short brief plays its one step, the map in this PR with its counts, then Ratify, and is read to its end on that step", async () => {
  const { ratifyStep } = await import("../../dist/ratify.js");
  const { stepLine } = await import("../../dist/explanations.js");
  // The short brief as the server stores it (#644), its frozen sample.
  const stored = JSON.parse(readFileSync("understanding/tests/fixtures/stored/pr-brief-v11/stored-brief-short.json", "utf8"));
  const own = playlist(stored.brief, 0, false);
  /** @type {import("../../dist/types.js").RatifyRow} */
  const row = { pr: 644, kind: "part", id: "beta", text: "Beta", change: "added", status: "not-yet", detail: null };
  const ratify = ratifyStep([row], [...new Set(own.flatMap((s) => s.on))], false, true);
  const list = [...own, ratify];
  assert.deepEqual(list.map((s) => [s.k, s.h]), [["Where", "The map in this PR"], ["Ratify", "Accept or overturn"]]);
  assert.equal(list[0].b, "1 part added, 1 link added.");
  assert.deepEqual(list[0].on, ["alpha", "beta"], "it lights the parts the Map diff marks");
  assert.deepEqual(ratify.on, ["alpha", "beta"], "and Ratify keeps them lit");
  assert.equal(stepLine(list[0]), "Where this change sits on your map.");
  // Its story is the one step: seeing it reads the chapter, as for any brief with no check.
  let read = 0;
  const gate = chapterGate(storySteps(list), () => read++);
  gate.sawLast();
  assert.equal(read, 1);
});

test("a brief opens the zones holding what it lights, its hops' ends and every Map diff mark, and draws exactly its hops' links, the diff's tagged ones and those a Ratify row names (spec #834)", () => {
  // srv holds server and install, win sheet and hook, etc a and b; page stands alone and agents is an actor.
  const zoneOf = { server: "srv", install: "srv", sheet: "win", hook: "win", a: "etc", b: "etc" };
  const doc = {
    links: [
      { id: "page-server", from: "page", to: "server" }, { id: "install-sheet", from: "install", to: "sheet" }, { id: "hook-page", from: "hook", to: "page" },
      { id: "a-b", from: "a", to: "b" }, { id: "server-install", from: "server", to: "install" }, { id: "agents-page", from: "agents", to: "page" },
    ],
    laws: [{ id: "hook-law", on: "hook" }, { id: "ab-law", on: "a-b" }, { id: "is-law", on: "install-sheet" }],
  };
  const none = { parts: [], links: [], marks: [] };
  const diff = (extra) => ({ parts: {}, lines: [], laws: {}, ...extra });
  /** @type {[string, any, any, { open: string[]; exact: string[] }][]} */
  const cases = [
    ["nothing lit, no diff", none, null, { open: [], exact: [] }],
    ["a part a step lights", { ...none, parts: ["install", "page"] }, null, { open: ["srv"], exact: [] }],
    ["a hop across zones opens its ends' zones", { ...none, links: ["hook-page"] }, null, { open: ["win"], exact: ["hook-page"] }],
    ["a hop inside one zone", { ...none, links: ["server-install"] }, null, { open: ["srv"], exact: ["server-install"] }],
    ["a diff's edited part", none, diff({ parts: { sheet: "edited" } }), { open: ["win"], exact: [] }],
    ["a diff's line, drawn exactly", none, diff({ lines: [{ ends: ["a", "b"], change: "added" }] }), { open: ["etc"], exact: ["a-b"] }],
    ["a diff's law on a part", none, diff({ laws: { "hook-law": "added" } }), { open: ["win"], exact: [] }],
    ["Ratify rows' marks", { ...none, marks: ["part:a", "line:install|sheet", "zone:srv", "actor:agents"] }, null, { open: ["etc", "srv", "win"], exact: ["install-sheet"] }],
    // A law on a link inside one zone has no line at rest to carry its diamond, so its link is drawn exactly; one across zones rides its line.
    ["a Ratify row's law on a link inside one zone", { ...none, marks: ["law:ab-law"] }, null, { open: ["etc"], exact: ["a-b"] }],
    ["a diff's law on a link inside one zone", none, diff({ laws: { "ab-law": "edited" } }), { open: ["etc"], exact: ["a-b"] }],
    ["a Ratify row's law on a link across zones", { ...none, marks: ["law:is-law"] }, null, { open: ["srv", "win"], exact: [] }],
  ];
  for (const [name, needs, shown, want] of cases) {
    const got = briefZones(doc, zoneOf, shown, needs);
    assert.deepEqual({ open: [...got.open].sort(), exact: [...got.exact].sort() }, want, name);
  }
});
