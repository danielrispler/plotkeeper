// `smoke.sh`'s Windows counterpart (#1150): installs the launcher and this machine's platform package, packed into <dir> by
// scripts/npm/pack.sh, with no Rust on the PATH, in a fresh home and npm prefix, and checks them as a user meets them: `npx` of
// the tarballs, which with no terminal wires nothing and serves, then `npm i -g`, `plotkeeper --version`, the four binaries
// in the platform package, `plotkeeper install` with a stand-in `codex`, a start that serves the page, and a hook that
// still records once the packages are removed.
// A start is ended by force: Ctrl+C through the launcher needs a real console, so it is tried by hand.
// Run: `node scripts/npm/smoke-windows.mjs <dir>`.
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { closeSync, existsSync, mkdirSync, mkdtempSync, openSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, dirname, join, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
assert.ok(process.argv[2], "usage: node scripts/npm/smoke-windows.mjs <dir>");
const dir = resolve(process.argv[2]);
const { version } = JSON.parse(readFileSync(join(root, "npm/package.json"), "utf8"));
const platform = `@danielrispler/plotkeeper-win32-${process.arch}`;
// `npm pack` names a scoped package's tarball `<scope>-<name>`.
const tarballs = [platform.slice(1).replace("/", "-"), "plotkeeper"].map((name) => join(dir, `${name}-${version}.tgz`));
for (const tarball of tarballs) assert.ok(existsSync(tarball), `${tarball} is missing`);

// A space in the path, as in many a user's home folder.
const work = mkdtempSync(join(tmpdir(), "plotkeeper smoke "));
const home = join(work, "home");
const prefix = join(work, "prefix");
const agents = join(work, "agents");
for (const folder of [home, prefix, agents]) mkdirSync(folder);
// Install looks for `codex` on the PATH and never runs it.
writeFileSync(join(agents, "codex.cmd"), "@exit /b 1\r\n");

const system = join(process.env.SystemRoot, "System32");
const git = spawnSync(join(system, "where.exe"), ["git.exe"], { encoding: "utf8" }).stdout.split(/\r?\n/)[0];
assert.ok(git, "git is not on the PATH");
const nodeBin = dirname(process.execPath);
const path = [prefix, nodeBin, agents, dirname(git), system, join(system, "WindowsPowerShell", "v1.0")].join(delimiter);
// Windows' variable names ignore case, so the runner's own `Path` goes first.
const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => name.toUpperCase() !== "PATH"));
Object.assign(env, { PATH: path, HOME: home, USERPROFILE: home, PLOTKEEPER_NO_BROWSER: "1" });
for (const tool of ["cargo", "rustc"]) {
  assert.notEqual(spawnSync(join(system, "where.exe"), [tool], { env }).status, 0, `${tool} is on the PATH`);
}

const data = join(home, "AppData", "Local", "plotkeeper");
// npm's own scripts, since Node starts no `.cmd` without a shell.
const npm = (script) => join(nodeBin, "node_modules", "npm", "bin", `${script}-cli.js`);

function run(command, args, options = {}) {
  const result = spawnSync(command, args, { env, cwd: work, encoding: "utf8", ...options });
  const said = `${result.stdout}${result.stderr}`;
  console.log(`> ${command} ${args.join(" ")}\n${said}`);
  assert.equal(result.status, 0, `${command} ${args.join(" ")} failed: ${result.error ?? said}`);
  return result.stdout;
}

// The global `plotkeeper` command, the `.cmd` npm links into the prefix, which the PATH holds.
const plotkeeper = (args) => run(`plotkeeper ${args}`, [], { shell: true });

// Starts a plotkeeper with no terminal, checks that its first line on stdout is its address and that the page is
// served there, ends it with every process under it, and returns what it said on stderr.
async function serves(command, args, options = {}) {
  const [out, err] = ["out", "err"].map((name) => join(work, name));
  const files = [out, err].map((file) => openSync(file, "w"));
  const child = spawn(command, args, { env, cwd: work, stdio: ["ignore", ...files], ...options });
  for (const file of files) closeSync(file);
  const said = () => `${readFileSync(out, "utf8")}${readFileSync(err, "utf8")}`;
  try {
    const deadline = Date.now() + 60_000;
    while (!readFileSync(out, "utf8").includes("\n")) {
      assert.equal(child.exitCode, null, `plotkeeper stopped: ${said()}`);
      assert.ok(Date.now() < deadline, `plotkeeper printed no address: ${said()}`);
      await sleep(100);
    }
    const url = /^plotkeeper: (http\S+)/.exec(readFileSync(out, "utf8"))?.[1];
    assert.ok(url, `the first line on stdout is not the address: ${said()}`);
    // The address's token becomes a cookie on a redirect.
    const first = await fetch(url, { redirect: "manual" });
    const cookie = first.headers.getSetCookie().map((line) => line.split(";")[0]).join("; ");
    const page = await fetch(new URL(first.headers.get("location") ?? url, url), { headers: { cookie } });
    assert.match(await page.text(), /<title>Plotkeeper<\/title>/, `the page is not served at ${url}`);
  } finally {
    spawnSync(join(system, "taskkill.exe"), ["/T", "/F", "/PID", String(child.pid)]);
  }
  return readFileSync(err, "utf8");
}

try {
  const packages = tarballs.flatMap((tarball) => ["--package", tarball]);
  const said = await serves(process.execPath, [npm("npx"), "--yes", ...packages, "plotkeeper"]);
  assert.match(said, /plotkeeper install --yes/, "npx plotkeeper did not print the command that wires");
  assert.ok(!existsSync(join(home, ".codex")), "npx plotkeeper with no terminal wired Codex");

  run(process.execPath, [npm("npm"), "i", "-g", "--prefix", prefix, ...tarballs]);
  const modules = join(prefix, "node_modules");
  assert.deepEqual(readdirSync(modules).filter((name) => name.startsWith("plotkeeper")), ["plotkeeper"]);
  assert.deepEqual(readdirSync(join(modules, "@danielrispler")), [platform.split("/")[1]]);
  const bin = join(modules, platform, "bin");
  const hooks = ["plotkeeper-answer.exe", "plotkeeper-hook.exe"];
  assert.deepEqual(readdirSync(bin).sort(), [...hooks, "plotkeeper-run.exe", "plotkeeper.exe"]);
  assert.equal(plotkeeper("--version").trim(), `plotkeeper ${version}`);

  plotkeeper("install --yes");
  for (const name of hooks) {
    assert.ok(readFileSync(join(bin, name)).equals(readFileSync(join(data, "bin", name))), `install did not copy ${name}`);
    // Run here rather than read from install's own check, whose 1 second a busy runner can exceed.
    run(join(data, "bin", name), ["--check"]);
  }
  await serves("plotkeeper", [], { shell: true });

  // The packages go, as when Node is switched: the hook runs the data folder's copy, through PowerShell as Codex runs it.
  run(process.execPath, [npm("npm"), "rm", "-g", "--prefix", prefix, "plotkeeper", platform]);
  assert.ok(!existsSync(bin) && !existsSync(join(modules, "plotkeeper")), "the packages are still installed");
  const entries = JSON.parse(readFileSync(join(home, ".codex", "hooks.json"), "utf8"));
  const payload = join(work, "payload");
  writeFileSync(payload, JSON.stringify({ hook_event_name: "SessionStart", session_id: "smoke-1162", cwd: work }));
  const input = openSync(payload, "r");
  run("powershell.exe", ["-NoProfile", "-Command", entries.hooks.SessionStart[0].hooks[0].command], {
    stdio: [input, "pipe", "pipe"],
  });
  closeSync(input);
  const events = join(data, "events");
  const log = readdirSync(events).filter((name) => name.endsWith(".jsonl")).map((name) => readFileSync(join(events, name), "utf8"));
  assert.match(log.join(""), /smoke-1162/, "the hook recorded nothing after the packages were removed");
  console.log("smoke: ok");
} finally {
  // A process just ended can hold its files for a moment.
  rmSync(work, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
}
