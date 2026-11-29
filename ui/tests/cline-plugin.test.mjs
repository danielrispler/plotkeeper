// plotkeeper's Cline plugin (`plugin-cline/plotkeeper.js`), loaded as Cline loads it, with a fake Cline context and a
// fake `plotkeeper-hook` that appends each line it gets to a file. These tests run no Cline. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { chmodSync, existsSync, mkdtempSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const source = join(import.meta.dirname, "../../plugin-cline/plotkeeper.js");

/** The plugin rendered as install renders it, its hook a script that appends each line to `started.jsonl` as it
 * starts and to `lines.jsonl` after `delay` seconds, so that a slow hook shows whether Cline waits for it. */
async function loadPlugin(delay = 0) {
  const bin = realpathSync(mkdtempSync(join(tmpdir(), "cline-plugin-test-")));
  const out = join(bin, "lines.jsonl");
  const begun = join(bin, "started.jsonl");
  writeFileSync(
    join(bin, "plotkeeper-hook"),
    `#!/bin/sh\nline=$(cat)\nprintf '%s\\n' "$line" >> "${begun}"\nsleep ${delay}\nprintf '%s\\n' "$line" >> "${out}"\n`,
  );
  chmodSync(join(bin, "plotkeeper-hook"), 0o755);
  const rendered = join(bin, "plotkeeper.js");
  writeFileSync(rendered, readFileSync(source, "utf8").replaceAll("__PLOTKEEPER_BIN__", bin));
  const plugin = (await import(pathToFileURL(rendered).href)).default;
  plugin.setup({}, { session: { sessionId: "ses_1" }, workspaceInfo: { rootPath: "/Users/me/work/hello" } });
  const read = (file) => (existsSync(file) ? readFileSync(file, "utf8").trim().split("\n").filter(Boolean).map((l) => JSON.parse(l)) : []);
  return { plugin, lines: () => read(out), started: () => read(begun) };
}

const snapshot = { runId: "run_1", agentId: "agent_1", parentAgentId: null, conversationId: "ses_1", messages: [] };
const call = (n) => ({ toolName: "editor", toolCallId: `toolu_${n}`, input: { path: `/Users/me/work/hello/f${n}.txt` } });

// #859: Cline runs every `beforeTool` of a batch before any of its tools, so a call's real start is its
// `tool-started` event; the request metrics of `afterModel` go on a line of their own.
test("tool-started and afterModel are forwarded in order, without making Cline wait, and a run's end waits for them", async () => {
  const { plugin, lines } = await loadPlugin(0.1);
  const { hooks } = plugin;
  const began = Date.now();
  hooks.beforeTool({ snapshot, toolCall: call(1), input: call(1).input });
  hooks.beforeTool({ snapshot, toolCall: call(2), input: call(2).input });
  await hooks.onEvent?.({ type: "tool-started", snapshot, iteration: 1, toolCall: call(1) });
  await hooks.onEvent?.({ type: "tool-started", snapshot, iteration: 1, toolCall: call(2) });
  await hooks.onEvent?.({ type: "iteration-started", snapshot, iteration: 2 });
  await hooks.afterModel?.({
    snapshot,
    assistantMessage: { metrics: { inputTokens: 10, cacheReadTokens: 200, cacheWriteTokens: 30, outputTokens: 5 } },
    finishReason: "tool-calls",
  });
  // Six hook runs of 0.1 s each, one at a time, would take 0.6 s: Cline has not waited for them.
  assert.ok(Date.now() - began < 300, `Cline waited ${Date.now() - began} ms`);
  assert.equal(lines().length, 0);

  await hooks.afterRun({ snapshot, result: { status: "completed", outputText: "done", messages: [] } });

  // `afterRun` returned only once every line before it was written.
  const got = lines().map((l) => [l.hook_event_name, l.tool_use_id ?? null]);
  assert.deepEqual(got, [
    ["beforeTool", "toolu_1"],
    ["beforeTool", "toolu_2"],
    ["toolStarted", "toolu_1"],
    ["toolStarted", "toolu_2"],
    ["afterModel", null],
    ["afterRun", null],
  ]);
  const started = lines()[2];
  assert.equal(started.tool_name, "editor");
  assert.deepEqual(started.tool_input, call(1).input);
  assert.equal(started.run_id, "run_1");
  assert.equal(started.cwd, "/Users/me/work/hello");
  const model = lines()[4];
  assert.deepEqual(
    [model.input_tokens, model.cache_read_tokens, model.cache_write_tokens, model.run_id, model.parent_agent_id],
    [10, 200, 30, "run_1", null],
  );
});

test("an afterModel without request metrics sends no line", async () => {
  const { plugin, lines } = await loadPlugin();
  await plugin.hooks.afterModel?.({ snapshot, assistantMessage: {}, finishReason: "stop" });
  await plugin.hooks.afterRun({ snapshot, result: { status: "completed", messages: [] } });
  assert.deepEqual(lines().map((l) => l.hook_event_name), ["afterRun"]);
});

// A hook whose trees take their whole budget (1.2 s, #859) holds the lines behind it, and Cline gives `afterRun` 3 s:
// the lines still waiting when the run's end has waited 2.5 s start then, all at once, so a one-shot `cline` that
// exits keeps them, though they may land out of order.
test("a run's end that has waited 2.5 s starts every line still waiting", async () => {
  const { plugin, lines, started } = await loadPlugin(2);
  const { hooks } = plugin;
  await hooks.onEvent?.({ type: "tool-started", snapshot, iteration: 1, toolCall: call(1) });
  hooks.afterTool({ snapshot, toolCall: call(1), input: call(1).input, result: {} });
  const began = Date.now();
  await hooks.afterRun({ snapshot, result: { status: "completed", outputText: "done", messages: [] } });
  assert.ok(Date.now() - began < 2900, `afterRun took ${Date.now() - began} ms`);
  // A moment for the hooks just started to take their line, still well before the second line's hook ends (at 4 s):
  // the first line's hook ran, the second's runs, and the run's end was not left waiting.
  await new Promise((done) => setTimeout(done, 300));
  const names = (got) => got.map((l) => l.hook_event_name).sort();
  assert.deepEqual(names(started()), ["afterRun", "afterTool", "toolStarted"]);
  await new Promise((done) => setTimeout(done, 2200));
  assert.deepEqual(names(lines()), ["afterRun", "afterTool", "toolStarted"]);
});
