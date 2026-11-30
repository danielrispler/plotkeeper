// The rail's two modes and their hold (spec #967, ticket #977), which generalise "Where we were"'s rule (danielrispler/plotkeeper#124):
// decided when Daniel selects the session, kept while he reads. Context mode keeps "Where we were"'s "since you looked" line, shown when
// that banner would have shown.

import type { Session, Since } from "./types.js";

// A session whose last turn ended this long ago, with unseen turns, shows "since you looked".
const bannerAfter = 15 * 60_000;

// Whether "since you looked" shows when Daniel selects the session: an idle or ended one with a turn, or one with unseen turns
// whose last turn ended `bannerAfter` ago or more.
export function showsBanner(session: Pick<Session, "state" | "unseen" | "turns">, now: number): boolean {
  const last = session.turns.at(-1);
  if (!last) return false;
  if (session.state === "idle" || session.state === "ended") return true;
  return session.unseen === true && last.ended_at !== null && now - last.ended_at >= bannerAfter;
}

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

// "2 turns · 4 files · checks passed"; a check that failed or only ran is counted by itself.
export function sinceText(since: Since): string {
  if (since.turns === 0) return "Nothing new since you looked";
  const checks = since.failed || since.ran ? [`${since.passed} passed`, `${since.failed} failed`, `${since.ran} ran`].filter((part) => !part.startsWith("0 ")).join(", ") : since.passed ? "passed" : "";
  return [plural(since.turns, "turn"), ...(since.files ? [plural(since.files, "file")] : []), ...(checks ? [`checks ${checks}`] : [])].join(" · ");
}

/**
 * The rail's two modes (spec #967, "The rail (page)"): Decision mode while the session needs Daniel (a question, a plan, a permission, a
 * blocked command or a round), Context mode otherwise.
 */
export type Mode = "decision" | "context";
export const modeOf = (state: Session["state"]): Mode => (state === "needs_you" ? "decision" : "context");

/**
 * The mode on screen and what it was decided from (ticket #977): the session, its turn count, and the "since you looked" line, which shows
 * only when the session is selected and "Where we were" would have shown. `released`: Daniel acted in the view.
 */
export type Hold = { session: string; turns: number; mode: Mode; since: Since | null; released: boolean };
type Held = Pick<Session, "id" | "state" | "unseen" | "turns" | "since_looked">;
const decided = (session: Held, since: Since | null): Hold => ({ session: session.id, turns: session.turns.length, mode: modeOf(session.state), since, released: false });

/**
 * The mode for `session`, given the one held: decided when the session is selected (no hold, or another session's), and kept while Daniel
 * reads, in both directions, so only the layout waits. A prompt (a turn added) or an act in the view (`released`) decides it again, with
 * no since line: he has looked. A release that decides the same mode lasts until a draw decides another, as Send's does: the server
 * moves the session on after the reply is sent.
 */
export function heldMode(hold: Hold | null, session: Held, now: number): Hold {
  if (hold === null || hold.session !== session.id) return decided(session, showsBanner(session, now) ? session.since_looked : null);
  if (hold.turns !== session.turns.length) return decided(session, null);
  if (hold.released) {
    // An act that leaves the mode as it was stays released, so the draw after the server moves the session on decides again (#978).
    const next = decided(session, null);
    return next.mode === hold.mode ? { ...next, released: true } : next;
  }
  return hold;
}

// The mode on screen, for the selected session.
let held: Hold | null = null;

/** The mode to draw `session` in now (`heldMode`), kept as the one on screen. */
export function railMode(session: Held, now: number): Hold {
  held = heldMode(held, session, now);
  return held;
}
/** The hold on screen, null before a session is selected; a new decision is a new object (the planning view reads which round it saw). */
export const shownHold = (): Hold | null => held;
/** The mode on screen for session `id`, null while another session's (or none) is. */
export const shownMode = (id: string): Mode | null => (held?.session === id ? held.mode : null);
/** Daniel acted in the view (an answer, Send, Copy & Jump, Accept all, opening a waiting plan): the next draw decides the mode again. */
export function releaseMode() {
  if (held) held = { ...held, released: true };
}
/** Daniel selected a session, or none: the next draw decides the mode afresh, with "since you looked". */
export function forgetMode() {
  held = null;
}
