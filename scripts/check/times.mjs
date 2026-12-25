#!/usr/bin/env node
// `node scripts/check/times.mjs cargo nextest run <options>`, the Rust tests of `npm run check` and of the fast lane (`npm run check:fast`,
// fast.mjs): runs the command, then saves the time of every test that passed, from the JUnit report nextest writes (`.config/nextest.toml`).
// A red run saves its passes too. The fast lane leaves tests out through `CHECK_RUST_FILTER`, a nextest filter. The command's exit code is
// this script's, whether the times could be saved or not.
import { spawn } from "node:child_process";
import { existsSync, readFileSync, realpathSync, rmSync } from "node:fs";
import { constants } from "node:os";
import { join } from "node:path";
import { readTimes, writeTimes } from "./cache.mjs";

const KEPT = 3;
// A test leaves the lane when even the lowest of its three times is this long, and comes back at one time under the second bar. The first is
// high because a test takes about twice as long when three lanes run at once (spec #1626, "Picking the Rust tests").
const LEAVES_MS = 200;
const RETURNS_MS = 100;

/**
 * What is kept of a test once it took `took` ms.
 * @param {{ ms: number[], slow?: true } | undefined} time
 * @returns {{ ms: number[], slow?: true }}
 */
export const keep = (time, took) => {
  const ms = [...(time?.ms ?? []), took].slice(-KEPT);
  const slow = time?.slow ? took >= RETURNS_MS : ms.length === KEPT && Math.min(...ms) >= LEAVES_MS;
  return slow ? { ms, slow } : { ms };
};

/** The tests that passed in a report, each with its ms. What a test printed is escaped there, so it can't pass for a test of its own. */
const passes = (report) =>
  [...report.matchAll(/<testcase name="([^"]*)" classname="([^"]*)"[^>]*? time="([\d.]+)"(?:\/>|>([\s\S]*?)<\/testcase>)/g)]
    .filter(([, , , , inside = ""]) => !/<(?:failure|error|skipped)\b/.test(inside))
    .map(([, name, binary, seconds]) => ({ test: `${binary} ${name}`, ms: Math.round(Number(seconds) * 1000) }));

const save = (path) => {
  try {
    const passed = passes(readFileSync(path, "utf8"));
    const times = readTimes();
    for (const { test, ms } of passed) times[test] = keep(times[test], ms);
    writeTimes(times);
  } catch (error) {
    process.stderr.write(`check: the Rust tests' times were not saved: ${error.message}\n`);
  }
};

if (process.argv[1] && realpathSync(process.argv[1]) === import.meta.filename) {
  const report = join(process.env.CARGO_TARGET_DIR ?? "target", "nextest/default/junit.xml");
  // A run that stops before its tests, at a compile error, writes none, and an older one's times are saved already.
  rmSync(report, { force: true });
  const [command, ...args] = process.argv.slice(2);
  const filter = process.env.CHECK_RUST_FILTER;
  const child = spawn(command, filter ? [...args, "-E", filter] : args, { stdio: "inherit" });
  // A stop reaches the whole process group (slot.mjs), so nextest ends by itself and this waits for it.
  for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => {});
  child.on("error", (error) => {
    process.stderr.write(`check: ${command} could not start: ${error.message}\n`);
    process.exit(127);
  });
  child.on("close", (code, signal) => {
    if (existsSync(report)) save(report);
    process.exit(code ?? 128 + constants.signals[signal]);
  });
}
