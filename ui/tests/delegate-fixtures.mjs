// The stand-in and scratch repository of `delegate-critic.test.mjs`: `node scripts/agents/delegate.mjs`, run as
// the orchestrator runs it, with the stand-in `agy` first on the PATH. Not a test file itself.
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
