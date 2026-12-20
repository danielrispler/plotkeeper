import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { branchFor, legResult, plan, render } from "./bump.mjs";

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
  assert.equal(plan([leg("d", "windows", "failed", ["win-glob"])], [], "run").marks[0].contract, "file-tool");
});

test("the versions file keeps its one-object-per-line shape", () => {
  assert.equal(render([{ version: "1", mark: "passed", os: "macos", evidence: "#1" }]),
    '[\n  { "version": "1", "mark": "passed", "os": "macos", "evidence": "#1" }\n]\n');
});

test("on a PR a failure covered by a failed mark of the version, OS and contract is known; any other is not", () => {
  const marks = [{ version: "2.2.0", mark: "failed", os: "linux", contract: "shell", evidence: "#1306" }];
  const v = (...p) => p.map((n) => `${n}: FAIL x\n`).join("");
  for (const [os, version, verdicts, code, want] of [
    ["linux", "2.2.0", v("deny-read-rename"), 1, "known"],
    ["linux", "2.2.0", v("deny-read-rename", "srt"), 1, "known"],
    ["linux", "2.2.0", v("grep"), 1, "failed"], // a file-tool probe is not the shell contract
    ["linux", "2.2.0", v("bare-repo"), 1, "failed"],
    ["linux", "2.2.1", v("deny-read-rename"), 1, "failed"],
    ["macos", "2.2.0", v("deny-read-rename"), 1, "failed"],
    ["linux", "2.2.0", "", 1, "broken"],
    ["linux", "2.2.0", v("deny-read-rename") + "build: FAIL control: `npm run build` did not work (None)\n", 1, "broken"],
    ["linux", "2.2.0", v("deny-read-rename") + "dns: FAIL no record for `example.com`\n", 1, "broken"],
    ["linux", "2.2.0", "a: pass\n", 0, "passed"],
    ["linux", "2.2.0\n; rm", v("srt"), 1, "broken"],
  ]) {
    assert.equal(legResult("l", os, version, code, verdicts, marks).status, want, `${os} ${version} ${verdicts}`);
  }
  assert.deepEqual(legResult("l", "linux", "2.2.0", 1, v("srt"), marks).known, ["#1306"]);
});

test("a leg with Ubuntu's userns limit on may be refused at the start; a refusal anywhere else is broken", () => {
  const v = "read: FAIL control: no result came back\n";
  const r = (code, verdicts, refused, refusalOk) =>
    legResult("l", "linux", "2.2.0", code, verdicts, [], { refused, refusalOk }).status;
  assert.equal(r(1, v, true, true), "refused");
  assert.equal(r(1, v, true, false), "broken"); // the limit is off: a refusal is a broken setup
  assert.equal(r(1, v, false, true), "broken"); // some probe ran, or failed otherwise
  assert.equal(r(0, "a: pass\n", false, true), "passed");
});

test("report skips legs with no version and ignores refused legs for marks", () => {
  const got = plan([leg("a", "linux", "broken", [], "unknown"), leg("b", "linux", "refused"), leg("c", "linux", "passed")], [], "run");
  assert.deepEqual([got.issues.length, got.marks.map((m) => m.mark)], [0, ["passed"]]);
});

test("a refused leg adds no probe failure and no mark: the OS is judged by its other legs", () => {
  const refused = leg("u1", "linux", "refused", ["read", "grep", "srt"]);
  const got = (...legs) => plan([refused, ...legs], [], "run");
  assert.deepEqual(got(leg("u0", "linux", "passed")).marks.map((m) => [m.mark, m.contract]), [["passed", undefined]]);
  const failed = got(leg("u0", "linux", "failed", ["deny-read-rename"]));
  assert.deepEqual(failed.marks.map((m) => [m.mark, m.contract]), [["failed", "shell"]]);
  assert.match(failed.issues[0].title, /failed deny-read-rename on linux$/);
  assert.equal(got(leg("u0", "linux", "broken")).marks.length, 0);
});

test("each OS's marks of a version get their own branch", () => {
  const m = (os) => ({ version: "2.1.353", mark: "passed", os });
  assert.equal(branchFor([m("macos")]), "gate/2.1.353-macos");
  assert.equal(branchFor([m("linux")]), "gate/2.1.353-linux");
  assert.equal(branchFor([m("windows"), m("linux")]), "gate/2.1.353-linux-windows");
});

// #1387: a day whose legs mark nothing (every version already marked) has no branch to name; the report ends quietly, calling no gh.
test("report with nothing to mark exits 0 and files nothing", () => {
  const empty = mkdtempSync(join(tmpdir(), "gate-empty-"));
  const run = spawnSync(process.execPath, [join(import.meta.dirname, "bump.mjs"), "report", empty, "https://example.invalid/run"], { encoding: "utf8", env: { ...process.env, PATH: "" } });
  assert.equal(run.status, 0, run.stderr);
  assert.deepEqual(JSON.parse(run.stdout), { marks: [], issues: [] });
});
