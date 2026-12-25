// `npm run check:missed` (`scripts/check/missed.mjs`, spec #1626), driven as a process with a stand-in `gh` first on PATH that answers with
// saved logs of real red runs (`ci-logs/`, cut to their first and last lines and the failure), and a fast lane's record of its own.
// Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const script = join(import.meta.dirname, "../../scripts/check/missed.mjs");
const HOUR = 3_600_000;
const NOW = Date.now();
const iso = (hoursAgo) => new Date(NOW - hoursAgo * HOUR).toISOString();

const RUST = "studio-hook::it pid::the_real_lookup_finds_a_childs_command_line";
const FIXTURE = "mapSessionPanelTimelineFailedStep";
const lane = (branch, hoursAgo, extra = {}) => ({ at: NOW - hoursAgo * HOUR, branch, full: false, passed: true, leftOut: [], fixtures: [], ...extra });
const run = (id, headBranch, hoursAgo = 1) => ({ databaseId: id, headBranch, createdAt: iso(hoursAgo), updatedAt: iso(hoursAgo - 0.1), url: `https://example.invalid/runs/${id}` });

/** Runs the script over red CI runs, each with the log of its failure, and the record's lines; what it printed and what it asked of `gh`. */
const missed = (record, runs, logs) => {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), "check-missed-test-")));
  mkdirSync(join(dir, "bin"));
  mkdirSync(join(dir, "cache"));
  writeFileSync(join(dir, "cache/fast-lane.jsonl"), record.map((line) => JSON.stringify(line) + "\n").join(""));
  for (const [id, log] of Object.entries(logs)) cpSync(join(import.meta.dirname, "ci-logs", log), join(dir, `log-${id}`));
  writeFileSync(join(dir, "runs"), JSON.stringify(runs));
  writeFileSync(join(dir, "prs"), JSON.stringify([{ number: 7, headRefName: "issue-7" }, { number: 3, headRefName: "issue-7" }, { number: 8, headRefName: "issue-8" }]));
  // A run without a log fails its `run view`, as an expired one does.
  const gh = `#!/usr/bin/env node
const { appendFileSync, existsSync, readFileSync } = require("node:fs");
const [kind, verb, id] = process.argv.slice(2);
process.chdir(${JSON.stringify(dir)});
appendFileSync("calls", process.argv.slice(2).join(" ") + "\\n");
const file = { "run list": "runs", "pr list": "prs", "run view": "log-" + id }[kind + " " + verb];
if (existsSync(file)) process.stdout.write(readFileSync(file));
else {
  console.error("log not found");
  process.exitCode = 1;
}
`;
  writeFileSync(join(dir, "bin/gh"), gh, { mode: 0o755 });
  symlinkSync(process.execPath, join(dir, "bin/node"));
  const go = () => spawnSync(process.execPath, [script], { cwd: dir, env: { ...process.env, PATH: `${join(dir, "bin")}:/usr/bin:/bin`, CHECK_CACHE_DIR: join(dir, "cache") }, encoding: "utf8" });
  const ran = go();
  return { status: ran.status, stderr: ran.stderr, lines: ran.stdout.trimEnd().split("\n"), calls: () => readFileSync(join(dir, "calls"), "utf8").trimEnd().split("\n"), again: () => go().stdout.trimEnd().split("\n") };
};
/** A printed failure: its answer, its name and its pull request. */
const said = (lines) => lines.map((line) => /^(left out|passed here|no lane run) +(.*?) +\((#\d+|issue-\S+), /.exec(line)?.slice(1) ?? line);

const STEP = "ubuntu static: node scripts/check/slot.mjs npm run check:static && npm run test:node";
const NODE = "every CSS rule that turns pointer events off is listed with why it hides no hover";
const FAILURES = [
  { kind: "a Rust test the lane left out", log: "nextest.log", record: [lane("issue-7", 2, { leftOut: [RUST] })], want: ["left out", RUST, "#7"] },
  { kind: "a Rust test the lane ran", log: "nextest.log", record: [lane("issue-7", 2, { leftOut: ["studio-hook::it pid::another"] })], want: ["passed here", RUST, "#7"] },
  { kind: "a Node test, whose log names no step", log: "node-unknown-step.log", record: [lane("issue-7", 2)], want: ["passed here", NODE, "#7"] },
  { kind: "a fixture the lane did not render", log: "snap.log", record: [lane("issue-7", 2, { fixtures: ["mapEmpty"] })], want: ["left out", FIXTURE, "#7"] },
  { kind: "a fixture the lane rendered", log: "snap.log", record: [lane("issue-7", 2, { fixtures: [FIXTURE] })], want: ["passed here", FIXTURE, "#7"] },
  { kind: "a fixture among all of them", log: "snap.log", record: [lane("issue-7", 2, { fixtures: "all" })], want: ["passed here", FIXTURE, "#7"] },
  { kind: "Clippy, which names no test", log: "clippy.log", record: [lane("issue-7", 2)], want: ["passed here", STEP, "#7"] },
  { kind: "a branch with no lane", log: "nextest.log", record: [lane("issue-8", 2)], want: ["no lane run", RUST, "#7"] },
  { kind: "a lane that ran only after CI", log: "nextest.log", record: [lane("issue-8", 2), lane("issue-7", 0.5)], want: ["no lane run", RUST, "#7"] },
  { kind: "a Rust test a red lane left out", log: "nextest.log", record: [lane("issue-7", 2, { passed: false, leftOut: [RUST] })], want: ["left out", RUST, "#7"] },
  { kind: "a last lane that was red", log: "nextest.log", record: [lane("issue-7", 3), lane("issue-7", 2, { passed: false })], want: ["no lane run", RUST, "#7"] },
];
for (const { kind, log, record, want } of FAILURES)
  test(`${kind}: ${want[0]}`, () => {
    const { status, stderr, lines } = missed(record, [run(1, "issue-7")], { 1: log });
    assert.equal(status, 0, stderr);
    assert.deepEqual(said(lines), [want]);
  });

test("it reads the runs that ended since its last report, asks GitHub only to read, and the next one starts from there", () => {
  const record = [lane("issue-8", 30), { at: NOW - 10 * HOUR, reported: true }, lane("issue-8", 5)];
  // The first ended before the last report, the second only started before it.
  const { lines, calls, again } = missed(record, [run(1, "issue-7", 12), { ...run(2, "issue-8", 10.05), updatedAt: iso(9.9) }, run(3, "issue-9")], { 2: "snap.log", 3: "nextest.log" });
  assert.deepEqual(said(lines), [["left out", FIXTURE, "#8"], ["no lane run", RUST, "issue-9"]]);
  assert.deepEqual(calls().map((call) => call.split(" ").slice(0, 2).join(" ")).sort(), ["pr list", "run list", "run view", "run view"]);
  assert.match(calls()[0], /--workflow studio\.yml --event pull_request --status failure/);
  assert.match(again()[0], /^CI caught nothing since /);
});

test("a log that can't be read is said, and the next report starts from the same place", () => {
  const { status, lines, again } = missed([lane("issue-7", 2, { leftOut: [RUST] })], [run(1, "issue-7"), run(2, "issue-8")], { 1: "nextest.log" });
  assert.equal(status, 1);
  assert.deepEqual(said(lines.slice(0, 1)), [["left out", RUST, "#7"]]);
  assert.match(lines[1], /^its log could not be read: log not found \(#8, /);
  assert.deepEqual(again(), lines);
});
