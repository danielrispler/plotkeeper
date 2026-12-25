#!/usr/bin/env node
// `npm run check:fast`: the fast lane, the check an agent runs before a pull request, whose CI runs everything (spec #1626). It is
// `npm run check` without the slow Rust tests the change has nothing to do with, then the snap fixtures the change adds or edits. When the
// change edits code for macOS alone, which no pull request's CI runs, it is the whole `npm run check`.
//
//   npm run check:fast [-- --base <ref>] [-- --plan]
//
// It compares the working tree, uncommitted and new files included, with its merge base with `origin/main`, or with `--base`. `--plan`
// prints what it would run, and why, as JSON, and starts nothing.
import { spawn } from "node:child_process";
import { constants } from "node:os";
import { parseArgs } from "node:util";
import { addToRecord, readTimes, sinceReport } from "./cache.mjs";
import { changedSides, gitIn } from "./change.mjs";
import { pickFixtures } from "./fixtures.mjs";
import { MARK, macChanges, pickTests } from "./rust.mjs";

// How many branches use the lane between two reports of what CI caught that it missed. The lane asks no network, so it can't count pull requests.
const BRANCHES = 30;

// The exit codes of a run that checked nothing to its end: muzzle's queue gave up or refused it, or someone stopped it.
const STOPPED = [75, 125, 129, 130, 143];

const say = (line) => process.stderr.write(`check:fast: ${line}\n`);
const usage = (why) => {
  say(`${why}\nusage: npm run check:fast [-- --base <ref>] [-- --plan]`);
  process.exit(2);
};
const asked = (() => {
  try {
    return parseArgs({ options: { base: { type: "string", default: "origin/main" }, plan: { type: "boolean" } } }).values;
  } catch (error) {
    return usage(error.message);
  }
})();
const root = gitIn(process.cwd())("rev-parse", "--show-toplevel").trim();
const git = gitIn(root);

const mergeBase = () => {
  try {
    return git("merge-base", asked.base, "HEAD").trim();
  } catch {
    return usage(`${asked.base} shares no commit with this branch`);
  }
};
/** The Rust files with a macOS mark. `git grep` ends with 1 when it finds none. */
const marked = () => {
  try {
    return git("grep", "-lzF", "--untracked", "-e", MARK, "--", "*.rs").split("\0").filter(Boolean);
  } catch (error) {
    if (error.status === 1) return [];
    throw error;
  }
};
const reminder = () => {
  const branches = new Set(sinceReport().map(({ branch }) => branch)).size;
  return branches < BRANCHES ? null : `${branches} branches have used the fast lane since its last report: run \`npm run check:missed\` and show Daniel what it prints`;
};

const decide = async () => {
  const base = mergeBase();
  const sides = changedSides(root, base);
  const full = macChanges(sides);
  const slow = Object.entries(readTimes()).filter(([, time]) => time.slow).map(([test]) => test);
  const picked = full.length ? { leftOut: [], added: [] } : pickTests(root, slow, marked(), sides);
  return { base, full, ...picked, fixtures: await pickFixtures(root, sides), reminder: reminder() };
};

/** nextest's filter for every test but these. */
const allBut = (tests) => {
  const byBinary = Map.groupBy(tests, (test) => test.split(" ")[0]);
  return `not (${[...byBinary].map(([binary, names]) => `(binary_id(=${binary}) & (${names.map((name) => `test(=${name.split(" ")[1]})`).join(" | ")}))`).join(" | ")})`;
};

/** Runs a command and passes a stop on to it; its exit code. */
const run = (command, args, env = {}) =>
  new Promise((resolve) => {
    const child = spawn(command, args, { cwd: root, stdio: "inherit", env: { ...process.env, ...env } });
    const stops = ["SIGINT", "SIGTERM", "SIGHUP"].map((signal) => [signal, () => child.kill(signal)]);
    for (const [signal, stop] of stops) process.on(signal, stop);
    child.on("error", (error) => {
      say(`${command} could not start: ${error.message}`);
      resolve(127);
    });
    child.on("close", (code, signal) => {
      for (const [name, stop] of stops) process.off(name, stop);
      resolve(code ?? 128 + constants.signals[signal]);
    });
  });

const describePlan = ({ full, leftOut, added, fixtures }) => {
  if (full.length) say(`the full check, because pull requests' CI has no Mac:\n  ${full.join("\n  ")}`);
  else say(`${leftOut.length} slow Rust tests are left to CI, ${added.length} run all the same (\`npm run check:fast -- --plan\` names them)`);
  const why = fixtures.why ? `, because ${fixtures.why}` : "";
  say(fixtures.run ? `then ${fixtures.run}${why} ${fixtures.names.join(" ")}`.trimEnd() : "no snap fixture to render");
};

const lane = async (plan) => {
  describePlan(plan);
  const { fixtures, leftOut } = plan;
  // The full check's steps, its queue and its slot, with fewer Rust tests. A rule of its own sets the lane apart in muzzle's status and
  // reports, and a lane that runs the full check counts as one.
  const rule = plan.full.length ? "rust-full" : "check-fast";
  let code = await run("sh", ["scripts/check/muzzle.sh", rule, "node", "scripts/check/slot.mjs", "npm", "run", "check:steps"], {
    CHECK_RUST_FILTER: leftOut.length ? allBut(leftOut) : "",
  });
  // The fixtures wait for a claim of their own once that one has ended, so the lane never asks for one while it holds another.
  const render = code === 0 && fixtures.run;
  if (render) code = await run("npm", ["run", fixtures.run, ...(fixtures.names.length ? ["--", ...fixtures.names] : [])]);
  const rendered = fixtures.run === "snap:all" ? "all" : fixtures.names;
  try {
    // The run before one that was stopped still says what the branch's lane left out.
    if (!STOPPED.includes(code)) addToRecord({ at: Date.now(), branch: git("branch", "--show-current").trim(), full: plan.full.length > 0, passed: code === 0, leftOut, fixtures: render ? rendered : [] });
  } catch (error) {
    say(`this run was not recorded: ${error.message}`);
  }
  const due = reminder();
  if (due) say(due);
  return code;
};

const plan = await decide();
if (asked.plan) console.log(JSON.stringify(plan, null, 2));
else process.exitCode = await lane(plan);
