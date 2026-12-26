// `sh scripts/check/muzzle.sh <rule> <command...>`, which every heavy npm script runs its heavy command through, driven as a process with a PATH that has no `muzzle`, or a fake one that records how it was called and runs the rest as
// muzzle would once admitted. The wrapped command prints the limits it was given. These tests run no real muzzle.
import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";

const root = join(import.meta.dirname, "../..");
const script = join(root, "scripts/check/muzzle.sh");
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

const gate = (dir, rule, env = {}, command = ["/bin/sh", "-c", limits]) => {
  const base = { ...process.env, PATH: `${join(dir, "bin")}:/usr/bin:/bin` };
  for (const name of ["IN_MUZZLE", "MUZZLE_HOLD", "MUZZLE_MISSING", "GATE_REPORT", "CARGO_BUILD_JOBS", "NEXTEST_TEST_THREADS"]) delete base[name];
  return spawnSync("/bin/sh", [script, rule, ...command], { cwd: dir, env: { ...base, ...env }, encoding: "utf8" });
};

test("without muzzle on PATH the command runs as before, its exit code passed through and its limits untouched", () => {
  const ran = gate(scratch(), "rust-full");
  assert.equal(ran.status, 3, ran.stderr);
  assert.equal(ran.stdout, "|\n");
  assert.equal(ran.stderr, "check: muzzle is not on PATH, so rust-full runs without its queue\n");
});

// A rule of muzzle's config has its weight there; any other is a label, which claims 3 slots and runs as many tests at once.
// `demo-check` measures the processor, so it claims every slot: muzzle cuts a claim to its budget.
for (const [rule, want, slots] of [["rust-full", "5|4", []], ["check-fast", "5|4", []], ["snap-all", "9|", []], ["snap-focused", "9|", []], ["check-windows", "9|3", ["--slots", "3"]], ["demo-check", "9|3", ["--slots", "99"]]]) {
  test(`with muzzle, ${rule} queues by its rule with both timeouts, then runs with its limits set after admission`, () => {
    const dir = scratch(admits);
    const report = join(dir, "a report.json");
    const ran = gate(dir, rule, { GATE_REPORT: report, CARGO_BUILD_JOBS: "9" });
    assert.equal(ran.status, 3, ran.stderr);
    // An inherited CARGO_BUILD_JOBS=9 is replaced only by the rule that sets it.
    assert.equal(ran.stdout, `${want}\n`);
    const args = readFileSync(join(dir, "args"), "utf8").split("\n").slice(0, -1);
    assert.deepEqual(args, ["run", "--rule", rule, "--timeout", "600", "--run-timeout", "900", ...slots, "--report", report, "--", "sh", script, rule, "/bin/sh", "-c", limits]);
  });
}

// `npm run check` runs clippy, the map check and the Rust tests through the script too, inside its own claim.
const nested = ["/bin/sh", script, "clippy", "/bin/sh", "-c", limits];

test("a command inside a claim runs in it at once and asks muzzle for nothing", () => {
  const dir = scratch(`echo asked >> "$(dirname "$0")/../asked"\n${admits}`);
  const ran = gate(dir, "check-fast", {}, nested);
  assert.equal(ran.status, 3, ran.stderr);
  assert.equal(ran.stdout, "5|4\n", "it keeps the claim's limits");
  assert.equal(readFileSync(join(dir, "asked"), "utf8"), "asked\n");
});

test("without muzzle, commands that run through the script in one another say so once", () => {
  const ran = gate(scratch(), "rust-full", {}, nested);
  assert.equal(ran.status, 3, ran.stderr);
  assert.equal(ran.stderr, "check: muzzle is not on PATH, so rust-full runs without its queue\n");
});

// The `git` the wrapped command finds first on PATH (#803). On macOS `/usr/bin/git` is a stub that runs `xcrun` on every
// call, so the script puts the `git` it forwards to right before `/usr/bin`; any other first `git`, such as a test's fake,
// stays first. The command prints its `git` and its PATH, whose other folders must keep their places.
const xcodeGit = process.platform === "darwin" ? spawnSync("xcrun", ["-f", "git"], { encoding: "utf8" }).stdout.trim() : "";
const stub = { skip: !xcodeGit && "no xcrun git here", want: (bin) => `${xcodeGit} ${bin}:${dirname(xcodeGit)}:/usr/bin:/bin` };
const GIT_ON_PATH = [
  { kind: "the macOS stub `/usr/bin/git`", muzzle: admits, ...stub },
  { kind: "the macOS stub and no muzzle", ...stub },
  { kind: "the macOS stub, in a claim inside another", muzzle: admits, nested: true, ...stub },
  { kind: "a fake `git` before the stub", skip: false, muzzle: admits, nested: false, fake: true, want: (bin) => `${bin}/git ${bin}:/usr/bin:/bin` },
];

for (const { kind, skip, muzzle, nested, fake, want } of GIT_ON_PATH) {
  test(`the wrapped command's git, with ${kind} first on PATH`, { skip }, () => {
    const dir = scratch(muzzle);
    if (fake) writeFileSync(join(dir, "bin/git"), "#!/bin/sh\n", { mode: 0o755 });
    const command = ["/bin/sh", "-c", 'echo "$(command -v git) $PATH"'];
    const ran = gate(dir, "core-tests", {}, nested ? ["/bin/sh", script, "clippy", ...command] : command);
    assert.equal(ran.status, 0, ran.stderr);
    assert.equal(ran.stdout.trim(), want(join(dir, "bin")));
  });
}

// What takes several cores for more than a moment: a build or a run of Rust, every Node test, Chrome's pictures.
const HEAVY = /\bcargo (\+\S+ )?(bench|build|check|clippy|install|nextest|run|test)\b|\bnode scripts\/snap\/|\bffmpeg\b/;
const QUEUED = /scripts\/check\/muzzle\.sh"? [a-z-]+ /;
/** The heavy commands of a script's text that do not go through the queue. */
const unqueued = (text) => text.split(/&&|\|\||;|\n/).map((line) => line.trim()).filter((line) => !line.startsWith("#") && HEAVY.test(line) && !QUEUED.test(line));

test("every heavy command of an npm script and of a shell script goes through the queue", () => {
  assert.deepEqual(unqueued("npm run build && cargo build --locked\nsh scripts/check/muzzle.sh x cargo test"), ["cargo build --locked"]);
  const { scripts } = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
  const files = execFileSync("git", ["ls-files", "*.sh", ":!archive"], { cwd: root, encoding: "utf8" }).split("\n").filter(Boolean);
  assert.ok(files.includes("scripts/npm/pack.sh"));
  const found = [...Object.entries(scripts), ...files.map((file) => [file, readFileSync(join(root, file), "utf8")])]
    .flatMap(([name, text]) => unqueued(text).map((line) => `${name}: ${line}`));
  assert.deepEqual(found, []);
});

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
