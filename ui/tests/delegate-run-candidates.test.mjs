// `delegate.mjs run`'s cheap candidates: which models it starts, the silent ones it marks out, a process a worker
// leaves holding its output, and a run that could not start. Stand-ins for `opencode`, `npm`, `gh` and `herdr` are first on the PATH. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { gone, scratchRun, script } from "./delegate-fixtures.mjs";

const two = [
  { cli: "opencode", model: "opencode/a-free", variant: { medium: null, high: "high" } },
  { cli: "opencode", model: "opencode/b-free", variant: { medium: "medium", high: "high" } },
];

// A silence limit long enough that a worker that does answer is never killed while Node starts it, even on a loaded
// machine: at 300 ms the healthy candidate was once killed as silent too.
const HEALTHY_SILENCE_MS = "2000";

const models = (calls) => calls.map((call) => call.argv[call.argv.indexOf("-m") + 1].split("#")[0]);

const nextMidnight = () => {
  const midnight = new Date();
  midnight.setUTCHours(24, 0, 0, 0);
  return midnight.getTime();
};

// Each row: how the first candidate ends, its result in the Route outcome, and the earliest and latest time its mark
// may hold, from the run's start and end.
for (const [what, fake, result, until] of /** @type {[string, Record<string, string>, string, (start: number, end: number) => [number, number]][]} */ ([
  ["a silent worker is killed", { FAKE_SILENT_MODELS: "opencode/a-free" }, "silent", () => [nextMidnight(), nextMidnight()]],
  ["a worker at its free-usage limit", { FAKE_LIMIT_MODELS: "opencode/a-free", FAKE_RETRY_AFTER_MS: "36503000" }, "limit", (start, end) => [start + 36503000, end + 36503000]],
  ["a worker at a 429 that gives no retry time", { FAKE_LIMIT_MODELS: "opencode/a-free", FAKE_LIMIT_KIND: "rate" }, "limit", () => [nextMidnight(), nextMidnight()]],
])) {
  test(`run: ${what}, marked out, and the next candidate runs in the reset worktree`, () => {
    const { repo, run, worktree } = scratchRun({ cheap: two });
    const start = Date.now();
    const ran = run({ FAKE_OPENCODE: "edit", DELEGATE_SILENCE_MS: HEALTHY_SILENCE_MS, ...fake });
    const end = Date.now();
    assert.equal(ran.status, 0, ran.stderr);
    const lines = ran.stdout.trimEnd().split("\n");
    assert.equal(lines[0], "pass");
    assert.match(lines.at(-1), new RegExp(`^Route outcome: cheap·medium opencode/a-free → ${result} → opencode/b-free → pass \\| \\d+m; \\d+m$`));
    assert.deepEqual(models(ran.calls("opencode")), ["opencode/a-free", "opencode/b-free"]);
    assert.equal(existsSync(join(worktree, "stray.txt")), false, "the first worker's file is cleaned away");
    assert.equal(readFileSync(join(worktree, "shared.txt"), "utf8"), "the worker's line\n");
    const marks = JSON.parse(readFileSync(join(repo, ".git/delegate-marks.json"), "utf8"));
    assert.deepEqual(Object.keys(marks), ["opencode/a-free"]);
    const [earliest, latest] = until(start, end);
    const marked = Date.parse(marks["opencode/a-free"]);
    assert.ok(marked >= earliest && marked <= latest, `marked out until ${marks["opencode/a-free"]}`);
  });
}

test("run: a model marked out today is skipped by the next run, and with none left the run escalates as silent", () => {
  const scratch = scratchRun({ cheap: two });
  scratch.run({ FAKE_OPENCODE: "edit", FAKE_SILENT_MODELS: "opencode/a-free", DELEGATE_SILENCE_MS: HEALTHY_SILENCE_MS });
  const second = scratch.run({ FAKE_OPENCODE: "edit", FAKE_SILENT_MODELS: "opencode/b-free", DELEGATE_SILENCE_MS: "300" });
  assert.equal(second.status, 0, second.stderr);
  assert.deepEqual(models(second.calls("opencode")), ["opencode/a-free", "opencode/b-free", "opencode/b-free"], "the second run skips a-free");
  const lines = second.stdout.trimEnd().split("\n");
  assert.equal(lines[0], "escalate medium (silent)");
  assert.match(lines.at(-1), /^Route outcome: cheap·medium opencode\/b-free → silent \| \d+m$/);
  gone(scratch);
  const third = scratch.run({ FAKE_OPENCODE: "edit" });
  assert.equal(third.stdout, `escalate medium (marked out until ${new Date(nextMidnight()).toISOString()})\n`);
  assert.equal(third.calls("opencode").length, 3, "no worker starts when every model is marked out");
  assert.equal(third.calls("npm").filter((call) => call.argv[0] === "ci").length, 2, "nor npm ci");
});

test("run: a mark from an earlier UTC day has expired", () => {
  const scratch = scratchRun({ cheap: two });
  writeFileSync(join(scratch.repo, ".git/delegate-silent.json"), JSON.stringify({ "opencode/a-free": "2020-01-02T00:00:00.000Z" }));
  const ran = scratch.run({ FAKE_OPENCODE: "edit" });
  assert.deepEqual(models(ran.calls("opencode")), ["opencode/a-free"]);
});

/** A PATH with the stand-ins and node only, so that a stand-in removed from `bin` is missing, never the real one. */
const bare = (dir) => {
  mkdirSync(join(dir, "node-bin"));
  symlinkSync(process.execPath, join(dir, "node-bin/node"));
  return `${join(dir, "bin")}:${join(dir, "node-bin")}:/usr/bin:/bin`;
};

test("run: with opencode missing, the run could not start: exit 1, and no worktree or branch left", () => {
  const scratch = scratchRun();
  rmSync(join(scratch.dir, "bin/opencode"));
  const ran = scratch.run({ FAKE_OPENCODE: "edit", PATH: bare(scratch.dir) });
  assert.equal(ran.status, 1, ran.stderr);
  assert.match(ran.stderr, /^could not start: opencode .*ENOENT/);
  assert.equal(ran.stdout, "");
  gone(scratch);
});

test("run: with no cheap candidate in opencode's models, the run could not start: exit 1, and no worker or worktree", () => {
  const scratch = scratchRun({ cheap: two });
  const ran = scratch.run({ FAKE_OPENCODE: "edit", FAKE_MODELS: "opencode/beam-free,opencode/big-pickle" });
  assert.equal(ran.status, 1, ran.stderr);
  assert.equal(ran.stderr, "could not start: opencode serves none of the cheap models opencode/a-free, opencode/b-free\n");
  assert.equal(ran.stdout, "");
  assert.deepEqual(ran.calls("opencode"), []);
  gone(scratch);
});

test("run: with one cheap candidate left in opencode's models, the run goes on with that one, not the first", () => {
  const ran = scratchRun({ cheap: two }).run({ FAKE_OPENCODE: "edit", FAKE_MODELS: "opencode/b-free" });
  assert.equal(ran.status, 0, ran.stderr);
  assert.match(ran.stdout, /^pass\n/);
  assert.deepEqual(models(ran.calls("opencode")), ["opencode/b-free"], "the unserved a-free never runs");
});

// The mark is in the file's name before #919, which is still read.
test("run: with the served candidates all marked out, it escalates naming the earliest mark, without starting a worker", () => {
  const scratch = scratchRun({ cheap: two });
  writeFileSync(join(scratch.repo, ".git/delegate-silent.json"), JSON.stringify({ "opencode/b-free": "2999-01-01T00:00:00.000Z" }));
  const ran = scratch.run({ FAKE_OPENCODE: "edit", FAKE_MODELS: "opencode/b-free" });
  assert.equal(ran.status, 0, ran.stderr);
  assert.equal(ran.stdout, "escalate medium (marked out until 2999-01-01T00:00:00.000Z)\n");
  assert.deepEqual(ran.calls("opencode"), []);
});

test("run: a worker that exits 0 while a process it started holds its output gives pass, and that process is killed", () => {
  const scratch = scratchRun();
  const ran = scratch.run({ FAKE_OPENCODE: "linger", DELEGATE_SILENCE_MS: HEALTHY_SILENCE_MS });
  assert.equal(ran.status, 0, ran.stderr);
  assert.match(ran.stdout, /^pass\n/);
  const pid = Number(readFileSync(join(scratch.dir, "sleeper.pid"), "utf8"));
  assert.throws(() => process.kill(pid, 0), { code: "ESRCH" }, "the sleeper is gone");
});

test("run: standard tickets use ticket-routing, with an explicit file required for OpenCode", () => {
  const ran = spawnSync(process.execPath, [script, "run", "--ticket", "7", "--integration", "int", "--effort", "medium"], {
    cwd: scratchRun().dir,
    encoding: "utf8",
  });
  assert.equal(ran.status, 2, ran.stderr);
  assert.match(ran.stderr, /Use ticket-routing for standard ticket work.*requires --routing/);
});

test("run: with no cheap candidate, it escalates as silent without starting a worker", () => {
  const ran = scratchRun({ cheap: [] }).run({ FAKE_OPENCODE: "edit" });
  assert.equal(ran.status, 0, ran.stderr);
  assert.equal(ran.stdout, "escalate medium (silent)\n");
  assert.deepEqual(ran.calls("opencode"), []);
});
