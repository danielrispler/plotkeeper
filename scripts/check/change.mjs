// What a branch changed, for the fast lane (fast.mjs): the working tree, uncommitted and new files included, against a base commit.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";

/** Runs `git` in a folder and gives what it prints. */
export const gitIn = (root) => (...args) => execFileSync("git", args, { cwd: root, encoding: "utf8", maxBuffer: 2 ** 30, stdio: ["ignore", "pipe", "pipe"] });

/**
 * One side of a changed file: its lines the change took out (`old`) or put in, counted from 1, and its whole text there.
 * @typedef {{ path: string, old: boolean, lines: Set<number>, text: string }} Side
 */

/** Reads a `git diff -U0`: each file's old and new path and changed lines. A hunk's own lines are skipped by their count, whatever they say. */
const readDiff = (diff) => {
  const files = [];
  const rows = diff.split("\n");
  const pathOf = (row) => row.slice("--- a/".length).replace(/\t$/, "");
  for (let at = 0; at < rows.length; at++) {
    if (rows[at].startsWith("diff --git ")) files.push({ old: null, new: null, taken: new Set(), put: new Set() });
    const file = files.at(-1);
    if (rows[at].startsWith("--- a/")) file.old = pathOf(rows[at]);
    else if (rows[at].startsWith("+++ b/")) file.new = pathOf(rows[at]);
    const hunk = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/.exec(rows[at]);
    if (!hunk) continue;
    const [from, count, to, more] = [hunk[1], hunk[2] ?? 1, hunk[3], hunk[4] ?? 1].map(Number);
    for (let i = 0; i < count; i++) file.taken.add(from + i);
    for (let i = 0; i < more; i++) file.put.add(to + i);
    at += count + more;
  }
  return files;
};

/**
 * Every changed file's sides: the old one when lines went, the new one when lines came. A file that only moved has none.
 * @returns {Side[]}
 */
export const changedSides = (root, base) => {
  const git = gitIn(root);
  const now = (path) => {
    try {
      return readFileSync(join(root, path), "utf8");
    } catch {
      return "";
    }
  };
  const diff = git("-c", "core.quotePath=false", "diff", "-U0", "--inter-hunk-context=0", "-M", "--no-color", "--no-ext-diff", "--no-textconv", "--src-prefix=a/", "--dst-prefix=b/", base, "--");
  const changed = readDiff(diff).flatMap((file) => [
    ...(file.old && file.taken.size ? [{ path: file.old, old: true, lines: file.taken, text: git("show", `${base}:${file.old}`) }] : []),
    ...(file.new && file.put.size ? [{ path: file.new, old: false, lines: file.put, text: now(file.new) }] : []),
  ]);
  const added = git("ls-files", "-z", "--others", "--exclude-standard").split("\0").filter(Boolean);
  return [...changed, ...added.map((path) => ({ path, old: false, text: now(path) })).map((side) => ({ ...side, lines: new Set(side.text.split("\n").keys().map((line) => line + 1)) }))];
};
