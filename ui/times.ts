// Times (danielrispler/Falinks#473): how long a session, its turn, its step and its checks have run, from the core's
// timestamps. Running times count up once a second.

import type { ListedCheck, Phase, Session, Span, Work } from "./types.js";

// A duration, such as "45s", "12m" or "2h 05m".
export function duration(ms: number): string {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes}m`;
  return `${Math.floor(minutes / 60)}h ${String(minutes % 60).padStart(2, "0")}m`;
}

// A clock at minute level (danielrispler/Falinks#571): nothing in its first minute, so no "Step 0s", and no second ticks.
const clock = (label: string, span: Span) => (now: number) => {
  const ms = (span.end ?? now) - span.start;
  return ms < 60_000 ? "" : `${label} ${duration(ms)}`;
};

// A time: its hover, and how to draw it at a time, such as "Turn 12m".
export type Time = [title: string, draw: (now: number) => string];

// The session's, its latest turn's and the step's times, each labelled with hover text (danielrispler/Falinks#517,
// decision 4), such as "Session 2h 05m", "Turn 12m" and "Step 3m", each empty in its first minute.
// An ended session's time stops at its last event.
export function times(session: Pick<Session, "state" | "started_at" | "last_event_at" | "turn_span">, step: Span | null): Time[] {
  const end = session.state === "ended" ? session.last_event_at : null;
  const parts: Time[] = [["Time since the session started", clock("Session", { start: session.started_at, end })]];
  const turn = session.turn_span;
  if (turn) parts.push(["Time on the current prompt", clock("Turn", turn)]);
  if (step) parts.push(["Time on the current step", clock("Step", step)]);
  return parts;
}

// A check's time: how long it took, or while it runs, against its typical time ("3m of usually 7m").
export function checkTime(line: ListedCheck, now: number): string {
  const took = duration((line.ended_at ?? now) - line.started_at);
  return line.status === "running" && line.typical_ms !== null ? `${took} of usually ${duration(line.typical_ms)}` : took;
}

const phaseNames: Record<Phase, string> = {
  orienting: "Orienting",
  designing: "Designing",
  implementing: "Implementing",
  checking: "Checking",
  reviewing: "Reviewing",
  opening_pr: "Opening the PR",
  waiting_on_ci: "Waiting on CI",
  merged: "Merged",
};

// The phase and the estimate (danielrispler/Falinks#475), such as "Implementing · est. 16m–29m left", or
// "Implementing · depends on you" in place of a time while the session waits on Daniel; the phase
// alone with no estimate yet (danielrispler/Falinks#571); empty before the first phase. A passed lower bound reads
// "est. up to 12m left" and a passed upper bound "past its estimate" (spec #658).
export function estimateText(work: Pick<Work, "phases" | "estimate">): string {
  const phase = work.phases.at(-1)?.phase;
  if (phase === undefined) return "";
  if (phase === "merged") return phaseNames.merged;
  const range = work.estimate.range;
  if (work.estimate.depends_on_you) return `${phaseNames[phase]} · depends on you`;
  if (range === null) return phaseNames[phase];
  // A lower bound under a minute reads "up to" the upper; an upper bound under a minute is said in words (spec #658).
  if (range[1] < 60_000) return `${phaseNames[phase]} · past its estimate`;
  if (range[0] < 60_000) return `${phaseNames[phase]} · est. up to ${duration(range[1])} left`;
  return `${phaseNames[phase]} · est. ${duration(range[0])}–${duration(range[1])} left`;
}

// The elements whose text counts up, each with the key of what it counts, and how to draw each key's time, from its latest draw.
const counting = new Map<HTMLElement, string>();
const drawn = new Map<string, (now: number) => string>();

/**
 * Sets `node`'s text from `draw` now, and again each second while it is in the window. `key`, its `data-key`, names the one thing it
 * counts (spec #661): `patch` keeps the node a draw before made for the same key, and that node counts on with this draw's `draw`.
 */
export function counts(node: HTMLElement, draw: (now: number) => string, key: string): HTMLElement {
  node.textContent = draw(Date.now());
  node.dataset.key = `count ${key}`;
  counting.set(node, key);
  drawn.set(key, draw);
  tickOn();
  return node;
}

// The once-a-second tick starts with the first count, not when this file loads: a test that imports a screen holding a count would
// otherwise never exit. In Node it is `unref`ed for the same reason; a browser's timer has no `unref`.
let ticking = false;
function tickOn() {
  if (ticking || typeof setInterval !== "function") return;
  ticking = true;
  const timer: unknown = setInterval(() => {
    const now = Date.now();
    for (const [node, key] of counting) {
      const next = drawn.get(key)?.(now) ?? "";
      if (!node.isConnected) counting.delete(node);
      else if (node.textContent !== next) node.textContent = next; // a minute clock changes once a minute
    }
    const counted = new Set(counting.values());
    for (const key of [...drawn.keys()]) if (!counted.has(key)) drawn.delete(key);
  }, 1000);
  (timer as { unref?: () => void }).unref?.();
}
