// plotkeeper's plugin for OpenCode 2 (#370): appends OpenCode's events to plotkeeper's event log through
// `plotkeeper-hook --agent opencode`, one line an event, as the other harnesses' hook entries do. `plotkeeper install`
// renders it into `~/.config/opencode/plugins/plotkeeper.js`, a folder OpenCode loads every `.js` file of.
//
// It is a V2 plugin (https://opencode.ai/docs/build/plugins/server, read at anomalyco/opencode v2.4.2): a default
// export with an `id` and a `setup`. OpenCode loads it once in its background service for each folder a session runs
// in. Its hooks (`session` `prompt`, `tool` `execute.before` and `execute.after`) see only that folder's sessions, but
// its event stream is the whole service's, so it records the events of the sessions its own hooks saw and no other.
// A subagent is a child session of its own (#718): its spawn's end names it (`spawned_session_id`), its tool calls,
// permission asks and the end of each of its runs, with its reply, go under the session it was spawned from with its
// own id (`subagent_session_id`), and its prompt is not recorded. A background subagent's result starts its parent's
// next turn with no prompt, which is sent as `session.execution.started`, a wake-up, with the subagent results the turn
// took (#779).

import { spawn } from "node:child_process";

const HOOK = "__PLOTKEEPER_BIN__/plotkeeper-hook";

// The service keeps the environment of the terminal that started it, not that of the session's.
const ENV = { ...process.env };
delete ENV.PLOTKEEPER_AGENT_PID;

const TURN_ENDS = ["session.execution.succeeded", "session.execution.failed", "session.execution.interrupted"];

/** Appends `line` to the event log; a hook that cannot run never holds OpenCode up. */
function send(line) {
  try {
    const hook = spawn(HOOK, ["--agent", "opencode"], { stdio: ["pipe", "ignore", "ignore"], env: ENV, windowsHide: true });
    hook.on("error", () => {});
    hook.stdin.on("error", () => {});
    hook.stdin.end(JSON.stringify(line));
  } catch {
    // The same: no hook, no line.
  }
}

/** What one plugin instance knows of the sessions it records, and how it writes their lines. */
function recorder(ctx) {
  const cwd = ctx.location.directory;
  // The top-level session of each session this instance's hooks saw, by id.
  const roots = new Map();
  const root = (sessionID) => {
    if (!roots.has(sessionID)) {
      const found = ctx.session.get({ sessionID }).then(
        (session) => (session?.parentID ? root(session.parentID) : sessionID),
        () => sessionID,
      );
      roots.set(sessionID, found);
    }
    return roots.get(sessionID);
  };
  return {
    seen: (sessionID) => roots.has(sessionID),
    root,
    // The model, the last reply text and the latest step's input tokens of each top-level session's turn, for its end.
    turns: new Map(),
    // The sessions prompted since their last turn started.
    prompted: new Set(),
    // Each running call's tool and input, by call id, for the permission it asks.
    calls: new Map(),
    // A permission ask whose call has not started yet, by its call id.
    asks: new Map(),
    // Each top-level session's subagent result not yet delivered, by its inbox id: the child and how it ended.
    results: new Map(),
    // Each top-level session's wake-up, held until its turn's first step with the results the turn took by then.
    waking: new Map(),
    /** Sends `line`, a top-level session's after its held wake-up, which comes before it; a subagent's goes on its
     * own, as it is no line of its parent's turn. */
    send(line) {
      if (!line.subagent_session_id) this.flush(line.session_id);
      send(line);
    },
    /** Sends `session`'s held wake-up. */
    flush(session) {
      const held = this.waking.get(session);
      this.waking.delete(session);
      if (held) send(held);
    },
    // When the line was sent: each goes through a hook process of its own, all in parallel, so the lines land in any
    // order, and the hook orders a turn's lines by it (#717).
    line: (name, session, fields) => ({ hook_event_name: name, session_id: session, cwd, sent_ms: Date.now(), ...fields }),
    // A subagent's line names it; its top-level session's own lines carry no such field.
    subagent: (top, sessionID) => (top === sessionID ? {} : { subagent_session_id: sessionID }),
  };
}

/** Each prompt to a top-level session starts its turn; a subagent's prompt is not sent, as its spawn's input holds it. */
function recordPrompts(ctx, r) {
  ctx.session.hook("prompt", async (event) => {
    // Before the session's lookup, which its turn's start may overtake.
    r.prompted.add(event.sessionID);
    const top = await r.root(event.sessionID);
    if (top !== event.sessionID) return void r.prompted.delete(event.sessionID);
    r.turns.set(top, { model: r.turns.get(top)?.model, reply: "" });
    r.send(r.line("session.prompt", top, { prompt_id: event.messageID, prompt: event.prompt?.text ?? "" }));
  });
}

/** A permission ask's line, with its call's tool and input, by which the studio finds the call it waits on. */
const askLine = (r, top, data, call) =>
  r.line("permission.asked", top, {
    tool_name: call.tool,
    tool_use_id: data.source?.id,
    tool_input: call.input,
    permission: data,
    ...r.subagent(top, data.sessionID),
  });

/** Each tool call's start and end, a subagent's under the session it was spawned from. */
function recordTools(ctx, r) {
  const tool = async (name, event, fields) => {
    const top = await r.root(event.sessionID);
    const subagent = r.subagent(top, event.sessionID);
    r.send(r.line(name, top, { tool_name: event.tool, tool_use_id: event.id, tool_input: event.input ?? {}, ...subagent, ...fields }));
  };
  ctx.tool.hook("execute.before", async (event) => {
    r.calls.set(event.id, { tool: event.tool, input: event.input ?? {} });
    await tool("tool.execute.before", event, {});
    const ask = r.asks.get(event.id);
    r.asks.delete(event.id);
    if (ask) r.send(ask(r.calls.get(event.id)));
  });
  ctx.tool.hook("execute.after", (event) => {
    r.calls.delete(event.id);
    return tool("tool.execute.after", event, {
      status: event.status,
      error: event.error?.message ?? null,
      exit: event.result?.metadata?.exit ?? null,
      // A `subagent` call returns at once with its child session's id; the child runs in the background.
      ...(event.tool === "subagent" ? { spawned_session_id: event.result?.metadata?.sessionID ?? null } : {}),
    });
  });
}

/** A step's input tokens, the size of its prompt: fresh, cache-read and cache-written, as Claude Code's context (#719). */
const inputTokens = (tokens) => tokens && (tokens.input ?? 0) + (tokens.cache?.read ?? 0) + (tokens.cache?.write ?? 0);

/** The pause before a stream that ended is subscribed again. */
const RESUBSCRIBE_MS = 1000;

/** The event stream's permission asks and turn starts and ends, of the sessions this instance's hooks saw: a
 * subagent's runs end under its top-level session, with its own reply and no model or context size. A bad event is
 * skipped, and a stream that ends while the plugin runs (`signal` not raised) is subscribed again after a pause. */
async function recordEvents(ctx, r, signal) {
  const steps = ["session.step.started", "session.step.ended"];
  const types = ["session.execution.started", ...steps, "session.text.ended", "permission.asked", ...TURN_ENDS];
  types.push("session.inbox.enqueued", "session.inbox.delivered");
  while (!signal.aborted) {
    try {
      for await (const event of ctx.event.subscribe({ types, signal })) {
        try {
          await recordEvent(r, event);
        } catch {
          // The same as `send`: one bad event is skipped, silently.
        }
      }
    } catch {
      // A subscription that fails is subscribed again, as one that ends is.
    }
    // A listener added to a signal already raised never runs, so a stream that ended by the abort has no pause.
    if (signal.aborted) break;
    await new Promise((resolve) => {
      // The pause ends at its timer or the signal, whichever comes first, and takes its listener off either way.
      const done = () => {
        clearTimeout(timer);
        signal.removeEventListener("abort", done);
        resolve(undefined);
      };
      const timer = setTimeout(done, RESUBSCRIBE_MS);
      signal.addEventListener("abort", done, { once: true });
    });
  }
}

async function recordEvent(r, event) {
  const data = event.data ?? {};
  if (!r.seen(data.sessionID)) return;
  const top = await r.root(data.sessionID);
  if (event.type === "permission.asked") {
    // An ask can come before its call's start; it is sent once the call starts.
    const id = data.source?.type === "tool" ? data.source.id : undefined;
    const call = r.calls.get(id);
    if (id && !call) r.asks.set(id, (started) => askLine(r, top, data, started));
    else r.send(askLine(r, top, data, call ?? {}));
    return;
  }
  const own = data.sessionID;
  const child = top !== own;
  // A background job's result reaches its parent's inbox when it ends, and is delivered into the turn that takes
  // it: a wake-up it starts, or one running. Only a subagent's is sent; a shell, image, video or Code Mode job's
  // names no one (`docs/studio/research/opencode-background-results.md`).
  if (event.type === "session.inbox.enqueued") {
    const metadata = data.item?.payload?.metadata;
    const result = { subagent_session_id: metadata?.childID, state: metadata?.state };
    if (!child && metadata?.source === "subagent" && metadata.childID) r.results.set(data.inboxID, result);
    return;
  }
  if (event.type === "session.inbox.delivered") {
    const result = r.results.get(data.inboxID);
    r.results.delete(data.inboxID);
    if (result && r.waking.has(top)) r.waking.get(top).reported.push(result);
    else if (result) r.send(r.line(event.type, top, { reported: [result] }));
    return;
  }
  const turn = r.turns.get(own) ?? { reply: "" };
  r.turns.set(own, turn);
  if (event.type === "session.execution.started") {
    // A top-level turn with no prompt is a wake-up; a subagent's run is never sent. Its results are delivered
    // before its first step.
    const wakeUp = !child && !r.prompted.delete(top);
    if (child || wakeUp) turn.reply = "";
    if (!child) r.flush(top);
    if (wakeUp) r.waking.set(top, r.line(event.type, top, { reported: [] }));
  } else if (event.type === "session.step.started") {
    turn.model = data.model?.id;
    if (!child) r.flush(top);
  }
  // A subagent's steps count on its own turn, whose end sends no count: they are not the session's context. A step
  // that names no tokens, or none at all, keeps the last count.
  else if (event.type === "session.step.ended") turn.context = inputTokens(data.tokens) || turn.context;
  else if (event.type === "session.text.ended") turn.reply = data.text ?? "";
  else if (child) {
    r.send(r.line(event.type, top, { last_assistant_message: turn.reply, ...r.subagent(top, own) }));
    r.turns.delete(own);
  } else {
    const fields = { model: turn.model ?? null, last_assistant_message: turn.reply, context_tokens: turn.context ?? null };
    r.send(r.line(event.type, top, fields));
  }
}

export default {
  id: "plotkeeper",
  setup(ctx) {
    const r = recorder(ctx);
    recordPrompts(ctx, r);
    recordTools(ctx, r);
    const controller = new AbortController();
    recordEvents(ctx, r, controller.signal).catch(() => {});
    return () => controller.abort();
  },
};
