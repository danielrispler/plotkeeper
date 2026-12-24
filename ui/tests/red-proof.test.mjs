import assert from "node:assert/strict";
import { test } from "node:test";

test("this test fails on purpose: a red pull request must not merge (#1572)", () => {
  assert.equal(1, 2);
});
