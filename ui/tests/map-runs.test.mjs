// The Map view's background runs (spec #378, ticket #390), run on the `tsc` output: the queue, a running run, Cancel, the pause's
// one indicator and the prompt a failed run copies.
import { test } from "node:test";
import assert from "node:assert/strict";
import { El, fakeDocument } from "./dom.mjs";

globalThis.document = fakeDocument({ body: new El("body") });
const { paintRuns, runRows, runsNodes: drawnRuns } = await import("../../dist/map-runs.js");
const { hintOf } = await import("../../dist/dom.js");
// The runs' nodes, which here are the stand-in DOM's, whose fields the tests read.
/** @type {(...args: Parameters<typeof drawnRuns>) => any[]} */
const runsNodes = (...args) => drawnRuns(...args);

/** @returns {import("../../dist/types.js").RunView} */
const run = (id, state, extra = {}) => ({ id, kind: "back-law", state, at: Date.UTC(2026, 10, 23, 12, 0), outcome: null, line: null, denials: [], prompt: null, ...extra });
const ended = (id, outcome, line, extra = {}) => run(id, "ended", { outcome, line, prompt: outcome === "done" ? null : "Write a test that backs the law.", ...extra });
// `confirm` answers a confirm dialog with `yes`, and notes what it asked.
/**
 * @param {any[]} calls
 * @param {(prompt: string) => Promise<"copied" | "manual">} [copy]
 * @returns {import("../../dist/map-runs.js").RunActs}
 */
const acts = (calls, copy = async () => "copied", yes = true) => ({
  cancel: (id) => calls.push(["cancel", id]),
  confirm: (ask) => {
    calls.push(["confirm", ask]);
    return Promise.resolve(yes);
  },
  resume: () => calls.push(["resume"]),
  copy: (prompt) => {
    calls.push(["copy", prompt]);
    return copy(prompt);
  },
});
// The buttons of a node, by their words.
const button = (node, words) => node.find("button").find((each) => each.text === words);

test("the queue shows in order: the running run first as it was asked for, then the ones that wait", () => {
  const rows = runRows({ paused: null, runs: [run("a", "running"), run("b", "queued"), run("c", "queued", { kind: "micro-world" }), run("d", "queued", { kind: "first-map" }), run("e", "queued", { kind: "law-draft" })] });
  assert.deepEqual(rows.map((row) => [row.id, row.title, row.action]), [["a", "Back a law", "Cancel"], ["b", "Back a law", "Cancel"], ["c", "Micro-world", "Cancel"], ["d", "First map", "Cancel"], ["e", "Law draft", "Cancel"]]);
  assert.match(rows[0].note, /^Running since \d\d:\d\d$/);
  assert.equal(rows[1].note, "Queued, next");
  assert.equal(rows[2].note, "Queued");
  assert.deepEqual(runRows({ paused: null, runs: [] }), []);
  assert.deepEqual(runRows(undefined), [], "a payload from before runs has none");
});

test("a run on a Claude Code the sandbox gate has not passed on shows its warning under its note, queued, running and ended, across redraws (#774)", () => {
  const warning = "The sandbox gate has not run on Claude Code 2.1.399 (last passed on 2.1.326).";
  const box = new El("section");
  // The warning's node under each row, by run: its class and text, and whether it follows the note.
  const warnings = () =>
    box.childNodes.filter((node) => node.dataset?.run).map((row) => {
      const shown = row.find("p").filter((p) => p.className === "run-warning");
      const after = shown.length === 1 && row.childNodes.indexOf(shown[0]) === row.childNodes.findIndex((node) => node.className === "run-note") + 1;
      return [row.dataset.run, row.dataset.state, shown.map((p) => p.text), after];
    });
  const states = [
    [run("a", "queued", { warning }), run("b", "queued")],
    [run("a", "running", { warning }), run("b", "queued")],
    [ended("a", "done", "Finished", { warning }), run("b", "running", { warning: null })],
  ];
  for (const runs of states) {
    paintRuns(box, { paused: null, runs }, acts([]));
    const [a, b] = runs;
    assert.deepEqual(warnings(), [["a", a.state, [warning], true], ["b", b.state, [], false]], `${a.state}, then drawn again`);
    paintRuns(box, { paused: null, runs }, acts([]));
    assert.deepEqual(warnings(), [["a", a.state, [warning], true], ["b", b.state, [], false]], `${a.state}, after a redraw`);
  }
  assert.equal(runRows({ paused: null, runs: [run("c", "queued")] })[0].warning, null, "a payload from before #774 has no warning");
});

test("with no run and no pause nothing is drawn", () => {
  assert.deepEqual(runsNodes({ paused: null, runs: [] }, acts([])), []);
  assert.deepEqual(runsNodes(undefined, acts([])), []);
});

test("Cancel on a queued run asks the server at once; on a running run it asks first, naming the worktree and its changes", async () => {
  const calls = [];
  const nodes = runsNodes({ paused: null, runs: [run("a", "running"), run("b", "queued")] }, acts(calls));
  assert.match(nodes[0].text, /Background runs/);
  const rows = nodes.filter((node) => node.dataset.run);
  assert.deepEqual(rows.map((row) => [row.dataset.run, row.dataset.state]), [["a", "running"], ["b", "queued"]]);
  button(rows[1], "Cancel").listeners.click();
  assert.deepEqual(calls, [["cancel", "b"]], "a queued run leaves at once");
  await button(rows[0], "Cancel").listeners.click();
  // `deepEqual` above narrowed `calls` to its expected strings; the confirm call carries the ask itself.
  const [asked, ask] = /** @type {any[]} */ (calls[1] ?? []);
  assert.equal(asked, "confirm", "a running run asks before it is cancelled");
  assert.equal(ask.verb, "Cancel run", "the confirm button repeats the verb");
  assert.match(ask.lost, /worktree/);
  assert.match(ask.lost, /changes/);
  assert.deepEqual(calls[2], ["cancel", "a"], "confirmed, it asks the server");
  assert.equal(button(rows[0], "Copy prompt"), undefined, "a run that has not failed has no prompt to copy");
});

test("Cancel on a running run, declined, sends nothing and can be pressed again", async () => {
  const calls = [];
  const rows = runsNodes({ paused: null, runs: [run("a", "running")] }, acts(calls, undefined, false)).filter((node) => node.dataset.run);
  const cancel = button(rows[0], "Cancel");
  await cancel.listeners.click();
  assert.deepEqual(calls.map(([kind]) => kind), ["confirm"]);
  assert.notEqual(cancel.disabled, true);
});

test("an ended run says how it ended, and denials in a finished run are listed, never shown as a clean success", () => {
  const denied = ended("d", "denied", "Finished, but 2 tool calls were denied", { denials: ["Bash: git push origin HEAD", "Write: /etc/hosts"] });
  const rows = runRows({ paused: null, runs: [ended("ok", "done", "Finished"), denied] });
  assert.deepEqual(rows.map((row) => [row.note, row.action, row.prompt === null]), [["Finished", "Dismiss", true], ["Finished, but 2 tool calls were denied", "Dismiss", false]]);
  const calls = [];
  const nodes = runsNodes({ paused: null, runs: [denied] }, acts(calls)).filter((node) => node.dataset.run);
  assert.match(nodes[0].text, /Bash: git push origin HEAD/);
  assert.match(nodes[0].text, /Write: \/etc\/hosts/);
  button(nodes[0], "Dismiss").listeners.click();
  assert.deepEqual(calls, [["cancel", "d"]], "dismissing an ended run removes it");
});

test("a failed run copies its prompt, and says so", async () => {
  const calls = [];
  const failed = ended("f", "failed", "Failed: the build broke");
  const [row] = runsNodes({ paused: null, runs: [failed] }, acts(calls)).filter((node) => node.dataset.run);
  await button(row, "Copy prompt").listeners.click();
  assert.deepEqual(calls, [["copy", "Write a test that backs the law."]]);
  assert.match(row.text, /Prompt copied, paste it into your agent/);
  assert.equal(row.find("textarea").length, 0);
});

test("when the clipboard refuses, the prompt shows in a box to copy by hand", async () => {
  const failed = ended("f", "timed-out", "Stopped at its limit of 30 minutes");
  const [row] = runsNodes({ paused: null, runs: [failed] }, acts([], async () => "manual")).filter((node) => node.dataset.run);
  await button(row, "Copy prompt").listeners.click();
  assert.match(row.text, /Copy this prompt and paste it into your agent/);
  assert.equal(row.find("textarea")[0].value, "Write a test that backs the law.");
});

test("a pause shows one indicator with Resume, whatever the runs", () => {
  const paused = "Claude is not logged in: run `claude` in a terminal and log in with /login";
  for (const { queued, label } of [{ queued: 3, label: "Resume 3 queued runs" }, { queued: 1, label: "Resume 1 queued run" }, { queued: 0, label: "Resume" }]) {
    const calls = [];
    const runs = queued ? [ended("f", "not-logged-in", paused), run("b", "queued")] : [];
    const nodes = runsNodes({ paused, queued, runs }, acts(calls));
    const indicators = nodes.filter((node) => node.className.includes("runs-paused"));
    assert.equal(indicators.length, 1);
    assert.match(indicators[0].text, /Background runs are paused/);
    assert.match(indicators[0].text, /Claude is not logged in/);
    const resume = button(indicators[0], label);
    assert.ok(resume, label);
    resume.listeners.click();
    assert.deepEqual(calls, [["resume"]]);
  }
  assert.equal(runRows({ paused, runs: [run("b", "queued")] })[0].note, "Queued, paused");
});

test("the note of a copied prompt is drawn again with its row, so a redraw of the map keeps it", () => {
  const failed = ended("f", "failed", "Failed: the build broke");
  const note = { id: "f", line: "Copy this prompt and paste it into your agent", manual: "Write a test that backs the law." };
  const rows = runsNodes({ paused: null, runs: [failed, ended("g", "failed", "Failed")] }, acts([]), note).filter((node) => node.dataset.run);
  assert.match(rows[0].text, /Copy this prompt and paste it into your agent/);
  assert.equal(rows[0].find("textarea")[0].value, "Write a test that backs the law.");
  assert.equal(rows[1].find("textarea").length, 0, "only the run it was copied for");
});

test("a copy tells who keeps the note which run it was for", async () => {
  const noted = [];
  const failed = ended("f", "failed", "Failed: the build broke");
  const [row] = runsNodes({ paused: null, runs: [failed] }, { ...acts([]), noted: (note) => noted.push(note) }).filter((node) => node.dataset.run);
  await button(row, "Copy prompt").listeners.click();
  assert.deepEqual(noted, [{ id: "f", line: "Prompt copied, paste it into your agent", manual: null }]);
});

test("a second click while the copy is on its way adds no second note, and the prompt can be copied again later", async () => {
  let release;
  const slow = () => new Promise((done) => (release = () => done("copied")));
  const failed = ended("f", "failed", "Failed: the build broke");
  const [row] = runsNodes({ paused: null, runs: [failed] }, acts([], slow)).filter((node) => node.dataset.run);
  const copy = button(row, "Copy prompt");
  const first = copy.listeners.click();
  assert.equal(copy.disabled, true, "the button waits for the copy");
  release();
  await first;
  assert.equal(copy.disabled, false);
  const again = copy.listeners.click();
  release();
  await again;
  assert.equal(row.find("p").filter((p) => p.text.includes("Prompt copied")).length, 1, "the new note replaces the old one");
  // A redraw with the note kept leaves the button usable.
  const [redrawn] = runsNodes({ paused: null, runs: [failed] }, acts([]), { id: "f", line: "Prompt copied, paste it into your agent", manual: null }).filter((node) => node.dataset.run);
  assert.notEqual(button(redrawn, "Copy prompt").disabled, true);
});

test("Cancel waits for the server's answer, so a second click asks nothing twice", async () => {
  const calls = [];
  let answer;
  const act = { ...acts(calls), cancel: (id) => {
      calls.push(["cancel", id]);
      return new Promise((done) => {
        answer = done;
      });
    },
  };
  const [row] = runsNodes({ paused: null, runs: [run("a", "queued")] }, act).filter((node) => node.dataset.run);
  const cancel = button(row, "Cancel");
  const clicked = cancel.listeners.click();
  assert.equal(cancel.disabled, true);
  answer();
  await clicked;
  assert.equal(cancel.disabled, false, "a refused Cancel can be tried again");
  assert.deepEqual(calls, [["cancel", "a"]]);
});

// The status regions under `node`, itself among them.
const all = (node) => [node, ...node.childNodes.filter((child) => child instanceof El).flatMap(all)];
const statuses = (node) => all(node).filter((each) => each.getAttribute("role") === "status");
const later = () => new Promise((done) => setTimeout(done, 150));

test("the runs area says the pause in one status region, drawn empty before its words and kept across redraws (#465)", async () => {
  const box = new El("section");
  const paused = "Claude is not logged in";
  paintRuns(box, { paused: null, runs: [run("a", "running")] }, acts([]));
  const [live] = statuses(box);
  assert.ok(live, "the runs area has a status region");
  assert.equal(live.text, "", "the region is drawn empty, so the pause is a change a screen reader hears");
  paintRuns(box, { paused, runs: [run("a", "running")] }, acts([]));
  assert.deepEqual(statuses(box), [live], "the same region, and the indicator itself is not live");
  assert.equal(live.text, "Background runs are paused. Claude is not logged in.");
  paintRuns(box, { paused, runs: [run("a", "running")] }, acts([]));
  assert.deepEqual(statuses(box), [live], "a redraw keeps the region");
  assert.equal(live.text, "Background runs are paused. Claude is not logged in.");
  // With nothing to show the area is empty, so the side area can hide; the region comes back empty with the next pause, then says it.
  paintRuns(box, { paused: null, runs: [] }, acts([]));
  assert.deepEqual(box.childNodes, []);
  paintRuns(box, { paused, runs: [] }, acts([]));
  assert.deepEqual(statuses(box), [live]);
  assert.equal(live.text, "", "back in the area, the region is empty first");
  await later();
  assert.equal(live.text, "Background runs are paused. Claude is not logged in.");
});

test("a copy says its line in the page's one action region, which a redraw of the runs leaves as it is (#465)", async () => {
  const box = new El("section");
  const failed = ended("f", "failed", "Failed: the build broke");
  let note = null;
  const act = { ...acts([]), noted: (made) => (note = made) };
  paintRuns(box, { paused: null, runs: [failed] }, act);
  const copy = () => button(box.childNodes.find((node) => node.dataset?.run === "f"), "Copy prompt").listeners.click();
  await copy();
  const [live] = statuses(document.body);
  assert.ok(live, "the page has an action region");
  assert.equal(live.text, "", "the region is empty before the words");
  await later();
  assert.equal(live.text, "Prompt copied, paste it into your agent");
  paintRuns(box, { paused: null, runs: [failed] }, act, note);
  assert.match(box.text, /Prompt copied/, "the redrawn row shows the note");
  assert.deepEqual(statuses(box).map((each) => each.text), [""], "the note's line is not live; only the area's region, empty");
  assert.deepEqual(statuses(document.body), [live], "the redraw left the action region alone");
  assert.equal(live.text, "Prompt copied, paste it into your agent");
  // The same words again are heard again: the region empties first.
  await copy();
  assert.equal(live.text, "");
  await later();
  assert.equal(live.text, "Prompt copied, paste it into your agent");
});

test("a second click within the delay drops the first click's words, so only the last are said (#465's review)", async () => {
  const { sayAction } = await import("../../dist/dom.js");
  sayAction("first");
  const [live] = statuses(document.body);
  await new Promise((done) => setTimeout(done, 60));
  sayAction("second");
  await new Promise((done) => setTimeout(done, 70));
  assert.equal(live.text, "", "the first click's words never land after the second click emptied the region");
  await later();
  assert.equal(live.text, "second");
});

// The words a hover holds: the hint a node names.
const hoverOf = (node) => hintOf(node)?.textContent;
const figure = (words, measured = "2026-12-01") => ({ text: words, measured });
const costNodes = (node) => all(node).filter((each) => /\brun-cost\b/.test(each.className ?? ""));

test("each ended row shows its actual cost, a run with none shows nothing, and the hover says where the figure comes from (#1056)", () => {
  const nodes = runsNodes({ paused: null, runs: [ended("a", "done", "Done", { cost: figure("about 2% of the 5-hour window, under 1% of the week") }), ended("b", "failed", "Failed"), ended("c", "failed", "Failed", { cost: null }), run("d", "running")] }, acts([]));
  const rows = nodes.filter((node) => node.dataset?.run);
  assert.deepEqual(rows.map((row) => costNodes(row).map((cost) => cost.text)), [["Took about 2% of the 5-hour window, under 1% of the week"], [], [], []]);
  assert.equal(hoverOf(costNodes(rows[0])[0]), "API price of the run, turned into your plan's share by a factor measured on 2026-12-01; Anthropic does not publish plan sizes.");
  // The hover opens on focus too: the line is in the Tab order, and its hint is its description.
  assert.equal(costNodes(rows[0])[0].getAttribute("tabindex"), "0");
  assert.equal(costNodes(rows[0])[0].getAttribute("aria-describedby"), hintOf(costNodes(rows[0])[0])?.getAttribute("id"));
  const dollars = runsNodes({ paused: null, runs: [ended("e", "done", "Done", { cost: { text: "$0.41 API price", measured: null } })] }, acts([])).find((node) => node.dataset?.run);
  assert.equal(costNodes(dollars)[0].text, "Took $0.41 API price");
  assert.equal(hoverOf(costNodes(dollars)[0]), "The run's API price, as the claude CLI recorded it.");
});

test("the 7-day total is a quiet hint in the head, follows the total, and never holds the area open with no run (#1056)", () => {
  const box = new El("section");
  const totals = () => all(box).filter((each) => /\bruns-total\b/.test(each.className ?? ""));
  paintRuns(box, { paused: null, runs: [], total: figure("about 4% of the week") }, acts([]));
  assert.deepEqual(box.childNodes, [], "a total with no run and no pause draws nothing, so the area leaves");
  paintRuns(box, { paused: null, runs: [run("a", "running")], total: figure("about 4% of the week") }, acts([]));
  assert.deepEqual(totals().map((node) => node.text), ["7-day cost"], "the figure is not on the area itself");
  assert.equal(hoverOf(totals()[0]), "Last 7 days, all projects: about 4% of the week. API price of the run, turned into your plan's share by a factor measured on 2026-12-01; Anthropic does not publish plan sizes.");
  assert.equal(totals()[0].getAttribute("tabindex"), "0", "the hover opens on focus too");
  paintRuns(box, { paused: null, runs: [run("a", "running")], total: figure("about 5% of the week") }, acts([]));
  assert.match(hoverOf(totals()[0]), /about 5% of the week/, "the new total");
  paintRuns(box, { paused: null, runs: [run("a", "running")], total: null }, acts([]));
  assert.deepEqual(totals(), [], "a total of nothing draws no hint");
});

test("the area's × hands over every row shown, and the area stays shut until a run it did not show arrives, or a pause", () => {
  const box = new El("section");
  let shown = null;
  const act = { ...acts([]), close: (rows) => (shown = rows.map((row) => `${row.id} ${row.state}`)) };
  const runs = [ended("a", "done", "Done"), run("b", "running")];
  paintRuns(box, { paused: null, runs }, act);
  all(box).find((each) => each.getAttribute?.("aria-label") === "Close").click();
  assert.deepEqual(shown, ["a ended", "b running"]);
  const closed = new Set(["a", "b"]);
  paintRuns(box, { paused: null, runs: [run("b", "running")] }, act, null, closed);
  assert.deepEqual(box.childNodes, [], "shut while every run was shown before");
  paintRuns(box, { paused: "Log in again", runs: [run("b", "running")] }, act, null, closed);
  assert.notDeepEqual(box.childNodes, [], "a pause opens it");
  assert.equal(all(box).find((each) => each.getAttribute?.("aria-label") === "Close"), undefined, "and a pause has no ×");
  paintRuns(box, { paused: null, runs: [run("b", "running"), run("c", "queued")] }, act, null, closed);
  assert.deepEqual(all(box).filter((each) => each.dataset?.run).map((each) => each.dataset.run), ["b", "c"], "a new run opens it, with every row");
});
