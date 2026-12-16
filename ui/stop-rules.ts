// Always-on stop-rule tracking (#306): the page tells the server what was used, and the server keeps the log and counts.

import { failure, invoke } from "./dom.js";
import type { StopKind } from "./types.js";

/** A local calendar day, `2026-11-03`. */
export const localDay = (at: Date = new Date()) => {
  const two = (n: number) => String(n).padStart(2, "0");
  return `${at.getFullYear()}-${two(at.getMonth() + 1)}-${two(at.getDate())}`;
};

// A kind that counts days is told once a day per project (the server counts days, so more would only fill the log). `map-action` is an
// entered action on the map with no event of its own: a part's sheet opened, a session badge or a row of its list
// pressed (#562).
const dayKinds = new Set<StopKind>(["session", "map-open", "map-action"]);
// A kind about a PR's brief that is told once per PR (the server also keeps a brief's offer to once, across restarts).
const prKinds = new Set<StopKind>(["brief-offered", "unconfirmed-seen", "guard-offered"]);
const told = new Set<string>();

/** Tells the server that Daniel used something; brief events name their PR. Fire and forget: a failure is logged quietly, never shown. */
export function logStop(kind: StopKind, project: string | null = null, pr: number | null = null) {
  const day = localDay();
  const key = dayKinds.has(kind) ? `${day}|${kind}|${project}` : prKinds.has(kind) ? `${kind}|${project}|${pr}` : null;
  if (key !== null) {
    if (told.has(key)) return;
    told.add(key);
  }
  invoke("stop_log", { kind, project, day, pr }).catch(failure("stop_log"));
}
