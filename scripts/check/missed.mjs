#!/usr/bin/env node
// `npm run check:missed`: what pull requests' CI caught since this last ran, and why the fast lane (fast.mjs) did not (spec #1626). It reads
// the failing tests and snap fixtures in the logs of `studio.yml`'s red runs, and sets each against the last lane run on that branch before
// the CI run: "left out" by the lane, "passed here", or "no lane run". It only reads from GitHub; the record gets one line, that it ran.
import { execFileSync } from "node:child_process";
import { addToRecord, readRecord } from "./cache.mjs";

const gh = (...args) => execFileSync("gh", args, { encoding: "utf8", maxBuffer: 2 ** 30, stdio: ["ignore", "pipe", "pipe"] });
const DAY_MS = 86_400_000;

const ESCAPE = String.fromCharCode(27);
/** A log's lines by job, as the runner printed them: no job, step or time in front, and no colours, whose escape `gh` prints as `^[`. */
const jobsIn = (log) =>
  Map.groupBy(
    log.split("\n").flatMap((row) => {
      const [job, , ...rest] = row.split("\t");
      const line = rest.join("\t").replace(/^\ufeff?\S+Z /, "").replaceAll(ESCAPE, "^[").replace(/\^\[\[[\d;]*m/g, "");
      return rest.length ? [{ job, line }] : [];
    }),
    ({ job }) => job,
  );

/** What failed in one job: its tests and fixtures, or the step it ended in when the log names none. */
const failuresIn = (job, lines) => {
  const found = new Map();
  let rendering = false;
  let step = "";
  let ended = "";
  lines.forEach((line, at) => {
    step = /^##\[group\]Run (.*)/.exec(line)?.[1] ?? step;
    if (/^##\[error\]Process completed with exit code/.test(line)) ended ||= step;
    if (/^snap:all: \d+ fixtures in /.test(line)) rendering = true;
    const rust = /^\s*(?:FAIL|TIMEOUT|LEAK-FAIL|SIG[A-Z]+) \[[^\]]*\] (?:\([^)]*\) )?(\S+ \S+)$/.exec(line)?.[1];
    const node = /^not ok \d+ - (.*)/.exec(line)?.[1].replace(/\\(.)/g, "$1") ?? /^✖ (.*) \([\d.]+m?s\)$/.exec(line)?.[1];
    // A failed fixture is its name alone on a line, over what it said.
    const fixture = rendering && /^\w+$/.test(line) && lines[at + 1]?.startsWith("  ") && line;
    if (rust) found.set(rust, "rust");
    else if (node) found.set(node, "node");
    else if (fixture) found.set(fixture, "fixture");
  });
  if (!found.size) found.set(`${job}: ${ended || "a step the log does not name"}`, "step");
  return [...found].map(([name, kind]) => ({ name, kind }));
};

/** Why the lane let a failure through, by its last run on the branch before CI's. One that was red can say only what it left out. */
const answer = ({ name, kind }, lane) => {
  if (kind === "rust" && lane?.leftOut?.includes(name)) return "left out";
  if (!lane?.passed) return "no lane run";
  return kind === "fixture" && lane.fixtures !== "all" && !lane.fixtures?.includes(name) ? "left out" : "passed here";
};

const now = Date.now();
const record = readRecord();
const since = record.findLast(({ reported }) => reported)?.at ?? record[0]?.at;
if (since === undefined) {
  console.log("The fast lane has not run on this machine yet, so there is nothing to compare CI with.");
  process.exit(0);
}
// A run that started before the last report and ended after it was still open then.
const day = new Date(since - DAY_MS).toISOString().slice(0, 10);
const listed = gh("run", "list", "--workflow", "studio.yml", "--event", "pull_request", "--status", "failure", "--created", `>=${day}`, "--limit", "500", "--json", "databaseId,headBranch,createdAt,updatedAt,url");
const red = JSON.parse(listed).filter(({ updatedAt }) => Date.parse(updatedAt) > since);
const pulls = new Map(red.length ? JSON.parse(gh("pr", "list", "--state", "all", "--limit", "500", "--json", "number,headRefName")).map(({ number, headRefName }) => [headRefName, `#${number}`]).reverse() : []);

if (!red.length) console.log(`CI caught nothing since ${new Date(since).toISOString()}.`);
for (const { databaseId, headBranch, createdAt, url } of red) {
  const lane = record.findLast(({ branch, at }) => branch === headBranch && at < Date.parse(createdAt));
  const where = `(${pulls.get(headBranch) ?? headBranch}, ${url})`;
  let log;
  try {
    log = gh("run", "view", String(databaseId), "--log-failed");
  } catch (error) {
    process.exitCode = 1;
    console.log(`its log could not be read: ${String(error.stderr || error.message).trim()} ${where}`);
    continue;
  }
  for (const [job, lines] of jobsIn(log)) for (const failure of failuresIn(job, lines.map(({ line }) => line))) console.log(`${answer(failure, lane).padEnd(12)} ${failure.name} ${where}`);
}
// The next report starts here, unless this one is not whole.
if (!process.exitCode) addToRecord({ at: now, reported: true });
