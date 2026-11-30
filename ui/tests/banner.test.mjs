// The rail's two modes and their hold (spec #967, ticket #977), which generalise "Where we were"'s rule (danielrispler/plotkeeper#124),
// and the "since you looked" line Context mode keeps from it. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { heldMode, modeOf, showsBanner, sinceText } from "../../dist/banner.js";

const MIN = 60_000;
const NOW = 1_800_000_000_000;
const ended = (minutes) => ({ started_at: NOW - (minutes + 5) * MIN, ended_at: NOW - minutes * MIN, files: null, checks: [] });
const session = (state, turns, unseen = false) => ({ id: "s", state, unseen, turns, seen: 0, since_looked: { turns: turns.length, files: 0, passed: 0, failed: 0, ran: 0 } });

test("an idle session shows the since line, and so does an ended one", () => {
  assert.equal(showsBanner(session("idle", [ended(200)]), NOW), true);
  assert.equal(showsBanner(session("ended", [ended(500)]), NOW), true);
  assert.equal(showsBanner(session("idle", []), NOW), false);
});

test("unseen turns show it once the last ended 15 minutes ago, not at 14", () => {
  assert.equal(showsBanner(session("your_turn", [ended(14)], true), NOW), false);
  assert.equal(showsBanner(session("your_turn", [ended(15)], true), NOW), true);
  assert.equal(showsBanner(session("your_turn", [ended(60)], false), NOW), false);
});

test("a running session with nothing unseen shows none", () => {
  assert.equal(showsBanner(session("running", [{ ...ended(60), ended_at: null }]), NOW), false);
});

test("the since line reads as facts", () => {
  assert.equal(sinceText({ turns: 2, files: 4, passed: 2, failed: 0, ran: 0 }), "2 turns · 4 files · checks passed");
  assert.equal(sinceText({ turns: 1, files: 0, passed: 1, failed: 1, ran: 0 }), "1 turn · checks 1 passed, 1 failed");
  assert.equal(sinceText({ turns: 0, files: 0, passed: 0, failed: 0, ran: 0 }), "Nothing new since you looked");
});

test("the mode follows the state: Decision mode when the session needs Daniel, Context mode otherwise", () => {
  for (const [state, mode] of /** @type {const} */ ([["needs_you", "decision"], ["running", "context"], ["your_turn", "context"], ["idle", "context"], ["ended", "context"]])) {
    assert.equal(modeOf(state), mode, state);
  }
});

test("the since line is decided at the selection, from the core's since, whatever seen says by then", () => {
  const since = { turns: 2, files: 1, passed: 1, failed: 0, ran: 0 };
  // @ts-expect-error `seen` is no field of a session's: whatever an older payload says there, the line reads only `since_looked`.
  assert.deepEqual(heldMode(null, { ...session("idle", [ended(200)]), seen: 1, since_looked: since }, NOW).since, since);
  assert.equal(heldMode(null, session("your_turn", [ended(3)]), NOW).since, null);
});

// The hold: decided when the session is selected, kept while Daniel reads it in both directions, and re-decided with no since line when
// he sends a prompt (a turn is added) or acts in the view (`released`). An act that leaves the mode as it was stays released, so the next
// draw decides again: Send answers a round before the server moves the session on (ticket #978). Another session is decided afresh.
test("the mode is held while Daniel reads, and re-decided by a new prompt, an act in the view or another session", () => {
  const idle = session("idle", [ended(200)]);
  const needs = session("needs_you", [ended(200)]);
  const held = heldMode(null, idle, NOW);
  assert.deepEqual(held, { session: "s", turns: 1, mode: "context", since: idle.since_looked, released: false });
  const decision = heldMode(null, needs, NOW);
  for (const [why, before, now, mode, since, released] of /** @type {const} */ ([
    ["needs you while Context mode shows: kept", held, needs, "context", idle.since_looked, false],
    ["no longer needs you while Decision mode shows: kept", decision, { ...needs, state: "running" }, "decision", null, false],
    ["turns marked seen: kept", held, { ...idle, unseen: false }, "context", idle.since_looked, false],
    ["a new prompt: re-decided, no since line", held, { ...needs, state: "running", turns: [...idle.turns, ended(0)] }, "context", null, false],
    ["an act in the view: re-decided, no since line", { ...held, released: true }, needs, "decision", null, false],
    ["an act that leaves the mode: still released", { ...decision, released: true }, needs, "decision", null, true],
    ["the session moves on after it: re-decided", { ...decision, released: true }, { ...needs, state: "running" }, "context", null, false],
    ["another session: decided afresh", held, { ...needs, id: "other" }, "decision", null, false],
  ])) {
    const next = heldMode(before, /** @type {any} */ (now), NOW);
    assert.equal(next.mode, mode, why);
    assert.deepEqual(next.since, since, why);
    assert.equal(next.released, released, why);
  }
});
