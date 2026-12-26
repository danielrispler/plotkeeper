// What the recorder leaves out (spec danielrispler/plotkeeper#1608, "The recorder"), as tables: lines as they come from the page and as they
// are saved, what its walking tab may send, and which strings are private.
import assert from "node:assert/strict";
import { test } from "node:test";
import { asSaved, replies } from "./player/replies.mjs";
import { privateStrings } from "./private.mjs";
import { tapEvents, tapReplies } from "./tap.js";

const project = "/Users/Shared/demo/excalidraw";
const other = "/Users/sam/work/secret-project";

const ran = { tool: "Bash", detail: "Commit the timer", command: 'git commit -m "Move the timer"' };
const edited = { tool: "Edit", detail: "src/timer.ts", command: null };
const session = {
  id: "a1", project, cwd: project, state: "running", pid: 4242, terminal: { bundle: "com.apple.Terminal", program: null, herdr: null, app: "Terminal" },
  prompt_name: "Faster redraw", line: "Bash Commit the timer", last_step: ran, last_touch: { path: `${project}/src/timer.ts`, changed: true, at: 3 },
  stopped: { card: "a1@1", requested: true, message: "I moved the timer" },
  asker: { agent: null, since: 4, on: "question", text: "Which timer?" },
  questions: [{ tool_use_id: "q1", agent: null, questions: [{ question: "Which timer?", options: [{ label: "Mine" }] }], answer: "open", turn: 1 }],
  stopped_waiting: [{ tool: "ExitPlanMode", input: { plan: "Move it" }, agent: null }],
  blocked_commands: [{ call: "c1", command: "curl example.com", cwd: project, reason: "It sends data", agent: null, at: 4, status: "blocked" }],
  turns: [
    { started_at: 1, prompt: "Faster redraw", message: "Done, all green", listed: [{ statement: "npm test -- timer", status: "failed" }], checks: [{ suite: "npm test -- timer", status: "failed" }], files: null },
    { started_at: 2, prompt: "And now?", message: null, listed: [], files: null },
  ],
  agents: [{ id: "w1", name: "reviewer", asked: "Read the timer closely", last_step: ran, result: "Looks fine to me" }, { id: "w2", name: "writer", asked: null, last_step: null, result: null }],
  transcript: { intention: "Reading the timer", responses: ["First I read it", "Then I moved it"], branch: "main" },
};
const savedSession = {
  ...session, pid: null, terminal: null,
  line: null, last_step: { tool: "Bash", detail: null, command: null },
  stopped: { card: "a1@1", requested: true, message: null },
  asker: { agent: null, since: 4, on: "question", text: null },
  questions: [], stopped_waiting: [],
  blocked_commands: [{ call: "c1", command: null, cwd: project, reason: null, agent: null, at: 4, status: "blocked" }],
  turns: [{ started_at: 1, prompt: "Faster redraw", message: null, listed: [], checks: [], files: null }, { started_at: 2, prompt: "And now?", message: null, listed: [], files: null }],
  agents: [{ id: "w1", name: "reviewer", asked: null, last_step: { tool: "Bash", detail: null, command: null }, result: null }, { id: "w2", name: "writer", asked: null, last_step: null, result: null }],
  transcript: { intention: null, responses: [], branch: "main" },
};
const bare = { id: "a2", project, turns: [], agents: [] };

const reply = (name, args, body, ok = true) => ({ kind: "reply", name, args, asked: 10, at: 12, ok, body });
const event = (name, data) => ({ kind: "event", name, at: 12, data });
const leftOut = (name) => ({ kind: "left-out", name, at: 12 });
const week = reply("map_week", { project, map: "{}" }, { parts: {}, areas_changed: 0 });
const refused = reply("map_history", { project, part: "math" }, "no such part", false);

test("a line is saved with only what the playable draws of the recorded project", () => {
  for (const [what, came, saved] of [
    ["a kept reply about the project", week, week],
    ["a refusal of a kept command", refused, refused],
    ["a kept reply about another project", reply("map_state", { project: other, fetch: true }, { project: other }), leftOut("map_state")],
    ["a kept reply that names no project", reply("map_state", {}, { project: other }), leftOut("map_state")],
    ["the project list", reply("projects", {}, [{ path: other, gone: false }, { path: project, gone: false }]), reply("projects", {}, [{ path: project, gone: false }])],
    ["the project list, as an event", event("projects", [{ path: other }, { path: project }]), event("projects", [{ path: project }])],
    ["the sessions", reply("sessions", {}, [{ ...session, project: other }, session, bare]), reply("sessions", {}, [savedSession, bare])],
    ["the sessions, as an event", event("sessions", [session, { ...bare, project: other }]), event("sessions", [savedSession])],
    ...["Edit", "Write", "MultiEdit", "NotebookEdit"].map((tool) => [{ ...bare, last_step: { ...edited, tool } }]).map((sessions) => ["the file a session is changing, which places it on the map", event("sessions", sessions), event("sessions", sessions)]),
    ["the sessions, refused", reply("sessions", {}, `cannot read ${other}`, false), leftOut("sessions")],
    ["the runs, which every project counts into, and what each was told and denied",
      reply("map_state", { project, fetch: false }, { project, runs: { paused: null, runs: [{ id: "r1", prompt: "Back the law", line: "Could not start", denials: ["Bash rm -r build"] }], total: { text: "$4.10" } } }),
      reply("map_state", { project, fetch: false }, { project, runs: { paused: null, runs: [], total: null } })],
    ["the week's links to GitHub",
      reply("map_week", { project }, { parts: { math: { lines: 3, commits: [{ sha: "ab", subject: "See https://github.com/sam/demo", pr: 5, url: "https://github.com/sam/demo/pull/5" }] } }, areas_changed: 1 }),
      reply("map_week", { project }, { parts: { math: { lines: 3, commits: [{ sha: "ab", subject: "See https://github.com/sam/demo", pr: 5, url: null }] } }, areas_changed: 1 })],
    ["the map's links to GitHub",
      reply("map_state", { project }, { project, ci: { status: "passed", run_url: "https://github.com/sam/demo/actions/runs/1" }, law_patches: [{ id: "p1", pr: 6, url: "https://github.com/sam/demo/pull/6" }, { id: "p2" }] }),
      reply("map_state", { project }, { project, ci: { status: "passed", run_url: null }, law_patches: [{ id: "p1", pr: 6, url: null }, { id: "p2" }] })],
    ["what a law's run wrote and said",
      reply("map_state", { project }, { project, ci: null, law_patches: [{ id: "p1", state: "rejected", guards: 7, text: "Orders stay", line: "npm test failed", diff: "+test", proof: { test: "orders", file: "a.ts", passed: "ok", failed: "no" } }] }),
      reply("map_state", { project }, { project, ci: null, law_patches: [{ id: "p1", state: "rejected", guards: 7, text: "Orders stay", line: null, diff: null, proof: null }] })],
    ["what gh and the failed run said",
      reply("map_state", { project }, { project, ci: { status: "broken", run_url: null, tail: "at /home/runner/a.ts", note: "gh: HTTP 404: https://api.github.com/repos/sam/demo" } }),
      reply("map_state", { project }, { project, ci: { status: "broken", run_url: null, tail: "", note: null } })],
    // Why? of a failed check of what landed names commits and git's own words (#1685).
    ["a map whose check of what landed failed",
      reply("map_state", { project }, { project, ci: null, landed_check: { state: "failed", means: "The map works", why: "Git could not read 1a2b3c4: fatal: /home/sam/demo", fix: "Run this", command: "git log main" } }),
      reply("map_state", { project }, { project, ci: null })],
    ["a map with no CI", reply("map_state", { project }, { project, ci: null }), reply("map_state", { project }, { project, ci: null })],
    ["a map that landed", event("map-landed", project), event("map-landed", project)],
    ["another project's map that landed", event("map-landed", other), leftOut("map-landed")],
    ["a part's catch-up, stored or still being written",
      reply("part_catch_up", { project, part: "math" }, { writing: true, fog: ["ab"], draft: { started: 3 } }), reply("part_catch_up", { project, part: "math" }, { writing: true, fog: ["ab"], draft: { started: 3 } })],
    ["another project's catch-up", reply("part_catch_up", { project: other, part: "math" }, null), leftOut("part_catch_up")],
    ["a catch-up as it grows", event("catch-up-draft", { project, draft: { started: 3 } }), event("catch-up-draft", { project, draft: { started: 3 } })],
    ["another project's catch-up as it grows", event("catch-up-draft", { project: other, draft: { started: 3 } }), leftOut("catch-up-draft")],
    ["how a catch-up's write ended", event("catch-up-ended", { project, part: "math", stored: null }), event("catch-up-ended", { project, part: "math", stored: null })],
    ["that a catch-up was read", reply("part_catch_up_done", { project, part: "math", fog: ["ab"] }, null), leftOut("part_catch_up_done")],
    ["the settings files", reply("settings_files", {}, { settings: "{}", keymap: null }), leftOut("settings_files")],
    ["a key on its way in", reply("set_api_key", { writer: "openai", key: "sk-1" }, null), leftOut("set_api_key")],
    ["a question an agent asks", event("ask", [{ tool_input: {} }]), leftOut("ask")],
    ["what a change has to ratify, which nothing draws", reply("pr_ratify", { project, number: 7 }, [{ sentence: "Orders stay" }]), leftOut("pr_ratify")],
    ["a change's review, which nothing draws", reply("pr_map_review", { project, number: 7 }, { words: "Fine" }), leftOut("pr_map_review")],
    ["a command the list doesn't know", reply("brand_new", { project }, { anything: 1 }), leftOut("brand_new")],
    ["a command named as an object's own member", reply("constructor", { project }, 1), leftOut("constructor")],
  ]) assert.deepEqual(asSaved(came, project), saved, what);
});

test("the walking tab sends nothing but reads", async () => {
  const explained = { stale: false, writing: false, quiet: false, chapters: ["Old orders"] };
  const ready = [{ number: 7, brief: explained }, { number: 8, brief: { ...explained, stale: true } }, { number: 9, brief: { ...explained, chapters: [] } }, { number: 10, brief: null }, { number: 11, brief: { ...explained, writing: true } }, { number: 12, brief: { ...explained, short: true } }];
  const sent = [];
  globalThis.window = {
    fetch: (url) => { sent.push(url.slice(5)); return Promise.resolve(Response.json(url === "/api/map_state" ? { ready, pr_consent: "on" } : "sent")); },
    demoTape: () => {},
  };
  tapReplies(replies);
  const ask = async (name, args) => (await window.fetch(`/api/${name}`, { method: "POST", body: JSON.stringify({ project, ...args }) })).json();
  assert.equal(await ask("pr_brief", { number: 7, full: true }), null, "before the map says that it is explained");
  await ask("map_state", { fetch: false });
  assert.deepEqual(sent.splice(0), ["map_state"]);
  for (const [name, args, goes, answer = null] of [
    ["map_history", { part: "math" }, true],
    ["pr_brief_stored", { number: 5, landed: "abc" }, true],
    // The free map, made step by step in memory.
    ["map_scan_edit", { map: "{}", edit: { kind: "off-files", files: ["a.json"] } }, true],
    ["map_scan_save", { choices: {} }, false],
    ["pr_brief", { number: 7, full: true }, true],
    // Each of these can start a write.
    ["pr_brief", { number: 7, full: true, press: true }, false],
    ["pr_brief", { number: 8, full: true }, false],
    ["pr_brief", { number: 9, full: true }, false],
    ["pr_brief", { number: 10, full: true }, false],
    ["pr_brief", { number: 11, full: true }, false],
    ["pr_brief", { number: 12, full: true }, false],
    ["pr_brief", { number: 5, full: true }, false],
    ["write_past_story", { number: 5, landed: "abc" }, false],
    ["part_catch_up", { part: "math" }, false],
    ["brief_chapter_done", { number: 7, chapter: 0 }, false],
    ["map_know", { part: "math" }, false],
    ["map_set_open", { zone: "back", open: true }, false],
    ["runs_resume", {}, false],
    ["brand_new", {}, false],
    ["ruled_out", { part: "math" }, false, []],
    ["pr_ratify", { number: 7 }, false, []],
    ["pr_map_review", { number: 7 }, false],
  ]) {
    assert.deepEqual(await ask(name, args), goes ? "sent" : answer, `${name} ${JSON.stringify(args)}`);
    assert.deepEqual(sent.splice(0), goes ? [name] : [], `${name} ${JSON.stringify(args)}`);
  }
});

test("the first tab says when it loses the connection, once, and when it is back", () => {
  for (const [what, walk, told] of [["the first tab", null, ["lost", "back", "lost", "closed"]], ["the walking tab", replies, []]]) {
    const handed = [];
    globalThis.window = { EventSource: class extends EventTarget { close() {} }, demoTape: (line) => handed.push(JSON.parse(line).kind) };
    tapEvents(walk);
    const stream = new window.EventSource("/events");
    // The browser says so at each try.
    for (const name of ["open", "error", "error", "open", "open", "error"]) stream.dispatchEvent(new Event(name));
    stream.close();
    assert.deepEqual(handed, told, what);
  }
});

test("a private string is found and named", () => {
  // Keys are put together here, so no scanner takes this file for a leak.
  const key = (...parts) => parts.join("");
  for (const [text, found, named = ["sam", "sams-mac"]] of [
    ["/Users/Shared/demo/excalidraw/src/App.tsx", null],
    ["Moved to /Users/Shared.", null],
    ["/Users/kim/work/app.ts", ["a home folder", "/Users/kim"]],
    ["cd /Users/SharedStuff", ["a home folder", "/Users/SharedStuff"]],
    ["-I/Users/kim/include", ["a home folder", "/Users/kim"]],
    ["see /home/kim/app.ts", ["a home folder", "/home/kim"]],
    ["src/home/index.ts", null],
    ["C:\\Users\\Kim Lee\\app.ts", ["a home folder", "\\Users\\Kim"]],
    ["write to kim.lee+x@example.co.uk now", ["an email", "kim.lee+x@example.co.uk"]],
    ["react@18.2.0 and logo@2x.png", null],
    ["git@github.com:demo/excalidraw.git", null],
    ["Sam moved it", ["this machine's user or host name", "Sam"]],
    ["_work_sam_app", ["this machine's user or host name", "sam"]],
    ["the same sample", null],
    ["on sams-mac.local", ["this machine's user or host name", "sams-mac"]],
    ["http://127.0.0.1:47800/?token=abc", ["a token", "token="]],
    ["the token is read", null],
    [key("ghp", "_abc123"), ["a key", "ghp_"]],
    [key("github", "_pat_11AB"), ["a key", "github_pat_"]],
    ...[
      ["sk-ant-", "api03"], ["sk-proj-", "a1"], ["sk-svcacct-", "a1"], ["sk-admin-", "a1"], ["sk-or-", "v1"], ["sk-", "a1".repeat(10)], ["sk_live_", "a1"], ["rk_live_", "a1"],
      ["gho_", "a1"], ["ghr_", "a1"], ["ghs_", "a1"], ["ghu_", "a1"], ["glpat-", "a1"], ["npm_", "a1".repeat(10)], ["hf_", "a1".repeat(10)], ["xoxb-", "1"], ["xapp-", "1"],
      ["AKIA", "IOSFODNN7EXAMPLE"], ["ASIA", "IOSFODNN7EXAMPLE"], ["AIza", "a1".repeat(10)], ["ya29.", "a1"], ["eyJ", "hbGciOiJIUzI1NiJ9.eyJzdWIiOjF9"],
    ].map(([starts, rest]) => [key(starts, rest), ["a key", starts]]),
    [key("-----BEGIN RSA ", "PRIVATE KEY-----"), ["a key", "-----BEGIN RSA PRIVATE KEY"]],
    ["task-antenna, sk-learn, npm_config_cache, hf_hub, AIza, eyJ, AKIA, ASIA1.", null],
  ]) assert.deepEqual(privateStrings(text, named), found ? [{ place: "", what: found[0], text: found[1] }] : [], text);

  assert.deepEqual(privateStrings({ body: [{ cwd: "/Users/kim" }, { count: 3, done: null }], groups: { "/Users/kim/a.ts": [] } }, []), [
    { place: ".body[0].cwd", what: "a home folder", text: "/Users/kim" },
    { place: ".groups (a name in it)", what: "a home folder", text: "/Users/kim" },
  ]);
});

test("a private string is found however it is packed", () => {
  const key = (...parts) => parts.join("");
  for (const [text, found, named = ["sam", "sams-mac"]] of [
    // In JSON that a string holds, a line break is a letter after a backslash.
    [String.raw`by\nkim`, ["this machine's user or host name", "kim"], ["kim"]],
    [String.raw`by\tsams-mac`, ["this machine's user or host name", "sams-mac"]],
    [String.raw`by\rkim`, ["this machine's user or host name", "kim"], ["kim"]],
    [String.raw`at\\n/home/kim`, ["a home folder", "/home/kim"]],
    [String.raw`at\u0020/home/kim`, ["a home folder", "/home/kim"]],
    [key("key\\n", "ghp", "_abc123"), ["a key", "ghp_"]],
    [String.raw`C:\new\sample`, null],
    ["file:%2F%2F%2FUsers%2Fkim%2Fa.ts", ["a home folder", "/Users/kim"]],
    ["to=kim%40example.com", ["an email", "kim@example.com"]],
    ["%2fhome%2fkim", ["a home folder", "/home/kim"]],
    ...["%0A", "%0d", "%09"].flatMap((gap) => [
      [`by${gap}sam`, ["this machine's user or host name", "sam"]],
      [`at${gap}/home/kim`, ["a home folder", "/home/kim"]],
      [key(gap, "ghp", "_abc123"), ["a key", "ghp_"]],
    ]),
    // Packed twice, by one way or by two.
    ["%252FUsers%252Fkim", ["a home folder", "/Users/kim"]],
    ["kim%2540example.com", ["an email", "kim@example.com"]],
    [String.raw`see\n%2FUsers%2Fkim`, ["a home folder", "/Users/kim"]],
    // What a further look would take for a line break.
    ["%5CUsers%5Cnora", ["a home folder", String.raw`\Users\nora`]],
    [String.raw`\/home\/kim\/a.ts`, ["a home folder", "/home/kim"]],
    ["\u001b[31msam\u001b[0m", ["this machine's user or host name", "sam"]],
    [String.raw`\u001b[1;31msam`, ["this machine's user or host name", "sam"]],
    ["100%25 of %2FUsers%2FShared%2Fdemo", null],
  ]) assert.deepEqual(privateStrings(text, named), found ? [{ place: "", what: found[0], text: found[1] }] : [], text);
});
