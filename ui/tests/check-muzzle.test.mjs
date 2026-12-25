// `sh scripts/check/muzzle.sh <rule> <command...>`, which `npm run check`, `npm run check:fast`, `npm run snap` and `npm run snap:all` run first,
// driven as a process with a PATH that has no `muzzle`, or a fake one that records how it was called and runs the rest as
// muzzle would once admitted. The wrapped command prints the limits it was given. These tests run no real muzzle.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const script = join(import.meta.dirname, "../../scripts/check/muzzle.sh");
const limits = 'echo "$CARGO_BUILD_JOBS|$NEXTEST_TEST_THREADS"; exit 3';

/** A folder with a `bin/` for PATH; `muzzle` is the fake's script body, or none for a PATH without muzzle. */
const scratch = (muzzle) => {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), "check-muzzle-test-")));
  mkdirSync(join(dir, "bin"));
  if (muzzle) writeFileSync(join(dir, "bin/muzzle"), `#!/bin/sh\n${muzzle}`, { mode: 0o755 });
  // The machine's own muzzle may sit beside node, so node gets a folder of its own.
  symlinkSync(process.execPath, join(dir, "bin/node"));
  return dir;
};

// Records its arguments one per line, then runs what follows `--` with a hold, as an admitted `muzzle run` does.
const admits = 'printf "%s\\n" "$@" > "$(dirname "$0")/../args"\nwhile [ "$1" != "--" ]; do shift; done\nshift\nMUZZLE_HOLD=2:1:1 exec "$@"\n';

const gate = (dir, rule, env = {}) => {
  const base = { ...process.env, PATH: `${join(dir, "bin")}:/usr/bin:/bin` };
  for (const name of ["IN_MUZZLE", "MUZZLE_HOLD", "GATE_REPORT", "CARGO_BUILD_JOBS", "NEXTEST_TEST_THREADS"]) delete base[name];
  return spawnSync("/bin/sh", [script, rule, "/bin/sh", "-c", limits], { cwd: dir, env: { ...base, ...env }, encoding: "utf8" });
};

test("without muzzle on PATH the command runs as before, its exit code passed through and its limits untouched", () => {
  const ran = gate(scratch(), "rust-full");
  assert.equal(ran.status, 3, ran.stderr);
  assert.equal(ran.stdout, "|\n");
  assert.equal(ran.stderr, "check: muzzle is not on PATH, so rust-full runs without its queue\n");
});

for (const [rule, want] of [["rust-full", "5|4"], ["check-fast", "5|4"], ["snap-all", "9|"], ["snap-focused", "9|"]]) {
  test(`with muzzle, ${rule} queues by its rule with both timeouts, then runs with its limits set after admission`, () => {
    const dir = scratch(admits);
    const report = join(dir, "a report.json");
    const ran = gate(dir, rule, { GATE_REPORT: report, CARGO_BUILD_JOBS: "9" });
    assert.equal(ran.status, 3, ran.stderr);
    // An inherited CARGO_BUILD_JOBS=9 is replaced only by the rule that sets it.
    assert.equal(ran.stdout, `${want}\n`);
    const args = readFileSync(join(dir, "args"), "utf8").split("\n").slice(0, -1);
    assert.deepEqual(args, ["run", "--rule", rule, "--timeout", "600", "--run-timeout", "900", "--report", report, "--", "sh", script, rule, "/bin/sh", "-c", limits]);
  });
}

test("with muzzle and no GATE_REPORT, no --report is passed", () => {
  const dir = scratch(admits);
  gate(dir, "snap-all");
  assert.equal(readFileSync(join(dir, "args"), "utf8").includes("--report"), false);
});

test("a muzzle that fails fails the gate with its own exit code, and the command never runs", () => {
  const ran = gate(scratch('echo "muzzle: gave up after 600s queued" >&2\nexit 75\n'), "rust-full");
  assert.equal(ran.status, 75);
  assert.equal(ran.stdout, "");
  assert.equal(ran.stderr, "muzzle: gave up after 600s queued\n");
});

test("IN_MUZZLE without a MUZZLE_HOLD stops before the command runs", () => {
  const ran = gate(scratch(admits), "rust-full", { IN_MUZZLE: "1" });
  assert.equal(ran.status, 125);
  assert.equal(ran.stdout, "");
  assert.match(ran.stderr, /no MUZZLE_HOLD/);
});
