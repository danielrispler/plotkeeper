// Small wording rules the page shares: counts with their noun, an agent's look on the map, and a reported line without the writer's "Agent says:".

import type { AgentHere } from "./map-live.js";

// "1 file", "3 files".
export const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

// A `reported` Body line without its leading "Agent says:", which each place that shows it words its own way.
export const withoutAgentSays = (line: string) => line.replace(/^agent says\b:?\s*/i, "");

/** An agent's look on the map in words (#1556): beside its logo wherever the map says what it is doing, so its colour never says it alone. */
export const lookWords: Record<AgentHere["look"], string> = { reading: "Reading", editing: "Editing", "needs-you": "Needs you", finished: "Finished" };
