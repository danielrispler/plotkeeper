// What the fast lane (fast.mjs) reads from the Rust sources, by their text alone, since its plan starts no cargo: which test binaries the
// checkout has, which lines are for macOS alone, where each test's body is, and from those the slow tests that run all the same.
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { basename, dirname, extname, join } from "node:path";

export const MARK = 'target_os = "macos"';

// Comments, raw strings, strings and characters, in which a brace closes nothing. A lifetime has no second quote, so it is none of them.
const TOKENS = /\/\/[^\n]*|\/\*[\s\S]*?\*\/|\bb?r(#*)"[\s\S]*?"\1|"(?:\\[\s\S]|[^"\\])*"|'(?:\\(?:u\{[^}]*\}|x[\da-fA-F]{2}|[^\n])|[^\\'\n])'/g;
const blank = (text) => text.replace(/[^\n]/g, " ");
/** The text without its comments, and without its strings too: both as long as the text, so a place in one is the same place in the others. */
const read = (text) => ({
  code: text.replace(TOKENS, (token) => (/^\/[/*]/.test(token) ? blank(token) : token)),
  bare: text.replace(TOKENS, blank),
});

/** Where the bracket opened at `from` closes. */
const closes = (bare, from) => {
  let depth = 0;
  for (let at = from; at < bare.length; at++) {
    if ("([{".includes(bare[at])) depth++;
    else if (")]}".includes(bare[at]) && --depth === 0) return at;
  }
  return bare.length;
};

const KEYWORD = /^(?:pub|fn|async|unsafe|extern|impl|struct|enum|union|trait|mod|type|use|const|static|let|macro_rules)\b/;
/** Where the item, statement or expression that starts at `from` ends, past its other attributes: at its block's close, a `;` or a `,`. */
const itemEnd = (bare, from) => {
  const blankTo = (at) => at + bare.slice(at).search(/\S|$/);
  let start = blankTo(from);
  while (bare.startsWith("#[", start)) start = blankTo(closes(bare, start + 1) + 1);
  const item = KEYWORD.test(bare.slice(start, start + 20));
  // The value of a `let` or a `const` can hold blocks, so only its `;` ends it.
  const value = /^(?:pub(?:\([^)]*\))?\s+)?(?:let|const(?!\s+fn)|static|use|type)\b/.test(bare.slice(start, start + 60));
  for (let at = start; at < bare.length; at++) {
    if (bare[at] === ";" || (bare[at] === "," && !item) || ")]}".includes(bare[at])) return at;
    if (!"([{".includes(bare[at])) continue;
    const block = bare[at] === "{" && !value;
    at = closes(bare, at);
    if (block) return at;
  }
  return bare.length;
};

const lineAt = (text, at) => text.slice(0, at).split("\n").length;
/** Adds the lines of `text` from the character `from` to `to`. */
const addLines = (lines, text, from, to) => {
  for (let line = lineAt(text, from), last = lineAt(text, to); line <= last; line++) lines.add(line);
};

/** Whether a `cfg` predicate holds on macOS alone: its mark is in no `not(…)` and no `any(…)`. */
const macAlone = (predicate) => {
  const group = /\b(?:not|any)\s*\(/.exec(predicate);
  if (!group) return predicate.includes(MARK);
  return macAlone(predicate.slice(0, group.index) + predicate.slice(closes(predicate, group.index + group[0].length - 1) + 1));
};

/** The lines of a Rust file's text that are inside an item or a block for macOS alone. */
const macLines = ({ code, bare }) => {
  const lines = new Set();
  for (const cfg of bare.matchAll(/(#!?\[\s*)?\bcfg(!?)\s*\(/g)) {
    const open = cfg.index + cfg[0].length - 1;
    const close = closes(bare, open);
    if (!macAlone(code.slice(open + 1, close))) continue;
    if (cfg[1]?.startsWith("#!")) addLines(lines, bare, 0, bare.length);
    else if (cfg[1]) addLines(lines, bare, cfg.index, itemEnd(bare, close + 2));
    else if (cfg[2] && /\bif\s*$/.test(bare.slice(0, cfg.index))) {
      const block = /^\s*(?:&&[^{;|]*)?\{/.exec(bare.slice(close + 1));
      if (block) addLines(lines, bare, cfg.index, closes(bare, close + block[0].length));
    }
  }
  return lines;
};

/** Each test's name and lines, its attributes included. */
const testsIn = ({ bare }) =>
  [...bare.matchAll(/(?:#\[(?:[^[\]]|\[[^[\]]*\])*\]\s*)+(?:pub\s+)?(?:async\s+)?fn\s+(\w+)/g)]
    .filter(([found]) => /#\[\s*test\s*\]/.test(found))
    .map((found) => ({ name: found[1], from: lineAt(bare, found.index), to: lineAt(bare, itemEnd(bare, found.index)) }));

const readText = (path) => {
  try {
    return readFileSync(path, "utf8");
  } catch {
    return "";
  }
};
/** The names of a folder's own programs, by cargo's rule: `<name>.rs` and `<name>/main.rs`. */
const programs = (folder) =>
  (existsSync(folder) ? readdirSync(folder, { withFileTypes: true }) : [])
    .filter((entry) => (entry.isDirectory() ? existsSync(join(folder, entry.name, "main.rs")) : entry.name.endsWith(".rs")))
    .map(({ name }) => name.replace(/\.rs$/, ""));

/** The workspace's crates: each folder's name, its package's name and the ids nextest gives its test binaries. */
const cratesOf = (root) => {
  const members = /members\s*=\s*\[([^\]]*)\]/.exec(readText(join(root, "Cargo.toml")))?.[1] ?? "";
  return [...members.matchAll(/"([^"]+)"/g)].map(([, folder]) => {
    const sections = readText(join(root, folder, "Cargo.toml")).split(/^(?=\[)/m);
    const field = (section, name) => new RegExp(`^${name}\\s*=\\s*"?([^"\\n]+)"?`, "m").exec(section)?.[1].trim();
    const named = (kind) => sections.filter((section) => section.startsWith(`[[${kind}]]`));
    const crate = sections.find((section) => section.startsWith("[package]")) ?? "";
    const name = field(crate, "name") ?? folder;
    // `src/main.rs` is the package's program, unless a section gives it a name of its own.
    const main = existsSync(join(root, folder, "src/main.rs")) && !named("bin").some((section) => field(section, "path") === "src/main.rs");
    const found = {
      "": [...programs(join(root, folder, "tests")).filter(() => field(crate, "autotests") !== "false"), ...named("test").map((section) => field(section, "name"))],
      "bin/": [...programs(join(root, folder, "src/bin")), ...(main ? [name] : []), ...named("bin").map((section) => field(section, "name"))],
    };
    const untested = new Set([...named("bin"), ...named("test")].filter((section) => field(section, "test") === "false").map((section) => field(section, "name")));
    const ids = Object.entries(found).flatMap(([kind, names]) => names.filter((one) => !untested.has(one)).map((one) => `${name}::${kind}${one}`));
    return { folder, name, binaries: new Set([...(existsSync(join(root, folder, "src/lib.rs")) ? [name] : []), ...ids]) };
  });
};

const MAC_TOOL = /sandbox-exec|osascript|\/usr\/bin\/security|xcrun/;
// `aarch64-apple-darwin` and `plotkeeper-darwin` are names, not a question about the system.
const DARWIN = /(?<![\w-])darwin\b/i;
const SCRIPT = /\.(?:[cm]?js|ts|sh)$/;

/**
 * The lines of a script that run on macOS alone: one that names `darwin`, and what it opens, by its indent, or what
 * follows it there when every other system returns. A comment's lines are blank.
 */
const macScript = (path, text) => {
  const comment = path.endsWith(".sh") ? /^\s*#/ : /^\s*(?:\/\/|\/\*|\*(?:\s|\/|$))/;
  const rows = text.split("\n").map((row) => (comment.test(row) ? "" : row));
  const indent = (row) => row.search(/\S/);
  const lines = new Set();
  rows.forEach((row, at) => {
    if (!DARWIN.test(row)) return;
    lines.add(at + 1);
    const others = /!==?/.test(row);
    if (others ? !/\breturn\b/.test(row) : !/(?:\{|\bthen|\))\s*$/.test(row)) return;
    const least = indent(row) + (others ? 0 : 1);
    for (let next = at + 1; next < rows.length && (!rows[next].trim() || indent(rows[next]) >= least); next++) lines.add(next + 1);
  });
  return { rows, lines };
};
const macRust = (text) => {
  const sources = read(text);
  const rows = sources.code.split("\n");
  const lines = macLines(sources);
  rows.forEach((row, at) => row.includes(MARK) && lines.add(at + 1));
  return { rows, lines };
};

/** The first changed line of a side that is for macOS alone or names a Mac tool, in words. */
const macChange = ({ path, old, lines, text }) => {
  if (path.startsWith("archive/") || !(path.endsWith(".rs") || SCRIPT.test(path))) return null;
  const mac = path.endsWith(".rs") ? macRust(text) : macScript(path, text);
  for (const line of lines) {
    const row = mac.rows[line - 1]?.trim();
    if (!row) continue;
    if (mac.lines.has(line)) return `${path}:${line} ${old ? "was" : "is"} for macOS alone: ${row}`;
    if (MAC_TOOL.test(row)) return `${path}:${line} ${old ? "named" : "names"} a Mac tool: ${row}`;
  }
  return null;
};
/**
 * Why the change needs the full check, since no pull request's CI runs on a Mac: one line for each file, one it has now before one it lost.
 * @param {import("./change.mjs").Side[]} sides
 */
export const macChanges = (sides) => {
  const files = new Map();
  for (const side of sides.toSorted((a, b) => Number(a.old) - Number(b.old))) files.set(side.path, files.get(side.path) ?? macChange(side));
  return [...files.values()].filter(Boolean);
};

/** The tests whose bodies the change edits, and whether it edits code outside any test. */
const editsOf = ({ path, lines, text }) => {
  if (!path.endsWith(".rs")) return { tests: [], outside: true };
  const sources = read(text);
  const rows = sources.code.split("\n");
  const tests = testsIn(sources);
  const owners = [...lines].filter((line) => rows[line - 1]?.trim()).map((line) => tests.find(({ from, to }) => from <= line && line <= to)?.name);
  return { tests: owners.filter(Boolean), outside: owners.includes(undefined) };
};

/** The name a file gives its module or its test binary: its own, or its folder's for a file such as `mod.rs`. */
const nameOf = (path) => {
  const own = basename(path, extname(path));
  if (!["lib", "main", "mod", "tests"].includes(own)) return own;
  const folder = basename(dirname(path));
  return ["src", "tests"].includes(folder) ? null : folder;
};

/**
 * Which of the slow tests stay out of the lane, and which run all the same, each with why.
 * @param {string} root the checkout
 * @param {string[]} slow the tests that have left the lane, as times.mjs names them
 * @param {string[]} marked the checkout's Rust files with a macOS mark
 * @param {import("./change.mjs").Side[]} sides
 */
export const pickTests = (root, slow, marked, sides) => {
  const crates = cratesOf(root);
  const crateOf = (path) => crates.find(({ folder }) => path.startsWith(`${folder}/`))?.name;
  const edited = new Set();
  const changed = [];
  for (const side of sides.filter(({ path }) => crateOf(path))) {
    const { tests, outside } = editsOf(side);
    for (const name of tests) edited.add(`${crateOf(side.path)} ${name}`);
    if (outside && nameOf(side.path)) changed.push({ path: side.path, crate: crateOf(side.path), name: nameOf(side.path) });
  }
  const matching = (crate, binary, modules) =>
    changed.find((file) => file.crate === crate && (binary === file.name || binary?.startsWith(`${file.name}_`) || modules.includes(file.name)))?.path;
  const onMac = new Set(
    marked.flatMap((path) => {
      const text = read(readText(join(root, path)));
      const lines = macLines(text);
      return testsIn(text).filter(({ to }) => lines.has(to)).map(({ name }) => `${crateOf(path)} ${name}`);
    }),
  );
  const added = [];
  const leftOut = [];
  for (const test of slow) {
    const [binary, path] = test.split(" ");
    const crate = binary.split("::")[0];
    // nextest refuses a filter that names a binary it has not built.
    if (!crates.some(({ binaries }) => binaries.has(binary))) continue;
    const modules = path.split("::");
    const name = `${crate} ${modules.pop()}`;
    const match = matching(crate, binary.split("::")[1], modules);
    const why =
      binary.endsWith("::wire") || modules[0] === "wire" ? "writes a wire sample"
      : onMac.has(name) ? "runs only on a Mac"
      : edited.has(name) ? "the change edits it"
      : match ? `matches ${match}`
      : null;
    if (why) added.push({ test, why });
    else leftOut.push(test);
  }
  return { leftOut, added };
};
