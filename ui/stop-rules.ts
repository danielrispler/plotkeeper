// Always-on stop-rule tracking (#306): the page tells the server what was used, and the server keeps the log and counts.

import { failure, invoke } from "./dom.js";
import type { StopKind } from "./types.js";

/** A local calendar day, `2026-11-03`. */
export const localDay = (at: Date = new Date()) => {
  const two = (n: number) => String(n).padStart(2, "0");
  return `${at.getFullYear()}-${two(at.getMonth() + 1)}-${two(at.getDate())}`;
};

// A kind that counts days is told once a day per project (the server counts days, so more would only fill the log). `map-action` is an
// entered action on the map with no event of its own: a part's sheet opened, an agent, a count or a row of its list
// pressed (#562).
const dayKinds = new Set<StopKind>(["session", "map-open", "map-action"]);
// A kind about a PR's brief that is told once per PR (the server also keeps a brief's offer to once, across restarts).
const prKinds = new Set<StopKind>(["brief-offered", "unconfirmed-seen", "guard-offered"]);
const told = new Set<string>();

/** Tells the server that Daniel used something; brief events name their PR. Fire and forget: a failure is logged quietly, never shown. */
export function logStop(kind: StopKind, project: string | null = null, pr: number | null = null, ms?: number) {
  const day = localDay();
  const key = dayKinds.has(kind) ? `${day}|${kind}|${project}` : prKinds.has(kind) ? `${kind}|${project}|${pr}` : null;
  if (key !== null) {
    if (told.has(key)) return;
    told.add(key);
  }
  invoke("stop_log", { kind, project, day, pr, ...(ms === undefined ? {} : { ms }) }).catch(failure("stop_log"));
}

// performance.now() starts at navigation. A reload loses the click, so it cannot report a partial build time.
let scanned = false;
const builds = new Map<string, { start: number; words: boolean; live?: number }>();
type Mark = "scan" | "build" | "words" | "live" | "interact" | "cancel";

export function markMap(mark: Mark, project: string, now = performance.now()) {
  if (mark === "scan") {
    if (!scanned) logStop("map-scan-clickable", project, null, Math.round(now));
    scanned = true;
    return;
  }
  if (mark === "build") {
    builds.set(project, { start: now, words: false });
    return;
  }
  const run = builds.get(project);
  if (!run) return;
  if (mark === "cancel") {
    builds.delete(project);
  } else if (mark === "interact") {
    if (run.live === undefined) return;
    logStop("map-first-interaction", project, null, Math.round(now - run.live));
    builds.delete(project);
  } else if (run.live === undefined) {
    // A fast save can put the first words straight on the live canvas.
    const ms = Math.round(now - run.start);
    if (!run.words) logStop("map-first-words", project, null, ms);
    run.words = true;
    if (mark === "live") {
      logStop("map-live-clickable", project, null, ms);
      run.live = now;
    }
  }
}
