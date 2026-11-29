// Answering from the card (danielrispler/Falinks#461, decision 16). While a session's view shows and the window is
// visible, the server watches it and sends the session's open requests, every one, in its read loop
// (danielrispler/Falinks#569, #892), and an answer echoes its request's nonce. The hook waits for a plan or a question
// while plotkeeper runs, and for any other tool's permission only while its session's view shows (D5). A request made
// at the permission request names no call id, so a card takes the request of its call's tool, input and agent.

import { failure, invoke, listen } from "./dom.js";
import { studio } from "./state.js";
import { type Ask, askKind, type Question } from "./types.js";

/**
 * Whether `ask`'s card shows in the view of `agent` (null: the session's own): a question docks only
 * in its asker's view, a plan or a permission in every view of its session (`story.ts`).
 */
export const cardShown = (ask: Ask, agent: string | null) =>
  askKind(ask.tool_name) !== "question" || (ask.agent_id ?? null) === agent;
/**
 * A question's answer: each question's text to its label, or a multi-select's to its labels. A plan's
 * or a permission's: allow or deny. Null answers in the terminal.
 */
export type Reply = { answers: Record<string, string | string[]> } | { decision: "allow" | "deny" } | null;

let current: { session: string; asks: Ask[] } | null = null;
let redraw = () => {};
// The requests answered, which the server may still send until their hooks take the answers.
const sent = new Set<string>();

// A JSON value with every object's keys in order, so two values compare by their text whatever order they came in.
const canonical = (value: unknown): unknown => {
  if (Array.isArray(value)) return value.map(canonical);
  if (value === null || typeof value !== "object") return value;
  // A fresh array, so sorting it in place changes nothing else.
  const entries = Object.entries(value).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
  return Object.fromEntries(entries.map(([key, item]) => [key, canonical(item)]));
};
const same = (a: unknown, b: unknown) => JSON.stringify(canonical(a)) === JSON.stringify(canonical(b));

/** The open request for `question`, if the card can answer it: the question's tool, its questions and its agent (#892). */
export const askFor = (question: Pick<Question, "questions" | "agent">) =>
  current?.asks.find(
    (ask) =>
      askKind(ask.tool_name) === "question" &&
      (ask.agent_id ?? null) === question.agent &&
      same(ask.tool_input.questions, question.questions),
  ) ?? null;

/** The open plan and permission requests, oldest first (danielrispler/Falinks#478): the core keeps no question for either. */
export const openDecisions = () => current?.asks.filter((ask) => askKind(ask.tool_name) !== "question") ?? [];

const watch = (session: string | null) =>
  invoke("watch", { session }).catch((e: unknown) => {
    failure("watch")(e);
    return [];
  });

// The view watched last, so a redraw of the same one asks the server nothing.
let watched = "";

// The session and subagent whose view shows, null while the window is hidden.
const shown = () => {
  const selection = document.visibilityState === "visible" ? studio.selection : null;
  const selected = selection?.session;
  // The hook's payload names the latest conversation, which a `/clear` changes, not the row (danielrispler/Falinks#474).
  const session = selected ? selected.resume_id || selected.id : null;
  return { session, agent: selection?.agent ?? null };
};

// Docks `asks`, the shown session's open requests whose cards show in the view and that were not answered here.
function take(asks: Ask[]) {
  const { session, agent } = shown();
  for (const nonce of sent) if (!asks.some((ask) => ask.nonce === nonce)) sent.delete(nonce);
  const open = asks.filter((ask) => cardShown(ask, agent) && !sent.has(ask.nonce));
  const next = session !== null && open.length > 0 ? { session, asks: open } : null;
  const nonces = (asked: typeof current) => asked?.asks.map((ask) => ask.nonce).join() ?? "";
  if (nonces(next) === nonces(current) && next?.session === current?.session) return;
  current = next;
  redraw();
}

/**
 * Tells the server which session's view shows, when that changed (danielrispler/Falinks#569): the server keeps the
 * heartbeat and sends the session's open requests as an `ask` event, with no poll here.
 */
export async function rewatch() {
  const { session, agent } = shown();
  const key = JSON.stringify([session, agent]);
  if (key === watched) return;
  watched = key;
  take(await watch(session));
}

export function startWatching(draw: () => void) {
  redraw = draw;
  listen<Ask[]>("ask", (asks) => take(asks));
  document.addEventListener("visibilitychange", rewatch);
  rewatch().catch(failure("watch"));
  // Shows the server the window is alive, so a frozen window lets the hook hand a permission to the
  // terminal within seconds (danielrispler/Falinks#569). It asks for nothing; the open requests still come as an event.
  setInterval(() => {
    if (document.visibilityState === "visible") invoke("alive").catch(() => {});
  }, 1000);
}

export async function sendAnswer(ask: Ask, reply: Reply) {
  if (!current?.asks.some((open) => open.nonce === ask.nonce)) return;
  const { session } = current;
  sent.add(ask.nonce);
  const left = current.asks.filter((open) => open.nonce !== ask.nonce);
  current = left.length > 0 ? { session, asks: left } : null;
  redraw();
  const args = { session, nonce: ask.nonce, answers: null, decision: null, ...reply };
  await invoke("answer", args).catch(failure("answer", "error"));
}
