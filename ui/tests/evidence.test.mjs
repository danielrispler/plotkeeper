// The evidence line under a turn's Headline (danielrispler/plotkeeper#113). Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument, tauri } from "./dom.mjs";

globalThis.document = fakeDocument();
const { diffRequest } = await import("../../dist/diff.js");
const diffOpens = [];
diffRequest.open = (session, turn) => diffOpens.push([session, turn]);
const { evidenceLine, evidenceRows, evidenceElement: drawEvidence, fileRow: drawFileRow, hasEvidence } = await import("../../dist/evidence.js");
const { setProjects } = await import("../../dist/state.js");
// The page's nodes here are the stand-in DOM's, which the tests read as such.
/** @param {Parameters<typeof drawEvidence>} args @returns {any} */
const evidenceElement = (...args) => drawEvidence(...args);
/** @param {Parameters<typeof drawFileRow>} args @returns {any} */
const fileRow = (...args) => drawFileRow(...args);

/** @typedef {import("../../dist/types.js").Check} Check */
/** @typedef {import("../../dist/types.js").CheckStatus} CheckStatus */
// A file and a check as the core sends them, less the fields the line never reads.
const file = (path, added, removed, extra = {}) => /** @type {import("../../dist/types.js").TurnFile} */ ({ root: "/r", path, from: null, added, removed, ...extra });
/** @param {CheckStatus} status @returns {Check["runs"][number]} */
const run = (status, call, exit_code = null, agent = null) => /** @type {Check["runs"][number]} */ ({ command: "cargo test", status, exit_code, call, agent });
/** @param {string} suite @param {CheckStatus} status @returns {Check} */
const check = (suite, status, retries = 0, runs = [run(status, `c-${suite}`, status === "failed" ? 101 : 0)], worktree = "/r", foreign = false) => ({ suite, worktree, foreign, status, retries, runs });
// The session a line is drawn for: its id and its project.
const at = (id, project = "/p") => ({ id, project });
const same = (a, b) => a.length === b.length && a.every((node, i) => node === b[i]);
const files = (list, merged = 0) => ({ files: list, merged });

test("the top level: files and each check's final result, singular and plural", () => {
  assert.equal(evidenceLine({ files: files([file("a", 1, 0)]), checks: [] }), "1 file");
  assert.equal(evidenceLine({ files: files([file("a", 1, 0), file("b", 2, 2), file("c", 0, 4)]), checks: [] }), "3 files");
  assert.equal(evidenceLine({ files: null, checks: [check("cargo test", "passed")] }), "1 check passed");
  assert.equal(
    evidenceLine({ files: files([file("a", 1, 0), file("b", 1, 1), file("c", 1, 1)]), checks: [check("cargo test", "passed"), check("npm run check", "passed")] }),
    "3 files · 2 checks passed",
  );
});

test("a failed check is named in words once they are known, and by its suite until then", () => {
  const checks = [check("cargo test", "failed"), check("npm run check", "passed")];
  const words = (c) => (c.suite === "cargo test" ? "Core tests failed: a wire drifts (+1 more)" : undefined);
  assert.equal(evidenceLine({ files: null, checks }, words), "1 check passed · ✗ Core tests failed: a wire drifts (+1 more)");
  assert.equal(evidenceLine({ files: null, checks }), "1 check passed · ✗ cargo test failed");
});

test("a failure is named only for a check whose last run failed; a retried pass is a pass; a check that ran is counted apart", () => {
  const failed = evidenceLine({ files: files([file("a", 1, 0)]), checks: [check("cargo test", "failed", 0), check("npm run check", "passed")] });
  assert.equal(failed, "1 file · 1 check passed · ✗ cargo test failed");
  const retried = evidenceLine({ files: null, checks: [check("cargo test", "passed", 1)] });
  assert.equal(retried, "1 check passed");
  assert.doesNotMatch(retried, /✗|failed/);
  assert.equal(evidenceLine({ files: null, checks: [check("cargo test", "ran"), check("go test", "ran")] }), "2 checks ran");
  assert.equal(evidenceLine({ files: null, checks: [check("a", "passed"), check("b", "ran")] }), "1 check passed · 1 check ran");
});

test("a suite in two worktrees is two checks in the count, and a check outside the session's own worktree names its worktree", () => {
  const other = (suite, status) => check(suite, status, 0, undefined, "/w/other", true);
  const checks = [check("cargo test", "failed"), other("cargo test", "passed")];
  assert.equal(evidenceLine({ files: null, checks }), "1 check passed · ✗ cargo test failed");
  assert.equal(evidenceLine({ files: null, checks: [other("cargo test", "failed")] }), "✗ cargo test in other failed");
  assert.deepEqual(evidenceRows({ files: null, checks }).map((r) => r.label), ["cargo test failed", "cargo test in other passed"]);
  assert.deepEqual(evidenceRows({ files: null, checks: [other("go test", "ran")] }).map((r) => r.label), ["go test in other ran"]);
});

test("a running check is not listed until it ends", () => {
  const running = check("cargo test", "running");
  assert.equal(evidenceLine({ files: null, checks: [running, check("go test", "passed")] }), "1 check passed");
  assert.deepEqual(evidenceRows({ files: null, checks: [running] }), []);
  assert.equal(hasEvidence({ files: null, checks: [running] }, { turn_trees: true }), false);
});

test("opened: each file with its line counts and its agent, each check with its status, and no external row", () => {
  const rows = evidenceRows({
    files: files([file("ui/story.ts", 12, 3), file("img.png", null, null), file("new.ts", 4, 0, { from: "old.ts" })]),
    checks: [check("cargo test", "passed", 1), check("npm run check", "passed"), check("go test", "ran"), check("cargo clippy", "failed", 2)],
  });
  assert.deepEqual(rows.map((r) => [r.kind, r.label]), [
    ["file", "ui/story.ts +12 −3"],
    ["file", "img.png"],
    ["file", "old.ts → new.ts +4 −0"],
    ["check", "cargo test passed after 1 retry"],
    ["check", "npm run check passed"],
    ["check", "go test ran"],
    ["check", "cargo clippy failed after 2 retries"],
  ]);
  assert.equal(rows.find((r) => r.label.startsWith("cargo clippy")).call, "c-cargo clippy");
  assert.equal(rows.find((r) => r.label === "go test ran").call, undefined);
  assert.equal(evidenceRows({ files: files([file("a", 1, 0)]), checks: [] }).some((r) => /** @type {string} */ (r.kind) === "external"), false);
  // A file's row names its agent when the core found one, and none otherwise.
  const named = evidenceRows({ files: files([file("a", 1, 0, { agent: "claude" }), file("b", 1, 0, { agent: null })]), checks: [] });
  assert.deepEqual(named.map((r) => r.agent ?? null), ["claude", null]);
});

test("a turn's checks, trimmed to the last run's call and worker, draw and read as full ones do, and one with no run is still listed (#1436)", () => {
  const full = [
    check("cargo test", "failed", 1, [run("failed", "c1", 101, "w1"), run("failed", "c2", 101, "w2")]),
    check("npm run check", "passed", 1, [run("failed", "c3", 1), run("passed", "c4", 0, "w1")]),
    check("go test", "failed", 0, [], "/w/other", true),
  ];
  // As the server sends them.
  /** @type {import("../../dist/types.js").TurnCheck[]} */
  const trimmed = [
    { ...full[0], runs: [{ call: "c2", agent: "w2" }] },
    { ...full[1], runs: [{ call: "c4", agent: "w1" }] },
    { ...full[2], runs: [] },
  ];
  for (const [name, checks] of Object.entries({ full, trimmed })) {
    assert.equal(evidenceLine({ files: null, checks }), "1 check passed · ✗ cargo test failed · ✗ go test in other failed", name);
    assert.deepEqual(evidenceRows({ files: null, checks }), [
      { kind: "check", label: "cargo test failed after 1 retry", call: "c2", agent: "w2" },
      { kind: "check", label: "npm run check passed after 1 retry", agent: "w1" },
      { kind: "check", label: "go test in other failed" },
    ], name);
    const calls = [];
    tauri(calls, () => null);
    evidenceElement(at(`trim-${name}`), 0, { ended_at: null, files: null, checks }, { only: "all" });
    assert.deepEqual(calls, [["check_output", { session: `trim-${name}`, agent: "w2", call: "c2" }]], name);
  }
});

test("no line for an agy session, or a turn with no files and no checks", () => {
  const turn = { files: files([file("a", 1, 0)]), checks: [check("cargo test", "passed")] };
  assert.equal(hasEvidence(turn, { turn_trees: true }), true);
  assert.equal(hasEvidence(turn, { turn_trees: false }), false);
  assert.equal(hasEvidence({ files: null, checks: [] }, { turn_trees: true }), false);
  assert.equal(hasEvidence({ files: files([]), checks: [] }, { turn_trees: true }), false);
});

test("opening the line, then a failed check's output, changes only those nodes, and the open line outlasts a refresh", async () => {
  tauri([], () => ({ exit_code: 101, tail: "error[E0308]: mismatched types" }));
  const turn = { ended_at: null, files: files([file("a.rs", 3, 1)]), checks: [check("cargo test", "failed")] };
  const make = () => evidenceElement(at("s1"), 4, turn, { only: "all" });

  const rail = new El("ul");
  const sibling = new El("p", {}, ["Headline"]);
  const line = make();
  rail.append(sibling, line);
  const before = [...rail.childNodes];
  const inner = [...line.childNodes];
  assert.match(line.text, /1 file · ✗ cargo test failed/);
  assert.equal(line.find("button")[0].getAttribute("aria-expanded"), "false");
  assert.ok(line.find("ul")[0].hasAttribute("hidden"));

  line.find("button")[0].listeners.click();
  assert.equal(line.find("button")[0].getAttribute("aria-expanded"), "true");
  assert.ok(!line.find("ul")[0].hasAttribute("hidden"));
  assert.ok(same(rail.childNodes, before));
  assert.ok(same(line.childNodes, inner));

  const failedRow = line.find("li").find((li) => /cargo test/.test(li.text));
  const rowChildren = [...failedRow.childNodes];
  failedRow.find("button")[0].listeners.click();
  await new Promise((resolve) => setTimeout(resolve));
  assert.match(failedRow.text, /exit code 101/);
  assert.match(failedRow.text, /mismatched types/);
  assert.ok(same(rail.childNodes, before));
  assert.equal(failedRow.childNodes[0], rowChildren[0]);

  // A refresh of the studio's state draws the line again: it is still open, and so is the output.
  const again = make();
  assert.ok(!again.find("ul")[0].hasAttribute("hidden"));
  assert.match(again.text, /mismatched types/);
  // Another turn's line is not.
  assert.ok(evidenceElement(at("s1"), 3, turn, { only: "all" }).find("ul")[0].hasAttribute("hidden"));
});

test("while running, only a check whose last run failed shows", () => {
  const turn = { ended_at: null, files: files([file("a", 1, 0)]), checks: [check("cargo test", "passed"), check("cargo clippy", "failed")] };
  const el = evidenceElement(at("s1"), 9, turn, { only: "failed" });
  assert.match(el.text, /✗ cargo clippy failed/);
  assert.doesNotMatch(el.text, /file|cargo test/);
  assert.equal(evidenceElement(at("s1"), 9, { ended_at: null, files: null, checks: [check("cargo test", "passed")] }, { only: "failed" }), null);
});

test("a file row opens its hunk in place and stays open across a refresh", async () => {
  const calls = [];
  const hunk = { text: "@@ -1 +1,2 @@\n a\n+b\n", left_out: 12, binary: false, first_line: 2 };
  tauri(calls, (command) => (command === "turn_file_hunk" ? hunk : null));
  const turn = {
    ended_at: null,
    files: files([file("a.rs", 1, 0), file("new.rs", 1, 1, { from: "old.rs" }), file("img.png", null, null)]),
    checks: [check("cargo test", "failed")],
  };
  const make = () => evidenceElement(at("s2"), 7, turn, { only: "all" });
  const rail = new El("ul");
  // The failed check's words are read as the line is drawn (#345); this test follows the hunk's calls.
  const reads = () => calls.splice(0).filter(([command]) => command !== "check_output" && command !== "failed_check_name").forEach((c) => calls.push(c));
  const line = make();
  rail.append(new El("p"), line);
  line.find("button")[0].listeners.click();
  const before = [...rail.childNodes];
  const inner = [...line.childNodes];
  const items = [...line.find("li")];
  const row = items.find((li) => /a\.rs/.test(li.text));
  const state = items.map((li) => li.find("pre").map((p) => p.hasAttribute("hidden")));
  assert.ok(row.find("pre")[0].hasAttribute("hidden"));

  row.find("button")[0].listeners.click();
  await new Promise((resolve) => setTimeout(resolve));
  reads();
  // The hunk is read, and no self-test is told of it (#348).
  assert.deepEqual(calls[0], ["turn_file_hunk", { session: "s2", turn: 7, root: "/r", path: "a.rs", from: null }]);
  assert.match(row.find("pre")[0].text, /\+b/);
  assert.doesNotMatch(row.find("pre")[0].text, /more lines/);
  // "12 more lines" opens the turn's whole diff (#131).
  const more = row.find("button").find((b) => /12 more lines/.test(b.text));
  more.listeners.click();
  assert.deepEqual(diffOpens.at(-1), ["s2", 7]);
  assert.ok(!row.find("pre")[0].hasAttribute("hidden"));
  // Every other node is the same object, and every other row keeps its state.
  assert.ok(same(rail.childNodes, before));
  assert.ok(same(line.childNodes, inner));
  assert.ok(!line.find("ul")[0].hasAttribute("hidden"));
  items.forEach((li, i) => li !== row && assert.deepEqual(li.find("pre").map((p) => p.hasAttribute("hidden")), state[i]));

  // A refresh draws it open again, with the hunk kept.
  const again = make();
  const reopened = again.find("li").find((li) => /a\.rs/.test(li.text));
  assert.ok(!reopened.find("pre")[0].hasAttribute("hidden"));
  assert.match(reopened.find("pre")[0].text, /\+b/);
  assert.ok(again.find("li").find((li) => /new\.rs/.test(li.text)).find("pre")[0].hasAttribute("hidden"));
  assert.match(again.find("li").find((li) => /old\.rs → new\.rs/.test(li.text)).text, /old\.rs → new\.rs/);
});

test("a binary file's hunk says so and a hunk that cannot be read says that", async () => {
  let answer = { text: "", left_out: 0, binary: true, first_line: 1 };
  tauri([], () => answer);
  const turn = { ended_at: null, files: files([file("img.png", null, null), file("gone.rs", 1, 0)]), checks: [] };
  const line = evidenceElement(at("s3"), 1, turn, { only: "all" });
  line.find("button")[0].listeners.click();
  const [img, gone] = line.find("li");
  img.find("button")[0].listeners.click();
  await new Promise((resolve) => setTimeout(resolve));
  assert.match(img.find("pre")[0].text, /Binary file/);
  answer = null;
  gone.find("button")[0].listeners.click();
  await new Promise((resolve) => setTimeout(resolve));
  assert.match(gone.find("pre")[0].text, /could not be read/);
});

test("the opened line offers the full diff only when the turn has files", () => {
  const line = evidenceElement(at("s9"), 1, { ended_at: null, files: files([file("a.rs", 1, 0)]), checks: [] }, { only: "all" });
  const open = line.find("button").find((b) => b.text === "Open full diff");
  open.listeners.click();
  assert.deepEqual(diffOpens.at(-1), ["s9", 1]);
  assert.equal(evidenceElement(at("s9"), 2, { ended_at: null, files: null, checks: [check("cargo test", "passed")] }, { only: "all" }).find("button").some((b) => b.text === "Open full diff"), false);
});

test("an open turn's hunk is read again at each opening and once the turn ended, and an ended turn's is kept", async () => {
  let reads = 0;
  tauri([], (command) => (command === "turn_file_hunk" ? { text: `read ${++reads}`, left_out: 0, binary: false, first_line: 1 } : null));
  const row = { kind: /** @type {const} */ ("file"), label: "k.rs", file: file("k.rs", 1, 0) };
  const settle = () => new Promise((resolve) => setTimeout(resolve));
  const toggle = (item) => {
    item.find("button")[0].listeners.click();
    return settle();
  };
  // While the turn is open: open, close, open again reads twice.
  const open = fileRow(at("s3"), 1, row, "", false);
  await toggle(open);
  await toggle(open);
  await toggle(open);
  assert.equal(reads, 2);
  // The turn ended: its row, drawn again with the file still open, reads the hunk again; then it is kept.
  const ended = fileRow(at("s3"), 1, row, "", true);
  await settle();
  assert.equal(reads, 3);
  assert.match(ended.find("pre")[0].text, /read 3/);
  await toggle(ended);
  await toggle(ended);
  assert.equal(reads, 3);
  fileRow(at("s3"), 1, row, "", true);
  await settle();
  assert.equal(reads, 3);
});

test("a redraw of an open turn's open hunk reads it again when the file's counts changed, and not when they did not", async () => {
  let reads = 0;
  tauri([], (command) => (command === "turn_file_hunk" ? { text: `read ${++reads}`, left_out: 0, binary: false, first_line: 1 } : null));
  const settle = () => new Promise((resolve) => setTimeout(resolve));
  const draw = (added) => fileRow(at("s4"), 1, { kind: "file", label: "m.rs", file: file("m.rs", added, 0) }, "", false);
  const first = draw(1);
  first.find("button")[0].listeners.click();
  await settle();
  assert.equal(reads, 1);
  const same = draw(1);
  await settle();
  assert.equal(reads, 1);
  assert.match(same.find("pre")[0].text, /read 1/);
  const grown = draw(2);
  await settle();
  assert.equal(reads, 2);
  assert.match(grown.find("pre")[0].text, /read 2/);
});

test("a file row's Open in editor sends the project, its root and its first changed line once known, and shows only for a saved project; the row's press still toggles the hunk", async () => {
  const calls = [];
  setProjects([{ path: "/repo", gone: false, temporary: false }]);
  const hunk = { text: "@@ -9 +9,2 @@\n a\n+b\n", left_out: 0, binary: false, first_line: 10 };
  tauri(calls, (command) => (command === "turn_file_hunk" ? hunk : command === "open_in_editor" ? "worktree" : null));
  const settle = () => new Promise((resolve) => setTimeout(resolve));
  const row = fileRow(at("s6", "/repo"), 2, { kind: "file", label: "w.rs", file: file("w.rs", 1, 0, { root: "/repo-wt" }) }, "", true);
  const link = row.find("button").find((b) => b.classList.contains("editor-link"));
  assert.ok(link, "the row has its own Open in editor");
  assert.match(link.text, /Open in editor/);
  const hidden = () => row.find("pre")[0].hasAttribute("hidden");
  link.listeners.click();
  assert.deepEqual(calls.at(-1), ["open_in_editor", { project: "/repo", root: "/repo-wt", path: "w.rs", line: null }]);
  assert.ok(hidden(), "the link leaves the hunk shut");
  // The row's press opens its hunk, whose first changed line the link then sends.
  row.find("button")[0].listeners.click();
  await settle();
  assert.ok(!hidden());
  link.listeners.click();
  assert.deepEqual(calls.at(-1), ["open_in_editor", { project: "/repo", root: "/repo-wt", path: "w.rs", line: 10 }]);
  assert.ok(!hidden(), "the link leaves the hunk open");
  row.find("button")[0].listeners.click();
  assert.ok(hidden());
  // The server opens files only of a saved project, so a session of another has no link.
  const unsaved = fileRow(at("s7", "/elsewhere"), 2, { kind: "file", label: "w.rs", file: file("w.rs", 1, 0) }, "", true);
  assert.equal(unsaved.find("button").filter((b) => b.classList.contains("editor-link")).length, 0, "no link for a project that isn't saved");
  setProjects([]);
});

test("merged files are counted apart: the line's file count leaves them out, and the rows show \"+2 merged\"", () => {
  const facts = { files: files([file("a", 1, 0)], 2), checks: [check("cargo test", "passed")] };
  assert.equal(evidenceLine(facts), "1 file · +2 merged · 1 check passed");
  assert.equal(evidenceLine({ files: files([], 3), checks: [] }), "+3 merged");
  assert.equal(evidenceLine({ files: files([file("a", 1, 0)], 0), checks: [] }), "1 file");
  const rows = evidenceRows(facts);
  assert.deepEqual(rows.map((r) => [r.kind, r.label]), [["file", "a +1 −0"], ["merged", "+2 merged"], ["check", "cargo test passed"]]);
  assert.equal(hasEvidence({ files: files([], 2), checks: [] }, { turn_trees: true }), true);
});

test("the opened line draws the merged row as plain text, without a hunk", () => {
  const node = evidenceElement(at("s"), 0, { ended_at: 1, files: files([file("a", 1, 0)], 2), checks: [] }, { only: "all" });
  const items = [];
  const walk = (n) => (n.className === "evidence-merged" ? items.push(n) : (n.children ?? []).forEach(walk));
  walk(node);
  assert.equal(items.length, 1);
  assert.match(JSON.stringify(items[0]), /\+2 merged/);
});

test("a check whose last run is a worker's shows that worker, as a file row does, and a failed one keeps its call", () => {
  const byWorker = (status, agent) => check("cargo test", status, 0, [{ ...run(status, "w-call", status === "failed" ? 101 : 0), agent }]);
  const passed = evidenceRows({ files: null, checks: [byWorker("passed", "w1"), check("cargo clippy", "passed")] });
  assert.deepEqual(passed.map((r) => r.agent ?? null), ["w1", null]);
  assert.equal(passed[0].call, undefined);
  const failed = evidenceRows({ files: null, checks: [byWorker("failed", "w1")] });
  assert.deepEqual([failed[0].call, failed[0].agent], ["w-call", "w1"]);

  const agents = (checks) => evidenceElement(at("s5"), 2, { ended_at: null, files: null, checks }, { only: "all" }).find("span").filter((s) => s.className === "evidence-agent");
  assert.deepEqual(agents([byWorker("passed", "w1")]).map((s) => s.text), ["w1"]);
  assert.deepEqual(agents([byWorker("failed", "w1")]).map((s) => s.text), ["w1"]);
  assert.deepEqual(agents([check("cargo test", "passed")]), []);
});

test("a failed check's output and a file's hunk scroll on their own, so each takes focus with a name (#462)", () => {
  tauri([], () => null);
  const line = evidenceElement(at("s9"), 1, { ended_at: null, files: files([file("a.rs", 1, 0)]), checks: [check("cargo test", "failed")] }, { only: "all" });
  const pres = line.find("pre");
  assert.deepEqual(pres.map((pre) => pre.className).sort(), ["evidence-hunk", "evidence-output"]);
  for (const pre of pres) assert.equal(pre.getAttribute("tabindex"), "0", pre.className);
  assert.match(pres.find((pre) => pre.className === "evidence-hunk").getAttribute("aria-label") ?? "", /a\.rs/);
  assert.match(pres.find((pre) => pre.className === "evidence-output").getAttribute("aria-label") ?? "", /cargo test|Core tests/);
});

// Spec #661: the rail patches a redrawn line onto the one in the page, which keeps the row's nodes and drops the redraw's. A read that
// failed is not read again by a redraw, which would land in the dropped nodes; opening the row again reads it, into the row in the page.
const { patch } = await import("../../dist/dom.js");
/** @param {() => any} make @param {(line: any) => any} rowOf @param {string} command @param {RegExp} read */
const failedThenRead = async (make, rowOf, command, read, answer) => {
  let fail = true;
  tauri([], (asked) => {
    if (asked !== command) return null;
    if (fail) throw new Error("gone");
    return answer;
  });
  const rail = new El("ul");
  patch(rail, [make()]);
  const line = rail.childNodes[0];
  line.find("button")[0].listeners.click();
  const row = rowOf(line);
  row.find("button")[0].listeners.click();
  await new Promise((resolve) => setTimeout(resolve));
  const pre = row.find("pre")[0];
  assert.match(pre.text, /could not be read: gone/);
  fail = false;
  patch(rail, [make()]);
  await new Promise((resolve) => setTimeout(resolve));
  assert.equal(rail.childNodes[0], line, "the redraw keeps the line");
  assert.match(pre.text, /could not be read: gone/, "the row in the page still says why, not \"Reading\"");
  // Opening the row again reads it again, into the row in the page.
  row.find("button")[0].listeners.click();
  row.find("button")[0].listeners.click();
  await new Promise((resolve) => setTimeout(resolve));
  assert.match(pre.text, read);
};

test("a failed check's output that could not be read says so across a redraw, and opening it again reads it into the row shown", async () => {
  const turn = { ended_at: 1, files: null, checks: [check("cargo nextest", "failed", 0, [run("failed", "c-redraw", 101)])] };
  const rowOf = (line) => line.find("li").find((li) => li.getAttribute("data-key")?.startsWith("check-row"));
  await failedThenRead(() => evidenceElement(at("s9"), 2, turn, { only: "all" }), rowOf, "check_output", /mismatched types/, { exit_code: 101, tail: "mismatched types" });
});

test("a file's hunk that could not be read says so across a redraw, and opening it again reads it into the row shown", async () => {
  const turn = { ended_at: 1, files: files([file("redraw.rs", 2, 1)]), checks: [] };
  const rowOf = (line) => line.find("li").find((li) => li.getAttribute("data-key")?.startsWith("file-row"));
  await failedThenRead(() => evidenceElement(at("s9"), 3, turn, { only: "all" }), rowOf, "turn_file_hunk", /\+fixed/, { text: "+fixed", left_out: 0, binary: false, first_line: 1 });
});
