// The fast lane (`npm run check:fast`, spec #1626): `scripts/check/times.mjs`, which saves each Rust test's times, and what
// `scripts/check/fast.mjs --plan` decides, both driven as processes. These tests run no cargo, npm or browser. Run: `npm test`.
import { describe, test } from "node:test";
import assert from "node:assert/strict";
import { execFile, execFileSync, spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { addToRecord, readRecord } from "../../scripts/check/cache.mjs";
import { keep } from "../../scripts/check/times.mjs";

const script = (name) => join(import.meta.dirname, "../../scripts/check", name);
const scratch = () => realpathSync(mkdtempSync(join(tmpdir(), "check-fast-test-")));

// A real report of `cargo nextest run`: three tests that passed, and one that failed and printed what looks like a report's line.
const REPORT = readFileSync(join(import.meta.dirname, "ci-logs/nextest-junit.xml"), "utf8");

/** Runs `times.mjs` on a command that leaves `report`, or none, where nextest writes it and exits with `code`. */
const timed = (dir, report, code = 0) => {
  const command = `const { mkdirSync, writeFileSync } = require("node:fs");
    const [report, code] = process.argv.slice(1);
    if (report) { mkdirSync("target/nextest/default", { recursive: true }); writeFileSync("target/nextest/default/junit.xml", report); }
    process.exit(Number(code));`;
  const env = { ...process.env, CHECK_CACHE_DIR: join(dir, "cache") };
  for (const name of ["CARGO_TARGET_DIR", "CHECK_RUST_FILTER"]) delete env[name];
  return spawnSync(process.execPath, [script("times.mjs"), process.execPath, "-e", command, report ?? "", String(code)], { cwd: dir, env, encoding: "utf8" });
};
const saved = (dir) => JSON.parse(readFileSync(join(dir, "cache/rust-times.json"), "utf8"));

test("a run's passes are saved, its failures are not, and a red run stays red", () => {
  const dir = scratch();
  assert.equal(timed(dir, REPORT, 100).status, 100);
  assert.deepEqual(saved(dir), {
    "studio-nx::wire passes_with_output": { ms: [5] },
    "studio-nx::wire passes_slowly": { ms: [265] },
    "studio-nx tests::a_unit_test_passes": { ms: [5] },
  });
});

test("the last three times of a test are kept, oldest first, and a run that wrote no report saves none again", () => {
  const dir = scratch();
  for (const ms of ["0.300", "0.310", "0.320", "0.330"]) timed(dir, REPORT.replace('time="0.265"/', `time="${ms}"/`));
  assert.equal(timed(dir, null, 101).status, 101);
  assert.deepEqual(saved(dir)["studio-nx::wire passes_slowly"].ms, [310, 320, 330]);
  assert.deepEqual(readdirSync(join(dir, "cache")), ["rust-times.json"], "nothing half written is left behind");
});

test("the lane's filter reaches the command, and an empty one adds nothing", () => {
  const args = (filter) => spawnSync(process.execPath, [script("times.mjs"), process.execPath, "-p", "process.argv.slice(1).join()", "--", "run"], { cwd: scratch(), env: { ...process.env, CHECK_CACHE_DIR: scratch(), CHECK_RUST_FILTER: filter }, encoding: "utf8" }).stdout.trim();
  assert.equal(args("not (test(=a))"), "run,-E,not (test(=a))");
  assert.equal(args(""), "run");
});

test("a times file that can't be read is replaced, and a cache folder that can't be written fails no run", () => {
  const dir = scratch();
  timed(dir, REPORT);
  writeFileSync(join(dir, "cache/rust-times.json"), '{"studio-nx::wire passes_slowly": {"ms"');
  assert.equal(timed(dir, REPORT).status, 0);
  assert.deepEqual(saved(dir)["studio-nx::wire passes_slowly"].ms, [265]);
  const blocked = scratch();
  writeFileSync(join(blocked, "cache"), "a file where the folder goes");
  const ran = timed(blocked, REPORT);
  assert.equal(ran.status, 0, ran.stderr);
  assert.match(ran.stderr, /^check: the Rust tests' times were not saved: /m);
  assert.ok(existsSync(join(blocked, "target/nextest/default/junit.xml")));
});

// A small workspace with this repository's shapes: a crate with a binary for each test file and one with a single binary, Mac-only code, a
// test only a Mac runs, one that writes a wire sample, and snap fixtures in a list, in a group and built on helpers of two files.
const FILES = {
  "Cargo.toml": '[workspace]\nmembers = ["server", "core"]\n',
  "server/Cargo.toml": '[package]\nname = "studio-server"\n',
  "core/Cargo.toml": '[package]\nname = "studio-core"\nautotests = false\n\n[[test]]\nname = "it"\npath = "tests/main.rs"\n\n[[bin]]\nname = "replay"\npath = "src/main.rs"\n',
  "server/src/lib.rs": "pub mod install;\n",
  "server/src/install.rs": `//! Install.
pub fn wire(home: &str) -> bool {
    !home.is_empty()
}

#[cfg(target_os = "macos")]
#[must_use]
pub fn opens<'a, T: Into<&'a str>>(url: T) -> bool {
    let brace = '{';
    url.into().starts_with(brace)
}

pub fn opener() -> &'static str {
    if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn runs() -> bool {
    true
}
`,
  "server/tests/install.rs": `fn home() -> String {
    "a home".into()
}

/// Every agent.
#[test]
fn installs_every_agent() {
    let config = r#"
}
"#;
    assert!(home() != config);
}

#[test]
fn uninstalls() {
    assert!(!home().is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn a_linked_zshrc_stays_a_link() {
    assert!(!home().is_empty());
}
`,
  "server/tests/wire.rs": "#[test]\nfn the_samples_are_written() {}\n",
  "core/src/lib.rs": "pub mod turns;\n",
  "core/src/main.rs": "fn main() {}\n",
  "core/src/turns.rs": "pub fn turns() -> u8 {\n    1\n}\n",
  "core/tests/main.rs": "mod turns;\n",
  "core/tests/turns.rs": "#[test]\nfn a_turn_ends() {}\n",
  "scripts/open.sh": "case $(uname) in\n  Darwin)\n    open it\n    ;;\n  *)\n    xdg-open it\n    ;;\nesac\n",
  "scripts/path.mjs": 'export function path(path) {\n  if (process.platform !== "darwin") return path;\n  return path;\n}\nexport const other = 1;\n',
  "scripts/snap/shared.mjs": 'import { snapPage } from "./page.mjs";\nsnapPage();\n',
  "scripts/snap/page.mjs": "export const snapPage = () => 1;\n",
  "scripts/snap/base.ts": "export interface Fixture {\n  name: string;\n}\n",
  "scripts/snap/fixtures-selfcheck.ts": "export const selfCheck = {};\n",
  "scripts/snap/fixtures-shared.ts": `import type { Fixture } from "./base.ts";

export const session = (): Fixture => ({
  name: "a session",
});

export const crowd = (): Fixture => ({
  name: "a crowd",
});
`,
  "scripts/snap/fixtures-map.ts": `import type { Fixture } from "./base.ts";
import { session } from "./fixtures-shared.ts";

const plate = (): Fixture => ({
  name: "a plate",
});

export const mapSession = (): Fixture => ({
  name: session().name + " on the map",
});

export const mapBroken = (): Fixture => ({
  name: "a broken " + plate().name,
});

const states = {
  mapCalm: (): Fixture => ({ name: "calm" }),
  mapBusy: (): Fixture => ({ name: "busy " + plate().name }),
};

export const mapFixtures = {
  ...states,
  mapPlate: (): Fixture => ({
    name: "one " + plate().name,
  }),
  mapEmpty: (): Fixture => ({ name: "empty" }),
};
`,
  // Its own `plate`, which is not the map's.
  "scripts/snap/fixtures-list.ts": `import type { Fixture } from "./base.ts";
import { session } from "./fixtures-shared.ts";

const plate = "a list";

const row = () => plate + session().name;

export const list = (): Fixture => ({
  name: row(),
});
`,
  "scripts/snap/fixtures-crowd.ts": `import { crowd } from "./fixtures-shared.ts";

export const crowdFixtures = {
${Array.from({ length: 101 }, (_, i) => `  crowd${i}: () => crowd(),`).join("\n")}
};
`,
  "scripts/snap/fixtures.ts": `import { crowdFixtures } from "./fixtures-crowd.ts";
import { list } from "./fixtures-list.ts";
import { mapBroken, mapFixtures, mapSession } from "./fixtures-map.ts";

export const leftOut = {
  mapBroken: "fails on purpose",
};

export const fixtures = {
  ...crowdFixtures,
  ...mapFixtures,
  mapBroken,
  mapSession,
  // The list.
  list,
  listNarrow: () => ({ ...list(), width: 400 }),
};
`,
};

const INSTALLS = "studio-server::install installs_every_agent";
const UNINSTALLS = "studio-server::install uninstalls";
const ZSHRC = "studio-server::install a_linked_zshrc_stays_a_link";
const WIRE = "studio-server::wire the_samples_are_written";
const TURN_ENDS = "studio-core::it turns::a_turn_ends";
const TURN_STARTS = "studio-core turns::tests::a_turn_starts";
const SLOW = [300, 300, 300];
// Every test is slow, unless a row says otherwise.
const TIMES = { [INSTALLS]: SLOW, [UNINSTALLS]: SLOW, [ZSHRC]: SLOW, [WIRE]: SLOW, [TURN_ENDS]: SLOW, [TURN_STARTS]: SLOW };
const ALWAYS = { [ZSHRC]: "runs only on a Mac", [WIRE]: "writes a wire sample" };
const without = (...names) => [INSTALLS, UNINSTALLS, TURN_ENDS, TURN_STARTS].filter((name) => !names.includes(name));

const write = (dir, files) => {
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(dirname(join(dir, path)), { recursive: true });
    writeFileSync(join(dir, path), text);
  }
};
const git = (dir, ...args) => execFileSync("git", ["-c", "user.name=a", "-c", "user.email=a@example.invalid", "-c", "commit.gpgsign=false", ...args], { cwd: dir, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
const commit = (dir) => {
  git(dir, "add", "-A");
  git(dir, "commit", "-q", "--allow-empty", "-m", "a commit");
};

// The workspace at its base commit, which each row copies.
const template = scratch();
write(template, FILES);
git(template, "init", "-q", "-b", "work");
commit(template);
git(template, "update-ref", "refs/remotes/origin/main", "HEAD");

/** `[path, from, to]` replaces text in the workspace's own file; `{ path: text }` adds files. */
const change = (dir, edits) => {
  for (const edit of edits) {
    if (!Array.isArray(edit)) {
      write(dir, edit);
      continue;
    }
    const [path, from, to] = edit;
    const text = readFileSync(join(dir, path), "utf8");
    assert.ok(text.includes(from), `${path} has no ${from}`);
    writeFileSync(join(dir, path), text.replace(from, to));
  }
};

/**
 * The plan for a row: its edits are committed on the branch, or left in the working tree when the row says so.
 * @param {{ edits?: any[], uncommitted?: boolean, before?: (dir: string) => void, times?: Record<string, number[]>, timesFile?: string, record?: any[], args?: string[] }} row
 */
const planned = ({ edits = [], uncommitted = false, before, times = {}, timesFile, record, args = [] }) => {
  const root = scratch();
  const [dir, cache] = [join(root, "repo"), join(root, "cache")];
  cpSync(template, dir, { recursive: true });
  before?.(dir);
  change(dir, edits);
  if (!uncommitted) commit(dir);
  const seen = Object.entries({ ...TIMES, ...times }).map(([name, took]) => [name, took.reduce((time, ms) => keep(time, ms), /** @type {any} */ (undefined))]);
  write(cache, { "rust-times.json": timesFile ?? JSON.stringify(Object.fromEntries(seen)) });
  if (record) write(cache, { "fast-lane.jsonl": record.map((line) => JSON.stringify(line) + "\n").join("") });
  return new Promise((resolve, reject) => {
    execFile(process.execPath, [script("fast.mjs"), "--plan", ...args], { cwd: dir, env: { ...process.env, CHECK_CACHE_DIR: cache } }, (error, stdout, stderr) => {
      if (error) reject(new Error(stderr || error.message));
      else resolve(JSON.parse(stdout));
    });
  });
};
const branches = (count) => Array.from({ length: count }, (_, i) => ({ at: Date.now() - 1000, branch: `issue-${i}`, passed: true, leftOut: [], fixtures: [] }));
const FAST = { run: null, names: [] };
const some = (...names) => ({ run: "snap:some", names });

// Each row's plan holds what its `want` names: `leftOut`, `added` (each test with why), `full` (why the full check runs) and `fixtures`.
const PLANS = [
  { row: "three slow times leave the lane, but not the Mac's own tests and the wire samples' writers", want: { full: [], leftOut: without(), added: ALWAYS, fixtures: FAST, reminder: null } },
  { row: "a new test runs, and one with two slow times", times: { [INSTALLS]: [], [UNINSTALLS]: [900, 900] }, want: { leftOut: without(INSTALLS, UNINSTALLS) } },
  { row: "slow times from load keep a test in", times: { [INSTALLS]: [900, 199, 900], [UNINSTALLS]: [200, 200, 200] }, want: { leftOut: without(INSTALLS) } },
  { row: "a test comes back at one time under 100 ms, not before", times: { [INSTALLS]: [300, 300, 300, 99], [UNINSTALLS]: [300, 300, 300, 100, 100, 100] }, want: { leftOut: without(INSTALLS) } },
  { row: "a times file that can't be read leaves nothing out", timesFile: '{"studio', want: { leftOut: [], added: {} } },
  { row: "a saved test whose binary this checkout lacks is not named", times: { "studio-server::gone a_test": SLOW, "studio-old a_test": SLOW, "studio-core::bin/studio-core a_test": SLOW, "studio-core::bin/replay a_test": SLOW }, want: { leftOut: [...without(), "studio-core::bin/replay a_test"] } },
  // The tests a change adds back.
  { row: "an edited slow test runs", edits: [["server/tests/install.rs", "home() != config", "home() > config"]], want: { leftOut: without(INSTALLS), added: { ...ALWAYS, [INSTALLS]: "the change edits it" } } },
  { row: "a line taken out of a slow test runs it", edits: [["server/tests/install.rs", "    assert!(home() != config);\n", ""]], want: { leftOut: without(INSTALLS) } },
  { row: "slow tests that match a changed file run", edits: [["core/src/turns.rs", "1", "2"]], want: { full: [], leftOut: without(TURN_ENDS, TURN_STARTS), added: { ...ALWAYS, [TURN_ENDS]: "matches core/src/turns.rs", [TURN_STARTS]: "matches core/src/turns.rs" } } },
  { row: "an edit in a test file outside any test adds the file's tests", edits: [["server/tests/install.rs", '"a home"', '"home"']], want: { leftOut: without(INSTALLS, UNINSTALLS), added: { ...ALWAYS, [INSTALLS]: "matches server/tests/install.rs", [UNINSTALLS]: "matches server/tests/install.rs" } } },
  { row: "a comment's edit adds none", edits: [["server/tests/install.rs", "/// Every agent.", "/// Each agent."], ["core/src/turns.rs", "pub fn", "// Turns.\npub fn"]], want: { leftOut: without() } },
  { row: "a test taken out whole adds no other", edits: [["server/tests/install.rs", '#[test]\nfn uninstalls() {\n    assert!(!home().is_empty());\n}\n', ""]], want: { leftOut: without(UNINSTALLS) } },
  { row: "uncommitted and new files count", uncommitted: true, edits: [["server/tests/install.rs", "home() != config", "home() > config"], { "core/src/folds.rs": "pub fn folds() {}\n" }], times: { "studio-core folds::tests::folds": SLOW }, want: { leftOut: without(INSTALLS), added: { ...ALWAYS, [INSTALLS]: "the change edits it", "studio-core folds::tests::folds": "matches core/src/folds.rs" } } },
  { row: "another base", before: (dir) => { change(dir, [["core/src/turns.rs", "1", "2"]]); commit(dir); git(dir, "branch", "spec-1-a"); }, args: ["--base", "spec-1-a"], edits: [["server/tests/install.rs", "home() != config", "home() > config"]], want: { leftOut: without(INSTALLS) } },
  { row: "a base that moved on is compared at the merge base", before: (dir) => { git(dir, "checkout", "-q", "-b", "other"); change(dir, [["core/src/turns.rs", "1", "2"]]); commit(dir); git(dir, "update-ref", "refs/remotes/origin/main", "HEAD"); git(dir, "checkout", "-q", "work"); }, want: { leftOut: without() } },
  // The full check.
  { row: "a line of a Mac-only item runs the full check", edits: [["server/src/install.rs", "starts_with(brace)", "ends_with(brace)"]], want: { full: ["server/src/install.rs:10 is for macOS alone: url.into().ends_with(brace)"], leftOut: [], added: {} } },
  { row: "so does a line of a Mac-only block", edits: [["server/src/install.rs", '"open"', '"/usr/bin/open"']], want: { full: ['server/src/install.rs:15 is for macOS alone: "/usr/bin/open"'] } },
  { row: "and a script's", edits: [["scripts/open.sh", "    open it", "    open -g it"]], want: { full: ["scripts/open.sh:3 is for macOS alone: open -g it"] } },
  { row: "and what follows a script's early return anywhere else", edits: [["scripts/path.mjs", "  return path;\n}", "  return path + 1;\n}"]], want: { full: ["scripts/path.mjs:3 is for macOS alone: return path + 1;"] } },
  { row: "but not what follows that function", edits: [["scripts/path.mjs", "other = 1", "other = 2"]], want: { full: [] } },
  { row: "a file with a space and an accent, and a line that looks like a diff's header", edits: [{ "scripts/a méthod.sh": "++ b/other.sh\nxcrun git\n" }], want: { full: ["scripts/a méthod.sh:2 names a Mac tool: xcrun git"] } },
  { row: "a Mac tool runs the full check", edits: [["core/src/turns.rs", "    1", '    run("/usr/bin/security")']], want: { full: ['core/src/turns.rs:2 names a Mac tool: run("/usr/bin/security")'] } },
  { row: "a Mac line taken out runs the full check", edits: [["server/src/install.rs", "#[must_use]\npub fn opens", "pub fn opens"]], want: { full: ["server/src/install.rs:7 was for macOS alone: #[must_use]"] } },
  { row: "an unmarked line in a file with Mac code does not", edits: [["server/src/install.rs", "!home.is_empty()", "home.len() > 1"], ["server/src/install.rs", '"xdg-open"', '"open-it"'], ["server/src/install.rs", "    true", "    false"]], want: { full: [], leftOut: without(INSTALLS, UNINSTALLS) } },
  { row: "nor does a comment that names a Mac tool", edits: [["core/src/turns.rs", "pub fn", "// Not xcrun.\npub fn"], { "docs/mac.md": "sandbox-exec\n" }], want: { full: [] } },
  // The fixtures.
  { row: "an edited fixture renders", edits: [["scripts/snap/fixtures-map.ts", '" on the map"', '" on a map"']], want: { fixtures: some("mapSession") } },
  { row: "so does an edited entry of a file's group", edits: [["scripts/snap/fixtures-map.ts", '"empty"', '"nothing"']], want: { fixtures: some("mapEmpty") } },
  { row: "so does one of a group that another group spreads", edits: [["scripts/snap/fixtures-map.ts", '"calm"', '"still"']], want: { fixtures: some("mapCalm") } },
  { row: "a fixture the search can't find in any file renders them all", edits: [["scripts/snap/fixtures-map.ts", '"empty"', '"nothing"'], ["scripts/snap/fixtures.ts", "  mapBroken,\n", "  mapBroken,\n  ...Object.fromEntries([[\"mapMade\", mapSession]]),\n"]], want: { fixtures: { run: "snap:all", names: [] } } },
  { row: "one that snap:all leaves out does not", edits: [["scripts/snap/fixtures-map.ts", '"a broken "', '"broken "']], want: { fixtures: FAST } },
  { row: "an edited helper renders the fixtures of its own file that use it", edits: [["scripts/snap/fixtures-map.ts", '"a plate"', '"plate"']], want: { fixtures: some("mapBusy", "mapPlate") } },
  { row: "through another helper too, and through the list's entries", edits: [["scripts/snap/fixtures-list.ts", '"a list"', '"list"']], want: { fixtures: some("list", "listNarrow") } },
  { row: "an edited entry of the list renders its fixture", edits: [["scripts/snap/fixtures.ts", "width: 400", "width: 300"]], want: { fixtures: some("listNarrow") } },
  { row: "a shared helper renders the fixtures that use it in every file", edits: [["scripts/snap/fixtures-shared.ts", '"a session"', '"session"']], want: { fixtures: some("list", "listNarrow", "mapSession") } },
  { row: "a line taken out of a shared helper counts", edits: [["scripts/snap/fixtures-shared.ts", '  name: "a session",\n', ""]], want: { fixtures: some("list", "listNarrow", "mapSession") } },
  { row: "a helper more than 100 fixtures use renders them all", edits: [["scripts/snap/fixtures-shared.ts", '"a crowd"', '"crowd"']], want: { fixtures: { run: "snap:all", names: [] } } },
  { row: "the runner renders them all", edits: [["scripts/snap/shared.mjs", "snapPage();", "snapPage(1);"]], want: { fixtures: { run: "snap:all", names: [] } } },
  { row: "so does what the runner loads", edits: [["scripts/snap/page.mjs", "=> 1", "=> 2"]], want: { fixtures: { run: "snap:all", names: [] } } },
  { row: "and its self-check", edits: [["scripts/snap/fixtures-selfcheck.ts", "{}", "{ a: 1 }"]], want: { fixtures: { run: "snap:all", names: [] } } },
  { row: "a comment in a fixture file, and a page change with no fixture edit, render none", edits: [["scripts/snap/fixtures.ts", "// The list.", "// Lists."], { "ui/map.ts": "export {};\n" }], want: { fixtures: FAST } },
  { row: "fixtures render beside a full check too", edits: [["scripts/snap/fixtures-map.ts", '"empty"', '"nothing"'], ["scripts/open.sh", "    open it", "    open -g it"]], want: { fixtures: some("mapEmpty") } },
  // The reminder.
  { row: "29 branches since the last report are no reason for one", record: branches(29), want: { reminder: null } },
  { row: "30 are, and the line names the command", record: [...branches(30), { at: 1, branch: "issue-0" }], want: { reminder: "30 branches have used the fast lane since its last report: run `npm run check:missed` and show Daniel what it prints" } },
  { row: "branches from before the last report don't count", record: [...branches(30), { at: Date.now(), reported: true }, ...branches(29)], want: { reminder: null } },
  { row: "a broken line of the record is skipped", record: [...branches(29), "broken"], want: { reminder: null } },
];

describe("the fast lane's plan", { concurrency: 8 }, () => {
  for (const { row, want, ...setup } of PLANS)
    test(row, async () => {
      const plan = await planned(setup);
      const got = {
        full: plan.full,
        leftOut: plan.leftOut.toSorted(),
        added: Object.fromEntries(plan.added.map(({ test: name, why }) => [name, why])),
        fixtures: { run: plan.fixtures.run, names: plan.fixtures.names },
        reminder: plan.reminder,
      };
      for (const [key, value] of Object.entries(want)) assert.deepEqual(got[key], key === "leftOut" ? value.toSorted() : value, key);
    });
});

// The lane itself, with stand-ins for the steps and for snap, inside a muzzle claim, where it asks for no queue and no slot.
const LANES = [
  { row: "a green check renders the fixtures after it", code: 0, ran: ["check", "snap mapCalm"], record: [{ passed: true, full: false, leftOut: without(TURN_ENDS, TURN_STARTS), fixtures: ["mapCalm"] }] },
  { row: "a red check renders none and stays red", code: 3, ran: ["check"], record: [{ passed: false, full: false, leftOut: without(TURN_ENDS, TURN_STARTS), fixtures: [] }] },
  { row: "a stopped check is not in the record", code: 130, ran: ["check"], record: [] },
];
for (const { row, code, ran, record } of LANES)
  test(`the lane: ${row}`, () => {
    const root = scratch();
    const [dir, cache, log] = [join(root, "repo"), join(root, "cache"), join(root, "ran")];
    cpSync(template, dir, { recursive: true });
    for (const name of ["muzzle.sh", "slot.mjs", "cache.mjs"]) cpSync(script(name), join(dir, "scripts/check", name));
    write(dir, {
      "package.json": JSON.stringify({ type: "module", scripts: { "check:steps": "node steps.mjs check", "snap:some": "node steps.mjs snap" } }),
      "steps.mjs": `import { appendFileSync } from "node:fs";
        const [what, ...names] = process.argv.slice(2);
        appendFileSync(${JSON.stringify(log)}, JSON.stringify({ ran: [what, ...names].join(" "), filter: process.env.CHECK_RUST_FILTER }) + "\\n");
        process.exit(what === "check" ? ${code} : 0);`,
    });
    commit(dir);
    git(dir, "update-ref", "refs/remotes/origin/main", "HEAD");
    change(dir, [["scripts/snap/fixtures-map.ts", '"calm"', '"still"'], ["core/src/turns.rs", "1", "2"]]);
    write(cache, { "rust-times.json": JSON.stringify(Object.fromEntries(Object.keys(TIMES).map((name) => [name, { ms: SLOW, slow: true }]))) });
    const done = spawnSync(process.execPath, [script("fast.mjs")], { cwd: dir, env: { ...process.env, CHECK_CACHE_DIR: cache, IN_MUZZLE: "1", MUZZLE_HOLD: "test" }, encoding: "utf8" });
    assert.equal(done.status, code, done.stderr);
    const steps = readFileSync(log, "utf8").trim().split("\n").map((line) => JSON.parse(line));
    assert.deepEqual(steps.map((step) => step.ran), ran);
    assert.equal(steps[0].filter, "not ((binary_id(=studio-server::install) & (test(=installs_every_agent) | test(=uninstalls))))");
    const lines = existsSync(join(cache, "fast-lane.jsonl")) ? readFileSync(join(cache, "fast-lane.jsonl"), "utf8").trim().split("\n").map((line) => JSON.parse(line)) : [];
    assert.deepEqual(lines.map(({ at: _, ...line }) => line), record.map((line) => ({ branch: "work", ...line })));
  });

// With IN_MUZZLE and no hold, muzzle.sh stops before anything runs and names the rule it was given.
for (const { rule, row, edit } of [
  { rule: "check-fast", row: "a change to shared code", edit: ["core/src/turns.rs", "1", "2"] },
  { rule: "rust-full", row: "a change to Mac-only code, which runs the full check,", edit: ["scripts/open.sh", "    open it", "    open -g it"] },
])
  test(`the lane: ${row} queues as ${rule}`, () => {
    const root = scratch();
    const dir = join(root, "repo");
    cpSync(template, dir, { recursive: true });
    cpSync(script("muzzle.sh"), join(dir, "scripts/check/muzzle.sh"));
    commit(dir);
    git(dir, "update-ref", "refs/remotes/origin/main", "HEAD");
    change(dir, [edit]);
    const env = { ...process.env, CHECK_CACHE_DIR: join(root, "cache"), IN_MUZZLE: "1" };
    delete env.MUZZLE_HOLD;
    const done = spawnSync(process.execPath, [script("fast.mjs")], { cwd: dir, env, encoding: "utf8" });
    assert.equal(done.status, 125, done.stderr);
    assert.match(done.stderr, new RegExp(`no MUZZLE_HOLD, so ${rule} stops before it runs`));
  });

test("the record drops its lines older than 60 days when one is added", () => {
  const day = 86_400_000;
  process.env.CHECK_CACHE_DIR = scratch();
  try {
    for (const age of [61, 59, 0]) addToRecord({ at: Date.now() - age * day, branch: `${age} days` });
    assert.deepEqual(readRecord().map(({ branch }) => branch), ["59 days", "0 days"]);
  } finally {
    delete process.env.CHECK_CACHE_DIR;
  }
});
