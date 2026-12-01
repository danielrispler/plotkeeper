// The session panel's rules (spec #1019, ticket #1021): grouping, wake-up names, the snapshot, part rows and the row line.
// Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { cameBack, groupsOf, partRows, rowLine, snapshotOf, wakeName } from "../../dist/session-panel-model.js";

/** @param {any[][]} table */
const rows = (table) => table;
const DAY = 86_400_000;
const NOW = Date.now();
const agents = [
  { id: "abcdefgh", name: "Check the parser" },
  { id: "bv498xyz", name: "bv498" },
  { id: "kkkkkzzz", name: "Fix it" },
];
const wake = (prompt) => ({ prompt, wake_up: true });

test("groups: a turn of Daniel's leads and the wake-ups after it fold under it; the first shown turn leads even as a wake-up", () => {
  const turns = [{}, wake("a"), wake("b"), {}, wake("c")];
  for (const [indexes, want] of rows([
    [[0, 1, 2, 3, 4], [{ lead: 0, wakes: [1, 2] }, { lead: 3, wakes: [4] }]],
    [[1, 2, 3, 4], [{ lead: 1, wakes: [2] }, { lead: 3, wakes: [4] }]],
    [[4, 3, 1, 0], [{ lead: 0, wakes: [1] }, { lead: 3, wakes: [4] }]],
    [[], []],
  ])) assert.deepEqual(groupsOf(turns, indexes), want, JSON.stringify(indexes));
});

test("wake-up names match the whole name; an id's first 5 characters or no agent is a background command", () => {
  for (const [prompt, want] of rows([
    ["worker Check the parser returned", "Check the parser"],
    ["worker Check returned", "a background command"],
    ["worker Check the parser and more returned", "a background command"],
    ["worker bv498 returned", "a background command"],
    ["worker nobody returned", "a background command"],
    ["background job returned", "a background command"],
    ["workers Fix it and Check the parser returned", "a background command"],
  ])) assert.equal(wakeName(agents, { prompt }), want, prompt);
});

test("what came back is listed once each: names with ×N, then background commands counted", () => {
  const p = (...names) => names.map((n) => ({ prompt: `worker ${n} returned` }));
  for (const [turns, want] of rows([
    [p("Fix it"), ["Fix it"]],
    [p("Fix it", "Fix it", "Check the parser"), ["Fix it ×2", "Check the parser"]],
    [p("bv498"), ["1 background command"]],
    [p("Fix it", "bv498", "gone", "Fix it"), ["Fix it ×2", "2 background commands"]],
    [[], []],
  ])) assert.deepEqual(cameBack(agents, turns), want);
});

test("the snapshot is the turns from seen_at_selection, with the earlier ones before; 0 is Recent, the last 5", () => {
  for (const [count, seen, shown, earlier, recent] of rows([
    [10, 7, [7, 8, 9], [0, 1, 2, 3, 4, 5, 6], false],
    [10, 10, [], [0, 1, 2, 3, 4, 5, 6, 7, 8, 9], false],
    [10, 0, [5, 6, 7, 8, 9], [0, 1, 2, 3, 4], true],
    [3, 0, [0, 1, 2], [], true],
    [0, 0, [], [], true],
  ])) assert.deepEqual(snapshotOf(count, seen), { shown, earlier, recent }, `${count} ${seen}`);
});

test("the earlier count is in groups: its wake-ups fold", () => {
  const turns = [{}, wake("a"), wake("b"), {}, wake("c"), {}, {}];
  const { earlier } = snapshotOf(turns.length, 5);
  assert.equal(groupsOf(turns, earlier).length, 2);
});

const file = (path) => ({ root: "/w", path, from: null, added: 1, removed: 0, agent: null });
const turn = (n, paths, fields = {}) => ({ started_at: NOW - (20 - n) * 60_000, ended_at: NOW - (20 - n) * 60_000 + 1000, prompt: `p${n}`, id: `t${n}`, message: null, checks: [], listed: [], files: paths ? { files: paths.map(file), merged: 0 } : null, ...fields });
// The map's placement by folder, cut at 7 days, as `turnLit` does.
const lit = (t) => (t.ended_at ?? t.started_at) + 7 * DAY < NOW ? [] : [...new Set((t.files?.files ?? []).map((f) => f.path.split("/")[0]))];
const none = () => null;

test("part rows: changed since the read point first, then the latest change; ◆ only when new since, ● otherwise", () => {
  const turns = [turn(0, ["core/a.rs"]), turn(1, ["ui/x.ts"]), turn(2, ["core/b.rs"]), turn(3, ["docs/d.md"]), turn(4, ["server/s.rs"])];
  const { rows: shown, more } = partRows(turns, 3, lit, none);
  assert.deepEqual(shown.map((r) => [r.part, r.mark, r.recent]), [["server", "◆", true], ["docs", "◆", true], ["core", "●", false]]);
  assert.equal(more, 1);
  // Without a read point nothing is ◆ or recent, and the latest change leads.
  const bare = partRows(turns, 0, lit, none);
  assert.deepEqual(bare.rows.map((r) => [r.part, r.mark, r.recent]), [["server", "●", false], ["docs", "●", false], ["core", "●", false]]);
  // A part older than 7 days is not placed, so it has no row.
  const old = turn(9, ["old/z"], { started_at: NOW - 9 * DAY, ended_at: NOW - 9 * DAY });
  assert.equal(partRows([old], 0, lit, none).rows.length, 0);
});

test("a part's line is the latest headline of a turn that changed it, else N files changed: a, b, …", () => {
  const turns = [turn(0, ["core/a.rs", "core/sub/b.rs", "core/c.rs"]), turn(1, ["ui/x.ts"]), turn(2, ["ui/x.ts"])];
  const heads = { 1: "**Draws** the `row`." };
  const { rows: listed } = partRows(turns, 0, lit, (i) => heads[i] ?? null);
  const by = Object.fromEntries(listed.map((r) => [r.part, r]));
  assert.deepEqual([by.ui.line, by.ui.made], ["Draws the row.", false]);
  assert.deepEqual([by.core.line, by.core.made], ["3 files changed: a.rs, b.rs, …", true]);
  assert.deepEqual(by.core.files, ["core/a.rs", "core/sub/b.rs", "core/c.rs"]);
  assert.equal(partRows([turn(0, ["core/a.rs"])], 0, lit, none).rows[0].line, "1 file changed: a.rs");
});

test("the row line: headline, a wake-up's came back, Changed parts, then the prompt, the last made", () => {
  const base = { headline: null, prompt: "Fix\nmore", wake: false, back: [], parts: [], files: 0 };
  for (const [given, want] of rows([
    [{ ...base, headline: "**Fixed** the `parser`." , parts: ["core"], files: 2 }, { words: "Fixed the parser.", made: false }],
    [{ ...base, wake: true, back: ["Fix it ×2", "1 background command"] }, { words: "Fix it ×2, 1 background command came back", made: true }],
    [{ ...base, wake: true, back: ["Fix it"], parts: ["core", "ui"], files: 3 }, { words: "Fix it came back · changed core, ui", made: true }],
    [{ ...base, parts: ["core", "ui"], files: 3 }, { words: "Changed core, ui · 3 files", made: true }],
    [{ ...base, parts: ["core"], files: 1 }, { words: "Changed core · 1 file", made: true }],
    [base, { words: "You: “Fix”", made: true }],
    [{ ...base, prompt: "" }, { words: "No changes", made: true }],
  ])) assert.deepEqual(rowLine(given), want, JSON.stringify(given));
});
