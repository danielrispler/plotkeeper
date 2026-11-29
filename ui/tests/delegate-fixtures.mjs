// The stand-ins and scratch checkouts the `delegate-*.test.mjs` files share: `node scripts/agents/delegate.mjs`, run as
// the orchestrator runs it, with stand-in programs first on the PATH. Not a test file itself.
import assert from "node:assert/strict";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { execFileSync, spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";

export const script = join(import.meta.dirname, "../../scripts/agents/delegate.mjs");

// The stand-in `agy`. `/usage` reports FAKE_AGY_5H and FAKE_AGY_WEEKLY as the Gemini windows left, or fails
// with no output when FAKE_AGY_USAGE is "none". A critic run reads the draft through the hook the script wrote (unless
// FAKE_AGY_RUN is "noread"), then answers as FAKE_AGY_RUN says: "ok", "none" (no findings), "error" (status ERROR),
// "empty" (status SUCCESS and no answer, how a run ended on a denied command, #618), "pointer" (an answer that only
// points at a plan file, #618), "fail" (exit 1) or "timeout" (exit 3, how `--print-timeout` ends). Every call is logged.
const fakeAgy = `#!/usr/bin/env node
const { execSync } = require("node:child_process");
const { appendFileSync, existsSync, readFileSync } = require("node:fs");
const { join } = require("node:path");
const env = process.env;
const call = { argv: process.argv.slice(2), cwd: process.cwd(), internal: env.PLOTKEEPER_INTERNAL };
appendFileSync(join(env.FAKE_AGY_DIR, "agy-calls.jsonl"), JSON.stringify(call) + "\\n");
if (process.argv.includes("/usage")) {
  if (env.FAKE_AGY_USAGE === "none") process.exit(1);
  const bucket = (window, remaining_fraction) => ({ window, remaining_fraction });
  const buckets = [bucket("weekly", Number(env.FAKE_AGY_WEEKLY)), bucket("5h", Number(env.FAKE_AGY_5H))];
  console.log(JSON.stringify({ command: { data: { groups: [{ name: "Gemini Models", buckets }] } } }));
  process.exit(0);
}
const run = env.FAKE_AGY_RUN;
const seen = { draft: null, worktree: existsSync("repo/.git"), tree: readFileSync("review/tree.txt", "utf8") };
if (run !== "noread") {
  const command = JSON.parse(readFileSync(".agents/hooks.json", "utf8")).readonly.PreToolUse[0].hooks[0].command;
  const path = join(process.cwd(), "review/draft.md");
  const decided = JSON.parse(execSync(command, { input: JSON.stringify({ cwd: process.cwd(), toolCall: { name: "read_file", args: { Path: path } } }) }));
  if (decided.decision === "allow") seen.draft = readFileSync(path, "utf8");
}
appendFileSync(join(env.FAKE_AGY_DIR, "agy-seen.jsonl"), JSON.stringify(seen) + "\\n");
if (run === "fail") { console.error("something broke"); process.exit(1); }
if (run === "timeout") process.exit(3);
const conversation_id = "conv-test";
const answer = (rest) => { console.log(JSON.stringify({ conversation_id, status: "SUCCESS", ...rest })); process.exit(0); };
if (run === "error") { console.log(JSON.stringify({ conversation_id, status: "ERROR", error: "no" })); process.exit(0); }
if (run === "empty") answer({ response: "" });
if (run === "pointer") answer({ response: "I have created the implementation plan in [implementation_plan.md](file:///home/me/.gemini/antigravity-cli/brain/conv-test/implementation_plan.md). Please review and let me know if you'd like me to proceed." });
if (run === "none") answer({ response: "", structured_output: { findings: [] } });
const finding = { severity: "high", claim: "The store reads src/store.rs:7", status: "contradiction", evidence: "src/store.rs:1", summary: "The file has one line." };
answer({ response: "", structured_output: { findings: [finding] } });
`;

const routing = {
  strong: [{ cli: "claude", model: "opus" }],
  medium: [{ cli: "claude", model: "sonnet" }],
  cheap: [],
  critic: [
    { cli: "agy", model: "gemini-test-model" },
    { cli: "claude", model: "opus", effort: "high" },
  ],
};

/** Runs `pick critic`, from a git repository's root, on a draft (a spec, or with `kind` "breakdown" a breakdown) with the fake `agy` set by `fake`; returns its output, agy's calls and what it saw. */
export const pickCritic = (fake, kind = "spec") => {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), "delegate-test-")));
  const repo = join(dir, "repo");
  mkdirSync(join(dir, "bin"));
  mkdirSync(join(repo, "src"), { recursive: true });
  writeFileSync(join(dir, "bin/agy"), fakeAgy);
  chmodSync(join(dir, "bin/agy"), 0o755);
  writeFileSync(join(dir, "routing.json"), JSON.stringify(routing));
  writeFileSync(join(dir, "draft.md"), "# A draft\n\nThe store reads `src/store.rs:7`.\n");
  const gitEnv = { GIT_CONFIG_GLOBAL: "/dev/null", GIT_CONFIG_NOSYSTEM: "1", GIT_AUTHOR_NAME: "t", GIT_AUTHOR_EMAIL: "t@t", GIT_COMMITTER_NAME: "t", GIT_COMMITTER_EMAIL: "t@t" };
  const git = (...args) => execFileSync("git", args, { cwd: repo, env: { ...process.env, ...gitEnv }, stdio: "ignore" });
  writeFileSync(join(repo, "src/store.rs"), "fn main() {}\n");
  git("init", "--quiet");
  git("add", ".");
  git("commit", "--quiet", "-m", "one");
  const env = { ...process.env, ...gitEnv, PATH: `${join(dir, "bin")}:${process.env.PATH}`, TMPDIR: dir, FAKE_AGY_DIR: dir, ...fake };
  const args = [script, "pick", "critic", `--${kind}`, join(dir, "draft.md"), "--routing", join(dir, "routing.json")];
  const ran = spawnSync(process.execPath, args, { cwd: repo, env, encoding: "utf8" });
  const lines = (name) => (existsSync(join(dir, name)) ? readFileSync(join(dir, name), "utf8").trim().split("\n").map((line) => JSON.parse(line)) : []);
  const worktrees = execFileSync("git", ["worktree", "list", "--porcelain"], { cwd: repo, encoding: "utf8" });
  return { ...ran, calls: lines("agy-calls.jsonl"), seen: lines("agy-seen.jsonl"), repo, dir, worktrees };
};

// `delegate.mjs run`, in a scratch main checkout with a bare origin and stand-ins for `opencode`, `npm`, `gh` and
// `herdr` first on the PATH. These tests run none of the real ones.

// The stand-in worker. FAKE_OPENCODE says what it does: "edit" (changes a file and exits 0), "commit" (also commits
// it, twice), "moved" (edits, and someone else moves the integration branch), "conflict" (edits a line someone else
// also changes on the integration branch), "pull" (someone else moves the integration branch, the worker pulls it, then
// edits), "pullmoved" (as "pull", then someone else changes the pulled file again), "linger" (edits and exits 0, leaving a \`sleep\` that holds its stdout and writes its pid to sleeper.pid), "pushint" (edits, commits and pushes its commit to the integration branch), "lost" (edits, and origin goes away), "empty" (exits 0 with no change), "fail" (exits 1), "chatty" (prints an event
// every 50 ms and never ends), "push" (edits, commits and pushes its commit to a branch of its own), "branch" (edits and
// pushes the integration tip as \`issue-7-cheap\`, no commit of its own), "limit" (OpenCode's free-limit error event, with
// FAKE_RETRY_AFTER_MS as its \`retryAfterMs\` when set, and exit 1), "rate" (a 429 error event of another type, no
// \`retryAfterMs\`, exit 1), "failerror" (a two-line auth error event, exit 1), "recover" (a 429 error event, then edits and exits 0), "escape" (edits, and also writes escaped.txt into
// the main checkout \`repo\`), "pushescape" (as "push", and also writes escaped.txt into \`repo\`) or "silent" (prints nothing and waits). FAKE_SILENT_MODELS, a comma-separated list, makes those models "silent" whatever FAKE_OPENCODE says;
// a silent worker leaves a stray file first. FAKE_LIMIT_MODELS makes those models "limit", or FAKE_LIMIT_KIND, in the same way. Every worker call is logged with the environment it got. \`models\`
// (v2.4: no provider argument, which it refuses as the real one does) lists FAKE_MODELS, a comma-separated list, or the test models by default, and is not logged. Like \`opencode run\`
// without \`--dir\` (1.19.6: \`process.env.PWD??process.cwd()\`), it works in PWD's folder, not in the cwd it was given.
const fakeOpencode = `#!/usr/bin/env node
const { execFileSync, spawn } = require("node:child_process");
const { appendFileSync, writeFileSync } = require("node:fs");
const { join } = require("node:path");
const env = process.env;
if (process.argv[2] === "models") {
  if (process.argv[3]) {
    console.error('Unexpected positional argument: "' + process.argv[3] + '"');
    process.exit(1);
  }
  console.log((env.FAKE_MODELS ?? "opencode/test-free,opencode/a-free,opencode/b-free").split(",").join("\\n"));
  process.exit(0);
}
process.chdir(env.PWD ?? process.cwd());
const seen = Object.fromEntries(Object.entries(env).filter(([key]) => key.startsWith("OPENCODE_") || key === "PLOTKEEPER_INTERNAL"));
appendFileSync(join(env.FAKE_DIR, "opencode-calls.jsonl"), JSON.stringify({ argv: process.argv.slice(2), cwd: process.cwd(), env: seen }) + "\\n");
const model = process.argv[process.argv.indexOf("-m") + 1].split("#")[0];
const listed = (name) => (env[name] ?? "").split(",").includes(model);
const mode = listed("FAKE_SILENT_MODELS") ? "silent" : listed("FAKE_LIMIT_MODELS") ? (env.FAKE_LIMIT_KIND ?? "limit") : env.FAKE_OPENCODE;
const event = (type, part) => console.log(JSON.stringify({ type, timestamp: 1, sessionID: "ses_test", part: { sessionID: "ses_test", ...part } }));
const other = (file, text) => {
  const git = (...args) => execFileSync("git", args, { cwd: join(env.FAKE_DIR, "other"), stdio: "ignore" });
  git("pull", "--quiet", "origin", "int");
  writeFileSync(join(env.FAKE_DIR, "other", file), text);
  git("add", "--all");
  git("commit", "--quiet", "-m", "someone else");
  git("push", "--quiet", "origin", "HEAD:int");
};
// OpenCode 2.4.2's free-limit event (#919), and two other errors it ends a run with.
const failed = (error, more = {}) => {
  event("step_start", { type: "step-start" });
  console.log(JSON.stringify({ type: "error", timestamp: 1, sessionID: "ses_test", error, ...more }));
  process.exit(1);
};
if (mode === "limit") failed({ type: "provider.free-limit", message: "Free usage limit reached. Connect a provider or subscribe to OpenCode Go to keep going, or switch models.", status: 429 }, env.FAKE_RETRY_AFTER_MS ? { retryAfterMs: Number(env.FAKE_RETRY_AFTER_MS) } : {});
if (mode === "rate") failed({ type: "provider.rate-limit", message: "Too many requests.", status: 429 });
if (mode === "recover") {
  console.log(JSON.stringify({ type: "error", timestamp: 1, sessionID: "ses_test", error: { type: "provider.rate-limit", message: "Too many requests.", status: 429 } }));
}
if (mode === "failerror") failed({ type: "provider.auth", message: "Not logged in.\\nRun opencode auth login.", status: 401 });
if (mode === "chatty") setInterval(() => event("text", { type: "text", text: "still going" }), 50);
else if (mode === "silent") {
  writeFileSync("stray.txt", "left by a silent worker\\n");
  setTimeout(() => {}, 60000);
}
else {
  event("step_start", { type: "step-start" });
  event("tool_use", { type: "tool", tool: "read", state: { status: "completed", input: { filePath: join(process.cwd(), "AGENTS.md") }, output: "long" } });
  if (mode === "pull" || mode === "pullmoved") {
    other("other.txt", "someone else's file\\n");
    execFileSync("git", ["pull", "--quiet", "--no-rebase", "--no-edit", "origin", "int"]);
  }
  if (["edit", "recover", "unignore", "commit", "moved", "conflict", "lost", "push", "pushint", "branch", "pull", "pullmoved", "linger", "escape", "pushescape"].includes(mode)) {
    writeFileSync("shared.txt", "the worker's line\\n");
    event("tool_use", { type: "tool", tool: "edit", state: { status: "completed", input: { filePath: "shared.txt" }, output: "ok" } });
  }
  if (mode === "commit") {
    execFileSync("git", ["commit", "--quiet", "-am", "worker one"]);
    writeFileSync("added.txt", "more\\n");
    execFileSync("git", ["add", "added.txt"]);
    execFileSync("git", ["commit", "--quiet", "-m", "worker two"]);
  }
  if (mode === "push" || mode === "pushescape") {
    execFileSync("git", ["commit", "--quiet", "-am", "worker"]);
    execFileSync("git", ["push", "--quiet", "origin", "HEAD:refs/heads/sneaky"]);
  }
  if (mode === "pushint") {
    execFileSync("git", ["commit", "--quiet", "-am", "worker"]);
    execFileSync("git", ["push", "--quiet", "origin", "HEAD:int"]);
  }
  if (mode === "linger") {
    const sleeper = spawn("sleep", ["30"], { stdio: ["ignore", "inherit", "ignore"] });
    writeFileSync(join(env.FAKE_DIR, "sleeper.pid"), String(sleeper.pid));
    sleeper.unref();
  }
  if (mode === "escape" || mode === "pushescape") writeFileSync(join(env.FAKE_DIR, "repo", "escaped.txt"), "written outside the worktree\\n");
  if (mode === "branch") execFileSync("git", ["push", "--quiet", "origin", "origin/int:refs/heads/issue-7-cheap"]);
  if (mode === "pullmoved") other("other.txt", "someone else's file, changed again\\n");
  if (mode === "moved") other("other.txt", "someone else's file\\n");
  if (mode === "conflict") other("shared.txt", "someone else's line\\n");
  if (mode === "unignore") writeFileSync(".gitignore", "");
  if (mode === "lost") require("node:fs").renameSync(join(env.FAKE_DIR, "origin.git"), join(env.FAKE_DIR, "origin-gone.git"));
  event("text", { type: "text", text: "Done: the ticket is implemented." });
  event("step_finish", { type: "step-finish", reason: "stop" });
  if (mode === "fail") process.exit(1);
}
`;

// The stand-in npm: \`ci\` does nothing, \`run check\` passes unless FAKE_NPM_CHECK is "red", or "red-once" and this
// is the first check. Every call is logged.
const fakeNpm = `#!/usr/bin/env node
const { appendFileSync, existsSync, readFileSync } = require("node:fs");
const { join } = require("node:path");
const env = process.env;
const log = join(env.FAKE_DIR, "npm-calls.jsonl");
const checks = existsSync(log) ? readFileSync(log, "utf8").split("\\n").filter((line) => line.includes('"check"')).length : 0;
appendFileSync(log, JSON.stringify({ argv: process.argv.slice(2), cwd: process.cwd(), internal: env.PLOTKEEPER_INTERNAL }) + "\\n");
const red = env.FAKE_NPM_CHECK === "red" || (env.FAKE_NPM_CHECK === "red-once" && checks === 0);
if (process.argv[2] === "run" && process.argv[3] === "check" && red) {
  console.log("test agents::reads ... FAILED");
  process.exit(1);
}
`;

// The stand-in gh: \`issue view <n> --json title,body\` prints \`issues/<n>.json\`; \`pr list\` prints FAKE_GH_PRS, no PR
// by default. Every call is logged.
const fakeGh = `#!/usr/bin/env node
const { appendFileSync, readFileSync } = require("node:fs");
const { join } = require("node:path");
const argv = process.argv.slice(2);
appendFileSync(join(process.env.FAKE_DIR, "gh-calls.jsonl"), JSON.stringify({ argv }) + "\\n");
const [noun, verb, number] = argv;
if (noun === "pr" && verb === "list") {
  console.log(process.env.FAKE_GH_PRS || "[]");
  process.exit(0);
}
if (noun !== "issue" || verb !== "view") process.exit(1);
process.stdout.write(readFileSync(join(process.env.FAKE_DIR, "issues", number + ".json"), "utf8"));
`;

// The stand-in herdr. \`tab list\` gives FAKE_HERDR_TABS, \`pane list\` FAKE_HERDR_PANES; \`tab create\` makes tab w1:t9
// with root pane w1:p9, \`pane split\` makes pane w1:p8. Every call is logged.
const fakeHerdr = `#!/usr/bin/env node
const { appendFileSync } = require("node:fs");
const { join } = require("node:path");
const env = process.env;
const argv = process.argv.slice(2);
appendFileSync(join(env.FAKE_DIR, "herdr-calls.jsonl"), JSON.stringify({ argv }) + "\\n");
const command = argv.slice(0, 2).join(" ");
const result =
  command === "tab list" ? { tabs: JSON.parse(env.FAKE_HERDR_TABS || "[]") }
  : command === "pane list" ? { panes: JSON.parse(env.FAKE_HERDR_PANES || "[]") }
  : command === "tab create" ? { tab: { tab_id: "w1:t9", label: "workers" }, root_pane: { pane_id: "w1:p9", tab_id: "w1:t9" } }
  : command === "pane split" ? { pane: { pane_id: "w1:p8", tab_id: "w1:t2" } }
  : {};
console.log(JSON.stringify({ id: "1", result }));
`;

const ticket = { title: "Workflow: the thing", body: "## Parent\n\n#5\n\n## What to build\n\nThe thing.\n" };
const spec = { title: "Spec: things", body: "## Problem Statement\n\nNo things.\n" };

/**
 * A main checkout `repo` whose origin has the integration branch `int`, and a second clone `other` of it.
 * @param {{ cheap?: object[] }} [options] the `cheap` list of the routing file, one test candidate by default
 */
export const scratchRun = ({ cheap } = {}) => {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), "delegate-run-test-")));
  const repo = join(dir, "repo");
  for (const folder of ["bin", "issues", "repo"]) mkdirSync(join(dir, folder));
  for (const [name, text] of Object.entries({ opencode: fakeOpencode, npm: fakeNpm, gh: fakeGh, herdr: fakeHerdr })) {
    writeFileSync(join(dir, "bin", name), text);
    chmodSync(join(dir, "bin", name), 0o755);
  }
  writeFileSync(join(dir, "issues/7.json"), JSON.stringify(ticket));
  writeFileSync(join(dir, "issues/5.json"), JSON.stringify(spec));
  const candidates = cheap ?? [{ cli: "opencode", model: "opencode/test-free", variant: { medium: null, high: "high" } }];
  writeFileSync(join(dir, "routing.json"), JSON.stringify({ ...routing, cheap: candidates }));
  writeFileSync(join(dir, "gitconfig"), "[user]\n\tname = t\n\temail = t@example.com\n[commit]\n\tgpgsign = false\n");
  const env = {
    ...process.env,
    PATH: `${join(dir, "bin")}:${process.env.PATH}`,
    GIT_CONFIG_GLOBAL: join(dir, "gitconfig"),
    GIT_CONFIG_NOSYSTEM: "1",
    PLOTKEEPER_INTERNAL: "1",
    FAKE_DIR: dir,
    // The run is launched from \`repo\` by a shell, which sets PWD to it.
    PWD: repo,
  };
  for (const key of ["HERDR_ENV", "HERDR_WORKSPACE_ID", "HERDR_TAB_ID", "HERDR_PANE_ID"]) delete env[key];
  const git = (...args) => execFileSync("git", args, { cwd: repo, env, encoding: "utf8" }).trim();
  git("init", "--quiet", "--initial-branch=main");
  writeFileSync(join(repo, "shared.txt"), "the first line\n");
  // As the repository's own `.gitignore` does (#662).
  writeFileSync(join(repo, ".gitignore"), ".delegate/\n");
  git("add", "-A");
  git("commit", "--quiet", "-m", "base");
  git("clone", "--quiet", "--bare", ".", join(dir, "origin.git"));
  git("remote", "add", "origin", join(dir, "origin.git"));
  git("push", "--quiet", "origin", "main:int");
  git("clone", "--quiet", "--branch", "int", join(dir, "origin.git"), join(dir, "other"));
  const run = (fake = {}, more = []) => {
    const args = [script, "run", "--ticket", "7", "--integration", "int", "--effort", "medium", "--routing", join(dir, "routing.json"), ...more];
    const ran = spawnSync(process.execPath, args, { cwd: repo, env: { ...env, ...fake }, encoding: "utf8" });
    const calls = (name) => {
      const log = join(dir, `${name}-calls.jsonl`);
      return existsSync(log) ? readFileSync(log, "utf8").trim().split("\n").map((line) => JSON.parse(line)) : [];
    };
    return { ...ran, calls };
  };
  const worktree = join(repo, ".claude/worktrees/issue-7-cheap");
  return { dir, repo, git, run, worktree };
};

/** The commit bodies on `branch` that are not on the integration branch, merges left out. */
export const commitsOn = (git, branch) =>
  git("log", "--no-merges", "--format=%B%x00", `origin/int..${branch}`)
    .split("\0")
    .map((body) => body.trim())
    .filter(Boolean);

export const gone = ({ git, worktree }) => {
  assert.equal(existsSync(worktree), false, "the worktree is removed");
  assert.equal(git("branch", "--list", "issue-7-cheap"), "", "the branch is removed");
};
