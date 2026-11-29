// plotkeeper's Cline plugin (`plugin-cline/plotkeeper.js`), loaded as Cline loads it, with a fake Cline context and a
// fake `plotkeeper-hook` that appends each line it gets to a file. These tests run no Cline. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { chmodSync, existsSync, mkdtempSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const source = join(import.meta.dirname, "../../plugin-cline/plotkeeper.js");

/** The plugin rendered as install renders it, its hook a script that appends each line to `lines.jsonl` after
 * `delay` seconds, so that a slow hook shows whether Cline waits for it. */
async function loadPlugin(delay = 0) {
  const bin = realpathSync(mkdtempSync(join(tmpdir(), "cline-plugin-test-")));
  const out = join(bin, "lines.jsonl");
  writeFileSync(join(bin, "plotkeeper-hook"), `#!/bin/sh\nline=$(cat)\nsleep ${delay}\nprintf '%s\\n' "$line" >> "${out}"\n`);
  chmodSync(join(bin, "plotkeeper-hook"), 0o755);
  const rendered = join(bin, "plotkeeper.js");
  writeFileSync(rendered, readFileSync(source, "utf8").replaceAll("__PLOTKEEPER_BIN__", bin));
  const plugin = (await import(pathToFileURL(rendered).href)).default;
  plugin.setup({}, { session: { sessionId: "ses_1" }, workspaceInfo: { rootPath: "/Users/me/work/hello" } });
  const lines = () => (existsSync(out) ? readFileSync(out, "utf8").trim().split("\n").filter(Boolean).map((l) => JSON.parse(l)) : []);
  return { plugin, lines };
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
