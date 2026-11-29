// `delegate.mjs run`'s worktree: the worker's commit, its brief and environment, the launching checkout, and Herdr's
// pane. Stand-ins for `opencode`, `npm`, `gh` and `herdr` are first on the PATH. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { commitsOn, scratchRun } from "./delegate-fixtures.mjs";

test("run: a worker that edits and exits 0 with a green check gives pass and one commit with the Worker trailer", () => {
  const { git, run, worktree } = scratchRun();
  const ran = run({ FAKE_OPENCODE: "edit" });
  assert.equal(ran.status, 0, ran.stderr);
  const [verdict, ...rest] = ran.stdout.trimEnd().split("\n");
  assert.equal(verdict, "pass");
  assert.match(rest.join("\n"), /shared\.txt \| 2 \+-/);
  assert.match(rest.at(-1), /^Route outcome: cheap·medium opencode\/test-free → pass \| \d+m$/);
  const commits = git("log", "--format=%B%x00", "origin/int..issue-7-cheap").split("\0").map((body) => body.trim()).filter(Boolean);
  assert.deepEqual(commits, ["Workflow: the thing\n\nWorker: opencode/test-free"]);
  assert.equal(git("diff", "--name-only", "origin/int", "issue-7-cheap"), "shared.txt", "the gitignored .delegate/ is not committed");
  assert.equal(readFileSync(join(worktree, "shared.txt"), "utf8"), "the worker's line\n");
});

test("run: a worker that drops .delegate/ from .gitignore still gets no .delegate/ committed", () => {
  const { git, run } = scratchRun();
  const ran = run({ FAKE_OPENCODE: "unignore" });
  assert.equal(ran.status, 0, ran.stderr);
  assert.match(ran.stdout, /^pass\n/);
  assert.equal(git("diff", "--name-only", "origin/int", "issue-7-cheap"), ".gitignore\nshared.txt");
});

test("run: on pass, the worker's own commits are squashed into the one commit, and the moved integration tip is merged in", () => {
  const { git, run, worktree } = scratchRun();
  const ran = run({ FAKE_OPENCODE: "commit" });
  assert.equal(ran.status, 0, ran.stderr);
  assert.match(ran.stdout, /^pass\n/);
  assert.deepEqual(commitsOn(git, "issue-7-cheap"), ["Workflow: the thing\n\nWorker: opencode/test-free"]);
  assert.equal(readFileSync(join(worktree, "added.txt"), "utf8"), "more\n");

  const moved = scratchRun();
  const after = moved.run({ FAKE_OPENCODE: "moved" });
  assert.match(after.stdout, /^pass\n/);
  moved.git("fetch", "--quiet", "origin");
  assert.doesNotThrow(() => moved.git("merge-base", "--is-ancestor", "origin/int", "issue-7-cheap"));
  assert.deepEqual(commitsOn(moved.git, "issue-7-cheap"), ["Workflow: the thing\n\nWorker: opencode/test-free"]);
  assert.doesNotMatch(after.stdout, /other\.txt/, "the diff stat shows only the worker's change");
});

test("run: the worker runs in the worktree with the brief, the ticket and its spec, and no PLOTKEEPER_INTERNAL anywhere", () => {
  const { run, worktree } = scratchRun();
  const ran = run({ FAKE_OPENCODE: "edit" });
  assert.equal(ran.status, 0, ran.stderr);
  const [worker] = ran.calls("opencode");
  assert.equal(worker.cwd, worktree);
  assert.deepEqual(worker.argv.slice(0, 6), ["run", "--auto", "--format", "json", "-m", "opencode/test-free"]);
  assert.equal(worker.argv.length, 7, "effort medium maps to no variant for this model");
  assert.match(worker.argv[6], /Read \.delegate\/ticket\.md/);
  assert.equal(readFileSync(join(worktree, ".delegate/brief.md"), "utf8").trim(), worker.argv[6]);
  assert.deepEqual(worker.env, {
    OPENCODE_EXPERIMENTAL_BASH_DEFAULT_TIMEOUT_MS: "480000",
    OPENCODE_PERMISSION: JSON.stringify({ bash: { "*": "allow", "git push*": "deny", "gh *": "deny" } }),
    OPENCODE_DISABLE_CLAUDE_CODE_PROMPT: "1",
    OPENCODE_DISABLE_EXTERNAL_SKILLS: "1",
  });
  const npm = ran.calls("npm");
  assert.deepEqual(npm.map((call) => call.argv.join(" ")), ["ci", "run check"]);
  assert.ok(npm.every((call) => call.cwd === worktree && call.internal === undefined));
  const brief = readFileSync(join(worktree, ".delegate/ticket.md"), "utf8");
  assert.match(brief, /^# Workflow: the thing\n\n## Parent\n\n#5\n/);
  assert.match(brief, /\n---\n\n# Parent spec: Spec: things\n\n## Problem Statement\n\nNo things\.\n$/);
  assert.equal(readFileSync(join(worktree, ".delegate/run.log"), "utf8"), `> read {"filePath":"${worktree}/AGENTS.md"}\n> edit {"filePath":"shared.txt"}\nDone: the ticket is implemented.\n`);
});

test("run: effort high passes the candidate's variant for high on the model id, not as --variant", () => {
  const { run } = scratchRun();
  const ran = run({ FAKE_OPENCODE: "edit" }, ["--effort", "high"]);
  assert.equal(ran.status, 0, ran.stderr);
  const [worker] = ran.calls("opencode");
  assert.equal(worker.argv[5], "opencode/test-free#high");
  assert.ok(!worker.argv.includes("--variant"));
  assert.match(ran.stdout, /Route outcome: cheap·high opencode\/test-free → pass/);
});

test("run: a worker launched from the main checkout works in its own worktree and leaves the launching checkout untouched", () => {
  const { git, run, worktree } = scratchRun();
  const ran = run({ FAKE_OPENCODE: "edit" });
  assert.equal(ran.status, 0, ran.stderr);
  const [worker] = ran.calls("opencode");
  assert.equal(worker.cwd, worktree, "the worker works in its worktree, not in the folder delegate.mjs was launched from");
  assert.equal(git("status", "--porcelain", "--untracked-files=no"), "", "the launching checkout has no change");
  assert.equal(readFileSync(join(worktree, "shared.txt"), "utf8"), "the worker's line\n");
  assert.match(ran.stdout, /^pass\n/);
});

test("run: a worker that changes the launching checkout gives stop naming the paths, and stages nothing", () => {
  const { git, run, worktree } = scratchRun();
  const ran = run({ FAKE_OPENCODE: "escape" });
  assert.equal(ran.status, 0, ran.stderr);
  const lines = ran.stdout.trimEnd().split("\n");
  assert.equal(lines[0], "stop: worker wrote outside its worktree (escaped.txt)");
  assert.match(lines.at(-1), /^Route outcome: cheap·medium opencode\/test-free → stop \| \d+m$/);
  assert.ok(existsSync(worktree), "the worktree is kept as evidence");
  assert.deepEqual(ran.calls("npm").map((call) => call.argv.join(" ")), ["ci"], "no check runs once the worker wrote outside");
  const wt = (...args) => execFileSync("git", args, { cwd: worktree, encoding: "utf8" }).trim();
  assert.equal(wt("diff", "--cached", "--name-only"), "", "nothing is staged");
  assert.equal(git("rev-parse", "issue-7-cheap"), git("rev-parse", "origin/int"), "nothing is committed");
});

test("run: the guard asks gh for a PR from the ticket's branch, and a ref someone else moved gives no stop", () => {
  const ran = scratchRun().run({ FAKE_OPENCODE: "moved" });
  assert.match(ran.stdout, /^pass\n/);
  const pr = ran.calls("gh").find((call) => call.argv[0] === "pr");
  assert.ok(pr, "gh pr list was called");
  assert.deepEqual(pr.argv.slice(0, 4), ["pr", "list", "--head", "issue-7-cheap"]);
});

test("run: a worker that pulls the moved integration branch gives pass, not stop", () => {
  const ran = scratchRun().run({ FAKE_OPENCODE: "pull" });
  assert.equal(ran.status, 0, ran.stderr);
  assert.match(ran.stdout, /^pass\n/);
});

test("run: the worker's commit holds only its own change when it pulled the integration branch, which then moved again", () => {
  const { git, run } = scratchRun();
  const ran = run({ FAKE_OPENCODE: "pullmoved" });
  assert.equal(ran.status, 0, ran.stderr);
  assert.match(ran.stdout, /^pass\n/);
  const [worker, ...more] = git("log", "--no-merges", "--format=%H", "origin/int..issue-7-cheap").split("\n").filter(Boolean);
  assert.equal(more.length, 0, "one commit of the worker's");
  assert.equal(git("show", "--format=", "--name-only", worker), "shared.txt");
});

test("run: a leftover issue-<n>-cheap worktree and branch are removed first", () => {
  const scratch = scratchRun();
  const { git, run, worktree } = scratch;
  git("worktree", "add", "--quiet", "-b", "issue-7-cheap", worktree, "main");
  writeFileSync(join(worktree, "leftover.txt"), "old\n");
  execFileSync("git", ["add", "leftover.txt"], { cwd: worktree });
  execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "--quiet", "-m", "leftover"], { cwd: worktree });
  const ran = run({ FAKE_OPENCODE: "edit" });
  assert.equal(ran.status, 0, ran.stderr);
  assert.match(ran.stdout, /^pass\n/);
  assert.equal(existsSync(join(worktree, "leftover.txt")), false);
  assert.deepEqual(commitsOn(git, "issue-7-cheap"), ["Workflow: the thing\n\nWorker: opencode/test-free"]);
});

test("run: outside Herdr, no pane is opened", () => {
  const ran = scratchRun().run({ FAKE_OPENCODE: "edit" });
  assert.equal(ran.status, 0, ran.stderr);
  assert.deepEqual(ran.calls("herdr"), []);
});

test("run: in Herdr, a new workers tab tails the log at the worktree, and only its pane is closed", () => {
  const { run, worktree } = scratchRun();
  const ran = run({ FAKE_OPENCODE: "edit", HERDR_ENV: "1", HERDR_WORKSPACE_ID: "w1", FAKE_HERDR_TABS: JSON.stringify([{ tab_id: "w1:t1", label: "main" }]) });
  assert.equal(ran.status, 0, ran.stderr);
  assert.deepEqual(ran.calls("herdr").map((call) => call.argv), [
    ["tab", "list", "--workspace", "w1"],
    ["tab", "create", "--workspace", "w1", "--label", "workers", "--cwd", worktree, "--no-focus"],
    ["pane", "run", "w1:p9", "tail -f .delegate/run.log"],
    ["pane", "close", "w1:p9"],
  ]);
});

test("run: in Herdr, an existing workers tab gets a split pane without focus, and only that pane is closed", () => {
  const { run, worktree } = scratchRun();
  const ran = run({
    FAKE_OPENCODE: "fail",
    HERDR_ENV: "1",
    HERDR_WORKSPACE_ID: "w1",
    FAKE_HERDR_TABS: JSON.stringify([{ tab_id: "w1:t1", label: "main" }, { tab_id: "w1:t2", label: "workers" }]),
    FAKE_HERDR_PANES: JSON.stringify([{ pane_id: "w1:p1", tab_id: "w1:t1" }, { pane_id: "w1:p5", tab_id: "w1:t2" }]),
  });
  assert.equal(ran.status, 0, ran.stderr);
  assert.match(ran.stdout, /^escalate medium \(exit 1\)/);
  const argv = ran.calls("herdr").map((call) => call.argv);
  assert.deepEqual(argv.slice(2), [
    ["pane", "split", "w1:p5", "--direction", "down", "--cwd", worktree, "--no-focus"],
    ["pane", "run", "w1:p8", "tail -f .delegate/run.log"],
    ["pane", "close", "w1:p8"],
  ]);
  assert.equal(argv.filter(([, verb]) => verb === "close").length, 1);
});

test("run: an integration branch that is not on origin gives could not start naming the push, and creates no worktree", () => {
  const { git, run, worktree } = scratchRun();
  git("branch", "local-only", "main");
  const ran = run({ FAKE_OPENCODE: "edit" }, ["--integration", "local-only"]);
  assert.equal(ran.status, 1);
  assert.equal(ran.stdout, "");
  assert.match(ran.stderr, /^could not start: the integration branch local-only is not on origin: git push -u origin local-only\n$/);
  assert.equal(existsSync(worktree), false, "no worktree is created");
  assert.equal(git("branch", "--list", "issue-7-cheap"), "", "no branch is created");
});
