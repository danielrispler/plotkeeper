// The writer section (spec #320, ticket #363): the writers found, the choice preset, each Test outcome and the gate, run on the
// `tsc` output. The list itself comes from the login shell's `command -v` (`understanding/tests/contract.rs` fakes its PATH).
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeDocument, Field, tauri } from "./dom.mjs";
import { planLine, briefsLine, choiceOptions, keyLine, keySet, preset, testLine } from "../../dist/writers.js";

const claude = (found) => ({ kind: "claude", name: "Claude", found, models: ["haiku", "sonnet", "opus", "fable"], efforts: ["", "low", "medium", "high"] });
const agy = (found) => ({ kind: "agy", name: "Antigravity", found, models: ["gemini-4-neon-low", "gemini-4-neon-high"], efforts: [] });
const copilot = (found) => ({ kind: "copilot", name: "Copilot", found, models: ["claude-haiku-4.5", "gpt-6-astra"], efforts: [] });
const cursor = (found) => ({ kind: "cursor", name: "Cursor", found, models: ["auto", "gpt-5.6-luna"], efforts: [] });
const codex = (found) => ({ kind: "codex", name: "Codex", found, models: ["gpt-6-luna", "gpt-5.6-luna"], efforts: ["", "low", "medium", "high"] });
const anthropic = (found) => ({ kind: "anthropic", name: "Anthropic API key", found, models: ["claude-haiku-5-5", "claude-sonnet-5-5", "claude-opus-5-5"], efforts: ["", "low", "medium", "high"] });
const openai = (found) => ({ kind: "openai", name: "OpenAI-compatible API", found, models: ["gpt-6-luna", "gpt-5.6-luna", "gpt-5.6-terra"], efforts: ["", "low", "medium", "high"] });
// `keys`: the API-key writers whose key is set, by default the Anthropic one when it is found; `base_url`: the OpenAI-compatible
// writer's, when one is set; `key_store`: where the server keeps the keys (#510).
const list = (writers, summaries_on = false, briefs = true, keys = writers.filter((w) => w.kind === "anthropic" && w.found).map((w) => w.kind), base_url = null, key_store = "the macOS Keychain") =>
  ({ writers, summaries_on, briefs, keys, base_url, key_store });
/** @param {import("../../dist/types.js").WriterKind} [writer] */
const settings = (writer = "claude", model = "haiku", effort = "") => ({ model, effort, on_open: false, writer });

test("the list shows every writer, and one that was not found cannot be picked", () => {
  const options = choiceOptions(list([claude(false), agy(true)]));
  assert.deepEqual(options.map((o) => [o.kind, o.label, o.disabled]), [["claude", "Claude (not found)", true], ["agy", "Antigravity", false]]);
  const windows = choiceOptions(list([{ ...claude(false), reason: "Install Claude Code's native build (claude.exe)." }, { ...agy(false), reason: "not on native Windows yet" }]));
  assert.deepEqual(windows.map((o) => [o.label, o.disabled]), [["Claude (Install Claude Code's native build (claude.exe).)", true], ["Antigravity (not on native Windows yet)", true]]);
});

test("unconfigured, the choice is preset to the first writer found, in order, at its first model", () => {
  assert.deepEqual(preset(list([claude(true), agy(true)]), settings()), { writer: "claude", model: "haiku", effort: "" });
  assert.deepEqual(preset(list([claude(false), agy(true)]), settings()), { writer: "agy", model: "gemini-4-neon-low", effort: "" });
  // None found: still the first, so Test can say why.
  assert.deepEqual(preset(list([claude(false), agy(false)]), settings()).writer, "claude");
});

test("with summaries on, the choice is the writer that writes now, with its model and effort", () => {
  assert.deepEqual(preset(list([claude(true), agy(true)], true), settings("agy", "gemini-4-neon-high")), { writer: "agy", model: "gemini-4-neon-high", effort: "" });
  assert.deepEqual(preset(list([claude(true), agy(true)], true), settings("claude", "claude-opus-5-5", "low")), { writer: "claude", model: "claude-opus-5-5", effort: "low" });
  // A model agy does not take is its first one, as the writer reads it.
  assert.deepEqual(preset(list([claude(true), agy(true)], true), settings("agy", "haiku", "low")), { writer: "agy", model: "gemini-4-neon-low", effort: "" });
});

test("Codex is listed and picked as the others are, and a model it does not take is its first", () => {
  const options = choiceOptions(list([claude(false), agy(false), codex(true)]));
  assert.deepEqual(options.map((o) => [o.kind, o.label, o.disabled]), [["claude", "Claude (not found)", true], ["agy", "Antigravity (not found)", true], ["codex", "Codex", false]]);
  assert.deepEqual(preset(list([claude(false), agy(false), codex(true)]), settings()), { writer: "codex", model: "gpt-6-luna", effort: "" });
  assert.deepEqual(preset(list([claude(true), codex(true)], true), settings("codex", "haiku", "low")), { writer: "codex", model: "gpt-6-luna", effort: "low" });
  assert.deepEqual(preset(list([claude(true), codex(true)], true), settings("codex", "gpt-5.6-luna", "high")), { writer: "codex", model: "gpt-5.6-luna", effort: "high" });
});

test("Copilot and Cursor are listed and picked as the others are, and a model either does not take is its first", () => {
  const writers = [claude(false), agy(false), codex(false), copilot(true), cursor(true)];
  assert.deepEqual(choiceOptions(list(writers)).map((o) => [o.kind, o.label, o.disabled]).slice(3), [["copilot", "Copilot", false], ["cursor", "Cursor", false]]);
  assert.deepEqual(preset(list(writers), settings()), { writer: "copilot", model: "claude-haiku-4.5", effort: "" });
  assert.deepEqual(preset(list([claude(false), cursor(true)]), settings()), { writer: "cursor", model: "auto", effort: "" });
  // Neither takes an effort, so a saved one is dropped.
  assert.deepEqual(preset(list(writers, true), settings("cursor", "haiku", "low")), { writer: "cursor", model: "auto", effort: "" });
  assert.deepEqual(preset(list(writers, true), settings("copilot", "gpt-6-astra", "")), { writer: "copilot", model: "gpt-6-astra", effort: "" });
});

test("each Test outcome is its line, passed or failed", () => {
  assert.deepEqual(testLine({ outcome: "passed", line: "Passed: `agy` answered. Summaries are written with it.", settings: "{}" }), { passed: true, text: "Passed: `agy` answered. Summaries are written with it." });
  for (const outcome of /** @type {import("../../dist/types.js").WriterTest["outcome"][]} */ (["not_logged_in", "quota", "timeout", "not_installed", "empty", "other"])) {
    const line = testLine({ outcome, line: "`claude` is not logged in. Run `claude` in a terminal and log in with /login.", settings: null });
    assert.equal(line.passed, false, outcome);
    assert.match(line.text, /^Failed: /, outcome);
  }
});

test("without claude, briefs need Claude", () => {
  assert.match(briefsLine(list([claude(false), agy(true)], true, false)), /briefs need Claude/);
  assert.equal(briefsLine(list([claude(true)], true, true)), null);
  const reason = "Install Claude Code's native build (claude.exe).";
  const windows = briefsLine(list([{ ...claude(false), reason }], false, false));
  assert.ok(windows?.includes(reason));
  assert.match(windows ?? "", /restart plotkeeper/i);
});

test("the API key: not set, it is listed but cannot be picked, and the key row says so", () => {
  const unset = list([anthropic(false), claude(true), agy(true)]);
  assert.deepEqual(choiceOptions(unset)[0], { kind: "anthropic", label: "Anthropic API key (not set)", disabled: true });
  assert.equal(keySet(unset), false);
  assert.match(keyLine(unset), /not set/);
  assert.equal(preset(unset, settings()).writer, "claude");
});

test("the API key set comes first in the preset order, and the key row says it is set without showing it", () => {
  const set = list([anthropic(true), claude(true), agy(true)]);
  assert.equal(keySet(set), true);
  assert.match(keyLine(set), /: set, kept in the macOS Keychain/);
  // On Linux, the row names the store the server keeps it in (#510).
  const linux = list([anthropic(true), openai(true)], false, true, ["anthropic", "openai"], null, "the Secret Service");
  assert.equal(keyLine(linux), "Anthropic API key: set, kept in the Secret Service.");
  assert.match(keyLine(linux, "openai"), /key: set, kept in the Secret Service\.$/);
  assert.deepEqual(preset(set, settings()), { writer: "anthropic", model: "claude-haiku-5-5", effort: "" });
  // A Test of the Anthropic writer reads as any writer's.
  assert.deepEqual(testLine({ outcome: "not_logged_in", line: "`anthropic` has no working API key. Add or replace the API key in Settings, under the gear at the top of the page.", settings: null }).passed, false);
});

test("the OpenAI-compatible API: with no base URL and no key it is listed but cannot be picked", () => {
  const unset = list([anthropic(false), openai(false), claude(true)]);
  assert.deepEqual(choiceOptions(unset)[1], { kind: "openai", label: "OpenAI-compatible API (not set)", disabled: true });
  assert.equal(keySet(unset, "openai"), false);
  assert.match(keyLine(unset, "openai"), /not set/);
});

test("a local endpoint with no key is set by its base URL alone, comes before Claude in the preset, and the row names it", () => {
  const ollama = list([anthropic(false), openai(true), claude(true)], false, true, [], "http://localhost:11434/v1");
  assert.equal(keySet(ollama, "openai"), false);
  assert.match(keyLine(ollama, "openai"), /http:\/\/localhost:11434\/v1.*no key/);
  assert.deepEqual(preset(ollama, settings()), { writer: "openai", model: "gpt-6-luna", effort: "" });
  // With a key and no base URL, it is OpenAI's own.
  const keyed = list([anthropic(false), openai(true), claude(true)], false, true, ["openai"]);
  assert.match(keyLine(keyed, "openai"), /api\.openai\.com.*key: set, kept in the macOS Keychain/);
  // The Anthropic row reads only its own key.
  assert.equal(keySet(keyed, "anthropic"), false);
});

test("the OpenAI-compatible writer takes any model id the endpoint serves, but another writer's alias is its first", () => {
  const on = list([openai(true), claude(true)], true, true, [], "http://localhost:11434/v1");
  assert.deepEqual(preset(on, settings("openai", "llama3.2", "")), { writer: "openai", model: "llama3.2", effort: "" });
  assert.deepEqual(preset(on, settings("openai", "openai/gpt-6-luna", "low")), { writer: "openai", model: "openai/gpt-6-luna", effort: "low" });
  assert.deepEqual(preset(on, settings("openai", "haiku", "")), { writer: "openai", model: "gpt-6-luna", effort: "" });
});

// #387: the section lives in the Settings panel (spec #380, "The left panel"), so the top bar keeps no "Writer" entry.
test("the top bar has no Writer entry: the section is in the Settings panel", async () => {
  const { readFileSync } = await import("node:fs");
  const page = readFileSync(new URL("../index.html", import.meta.url), "utf8");
  const bar = page.slice(page.indexOf('<header class="top"'), page.indexOf("</header>"));
  assert.ok(bar.length > 0, "the top bar is found");
  assert.doesNotMatch(bar, />Writer</);
  assert.doesNotMatch(bar, /id="writers"/);
});

// Failed reads and runs (spec #1035, "Errors and loading"): each says so where its answer would be, so "Looking for writers…" never stays
// for good and a Test or Remove key never ends without a word. Drawn into the Settings panel's box on the tests' small DOM.
const later = () => new Promise((resolve) => setImmediate(resolve));
const under = (node, tag, id) => node.find(tag).find((one) => one.id === id);
const lineOf = (node) => node.find("p").map((one) => one.text).join("\n");

/**
 * @param {(command: string, args?: any) => unknown} reply
 * @param {() => import("../../dist/types.js").Plan} [plan]
 */
async function section(reply, plan = () => ({ kind: "unknown", confirmed: false })) {
  const calls = [];
  tauri(calls, reply);
  // The window's listeners, so a test can send it the page's `settings` event, as a save from anywhere does.
  const heard = {};
  const addEventListener = (name, run) => {
    heard[name] ??= [];
    heard[name].push(run);
  };
  Object.assign(globalThis.window, { dispatchEvent: () => true, addEventListener, removeEventListener() {} });
  /** @type {any} */
  const Dialog = class Dialog extends Field {};
  globalThis.HTMLDialogElement = Dialog;
  const form = { onsubmit: null };
  const dialog = Object.assign(new Dialog("dialog"), { open: false, querySelector: () => form, showModal: () => (dialog.open = true) });
  globalThis.document = fakeDocument({ visibilityState: "visible", hasFocus: () => true, getElementById: (id) => (id === "confirm-dialog" ? dialog : new Field("div")) }, Field);
  const { startWriters, writersIn } = await import("../../dist/writers.js");
  /** @type {import("../../dist/types.js").WriterKind} */
  const kind = "claude";
  const settings = { model: "haiku", effort: "", on_open: false, writer: kind };
  startWriters({ summaries: () => settings, gate() {}, plan, saved() {}, openFilesIn: () => "auto", answer: () => null, onMap() {}, reload: async () => {}, texts: () => ({ settings: "{}", keymap: null }) });
  const box = new Field("div");
  writersIn(box);
  const fire = (name) => (heard[name] ?? []).forEach((run) => run());
  return { box, calls, confirm: () => form.onsubmit({ submitter: { value: "confirm" } }), dialog, fire };
}

test("a writer list that could not be read says so with Try again, and Try again reads it again", async () => {
  let asked = 0;
  const { box } = await section((command) => {
    if (command !== "writers") return null;
    if (asked++ === 0) throw new Error("connection refused");
    return list([claude(true)]);
  });
  await later();
  const failed = box.find("p").find((one) => one.getAttribute("role") === "alert");
  assert.equal(failed.text.startsWith("The writers could not be read."), true);
  assert.doesNotMatch(lineOf(box), /Looking for writers/);
  failed.find("button")[0].listeners.click();
  await later();
  assert.equal(box.find("p").some((one) => one.getAttribute("role") === "alert"), false);
  assert.ok(under(box, "button", "writer-test"), "the section has its Test");
});

test("saving the OpenAI-compatible API picks it, and its saved base URL can be removed", async () => {
  const url = "http://localhost:11434/v1";
  const { box, calls, confirm } = await section((command) =>
    command === "writers" ? list([claude(true), openai(true)], false, true, [], url) : "{}");
  await later();
  under(box, "input", "writer-openai-key").value = "";
  under(box, "button", "writer-openai-save").listeners.click();
  await later();
  assert.equal(under(box, "select", "writer-pick").value, "openai");
  under(box, "button", "writer-openai-remove").listeners.click();
  await later();
  confirm();
  await later();
  assert.ok(calls.some(([command, args]) => command === "remove_api_key" && args.writer === "openai"));
});

test("only the writers that may keep a copy of what they are sent say so, and the note describes the pick", async () => {
  const writers = [anthropic(true), openai(true), claude(true), codex(true), agy(true), copilot(true), cursor(true)];
  const { box } = await section((command) => (command === "writers" ? list(writers) : "{}"));
  await later();
  /** @type {string[][]} */
  const [noted, termed] = [[], []];
  for (const { kind, name } of writers) {
    const pick = under(box, "select", "writer-pick");
    pick.value = kind;
    pick.listeners.change({});
    const note = under(box, "p", "writer-copies");
    const describes = (under(box, "select", "writer-pick").getAttribute("aria-describedby") ?? "").split(" ").includes("writer-copies");
    assert.equal(describes, note !== undefined, kind);
    if (!note) continue;
    assert.ok(note.text.startsWith(`${name} may keep its own copy`), note.text);
    noted.push(kind);
    if (note.find("a").length) termed.push(kind);
  }
  assert.deepEqual(noted, ["agy", "copilot", "cursor"]);
  assert.deepEqual(termed, ["agy"], "Google's terms are Antigravity's alone");
});

// Each row's failure has its own words, so a line left from an earlier row never passes for this one's: the writers module is one per run.
/** @type {[string, string, boolean][]} */
const unrun = [
  ["the list read again", "the Keychain is locked", false],
  ["plotkeeper down, so the list's read again fails too", "plotkeeper is down", true],
];
for (const [name, why, down] of unrun) {
  test(`a Test that could not run gives its outcome line, and a Remove key that failed gives the key's: ${name}`, async () => {
    let reading = true;
    let reads = 0;
    const { box, confirm } = await section((command) => {
      if (command === "writers" && (!down || reads++ === 0)) return list([anthropic(true), claude(true)]);
      if (command !== "writers") reading = false;
      throw new Error(why);
    });
    await later();
    assert.equal(reading, true);
    under(box, "button", "writer-test").listeners.click();
    await later();
    assert.match(under(box, "p", "writer-outcome").text, new RegExp(`^Failed: .*could not run.*${why}`));
    under(box, "button", "writer-key-remove").listeners.click();
    await later();
    confirm();
    await later();
    assert.match(under(box, "p", "writer-key-error")?.text ?? "", new RegExp(`could not be removed.*${why}`));
  });
}

test("the plan row says the plan, and that it is detected until confirmed", () => {
  /** @type {[import("../../dist/types.js").Plan, string][]} */
  const rows = [
    [{ kind: "max", confirmed: false }, "Plan: Max, detected, not confirmed."],
    [{ kind: "max", confirmed: true }, "Plan: Max, confirmed."],
    [{ kind: "api", confirmed: true }, "Plan: API key, confirmed."],
    [{ kind: "unknown", confirmed: false }, "Plan: not known, not confirmed."],
    [{ kind: "unknown", confirmed: true }, "Plan: not known, confirmed."],
  ];
  for (const [plan, line] of rows) assert.equal(planLine(plan), line);
});

test("a plan saved from anywhere, as detection writes it in the background, redraws the plan row, so Confirm confirms what it shows", async () => {
  /** @type {import("../../dist/types.js").Plan} */
  let plan = { kind: "unknown", confirmed: false };
  const { box, calls, fire } = await section((command) => (command === "writers" ? list([claude(true)]) : "{}"), () => plan);
  await later();
  assert.equal(under(box, "p", "writer-plan-state")?.text, "Plan: not known, not confirmed.");
  plan = { kind: "max", confirmed: false };
  fire("settings");
  assert.equal(under(box, "p", "writer-plan-state")?.text, "Plan: Max, detected, not confirmed.");
  under(box, "button", "writer-plan-confirm").listeners.click();
  assert.deepEqual(calls.at(-1), ["set_plan", { kind: "max", expected: "{}" }]);
});

// What is only about Claude Code follows whether it was found, and Google's terms whether Antigravity is the writer picked (#1673).
test("the plan row, the status line and the cost lines show only with Claude Code found, and Google's terms only under Antigravity", async () => {
  const { estimateLine, updateUsage } = await import("../../dist/run-cost.js");
  const figure = { text: "about 1–3% of the 5-hour window", measured: "2026-12-02", api: false };
  /** @type {[string, any[], boolean, boolean][]} */
  const rows = [
    ["only Codex", [claude(false), codex(true), agy(false)], false, false],
    ["only Antigravity", [claude(false), codex(false), agy(true)], false, true],
    ["Claude Code", [claude(true), codex(true), agy(true)], true, false],
  ];
  for (const [name, writers, about, google] of rows) {
    const { box } = await section((command) => (command === "writers" ? list(writers, false, about) : "{}"));
    // The section keeps its list between openings, so its first draw here is the earlier row's until this one is read.
    await later();
    (await import("../../dist/writers.js")).writersIn(box);
    assert.equal(under(box, "p", "writer-plan-state") !== undefined, about, `${name}: the plan row`);
    const only = [...box.find("div"), ...box.find("span")].filter((one) => one.className.split(" ").includes("switchboard-claude-only"));
    assert.deepEqual(only.map((one) => !one.hidden), [about, about], `${name}: the status line, and what automatic PR explanations cost`);
    assert.equal(estimateLine(figure)?.textContent ?? null, about ? "Uses your Claude subscription" : null, `${name}: a run's cost`);
    const { words, hover, warning } = updateUsage({ estimate: null, plan: "max", parts: Array.from({ length: 16 }, () => ({ id: "a", new: false, files: 1 })) });
    assert.deepEqual([words !== "", hover !== null, warning !== null], [about, about, about], `${name}: Update map's cost`);
    const terms = box.find("a").find((one) => one.href === "https://antigravity.google/terms");
    assert.equal(terms !== undefined, google, `${name}: Google's terms`);
    if (google) assert.match(under(box, "p", "writer-copies").textContent, / By Antigravity's terms, on a personal plan Google may use it /);
  }
});
