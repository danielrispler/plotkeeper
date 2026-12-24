// The Map draft's one bar (spec danielrispler/plotkeeper#1092, "Progress"; ticket #1097), run on the `tsc` output. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import { progressRun } from "../../dist/map-progress.js";
import { connect, fakeDocument, Live, tauri } from "./dom.mjs";

const { runs } = JSON.parse(fs.readFileSync(new URL("./fixtures/draft-timelines.json", import.meta.url), "utf8"));

// Replays `run` as the page sees it: the bar is read at each half-second tick, with the groups as they stood then, until the last step.
function replay(run) {
  const bar = progressRun(false);
  const done = run.steps.at(-1).at;
  const seen = [];
  for (let tick = 0; tick <= done * 2; tick++) {
    const at = Math.min(tick / 2, done);
    const groups = run.steps.filter((step) => step.at <= at).at(-1).groups;
    seen.push({ at, ...bar(groups, run.files, at * 1000) });
  }
  const last = run.steps.at(-1);
  seen.push({ at: last.at, ...bar(last.groups, run.files, last.at * 1000) });
  return { seen, done };
}

test("Update map’s bar replays the recorded drafts: never back, never still for 6 s while a step runs, Ready only at done, and honest past an estimate", () => {
  for (const run of runs) {
    const { seen, done } = replay(run);
    seen.slice(1).forEach((now, i) => assert.ok(now.fill >= seen[i].fill, `${run.name}: back from ${seen[i].fill} to ${now.fill} at ${now.at} s`));
    // Within any 6 s before done the fill moves by at least 0.3%, about a pixel of the panel's track.
    const running = seen.filter((each) => each.at < done);
    for (const from of running) {
      const later = running.find((each) => each.at >= from.at + 6);
      if (later) assert.ok(later.fill - from.fill >= 0.003, `${run.name}: still from ${from.at} s to ${later.at} s at ${from.fill}`);
    }
    for (const each of running) assert.ok(each.phase !== "Ready" && each.fill < 1, `${run.name}: ready at ${each.at} s, before done`);
    assert.deepEqual([seen.at(-1).phase, seen.at(-1).fill, seen.at(-1).said], ["Ready", 1, ""], run.name);
    // Its writer ran 38-40 s against an estimate of 35 s, its reviewer about 50 s against 28 s: past nine tenths of an estimate, the bar
    // says so in place of a countdown until that step ends, and counts down again on the next.
    const said = (from, to) => [...new Set(running.filter((each) => each.at >= from && each.at < to).map((each) => each.said))];
    const longer = ["taking a little longer than usual"];
    assert.ok(said(0, 20).every((words) => /^about \d+ (s|min) left$/.test(words)), `${run.name}: ${said(0, 20)}`);
    assert.deepEqual(said(33, 37), longer, run.name);
    assert.ok(said(42, 50).every((words) => /^about \d+ s left$/.test(words)), `${run.name}: ${said(42, 50)}`);
    assert.deepEqual(said(66, 87), longer, run.name);
  }
});

test("Update map’s phase line follows the draft: Writing, then Checking, then Fixing flags while a flagged part is rewritten", () => {
  const phases = (run) => {
    const { seen } = replay(run);
    return seen.map((each) => each.phase).filter((phase, i, all) => phase !== all[i - 1]);
  };
  assert.deepEqual(phases(runs[0]), ["Writing", "Checking", "Ready"]);
  assert.deepEqual(phases(runs[1]), ["Writing", "Checking", "Fixing flags", "Ready"]);
});

test("a draft first seen part way, as after a reload, starts its bar from the work its finished steps are estimated to have taken", () => {
  const run = runs[1];
  // Update map's still-true check (#1105): a group of drifted parts that starts being checked, with no writer before it.
  const check = { parts: ["truce"], zones: [], state: "checking", redraft: false, undone: false, check: true };
  // (the case, the groups the page first sees, the least and the most its bar then fills, its phase)
  /** @type {[string, any[], number, number, string][]} */
  const cases = [
    ["from step 0", run.steps[0].groups, 0, 1, "Writing"],
    ["from step 1", run.steps[1].groups, 0.25, 1, "Checking"],
    ["from step 2", run.steps[2].groups, 0.5, 1, "Fixing flags"],
    ["a still-true check alone, just started", [check], 0, 0.05, "Checking"],
  ];
  for (const [name, groups, least, most, phase] of cases) {
    const bar = progressRun(false)(groups, run.files, 0);
    assert.ok(bar.fill >= least && bar.fill <= most, `${name}: ${bar.fill}`);
    assert.equal(bar.phase, phase, name);
  }
});

test("a run whose steps are over is full only when nothing is left to retry: Update map is then Ready, and First map still has its map to save", () => {
  const group = (parts, state) => ({ parts, zones: [], state, redraft: false, undone: false });
  // (the case, the groups at the end, whether a failed group has Retry, whether the bar is full, its phase)
  /** @type {[string, any[], boolean, boolean, string][]} */
  const cases = [
    ["every group done", [group(["a"], "done"), group(["b"], "done")], true, true, "Saving your map"],
    ["every group done, Update map", [group(["a"], "done"), group(["b"], "done")], false, true, "Ready"],
    ["a reviewer failed, with Retry", [group(["a"], "done"), group(["b"], "reviewer-failed")], true, false, "Double-checking"],
    ["a writer failed, with Retry", [group(["a"], "writer-failed"), group(["b"], "done")], true, false, "Double-checking"],
    ["a writer failed, no Retry", [group(["a"], "writer-failed"), group(["b"], "done")], false, true, "Ready"],
    ["a reviewer failed, no Retry", [group(["a"], "done"), group(["b"], "reviewer-failed")], false, true, "Ready"],
    ["a group still checking", [group(["a"], "done"), group(["b"], "checking")], false, false, "Checking"],
  ];
  for (const [name, groups, retry, full, phase] of cases) {
    const bar = progressRun(retry);
    bar([group(["a"], "writing"), group(["b"], "writing")], {}, 0);
    const end = bar(groups, {}, 60_000);
    assert.deepEqual([end.fill === 1, end.phase], [full, phase], name);
  }
});

test("First map advances on landed work and counts down from the upper end of the build's range, 1.5 times its estimate", () => {
  const bar = progressRun();
  const group = (id, state, redraft = false) => ({ parts: [id], zones: [], state, redraft, undone: false });
  const writing = [group("a", "writing"), group("b", "writing")];
  const partly = [group("a", "checking"), writing[1]];
  const checked = [group("a", "done"), group("b", "checking")];
  const rewriting = [group("a", "done"), group("b", "done"), group("b", "writing", true)];
  /** @type {[number, any[], string, number, string][]} */
  const rows = [
    [0, writing, "Reading your code", 0, "about 2 min left"],
    [30, partly, "Writing", 30 / 135, "about 2 min left"],
    [80, partly, "Writing", 30 / 135, "about 55 s left"],
    [90, checked, "Double-checking", 90 / 135, "about 45 s left"],
    // Past the estimate and still inside the range.
    [100, rewriting, "Double-checking", 100 / 135, "about 35 s left"],
    [134, rewriting, "Double-checking", 100 / 135, "a few seconds left"],
    [135, rewriting, "Double-checking", 100 / 135, "taking a little longer than usual"],
    [140, [group("a", "done"), group("b", "done")], "Saving your map", 1, ""],
  ];
  // Two parts at 20 s a part: the estimate is 90 s, its upper end 135 s.
  for (const [seconds, groups, phase, fill, said] of rows) {
    const result = bar(groups, {}, seconds * 1000, 20000);
    assert.deepEqual([result.phase, result.fill, result.said], [phase, fill, said], String(seconds));
  }
});

async function buildPage() {
  // The page's timers, held here: each tick runs when the test says.
  const timers = new Set();
  globalThis.setInterval = /** @type {any} */ (
    (run, ms) => {
      const timer = { run, ms };
      timers.add(timer);
      return timer;
    }
  );
  globalThis.clearInterval = (timer) => timers.delete(timer);
  const ticks = () => [...timers].filter((timer) => timer.ms === 500);
  const strip = new Map();
  const byId = (id) => {
    if (!strip.has(id)) strip.set(id, new Live(id === "build-resume" ? "button" : "span"));
    return strip.get(id);
  };
  byId("build-resume").hidden = true;
  globalThis.document = fakeDocument({ getElementById: byId, createElementNS: (_ns, tag) => new Live(tag) }, Live);
  globalThis.HTMLElement = Live;
  const calls = [];
  tauri(calls); // The panel's setup box asks the server what it would write (#1101).
  // The canvas watches its size, which the stand-in page never changes.
  globalThis.ResizeObserver = /** @type {any} */ (
    class {
      observe() {}
      disconnect() {}
    }
  );
  const { drawDraft, startBuildStrip } = await import("../../dist/map-draft.js");
  const { resumeRuns } = await import("../../dist/map.js");
  const { hintOf } = await import("../../dist/dom.js");
  startBuildStrip(resumeRuns);
  const part = (id) => ({ id, name: id, caption: "", purpose: "", holds: [], tier: "interface", paths: [`${id}/`] });
  const map = JSON.stringify({ version: 2, parts: [part("app"), part("cli")], actors: [], links: [], laws: [], zones: [] });
  const group = (parts, state) => ({ parts, zones: [], state, why: null, redraft: false, undone: false });
  const draft = (states, ready) => ({ map, groups: [group(["app"], states[0]), group(["cli"], states[1])], verdicts: {}, rewritten: {}, settled: [], not_written: [], loose: [], ready, path: "/w/app/system-map.json", pr_muted: null });
  const state = /** @type {any} */ ({ project: "/w/app", status: "none", source: null, from: null, pending: null });
  const acts = { reveal() {}, edit() {}, retry() {}, retrySave() {}, saving: false, undo() {}, keep() {}, stop() {}, stopping: false, note: null };
  const body = connect(new Live("div"));
  // The stand-in reads no descendant selector; the one the draw asks, for the fields to say the draft's text again, finds none here.
  const all = body.querySelectorAll.bind(body);
  body.querySelectorAll = (selector) => (selector.includes(" ") ? [] : all(selector));
  const files = { app: 12, cli: 3 };
  const fill = () => body.querySelector(".map-drafting-bar")?.getAttribute("value");

  const phaseHint = () => hintOf(byId("build-bar"))?.textContent;

  return { drawDraft, body, state, draft, acts, files, fill, phaseHint, ticks, byId, calls };
}

// The invitation is said once a build, while a step runs: what comes between two draws of the same progress does not bring it back.
function checkInvitation({ drawDraft, body, state, draft, acts, files, byId }) {
  const landed = (states, save) => {
    const building = draft(states, false);
    Object.assign(building.groups[1], { run: "mine" });
    return { ...building, save, map: building.map.replaceAll('"purpose":""', '"purpose":"Does it."') };
  };
  const invitation = "You can explore the map while the rest is written and checked";
  const paused = "Claude hit its usage or rate limit";
  const held = { paused, queued: 1, runs: [{ id: "mine", state: "queued", held: true }] };
  const running = landed(["checking", "writing"]);
  const progress = "0 of 2 parts checked · 1 being checked · 1 being written";
  const failed = landed(["done", "writer-failed"]);
  const failedSays = "0 of 2 parts checked · 1 failed";
  // (the case, each draw's project, draft and runs, and what the status says at it); each case's projects are its own.
  /** @type {[string, [string, any, any, string][]][]} */
  const cases = [
    ["a redraw", [["a", running, undefined, invitation], ["a", running, undefined, invitation]]],
    ["a pause", [["b", running, undefined, invitation], ["b", running, held, paused], ["b", running, undefined, progress]]],
    ["a switch to another build", [["c", running, undefined, invitation], ["d", running, undefined, invitation], ["c", running, undefined, progress], ["d", running, undefined, progress]]],
    ["a stall", [["e", running, undefined, invitation], ["e", failed, undefined, failedSays], ["e", running, undefined, progress]]],
    ["a first draw with its groups failed, then Retry", [["f", failed, undefined, failedSays], ["f", running, undefined, invitation]]],
    ["a first draw with its save failed", [["g", landed(["done", "done"], { state: "failed", why: "read-only" }), undefined, "0 of 2 parts checked"]]],
  ];
  for (const [name, draws] of cases) {
    for (const [at, [project, building, runs, said]] of draws.entries()) {
      drawDraft(body, { ...state, project: `/w/${project}`, runs }, building, acts, files);
      assert.equal(byId("build-status").textContent, said, `${name}, draw ${at + 1}`);
    }
  }
}

// Every step done is not Ready: the map is saved first, and a save can fail.
function checkSaving({ drawDraft, body, state, draft, acts, files, fill, phaseHint }) {
  const failed = { state: "failed", why: "The checkout is read-only." };
  const project = "/w/saving";
  // (the save, a Retry of it on its way, the phase)
  /** @type {[any, boolean, string][]} */
  const rows = [[undefined, false, "Saving your map"], [{ state: "saving" }, false, "Saving your map"], [failed, false, "Not saved"], [failed, true, "Saving your map"]];
  for (const [save, saving, phase] of rows) {
    drawDraft(body, { ...state, project }, { ...draft(["done", "done"], true), save }, { ...acts, saving }, files);
    const name = JSON.stringify([save, saving]);
    assert.equal(body.querySelector(".map-drafting-time").textContent, phase, name);
    assert.equal(phaseHint(), phase, name);
    assert.doesNotMatch(body.textContent, /Ready/, name);
    assert.equal(fill(), "100.0", name);
  }
}

function checkPause({ drawDraft, body, state, draft, acts, files, ticks, byId, calls }) {
  // The same build stays on screen as the pause starts, changes, and ends.
  const building = draft(["done", "writing"], false);
  Object.assign(building.groups[1], { run: "mine" });
  for (const [reason, id, held] of [
    ["Claude is not logged in", "other", false],
    ["Claude is not logged in", "mine", true],
    ["Claude hit its usage or rate limit", "mine", true],
    [null, "mine", false],
  ]) {
    const runs = { paused: reason, queued: 3, runs: [{ id, state: reason ? "queued" : "running", held: !!reason }] };
    drawDraft(body, { ...state, runs }, building, acts, files);
    const resume = byId("build-resume");
    assert.equal(!!resume.hidden, !held, String(reason));
    assert.equal(ticks().length, held ? 0 : 1);
    if (held) {
      assert.equal(byId("build-status").textContent, reason);
      assert.equal(resume.textContent, "Resume 3 queued runs");
      assert.doesNotMatch(body.textContent, /being written/i);
      assert.match(body.textContent, /Paused/);
      resume.onclick();
      assert.equal(calls.at(-1)[0], "runs_resume");
    } else {
      assert.match(byId("build-status").textContent, /being written/i);
    }
  }
}

test("what stands on a draft's plates stays as it is while a group lands, and the draw says which map it drew", async () => {
  const { drawDraft, body, state, draft, acts, files } = await buildPage();
  const first = drawDraft(body, state, draft(["writing", "writing"], false), acts, files);
  const slots = () => first.canvas.querySelectorAll(".plate-chips");
  assert.equal(slots().length, first.doc.parts.length);
  const badge = document.createElement("button");
  slots()[0].append(badge);
  const landed = drawDraft(body, state, draft(["done", "writing"], false), acts, files);
  assert.equal(slots()[0].querySelector("button") === badge, true);
  assert.deepEqual([landed.kind, landed.project, landed.canvas === first.canvas, landed.now], ["draft", state.project, true, true]);
  // A ready draft stops the build's tick.
  drawDraft(body, state, draft(["done", "done"], true), acts, files);
});

test("a draft redraw keeps one tick, shows Resume while its own run is held and stops ticking on pause, Ready or leaving", async () => {
  const page = await buildPage();
  const { drawDraft, body, state, draft, acts, files, fill, ticks } = page;
  for (const states of [["writing", "writing"], ["checking", "writing"], ["checking", "writing"], ["done", "checking"]]) {
    assert.ok(drawDraft(body, state, draft(states, false), acts, files));
    assert.equal(ticks().length, 1, `after a draw at ${states}`);
  }
  // These parts have no links, so no row says what one talks to.
  assert.doesNotMatch(body.textContent, /Talks to/);
  checkPause(page);
  checkInvitation(page);
  checkSaving(page);
  drawDraft(body, state, draft(["done", "checking"], false), acts, files);
  const before = fill();
  ticks()[0].run();
  assert.equal(ticks().length, 1, "a tick while the draft runs keeps the tick");
  assert.ok(Number.parseFloat(fill()) >= Number.parseFloat(before), `${before} → ${fill()}`);

  body.replaceChildren();
  ticks()[0].run();
  assert.equal(ticks().length, 0, "a tick once the Map draft left the page stops");

  drawDraft(body, state, draft(["done", "checking"], false), acts, files);
  assert.equal(ticks().length, 1, "a draw of a draft still running starts it again");
  drawDraft(body, state, draft(["done", "done"], true), acts, files);
  assert.equal(ticks().length, 0, "a ready draft stops it");
  assert.equal(fill(), "100.0");
});
