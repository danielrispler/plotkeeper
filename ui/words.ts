// Small wording rules the page shares: counts with their noun, an agent's look on the map, and a reported line without the writer's "Agent says:".

import { text } from "./elements.js";
import type { AgentHere } from "./map-live.js";
import { LIMIT_WAIT, stateLabels, type Removed, type Session, type SessionState, type Transcript, type Turn } from "./types.js";

// "1 file", "3 files".
export const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

// A `reported` Body line without its leading "Agent says:", which each place that shows it words its own way.
export const withoutAgentSays = (line: string) => line.replace(/^agent says\b:?\s*/i, "");

type Shown = Pick<Session, "state"> & { transcript?: Pick<Transcript, "limit_wait"> };
/** The state the page tells: the session's own, or that its agent waits for its usage limit to reset (#1672). */
export const shownState = ({ state, transcript }: Shown): SessionState | typeof LIMIT_WAIT => (state === "running" && transcript?.limit_wait ? LIMIT_WAIT : state);

/** What a turn that ended on an error says of it, with the agent's own reason (#1672); null for any other turn. */
export const stoppedOn = (turn: Pick<Turn, "error"> | null | undefined): string | null =>
  turn?.error == null ? null : ["Stopped on an error", turn.error].filter(Boolean).join(" · ");

/**
 * What the line of a session's turn says of the error it ended on, `failed` for the colour of a failed check. While the agent waits for its
 * usage limit to reset, its latest turn has the agent's words alone, in the plain colour. Null for a turn with no error.
 */
export function endedOn(session: Shown & Pick<Session, "turns">, index: number | null): { line: string; failed: boolean } | null {
  const turn = index === null ? null : session.turns[index];
  if (index === session.turns.length - 1 && shownState(session) === LIMIT_WAIT) return turn?.error ? { line: turn.error, failed: false } : null;
  const line = stoppedOn(turn);
  return line === null ? null : { line, failed: true };
}

/** An agent's look on the map in words (#1556): beside its logo wherever the map says what it is doing, so its colour never says it alone. */
export const lookWords: Record<AgentHere["look"], string> = { reading: "Reading", editing: "Editing", "needs-you": "Needs you", finished: "Finished" };

/** What the map says `one` does: its look, or that its session waits for its usage limit to reset (#1672). */
export const doing = ({ look, session, subagent }: Pick<AgentHere, "look" | "session" | "subagent">): string =>
  subagent === null && shownState(session) === LIMIT_WAIT ? stateLabels[LIMIT_WAIT] : lookWords[look];

// What the server leaves out of what plotkeeper keeps and sends, said the same way wherever it shows.

/** A file whose lines plotkeeper does not keep (`not_kept`). */
export const NOT_KEPT = "Contents not kept: this file's name says it holds a secret, or its text may come from one.";
/** A call whose input plotkeeper does not keep (`studio_not_kept`). */
export const NOT_SHOWN = "Contents not shown. See your terminal.";
/** A text that was not sent to a model (`not_sent`). */
export const NOT_SENT = "Not sent: the secret check failed.";

/** "2 secrets removed before sending: GitHub token, private key": every secret counted, each kind named once. Null when none was. */
export function removedLine(removed: Removed[] | undefined): string | null {
  if (!removed?.length) return null;
  const count = removed.reduce((total, each) => total + each.count, 0);
  return `${plural(count, "secret")} removed before sending: ${[...new Set(removed.map((each) => each.kind))].join(", ")}`;
}

/** `removedLine` as the node a view appends; none when nothing was removed. */
export function removedNodes(removed: Removed[] | undefined, tag: "p" | "span" = "p"): HTMLElement[] {
  const line = removedLine(removed);
  return line === null ? [] : [text(tag, line, "removed-line")];
}
