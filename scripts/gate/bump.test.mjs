import assert from "node:assert/strict";
import test from "node:test";
import { legResult, plan, render } from "./bump.mjs";

const leg = (l, os, status, fails = [], version = "2.2.0") => ({ leg: l, os, version, status, fails });

test("a leg is passed on exit 0, failed on a FAIL verdict, broken with no verdict", () => {
  const v = "deny-read: pass x\ndeny-read-rename: FAIL y\nsrt: FAIL z\n";
  assert.deepEqual(legResult("l", "linux", "2.2.0", 1, v).fails, ["deny-read-rename", "srt"]);
  for (const [code, verdicts, want] of [[0, "a: pass\n", "passed"], [1, v, "failed"], [1, "", "broken"]]) {
    assert.equal(legResult("l", "linux", "2.2.0", code, verdicts).status, want);
  }
});

test("an OS is marked once all its legs have a verdict, and a known failure links its issue", () => {
  const got = plan(
    [leg("a", "linux", "failed", ["deny-read-rename"]), leg("b", "linux", "passed"), leg("c", "macos", "passed")],
    [], "run");
  assert.deepEqual(got.marks.map((m) => [m.os, m.mark, m.contract]), [["linux", "failed", "shell"], ["macos", "passed", undefined]]);
  assert.match(got.issues[0].body, /#1306/);
  assert.equal(got.issues.length, 1);
});

test("a broken leg files an issue and marks nothing; a marked version is skipped; a file-tool probe fails every kind", () => {
  const broken = plan([leg("a", "linux", "broken"), leg("b", "linux", "passed")], [], "run");
  assert.deepEqual([broken.marks.length, broken.issues.length], [0, 1]);
  assert.equal(plan([leg("c", "macos", "passed")], [{ version: "2.2.0", os: "all" }], "run").marks.length, 0);
  assert.equal(plan([leg("c", "macos", "failed", ["grep"])], [], "run").marks[0].contract, "file-tool");
});

test("the versions file keeps its one-object-per-line shape", () => {
  assert.equal(render([{ version: "1", mark: "passed", os: "macos", evidence: "#1" }]),
    '[\n  { "version": "1", "mark": "passed", "os": "macos", "evidence": "#1" }\n]\n');
});
