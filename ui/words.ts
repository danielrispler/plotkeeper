// Small wording rules the page shares: counts with their noun, an agent's look on the map, and a reported line without the writer's "Agent says:".

import type { AgentHere } from "./map-live.js";
import { LIMIT_WAIT, type Session, type SessionState, type Transcript, type Turn } from "./types.js";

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

/** An agent's look on the map in words (#1556): beside its logo wherever the map says what it is doing, so its colour never says it alone. */
export const lookWords: Record<AgentHere["look"], string> = { reading: "Reading", editing: "Editing", "needs-you": "Needs you", finished: "Finished" };
