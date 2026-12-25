// What the check scripts keep in plotkeeper's per-user cache folder, which every worktree and clone on the machine shares: the check
// slots (slot.mjs), the last times of each Rust test (`rust-times.json`) and one line for each run of the fast lane (`fast-lane.jsonl`).
// The tests give another folder in `CHECK_CACHE_DIR`; it is not a setting.
import { appendFileSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

/** The folder: the rule `hook/src/lib.rs` follows for the runs folder (`docs/studio/behaviour/storage.md`), kept the same here. */
export const cacheFolder = () => {
  const env = process.env;
  if (env.CHECK_CACHE_DIR) return env.CHECK_CACHE_DIR;
  if (process.platform === "darwin") return join(homedir(), "Library/Caches/plotkeeper");
  const xdg = env.XDG_CACHE_HOME;
  return join(xdg?.startsWith("/") ? xdg : join(homedir(), ".cache"), "plotkeeper");
};

/** A file's text there, or "" when it can't be read: no file yet, or one that is broken, counts as none. */
const text = (name) => {
  try {
    return readFileSync(join(cacheFolder(), name), "utf8");
  } catch {
    return "";
  }
};
const parsed = (json) => {
  try {
    return JSON.parse(json);
  } catch {
    return null;
  }
};
/** Writes a file whole beside its place and renames it there, so a reader never finds half of it. Of two writers at once, the last one's stays. */
const replace = (name, content) => {
  mkdirSync(cacheFolder(), { recursive: true });
  const mine = join(cacheFolder(), `.${name}.${process.pid}`);
  writeFileSync(mine, content);
  renameSync(mine, join(cacheFolder(), name));
};

const TIMES = "rust-times.json";
/**
 * Each Rust test's last three times in ms, oldest first, by its binary's id and its name with a space between, as nextest prints them.
 * `slow` marks one that has left the fast lane (`keep`, times.mjs).
 * @returns {Record<string, { ms: number[], slow?: true }>}
 */
export const readTimes = () => {
  const times = parsed(text(TIMES));
  return Object.fromEntries(Object.entries(times && typeof times === "object" ? times : {}).filter(([, time]) => Array.isArray(time?.ms)));
};
/** @param {ReturnType<typeof readTimes>} times */
export const writeTimes = (times) => replace(TIMES, JSON.stringify(times));

const RECORD = "fast-lane.jsonl";
const RECORD_MS = 60 * 86_400_000;
/**
 * One run of the fast lane (`branch` and the rest: whether it was the full check and passed, the slow tests it left out, the fixtures it
 * rendered), or one report of `npm run check:missed` (`reported`).
 * @typedef {{ at: number, branch?: string, full?: boolean, passed?: boolean, leftOut?: string[], fixtures?: string[] | "all", reported?: true }} Line
 */
/** @returns {Line[]} the record's lines, oldest first */
export const readRecord = () => text(RECORD).split("\n").map(parsed).filter((line) => typeof line?.at === "number");
/** Adds a line. The lines older than 60 days go then, and only then is the file written anew. @param {Line} line */
export const addToRecord = (line) => {
  mkdirSync(cacheFolder(), { recursive: true });
  appendFileSync(join(cacheFolder(), RECORD), JSON.stringify(line) + "\n");
  const lines = readRecord();
  const kept = lines.filter(({ at }) => at >= Date.now() - RECORD_MS);
  if (kept.length < lines.length) replace(RECORD, kept.map((one) => JSON.stringify(one) + "\n").join(""));
};
/** The lines since the last report. */
export const sinceReport = () => {
  const lines = readRecord();
  return lines.slice(lines.map(({ reported }) => reported).lastIndexOf(true) + 1);
};
