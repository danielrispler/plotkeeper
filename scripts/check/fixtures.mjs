// Which snap fixtures the fast lane (fast.mjs) renders: those the change defines anew, and those built on a helper it changed, found by the
// names in their text. A use this doesn't see is left to `ubuntu snap`, which renders every fixture.
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const FOLDER = "scripts/snap";
const SELF_CHECK = "fixtures-selfcheck.ts";
// Over this many, `snap:all` is quicker, since it renders more pages at once than `snap:some`.
const MOST = 100;
const COMMENT = /^\s*(?:$|\/\/|\/\*|\*(?:\s|\/|$))/;

/**
 * A top-level declaration of a fixture file, or one fixture in a group of them (`entry`), by its name, with its text.
 * @typedef {{ name: string, entry: boolean, text: string }} Piece
 */

/**
 * A file's pieces, the piece each line belongs to, and the file each imported name comes from. A group is an object whose name ends in
 * `Fixtures`, or one that a group spreads, such as `railStates`.
 */
const piecesOf = (text) => {
  /** @type {Piece[]} */
  const pieces = [];
  const owners = [];
  const spread = new Set([...text.matchAll(/^ {2}\.\.\.(\w+),/gm)].map(([, name]) => name));
  let grouped = false;
  let current = [];
  const open = (name, entry) => {
    const piece = { name, entry, text: "" };
    pieces.push(piece);
    return [piece];
  };
  for (const row of text.split("\n")) {
    const [, name, group, rest] = /^(?:export )?(?:async )?(?:const|let|function|type|interface|class|enum) (\w+)( = \{(.*))?/.exec(row) ?? [];
    if (name && group && (/ixtures$/.test(name) || spread.has(name))) {
      // A group on one line lists its fixtures by their names alone.
      grouped = !rest.includes("}");
      current = grouped ? [] : [...rest.matchAll(/\w+/g)].flatMap(([one]) => open(one, true));
    } else if (name) {
      grouped = false;
      current = open(name, false);
    } else if (/^import\b/.test(row) || (grouped && /^(?:\}| {2}\.\.\.)/.test(row))) current = [];
    else if (grouped) {
      const entry = /^ {2}(\w+)\s*[:(,]/.exec(row)?.[1];
      if (entry) current = open(entry, true);
    }
    if (!COMMENT.test(row)) for (const piece of current) piece.text += `${row}\n`;
    owners.push(current);
  }
  const imports = new Map();
  for (const [, names, file] of text.matchAll(/^import (?:type )?\{([^}]*)\} from "\.\/([\w-]+\.ts)"/gm))
    for (const [, name, as] of names.matchAll(/(?:type )?(\w+)(?: as (\w+))?/g)) imports.set(as ?? name, { file, name });
  return { pieces, owners, imports };
};

/** The files the runner loads, from `shared.mjs` on, and its self-check. */
const runner = (root) => {
  const files = new Set([SELF_CHECK, "shared.mjs"]);
  for (const file of files) {
    const path = join(root, FOLDER, file);
    if (!file.endsWith(".mjs") || !existsSync(path)) continue;
    for (const [, next] of readFileSync(path, "utf8").matchAll(/from "\.\/([\w-]+\.mjs)"/g)) files.add(next);
  }
  return files;
};

/** The names of the fixtures the changed pieces define or reach, through any number of helpers. */
const reached = (files, changed) => {
  const names = new Set();
  const users = new Map();
  for (const [file, { pieces, imports }] of files) {
    const own = new Set(pieces.filter(({ entry }) => !entry).map(({ name }) => name));
    for (const piece of pieces)
      for (const word of new Set(piece.text.match(/\w+/g))) {
        const from = own.has(word) ? { file, name: word } : imports.get(word);
        if (!from || (!piece.entry && word === piece.name)) continue;
        const key = `${from.file} ${from.name}`;
        users.set(key, [...(users.get(key) ?? []), { file, piece }]);
      }
  }
  const seen = new Set();
  const queue = [...changed];
  for (const { file, piece } of queue) {
    if (piece.entry) names.add(piece.name);
    const key = `${file} ${piece.name}`;
    if (piece.entry || seen.has(key)) continue;
    seen.add(key);
    queue.push(...(users.get(key) ?? []));
  }
  return names;
};

/**
 * @param {string} root the checkout
 * @param {import("./change.mjs").Side[]} sides
 * @returns {Promise<{ run: "snap:all" | "snap:some" | null, names: string[], why?: string }>}
 */
export const pickFixtures = async (root, sides) => {
  // Only code counts: a comment changes no picture.
  const changes = sides
    .filter(({ path }) => path.startsWith(`${FOLDER}/`))
    .map((side) => ({ ...side, file: side.path.slice(FOLDER.length + 1), lines: [...side.lines].filter((line) => !COMMENT.test(side.text.split("\n")[line - 1] ?? "")) }))
    .filter(({ lines }) => lines.length);
  if (!changes.length) return { run: null, names: [] };
  const loaded = runner(root);
  const ran = changes.find(({ file }) => loaded.has(file));
  if (ran) return { run: "snap:all", names: [], why: `${ran.path} is the runner's own code` };

  const files = new Map(
    readdirSync(join(root, FOLDER))
      .filter((file) => /^(?:base|.*fixtures.*)\.ts$/.test(file) && file !== SELF_CHECK)
      .map((file) => [file, piecesOf(readFileSync(join(root, FOLDER, file), "utf8"))]),
  );
  const changed = changes.flatMap(({ file, lines, text }) => {
    const { owners } = piecesOf(text);
    // A piece the change took out whole is not there any more, and neither is a use of it.
    return lines.flatMap((line) => owners[line - 1] ?? []).map((piece) => ({ file, piece }));
  });
  const { fixtures, leftOut } = await import(pathToFileURL(join(root, FOLDER, "fixtures.ts")).href);
  // A fixture written in a way this doesn't read would be missed for good.
  const read = new Set([...files.values()].flatMap(({ pieces }) => pieces.filter(({ entry }) => entry).map(({ name }) => name)));
  const unread = Object.keys(fixtures).find((name) => !read.has(name));
  if (unread) return { run: "snap:all", names: [], why: `the lane can't find where ${unread} is defined` };
  const found = reached(files, changed);
  const names = [...found].filter((name) => Object.hasOwn(fixtures, name) && !Object.hasOwn(leftOut, name)).toSorted();
  if (names.length > MOST) return { run: "snap:all", names: [], why: `the change reaches ${names.length} fixtures` };
  return { run: names.length ? "snap:some" : null, names };
};
