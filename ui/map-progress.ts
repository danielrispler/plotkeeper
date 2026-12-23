// First map advances when a writer group or a review lands. The tick only changes the time left.
// Update map keeps its size-based estimate and phase list (#1097).
import { buildRange } from "./map-model.js";
import type { MapDraft } from "./types.js";

export type Phase = "Reading your code" | "Double-checking" | "Writing" | "Checking" | "Fixing flags" | "Saving your map" | "Not saved" | "Ready";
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

type Progress = (groups: Group[], files: Record<string, number>, now: number, msPerPart?: number | null) => Bar;
const written = (group: Group) => group.state === "checking" || group.state === "done" || group.state === "reviewer-failed";
const original = (group: Group) => live(group) && !group.redraft && group.parts.length > 0;
export const hasWords = (groups: Group[]) => groups.some((group) => original(group) && written(group));

function firstMap(start?: number): Progress {
  let shown = 0;
  let completed = 0;
  return (groups, _files, now, msPerPart) => {
    // The range's upper end, so a build still inside the range it promised is never said to run long.
    const [, total] = buildRange(groups.filter(original).reduce((n, group) => n + group.parts.length, 0), msPerPart);
    const active = groups.filter(live);
    const done = active.length > 0 && active.every((group) => group.state === "done");
    const running = stepsRun(active);
    // Its last step is the save, which the page ends as Ready by showing the live map.
    const phase = done ? "Saving your map" : !hasWords(active) ? "Reading your code"
      : active.some((group) => original(group) && group.state === "writing") ? "Writing" : "Double-checking";
    const landed = active.reduce((n, group) => n + Number(written(group)) + Number(group.state === "done"), 0);
    // On reload we only know which steps have finished. Count a writer and a review per group.
    start ??= now - total * landed / Math.max(1, 2 * active.length);
    const elapsed = now - start;
    if (landed > completed) {
      shown = Math.max(shown, Math.min(0.97, elapsed / total));
      completed = landed;
    }
    const said = !running ? "" : elapsed >= total ? "taking a little longer than usual" : words((total - elapsed) / 1000);
    return { fill: done ? 1 : shown, phase, said, running };
  };
}

/** First map lets a failed group retry. Update map finishes with any failed groups set aside. */
export function progressRun(retry = true, start?: number): Progress {
  if (retry) return firstMap(start);
  const run: Memory = { start: null, at: new Map(), writes: [], checks: [], shown: 0, last: null, anchor: null };
  return (groups, files, now) => {
    run.start ??= now - covered(groups, files) * 1000;
    const { left, over } = secondsLeft(run, groups, files, now);
    const ready = groups.length > 0 && groups.filter(live).every((group) => group.state === "done" || failed(group));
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
