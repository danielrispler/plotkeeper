// The rail's two modes and their hold (spec #967, ticket #977), which generalise "Where we were"'s rule (danielrispler/plotkeeper#124):
// decided when Daniel selects the session, kept while he reads. Context mode's "since you looked" is the session panel's snapshot now
// (`session-panel.ts`, #1023), which keeps what it shows while he reads.

import type { Session } from "./types.js";

/**
 * The rail's two modes (spec #967, "The rail (page)"): Decision mode while the session needs Daniel (a question, a plan, a permission, a
 * blocked command or a round), Context mode otherwise.
 */
export type Mode = "decision" | "context";
export const modeOf = (state: Session["state"]): Mode => (state === "needs_you" ? "decision" : "context");

/** The mode on screen and what it was decided from (ticket #977): the session and its turn count. `released`: Daniel acted in the view. */
export type Hold = { session: string; turns: number; mode: Mode; released: boolean };
type Held = Pick<Session, "id" | "state" | "turns">;
const decided = (session: Held): Hold => ({ session: session.id, turns: session.turns.length, mode: modeOf(session.state), released: false });

/**
 * The mode for `session`, given the one held: decided when the session is selected (no hold, or another session's), and kept while Daniel
 * reads, in both directions, so only the layout waits. A prompt (a turn added) or an act in the view (`released`) decides it again. A
 * release that decides the same mode lasts until a draw decides another, as Send's does: the server moves the session on after the reply
 * is sent.
 */
export function heldMode(hold: Hold | null, session: Held): Hold {
  if (hold === null || hold.session !== session.id || hold.turns !== session.turns.length) return decided(session);
  if (hold.released) {
    // An act that leaves the mode as it was stays released, so the draw after the server moves the session on decides again (#978).
    const next = decided(session);
    return next.mode === hold.mode ? { ...next, released: true } : next;
  }
  return hold;
}

// The mode on screen, for the selected session.
let held: Hold | null = null;

/** The mode to draw `session` in now (`heldMode`), kept as the one on screen. */
export function railMode(session: Held): Hold {
  held = heldMode(held, session);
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
/** Daniel selected a session, or none: the next draw decides the mode afresh. */
export function forgetMode() {
  held = null;
}
