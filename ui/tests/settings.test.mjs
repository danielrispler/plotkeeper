// Settings and keymap (danielrispler/Falinks#524), run on the `tsc` output. Run: `npm test`.
import { test, mock } from "node:test";
import assert from "node:assert/strict";
import { writtenBy } from "./brief-writers.mjs";
import { fakeDocument, tauri } from "./dom.mjs";
import { initial, reload } from "../../dist/settings.js";

const calls = [];
// What `set_pr_briefs_auto` answers, set by the switch's tests.
/** @type {() => string | Promise<string>} */
let save = () => "{}";
tauri(calls, (command) => (command === "set_open_files_in" ? '{ "openFilesIn": "zed" }' : command === "set_pr_briefs_auto" ? save() : null));
globalThis.window.addEventListener = () => {};
globalThis.document = fakeDocument({ getElementById: () => document.createElement("div") });
const { switchboardSection } = await import("../../dist/switchboard.js");

test("missing files give the defaults", () => {
  const loaded = reload(initial, { settings: null, keymap: null });
  assert.deepEqual(loaded.settings.summaries, { model: "haiku", effort: "", on_open: false, writer: "claude" });
  assert.equal(loaded.keymap.get("Workspace").get("["), "studio::ToggleList");
  assert.deepEqual(loaded.errors, []);
});

// Chrome takes ⌘1 and ⌘2 to switch tabs and ⌘0 to reset its zoom (spec #658, user stories 25–27, 34).
test("the defaults leave Chrome's keys: [ toggles the list, ] the story, 0 fits the map", () => {
  const Workspace = reload(initial, { settings: null, keymap: null }).keymap.get("Workspace");
  assert.equal(Workspace.get("["), "studio::ToggleList");
  assert.equal(Workspace.get("]"), "studio::ToggleRail");
  assert.equal(Workspace.get("0"), "studio::FitMap");
  for (const old of ["cmd-1", "cmd-2", "cmd-0"]) assert.equal(Workspace.get(old), undefined, `${old} is still bound`);
});

test("a keymap.json that binds the old keys keeps them", () => {
  const keymap = `[{ "bindings": { "cmd-1": "studio::ToggleList", "cmd-2": "studio::ToggleRail", "cmd-0": "studio::FitMap" } }]`;
  const Workspace = reload(initial, { settings: null, keymap }).keymap.get("Workspace");
  assert.equal(Workspace.get("cmd-1"), "studio::ToggleList");
  assert.equal(Workspace.get("cmd-2"), "studio::ToggleRail");
  assert.equal(Workspace.get("cmd-0"), "studio::FitMap");
  // A rebound shortcut moves (`settings.ts`, readKeymap): the new defaults go.
  for (const moved of ["[", "]", "0"]) assert.equal(Workspace.get(moved), undefined, `${moved} is still bound`);
});

test("a Zed-style file, with comments and trailing commas, sets its keys and leaves the rest default", () => {
  const settings = `// Studio settings
  {
    "summaries": { "model": "sonnet", /* later */ },
  }`;
  const loaded = reload(initial, { settings, keymap: null });
  assert.deepEqual(loaded.settings.summaries, { model: "sonnet", effort: "", on_open: false, writer: "claude" });
  assert.deepEqual(loaded.errors, []);
});

test("the removed context_warning and notifications keys are ignored (#416)", () => {
  const old = reload(initial, { settings: `{ "context_warning": 50, "notifications": { "while_focused": true } }`, keymap: null });
  assert.deepEqual(old.errors, []);
  // @ts-expect-error the removed key is gone from `Settings`, and this checks it is gone from the value too
  assert.equal(old.settings.context_warning, undefined);
});

test("a string holding // or /* is not read as a comment", () => {
  const settings = `{ "summaries": { "model": "a//b/*c" } }`;
  assert.equal(reload(initial, { settings, keymap: null }).settings.summaries.model, "a//b/*c");
});

test("a key of the wrong type keeps its default", () => {
  const settings = `{ "summaries": { "model": 3, "on_open": "yes", "effort": "high" } }`;
  const loaded = reload(initial, { settings, keymap: null });
  assert.equal(loaded.settings.summaries.model, "haiku");
  assert.equal(loaded.settings.summaries.on_open, false);
  assert.deepEqual(loaded.errors, ["settings.json: summaries.model: expected a string", "settings.json: summaries.on_open: expected a boolean"]);
  // The other keys still apply.
  assert.equal(loaded.settings.summaries.effort, "high");
});

test("a broken file keeps the last good settings and reports the error", () => {
  const good = reload(initial, { settings: `{ "summaries": { "model": "sonnet" } }`, keymap: `[{ "bindings": { "cmd-l": "studio::ToggleList" } }]` });
  const broken = reload(good, { settings: `{ "summaries": { "model": "opus" }, `, keymap: `[{ "bindings": ` });
  assert.equal(broken.settings.summaries.model, "sonnet");
  assert.equal(broken.keymap.get("Workspace").get("cmd-l"), "studio::ToggleList");
  assert.equal(broken.errors.length, 2);
  assert.match(broken.errors[0], /^settings\.json: /);
  assert.match(broken.errors[1], /^keymap\.json: /);
  // Fixed again: the error goes.
  assert.deepEqual(reload(broken, { settings: `{}`, keymap: `[]` }).errors, []);
});

test("a later entry's rebind keeps the keys an earlier entry bound", () => {
  const keymap = `[
    { "bindings": { "cmd-1": "studio::ToggleRail" } },
    { "bindings": { "cmd-l": "studio::ToggleList" } },
  ]`;
  const Workspace = reload(initial, { settings: null, keymap }).keymap.get("Workspace");
  assert.equal(Workspace.get("cmd-1"), "studio::ToggleRail");
  assert.equal(Workspace.get("cmd-l"), "studio::ToggleList");
  assert.equal(Workspace.get("]"), undefined);
});

test("a key that is not a keystroke is reported and the rest of the keymap stays", () => {
  const keymap = `[{ "bindings": { "": "studio::Dismiss", "cmd-l": "studio::ToggleList" } }]`;
  const loaded = reload(initial, { settings: null, keymap });
  assert.deepEqual(loaded.errors, [`keymap.json: "" is not a keystroke`]);
  assert.equal(loaded.keymap.get("Workspace").get("cmd-l"), "studio::ToggleList");
  // The skipped binding does not move Dismiss off its default key.
  assert.equal(loaded.keymap.get("Workspace").get("escape"), "studio::Dismiss");
});

test("a file of the wrong shape is reported", () => {
  const loaded = reload(initial, { settings: `[]`, keymap: `{}` });
  assert.equal(loaded.errors.length, 2);
  assert.equal(loaded.settings.summaries.model, "haiku");
});

test("the check lists are commands per project folder, none by default, and anything else is reported (danielrispler/plotkeeper#112)", () => {
  assert.deepEqual(reload(initial, { settings: null, keymap: null }).settings.checks, {});
  const set = reload(initial, { settings: `{ "checks": { "/work/app": ["make verify", "npm run check"] } }`, keymap: null });
  assert.deepEqual(set.settings.checks, { "/work/app": ["make verify", "npm run check"] });
  const wrong = reload(initial, { settings: `{ "checks": { "/a": "make", "/b": ["ok"] } }`, keymap: null });
  assert.deepEqual(wrong.settings.checks, { "/b": ["ok"] });
  assert.deepEqual(wrong.errors, ["settings.json: checks./a: expected an array of strings"]);
  assert.deepEqual(reload(initial, { settings: `{ "checks": [] }`, keymap: null }).errors.length, 1);
});

test("summaries.writer chooses agy, codex, copilot, cursor, anthropic or openai, defaults to claude, and a name that is none of them is reported", () => {
  const read = (summaries) => reload(initial, { settings: `{ "summaries": ${summaries} }`, keymap: null });
  assert.equal(read(`{ "writer": "agy" }`).settings.summaries.writer, "agy");
  assert.equal(read(`{ "writer": "codex" }`).settings.summaries.writer, "codex");
  assert.equal(read(`{ "writer": "copilot" }`).settings.summaries.writer, "copilot");
  assert.equal(read(`{ "writer": "cursor" }`).settings.summaries.writer, "cursor");
  // The API-key writer, which a passed Test of it saves (#366).
  assert.equal(read(`{ "writer": "anthropic" }`).settings.summaries.writer, "anthropic");
  assert.equal(read(`{ "writer": "openai" }`).settings.summaries.writer, "openai");
  assert.equal(read(`{}`).settings.summaries.writer, "claude");
  const bad = read(`{ "writer": "opencode" }`);
  assert.equal(bad.settings.summaries.writer, "claude");
  assert.equal(bad.errors.length, 1);
});

test("explanations are on by default, read from the file, and a wrong type is reported and keeps them on (#522)", () => {
  assert.equal(reload(initial, { settings: null, keymap: null }).settings.explanations, true);
  assert.equal(reload(initial, { settings: `{ "explanations": false }`, keymap: null }).settings.explanations, false);
  const wrong = reload(initial, { settings: `{ "explanations": "no" }`, keymap: null });
  assert.equal(wrong.settings.explanations, true);
  assert.deepEqual(wrong.errors, ["settings.json: explanations: expected a boolean"]);
});

test("tips are on by default, `\"tips\": false` turns them off, and a wrong type is reported (#523)", () => {
  assert.equal(reload(initial, { settings: null, keymap: null }).settings.tips, true);
  assert.equal(reload(initial, { settings: `{ "tips": false }`, keymap: null }).settings.tips, false);
  const wrong = reload(initial, { settings: `{ "tips": "no" }`, keymap: null });
  assert.equal(wrong.settings.tips, true);
  assert.deepEqual(wrong.errors, ["settings.json: tips: expected a boolean"]);
});

// #548: contexts, keystrokes and action names come from the file, so none of them may reach what every object inherits.
test("__proto__, constructor and toString in a keymap are ordinary names and leave Object.prototype untouched", async () => {
  const { bound } = await import("../../dist/keys.js");
  const cmd = (n) => ({ key: n, code: `Digit${n}`, metaKey: true, ctrlKey: false, altKey: false, shiftKey: false });
  const keymap = `[
    { "context": "__proto__", "bindings": { "cmd-9": "studio::ToggleList" } },
    { "context": "constructor", "bindings": { "cmd-9": "studio::ToggleRail" } },
    { "bindings": { "cmd-8": "constructor", "cmd-7": "toString", "cmd-6": "__proto__", "cmd-5": ["toString", "1"] } }
  ]`;
  let loaded;
  let leaked;
  try {
    loaded = reload(initial, { settings: null, keymap });
    leaked = Object.keys(Object.getOwnPropertyDescriptors(Object.prototype)).filter((name) => name.startsWith("cmd-"));
  } finally {
    for (const name of Object.keys(Object.prototype)) delete Object.prototype[name];
  }
  assert.deepEqual(leaked, [], "a context named __proto__ wrote its keys onto every object");
  assert.deepEqual(loaded.errors, []);
  assert.equal(bound(loaded.keymap, "Workspace", cmd("8")), "constructor");
  assert.equal(bound(loaded.keymap, "Workspace", cmd("7")), "toString");
  assert.equal(bound(loaded.keymap, "Workspace", cmd("6")), "__proto__");
  assert.deepEqual(bound(loaded.keymap, "Workspace", cmd("5")), ["toString", "1"]);
  // Contexts of those names are contexts like any other.
  assert.equal(bound(loaded.keymap, "__proto__", cmd("9")), "studio::ToggleList");
  assert.equal(bound(loaded.keymap, "constructor", cmd("9")), "studio::ToggleRail");
  assert.equal(bound(loaded.keymap, "toString", cmd("9")), undefined);
  assert.equal(loaded.keymap.get("Workspace").get("["), "studio::ToggleList", "the defaults stay");
});

test("openFilesIn is auto by default, the file's value when it is one of the editors, and a bad one is reported", () => {
  const read = (openFilesIn) => reload(initial, { settings: openFilesIn === undefined ? null : `{ "openFilesIn": ${JSON.stringify(openFilesIn)} }`, keymap: null });
  for (const [given, want, errors] of [[undefined, "auto", 0], ["zed", "zed", 0], ["jetbrains", "jetbrains", 0], ["emacs", "auto", 1], [3, "auto", 1]]) {
    const loaded = read(given);
    assert.equal(loaded.settings.openFilesIn, want, `${given}`);
    assert.equal(loaded.errors.length, errors, `${given}`);
    if (errors) assert.match(loaded.errors[0], /openFilesIn: expected "auto", "zed", "cursor", "vscode" or "jetbrains"/, `${given}`);
  }
});

test("plan is unknown and not confirmed by default, the file's kind and confirmed, and a malformed one reads as unknown and is reported (#1060)", () => {
  const read = (plan) => reload(initial, { settings: plan === undefined ? null : `{ "plan": ${JSON.stringify(plan)} }`, keymap: null });
  const unknown = { kind: "unknown", confirmed: false };
  for (const [given, want, errors] of [
    [undefined, unknown, 0],
    [{ kind: "pro" }, { kind: "pro", confirmed: false }, 0],
    [{ kind: "max", confirmed: false }, { kind: "max", confirmed: false }, 0],
    [{ kind: "ultra", confirmed: true }, { kind: "ultra", confirmed: true }, 0],
    [{ kind: "api", confirmed: true }, { kind: "api", confirmed: true }, 0],
    [{ kind: "unknown", confirmed: true }, { kind: "unknown", confirmed: true }, 0],
    ["max", unknown, 1],
    [{ kind: "gold", confirmed: true }, unknown, 1],
    [{ confirmed: true }, unknown, 1],
    [{ kind: "max", confirmed: "yes" }, unknown, 1],
  ]) {
    const loaded = read(given);
    assert.deepEqual(loaded.settings.plan, want, JSON.stringify(given));
    assert.equal(loaded.errors.length, errors, JSON.stringify(given));
    if (errors) assert.match(loaded.errors[0], /plan: expected \{ "kind": "pro", "max", "ultra", "api" or "unknown", "confirmed": a boolean \}/, JSON.stringify(given));
  }
});

const descend = (node, found = []) => {
  found.push(node);
  for (const child of node.childNodes ?? []) descend(child, found);
  return found;
};
const within = (node, tag) => descend(node).filter((n) => n.tag === tag);

test("the Switchboard section's select shows the saved editor and saves a pick through set_open_files_in", async () => {
  calls.length = 0;
  const saved = [];
  const section = switchboardSection({ who: () => null, onWho() {}, named: () => [], refresh: async () => {}, openFilesIn: () => "cursor", answer: () => null, onMap() {}, reload: async () => {}, texts: () => ({ settings: "TEXT", keymap: null }), saved: (text) => saved.push(text) });
  const [pick] = within(section, "select");
  assert.equal(pick.value, "cursor");
  assert.deepEqual(within(pick, "option").map((o) => o.textContent), ["Automatic", "Zed", "Cursor", "VS Code", "JetBrains IDE"]);
  pick.value = "zed";
  pick.listeners.change();
  await new Promise((done) => setImmediate(done));
  assert.deepEqual(calls, [["set_open_files_in", { value: "zed", expected: "TEXT" }]]);
  assert.deepEqual(saved, ['{ "openFilesIn": "zed" }']);
});

test("the status-line snippet is shown; its Copy copies it and says Copied or Copy failed in a status region beside the button, each repeat told apart, and clears it after a moment", async () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  let refuse = false;
  const written = [];
  const writeText = (words) => (refuse ? Promise.reject(new Error("denied")) : Promise.resolve(void written.push(words)));
  Object.defineProperty(globalThis, "navigator", { value: { clipboard: { writeText } }, configurable: true });
  const section = switchboardSection({ who: () => null, onWho() {}, named: () => [], refresh: async () => {}, openFilesIn: () => "auto", answer: () => null, onMap() {}, reload: async () => {}, texts: () => ({ settings: null, keymap: null }), saved: () => {} });
  const snippet = '"statusLine": { "type": "command", "command": "plotkeeper statusline" }';
  assert.ok(descend(section).some((n) => n.textContent === snippet), "the snippet is on show");
  assert.match(section.textContent, /Claude Code only\. It replaces a status line you already have; to keep yours, call both from one script\./);
  const copy = within(section, "button").find((b) => b.textContent === "Copy");
  const status = descend(section).find((n) => n.className === "switchboard-said" && n.getAttribute("role") === "status");
  assert.ok(status, "a role=status region is in the section");
  assert.ok(!descend(copy).includes(status), "the region is outside the button");
  assert.equal(status.textContent, "");
  const settle = () => new Promise((done) => setImmediate(done));
  copy.listeners.click();
  await settle();
  assert.equal(status.textContent, "Copied");
  assert.deepEqual(written, [snippet]);
  mock.timers.tick(2000);
  assert.equal(status.textContent, "");
  // VoiceOver skips a message equal to the region's last one, so repeats alternate with a no-break space.
  for (const want of ["Copied\u00A0", "Copied"]) {
    copy.listeners.click();
    await settle();
    assert.equal(status.textContent, want);
  }
  mock.timers.tick(2000);
  refuse = true;
  copy.listeners.click();
  await settle();
  assert.equal(status.textContent, "Copy failed");
  assert.equal(copy.disabled ?? false, false, "the button stays enabled");
  mock.timers.reset();
});

// The automatic-explanations switch over a map state the test moves: the project shown and its answer, `redraw` as each draw of the map.
// `now`: who the server says gets the code, which the page reads at `refresh`.
function autoSwitch(shown, writers = writtenBy("claude", undefined, "claude")) {
  const draws = [];
  const hear = [];
  const map = { shown, now: writers, reloads: 0, saved: [] };
  const section = switchboardSection({
    who: () => writers,
    onWho: (run) => hear.push(run),
    named: () => [...new Set([writers.by.kind, ...(writers.reviewer ? [writers.reviewer.kind] : [])])],
    refresh: () => {
      writers = map.now;
      for (const run of hear) run();
      return Promise.resolve();
    },
    openFilesIn: () => "auto",
    answer: () => map.shown,
    onMap: (run) => draws.push(run),
    reload: async () => void map.reloads++,
    texts: () => ({ settings: "TEXT", keymap: null }),
    saved: (text) => map.saved.push(text),
  });
  const [box] = within(section, "input");
  const [label] = within(section, "label").filter((n) => descend(n).includes(box));
  const status = within(section, "p").find((n) => n.getAttribute("role") === "status");
  return Object.assign(map, {
    section,
    box,
    says: () => status?.textContent ?? "",
    name: () => label.textContent,
    unavailable: () => box.disabled,
    redraw(next) {
      map.shown = next;
      for (const run of draws) run();
    },
    press(on) {
      box.checked = on;
      box.listeners.change();
    },
  });
}
const shownAs = (folder, consent, reviews = true) => ({ project: `/w/${folder}`, name: folder, consent, reviews });
const soon = () => new Promise((done) => setImmediate(done));

test("the automatic-explanations switch names the project whose map shows, is on only for \"on\", and follows every draw of the map", () => {
  const map = autoSwitch(shownAs("app", "ask"));
  /** @type {[ReturnType<typeof shownAs> | null, string, boolean, boolean, RegExp][]} */
  const rows = [
    [shownAs("app", "ask"), "Explain PRs automatically in app", false, false, /^$/],
    // An answer given in the PR panel or another tab.
    [shownAs("app", "on"), "Explain PRs automatically in app", true, false, /^$/],
    [shownAs("app", "off"), "Explain PRs automatically in app", false, false, /^$/],
    // Its yes was for the writer before this one.
    [shownAs("app", "again", false), "Explain PRs automatically in app", false, false, /^You changed who writes explanations\. Nothing runs by itself here until you say yes\.$/],
    // Its yes did not name who checks the map's text.
    [shownAs("app", "on", false), "Explain PRs automatically in app", true, false, /^Claude Code does not check the map's text by itself here: your yes did not name it\. To ask it too, turn this off and on\.$/],
    // Another project.
    [shownAs("site", "on"), "Explain PRs automatically in site", true, false, /^$/],
    [shownAs("new", null), "Explain PRs automatically in new", false, true, /Reading the map/],
    [null, "Explain PRs automatically", false, true, /Open a map first/],
  ];
  for (const [shown, name, checked, unavailable, says] of rows) {
    map.redraw(shown);
    const row = JSON.stringify(shown);
    assert.deepEqual([map.name(), map.box.checked, map.unavailable()], [name, checked, unavailable], row);
    assert.match(map.says(), says, row);
  }
});

test("the switch's help says what automatic covers, the read-only copy of the files included, and links the policy", () => {
  const map = autoSwitch(shownAs("app", "ask"));
  const help = within(map.section, "p").find((n) => n.id === "pr-briefs-auto-help");
  for (const covered of [/whoever wrote/, /after each push/, /linked issue/, /64 KB of its diff/, /your map/, /It uses your Claude Code login: your plan's limits, or your API credit\. /, /read-only copy of the project's files/])
    assert.match(help.textContent, covered);
  assert.doesNotMatch(help.textContent, /subscription/);
  assert.doesNotMatch(help.textContent, /and it goes to/, "one company, said once");
  const codex = within(autoSwitch(shownAs("app", "ask"), writtenBy("codex", undefined, "claude")).section, "p").find((n) => n.id === "pr-briefs-auto-help");
  assert.match(codex.textContent, /Sends Codex the PR's description.* They go to OpenAI\. It uses your Codex login and its limits\. /);
  assert.match(codex.textContent, /Claude Code also gets a read-only copy of the project's files to check it, and it goes to the provider your Claude Code uses, normally Anthropic\. /);
  const alone = within(autoSwitch(shownAs("app", "ask"), writtenBy("codex", ["codex"])).section, "p").find((n) => n.id === "pr-briefs-auto-help");
  assert.doesNotMatch(alone.textContent, /read-only copy/, "nobody checks the map's text here");
  assert.ok(descend(help).some((n) => n.href === "https://plotkeeper.dev/privacy.html"));
  assert.ok(map.box.getAttribute("aria-describedby").split(" ").includes(help.id));
});

test("a press saves the shown project's own answer, holds it through a project change until saved, and a press with no map saves nothing", async () => {
  calls.length = 0;
  let finish;
  save = () => new Promise((done) => (finish = done));
  const map = autoSwitch(shownAs("app", "ask"), writtenBy("codex", undefined, "claude"));
  map.press(true);
  assert.deepEqual(calls, [["set_pr_briefs_auto", { project: "/w/app", on: true, named: ["codex", "claude"], expected: "TEXT" }]]);
  // A second press while saving does nothing.
  map.press(false);
  assert.deepEqual([calls.length, map.box.checked], [1, true]);
  // Another map shows meanwhile: the switch is that project's, and the save stays the first one's.
  map.redraw(shownAs("site", "off"));
  assert.deepEqual([map.box.checked, map.unavailable()], [false, false]);
  map.redraw(shownAs("app", "ask"));
  assert.equal(map.box.checked, true, "back on the saving project, the press still shows");
  finish("SAVED");
  map.shown = shownAs("app", "on");
  await soon();
  assert.deepEqual([map.saved, map.reloads, map.box.checked, map.says()], [["SAVED"], 1, true, ""]);
  calls.length = 0;
  map.redraw(null);
  map.press(true);
  assert.deepEqual([calls, map.box.checked], [[], false]);
});

test("a failed save puts the switch back and says why, naming its project, until the map shown changes", async () => {
  calls.length = 0;
  let fail;
  save = () => new Promise((_, refused) => (fail = refused));
  const map = autoSwitch(shownAs("app", "ask"));
  map.press(true);
  map.redraw(shownAs("site", "on"));
  fail(new Error("settings.json changed on disk"));
  await soon();
  assert.match(map.says(), /Not saved for app: settings\.json changed on disk/);
  assert.equal(map.box.checked, true, "site's own answer, not the failed one");
  map.redraw(shownAs("app", "ask"));
  assert.deepEqual([map.box.checked, map.says()], [false, ""]);
  // Failed with its own map still shown.
  map.press(true);
  fail(new Error("disk full"));
  await soon();
  assert.match(map.says(), /Not saved for app: disk full/);
  assert.equal(map.box.checked, false);
  map.redraw(shownAs("app", "ask"));
  assert.match(map.says(), /disk full/, "a redraw of the same map keeps the reason");
  assert.equal(calls.length, 2);
  // Refused as Claude Code, which checked the map's text, is gone: the words and the next press name who gets the code now.
  const who = autoSwitch(shownAs("app", "ask"), writtenBy("codex", undefined, "claude"));
  const help = () => within(who.section, "p").find((n) => n.id === "pr-briefs-auto-help").textContent;
  assert.match(help(), /Claude Code also gets/);
  who.now = writtenBy("codex", ["codex"]);
  who.press(true);
  fail(new Error("it named Codex and Claude Code, and now Codex would get the code"));
  await soon();
  assert.doesNotMatch(help(), /Claude Code/);
  assert.match(who.says(), /Not saved for app: it named Codex and Claude Code/);
  who.press(true);
  assert.deepEqual(calls.slice(-2).map(([, args]) => args.named), [["codex", "claude"], ["codex"]]);
});
