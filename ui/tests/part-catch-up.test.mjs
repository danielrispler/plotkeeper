// The part catch-up on a part's sheet (spec danielrispler/plotkeeper#378, ticket #391): pure logic, run on the `tsc` output.
import { test } from "node:test";
import assert from "node:assert/strict";
import { awaitedCatchUp, changesLine, endWords, finishStream, fogActions, fogListLines, growStream, markWords, olderLine, sawStep, stageLabel, streamLine, streamOf, streamSettled, takeBetter } from "../../dist/map-catch-up.js";

/** @returns {import("../../dist/types.js").CatchUpOffer} */
const catchUp = (extra = {}) => ({ kind: "catch-up", ready: false, writing: false, failed: false, ...extra });

test("a fogged part's sheet shows its part catch-up as the main button and \"Mark as caught up\" as the second", () => {
  const actions = fogActions("thin", catchUp());
  assert.equal(actions.main.label, "Catch up");
  assert.deepEqual(actions.main.open, { kind: "catch-up" });
  assert.equal(actions.second, "Mark as caught up");
});

// The catch-up card (#636): a ready catch-up's button says how many steps its outline has; the card's eyebrow how many changes landed.
const outline = (n) => ({ title: "Store writes go atomic", steps: ["Where", "Before", "Now", "Must stay true"].slice(0, n).map((k) => ({ k, h: `${k} line` })) });

test("a ready catch-up's main button says how many steps it has, from its outline", () => {
  assert.equal(fogActions("thin", catchUp({ ready: true, outline: outline(4) })).main.label, "Catch up · 4 steps");
  assert.equal(fogActions("thin", catchUp({ ready: true, outline: outline(1) })).main.label, "Catch up · 1 step");
  assert.equal(fogActions("thin", catchUp({ ready: true, outline: outline(3) })).main.note, null);
});

test("a catch-up being written says the call that runs now on the card, and a failed one says to try again", () => {
  assert.equal(fogActions("thin", catchUp({ writing: true, stage: { kind: "checking" } })).main.note, "Checking claims…");
  assert.equal(fogActions("thin", catchUp({ writing: true, stage: { kind: "fixing", claims: 2 } })).main.label, "Catch up");
  assert.equal(fogActions("thin", catchUp({ failed: true })).main.note, "The last write failed; press to try again");
  assert.equal(fogActions("thin", catchUp({ failed: true, refused: "Not sent: the secret check failed." })).main.note, "Not sent: the secret check failed. Press to try again");
});

test("a catch-up that cannot be written says why in place of its note, and \"Mark as caught up\" stays", () => {
  const muted = fogActions("thin", catchUp({ failed: true, muted: "No Claude Code." }));
  assert.deepEqual([muted.main.label, muted.main.why, muted.main.note, muted.second], ["Catch up", "No Claude Code.", "No Claude Code.", "Mark as caught up"]);
  assert.equal(fogActions("thin", catchUp()).main.why, null);
});

test("the card's eyebrow says how many changes landed since the last catch-up", () => {
  assert.equal(changesLine(3), "3 changes since you caught up");
  assert.equal(changesLine(1), "1 change since you caught up");
});

// The older catch-up (#638): what "Read the one you have" says it covers, of the part's fog entries, oldest first.
test("the older catch-up's line says how many of the part's changes it covers and names each, a PR by its number, a push by its commit", () => {
  /** @returns {import("../../dist/types.js").FogEntry} */
  const fogged = (/** @type {string} */ commit, /** @type {number | null} */ pr) => ({ commit, strength: "thin", pr, why: ["paths"] });
  const entries = [fogged("a".repeat(40), 612), fogged("b".repeat(40), null), fogged("c".repeat(40), 630)];
  assert.equal(olderLine({ fog: ["a".repeat(40), "b".repeat(40)] }, entries), "Covers 2 of 3 changes: #612, bbbbbbb");
  assert.equal(olderLine({ fog: ["a".repeat(40)] }, entries.slice(0, 2)), "Covers 1 of 2 changes: #612");
});

test("a part fogged by one PR whose brief lights it offers that chapter instead, with \"Mark as caught up\" second", () => {
  const actions = fogActions("thick", { kind: "chapter", pr: 7, chapter: 1 });
  assert.match(actions.main.label, /#7/);
  assert.deepEqual(actions.main.open, { kind: "chapter", pr: 7, chapter: 1 });
  assert.equal(actions.second, "Mark as caught up");
});

test("a clear part offers neither, and a fogged part the server has not judged still offers \"Mark as caught up\"", () => {
  assert.deepEqual(fogActions(undefined, catchUp()), { main: null, second: null });
  assert.deepEqual(fogActions("thin", undefined), { main: null, second: "Mark as caught up" });
});

test("\"Writing…\" never blocks: the button stays pressable while the catch-up is written, and the open waits for it", () => {
  const writing = fogActions("thin", catchUp({ writing: true }));
  assert.equal(writing.main.why, null);
  assert.equal(writing.main.note, "Writing…");
  assert.equal(writing.second, "Mark as caught up");
  assert.equal(awaitedCatchUp(catchUp({ writing: true })), "wait");
  assert.equal(awaitedCatchUp(catchUp()), "stop", "neither stored nor being written: nothing is on its way");
  assert.equal(awaitedCatchUp(catchUp({ ready: true })), "open");
  assert.equal(awaitedCatchUp(catchUp({ failed: true })), "stop");
  assert.equal(awaitedCatchUp(undefined), "stop", "the part was cleared meanwhile");
  assert.match(fogActions("thin", catchUp({ failed: true })).main.note, /failed/i);
});

test("the waiting card says which call of the write runs, each label ending in an ellipsis (#450)", () => {
  assert.equal(stageLabel(undefined), "Writing…", "before the server reports a stage");
  assert.equal(stageLabel({ kind: "writing" }), "Writing…");
  assert.equal(stageLabel({ kind: "checking" }), "Checking claims…");
  assert.equal(stageLabel({ kind: "fixing", claims: 3 }), "Fixing 3 problems…");
  assert.equal(stageLabel({ kind: "fixing", claims: 1 }), "Fixing 1 problem…");
});

test("a long catch-up's full fog list names each PR by number and each direct push by its subject and commit, oldest first", () => {
  const lines = fogListLines([
    { commit: "0123456789abcdef", pr: 7, title: "Keep the order" },
    { commit: "fedcba9876543210", pr: null, title: "fix pushed to main" },
  ]);
  assert.deepEqual(lines, ["#7 Keep the order", "fix pushed to main (fedcba9, no PR)"]);
});

test("a catch-up rewritten for a new fog list starts at its first step, while the same one reopens where it was left", async () => {
  const { briefPlayer } = await import("../../dist/map-brief-model.js");
  const { catchUpIds } = await import("../../dist/map-catch-up.js");
  const id = catchUpIds();
  const player = briefPlayer({ scrubbed: () => false, backToNow: () => {} });
  const old = id("/p", "team", "a", ["c1"]);
  assert.ok(old < 0, "no PR has its number");
  player.open("/p", old, 0);
  player.go(1, 4);
  player.go(1, 4);
  player.go(1, 4);
  player.close();
  player.open("/p", id("/p", "team", "a", ["c1"]), 0);
  assert.equal(player.current().step, 3, "the same catch-up reopens at the step left");
  player.close();
  player.open("/p", id("/p", "team", "a", ["c1", "c2"]), 0);
  assert.equal(player.current().step, 0, "the rewritten one starts over");
  assert.notEqual(id("/p", "team", "b", ["c1"]), old, "another part's has its own");
  assert.notEqual(id("/p", "mine", "a", ["c1"]), old, "the part of that id on the person's own map has its own");
});

// Read while it is written (#1229): words he has read change only when he asks, and only a settled story's end counts.
const page = (k, h = k, flags = []) => ({ k, h, b: "", on: [], hops: [], law: null, covered_by: null, list: [], risks: [], fig: null, check: null, cites: [], flags });
const story = (steps) => ({ brief: { chapters: [{ steps }] } });
/** @returns {import("../../dist/types.js").CatchUpDraft} */
const draft = (steps, stage = { kind: "writing" }, fixing = []) => /** @type {any} */ ({ started: 1, stage, fixing, catch_up: story(steps) });
const code = [page("What landed"), page("Where")];
const words = (stream) => stream.steps.map((step) => step.h);
const marks = (stream) => stream.steps.map((step) => (stream.marks.has(step) ? markWords(stream.marks.get(step)) : "-"));

test("a story's steps are added as they come, each marked with where its check stands, and code's pages have no mark", () => {
  const stream = streamOf(draft(code));
  assert.equal(streamLine(stream, 1).words, "Writing the next step…");
  assert.equal(streamLine(stream, 0).words, "Writing the story…");
  const first = stream.steps[0];
  growStream(stream, draft([...code, page("Before"), page("Now")]));
  assert.equal(stream.steps[0], first, "a page he reads is the same one");
  assert.deepEqual(marks(stream), ["-", "-", "Checking…", "Checking…"]);
  growStream(stream, draft([...code, page("Before"), page("Now")], { kind: "checking" }));
  assert.equal(streamLine(stream, 3).words, "Checking claims…");
  growStream(stream, draft([...code, page("Before"), page("Now")], { kind: "fixing", claims: 1 }, [3]));
  assert.deepEqual(marks(stream), ["-", "-", "Checked", "Correcting a claim…"]);
  assert.equal(streamSettled(stream), false);
});

test("what its check changed of a step he read waits for him, and the story settles once he has looked", () => {
  const corrected = "This step was corrected; the button by its title shows it";
  const doubted = "The story is complete; a step was not confirmed";
  // [what happened to Now, whether he had seen it, its words when the write ends, its mark, the foot's line on the page before it, what is announced while it shows]
  const rows = [
    ["held", true, "Now", "Checked", "", "Every claim is checked"],
    ["rewritten", false, "Better", "Corrected", "", "Every claim is checked"],
    ["rewritten", true, "Now", "Corrected: show it", "“Now” was corrected", corrected],
    ["flagged", false, "Now", null, "", doubted],
    ["flagged", true, "Now", null, "“Now” was not confirmed", "This step was not confirmed"],
  ];
  for (const [what, seen, shown, mark, line, said] of rows) {
    const stream = streamOf(draft([...code, page("Before"), page("Now")]));
    const read = stream.steps[3];
    if (seen) sawStep(stream, read);
    const now = { held: page("Now"), rewritten: page("Now", "Better"), flagged: page("Now", "Now", ["not confirmed from the facts"]) }[what];
    finishStream(stream, /** @type {any} */ (story([...code, page("Before"), now, page("Also changed")])));
    const row = `${what}, ${seen ? "seen" : "not seen"}`;
    assert.deepEqual(words(stream), ["What landed", "Where", "Before", shown, "Also changed"], row);
    assert.equal(marks(stream)[3], mark, row);
    assert.equal(streamLine(stream, 2).words, line, row);
    assert.equal(endWords(stream, 3), said, row);
    assert.equal(endWords(stream, 2), line || said, row);
    assert.equal(streamSettled(stream), line === "", row);
    if (!line) continue;
    assert.equal(streamLine(stream, 2).go, 3, row);
    // Looking at it is enough for one not confirmed; a rewrite is taken.
    sawStep(stream, read);
    if (what === "rewritten") {
      assert.equal(streamSettled(stream), false, row);
      takeBetter(stream, read);
      assert.equal(words(stream)[3], "Better", row);
      assert.equal(marks(stream)[3], "Corrected", row);
    }
    assert.equal(streamSettled(stream), true, row);
  }
});
