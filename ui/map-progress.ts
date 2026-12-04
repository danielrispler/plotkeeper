// The Map draft's one bar (spec danielrispler/plotkeeper#1092, "Progress", stories 16-22; ticket #1097): how far the whole draft is, a phase
// line and the time left, from the Map draft's group states, when the page saw each change, and the size of each group's parts. The page
// reads it on each draw and each half-second tick (`map-draft.ts`); this file holds no timer and touches no page, so a test replays a
// recorded draft through it.
//
// Its times come from the repository: a writer's seconds follow the parts it writes and, loosely, how many files they hold; a reviewer's
// follow the parts alone. The constants below are the prototype's fit as spec #1092 gives it ("Progress": writers over 32 runs, mean miss
// 3.7 s; reviewers mean miss 5.8 s). The steps finished in this run scale the rest. The bar is time spent over time spent plus the longest path left; it never goes
// back, leaves room for Fixing flags until every first reviewer answered, and keeps a minimum pace while a step runs.

import type { MapDraft } from "./types.js";

export type Phase = "Writing" | "Checking" | "Fixing flags" | "Ready";
/** What the bar shows: its fill from 0 to 1, the phase, the time left in words, and whether a step still runs. */
export type Bar = { fill: number; phase: Phase; said: string; running: boolean };
type Group = Pick<MapDraft["groups"][number], "parts" | "zones" | "state" | "redraft" | "undone" | "check">;

const writerSeconds = (parts: number, files: number) => 3.0 + 3.8 * parts + 6.8 * Math.log10(1 + files);
const reviewerSeconds = (parts: number) => 16 + 2.9 * parts;
// A part the scan gave no count, as when the page reloads mid-draft before the scan answers.
const unknownFiles = 20;
const ratioOf = (seen: number[]) => (seen.length ? Math.min(Math.max(seen.reduce((a, b) => a + b, 0) / seen.length, 0.6), 2.5) : 1);
const words = (seconds: number) => (seconds < 10 ? "a few seconds left" : seconds < 60 ? `about ${Math.round(seconds / 5) * 5} s left` : `about ${Math.round(seconds / 60)} min left`);
const live = (group: Group) => !group.undone;
const runs = (group: Group) => group.state === "waiting" || group.state === "writing" || group.state === "checking";
const failed = (group: Group) => group.state === "writer-failed" || group.state === "reviewer-failed";
/** Whether a step of the draft still runs or waits to: a group not set aside that is not done or failed. */
export const stepsRun = (groups: Group[]) => groups.some((group) => live(group) && runs(group));
const zoneGroup = (group: Group) => group.zones.length > 0 && group.parts.length === 0;

// A group's writer and reviewer estimates, in seconds: a zone group's writer reads its zones' parts' text, not files; Update map's
// still-true check (`check`) has no writer.
function estimates(group: Group, files: Record<string, number>): [number, number] {
  const zone = zoneGroup(group);
  const size = zone ? group.zones.length : group.parts.length;
  const held = group.parts.reduce((sum, id) => sum + (files[id] ?? unknownFiles), 0);
  return [group.check ? 0 : writerSeconds(size, zone ? 0 : held), reviewerSeconds(size)];
}

// The seconds a draft first seen part way, as after a reload, is taken to have run: its longest finished path, by the estimates.
function covered(groups: Group[], files: Record<string, number>): number {
  const spent = groups.filter((group) => live(group) && group.parts.length > 0).map((group) => {
    const [w, r] = estimates(group, files);
    return group.state === "done" ? w + r : group.state === "checking" || group.state === "reviewer-failed" ? w : 0;
  });
  return Math.max(0, ...spent);
}

// The phase: while nothing runs, a failed group left to retry shows the step that failed.
function phaseOf(groups: Group[], ready: boolean): Phase {
  if (ready) return "Ready";
  const now = groups.filter(live);
  if (now.some((group) => group.redraft && (group.state === "writing" || group.state === "checking"))) return "Fixing flags";
  if (now.some((group) => !group.redraft && group.parts.length && group.state === "writing")) return "Writing";
  if (!stepsRun(groups) && now.some((group) => group.state === "writer-failed")) return "Writing";
  return "Checking";
}

// What one draft's bar remembers between reads: when it was first seen, each group's state and since when, how the finished writers and
// reviewers compared with their estimates, the fill shown and when, and where a refill started.
type Memory = {
  start: number | null;
  at: Map<number, [string, number]>;
  writes: number[];
  checks: number[];
  shown: number;
  last: number | null;
  anchor: { from: number; at: number } | null;
};

// Seconds left on the longest path: each group's writer then its reviewer, groups side by side, the zone run after the writers; and whether a
// step has run past nine tenths of its estimate.
function secondsLeft(run: Memory, groups: Group[], files: Record<string, number>, now: number): { left: number; over: boolean } {
  let [writersLeft, zoneLeft, over] = [0, 0, false];
  groups.forEach((group, i) => {
    const [w0, r0] = estimates(group, files);
    const before = run.at.get(i);
    if (before?.[0] !== group.state) {
      // A step that just ended, seen from its start: how long it took against its estimate scales the rest of the run.
      if (before?.[0] === "writing" && group.state === "checking") run.writes.push((now - before[1]) / 1000 / w0);
      if (before?.[0] === "checking" && group.state === "done") run.checks.push((now - before[1]) / 1000 / r0);
      run.at.set(i, [group.state, now]);
    }
    if (!live(group)) return;
    const elapsed = (now - (run.at.get(i)?.[1] ?? now)) / 1000;
    const [w, r] = [w0 * ratioOf(run.writes), r0 * ratioOf(run.checks)];
    // A step past its estimate is taken to need about another third of what it has taken so far, so its time left grows with it.
    const rest = (estimate: number) => {
      if (elapsed > estimate * 0.9) over = true;
      return Math.max(estimate - elapsed, 0.35 * elapsed, 2);
    };
    const left = group.state === "writing" ? rest(w) + r : group.state === "checking" ? rest(r) : group.state === "waiting" ? w + r : 0;
    if (zoneGroup(group)) zoneLeft = left;
    else writersLeft = Math.max(writersLeft, left);
  });
  const zoneWaits = groups.some((group) => zoneGroup(group) && group.state === "waiting");
  return { left: zoneWaits ? writersLeft + zoneLeft : Math.max(writersLeft, zoneLeft), over };
}

// The fill while a step runs, from `raw`, time spent over time spent plus time left, scaled to `top`, the share of the track the steps
// known so far may fill.
function runningFill(run: Memory, raw: number, top: number, left: number, now: number): number {
  let next = raw;
  if (raw >= run.shown) run.anchor = null;
  else {
    // New work came after the bar had passed it (a rewrite, a step running long): the rest of the track fills by that work's own progress,
    // from where the bar stands, so it keeps moving rather than waiting for the estimate to catch up.
    run.anchor ??= { from: run.shown, at: now };
    const since = (now - run.anchor.at) / 1000;
    next = run.anchor.from + Math.max(top - run.anchor.from, 0) * 0.95 * (since / (since + left));
  }
  // A minimum pace: each moment covers a share of what is left of the track, sized by the time left, so the bar slows near the end but
  // never stands still, and stops short of the end until the draft is ready.
  const dt = Math.min((now - (run.last ?? now)) / 1000, 2);
  return Math.min(Math.max(next, run.shown + (1 - run.shown) * Math.min(dt / (4 * (left + 10)), 0.05)), 0.97);
}

/**
 * One draft's bar: each call takes the groups as they stand, the scan's file count per part and the time in ms, and says the bar. It
 * remembers, between calls, when each group's state changed, how the finished steps compared with their estimate, and the fill shown.
 * `retry` says whether a failed group has Retry, as a First map draft's has: it is left to do, so the bar is not Ready. An Update map run has
 * none, so its failed step is over and a run that ends with one reaches Ready.
 */
export function progressRun(retry = true): (groups: Group[], files: Record<string, number>, now: number) => Bar {
  const run: Memory = { start: null, at: new Map(), writes: [], checks: [], shown: 0, last: null, anchor: null };
  return (groups, files, now) => {
    run.start ??= now - covered(groups, files) * 1000;
    const { left, over } = secondsLeft(run, groups, files, now);
    const ready = groups.length > 0 && groups.filter(live).every((group) => group.state === "done" || (!retry && failed(group)));
    const running = stepsRun(groups);
    const elapsed = (now - run.start) / 1000;
    // Until every first reviewer has answered, a flag and its rewrite may still come: the first pass fills to 85% and leaves the rest for
    // Fixing flags; with no flag the bar goes on to the end.
    const flagsMayCome = groups.some((group) => live(group) && !group.redraft && group.parts.length > 0 && runs(group));
    const top = flagsMayCome ? 0.85 : 1;
    const raw = elapsed + left > 0 ? Math.min(elapsed / (elapsed + left), 0.99) * top : 0;
    const next = ready ? 1 : running ? runningFill(run, raw, top, left, now) : run.shown;
    run.shown = Math.max(run.shown, next);
    run.last = now;
    const said = ready || !running ? "" : over ? "taking a little longer than usual" : words(left);
    return { fill: run.shown, phase: phaseOf(groups, ready), said, running };
  };
}
