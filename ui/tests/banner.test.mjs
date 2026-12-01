// The rail's two modes and their hold (spec #967, ticket #977), which generalise "Where we were"'s rule (danielrispler/plotkeeper#124).
// "Since you looked" is the session panel's snapshot now (`session-panel.test.mjs`, #1023). Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { heldMode, modeOf } from "../../dist/banner.js";

const MIN = 60_000;
const NOW = 1_800_000_000_000;
const ended = (minutes) => ({ started_at: NOW - (minutes + 5) * MIN, ended_at: NOW - minutes * MIN, files: null, checks: [] });
const session = (state, turns) => ({ id: "s", state, turns });

test("the mode follows the state: Decision mode when the session needs Daniel, Context mode otherwise", () => {
  for (const [state, mode] of /** @type {const} */ ([["needs_you", "decision"], ["running", "context"], ["your_turn", "context"], ["idle", "context"], ["ended", "context"]])) {
    assert.equal(modeOf(state), mode, state);
  }
});

// The hold: decided when the session is selected, kept while Daniel reads it in both directions, and re-decided when
// he sends a prompt (a turn is added) or acts in the view (`released`). An act that leaves the mode as it was stays released, so the next
// draw decides again: Send answers a round before the server moves the session on (ticket #978). Another session is decided afresh.
test("the mode is held while Daniel reads, and re-decided by a new prompt, an act in the view or another session", () => {
  const idle = session("idle", [ended(200)]);
  const needs = session("needs_you", [ended(200)]);
  const held = heldMode(null, idle);
  assert.deepEqual(held, { session: "s", turns: 1, mode: "context", released: false });
  const decision = heldMode(null, needs);
  for (const [why, before, now, mode, released] of /** @type {const} */ ([
    ["needs you while Context mode shows: kept", held, needs, "context", false],
    ["no longer needs you while Decision mode shows: kept", decision, { ...needs, state: "running" }, "decision", false],
    ["a new prompt: re-decided", held, { ...needs, state: "running", turns: [...idle.turns, ended(0)] }, "context", false],
    ["an act in the view: re-decided", { ...held, released: true }, needs, "decision", false],
    ["an act that leaves the mode: still released", { ...decision, released: true }, needs, "decision", true],
    ["the session moves on after it: re-decided", { ...decision, released: true }, { ...needs, state: "running" }, "context", false],
    ["another session: decided afresh", held, { ...needs, id: "other" }, "decision", false],
  ])) {
    const next = heldMode(before, /** @type {any} */ (now));
    assert.equal(next.mode, mode, why);
    assert.equal(next.released, released, why);
  }
});
