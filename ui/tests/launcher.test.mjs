// The npm package's launcher (danielrispler/plotkeeper#706): `npm/launcher.js` runs the real `plotkeeper` from the
// platform package npm installed beside it, and passes its arguments, standard streams, exit code and signals
// through. Each test lays out a package as npm installs it, with a stand-in binary, and runs the launcher as a process.
// Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { chmodSync, copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const platform = `${process.platform}-${process.arch}`;
// The platform package npm installs on this machine.
const platformPackage = process.platform === "darwin" ? "plotkeeper-darwin" : `plotkeeper-${platform}`;

// A stand-in for the real binary. `echo` prints its arguments, then its stdin, writes to stderr and exits with
// $STAND_IN_CODE; `outlive` says it is ready, says each signal it gets and exits with 5 after half a second; `wait` says it is ready, then answers SIGINT with exit 0 and SIGTERM with exit 7, each said on
// stdout; `die` kills itself with SIGHUP.
const standIn = `#!${process.execPath}
const [mode, ...args] = process.argv.slice(2);
if (mode === "echo") {
  const input = require("node:fs").readFileSync(0, "utf8");
  process.stdout.write(JSON.stringify(args) + "\\n" + input);
  process.stderr.write("to stderr\\n");
  process.exit(Number(process.env.STAND_IN_CODE));
} else if (mode === "outlive") {
  for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => process.stdout.write("got " + signal + "\\n"));
  setTimeout(() => process.exit(5), 500);
  process.stdout.write("ready\\n");
} else if (mode === "wait") {
  process.on("SIGINT", () => { process.stdout.write("got SIGINT\\n"); process.exit(0); });
  process.on("SIGTERM", () => { process.stdout.write("got SIGTERM\\n"); process.exit(7); });
  // Gives up after 10s, so a stand-in no signal reached does not outlive the test.
  setTimeout(() => process.exit(9), 10000);
  process.stdout.write("ready\\n");
} else if (mode === "die") {
  process.kill(process.pid, "SIGHUP");
}
`;

// The launcher package in a throwaway folder, with this machine's platform package under its node_modules unless
// `withPlatform` is false; `holding` and `binary` name another platform's. Returns the launcher's path.
function installed(t, { withPlatform = true, holding = platformPackage, binary = "plotkeeper" } = {}) {
  const dir = mkdtempSync(join(tmpdir(), "plotkeeper-launcher-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const launcher = join(dir, "plotkeeper", "launcher.js");
  mkdirSync(dirname(launcher));
  copyFileSync(resolve(root, "npm/launcher.js"), launcher);
  copyFileSync(resolve(root, "npm/package.json"), join(dir, "plotkeeper", "package.json"));
  if (withPlatform) {
    const pkg = join(dir, "plotkeeper", "node_modules", holding);
    mkdirSync(join(pkg, "bin"), { recursive: true });
    writeFileSync(join(pkg, "package.json"), JSON.stringify({ name: holding, version: "0.0.0" }));
    writeFileSync(join(pkg, "bin", binary), standIn);
    chmodSync(join(pkg, "bin", binary), 0o755);
  }
  return launcher;
}

// Node's arguments that make the launcher at `launcher` see Windows on `arch`; the stand-in still runs on this machine.
function onWindows(launcher, arch) {
  const preload = join(dirname(launcher), "windows.cjs");
  writeFileSync(
    preload,
    `Object.defineProperty(process, "platform", { value: "win32" });
Object.defineProperty(process, "arch", { value: ${JSON.stringify(arch)} });
`,
  );
  return ["--require", preload, launcher];
}

// Node's arguments `args`, whose last is the launcher, with the launcher held right after it starts plotkeeper, as a busy
// machine can hold it (#1771), until `signalled` has sent its signal, or for 10s.
function held(args) {
  const folder = dirname(args.at(-1));
  const preload = join(folder, "held.cjs");
  writeFileSync(
    preload,
    `const { existsSync } = require("node:fs");
const childProcess = require("node:child_process");
const { spawn } = childProcess;
childProcess.spawn = (...args) => {
  const child = spawn(...args);
  const nap = new Int32Array(new SharedArrayBuffer(4));
  for (let i = 0; i < 1000 && !existsSync(${JSON.stringify(join(folder, "signalled"))}); i++) Atomics.wait(nap, 0, 0, 10);
  return child;
};
`,
  );
  return ["--require", preload, ...args];
}

// Starts the launcher, Node's arguments `launcher`, with `mode`, waits for the stand-in's "ready", sends `signal` to the launcher alone,
// writes the file `signalled` beside it, which lets a `held` launcher go on, and resolves with its stdout, exit code and signal.
function signalled(launcher, mode, signal) {
  return new Promise((done, failed) => {
    const child = spawn(process.execPath, [...[launcher].flat(), mode], { stdio: ["ignore", "pipe", "inherit"] });
    let stdout = "";
    child.stdout.on("data", (chunk) => {
      stdout += chunk;
      if (stdout !== "ready\n") return;
      child.kill(signal);
      writeFileSync(join(dirname([launcher].flat().at(-1)), "signalled"), "");
    });
    child.on("error", failed);
    child.on("exit", (code, exitSignal) => done({ stdout, code, signal: exitSignal }));
  });
}

test("the launcher passes arguments, stdin, stdout, stderr and the exit code through", (t) => {
  // @law: launcher-passes-everything-through
  const launcher = installed(t);
  const run = spawnSync(process.execPath, [launcher, "echo", "a b", "--yes", ""], {
    input: "from stdin\n",
    encoding: "utf8",
    env: { ...process.env, STAND_IN_CODE: "3" },
  });
  assert.equal(run.stdout, `${JSON.stringify(["a b", "--yes", ""])}\nfrom stdin\n`);
  assert.equal(run.stderr, "to stderr\n");
  assert.equal(run.status, 3);
});

for (const [signal, code] of [["SIGINT", 0], ["SIGTERM", 7]]) {
  test(`the launcher passes ${signal} to plotkeeper and exits as plotkeeper does`, async (t) => {
    // @law: launcher-passes-everything-through
    const expected = { stdout: `ready\ngot ${signal}\n`, code, signal: null };
    assert.deepEqual(await signalled(installed(t), "wait", signal), expected);
    assert.deepEqual(await signalled(held([installed(t)]), "wait", signal), expected, "sent as soon as plotkeeper started");
  });
}

for (const arch of ["x64", "arm64"]) {
  test(`on Windows ${arch} the launcher runs its package's plotkeeper.exe`, (t) => {
    // @law: launcher-passes-everything-through
    const launcher = installed(t, { holding: `@danielrispler/plotkeeper-win32-${arch}`, binary: "plotkeeper.exe" });
    const run = spawnSync(process.execPath, [...onWindows(launcher, arch), "echo", "a b"], {
      input: "from stdin\n",
      encoding: "utf8",
      env: { ...process.env, STAND_IN_CODE: "3" },
    });
    assert.equal(run.stdout, `${JSON.stringify(["a b"])}\nfrom stdin\n`, run.stderr);
    assert.equal(run.status, 3);
  });
}

// SIGTERM is left out: Windows never delivers it to a Node listener.
for (const signal of ["SIGINT", "SIGHUP"]) {
  test(`on Windows the launcher forwards no ${signal} and waits for plotkeeper to exit`, async (t) => {
    // @law: launcher-passes-everything-through
    const launcher = () => onWindows(installed(t, { holding: "@danielrispler/plotkeeper-win32-x64", binary: "plotkeeper.exe" }), "x64");
    const expected = { stdout: "ready\n", code: 5, signal: null };
    assert.deepEqual(await signalled(launcher(), "outlive", signal), expected);
    assert.deepEqual(await signalled(held(launcher()), "outlive", signal), expected, "sent as soon as plotkeeper started");
  });
}

test("a plotkeeper Windows refuses to start fails with a message naming the file and Smart App Control", (t) => {
  const launcher = installed(t, { holding: "@danielrispler/plotkeeper-win32-arm64", binary: "plotkeeper.exe" });
  const args = onWindows(launcher, "arm64");
  // What Node does there when Windows blocks a program (error 4551): `spawn` throws, with no "error" event.
  const refuse = join(dirname(launcher), "refuse.cjs");
  writeFileSync(refuse, 'require("node:child_process").spawn = () => { throw new Error("spawn UNKNOWN"); };\n');
  const run = spawnSync(process.execPath, ["--require", refuse, ...args, "--version"], { encoding: "utf8" });
  assert.equal(run.status, 1);
  assert.match(run.stderr, /^plotkeeper: could not start .*plotkeeper\.exe: spawn UNKNOWN\. .*Smart App Control/);
  assert.equal(run.stderr.trim().split("\n").length, 1, run.stderr);
});

test("a plotkeeper killed by a signal leaves the launcher killed by the same signal", (t) => {
  const run = spawnSync(process.execPath, [installed(t), "die"], { encoding: "utf8" });
  assert.equal(run.signal, "SIGHUP");
});

test("a missing platform package fails with a message naming the platform and the package", (t) => {
  const run = spawnSync(process.execPath, [installed(t, { withPlatform: false }), "--version"], { encoding: "utf8" });
  assert.equal(run.status, 1);
  assert.equal(run.stdout, "");
  assert.match(run.stderr, new RegExp(`plotkeeper: no plotkeeper for ${platform}: the package ${platformPackage}`));
  assert.match(run.stderr, /--omit=optional/);
});
