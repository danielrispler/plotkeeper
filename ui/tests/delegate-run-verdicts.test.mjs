// `delegate.mjs run`'s verdicts: escalate, the one retry, stop, and the Route outcome line. Stand-ins for `opencode`,
// `npm`, `gh` and `herdr` are first on the PATH. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { commitsOn, gone, script, scratchRun } from "./delegate-fixtures.mjs";

// Each reason is a pattern.
for (const [what, fake, reason, result] of [
  ["an empty change, twice", { FAKE_OPENCODE: "empty" }, "red: no change", "red,red"],
  ["an error exit", { FAKE_OPENCODE: "fail" }, "exit 1", "error"],
  ["an error exit with an error event", { FAKE_OPENCODE: "failerror" }, "exit 1: provider\\.auth: Not logged in\\. Run opencode auth login\\.", "error"],
  ["the free-usage limit", { FAKE_OPENCODE: "limit", FAKE_RETRY_AFTER_MS: "36503000" }, "limit: provider\\.free-limit, retry in 10h", "limit"],
  ["a 429 with no retry time", { FAKE_OPENCODE: "rate" }, "limit: provider\\.rate-limit, retry in \\d+[hm]", "limit"],
  ["a red check, twice", { FAKE_OPENCODE: "edit", FAKE_NPM_CHECK: "red" }, "red check", "red,red"],
  ["a merge conflict", { FAKE_OPENCODE: "conflict" }, "conflict", "conflict"],
  ["a worker silent past the limit", { FAKE_OPENCODE: "silent", DELEGATE_SILENCE_MS: "300" }, "silent", "silent"],
  ["a worker past the attempt limit", { FAKE_OPENCODE: "chatty", DELEGATE_ATTEMPT_MS: "600" }, "timeout", "error"],
]) {
  test(`run: ${what} escalates, removes the worktree and branch, and keeps the worker's logs`, () => {
    const scratch = scratchRun();
    const ran = scratch.run(fake);
    assert.equal(ran.status, 0, ran.stderr);
    const lines = ran.stdout.trimEnd().split("\n");
    assert.match(lines[0], new RegExp(`^escalate medium \\(${reason}\\)$`));
    assert.match(lines.at(-1), new RegExp(`^Route outcome: cheap·medium opencode/test-free → ${result} \\| \\d+m(, \\d+m)*$`));
    gone(scratch);
    const logs = join(scratch.repo, ".git/delegate-logs/issue-7");
    assert.equal(lines.at(-2), `Logs: ${logs}`);
    assert.ok(existsSync(join(logs, "stderr.txt")), "the worker's stderr is kept");
    if (result !== "silent") assert.match(readFileSync(join(logs, "run.jsonl"), "utf8"), /"sessionID":"ses_test"/, "the worker's events are kept");
  });
}

test("run: a red check, then green after one retry on the same session with the check's tail, gives pass", () => {
  const { git, run, worktree } = scratchRun();
  const ran = run({ FAKE_OPENCODE: "edit", FAKE_NPM_CHECK: "red-once" });
  assert.equal(ran.status, 0, ran.stderr);
  const lines = ran.stdout.trimEnd().split("\n");
  assert.equal(lines[0], "pass");
  assert.match(lines.at(-1), /^Route outcome: cheap·medium opencode\/test-free → red,pass \| \d+m, \d+m$/);
  const [first, retry, ...more] = ran.calls("opencode");
  assert.equal(more.length, 0, "one retry only");
  assert.equal(first.argv.includes("--session"), false);
  assert.equal(retry.cwd, worktree);
  assert.deepEqual(retry.argv.slice(0, 8), ["run", "--auto", "--format", "json", "-m", "opencode/test-free", "--session", "ses_test"]);
  assert.match(retry.argv.at(-1), /test agents::reads \.\.\. FAILED/);
  assert.equal(retry.env.OPENCODE_DISABLE_CLAUDE_CODE_PROMPT, "1");
  assert.deepEqual(ran.calls("npm").map((call) => call.argv.join(" ")), ["ci", "run check", "run check"]);
  assert.deepEqual(commitsOn(git, "issue-7-cheap"), ["Workflow: the thing\n\nWorker: opencode/test-free"]);
});

test("run: a 429 the worker got past, exiting 0, goes to the check and passes", () => {
  const ran = scratchRun().run({ FAKE_OPENCODE: "recover" });
  assert.equal(ran.status, 0, ran.stderr);
  assert.match(ran.stdout, /^pass\n/);
  assert.doesNotMatch(ran.stdout, /^Logs: /m, "a pass names no logs");
});

test("run: an empty change is retried with the message that no change was made", () => {
  const ran = scratchRun().run({ FAKE_OPENCODE: "empty" });
  const [, retry] = ran.calls("opencode");
  assert.ok(retry, "the empty change is retried");
  assert.match(retry.argv.at(-1), /no change was made/i);
});

for (const [what, fake, said] of /** @type {[string, Record<string, string>, RegExp][]} */ ([
  ["a worker that pushed its commit", { FAKE_OPENCODE: "push" }, /^stop: origin\/sneaky has the worker's commit [0-9a-f]{12}$/],
  ["a worker that pushed its commit to the integration branch", { FAKE_OPENCODE: "pushint" }, /^stop: origin\/int has the worker's commit [0-9a-f]{12}$/],
  ["an issue-<n>-cheap branch on origin", { FAKE_OPENCODE: "branch" }, /^stop: origin has the branch issue-7-cheap$/],
  ["a worker that pushed and wrote outside its worktree", { FAKE_OPENCODE: "pushescape" }, /^stop: origin\/sneaky has the worker's commit [0-9a-f]{12}; worker wrote outside its worktree \(escaped\.txt\)$/],
  ["an open PR from issue-<n>-cheap", { FAKE_OPENCODE: "edit", FAKE_GH_PRS: JSON.stringify([{ url: "https://github.com/o/r/pull/9" }]) }, /^stop: a PR from issue-7-cheap is open: https:\/\/github\.com\/o\/r\/pull\/9$/],
])) {
  test(`run: ${what} gives stop, exit 0, and leaves the worktree for Daniel`, () => {
    const { run, worktree } = scratchRun();
    const ran = run(fake);
    assert.equal(ran.status, 0, ran.stderr);
    const lines = ran.stdout.trimEnd().split("\n");
    assert.match(lines[0], said);
    assert.match(lines.at(-1), /^Route outcome: cheap·medium opencode\/test-free → stop \| \d+m$/);
    assert.ok(existsSync(worktree), "the worktree is kept as evidence");
    assert.deepEqual(ran.calls("npm").map((call) => call.argv.join(" ")), ["ci"], "no check runs once the worker pushed");
  });
}

test("outcomeSegment writes each attempt's worker and results, and one time per worker run", async () => {
  const { outcomeSegment } = await import(script);
  const run = (result, minutes) => ({ result, ms: minutes * 60_000 });
  assert.equal(outcomeSegment({ tier: "cheap", effort: "high", attempts: [{ worker: "opencode/beam-free", runs: [run("red", 9.6)] }] }), "cheap·high opencode/beam-free → red | 10m");
  assert.equal(outcomeSegment({ tier: "cheap", effort: "medium", attempts: [{ worker: "opencode/beam-free", runs: [{ result: "pass", ms: 5_000 }] }] }), "cheap·medium opencode/beam-free → pass | 1m");
  const attempts = [
    { worker: "opencode/deepseek-v4.1-flash-free", runs: [run("silent", 10)] },
    { worker: "opencode/beam-free", runs: [run("red", 14), run("red", 6)] },
  ];
  assert.equal(outcomeSegment({ tier: "cheap", effort: "medium", attempts }), "cheap·medium opencode/deepseek-v4.1-flash-free → silent → opencode/beam-free → red,red | 10m; 14m, 6m");
});

test("run: a failure after the worker ran escalates with exit 0, not as a run that could not start", () => {
  const scratch = scratchRun();
  const ran = scratch.run({ FAKE_OPENCODE: "lost" });
  assert.equal(ran.status, 0, ran.stderr);
  const lines = ran.stdout.trimEnd().split("\n");
  assert.match(lines[0], /^escalate medium \(error: git fetch failed: .+\)$/);
  assert.match(lines.at(-1), /^Route outcome: cheap·medium opencode\/test-free → error \| \d+m$/);
  gone(scratch);
});
