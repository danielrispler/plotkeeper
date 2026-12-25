// A small session for the checks (spec danielrispler/plotkeeper#1608, "Testing Decisions"): real plotkeepers on throwaway homes, a repository
// whose map has six parts and its double without a map, three scripted agents that write what their hooks would, an open PR and one that merges meanwhile, both with
// their explanations stored, and a stand-in `gh`. No agent and no model runs. It needs the debug builds of `studio-server` and
// `studio-test-support`, which `npm run demo:check` makes.
import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { appendFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { until } from "./chrome.mjs";
import { linesOf } from "./player/replies.mjs";

const bin = resolve(import.meta.dirname, "../../target/debug");
// plotkeeper skips a project in the system's temporary folders, and a path in a person's home is private.
const shared = process.platform === "darwin" ? "/Users/Shared" : "/var/tmp";

const part = (id, name, caption, zone) => ({ id, name, caption, purpose: `${name} of the sample shop.`, holds: [{ name, text: caption, paths: [`${id}/`] }], tier: "core", paths: [`${id}/`], ...(zone && { zone }) });
const link = (from, to, reason) => ({ id: `${from}-${to}`, from, to, kind: "import", reason });
const map = {
  version: 2, extractors: [],
  // Closed at first, so two of the six are pressed only once it is opened.
  zones: [{ id: "back", name: "Back office", caption: "What staff use", purpose: "Stock and reports." }],
  parts: [
    part("cart", "Cart", "What a visitor picked"), part("checkout", "Checkout", "Takes the order"), part("orders", "Orders", "Keeps every order"),
    part("mail", "Mail", "Tells the buyer"), part("stock", "Stock", "Counts what is left", "back"), part("reports", "Reports", "Sums up a day", "back"),
  ],
  actors: [], ignored: [], laws: [], flows: [],
  links: [link("cart", "checkout", "Hands over the items"), link("checkout", "orders", "Saves the order"), link("orders", "mail", "Asks for a receipt"), link("orders", "stock", "Takes the items off"), link("reports", "orders", "Reads a day")],
};

// Its first step asks something, which holds the next step until it is answered.
const explanation = ({ pr, head, title, part, risk, check }) => {
  const step = (k, h, b, more) => ({ k, h, b, on: [part], hops: [], law: null, covered_by: null, list: [], risks: [], fig: null, check: null, cites: [], flags: [], ...more });
  const steps = [
    step("Now", title, "This is how it works now.", { check: { q: "What happens next?", yes: "Yes.", no: "Not quite.", flow: null, test: null, ...check } }),
    step("Could break", risk, "Try it before you merge.", { risks: [{ part, trigger: risk, check: "Run it once" }] }),
  ];
  return {
    version: 1, pr, head, written_at: Date.now(), stale: false, model: "opus",
    shape: { chapters: false, required: [part], also: [], overview: false, flows_changed: [] },
    brief: { title, overview: [], also: [], decisions: [], unseen: [], flags: [], chapters: [{ behaviour: "story", parts: [part], title, flags: [], gist: title, gist_flags: [], steps }] },
  };
};
// #7 is open and #5 lands while the session runs. Both are explained.
const open = { pr: 7, branch: "keep-orders", part: "orders", title: "Orders stay for a year", risk: "A report over two years", check: { kind: "pick", opts: ["It is kept", "It is deleted"], key: 0 } };
const merged = { pr: 5, branch: "empty-cart", part: "cart", title: "A cart empties after an hour", risk: "A slow buyer", check: { kind: "order", opts: [], key: ["cart", "checkout"] } };

const said = (stdout, code = 0) => ({ stdout, stderr: "", code, wait_ms: 0 });

// Git and the stand-in programs, in `work`.
function toolsIn(work) {
  const tools = join(work, "bin");
  mkdirSync(tools);
  const envOf = (home) => ({
    HOME: home, USERPROFILE: home, XDG_DATA_HOME: join(home, "data"), XDG_CACHE_HOME: join(home, "cache"),
    // plotkeeper asks the login shell where `gh` and the agents are: this one knows the stand-in `gh` and nothing else.
    PATH: `${tools}:/usr/bin:/bin:/usr/sbin:/sbin`, SHELL: join(tools, "shell"), LC_ALL: "C",
    GIT_CONFIG_NOSYSTEM: "1", GIT_CONFIG_GLOBAL: "/dev/null", GIT_AUTHOR_NAME: "Demo", GIT_AUTHOR_EMAIL: "demo@example.com", GIT_COMMITTER_NAME: "Demo", GIT_COMMITTER_EMAIL: "demo@example.com",
    PLOTKEEPER_NO_BROWSER: "1", PLOTKEEPER_CARD_WRITER: "fake",
  });
  const git = (cwd, ...args) => execFileSync("git", args, { cwd, env: envOf(work), encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
  const commit = (cwd, file, text, subject) => {
    writeFileSync(join(cwd, file), text);
    git(cwd, "add", "-A");
    git(cwd, "commit", "-qm", subject);
  };
  // A PR's one change, on `cwd`'s branch.
  const change = (cwd, { part: id, title, pr }) => commit(cwd, `${id}/change.ts`, Array.from({ length: 40 }, (_, i) => `export const line${i} = ${i};\n`).join(""), `${title} (#${pr})`);
  // `name` answers `stdout` to a call that ends in `suffix`, and fails on any other.
  const install = (name, suffix, stdout) => {
    execFileSync(join(bin, "fake-claude"), ["--install", join(tools, name)], { env: envOf(work) });
    writeFileSync(join(tools, `${name}.fake.json`), JSON.stringify({ ...said("", 1), responses: [{ suffix, response: said(stdout) }] }));
  };
  return { tools, envOf, git, commit, change, install };
}

// The repository, its origin, its two PRs and another project. Gives the PRs' heads.
function makeRepository({ repo, other, origin }, { tools, git, commit, change, install }) {
  const heads = new Map();
  for (const { id } of map.parts) {
    mkdirSync(join(repo, id), { recursive: true });
    writeFileSync(join(repo, id, "index.ts"), `export const name = "${id}";\n`);
  }
  git(repo, "init", "-q", "-b", "main");
  writeFileSync(join(repo, "LICENSE"), "A licence for the sample shop.\n");
  commit(repo, "system-map.json", JSON.stringify(map, null, 2), "The shop and its map");
  for (const pr of [open, merged]) {
    git(repo, "switch", "-qc", pr.branch, "main");
    change(repo, pr);
    heads.set(pr, git(repo, "rev-parse", "HEAD"));
  }
  git(repo, "switch", "-q", "main");
  git(repo, "clone", "-q", "--bare", repo, origin);
  git(repo, "remote", "add", "origin", origin);
  git(repo, "fetch", "-q", "origin");
  git(repo, "remote", "set-head", "origin", "main");
  mkdirSync(other);
  git(other, "init", "-q", "-b", "main");
  commit(other, "notes.md", "Mine\n", "Notes");
  const listed = { number: open.pr, title: open.title, isDraft: false, state: "OPEN", headRefOid: heads.get(open), headRefName: open.branch, body: "", closingIssuesReferences: [] };
  install("gh", ["pr", "list", "--state", "open", "--limit", "100", "--json", Object.keys(listed).join(",")], JSON.stringify([listed]));
  install("shell", ["-lc", "command -v gh"], `${join(tools, "gh")}\n`);
  return heads;
}

// The same shop with no map of its own, which plotkeeper then draws from its folders. It places the loose files one folder at a time.
function makeFree({ repo, free }, { git, commit }) {
  git(repo, "clone", "-q", repo, free);
  git(free, "remote", "remove", "origin");
  git(free, "rm", "-q", "system-map.json");
  mkdirSync(join(free, "docs"));
  mkdirSync(join(free, "tools"));
  writeFileSync(join(free, "docs/notes.md"), "Notes\n");
  writeFileSync(join(free, "tools/pack.ts"), "export const pack = 1;\n");
  commit(free, "tsconfig.json", "{}\n", "Loose files");
}

// Three agents, which write to each of the event logs `logs`, as their hooks would. They work in `repo`, and in its double `free` at once: a
// log hears of its own `project`.
function agentsIn({ repo, free }, logs) {
  const ids = map.parts.map(({ id }) => id);
  const agents = ["Faster checkout", "Shorter receipts", "Count returns"].map((prompt, i) => ({ id: `demo-${i + 1}`, prompt, at: i * 2, steps: 0 }));
  const write = (agent, fields) => {
    const now = Date.now();
    const line = JSON.stringify({ session_id: agent.id, cwd: agent.cwd ?? repo, prompt_id: `${agent.id}-${agent.turn ?? 1}`, permission_mode: "acceptEdits", studio_agent: "claude", studio_pid: process.pid, studio_received_ms: now, ...fields });
    for (const { events, project } of logs) appendFileSync(join(events, `${new Date(now).toISOString().slice(0, 10)}.jsonl`), `${line.replaceAll(repo, project)}\n`);
  };
  let calls = 0;
  const call = (agent, tool_name, tool_input, tool_response) => {
    const tool_use_id = `toolu_${++calls}`;
    write(agent, { hook_event_name: "PreToolUse", tool_name, tool_input, tool_use_id });
    write(agent, { hook_event_name: "PostToolUse", tool_name, tool_input, tool_use_id, tool_response, duration_ms: 5 });
  };
  // Two reads, then a change, and after two changes on to the next part.
  const act = (agent) => {
    const here = ids[(agent.at + Math.floor(agent.steps / 6)) % ids.length];
    if (agent.steps++ % 3 < 2) {
      const file_path = join(repo, here, "index.ts");
      return call(agent, "Read", { file_path }, { type: "text", file: { filePath: file_path, content: "" } });
    }
    const file_path = join(repo, here, `${agent.id}.ts`);
    const text = `export const step = ${agent.steps};`;
    for (const project of [repo, free]) writeFileSync(join(project, here, `${agent.id}.ts`), `${text}\n`);
    call(agent, "Edit", { file_path, old_string: "a", new_string: text, replace_all: false }, { filePath: file_path, structuredPatch: [{ oldStart: 1, oldLines: 1, newStart: 1, newLines: 1, lines: ["-a", `+${text}`] }] });
  };
  const ask = (agent, prompt) => {
    agent.turn = (agent.turn ?? 0) + 1;
    write(agent, { hook_event_name: "UserPromptSubmit", prompt });
  };
  const endTurn = (agent, words) => write(agent, { hook_event_name: "Stop", last_assistant_message: words, stop_hook_active: false });
  return { agents, act, ask, endTurn };
}

/** `plotkeeper()` starts one more plotkeeper, on `repo` or on `free`, the same without a map. Each hears the same agents. `stop()` ends all it started and removes its folder. */
export function makeScene() {
  const work = realpathSync(mkdtempSync(join(shared, "plotkeeper-demo-")));
  const [repo, free, other, origin] = ["shop", "shop-free", "other-project", "origin.git"].map((name) => join(work, name));
  const [servers, logs] = [[], []];
  let timer;
  const stop = () => {
    clearInterval(timer);
    for (const server of servers) server.kill("SIGKILL");
    rmSync(work, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    process.off("exit", stop);
  };
  process.on("exit", stop);
  const kit = toolsIn(work);
  const heads = makeRepository({ repo, other, origin }, kit);
  makeFree({ repo, free }, kit);
  const { agents, act, ask, endTurn } = agentsIn({ repo, free }, logs);

  const plotkeeper = (project = repo) => {
    const home = join(work, `home-${servers.length + 1}`);
    const data = join(process.platform === "darwin" ? join(home, "Library/Application Support") : join(home, "data"), "plotkeeper");
    const briefs = join(data, "pr-briefs-by-project", repo.replaceAll(/[^A-Za-z0-9]/g, "_"), "pr-briefs");
    for (const dir of [join(data, "events"), briefs]) mkdirSync(dir, { recursive: true });
    for (const [pr, head] of heads) writeFileSync(join(briefs, `${pr.pr}-${head}.json`), JSON.stringify(explanation({ ...pr, head })));
    const server = spawn(join(bin, "plotkeeper"), [], { cwd: project, env: kit.envOf(home), stdio: ["ignore", "pipe", "pipe"] });
    servers.push(server);
    logs.push({ events: join(data, "events"), project });
    let out = "";
    for (const stream of [server.stdout, server.stderr]) stream.on("data", (chunk) => { out += chunk; });
    return until("plotkeeper's address", () => {
      if (server.exitCode !== null) throw Error(`plotkeeper stopped: ${out}`);
      return /^plotkeeper: (http:\/\/127\.0\.0\.1:\S+)/m.exec(out)?.[1];
    });
  };
  /** The three agents work, a step every 0.4 s, and one session runs in another project. */
  const begin = () => {
    for (const agent of agents) ask(agent, agent.prompt);
    ask({ id: "elsewhere", cwd: other }, "Work on something else");
    let turn = 0;
    timer = setInterval(() => act(agents[turn++ % agents.length]), 400);
  };
  /** `merged` lands on `main`, and an agent's turn ends with `words`, which is when plotkeeper looks. */
  const land = (words) => {
    const clone = join(work, "clone");
    kit.git(work, "clone", "-q", origin, clone);
    kit.change(clone, merged);
    kit.git(clone, "push", "-q", "origin", "main");
    kit.git(repo, "fetch", "-q", "origin");
    endTurn(agents[0], words);
    ask(agents[0], "And the next one");
  };
  /** The person's next prompt to an agent. */
  const say = (prompt) => ask(agents[1], prompt);
  return { work, repo, free, other, parts: map.parts.map(({ id }) => id), open, merged, plotkeeper, begin, land, say, stop };
}

/** The scene's map, recorded (`recordScenes`): its recording's folder. */
export const recordScene = async (scene, seconds) => (await recordScenes(scene, seconds, [scene.repo]))[0];

/**
 * The scene, recorded in each of `projects` at once, each with a cut of the same `seconds`: it starts once every part and the explanation were
 * pressed, and a change lands in it. Gives the recordings' folders, which go with the scene's.
 */
export async function recordScenes(scene, seconds, projects) {
  const addresses = [];
  for (const project of projects) addresses.push(await scene.plotkeeper(project));
  scene.begin();
  const out = join(scene.work, "recording");
  const folders = addresses.map((address) => join(out, new URL(address).port));
  const child = spawn(process.execPath, [join(import.meta.dirname, "record.mjs"), "--out", out, ...addresses], { env: { ...process.env, TMPDIR: scene.work }, stdio: ["ignore", "ignore", "pipe"] });
  let said = "";
  child.stderr.on("data", (chunk) => { said += chunk; });
  const stop = () => child.kill("SIGTERM");
  process.on("exit", stop);
  const lines = (folder) => (existsSync(join(folder, "tape.jsonl")) ? linesOf(readFileSync(join(folder, "tape.jsonl"), "utf8")) : []);
  // A press on a part of the free map asks nothing: its week, which the map asks for by itself, says all.
  const walked = (folder, i) => {
    const got = lines(folder);
    if (projects[i] === scene.free) return got.some(({ name }) => name === "map_week");
    return new Set(got.filter(({ name }) => name === "map_history" || name === "pr_brief").map(({ name, args }) => args.part ?? name)).size > scene.parts.length;
  };
  await until("the first walk", () => {
    if (child.exitCode !== null) throw Error(`the recorder stopped: ${said}`);
    return folders.every(walked);
  }, 130_000);
  await delay(1000);
  const from = Date.now();
  await delay(seconds * 500);
  scene.land("Done");
  await delay(seconds * 500 + 500);
  const ended = once(child, "exit");
  child.kill("SIGINT");
  const [code] = await ended;
  process.off("exit", stop);
  if (code !== 0) throw Error(`the recorder ended with ${code}: ${said}`);
  for (const folder of folders) writeFileSync(join(folder, "cut.json"), JSON.stringify({ from, to: from + seconds * 1000 }));
  return folders;
}
