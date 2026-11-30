// The Brief's slots in Context mode's fold (danielrispler/plotkeeper#122, ticket #977). Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { briefSlots } from "../../dist/cards.js";
import { citedTurn } from "../../dist/story.js";

/** @type {import("../../dist/types.js").SessionCards} */
const cards = { brief: null, goal: null, answers: [], open: [], design: [], decisions: [], risk_notes: [], decision_notes: [] };

// Context mode's fold holds the Brief's Open and Design so far (ticket #977); the Goal shows above the fold (`context.test.mjs`).
test("the fold's slots come in order: Open, then Design so far with each line's citation, each only when it has something", () => {
  assert.deepEqual(briefSlots(cards), []);
  const design = [{ text: "Anchor the trees, because gc drops them.", cite: "s@5" }];
  const slots = briefSlots({ ...cards, goal: "Show the rail.", answers: [{ question: "Which store?", reply: "Refs" }], open: [{ kind: "check", text: "npm run check ended failed" }], design });
  assert.deepEqual(slots, [
    { title: "Open", lines: ["npm run check ended failed"] },
    { title: "Design so far", lines: [design[0].text], cites: ["s@5"] },
  ]);
  assert.deepEqual(briefSlots({ ...cards, goal: "Show the rail." }), []);
});

test("a citation names the turn with its id, or the turn a card was written in", () => {
  const turns = [
    { id: "s@10", started_at: 5 },
    { id: "s@40", started_at: 30 },
  ];
  assert.equal(citedTurn(turns, "s@40"), 1);
  assert.equal(citedTurn(turns, "s@12"), 0);
  assert.equal(citedTurn(turns, "s@2"), null);
});
