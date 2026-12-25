// `node scripts/review/outside-review.mjs`: which diffs get the outside review, how `agy` is called
// and what its result becomes. These tests run no `agy`. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync, spawn, spawnSync } from "node:child_process";
import {
  chmodSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  realpathSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join, parse } from "node:path";
import {
  JOB_QUEUE,
  SKIPPED,
  agyCall,
  brief,
  decide,
  issueOf,
  options,
  outcome,
  quota,
  readOnly,
} from "../../scripts/review/outside-review.mjs";

// A diff that adds `text` as line `line` of `path`, after the context line `before`.
const adds = (path, line, text, before = "") =>
  [
    `diff --git a/${path} b/${path}`,
    `--- a/${path}`,
    `+++ b/${path}`,
    `@@ -${line - 1},1 +${line - 1},2 @@`,
    ` ${before}`,
    `+${text}`,
    "",
  ].join("\n");

// `Run` derives Deserialize at line 4; its last field is line 17; `beside` is a function after it.
const checks = [
  "use serde::{Deserialize, Serialize};",
  "",
  "/// One run of a check.",
  "#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]",
  "pub struct Run {",
  "    /// Its id.",
  "    pub id: String,",
  "    /// When it started.",
  "    pub started_at: u64,",
  "    /// When it ended.",
  "    pub ended_at: Option<u64>,",
  "    /// Its exit code; a `}` in a comment closes nothing.",
  "    pub code: Option<i32>,",
  "    /// Its command.",
  "    pub command: String,",
  "    /// The statement it ran.",
  "    pub statement: String,",
  "}",
  "",
  "fn beside(run: &Run) -> usize {",
  "    run.id.len()",
  "}",
  "",
  "#[derive(",
  "    Clone,",
  "    serde::Deserialize,",
  ")]",
  "enum Status {",
  "    Running,",
  "    Passed,",
  "}",
  "",
  "#[derive(Clone, Debug)]",
  "struct Plain {",
  "    a: u8,",
  "}",
].join("\n");
const facts = (diff, more = {}) => ({ diff, fileAt: () => checks, subIssues: () => 0, ...more });
const quiet = options([]);

test("a field edited ten or more lines below its type's derive(Deserialize) gets a review, named by its type", () => {
  const decided = decide(quiet, facts(adds("core/src/checks.rs", 17, "    pub statement: String,")));
  assert.equal(decided.review, true);
  assert.match(decided.why, /Run in core\/src\/checks\.rs/);
});

test("a variant added to an enum whose derive spans several lines gets a review", () => {
  const decided = decide(quiet, facts(adds("core/src/checks.rs", 30, "    Passed,")));
  assert.match(decided.why ?? "", /Status in core\/src\/checks\.rs/);
});

test("a change to a function beside such a type, or to a type that derives no Deserialize, gets none", () => {
  for (const line of [21, 35]) {
    const decided = decide(quiet, facts(adds("core/src/checks.rs", line, "    1")));
    assert.deepEqual(decided, { review: false, line: SKIPPED }, `line ${line}`);
  }
});

test("a field removed from such a type gets a review", () => {
  const path = "core/src/checks.rs";
  const removed = [`diff --git a/${path} b/${path}`, `--- a/${path}`, `+++ b/${path}`, "@@ -16,3 +16,2 @@"];
  const diff = [...removed, "     /// The statement it ran.", "-    pub old: String,", "     pub statement: String,", ""].join("\n");
  assert.match(decide(quiet, facts(diff)).why ?? "", /Run in core\/src\/checks\.rs/);
});

test("a type is found past a blank line under its derive, and a tuple struct past a semicolon in a field", () => {
  const source = [
    "#[derive(Deserialize)]",
    "",
    "#[serde(rename_all = \"snake_case\")]",
    "pub struct Spaced {",
    "    pub a: u8,",
    "}",
    "",
    "#[derive(Deserialize)]",
    "pub struct Pair(",
    "    [u8; 4],",
    "    u32,",
    ");",
  ].join("\n");
  const at = (line) => decide(quiet, facts(adds("core/src/pair.rs", line, "    x"), { fileAt: () => source })).why ?? "";
  assert.match(at(5), /Spaced/);
  assert.match(at(11), /Pair/);
});

test("a file whose path holds a space is read like any other", () => {
  const diff = adds("core/src/my checks.rs", 17, "    pub statement: String,").replace(/^(\+\+\+ .*)$/m, "$1\t");
  assert.match(decide(quiet, facts(diff)).why ?? "", /Run in core\/src\/my checks\.rs/);
});

test("a type that derives Deserialize in a test file gets none: no stored file or wire holds it", () => {
  const decided = decide(quiet, facts(adds("core/tests/subagents.rs", 17, "    pub statement: String,")));
  assert.deepEqual(decided, { review: false, line: SKIPPED });
});

test("a hunk of code naming a stored file gets a review, even when the changed line does not name it", () => {
  const before = '        let summaries = read(&path.with_file_name("summaries.json"))?;';
  const decided = decide(quiet, facts(adds("understanding/src/store.rs", 539, "        let more = 1;", before)));
  assert.match(decided.why ?? "", /summaries\.json.*understanding\/src\/store\.rs/);
  const stored = ["cards-v2", "briefs", "live-facts", "decisions", "summaries", "agent-summaries", "retests"];
  for (const name of stored) {
    const named = decide(quiet, facts(adds("ui/story.ts", 3, `const file = "${name}.json";`)));
    assert.match(named.why ?? "", new RegExp(`code naming ${name}\\.json changed: ui/story\\.ts`), name);
  }
});

test("a change to the turn-writing job queue gets a review, and the queue's file is where the rule looks", () => {
  const decided = decide(quiet, facts(adds(JOB_QUEUE, 288, "    let x = 1;"), { fileAt: () => "" }));
  assert.match(decided.why ?? "", /job queue/);
  assert.ok(existsSync(join(import.meta.dirname, "../..", JOB_QUEUE)), `${JOB_QUEUE} moved: update JOB_QUEUE`);
});

const docs = adds("docs/studio/development.md", 12, "The card store writes `summaries.json`.");

test("a docs-only diff is skipped: no risk match, even when it names a stored file", () => {
  assert.equal(SKIPPED, "skipped: no risk match");
  assert.deepEqual(decide(quiet, facts(docs)), { review: false, line: SKIPPED });
});

test("--force reviews any diff, and --since is no option: the review has one round", () => {
  assert.equal(decide(options(["--force"]), facts(docs)).review, true);
  assert.throws(() => options(["--since", "abc123"]), /unknown or incomplete option --since/);
});

test("a spec's branch gets a review: its issue has sub-issues", () => {
  const decided = decide(quiet, facts(docs, { subIssues: () => 7 }));
  assert.equal(decided.review, true);
  assert.match(decided.why, /spec/);
});

for (const [branch, issue] of [
  ["issue-1630-specs-every-ticket", "1630"],
  ["spec-1626-fast-lane", "1626"],
  ["release-v0.11.2", undefined],
])
  test(`the issue of branch ${branch} is ${issue ?? "none"}`, () => {
    assert.equal(issueOf(branch), issue);
  });

const call = (argv, env = {}) => agyCall(options(argv), { schema: "/w/review/schema.json", prompt: "p", env });
const flag = (args, name) => args[args.indexOf(name) + 1];

test("the review runs gemini-4-neon-medium unless --model names another", () => {
  assert.equal(flag(call([]).args, "--model"), "gemini-4-neon-medium");
  assert.equal(flag(call(["--model", "gemini-4-neon-high"]).args, "--model"), "gemini-4-neon-high");
});

test("the review is cut at 15 minutes and answers in the findings' JSON shape", () => {
  const { args } = call([]);
  assert.equal(flag(args, "--print-timeout"), "15m");
  assert.equal(flag(args, "--output-format"), "json");
  assert.equal(flag(args, "--json-schema"), "/w/review/schema.json");
  assert.equal(flag(args, "-p"), "p");
});

const finding = { file: "core/src/checks.rs", line: 17, summary: "no default", failure_scenario: "old file" };
const success = JSON.stringify({
  status: "SUCCESS",
  duration_seconds: 120,
  structured_output: { findings: [finding] },
  usage: { total_tokens: 21626 },
});

test("a finished review is `reviewed`, with its findings and tokens", () => {
  const result = outcome({ status: 0, stdout: success, stderr: "", reads: 4 });
  assert.match(result.line, /^reviewed: 1 finding$/);
  assert.deepEqual(result.findings, [finding]);
  assert.equal(result.tokens, 21626);
  assert.equal(result.exit, 0);
});

test("a review that cannot run is `review unavailable`, and the script still exits 0", () => {
  const cases = {
    "the turn was cut by --print-timeout": { status: 3, stdout: "", stderr: "" },
    "the Gemini quota is used up": { status: 1, stdout: "", stderr: "Error: RESOURCE_EXHAUSTED: quota exceeded" },
    "agy is not installed": { status: null, missing: true, stdout: "", stderr: "" },
    "agy printed no JSON": { status: 0, stdout: "not json", stderr: "" },
    "the reviewer could read no file": { status: 0, stdout: success, stderr: "", reads: 0 },
  };
  for (const [name, ran] of Object.entries(cases)) {
    const result = outcome({ reads: 4, ...ran });
    assert.match(result.line, /^review unavailable: \S/, name);
    assert.equal(result.exit, 0, name);
    assert.equal(result.findings, undefined, name);
  }
  const line = (ran) => outcome({ stdout: "", stderr: "", reads: 0, ...ran }).line;
  assert.equal(line({ status: 3 }), "review unavailable: the review was cut at 15 minutes");
  assert.equal(line({ status: 1, stderr: "quota exceeded" }), "review unavailable: the Gemini quota is used up");
  assert.equal(line({ status: 1, stderr: "429: rate limit" }), "review unavailable: the Gemini quota is used up");
  // agy exits 3 when the quota runs out mid-review too, as on 2026-11-25.
  const exhausted = JSON.stringify({ status: "ERROR", error: "Individual quota reached. Resets in 2h5m6s." });
  assert.equal(line({ status: 3, stdout: exhausted, stderr: "AGY_ERROR: RESOURCE_EXHAUSTED (code 429)" }), "review unavailable: the Gemini quota is used up");
});

test("a finished review stays `reviewed` when agy also warns about the quota", () => {
  const result = outcome({ status: 0, stdout: success, stderr: "warn: quota 80% used", reads: 4 });
  assert.equal(result.line, "reviewed: 1 finding");
});

test("the brief gives absolute paths and no @ mention, which agy may read without a tool call", () => {
  const prompt = brief("/tmp/outside-review-x");
  assert.ok(!prompt.includes("@"));
  for (const path of ["review/diff.patch", "review/changed.txt", "review/tree.txt", "repo"])
    assert.ok(prompt.includes(`/tmp/outside-review-x/${path}`), path);
});

test("the Gemini quota left is read from agy's usage report", () => {
  const bucket = (window, remaining_fraction) => ({ window, remaining_fraction });
  const usage = (groups) => JSON.stringify({ status: "SUCCESS", command: { name: "usage", data: { groups } } });
  const report = usage([
    { name: "Gemini Models", buckets: [bucket("weekly", 0.968), bucket("5h", 0.982)] },
    { name: "Claude and GPT models", buckets: [bucket("weekly", 1), bucket("5h", 1)] },
  ]);
  assert.deepEqual(quota(report), { weekly: 0.968, "5h": 0.982 });
  assert.equal(quota("no report"), null);
});

// The deny hook, as `agy` runs it: the tool call on stdin, the decision on stdout.
const hook = join(import.meta.dirname, "../../scripts/review/deny-hook.mjs");

test("the deny hook allows a read inside its root and the answer's hand-over, and denies writes, commands and reads that leave the root", () => {
  const root = mkdtempSync(join(tmpdir(), "deny-hook-"));
  mkdirSync(join(root, "in"));
  writeFileSync(join(root, "in/notes.txt"), "inside");
  writeFileSync(join(root, "outside.txt"), "outside");
  symlinkSync(join(root, "outside.txt"), join(root, "in/link.txt"));
  const log = join(root, "hook.log");
  const decision = (name, args) => {
    const input = JSON.stringify({ cwd: join(root, "in"), toolCall: { name, args } });
    const ran = spawnSync(process.execPath, [hook, join(root, "in"), log], { input, encoding: "utf8" });
    return JSON.parse(ran.stdout).decision;
  };
  assert.equal(decision("read_file", { Path: join(root, "in/notes.txt") }), "allow");
  assert.equal(decision("read_file", { Path: join(root, "outside.txt") }), "deny");
  assert.equal(decision("read_file", { Path: join(root, "in/link.txt") }), "deny");
  assert.equal(decision("read_file", { Path: "../outside.txt" }), "deny");
  mkdirSync(join(root, "in-too"));
  writeFileSync(join(root, "in-too/notes.txt"), "beside");
  assert.equal(decision("read_file", { Path: join(root, "in-too/notes.txt") }), "deny");
  assert.equal(decision("write_file", { Path: join(root, "in/b.txt"), Content: "x" }), "deny");
  assert.equal(decision("run_command", { CommandLine: "cat notes.txt" }), "deny");
  assert.equal(decision("some_new_tool", {}), "deny");
  // `agy --json-schema` hands its answer over through this tool; denied, the findings never arrive.
  assert.equal(decision("finish", { findings: [] }), "allow");
  const logged = readFileSync(log, "utf8");
  assert.equal(logged.trim().split("\n").length, 9);
  assert.ok(!logged.includes("inside"));
});

test("the hook denies the agent tools too: a reviewer can start no subagent", () => {
  const root = mkdtempSync(join(tmpdir(), "deny-hook-"));
  const decision = (name) => {
    const input = JSON.stringify({ cwd: root, toolCall: { name, args: {} } });
    const ran = spawnSync(process.execPath, [hook, root, join(root, "hook.log")], { input, encoding: "utf8" });
    return JSON.parse(ran.stdout).decision;
  };
  for (const tool of ["invoke_subagent", "send_message", "write_file", "run_command", "swarm", "run_workflow", "define_subagent", "manage_subagents"])
    assert.equal(decision(tool), "deny", tool);
});

// agy's own deny rules (#1426), written out here rather than read from the script: since agy 1.5.25 a hook that cannot
// start or times out lets the call through, so the rules hold the run read-only without it. `--settings`' deny list
// replaces the user's own, so it names every action type but reads, and reads in the home folder.
const denyRules = (home) => ({
  permissions: { deny: ["write_file(*)", "command(*)", "mcp(*)", "read_url(*)", "execute_url(*)", `read_file(${home})`] },
});

test("a read-only run writes the deny hook and hands agy deny rules that hold without it, and refuses a folder inside the home folder", () => {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), "read-only-")));
  const folder = join(dir, "run");
  mkdirSync(folder);
  const settings = readOnly(folder, join(folder, "hook.log"), "/home/me");
  assert.equal(typeof settings, "string", "readOnly hands agy no settings");
  assert.deepEqual(JSON.parse(settings), denyRules("/home/me"));
  assert.ok(existsSync(join(folder, ".agents/hooks.json")), "the hook stays, as the second layer");
  const { args } = agyCall(options([]), { schema: "/w/review/schema.json", prompt: "p", env: {}, settings });
  assert.equal(flag(args, "--settings"), settings);
  assert.equal(flag(args, "-p"), "p");
  // agy matches a Windows path with its drive letter gone and forward slashes.
  const windows = join(dir, "windows");
  mkdirSync(windows);
  assert.deepEqual(JSON.parse(readOnly(windows, join(windows, "hook.log"), "C:\\Users\\me")), denyRules("/Users/me"));
  // The home rule would refuse the reviewer's own reads there (Windows' default temp folder, or a TMPDIR under home).
  const inside = join(dir, "home/tmp");
  mkdirSync(inside, { recursive: true });
  assert.throws(() => readOnly(inside, join(inside, "hook.log"), join(dir, "home")), /inside the home folder/);
  assert.ok(!existsSync(join(inside, ".agents")), "a refused run still got a hook");
  // A home folder at a root already ends in its separator.
  for (const [at, home] of [[inside, parse(inside).root], ["C:\\tmp\\run", "C:\\"]])
    assert.throws(() => readOnly(at, join(at, "hook.log"), home), /inside the home folder/, home);
});

test("the script runs when started through a symlinked path, and a wrong option fails with the usage", () => {
  const link = join(mkdtempSync(join(tmpdir(), "outside-review-link-")), "review");
  symlinkSync(join(import.meta.dirname, "../../scripts/review"), link);
  const ran = spawnSync(process.execPath, [join(link, "outside-review.mjs"), "--modle", "x"], { encoding: "utf8" });
  assert.equal(ran.status, 2);
  assert.match(ran.stderr, /unknown or incomplete option --modle\nusage: outside-review/);
});

// The script itself, in a scratch repository with a stand-in `agy` on the PATH: it reads one file
// through the hook the script wrote, then answers as FAKE_AGY says.
const script = join(import.meta.dirname, "../../scripts/review/outside-review.mjs");
const fakeAgy = `#!/usr/bin/env node
const { execSync } = require("node:child_process");
const { appendFileSync, existsSync, readFileSync, renameSync, writeFileSync } = require("node:fs");
const { join } = require("node:path");
const dir = process.env.FAKE_AGY_DIR;
if (process.argv.includes("/usage")) {
  const env = process.env;
  if (env.FAKE_AGY_USAGE === "none") process.exit(1);
  const bucket = (window, left) => ({ window, remaining_fraction: Number(left ?? 0.9) });
  const buckets = [bucket("weekly", env.FAKE_AGY_WEEKLY), bucket("5h", env.FAKE_AGY_5H)];
  console.log(JSON.stringify({ command: { data: { groups: [{ name: "Gemini Models", buckets }] } } }));
  process.exit(0);
}
writeFileSync(join(dir, "agy-env.json"), JSON.stringify({ cwd: process.cwd(), keys: Object.keys(process.env) }));
const hooks = JSON.parse(readFileSync(".agents/hooks.json", "utf8"));
const command = hooks.readonly.PreToolUse[0].hooks[0].command;
const call = (name, args) => execSync(command, { input: JSON.stringify({ cwd: process.cwd(), toolCall: { name, args } }) });
const arg = (name) => process.argv[process.argv.indexOf(name) + 1];
const settings = process.argv.includes("--settings") ? arg("--settings") : null;
const run = { cwd: process.cwd(), model: arg("--model"), hook: command, prompt: arg("-p"), settings, worktree: existsSync("repo/.git") };
appendFileSync(join(dir, "agy-runs.jsonl"), JSON.stringify(run) + "\\n");
call("read_file", { Path: join(process.cwd(), "review/diff.patch") });
if (process.env.FAKE_AGY === "exit3") process.exit(3);
if (process.env.FAKE_AGY === "sleep") {
  // Renamed into place, so the test never reads a half-written file.
  writeFileSync(join(dir, "agy.pid.new"), String(process.pid));
  renameSync(join(dir, "agy.pid.new"), join(dir, "agy.pid"));
  setTimeout(() => {}, 60000);
} else {
  const finding = { file: "src/store.rs", line: 7, summary: "no default", failure_scenario: "an old file" };
  const usage = { total_tokens: 10 };
  console.log(JSON.stringify({ status: "SUCCESS", duration_seconds: 1, structured_output: { findings: [finding] }, usage }));
}
`;

const scratch = ({ ignored = false } = {}) => {
  const dir = mkdtempSync(join(tmpdir(), "outside-review-test-"));
  const repo = join(dir, "work");
  const env = {
    ...process.env,
    PATH: `${join(dir, "bin")}:${process.env.PATH}`,
    TMPDIR: join(dir, "tmp"),
    GIT_CONFIG_GLOBAL: "/dev/null",
    GIT_CONFIG_NOSYSTEM: "1",
    FAKE_AGY_DIR: dir,
  };
  for (const folder of ["bin", "tmp", "work/src"]) mkdirSync(join(dir, folder), { recursive: true });
  writeFileSync(join(dir, "bin/agy"), fakeAgy);
  chmodSync(join(dir, "bin/agy"), 0o755);
  const git = (...args) => execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@example.com", ...args], { cwd: repo, env, encoding: "utf8" });
  const note = (more) => `#[derive(Deserialize)]\npub struct Note {\n    pub id: String,\n${more}}\n`;
  git("init", "--quiet", "--initial-branch=main");
  writeFileSync(join(repo, "src/store.rs"), note(""));
  if (ignored) writeFileSync(join(repo, ".gitignore"), "/local-evidence/\n");
  git("add", "-A");
  git("commit", "--quiet", "-m", "base");
  git("clone", "--quiet", "--bare", ".", join(dir, "origin.git"));
  git("remote", "add", "origin", join(dir, "origin.git"));
  git("fetch", "--quiet", "origin");
  git("checkout", "--quiet", "-b", "change");
  writeFileSync(join(repo, "src/store.rs"), note("    pub author: String,\n"));
  git("commit", "--quiet", "-am", "author");
  const left = () => ({ worktrees: git("worktree", "list").trim().split("\n").length, folders: readdirSync(join(dir, "tmp")), status: git("status", "--porcelain") });
  const args = (more = []) => [script, "--out", join(dir, "out"), ...more];
  return { dir, repo, env, git, left, args };
};
const nothingLeft = { worktrees: 1, folders: [], status: "" };

test("a risky diff is reviewed in a throwaway worktree that is gone afterwards, hidden from Studio", () => {
  const s = scratch();
  const ran = spawnSync(process.execPath, s.args(), { cwd: s.repo, env: { ...s.env, FAKE_AGY: "ok" }, encoding: "utf8" });
  const [verdict, findings] = ran.stdout.split("\n");
  assert.equal(verdict, "reviewed: 1 finding (gemini-4-neon-medium; a type that derives Deserialize changed: Note in src/store.rs)");
  assert.equal(ran.status, 0);
  const report = JSON.parse(readFileSync(findings.replace("findings: ", ""), "utf8"));
  assert.equal(report.findings[0].summary, "no default");
  const agy = JSON.parse(readFileSync(join(s.dir, "agy-env.json"), "utf8"));
  assert.ok(agy.keys.includes("PLOTKEEPER_INTERNAL"));
  assert.ok(agy.cwd.includes("outside-review-") && !agy.cwd.startsWith(s.repo));
  const [run] = readFileSync(join(s.dir, "agy-runs.jsonl"), "utf8").trim().split("\n").map((line) => JSON.parse(line));
  assert.deepEqual(JSON.parse(run.settings), denyRules(homedir()), "the review ran without agy's deny rules");
  assert.deepEqual(s.left(), nothingLeft);
  assert.ok(!existsSync(join(s.repo, "local-evidence")), "a run was recorded where git does not ignore local-evidence/");
});

test("a review cut by agy's exit code 3 is `review unavailable`, exits 0 and leaves nothing behind", () => {
  const s = scratch();
  const ran = spawnSync(process.execPath, s.args(), { cwd: s.repo, env: { ...s.env, FAKE_AGY: "exit3" }, encoding: "utf8" });
  assert.equal(ran.stdout.split("\n")[0], "review unavailable: the review was cut at 15 minutes");
  assert.equal(ran.status, 0);
  assert.deepEqual(s.left(), nothingLeft);
});

// The floors are `FLOORS` in the script, shared with delegate.mjs's critic. --force bypasses the risk match only:
// a review under its floor would spend the quota the floor keeps. With the temp folder inside the home folder, agy's
// home rule would refuse the review's own reads (#1426). A row's env and line may depend on its scratch repository.
for (const { name, env, argv, line } of [
  { name: "the 5-hour window under its floor", env: { FAKE_AGY_5H: "0.49" }, argv: [], line: "review unavailable: the Gemini quota is under its floor (5h 49% left, floor 50%)" },
  { name: "the weekly window under its floor", env: { FAKE_AGY_WEEKLY: "0.08" }, argv: [], line: "review unavailable: the Gemini quota is under its floor (weekly 8% left, floor 10%)" },
  { name: "--force with a window under its floor", env: { FAKE_AGY_WEEKLY: "0.08" }, argv: ["--force"], line: "review unavailable: the Gemini quota is under its floor (weekly 8% left, floor 10%)" },
  { name: "no quota reading", env: { FAKE_AGY_USAGE: "none" }, argv: [], line: "review unavailable: the Gemini quota could not be read" },
  {
    name: "the temp folder inside the home folder",
    env: (s) => ({ HOME: s.dir, USERPROFILE: s.dir }),
    argv: [],
    line: (s) =>
      `review unavailable: the temp folder ${realpathSync(join(s.dir, "tmp"))} is inside the home folder, where agy's read rule would refuse the reviewer's own reads; set TMPDIR to a folder outside it`,
  },
]) {
  test(`with ${name}, the review is \`review unavailable\`, runs no review, exits 0 and is recorded`, () => {
    const s = scratch({ ignored: true });
    const of = (value) => (typeof value === "function" ? value(s) : value);
    const said = of(line);
    const ran = spawnSync(process.execPath, s.args(argv), { cwd: s.repo, env: { ...s.env, ...of(env), FAKE_AGY: "ok" }, encoding: "utf8" });
    assert.equal(ran.stdout.split("\n")[0], said);
    assert.equal(ran.status, 0);
    assert.ok(!existsSync(join(s.dir, "agy-runs.jsonl")), "agy ran a review");
    assert.deepEqual(s.left(), nothingLeft);
    const runs = readFileSync(join(s.repo, "local-evidence/outside-review/runs.jsonl"), "utf8").trim().split("\n");
    assert.equal(JSON.parse(runs.at(-1)).verdict, said);
  });
}

test("a review that is killed ends its agy and removes its worktree", async () => {
  const s = scratch();
  const child = spawn(process.execPath, s.args(), { cwd: s.repo, env: { ...s.env, FAKE_AGY: "sleep" }, stdio: "ignore" });
  const closed = new Promise((done) => child.on("close", done));
  const pidFile = join(s.dir, "agy.pid");
  for (let i = 0; i < 200 && !existsSync(pidFile); i++) await new Promise((done) => setTimeout(done, 50));
  const agy = Number(readFileSync(pidFile, "utf8"));
  // Never 0: `process.kill(0, …)` would signal this test's own process group.
  assert.ok(agy > 0, "the stand-in agy wrote no pid");
  child.kill("SIGTERM");
  await closed;
  assert.deepEqual(s.left(), nothingLeft);
  let alive = true;
  for (let i = 0; i < 40 && alive; i++) {
    try {
      process.kill(agy, 0);
      await new Promise((done) => setTimeout(done, 50));
    } catch {
      alive = false;
    }
  }
  if (alive) process.kill(agy, "SIGKILL");
  assert.equal(alive, false, "the stand-in agy outlived the review");
});

test("a review signalled twice, as by Ctrl-C to its process group and then to itself, still removes its worktree", async () => {
  const s = scratch();
  const child = spawn(process.execPath, s.args(), { cwd: s.repo, env: { ...s.env, FAKE_AGY: "sleep" }, stdio: "ignore" });
  const closed = new Promise((done) => child.on("close", done));
  const pidFile = join(s.dir, "agy.pid");
  for (let i = 0; i < 200 && !existsSync(pidFile); i++) await new Promise((done) => setTimeout(done, 50));
  const agy = Number(readFileSync(pidFile, "utf8"));
  assert.ok(agy > 0, "the stand-in agy wrote no pid");
  // Two signals sent at once merge into one: the second comes a moment later, while the first is handled.
  child.kill("SIGINT");
  await new Promise((done) => setTimeout(done, 1));
  child.kill("SIGINT");
  await closed;
  try {
    process.kill(agy, "SIGKILL");
  } catch {}
  assert.deepEqual(s.left(), nothingLeft);
});

test("--out must be a folder that can be made: it fails before agy runs", () => {
  const s = scratch();
  writeFileSync(join(s.dir, "file"), "");
  const blocked = spawnSync(process.execPath, [script, "--out", join(s.dir, "file/out")], { cwd: s.repo, env: { ...s.env, FAKE_AGY: "ok" }, encoding: "utf8" });
  assert.equal(blocked.status, 2);
  assert.match(blocked.stderr, /--out/);
  assert.ok(!existsSync(join(s.dir, "agy-env.json")), "agy ran");
  assert.deepEqual(s.left(), nothingLeft);
});

// The record of each run (#302): one line in the main checkout's local-evidence/, where git ignores it.
const runsOf = (repo) => readFileSync(join(repo, "local-evidence/outside-review/runs.jsonl"), "utf8").trim().split("\n").map((line) => JSON.parse(line));

test("a reviewed run and a skipped run each leave one line in the main checkout's record, also when run from a worktree", () => {
  const s = scratch({ ignored: true });
  const change = s.git("rev-parse", "change").trim();
  s.git("checkout", "--quiet", "-b", "docs", "main");
  writeFileSync(join(s.repo, "README.md"), "docs\n");
  s.git("add", "-A");
  s.git("commit", "--quiet", "-m", "docs");
  const worktree = join(s.dir, "linked");
  s.git("worktree", "add", "--quiet", worktree, "change");
  const run = (cwd) => spawnSync(process.execPath, s.args(), { cwd, env: { ...s.env, FAKE_AGY: "ok" }, encoding: "utf8" });
  assert.match(run(worktree).stdout, /^reviewed: 1 finding/);
  assert.equal(run(s.repo).stdout.split("\n")[0], "skipped: no risk match");
  const [reviewed, skipped] = runsOf(s.repo);
  assert.equal(runsOf(s.repo).length, 2);
  assert.ok(!Number.isNaN(Date.parse(reviewed.at)));
  const { at, base, ...rest } = reviewed;
  assert.deepEqual(rest, {
    branch: "change",
    head: change,
    model: "gemini-4-neon-medium",
    round: 1,
    verdict: "reviewed: 1 finding",
    why: "a type that derives Deserialize changed: Note in src/store.rs",
    findings: 1,
    tokens: 10,
    seconds: 1,
    quotaBefore: { "5h": 0.9, weekly: 0.9 },
    quotaAfter: { "5h": 0.9, weekly: 0.9 },
  });
  assert.equal(base, s.git("rev-parse", "main").trim());
  assert.equal(skipped.branch, "docs");
  assert.equal(skipped.verdict, "skipped: no risk match");
  assert.equal(skipped.findings, undefined);
  const kept = JSON.parse(readFileSync(join(s.repo, `local-evidence/outside-review/outside-review-${change.slice(0, 9)}.json`), "utf8"));
  assert.equal(kept.findings[0].summary, "no default");
  assert.ok(!existsSync(join(worktree, "local-evidence")), "the record went to the worktree");
  assert.equal(s.git("status", "--porcelain"), "");
});

test("a record that cannot be written changes neither the verdict nor the exit code", () => {
  const s = scratch({ ignored: true });
  mkdirSync(join(s.repo, "local-evidence"));
  writeFileSync(join(s.repo, "local-evidence/outside-review"), "a file where the folder should be");
  const ran = spawnSync(process.execPath, s.args(), { cwd: s.repo, env: { ...s.env, FAKE_AGY: "ok" }, encoding: "utf8" });
  assert.match(ran.stdout, /^reviewed: 1 finding/);
  assert.equal(ran.status, 0);
});
