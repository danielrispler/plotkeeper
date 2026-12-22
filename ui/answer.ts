// Answering from the card (danielrispler/Falinks#461, decision 16). While a session's view shows and the window is
// visible, the server watches it and sends the session's open requests, every one, in its read loop
// (danielrispler/Falinks#569, #892), and an answer echoes its request's nonce. The hook waits for a plan or a question
// while plotkeeper runs, and for any other tool's permission only while its session's view shows (D5). A request made
// at the permission request names no call id, so a card takes the request of its call's tool, input and agent. Only
// Claude Code runs the answer hook, so another agent's session gets no requests and no "Timed out" (D24).

import { releaseMode, shownMode } from "./banner.js";
import { failure, invoke, listen } from "./dom.js";
import { studio } from "./state.js";
import { type Ask, type AskedCall, askKind, type PlanMode, type Question, type Session } from "./types.js";

/**
 * Whether `ask`'s card shows in the view of `agent` (null: the session's own): a question docks only
 * in its asker's view, a plan or a permission in every view of its session (`story.ts`).
 */
export const cardShown = (ask: Ask, agent: string | null) =>
  askKind(ask.tool_name) !== "question" || (ask.agent_id ?? null) === agent;
/**
 * A question's answer: each question's text to its label, or a multi-select's to its labels. A permission's: allow or deny. A
 * plan's, the terminal's three (#892): approved in auto mode or reviewing each edit, or sent back with what to change.
 */
export type Reply =
  | { answers: Record<string, string | string[]> }
  | { decision: "allow" | "deny" }
  | { decision: "allow"; mode: PlanMode }
  | { decision: "deny"; message: string };

// The open requests the server last sent, and the session (its latest conversation) they were taken for; an empty list once it says it
// has none for it, null while the page watches none.
let current: { session: string; asks: Ask[] } | null = null;
let redraw = () => {};
// The requests answered, which the server may still send until their hooks take the answers.
const sent = new Set<string>();
// The answer sent last, so the plan view can say how a plan it showed was answered before its decision comes (#892); dropped when the
// server refuses it.
let lastSent: { nonce: string; reply: Reply } | null = null;
// The permission answered for the session's oldest block. Another agent may answer before the block clears.
let answeredPermission: { nonce: string; session: string; agent: string | null; since: number } | null = null;

/** The answer the page sent last to request `nonce`, null if it was not the last one sent. */
export const sentTo = (nonce: string): Reply | null => (lastSent?.nonce === nonce ? lastSent.reply : null);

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
  here().find(
    (ask) =>
      askKind(ask.tool_name) === "question" &&
      (ask.agent_id ?? null) === question.agent &&
      same(ask.tool_input.questions, question.questions),
  ) ?? null;

/** The open plan and permission requests, oldest first (danielrispler/Falinks#478): the core keeps no question for either. */
export const openDecisions = () => here().filter((ask) => askKind(ask.tool_name) !== "question");

// The open requests the page holds for the shown session, none for another. A new selection draws its view before the server answers
// for it, while `current` still holds the session left (#892).
const here = (): Ask[] => (current !== null && current.session === shown().session ? current.asks : []);

/**
 * Whether the page holds the server's open requests for `session` (#892): it is shown, watched and the server answered for it. Until then
 * a plan missing from them may still wait.
 */
export const asksKnown = (session: Pick<Session, "id" | "resume_id">) =>
  current !== null && current.session === (session.resume_id || session.id) && current.session === shown().session;

// Whether `session` is Claude Code's, the one agent whose answer hook waits for the page (D24).
const answersHere = (session: Pick<Session, "capabilities"> | undefined) => session?.capabilities.agent === "claude";

const permissionFor = (ask: Ask, agent: string | null) => askKind(ask.tool_name) === "permission" && (ask.agent_id ?? null) === agent;

/** Only direct a permission to the terminal once the asks are known. A press drops the buttons before the session
 * update clears the block, so remember that answer for this wait alone (#1434). */
export function permissionInTerminal(session: Session): boolean {
  const asker = session.asker;
  if (asker?.on !== "permission") return false;
  if (!answersHere(session)) return true;
  if (!asksKnown(session)) return false;
  const answered = answeredPermission;
  if (answered?.session === (session.resume_id || session.id) && answered.agent === asker.agent && answered.since === asker.since) return false;
  return !here().some((ask) => permissionFor(ask, asker.agent));
}

// The shown session's calls whose answer hook stopped waiting for the page (#892), none for another agent's. A session from
// before #894 holds no list.
const stopped = (): AskedCall[] => {
  const session = studio.selection?.session;
  return answersHere(session) ? (session?.stopped_waiting ?? []) : [];
};

/** Whether the answer hook stopped waiting for `question` (#892): the page says it timed out. */
export const timedOut = (question: Pick<Question, "questions" | "agent">) =>
  stopped().some((call) => askKind(call.tool) === "question" && call.agent === question.agent && same(call.input.questions, question.questions));

/** The shown session's plans whose answer hook stopped waiting for the page (#892), oldest first. */
export const timedOutPlans = () => stopped().filter((call) => askKind(call.tool) === "plan");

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
  const selected = answersHere(selection?.session) ? selection?.session : undefined;
  // The hook's payload names the latest conversation, which a `/clear` changes, not the row (danielrispler/Falinks#474).
  const session = selected ? selected.resume_id || selected.id : null;
  return { session, agent: selection?.agent ?? null };
};

// Docks `asks`, the shown session's open requests whose cards show in the view and that were not answered here.
function take(asks: Ask[]) {
  const { session, agent } = shown();
  for (const nonce of sent) if (!asks.some((ask) => ask.nonce === nonce)) sent.delete(nonce);
  const open = asks.filter((ask) => cardShown(ask, agent) && !sent.has(ask.nonce));
  const next = session === null ? null : { session, asks: open };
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
  if (current === null || !here().some((open) => open.nonce === ask.nonce)) return;
  const { session } = current;
  sent.add(ask.nonce);
  lastSent = { nonce: ask.nonce, reply };
  const asker = studio.selection?.session.asker;
  if (asker?.on === "permission" && permissionFor(ask, asker.agent)) {
    answeredPermission = { nonce: ask.nonce, session, agent: asker.agent, since: asker.since };
  }
  // An answer is an act in the view: the rail's mode is decided again (ticket #977), and its session is seen (#1019, "The read point"), by
  // its row's id. Context mode is what an answered session gets, so it stays: the next draw, before the server moves the session on, would
  // decide Decision mode and hold it (#1463).
  const row = studio.selection?.session.id;
  if (row !== undefined && shownMode(row) === "decision") releaseMode();
  if (row !== undefined) invoke("see_session", { id: row }).catch(failure("see_session"));
  current = { session, asks: current.asks.filter((open) => open.nonce !== ask.nonce) };
  redraw();
  const args = { session, nonce: ask.nonce, answers: null, decision: null, mode: null, message: null, ...reply };
  await invoke("answer", args).catch((e: unknown) => {
    // Refused (answered in the terminal first, or the hook stopped waiting): the page did not answer it.
    if (lastSent?.nonce === ask.nonce) lastSent = null;
    if (answeredPermission?.nonce === ask.nonce) answeredPermission = null;
    redraw();
    failure("answer", "error")(e);
  });
}
