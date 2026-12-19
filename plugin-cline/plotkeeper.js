// plotkeeper's plugin for Cline (#371): appends Cline's events to plotkeeper's event log through
// `plotkeeper-hook --agent cline`, one line an event, as the other harnesses' hook entries do. `plotkeeper install`
// renders it with its `package.json` into the data folder and installs it with `cline plugin install`.
//
// It is a Cline SDK plugin (read in Cline CLI 3.0.76's `@cline/shared` 0.2.2 types, `extensions/contribution-registry`
// and `agent`): a default export with a `name`, a `manifest` and runtime `hooks`. Cline loads it for each session, and
// its `setup` names the session; in the CLI it runs inside `cline`'s own process, so the hook records `cline`'s pid
// (#371's real runs). Cline's hook files are not used: their prompt hook
// never sees the user's prompt, which Cline adds to the conversation before the run's hooks can see it (#371), while
// a plugin's `beforeRun` gets the run's messages, the prompt last.

import { spawn } from "node:child_process";

const HOOK = "__PLOTKEEPER_BIN__/plotkeeper-hook";

/** Runs the hook with `line`; resolves when it has exited, or could not start, which never fails. */
function append(line) {
  return new Promise((done) => {
    try {
      const hook = spawn(HOOK, ["--agent", "cline"], { stdio: ["pipe", "ignore", "ignore"], windowsHide: true });
      hook.on("error", () => done());
      hook.on("close", () => done());
      hook.stdin.on("error", () => {});
      hook.stdin.end(JSON.stringify(line));
    } catch {
      // The same: no hook, no line.
      done();
    }
  });
}

// The lines go one at a time, in the order Cline calls the hooks: hooks that each start their own process can append
// out of order, as a run's end did before its last call's end in a real run.
let queue = Promise.resolve();

// The lines sent whose hook has not started yet.
const waiting = new Set();

/** Appends `line` to the event log after the lines before it, without making Cline wait: Cline gives a plugin's hook 3
 * seconds, and stops calling a plugin whose hooks fail 5 times in a row (Cline CLI 3.0.76, `@cline/core`'s plugin
 * registry), while the hook may take 1.2 s for the turn's trees and wait 1 for the log's lock. */
function send(line) {
  waiting.add(line);
  queue = queue.then(() => waiting.delete(line) && append(line));
}

/** Waits for the lines sent so far, up to 2.5 seconds, so a one-shot `cline` writes its run's last line before it
 * exits. The lines still waiting then start at once, out of turn: a hook already started outlives `cline`, while a line
 * whose hook never started is lost. */
async function flushed() {
  await Promise.race([queue, new Promise((done) => setTimeout(done, 2500).unref?.())]);
  // Not awaited: `append` never fails, and the run's end must not wait for them.
  for (const line of waiting) void append(line);
  waiting.clear();
}

/** The text of message `message`, its text parts joined. */
const text = (message) =>
  (message?.content ?? [])
    .filter((part) => part.type === "text" && typeof part.text === "string")
    .map((part) => part.text)
    .join("");

/** How each part of a call went, for a tool that does several things in one call (`run_commands`' commands,
 * `read_files`' files): each entry's `query`, `success` and `error`, without its `result`, which can be a whole file. */
const outcomes = (output) =>
  Array.isArray(output)
    ? output.map((entry) => ({ query: entry?.query ?? null, success: entry?.success !== false, error: entry?.error ?? null }))
    : null;

// Each running run's prompt message id, by run id, from `beforeRun`.
const prompts = new Map();

// The session this sandbox runs the plugin for, and its folder, from `setup`.
let session = null;
let cwd = "";

/** A line of event `name` from `snapshot`, the run's state, with `fields`. */
const line = (name, snapshot, fields) => ({
  hook_event_name: name,
  session_id: session ?? snapshot.conversationId ?? null,
  cwd,
  // The run, which is the turn.
  run_id: snapshot.runId ?? null,
  agent_id: snapshot.agentId ?? null,
  parent_agent_id: snapshot.parentAgentId ?? null,
  ...fields,
});

export default {
  name: "plotkeeper",
  manifest: { capabilities: ["hooks"] },
  setup(_api, ctx) {
    session = ctx?.session?.sessionId ?? null;
    cwd = ctx?.workspaceInfo?.rootPath ?? ctx?.cwd ?? "";
  },
  hooks: {
    // A run is a turn: the prompt is the run's last message.
    beforeRun({ snapshot }) {
      const last = snapshot.messages?.at(-1);
      if (last?.role === "user") prompts.set(snapshot.runId, last.id);
      send(line("beforeRun", snapshot, { prompt: last?.role === "user" ? text(last) : "" }));
    },
    beforeTool({ snapshot, toolCall, input }) {
      send(line("beforeTool", snapshot, { tool_name: toolCall.toolName, tool_use_id: toolCall.toolCallId, tool_input: input ?? {} }));
    },
    afterTool({ snapshot, toolCall, input, result }) {
      send(
        line("afterTool", snapshot, {
          tool_name: toolCall.toolName,
          tool_use_id: toolCall.toolCallId,
          tool_input: input ?? {},
          is_error: result?.isError === true,
          outcomes: outcomes(result?.output),
        }),
      );
    },
    // A call's real start: Cline runs every `beforeTool` of a batch before any of its tools, so a worktree's start tree
    // taken at `beforeTool` would miss the changes the batch's earlier tools made (#859).
    onEvent(event) {
      if (event?.type !== "tool-started") return;
      const { toolCall, snapshot } = event;
      send(line("toolStarted", snapshot, { tool_name: toolCall.toolName, tool_use_id: toolCall.toolCallId, tool_input: toolCall.input ?? {} }));
    },
    // The request's token counts, on a line of their own; the core reads the latest top-level request's as the session's
    // context size (#859). A request that reports none sends no line.
    afterModel({ snapshot, assistantMessage }) {
      const metrics = assistantMessage?.metrics;
      if (!metrics) return;
      send(
        line("afterModel", snapshot, {
          input_tokens: metrics.inputTokens ?? 0,
          cache_read_tokens: metrics.cacheReadTokens ?? 0,
          cache_write_tokens: metrics.cacheWriteTokens ?? 0,
        }),
      );
    },
    // `completed`, `aborted` or `failed`, with the run's final text and the text of its last message that has any: a
    // run that ends with `submit_and_exit` has Cline's `Submission recorded (…)` line as its final text, and the answer
    // it showed in that message (#372).
    async afterRun({ snapshot, result }) {
      // This run's messages: those after its prompt, found by the id `beforeRun` saw, as Cline adds `user` messages of
      // its own during a run (its completion reminder); without that id, after the last `user` message.
      const messages = result?.messages ?? [];
      const id = prompts.get(snapshot.runId);
      prompts.delete(snapshot.runId);
      const at = messages.findIndex((m) => id !== undefined && m?.id === id);
      const prompt = at >= 0 ? at : messages.findLastIndex((m) => m?.role === "user");
      const said = (messages.slice(prompt + 1).filter((m) => m?.role === "assistant").map(text))
        .filter((t) => t.trim() !== "");
      send(
        line("afterRun", snapshot, {
          status: result?.status ?? "",
          last_assistant_message: result?.outputText ?? "",
          last_text: said.at(-1) ?? "",
          error: result?.error?.message ?? null,
        }),
      );
      await flushed();
    },
  },
};
