// `node scripts/agents/delegate.mjs pick critic`, with a stand-in `agy` first on the PATH.
// These tests run no real `agy`. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, realpathSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";
import { pickCritic, script } from "./delegate-fixtures.mjs";

test("with both Gemini windows at their floors, pick critic runs the Gemini critic read-only and prints its findings", () => {
  const ran = pickCritic({ FAKE_AGY_5H: "0.5", FAKE_AGY_WEEKLY: "0.1", FAKE_AGY_RUN: "ok" });
  assert.equal(ran.status, 0, ran.stderr);
  assert.equal(
    ran.stdout,
    "critic: agy gemini-test-model\n\n1. high, contradiction: The store reads src/store.rs:7\n   Evidence: src/store.rs:1\n   The file has one line.\n",
  );
  const critic = ran.calls.find((call) => !call.argv.includes("/usage"));
  assert.ok(critic, "agy -p was not called for the critic");
  const argv = critic.argv;
  const after = (flag) => argv[argv.indexOf(flag) + 1];
  // Not plan mode, which ends the run at the first denied command (#618): agy's deny rules and the deny hook keep it
  // read-only. The rules hold when the hook fails, which agy lets through since 1.5.25 (#1426).
  assert.equal(argv.includes("--mode"), false);
  const deny = ["write_file(*)", "command(*)", "mcp(*)", "read_url(*)", "execute_url(*)", `read_file(${homedir()})`];
  assert.deepEqual(JSON.parse(argv.includes("--settings") ? after("--settings") : "null"), { permissions: { deny } }, "the critic ran without agy's deny rules");
  assert.equal(after("--model"), "gemini-test-model");
  assert.equal(after("--print-timeout"), "15m");
  assert.equal(after("--output-format"), "json");
  assert.equal(after("--json-schema"), join(critic.cwd, "review/schema.json"));
  assert.match(after("-p"), /check every claim/i);
  assert.match(after("-p"), /Your only working tool is read_file/);
  assert.equal(after("-p").includes("@"), false, "an at-sign may read a file past the hook");
  assert.notEqual(critic.cwd, ran.repo);
  assert.equal(critic.internal, "1");
  // It read the draft through the hook, in a worktree of HEAD whose files tree.txt lists.
  assert.deepEqual(ran.seen, [{ draft: "# A draft\n\nThe store reads `src/store.rs:7`.\n", worktree: true, tree: `${join(critic.cwd, "repo/src/store.rs")}\n` }]);
  // And left no throwaway folder or worktree behind.
  assert.equal(existsSync(critic.cwd), false);
  assert.equal(ran.worktrees.match(/^worktree /gm).length, 1, ran.worktrees);
});

test("a Gemini critic run with no findings says so", () => {
  const ran = pickCritic({ FAKE_AGY_5H: "0.9", FAKE_AGY_WEEKLY: "0.9", FAKE_AGY_RUN: "none" });
  assert.equal(ran.status, 0, ran.stderr);
  assert.equal(ran.stdout, "critic: agy gemini-test-model\n\nNo findings.\n");
});

// A breakdown's critic gets a brief of its own: the routing rules to hold the routes to, not only claims to check.
const BREAKDOWN = /^You are the critic of a draft ticket breakdown[\s\S]*Routing section of docs\/agents\/issue-tracker\.md[\s\S]*Risk isolation[\s\S]*CI[\s\S]*departs from the spec[\s\S]*Daniel/;

test("pick critic --breakdown gives the Gemini critic and the Claude fallback the breakdown brief, then the breakdown", () => {
  const gemini = pickCritic({ FAKE_AGY_5H: "0.9", FAKE_AGY_WEEKLY: "0.9", FAKE_AGY_RUN: "ok" }, "breakdown");
  assert.equal(gemini.status, 0, gemini.stderr);
  const argv = gemini.calls.find((call) => !call.argv.includes("/usage")).argv;
  const brief = argv[argv.indexOf("-p") + 1];
  assert.match(brief, BREAKDOWN);
  assert.match(brief, /The breakdown, with its spec: \S+\/review\/draft\.md/);
  assert.equal(gemini.seen[0].draft, "# A draft\n\nThe store reads `src/store.rs:7`.\n");
  const claude = pickCritic({ FAKE_AGY_5H: "0.49", FAKE_AGY_WEEKLY: "0.9" }, "breakdown");
  assert.equal(claude.status, 0, claude.stderr);
  const { head, prompt } = claudeCritic(claude.stdout);
  assert.match(head, /^critic: claude opus effort high\n/);
  assert.match(prompt, BREAKDOWN);
  assert.match(prompt, /\n\nThe breakdown, with its spec:\n\n# A draft\n\nThe store reads `src\/store\.rs:7`\.\n$/);
  assert.ok(brief.startsWith(prompt.slice(0, prompt.indexOf("\n\nThe breakdown, with its spec:"))), "the Claude critic gets the brief Gemini got");
});

for (const [what, args] of [
  ["neither --spec nor --breakdown", []],
  ["both --spec and --breakdown", ["--spec", "a.md", "--breakdown", "b.md"]],
]) {
  test(`pick critic with ${what} is a usage error`, () => {
    const ran = spawnSync(process.execPath, [script, "pick", "critic", ...args], { encoding: "utf8" });
    assert.equal(ran.status, 2);
    assert.match(ran.stderr, /one of --spec <draft> or --breakdown <draft> is required/);
  });
}

const ranCritic = (calls) => calls.some((call) => !call.argv.includes("/usage"));

/** Splits what `pick critic` printed for a Claude critic into its first lines and the prompt it printed after them. */
const claudeCritic = (stdout) => {
  const [head, ...rest] = stdout.split("\n\n");
  return { head, prompt: rest.join("\n\n") };
};

// The prompt a Claude critic gets: the critic's brief, then the draft.
const BRIEFED = /^You are the critic of a draft spec[\s\S]*Check every claim[\s\S]*\n\nThe draft:\n\n# A draft\n\nThe store reads `src\/store\.rs:7`\.\n$/;

test("with the 5-hour window below its floor, pick critic names Opus at high and prints its prompt, without running Gemini", () => {
  const ran = pickCritic({ FAKE_AGY_5H: "0.49", FAKE_AGY_WEEKLY: "0.9", FAKE_AGY_RUN: "ok" });
  assert.equal(ran.status, 0, ran.stderr);
  const { head, prompt } = claudeCritic(ran.stdout);
  assert.equal(head, "critic: claude opus effort high\nwhy: agy gemini-test-model has 49% of its 5h window and 90% of its weekly window left, under its floors of 50% and 10%");
  assert.match(prompt, BRIEFED);
  assert.equal(ranCritic(ran.calls), false);
});

test("with the weekly window below its floor, pick critic names Opus at high without running Gemini", () => {
  const ran = pickCritic({ FAKE_AGY_5H: "0.9", FAKE_AGY_WEEKLY: "0.09", FAKE_AGY_RUN: "ok" });
  assert.equal(ran.status, 0, ran.stderr);
  const { head, prompt } = claudeCritic(ran.stdout);
  assert.equal(head, "critic: claude opus effort high\nwhy: agy gemini-test-model has 90% of its 5h window and 9% of its weekly window left, under its floors of 50% and 10%");
  assert.match(prompt, BRIEFED);
  assert.equal(ranCritic(ran.calls), false);
});

test("with no quota reading, pick critic names Opus at high without running Gemini", () => {
  const ran = pickCritic({ FAKE_AGY_USAGE: "none", FAKE_AGY_RUN: "ok" });
  assert.equal(ran.status, 0, ran.stderr);
  const { head, prompt } = claudeCritic(ran.stdout);
  assert.equal(head, "critic: claude opus effort high\nwhy: agy gemini-test-model gave no quota reading");
  assert.match(prompt, BRIEFED);
  assert.equal(ran.calls.length, 1);
  assert.ok(ran.calls[0].argv.includes("/usage"));
});

test("with the temp folder inside the home folder, pick critic runs no Gemini critic and names Opus at high, saying why", () => {
  // The critic's temp folder is made in the system's, which this home then holds.
  const home = realpathSync(tmpdir());
  const ran = pickCritic({ FAKE_AGY_5H: "0.9", FAKE_AGY_WEEKLY: "0.9", FAKE_AGY_RUN: "ok", HOME: home, USERPROFILE: home });
  assert.equal(ran.status, 0, ran.stderr);
  const { head, prompt } = claudeCritic(ran.stdout);
  assert.match(head, /^critic: claude opus effort high\nwhy: agy gemini-test-model failed: the temp folder \S+ is inside the home folder/);
  assert.match(prompt, BRIEFED);
  assert.equal(ranCritic(ran.calls), false);
});

for (const [run, said] of [
  ["fail", "agy gemini-test-model failed: exit 1: something broke"],
  ["error", "agy gemini-test-model failed: status ERROR (conversation conv-test)"],
  ["empty", "agy gemini-test-model answered nothing (status SUCCESS, conversation conv-test)"],
  ["pointer", "agy gemini-test-model answered only with a pointer to implementation_plan.md (conversation conv-test)"],
  ["noread", "agy gemini-test-model read no file, so it saw no draft (conversation conv-test)"],
  ["timeout", "agy gemini-test-model was cut at 15 minutes"],
]) {
  test(`a Gemini critic run that ends with "${run}" names Opus at high as the fallback, with the brief Gemini got`, () => {
    const ran = pickCritic({ FAKE_AGY_5H: "0.9", FAKE_AGY_WEEKLY: "0.9", FAKE_AGY_RUN: run });
    assert.equal(ran.status, 0, ran.stderr);
    const { head, prompt } = claudeCritic(ran.stdout);
    assert.equal(head, `critic: claude opus effort high\nwhy: ${said}`);
    assert.equal(ranCritic(ran.calls), true);
    assert.match(prompt, BRIEFED);
    const gemini = ran.calls.find((call) => !call.argv.includes("/usage")).argv;
    const critic = prompt.slice(0, prompt.indexOf("\n\nThe draft:"));
    assert.ok(gemini[gemini.indexOf("-p") + 1].startsWith(critic), "the Claude critic gets the brief Gemini got");
  });
}
