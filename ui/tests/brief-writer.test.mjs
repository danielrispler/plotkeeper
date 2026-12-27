// Who writes PR explanations and Catch up (#1774): the words per writer, the offer of the installed one, and the setting. Run on the `tsc` output.
import { test } from "node:test";
import assert from "node:assert/strict";
import { Field, fakeDocument, tauri } from "./dom.mjs";
import { writtenBy } from "./brief-writers.mjs";
import { automaticLine, canWrite, choiceId, insteadOf, loginLine, needsLine, needsShort, pickedLine, sendsLine, writerOptions } from "../../dist/brief-writer-model.js";

const needs = (name) => `${name}, which was not found. Install it, then restart plotkeeper.`;
const SENT = "up to 64 KB of its diff, and your map.";
const CLAUDES = "They go to the provider your Claude Code uses, normally Anthropic.";
/** @type {{ name: string, who: any, can: boolean, sends: string, needs: string | null, short?: string, login: string, instead: string | null }[]} */
const cases = [
  { name: "not known yet", who: null, can: true, sends: `Sends the program picked in Settings the story, ${SENT}`, needs: null, login: "", instead: null },
  { name: "Claude Code", who: writtenBy("claude"), can: true, sends: `Sends Claude Code the story, ${SENT} ${CLAUDES}`, needs: null, login: "It uses your Claude Code login: your plan's limits, or your API credit. ", instead: null },
  { name: "Codex", who: writtenBy("codex"), can: true, sends: `Sends Codex the story, ${SENT} They go to OpenAI.`, needs: null, login: "It uses your Codex login and its limits. ", instead: null },
  { name: "Claude Code, with only Codex installed", who: writtenBy("claude", ["codex"]), can: false, sends: `Sends Claude Code the story, ${SENT} ${CLAUDES}`, needs: `Stories need ${needs("Claude Code")}`, short: "briefs need Claude Code", login: "It uses your Claude Code login: your plan's limits, or your API credit. ", instead: "codex/gpt-6.2-sol/medium" },
  { name: "Codex, with only Claude Code installed", who: writtenBy("codex", ["claude"]), can: false, sends: `Sends Codex the story, ${SENT} They go to OpenAI.`, needs: `Stories need ${needs("Codex")}`, short: "briefs need Codex", login: "It uses your Codex login and its limits. ", instead: "claude/opus/low" },
  { name: "neither installed", who: writtenBy("codex", []), can: false, sends: `Sends Codex the story, ${SENT} They go to OpenAI.`, needs: `Stories need ${needs("Codex")}`, short: "briefs need Codex", login: "It uses your Codex login and its limits. ", instead: null },
  { name: "a writer that writes none", who: writtenBy("agy"), can: false, sends: `Sends the program picked in Settings the story, ${SENT}`, needs: "Stories need another `prBriefs.writer` in settings.json, as this one does not write them.", short: "briefs need another writer", login: "", instead: "claude/opus/low" },
];
for (const c of cases)
  test(`who writes: ${c.name}`, () => {
    const instead = insteadOf(c.who);
    assert.deepEqual([canWrite(c.who), sendsLine(c.who, "the story"), needsLine(c.who, "Stories"), loginLine(c.who), instead && choiceId(instead)], [c.can, c.sends, c.needs, c.login, c.instead]);
    if (c.short) assert.equal(needsShort(c.who), c.short);
    assert.ok(automaticLine(c.who).includes(sendsLine(c.who, "the PR's description, linked issue and check results")));
  });

test("the setting lists each program and model, one not found not pickable, and one the file names beside them", () => {
  assert.deepEqual(writerOptions(writtenBy("claude", ["claude"])), [
    { value: "claude/opus/low", label: "Claude Code · opus, low effort", disabled: false },
    { value: "claude/sonnet/medium", label: "Claude Code · sonnet, medium effort · costs less", disabled: false },
    { value: "codex/gpt-6.2-sol/medium", label: "Codex · gpt-6.2-sol, medium effort (not found)", disabled: true },
  ]);
  const own = writtenBy("claude");
  own.by = { ...own.by, model: "haiku", effort: "" };
  assert.deepEqual(writerOptions(own)[0], { value: "claude/haiku/", label: "Claude Code · haiku", disabled: false });
  // An effort set by hand is said as it is, and the listed one can be picked over it.
  own.by = { ...own.by, model: "sonnet", effort: "low" };
  assert.deepEqual(writerOptions(own).slice(0, 3).map((each) => each.label), ["Claude Code · sonnet, low effort · costs less", "Claude Code · opus, low effort", "Claude Code · sonnet, medium effort · costs less"]);
  assert.deepEqual(writerOptions(writtenBy("agy"))[0], { value: "", label: "Pick one…", disabled: true });
});

test("a pick says who gets the code, and only another program's that automatic projects wait for a new yes", () => {
  const { by, choices } = writtenBy("claude");
  for (const [i, company] of ["the provider your Claude Code uses, normally Anthropic", "the provider your Claude Code uses, normally Anthropic", "OpenAI"].entries()) {
    const line = pickedLine(choices[i], by);
    assert.ok(line.includes(`they go to ${company}.`), line);
    assert.equal(/Projects that explain PRs automatically stop until you say yes again\./.test(line), i === 2, line);
    assert.doesNotMatch(line, /use it too/);
  }
});

test("the setting saves a pick only by its button, under the words that name the company, and says it was saved", async () => {
  const calls = [];
  let now = writtenBy("claude");
  let refuses = true;
  tauri(calls, (command) => {
    if (command === "brief_writers") return now;
    if (refuses) throw new Error("settings.json changed");
    now = writtenBy("codex");
    return "SAVED";
  });
  Object.assign(globalThis.window, { dispatchEvent: () => true, addEventListener() {} });
  globalThis.document = fakeDocument({ getElementById: () => new Field("div") }, Field);
  const { briefWriterSection, insteadNodes, namedWriter, startBriefWriter } = await import("../../dist/brief-writer.js");
  assert.throws(namedWriter, /not read yet/, "a press before the page knows who writes names nobody");
  const section = /** @type {any} */ (briefWriterSection());
  startBriefWriter();
  const tick = () => new Promise((done) => setImmediate(done));
  const later = () => tick().then(tick);
  await later();
  const said = () => section.find("p").map((line) => line.text).join("\n");
  const use = () => section.find("button").find((button) => button.id === "brief-writer-use");
  const pick = () => section.find("select")[0];
  assert.equal(pick().value, "claude/opus/low");
  assert.equal(use(), undefined);
  pick().value = "codex/gpt-6.2-sol/medium";
  pick().listeners.change();
  assert.match(said(), /Codex gets .* they go to OpenAI\. Projects that explain PRs automatically stop until you say yes again\./);
  const saves = () => calls.filter(([command]) => command === "set_brief_writer").map(([, args]) => args);
  assert.deepEqual(saves(), [], "a pick alone saves nothing");
  use().listeners.click();
  await later();
  assert.match(said(), /Not saved: settings\.json changed/);
  assert.equal(pick().value, "codex/gpt-6.2-sol/medium", "the pick stays to be tried again");
  refuses = false;
  use().listeners.click();
  await later();
  assert.deepEqual(saves().at(-1), { writer: "codex", model: "gpt-6.2-sol", expected: null });
  assert.match(said(), /Saved: Codex writes the next one\./);
  assert.equal(use(), undefined);
  assert.equal(namedWriter(), "codex");

  // A refused press on the offer is told where it was pressed, and in no other project, panel or after another choice.
  now = writtenBy("codex", ["claude"]);
  startBriefWriter();
  await later();
  refuses = true;
  const words = (id, project) => insteadNodes(id, project).map((node) => /** @type {any} */ (node).text);
  /** @type {any} */ (insteadNodes("pr", "/a")[0]).listeners.click();
  await later();
  assert.equal(words("pr", "/a").length, 3);
  assert.deepEqual([words("pr", "/b").length, words("sheet", "/a").length], [2, 2]);
});
