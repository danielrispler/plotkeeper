// What the agents on the map cost (spec #1556, "Performance"; #1565), by hand:
//   muzzle run --rule snap-all --slots 9 --run-timeout 900 -- node scripts/snap/load.mjs [--seconds 76] [--shots <folder>] <name>=<checkout> ...
// Each checkout holds a release build (`npm run build`, then `sh scripts/check/muzzle.sh load-build cargo build --release --locked -p studio-server`), so today's build and a new one
// are measured in one run, side by side: a Mac slows its cores when they have little to do, and the same work is then a larger share of one, so
// two builds compare only under the same clock. Each gets its own plotkeeper on a throwaway home and a repository with the 28-part map of the
// `mapAgentsDense` fixture, and its own Chrome with the machine's graphics, 1440x900 at 2x. Six scripted agents write the event log as the
// hook does. Every number is CPU time as a share of one core: `page` is Chrome's renderer and graphics processes, which the budget is for, and
// `server` is plotkeeper with the `git` it runs. On a Mac `work` is what the page's two processes did, in millions of instructions a second,
// which no clock changes, and `clock` how fast the cores ran it.
// - at rest: the six run and nothing happens (budget 1%).
// - working: at the pace measured on real sessions, a step every 6 s, a change every 19 s, 76 s on a part (budget 6%), for `--seconds`: at 76 each
//   of the six travels once. Past five minutes it says every five what is used so far.
// - frames: the same, with Chrome's own record of its frames on, which costs something itself (budget 1% dropped).
// - hidden: the same, with another tab in front (budget about 0%).
// Beside each: the page's memory after a forced collection, its elements, and the animations of the agents that are under way.
import assert from "node:assert/strict";
import { execFile, execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { appendFileSync, mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { parseArgs, promisify } from "node:util";
import { denseMap } from "./fixtures-agents.ts";

const chromePath = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const { values: options, positionals } = parseArgs({ allowPositionals: true, options: { seconds: { type: "string", default: "76" }, shots: { type: "string" } } });
const seconds = Number(options.seconds);
const builds = positionals.map((given) => ({ name: given.slice(0, given.indexOf("=")), checkout: resolve(given.slice(given.indexOf("=") + 1)) }));
assert(builds.length && builds.every(({ name }) => name) && seconds > 0, "usage: load.mjs [--seconds 76] [--shots <folder>] <name>=<checkout> ...");
const [REST, FRAMES, HIDDEN, SLICE] = [40, 40, 40, 300];

async function until(what, read, patience = 20_000) {
  for (const end = performance.now() + patience; performance.now() < end; await delay(50)) {
    const value = await read();
    if (value) return value;
  }
  throw Error(`timed out waiting for ${what}`);
}

const map = JSON.parse(denseMap());
const near = new Map(map.parts.map(({ id }) => [id, map.links.flatMap(({ from, to }) => (from === id ? [to] : to === id ? [from] : []))]));

// Six agents that write what their hooks would: each reads twice, then changes a file, and after four changes goes to another part, by turns
// along a line of the map and straight to one with none.
function agents(events, checkout) {
  const all = Array.from({ length: 6 }, (_, i) => ({ id: `load-${i}`, part: map.parts[i * 4 + 1].id, step: i * 2, moves: i }));
  let calls = 0;
  const write = (agent, fields) => {
    const now = Date.now();
    const line = { session_id: agent.id, cwd: checkout, prompt_id: `${agent.id}-1`, permission_mode: "acceptEdits", studio_agent: "claude", studio_pid: process.pid, studio_received_ms: now, ...fields };
    appendFileSync(join(events, `${new Date(now).toISOString().slice(0, 10)}.jsonl`), `${JSON.stringify(line)}\n`);
  };
  const call = (agent, tool_name, tool_input, tool_response) => {
    const tool_use_id = `toolu_${++calls}`;
    write(agent, { hook_event_name: "PreToolUse", tool_name, tool_input, tool_use_id });
    write(agent, { hook_event_name: "PostToolUse", tool_name, tool_input, tool_use_id, tool_response, duration_ms: 5 });
  };
  const step = (agent) => {
    if (agent.step && agent.step % 12 === 0) {
      const ways = near.get(agent.part);
      const others = map.parts.map(({ id }) => id).filter((id) => id !== agent.part && !ways.includes(id));
      const from = agent.moves % 2 ? others : ways.length ? ways : others;
      agent.part = from[(agent.moves++ * 7) % from.length];
    }
    const at = agent.step++;
    // Three files on a part, so that its pixels stay as few as a real agent's.
    const file_path = join(checkout, agent.part, `${agent.id}-${Math.floor(at / 3) % 3}.ts`);
    if (at % 3 < 2) return call(agent, "Read", { file_path: join(checkout, agent.part, "index.ts") }, { type: "text", file: { filePath: file_path, content: "" } });
    const [old_string, new_string] = [`${at - 1}`, `export const step = ${at};\n`];
    writeFileSync(file_path, new_string);
    call(agent, "Edit", { file_path, old_string, new_string, replace_all: false }, { filePath: file_path, structuredPatch: [{ oldStart: 1, oldLines: 1, newStart: 1, newLines: 1, lines: [`-${old_string}`, `+${new_string.trim()}`] }] });
  };
  for (const agent of all) {
    write(agent, { hook_event_name: "UserPromptSubmit", prompt: `Scripted work ${agent.id}` });
    for (let i = 0; i < 3; i++) step(agent);
  }
  let timer;
  let turn = 0;
  return {
    // One of the six every 6.33 s / 6.
    work: () => { timer = setInterval(() => step(all[turn++ % 6]), 6333 / 6); },
    rest: () => clearInterval(timer),
  };
}

async function startServer({ checkout: build }, work) {
  const [home, checkout] = [join(work, "home"), join(work, "load-repo")];
  const data = join(process.platform === "darwin" ? join(home, "Library/Application Support") : join(home, "data"), "plotkeeper");
  const events = join(data, "events");
  mkdirSync(events, { recursive: true });
  const env = {
    HOME: home, XDG_DATA_HOME: join(home, "data"), XDG_CACHE_HOME: join(home, "cache"), PATH: "/usr/bin:/bin:/usr/sbin:/sbin", SHELL: "/bin/sh", LC_ALL: "C",
    GIT_CONFIG_NOSYSTEM: "1", GIT_CONFIG_GLOBAL: "/dev/null", GIT_AUTHOR_NAME: "Load", GIT_AUTHOR_EMAIL: "load@example.com", GIT_COMMITTER_NAME: "Load", GIT_COMMITTER_EMAIL: "load@example.com",
    PLOTKEEPER_NO_BROWSER: "1", PLOTKEEPER_CARD_WRITER: "fake",
  };
  for (const { id } of map.parts) {
    mkdirSync(join(checkout, id), { recursive: true });
    writeFileSync(join(checkout, id, "index.ts"), `export const name = "${id}";\n`);
  }
  writeFileSync(join(checkout, "system-map.json"), JSON.stringify(map, null, 2));
  for (const args of [["init", "-q", "-b", "main"], ["add", "-A"], ["commit", "-qm", "The parts"]]) execFileSync("git", args, { cwd: checkout, env });
  const server = spawn(join(build, "target/release/plotkeeper"), [], { cwd: checkout, env, stdio: ["ignore", "pipe", "pipe"] });
  let said = "";
  for (const stream of [server.stdout, server.stderr]) stream.on("data", (chunk) => { said += chunk; });
  const url = await until("plotkeeper's address", () => {
    assert.equal(server.exitCode, null, `plotkeeper stopped: ${said}`);
    return /^plotkeeper: (http:\/\/127\.0\.0\.1:\S+)/m.exec(said)?.[1];
  });
  return { server, url, six: agents(events, checkout) };
}

// A DevTools connection: `send(method, params)`, and `heard`, called with each event.
async function connect(url, heard = () => {}) {
  const socket = new WebSocket(url);
  await once(socket, "open");
  const waits = new Map();
  let last = 0;
  socket.addEventListener("message", ({ data }) => {
    const { id, result, error, method, params } = JSON.parse(data);
    if (!id) return heard(method, params);
    const { done, fail } = waits.get(id);
    waits.delete(id);
    if (error) fail(Error(error.message));
    else done(result);
  });
  return (method, params = {}) => new Promise((done, fail) => {
    waits.set(++last, { done, fail });
    socket.send(JSON.stringify({ id: last, method, params }));
  });
}

async function startChrome(work, url) {
  const chrome = spawn(chromePath, ["--headless=new", "--remote-debugging-port=0", "--disable-background-networking", "--no-first-run", `--user-data-dir=${join(work, "chrome")}`, "--window-size=1440,900", "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
  let said = "";
  chrome.stderr.on("data", (chunk) => { said += chunk; });
  const root = await until("Chrome's DevTools port", () => /(ws:\/\/\S+)/.exec(said)?.[1]);
  const frames = { seen: {}, done: false };
  const browser = await connect(root, (method, params) => {
    if (method === "Tracing.tracingComplete") frames.done = true;
    if (method !== "Tracing.dataCollected") return;
    for (const { name, args } of params.value) {
      const state = name === "PipelineReporter" && (args?.chrome_frame_reporter ?? args?.frame_reporter)?.state;
      if (state) frames.seen[state] = (frames.seen[state] ?? 0) + 1;
    }
  });
  const targets = await (await fetch(`http://127.0.0.1:${new URL(root).port}/json`)).json();
  const page = await connect(targets.find(({ type }) => type === "page").webSocketDebuggerUrl);
  await page("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 2, mobile: false });
  await page("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "no-preference" }] });
  await page("Emulation.setFocusEmulationEnabled", { enabled: true });
  await page("Page.navigate", { url });
  const js = async (expression) => (await page("Runtime.evaluate", { expression, returnByValue: true })).result.value;
  await until("the 28 parts", async () => (await js('document.querySelectorAll("#map .plate").length')) === map.parts.length);
  return { chrome, browser, page, js, frames };
}

// Seconds of CPU so far. `ps -S` adds the processes that have ended to their parent, and its times are `[[dd-]hh:]mm:ss.cc`.
async function used({ browser, server }) {
  const { processInfo } = await browser("SystemInfo.getProcessInfo");
  const of = (kind) => processInfo.filter(({ type }) => type.toLowerCase() === kind).reduce((sum, { cpuTime }) => sum + cpuTime, 0);
  const time = execFileSync("ps", ["-S", "-o", "time=", "-p", String(server.pid)], { encoding: "utf8" }).trim();
  return { at: performance.now() / 1000, renderer: of("renderer"), gpu: of("gpu"), server: time.split(/[-:]/).reduce((sum, part) => sum * 60 + Number(part), 0) };
}

// What the page's processes did in the next `length` seconds: `top` counts it from one sample to the next. Nothing where it can't.
async function counted({ browser }, length) {
  if (process.platform !== "darwin") return () => "";
  const { processInfo } = await browser("SystemInfo.getProcessInfo");
  const ids = processInfo.filter(({ type }) => /^(renderer|gpu)$/i.test(type)).flatMap(({ id }) => ["-pid", String(id)]);
  const { stdout } = await promisify(execFile)("top", ["-l", "2", "-s", String(length), "-stats", "pid,instrs,cycles", ...ids]);
  const rows = stdout.split("PID").at(-1).split("\n").map((line) => line.trim().split(/\s+/).map(Number)).filter((row) => row.length === 3 && row[0] > 0);
  const [instructions, cycles] = [1, 2].map((at) => rows.reduce((sum, row) => sum + row[at], 0) / length);
  return (busy) => `   work ${(instructions / 1e6).toFixed(0)}M/s   clock ${(cycles / busy / 1e9).toFixed(1)} GHz`;
}

const share = (a, b, ...kinds) => `${((100 * kinds.reduce((sum, kind) => sum + b[kind] - a[kind], 0)) / (b.at - a.at)).toFixed(1)}%`;
async function measure(run, what, length) {
  const { name, page, js } = run;
  const start = await used(run);
  for (let left = length; left > 0; left -= SLICE) {
    const slice = Math.min(left, SLICE);
    const before = await used(run);
    const [work] = await Promise.all([counted(run, slice), delay(slice * 1000)]);
    const now = await used(run);
    await page("HeapProfiler.collectGarbage");
    const heap = (await page("Runtime.getHeapUsage")).usedSize / 1e6;
    const [elements, trips] = await js(`[document.querySelectorAll("*").length, document.getAnimations().filter((one) => one.effect?.target?.closest?.(".plate, .crew-trips")).length]`);
    console.log(`${name.padEnd(8)} ${what.padEnd(8)} ${String(Math.round(now.at - start.at)).padStart(5)} s   page ${share(start, now, "renderer", "gpu").padStart(5)} (${share(start, now, "renderer")} + graphics ${share(start, now, "gpu")})   server ${share(start, now, "server").padStart(5)}${work((now.renderer + now.gpu - before.renderer - before.gpu) / (now.at - before.at))}   heap ${heap.toFixed(1)} MB   elements ${elements}   animations ${trips}`);
  }
}

async function dropped({ name, browser, frames }) {
  await browser("Tracing.start", { transferMode: "ReportEvents", traceConfig: { includedCategories: ["cc", "benchmark"] } });
  await delay(FRAMES * 1000);
  await browser("Tracing.end");
  await until("Chrome's record of its frames", () => frames.done);
  const count = (state) => frames.seen[state] ?? 0;
  const lost = count("STATE_DROPPED");
  const all = lost + count("STATE_PRESENTED_ALL") + count("STATE_PRESENTED_PARTIAL");
  assert(all > 0, `no frame was recorded: ${JSON.stringify(frames.seen)}`);
  console.log(`${name.padEnd(8)} frames   ${String(FRAMES).padStart(5)} s   ${lost} dropped of ${all} (${((100 * lost) / all).toFixed(2)}%), ${count("STATE_PRESENTED_PARTIAL")} partial`);
}

async function shoot({ name, page }, what) {
  if (!options.shots) return;
  const { data } = await page("Page.captureScreenshot", { format: "png" });
  mkdirSync(options.shots, { recursive: true });
  writeFileSync(join(options.shots, `${name}-${what}.png`), Buffer.from(data, "base64"));
}

const stops = [];
for (const signal of ["SIGINT", "SIGTERM"]) process.on(signal, () => {
  for (const stop of stops) stop();
  process.exit(1);
});

async function measured(build) {
  // plotkeeper skips a project in the system's temp folders.
  const work = realpathSync(mkdtempSync(join(homedir(), ".plotkeeper-load-")));
  const started = [];
  let six;
  // Stopped by hand or by muzzle, it leaves nothing behind.
  stops.push(() => {
    for (const child of started) child.kill("SIGKILL");
    rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  });
  try {
    const { server, url, six: made } = await startServer(build, work);
    started.push(server);
    six = made;
    const { chrome, ...page } = await startChrome(work, url);
    started.push(chrome);
    const run = { name: build.name, server, ...page };
    // The first draw, its fades and the server's first read of the repository.
    await delay(12_000);
    await shoot(run, "rest");
    await measure(run, "at rest", REST);
    six.work();
    // Everybody on the way at least once.
    await delay(5000);
    await measure(run, "working", seconds);
    await shoot(run, "working");
    await dropped(run);
    await run.page("Emulation.setFocusEmulationEnabled", { enabled: false });
    await run.browser("Target.createTarget", { url: "about:blank" });
    await until("the hidden page", () => run.js("document.hidden"));
    await delay(2000);
    await measure(run, "hidden", HIDDEN);
    six.rest();
  } finally {
    six?.rest();
    for (const child of started) {
      child.kill();
      if (child.exitCode === null && child.signalCode === null) await Promise.race([once(child, "exit"), delay(5000).then(() => child.kill("SIGKILL"))]);
    }
    rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  }
}

await Promise.all(builds.map(measured));
process.exit(0);
