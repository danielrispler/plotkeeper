// `npm run snap`: the page it renders is dist's index with a stub Tauri API fed by a fixture.
// These tests need no Chrome. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { chmodSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import vm from "node:vm";
import { chromeFailure, consoleLines, failed, headSource, snapPage, stubSource } from "../../scripts/snap/page.mjs";
import { fixtures } from "../../scripts/snap/fixtures.ts";
import { railStates } from "../../scripts/snap/rail-fixtures.ts";
import { readmeSize } from "../../scripts/snap/fixtures-readme.ts";
import { sizeOf } from "../../scripts/snap/input.mjs";
import { shard } from "../../scripts/snap/shard.mjs";

// The stub answers what the page's transport asks: `fetch` of `/api/<command>`, read as the transport reads it.
const stubbed = (source, extra = {}) => {
  const window = {};
  vm.runInNewContext(source, { window, Date, navigator: {}, ...extra });
  const invoke = async (command, args) => {
    const reply = await window.fetch(`/api/${command}`, { method: "POST", body: JSON.stringify(args ?? {}) });
    const body = await reply.json();
    if (!reply.ok) throw body;
    return body;
  };
  return { window, invoke };
};
const invokeIn = (source, command) => stubbed(source).invoke(command);

test("the stub answers a command from the fixture, and an unknown one with null", async () => {
  const source = stubSource({ sessions: [{ id: "s1" }] });
  assert.equal(JSON.stringify(await invokeIn(source, "sessions")), JSON.stringify([{ id: "s1" }]));
  assert.equal(await invokeIn(source, "nope"), null);
});

test("the stub is injected before the app's module script, and the fixture is not written into dist's own file", () => {
  const index = '<head><script src="vendor/marked.umd.js"></script><script type="module" src="main.js"></script></head>';
  const page = snapPage(index, { sessions: [] });
  assert.ok(page.indexOf("__snapEmit") < page.indexOf('src="main.js"'));
  assert.ok(index.indexOf("__snapEmit") === -1);
});

test("the page is on a Mac before the app loads, unless the fixture names another platform", () => {
  for (const [platform, expectedLegacy, expectedHints] of [
    [undefined, "MacIntel", "macOS"],
    ["mac", "MacIntel", "macOS"],
    ["linux", "Linux x86_64", "Linux"],
  ]) {
    for (const hasHints of [false, true]) {
      const navigator = { platform: "Win32" };
      if (hasHints) {
        Object.defineProperty(navigator, "userAgentData", {
          configurable: true,
          get: () => ({ platform: "Windows", mobile: false }),
        });
      }
      stubbed(stubSource({ platform }), { navigator });
      assert.equal(navigator.platform, expectedLegacy);
      if (hasHints) assert.deepEqual(navigator.userAgentData, { platform: expectedHints, mobile: false });
    }
  }
});

test("the list fixture has a nested, a selected and a landed row", () => {
  const f = fixtures.list();
  // This fixture answers by value, not by an argument.
  const sessions = /** @type {import("../../dist/types.js").Session[]} */ (f.sessions);
  const selected = /** @type {import("../../dist/types.js").Selection} */ (f.selected);
  assert.ok(sessions.some((s) => s.agents.length > 0));
  assert.ok(sessions.some((s) => s.landed));
  assert.equal(selected.session.id, sessions[0].id);
});

// The rail's fixtures (#109): each holds what its state needs.
const selected = (name) => fixtures[name]().selected.session;

test("a rail fixture exists for each state, and all are rendered by `snap:rail`", () => {
  // A plan the answer hook waits on, one whose wait ended (#892), each in the plan view, the dock's row for a plan (#899), a permission
  // docked above a waiting plan (#892, story 7), an answer the server refused, shown on the notice line above the plan view, and answered plans read-only: approved on the card, in the terminal, and sent back (#901).
  assert.deepEqual(Object.keys(railStates), ["railRunning", "railYourTurn", "railNeeds", "railIdle", "railPlanAsk", "railPlanTimedOut", "railPlanRow", "railPlanWithPermission", "railPlanRefused", "railPlanApproved", "railPlanTerminal", "railPlanSentBack"]);
  for (const name of Object.keys(railStates)) assert.equal(fixtures[name]().selected.session.id, "s1");
});

test("railRunning: a running turn with an intention, a step and two subagents", () => {
  const s = selected("railRunning");
  assert.equal(s.state, "running");
  assert.ok(s.turn_span.end === null && s.transcript.intention);
  assert.ok(s.step_span.end === null && s.last_step.tool);
  assert.equal(s.agents.length, 2);
  assert.ok(s.agents.some((a) => a.status === "running"));
});

test("railYourTurn: a summary and a failed check, and no card", () => {
  const f = fixtures.railYourTurn();
  assert.equal(f.selected.session.state, "your_turn");
  assert.ok(f.turn_summary.values.t4.summary);
  assert.equal("recent" in f.cards || "older" in f.cards || "workers" in f.cards, false);
  const listed = f.selected.session.turns.flatMap((t) => t.listed);
  assert.ok(listed.length && listed.every((c) => c.status === "failed"));
});

test("railNeeds: the session needs you, with a question docked", () => {
  const f = fixtures.railNeeds();
  const s = f.selected.session;
  assert.equal(s.state, "needs_you");
  assert.ok(s.asker);
  assert.equal(s.questions[0].answer, "open");
  // The answer hook's request for that question, which matches it by its questions (#892).
  assert.equal(f.watch.length, 1);
  assert.equal(f.watch[0].tool_name, "AskUserQuestion");
  assert.deepEqual(f.watch[0].tool_input.questions, s.questions[0].questions);
});

test("railIdle: an idle session with five turns and its brief", () => {
  const f = fixtures.railIdle();
  assert.equal(f.selected.session.state, "idle");
  assert.equal(f.selected.session.turns.length, 5);
  assert.ok(f.cards.goal);
});

test("an argument-keyed reply answers by that argument", async () => {
  const { invoke } = stubbed(stubSource({ turn_summary: { __by: "id", values: { t1: { summary: "x" } } } }));
  assert.equal(JSON.stringify(await invoke("turn_summary", { id: "t1" })), '{"summary":"x"}');
  assert.equal(await invoke("turn_summary", { id: "zz" }), null);
});

// Runs a page's head script in a stand-in page: `load` fires, then the timers run.
// `nodes`: what the page's hover check finds, by selector (none by default). The page has its one `main` and `h1` (#461).
/** @type {(options: any, nodes?: { controls?: any[]; titled?: any[]; hinted?: any[]; svgTitles?: any[]; avatars?: any[] }) => Promise<{ logged: string[]; added: string[] }>} */
const runHead = (options, nodes = { controls: [] }) => {
  const logged = [];
  const added = [];
  const handlers = {};
  const timers = [];
  const querySelectorAll = (selector) =>
    selector === "[title]" ? (nodes.titled ?? []) : selector === "svg title" ? (nodes.svgTitles ?? []) : selector === "[interestfor], [data-hint]" ? (nodes.hinted ?? []) : selector === "main" || selector === "h1" ? [{}] : selector.startsWith(".avatar") ? (selector.includes("tagged") ? [] : (nodes.avatars ?? [])) : nodes.controls;
  // The one tag over an avatar, which the pointer on it opens with its words.
  const tag = { textContent: "", matches: () => tag.textContent !== "" };
  class PointerEvent { constructor(type) { this.type = type; } }
  for (const one of nodes.avatars ?? []) one.dispatchEvent = ({ type }) => (tag.textContent = type === "pointerenter" ? one.tag : "");
  const document = { body: { classList: { add: (...names) => added.push(...names) } }, marker: "drawn", querySelectorAll, getElementById: (id) => (id.startsWith("hint:") ? { textContent: id.slice(5) } : id === "map-crew-tag" ? tag : null) };
  vm.runInNewContext(headSource(options), {
    document, PointerEvent, console: { log: (line) => logged.push(line) }, getComputedStyle: (node) => ({ pointerEvents: node.pointer ?? "auto" }),
    addEventListener: (name, run) => (handlers[name] = run),
    setTimeout: (run) => timers.push(run),
  });
  handlers.DOMContentLoaded?.();
  handlers.load?.();
  return Promise.all(timers.map((run) => run())).then(() => ({ logged, added }));
};

test("a fixture's script runs after load and gets log; what it logs is what snap prints", async () => {
  const { logged } = await runHead({ script: 'log("rail scrollTop", 120 + 0, document.marker);' });
  assert.deepEqual(logged, ["rail scrollTop 120 drawn"]);
});

test("the script does not run at load itself, only after the UI has had time to draw", () => {
  const handlers = {};
  const timers = [];
  vm.runInNewContext(headSource({ script: 'log("ran")' }), {
    document: { body: { classList: { add() {} } } }, console: { log() { throw new Error("ran too early"); } },
    addEventListener: (name, run) => (handlers[name] = run), setTimeout: (run) => timers.push(run),
  });
  handlers.load();
  assert.equal(timers.length, 1);
});

test("a script that throws logs a snap:fail line, and the body's classes are set from the run", async () => {
  const { logged, added } = await runHead({ script: 'throw new Error("no rail");', bodyClasses: ["rail-open"] });
  assert.ok(failed(logged));
  assert.match(logged[0], /^snap:fail the script threw: Error: no rail/);
  assert.deepEqual(added, ["rail-open"]);
});

test("a page without a script logs nothing while the hover rule holds, and has no classes by default", async () => {
  const { logged, added } = await runHead({});
  assert.deepEqual([logged, added], [[], []]);
});

// A page on the real clock, with a clock and frames of its own (#1642): `app` runs before the page's load, as the app's module does, and
// `animations(now)` is what moves at a moment. Gives what the page logged, with the time of its first line.
/** @type {(page: { app?: (window: any) => void; animations?: (now: number) => any[]; readyWithin?: number; draws?: boolean }) => Promise<{ logged: string[]; at: number }>} */
const runOnTheClock = async ({ app = () => {}, animations = () => [], readyWithin = 20_000, draws = true }) => {
  let now = 0, ids = 0, at = -1;
  const logged = [], handlers = {}, timers = new Map();
  let frames = [];
  const timeline = {};
  const page = {
    document: { body: { classList: { add() {} } }, timeline, getAnimations: () => animations(now).map((one) => ({ timeline, playState: "running", ...one })), querySelectorAll: (selector) => (selector === "main" || selector === "h1" ? [{}] : []), getElementById: () => null },
    console: { log: (line) => { if (at < 0) at = now; logged.push(line); } }, performance: { now: () => now },
    addEventListener: (name, run) => (handlers[name] = run), requestAnimationFrame: (run) => draws && frames.push(run),
    setTimeout: (run, ms = 0, ...rest) => { timers.set(++ids, { run: () => run(...rest), due: now + ms }); return ids; }, clearTimeout: (id) => timers.delete(id),
  };
  /** @type {any} */ (page).window = page;
  vm.runInNewContext(headSource({ script: 'log("ran");', end: "ended", readyWithin }), page);
  app(page);
  handlers.load();
  while (!logged.includes("ended") && now < 30_000) {
    now += 20;
    for (const [id, { run, due }] of [...timers]) if (due <= now && timers.delete(id)) run();
    const due = frames;
    frames = [];
    for (const run of due) run();
    await new Promise((done) => setImmediate(done));
  }
  return { logged, at };
};

test("a fixture on the real clock starts its script once its page is ready, and fails with what it still waits for when that never comes", async () => {
  const moving = (endTime, currentTime, more = {}) => ({ currentTime, effect: { getComputedTiming: () => ({ endTime }), target: { id: "panel" } }, animationName: "panel-in", ...more });
  const again = (page) => page.setTimeout(() => again(page), 100);
  /** @type {{ row: string; page: Parameters<typeof runOnTheClock>[0]; from: number; to: number; fails?: RegExp }[]} */
  const rows = [
    { row: "nothing to wait for: three drawn frames", page: {}, from: 60, to: 60 },
    { row: "a timer, and the one it sets", page: { app: (page) => page.setTimeout((ms) => page.setTimeout(() => {}, ms), 300, 300) }, from: 600, to: 700 },
    { row: "a timer that was cleared", page: { app: (page) => page.clearTimeout(page.setTimeout(() => page.console.log("cleared"), 40)) }, from: 60, to: 60 },
    { row: "a timer longer than the page was ever given", page: { app: (page) => page.setTimeout(() => {}, 4500) }, from: 60, to: 60 },
    { row: "an animation, until it ends", page: { animations: (now) => (now < 400 ? [moving(400, now)] : []) }, from: 400, to: 500 },
    { row: "animations with a frame or two between them", page: { animations: (now) => (now % 60 === 0 && now < 600 ? [moving(100, 0)] : []) }, from: 600, to: 600 },
    { row: "an animation that ended and keeps its last look", page: { animations: () => [moving(400, 400, { playState: "finished" })] }, from: 60, to: 60 },
    { row: "a spinner, a long fade and a scroll-driven animation", page: { animations: (now) => [moving(Infinity, now), moving(4500, now), moving(100, 0, { timeline: {} })] }, from: 60, to: 60 },
    { row: "a long fade, also when little of it is left as a timer ends", page: { app: (page) => page.setTimeout(() => {}, 2400), animations: (now) => (now < 4500 ? [moving(4500, now)] : []) }, from: 2400, to: 2500 },
    { row: "a page that draws no frame says the timers too", page: { app: again, draws: false, readyWithin: 500 }, from: 500, to: 520, fails: /^snap:fail the page was not ready 0.5 s after its load: a timer of 100 ms$/ },
    { row: "a timer that never stops coming", page: { app: again }, from: 20_000, to: 20_020, fails: /^snap:fail the page was not ready 20 s after its load: a timer of 100 ms$/ },
    { row: "an animation that never stops coming, in a page with its own limit", page: { animations: () => [moving(400, 0)], readyWithin: 500 }, from: 500, to: 520, fails: /^snap:fail the page was not ready 0.5 s after its load: panel-in on panel$/ },
  ];
  for (const { row, page, from, to, fails } of rows) {
    const { logged, at } = await runOnTheClock(page);
    assert.ok(at >= from && at <= to, `${row}: the first line came at ${at} ms: ${logged}`);
    if (fails) assert.match(logged[0], fails, row);
    assert.deepEqual(logged.slice(fails ? 1 : 0), fails ? ["ended"] : ["ran", "ended"], row);
  }
});

// A runner that renders several pages in one browser asks each for a last line of its own, to know that nothing more comes (#1578).
test("a page asked for an end line logs it last, after the script and every check, and a page not asked never does", async () => {
  const nodes = { controls: [control("×")] };
  const hover = /^snap:fail hover: no hover/;
  /** @type {[string, { script?: string; end?: string }, RegExp[]][]} */
  const rows = [
    ["a script", { script: 'log("ran")', end: "page done" }, [/^ran$/, hover, /^page done$/]],
    ["no script", { end: "page done" }, [hover, /^page done$/]],
    ["a script that throws", { script: 'throw new Error("no rail");', end: "page done" }, [/^snap:fail the script threw/, hover, /^page done$/]],
    ["not asked", { script: 'log("ran")' }, [/^ran$/, hover]],
  ];
  for (const [row, options, want] of rows) {
    const { logged } = await runHead(options, nodes);
    // The accessibility pass needs a real page and throws in this one; only its place, before the end line, matters here.
    const said = logged.filter((line) => !line.startsWith("snap:fail the accessibility pass"));
    assert.equal(said.length, want.length, `${row}: ${said.join(" | ")}`);
    want.forEach((line, i) => assert.match(said[i] ?? "", line, row));
    if (options.end) assert.equal(logged.at(-1), options.end, row);
  }
});

// A stand-in element for the hover check (#220): its tag, label, own title and own hint. `hint` is the words of its own hint
// (spec #582): its `interestfor` names a hint of those words, or, with `listener`, its `data-hint` does. No ancestor's title or hint counts.
const control = (label, { title = null, pointer = "auto", hint = null, listener = false, parts = [] } = {}) => ({
  tagName: "BUTTON", id: "", className: "btn", textContent: label, title: title ?? "", pointer,
  getAttribute: (name) => (name === (listener ? "data-hint" : "interestfor") && hint !== null ? `hint:${hint}` : name === "title" ? title : null),
  hasAttribute: (name) => name === "title" && title !== null,
  closest: () => null,
  querySelectorAll: () => parts,
});
// What the rule says of a page, one line each, without the element it names.
const hoverLines = (logged) => logged.filter((line) => line.startsWith("snap:fail hover")).map((line) => line.replace(/ on .*/, ""));

test("the hover check fails a control without a hint of its own, a leftover title, a hint repeating its label and a hinted node out of reach", async () => {
  const silent = control("×");
  const inheritedTitle = control("Open", { title: "Resume this session" });
  const repeats = control("Dismiss", { hint: "Dismiss" });
  const unreachable = control("Pull ↓2", { hint: "Uncommitted changes would be overwritten", pointer: "none" });
  const fine = control("+", { hint: "Start a new session (⌘N)" });
  const mark = control("", { hint: "Backed by a check", listener: true });
  const titledMark = control("", { title: "Backed by a check" });
  const markOutOfReach = control("", { hint: "On trust", listener: true, pointer: "none" });
  const reachedByAPart = control("", { hint: "Drag an edge to resize", pointer: "none", parts: [control("")] });
  const partsOutOfReach = control("", { hint: "Drag a corner to resize", pointer: "none", parts: [control("", { pointer: "none" })] });
  const { logged } = await runHead({}, { controls: [silent, inheritedTitle, repeats, fine, unreachable, mark], titled: [titledMark, inheritedTitle], hinted: [fine, repeats, unreachable, mark, markOutOfReach, reachedByAPart, partsOutOfReach] });
  // The accessibility pass runs after it on the same page (a11y.mjs); only the hover rule's lines are this test's.
  assert.deepEqual(hoverLines(logged), [
    "snap:fail hover: no hover", "snap:fail hover: no hover", "snap:fail hover: repeats its label",
    "snap:fail hover: a title is left", "snap:fail hover: a title is left",
    "snap:fail hover: out of the pointer's reach", "snap:fail hover: out of the pointer's reach", "snap:fail hover: out of the pointer's reach",
  ]);
  assert.ok(failed(logged));
});

test("the hover check fails an SVG title, and holds a page whose controls each have a hint", async () => {
  const { logged } = await runHead({}, { controls: [control("+", { hint: "Start a new session (⌘N)" })], svgTitles: [{ textContent: "On trust", parentNode: { tagName: "rect", getAttribute: () => null } }] });
  assert.deepEqual(hoverLines(logged), ["snap:fail hover: a title is left"]);
});

test("the hover check fails an avatar that brings no tag over it, and wants no hint of its own from one that does", async () => {
  const avatars = [{ ...control(""), tag: "Smoother laser trail Reading" }, { ...control(""), tag: "" }];
  const { logged } = await runHead({}, { controls: [], avatars });
  assert.deepEqual(hoverLines(logged), ["snap:fail hover: no tag over button.btn \"\" null"]);
});

test("the hover check runs after a script that returns early or throws", async () => {
  const nodes = { controls: [control("×")] };
  for (const script of ["return;", 'throw new Error("no rail");']) {
    const { logged } = await runHead({ script }, nodes);
    assert.ok(logged.some((line) => line.startsWith("snap:fail hover: no hover")), script);
  }
});

test("only a fixture on the real clock starts when its page is ready; one on virtual time starts 2.5 s after the load", () => {
  const page = (fixture) => snapPage('<script type="module"', { snapScript: "log(1)", ...fixture });
  assert.match(page({ realTime: "a test" }), /addEventListener\("load", start\)/);
  assert.match(page({}), /addEventListener\("load", \(\) => setTimeout\(start, 2500\)\)/);
});

test("snapPage puts a fixture's script in the page, after the stub and before the app", () => {
  const index = '<head><script type="module" src="main.js"></script></head>';
  const page = snapPage(index, { snapScript: "log(1)" });
  // The fixture, with its script, is also data inside the stub, so the script that runs is the last one.
  assert.ok(page.indexOf("window.__snapEmit =") < page.lastIndexOf("log(1)") && page.lastIndexOf("log(1)") < page.indexOf('src="main.js"'));
});

test("a log line starting snap:fail fails the run; other lines do not", () => {
  assert.equal(failed(["rail scrollTop 120", "snap:fail moved"]), true);
  assert.equal(failed(["rail scrollTop 120", "a snap:fail inside"]), false);
});

// #144: an uncaught exception or an unhandled rejection in the page fails the run, as Chrome logs either: a stub reply the UI
// cannot read, such as `null` for a list, throws in a promise that nothing awaits.
test("an uncaught error or unhandled rejection in the page fails the run", () => {
  assert.equal(failed(["Uncaught TypeError: Cannot read properties of null (reading 'filter')"]), true);
  assert.equal(failed(["Uncaught (in promise) TypeError: Cannot read properties of null (reading 'filter')"]), true);
  assert.equal(failed(["the rail logged Uncaught once"]), false);
});

test("consoleLines reads the page's console lines out of Chrome's stderr", () => {
  const stderr = [
    '[1116/101010.000:INFO:CONSOLE:5] "rail scrollTop 120", source: http://127.0.0.1:1/index.html (5)',
    "[1116/101010.000:ERROR:something_else.cc:1] not console",
    '[1116/101010.000:INFO:CONSOLE:6] "snap:fail it said \\"no\\"", source: http://127.0.0.1:1/index.html (6)',
    // A message with line breaks goes over several lines of stderr (#1570).
    '[1116/101010.000:INFO:CONSOLE:7] "snap:fail Tab reached Undo\n\n  , not Dismiss", source: http://127.0.0.1:1/index.html (7)',
    '[1116/101010.000:INFO:CONSOLE:8] "after it", source: http://127.0.0.1:1/index.html (8)',
  ].join("\n");
  assert.deepEqual(consoleLines(stderr), ["rail scrollTop 120", 'snap:fail it said "no"', "snap:fail Tab reached Undo\n\n  , not Dismiss", "after it"]);
});

test("a non-zero Chrome status reports the status and the last lines of its stderr; a zero status reports nothing", () => {
  const stderr = Array.from({ length: 40 }, (_, i) => `line ${i + 1}`).join("\n") + "\n";
  const report = chromeFailure(2, stderr);
  assert.match(report, /exit status 2/);
  assert.ok(report.includes("line 40") && report.includes("line 31"));
  assert.ok(!report.includes("line 1\n") && !report.includes("line 20"));
  assert.match(chromeFailure(null, ""), /exit status null/);
  assert.equal(chromeFailure(0, stderr), "");
});

test("a map brief fixture that never printed its ok line fails: Chrome's time budget cut the script off before its assertions ran", () => {
  assert.equal(fixtures.mapBriefSince().snapDone, "brief ok");
  assert.equal(failed(["something else"], "brief ok"), true);
  assert.equal(failed(["brief ok"], "brief ok"), false);
  assert.equal(failed(["snap:fail x", "brief ok"], "brief ok"), true);
  assert.equal(failed([]), false, "a fixture with no ok line is as before");
});

// snap run end to end against a stand-in Chrome (`CHROME`): one that never ends, one that ends without writing the screenshot, and
// one slow to tear down after writing it (#413).
const runSnap = (chromeBody, env = {}, fixture = "mapBusy") => {
  const dir = mkdtempSync(join(tmpdir(), "snap-fake-chrome-"));
  const chrome = join(dir, "chrome");
  writeFileSync(chrome, `#!/bin/sh\n${chromeBody}\n`);
  chmodSync(chrome, 0o755);
  const out = join(dir, "out.png");
  const run = spawnSync(process.execPath, ["scripts/snap/snap.mjs", fixture, out], {
    env: { ...process.env, CHROME: chrome, ...env },
    encoding: "utf8",
    timeout: 30000,
  });
  return { status: run.status, signal: run.signal, output: run.stdout + run.stderr, out };
};

test("a Chrome that never ends is killed after snap's time limit, and the fixture fails", async () => {
  const run = await runSnap("exec sleep 600", { SNAP_CHROME_TIMEOUT_MS: "1000" });
  assert.equal(run.signal, null, "snap itself hung");
  assert.notEqual(run.status, 0);
  assert.match(run.output, /^snap:fail .*time/m);
});

test("a Chrome that ends without writing the screenshot fails the fixture", async () => {
  const run = await runSnap("exit 0");
  assert.notEqual(run.status, 0);
  assert.match(run.output, /^snap:fail .*screenshot/m);
  assert.doesNotMatch(run.output, /^wrote /m);
});

// A stand-in Chrome that writes the screenshot, then sits in its teardown as a CPU-starved Chrome does, until its own watchdog ends
// it with status 2 (#413). `before` is what it prints first, such as a page console line.
const slowTeardown = (before = "") => `for a in "$@"; do case "$a" in --screenshot=*) out="\${a#--screenshot=}";; esac; done
${before}
printf png > "$out"
echo "3 bytes written to file $out" >&2
sleep 20
echo "Teardown watchdog expired; recording dump and terminating." >&2
exit 2`;

test("a Chrome slow to tear down after writing the screenshot passes, without snap waiting for its teardown (#413)", async () => {
  const started = Date.now();
  const run = await runSnap(slowTeardown());
  assert.equal(run.status, 0, run.output);
  assert.match(run.output, /^wrote /m);
  assert.ok(Date.now() - started < 10000, `snap waited ${Date.now() - started} ms for Chrome's teardown`);
});

test("a page that logged a failure still fails when Chrome is ended at its screenshot (#413), a line break in it or not (#1570)", () => {
  for (const said of ["snap:fail the card never drew", "snap:fail Tab reached Undo\n  , not Dismiss", "Uncaught Error: the card\nnever drew"]) {
    const line = `echo '[1124/103501.828596:INFO:CONSOLE:61] "${said}", source: http://127.0.0.1:1/index.html (61)' >&2`;
    const started = Date.now();
    const run = runSnap(slowTeardown(line));
    assert.notEqual(run.status, 0, said);
    assert.ok(run.output.startsWith(said), run.output);
    assert.doesNotMatch(run.output, /^wrote /m);
    assert.ok(Date.now() - started < 10000, `snap waited ${Date.now() - started} ms for Chrome's teardown`);
  }
});

// Chrome's DevTools port opens only for a fixture that asks for real input (#454): real pointer or real keys.
test("Chrome runs with its DevTools port for real keys or a frames folder, and without it for a fixture with neither, one that calls the frame helper included", async (t) => {
  // A stand-in Chrome that writes its arguments as the screenshot, and logs the demos' ok lines.
  const argsAsShot = `for a in "$@"; do case "$a" in --screenshot=*) out="\${a#--screenshot=}";; esac; done
echo '[1124/103501.828596:INFO:CONSOLE:61] "skip link ok", source: http://127.0.0.1:1/index.html (61)' >&2
echo '[1124/103501.828596:INFO:CONSOLE:62] "frames ok", source: http://127.0.0.1:1/index.html (62)' >&2
printf '%s\\n' "$@" > "$out"
echo "1 bytes written to file $out" >&2`;
  const port = (fixture) => readFileSync(runSnapOut[fixture], "utf8").split("\n").includes("--remote-debugging-port=0");
  const runSnapOut = {};
  // Rows: a fixture, its SNAP_FRAMES folder (or none), and whether the port opens. A frames folder opens it for any fixture (frame mode, spec #893);
  // a fixture that calls the frame helper (`snapFrames`) does not open it without one.
  const frames = mkdtempSync(join(tmpdir(), "snap-frames-"));
  t.after(() => rmSync(frames, { recursive: true, force: true }));
  /** @type {{ row: string; fixture: string; folder: string | null; opens: boolean }[]} */
  const rows = [
    { row: "mapBusy", fixture: "mapBusy", folder: null, opens: false },
    { row: "skipLink", fixture: "skipLink", folder: null, opens: true },
    { row: "mapBusy with frames", fixture: "mapBusy", folder: frames, opens: true },
    { row: "snapFrames", fixture: "snapFrames", folder: null, opens: false },
    { row: "snapFrames with frames", fixture: "snapFrames", folder: frames, opens: true },
  ];
  for (const { row, fixture, folder } of rows) {
    const run = await runSnap(argsAsShot, folder ? { SNAP_FRAMES: folder } : {}, fixture);
    assert.equal(run.status, 0, `${row}: ${run.output}`);
    runSnapOut[row] = run.out;
  }
  for (const { row, opens } of rows) assert.equal(port(row), opens, `${row}: the DevTools port ${opens ? "did not open" : "opened"}`);
});

test("real input lets the page clock advance while Chrome delivers an event, then reports its result", async () => {
  const poll = "/__snap/input/1";
  for (const status of [200, 500]) {
    const asked = [];
    let ticks = 0;
    const window = { fetch: (url) => {
      asked.push(url);
      const code = url === poll && ticks >= 2 ? status : 202;
      return Promise.resolve({ ok: code < 400, status: code, text: () => Promise.resolve(code === 202 ? poll : "mouseMoved timed out") });
    } };
    vm.runInNewContext(stubSource({}), { window, navigator: {}, URLSearchParams, setTimeout: fn => { ticks++; fn(); } });
    const click = window.__snapClick({ getBoundingClientRect: () => ({ left: 0, top: 0, width: 10, height: 10 }) });
    if (status === 200) await click;
    else await assert.rejects(click, /no real click: mouseMoved timed out/);
    assert.deepEqual(asked, ["/__snap/click?x=5&y=5", poll, poll], "one gesture, two status reads after virtual time advanced");
  }
});

// The page's frame helper (spec #893): without a frames folder it resolves at once and asks snap for nothing; with one it starts the frame
// with its hold, then asks until the frame is written, and fails when snap refuses the start. The page snap writes (`snapPage`) passes its
// frames option on to the stub.
test("__snapFrame resolves at once without a frames folder, and with one starts the frame and waits until it is written", async () => {
  // The stub's script out of the page snap writes, from an index that is only the module script's tag.
  const pageStub = (options) => /<script>([\s\S]*?)<\/script>/.exec(snapPage('<script type="module"', {}, options))[1];
  const framed = ["/__snap/frame-start?hold=1500", "/__snap/frame", "/__snap/frame", "/__snap/frame"];
  /** @type {{ row: string; source: string; asked: string[]; refused?: boolean }[]} */
  const rows = [
    { row: "the stub with no options", source: stubSource({}), asked: [] },
    { row: "the stub without frames", source: stubSource({}, { frames: false }), asked: [] },
    { row: "the stub with frames", source: stubSource({}, { frames: true }), asked: framed },
    { row: "the page without frames", source: pageStub({ frames: false }), asked: [] },
    { row: "the page with frames", source: pageStub({ frames: true }), asked: framed },
    { row: "a start snap refuses", source: stubSource({}, { frames: true }), asked: framed.slice(0, 1), refused: true },
  ];
  for (const { row, source, asked: expected, refused } of rows) {
    const asked = [];
    const answers = [202, 202, 200];
    const fetch = (url) => {
      asked.push(String(url));
      const start = String(url).includes("frame-start");
      if (start && refused) return Promise.resolve({ ok: false, status: 500, text: () => Promise.resolve("a frame's hold must be above 0") });
      return Promise.resolve({ ok: true, status: start ? 200 : answers.shift() });
    };
    const window = { fetch };
    vm.runInNewContext(source, { window, Date, navigator: {}, setTimeout, URLSearchParams, addEventListener: () => {} });
    if (refused) await assert.rejects(window.__snapFrame(1500), /no frame: a frame's hold must be above 0/, row);
    else await window.__snapFrame(1500);
    assert.deepEqual(asked, expected, row);
  }
});

test("a fixture's name says the size snap:all draws it at", () => {
  /** @type {[string, string | undefined][]} */
  const rows = [
    ["mapSemanticZoomNear", "1480x820"], ["mapSemanticZoomNarrow", "1024x768"],
    ["readmeHero", readmeSize], ["launchPlan", readmeSize],
    ["mapPanelPhone", "390x800"], ["mapPanelSmall", "640x800"], ["mapPanelNarrow", "1000x800"], ["mapPanelShort", "1300x700"],
    ["mapBusy", "1900x1180"], ["writersList", "1900x1180"], ["railIdle", undefined],
    ["mapPermissionEditShort1280", "1280x900"], ["mapPermissionEditLong1440", "1440x900"],
    ["mapTrayOpen1280", "1280x720"], ["mapTrayClosed1440", "1440x900"], ["failedSaveDetails1280", "1280x720"], ["summariesOffScan1280", "1280x720"],
    ["mapScanCost1280", "1280x720"], ["mapDraftingNotice1440", "1440x900"],
  ];
  for (const [name, size] of rows) assert.equal(sizeOf(name), size, name);
});

// CI renders the fixtures in two jobs (#432): `snap:all --shard=i/n` takes every n-th fixture from the i-th.
test("the shards of snap:all render every fixture exactly once, and no flag renders them all (#432)", () => {
  const names = Object.keys(fixtures);
  assert.deepEqual(shard(names, undefined), names);
  const one = shard(names, "1/2");
  const two = shard(names, "2/2");
  assert.deepEqual([...one, ...two].sort(), [...names].sort());
  assert.equal(new Set([...one, ...two]).size, names.length);
  assert.deepEqual(shard(["a", "b", "c", "d", "e"], "2/2"), ["b", "d"]);
  for (const bad of ["0/2", "3/2", "a/b", "1/0", "1", "1/2/3", ""]) assert.throws(() => shard(names, bad), /--shard=<i>\/<n>/, bad);
});
