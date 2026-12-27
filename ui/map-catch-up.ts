// The part catch-up's pure logic (spec #378, ticket #391; spec #548 Group 4). Split from `map-model.ts` by concern.

import { sentLine } from "./brief-writer-model.js";
import { counted, own } from "./map-model.js";
import { NOT_SENT } from "./words.js";
import type { BriefStep, BriefWriters, CatchUpDraft, CatchUpOffer, CatchUpStage, Fog, UnreadCommit, FogListEntry, MapState, StoredCatchUp, WhichMap } from "./types.js";

// ---- The part catch-up (spec #378, ticket #391): what a fogged part's sheet offers, from the server's `catch_ups`.

/**
 * The catch-up card's buttons (#636), the main one first: the part catch-up (or, for a part fogged by one PR whose brief lights it, that
 * chapter), then the quiet "Mark as caught up". A ready catch-up's says how many steps its outline has. A catch-up being written stays pressable:
 * the call that runs now (`stageLabel`) never blocks the sheet or the map. `why`: the reason the button is muted, when no catch-up can be
 * written and none is stored (#1671); the note says it too. The title of one a press would write says what is sent, to `who`.
 */
export type FogAction = { label: string; title: string; note: string | null; why: string | null; open: { kind: "catch-up" } | { kind: "chapter"; pr: number; chapter: number } };
export function fogActions(fog: Fog | undefined, offer: CatchUpOffer | undefined, who: BriefWriters | null = null): { main: FogAction | null; second: "Mark as caught up" | null } {
  if (!fog) return { main: null, second: null };
  if (!offer) return { main: null, second: "Mark as caught up" };
  const main: FogAction =
    offer.kind === "chapter"
      ? { label: `Read #${offer.pr}'s brief`, title: "Open the chapter of this PR's brief that covers this part", note: null, why: null, open: { kind: "chapter", pr: offer.pr, chapter: offer.chapter } }
      : {
          label: offer.outline ? `Catch up · ${counted(offer.outline.steps.length, "step", "steps")}` : "Catch up",
          title: `One story of what changed here since you caught up. Reading it to the end takes the mist off.${who && !offer.ready && !offer.writing && !offer.muted ? ` ${sentLine(who, "these commits' text, up to 64 KB of their diff, and your map")}` : ""}`,
          note: offer.muted ?? (offer.writing ? stageLabel(offer.stage)
            : offer.failed ? (offer.not_sent ? `${NOT_SENT} Press to try again` : "The last write failed; press to try again")
            : !offer.ready && !offer.older ? "the story starts in a few seconds" : null),
          why: offer.muted ?? null,
          open: { kind: "catch-up" },
        };
  return { main, second: "Mark as caught up" };
}

/**
 * What a catch-up opened while it was written waits for, read from the part's offer at each map draw: "wait" while a write runs, then
 * "open" once it is stored for the part's fog, else "stop" (its write failed, the part was cleared meanwhile, or no write runs).
 */
export function awaitedCatchUp(offer: CatchUpOffer | undefined): "open" | "stop" | "wait" {
  if (offer?.kind !== "catch-up") return "stop";
  if (offer.writing) return "wait";
  return offer.ready ? "open" : "stop";
}

/** The catch-up card's count line (#636): how many fog entries landed since Daniel caught up on the part. */
export const changesLine = (n: number): string => `${counted(n, "change", "changes")} since you caught up`;

/** The commits placed on this part by the same server read that supplies its mist. */
export const unreadCommits = (state: MapState, part: string): UnreadCommit[] => own(state.unread, part)?.commits ?? [];

/**
 * What "Read the one you have" (#638) says the older catch-up covers, of the part's fog entries (`entries`): how many of them, then each, a PR
 * by its number and a direct push by its short commit, in the catch-up's order.
 */
export function olderLine(older: { fog: string[] }, entries: Pick<UnreadCommit, "commit" | "pr">[]): string {
  const names = older.fog.map((commit) => {
    const pr = entries.find((e) => e.commit === commit)?.pr;
    return pr == null ? commit.slice(0, 7) : `#${pr}`;
  });
  return `Covers ${older.fog.length} of ${counted(entries.length, "change", "changes")}: ${names.join(", ")}`;
}

/**
 * What the waiting card says of a part catch-up's write (#450): the call that runs now, "Writing…" until the server says.
 * A fixing stage's count covers every flagged item, the code checks' (a long label or body) as well as the claim check's,
 * so it says "problems", not "claims".
 */
export function stageLabel(stage: CatchUpStage | undefined): string {
  if (stage?.kind === "checking") return "Checking claims…";
  if (stage?.kind === "fixing") return `Fixing ${stage.claims} ${stage.claims === 1 ? "problem" : "problems"}…`;
  return "Writing…";
}

/**
 * The number a part catch-up plays under in `briefPlayer`: a negative one, which no PR has, one per project, map, part and fog list, so a
 * catch-up rewritten for a new fog list starts at its first step rather than where the old story was left.
 */
export function catchUpIds(): (project: string, which: WhichMap, part: string, fog: string[]) => number {
  const ids = new Map<string, number>();
  return (project, which, part, fog) => {
    const key = `${project}|${which}|${part}|${fog.join(",")}`;
    const id = ids.get(key) ?? -(ids.size + 1);
    ids.set(key, id);
    return id;
  };
}

/**
 * A long part catch-up's full fog list, one line per entry, oldest first: a PR by its number and title, a direct push by its subject and
 * short commit.
 */
export function fogListLines(entries: FogListEntry[]): string[] {
  return entries.map((e) => (e.pr === null ? `${e.title} (${e.commit.slice(0, 7)}, no PR)` : `#${e.pr} ${e.title}`));
}

// ---- A catch-up read while it is written (#1229).

/**
 * Where a step of the story stands: its claims wait for their check, hold, are being rewritten, were rewritten, or could not be confirmed.
 * `better`: the rewrite of a step Daniel has already seen, shown only when he asks, so nothing he read changes by itself. `news`: what came
 * of its check after he saw it, which he has not looked at yet.
 */
export type StepMark = { state: "checking" | "checked" | "fixing" | "corrected" | "unconfirmed"; seen: boolean; news: boolean; better?: BriefStep };
/** The story as it is read: its steps, growing in place, and the mark of each one the writer wrote; code's own pages have none. */
export type Stream = { started: number; steps: BriefStep[]; marks: Map<BriefStep, StepMark>; stage: CatchUpStage; state: "writing" | "complete" | "stopped" };

const CODE_PAGES = new Set(["What landed", "Where", "Also changed"]);
const addStep = (stream: Stream, step: BriefStep, state: StepMark["state"]) => {
  stream.steps.push(step);
  if (!CODE_PAGES.has(step.k)) stream.marks.set(step, { state, seen: false, news: false });
};

export function streamOf(draft: CatchUpDraft): Stream {
  const stream: Stream = { started: draft.started, steps: [], marks: new Map(), stage: draft.stage, state: "writing" };
  growStream(stream, draft);
  return stream;
}

/** The draft grew: the steps that came are added, and each mark says what runs on its step. */
export function growStream(stream: Stream, draft: CatchUpDraft) {
  for (const step of (draft.catch_up.brief.chapters[0]?.steps ?? []).slice(stream.steps.length)) addStep(stream, step, "checking");
  stream.stage = draft.stage;
  stream.state = "writing";
  if (draft.stage.kind !== "fixing") return;
  stream.steps.forEach((step, i) => {
    const mark = stream.marks.get(step);
    if (mark) mark.state = draft.fixing.includes(i) ? "fixing" : "checked";
  });
}

/** The write ended, its story stored: a step not seen yet becomes the stored one, and a seen one keeps its words until he takes the rewrite. */
export function finishStream(stream: Stream, stored: StoredCatchUp) {
  const said = (step: BriefStep) => JSON.stringify({ ...step, flags: [], cites: [] });
  (stored.brief.chapters[0]?.steps ?? []).forEach((step, i) => {
    const old = stream.steps[i];
    const state = step.flags.length ? "unconfirmed" : "checked";
    if (!old) return addStep(stream, step, state);
    const mark = stream.marks.get(old);
    if (!mark) return;
    if (said(old) === said(step)) {
      old.flags = step.flags;
      Object.assign(mark, { state, news: mark.seen && state === "unconfirmed" });
    } else if (mark.seen) Object.assign(mark, { state: "corrected", news: true, better: step });
    else replaceStep(stream, old, step);
  });
  stream.state = "complete";
}

function replaceStep(stream: Stream, old: BriefStep, step: BriefStep) {
  const seen = stream.marks.get(old)?.seen ?? false;
  stream.steps.splice(stream.steps.indexOf(old), 1, step);
  stream.marks.delete(old);
  stream.marks.set(step, { state: step.flags.length ? "unconfirmed" : "corrected", seen, news: false });
}

/** He asked for the rewrite of `step`: it takes the step's place. */
export function takeBetter(stream: Stream, step: BriefStep) {
  const better = stream.marks.get(step)?.better;
  if (better) replaceStep(stream, step, better);
}

/** `step` is on the screen. A rewrite waiting for him stays news until he takes it. */
export function sawStep(stream: Stream, step: BriefStep) {
  const mark = stream.marks.get(step);
  if (mark) Object.assign(mark, { seen: true, news: !!mark.better });
}

/** Whether the story can be read to its end: it is all there, and he has looked at everything its check changed. Only then its fog clears. */
export const streamSettled = (stream: Stream): boolean => stream.state === "complete" && ![...stream.marks.values()].some((mark) => mark.news);

/** What a step's mark says; none on one not confirmed, whose words say so themselves. */
export function markWords(mark: StepMark): string | null {
  if (mark.better) return "Corrected: show it";
  return { checking: "Checking…", checked: "Checked", fixing: "Correcting a claim…", corrected: "Corrected", unconfirmed: null }[mark.state];
}

/**
 * The quiet line at the reader's foot while step `at` shows: news of a step he read (`go`, its place), else that the write stopped, else what
 * runs now; empty once nothing does.
 */
export function streamLine(stream: Stream, at: number): { words: string; go?: number } {
  const go = stream.steps.findIndex((step, i) => i !== at && stream.marks.get(step)?.news);
  const step = stream.steps[go];
  if (step) return { words: `“${step.k}” ${stream.marks.get(step)?.better ? "was corrected" : "was not confirmed"}`, go };
  if (stream.state === "stopped") return { words: "The writing stopped" };
  if (stream.state === "complete") return { words: "" };
  if (stream.stage.kind === "checking") return { words: "Checking claims…" };
  if (stream.stage.kind === "fixing") return { words: "Correcting a claim…" };
  return { words: at === stream.steps.length - 1 ? "Writing the next step…" : "Writing the story…" };
}

/** What is announced as the story ends while step `at` shows: what came of its own check or of another read step's, else of them all. */
export function endWords(stream: Stream, at: number): string {
  const step = stream.steps[at];
  const mark = step && stream.marks.get(step);
  if (mark?.news) return mark.better ? "This step was corrected; the button by its title shows it" : "This step was not confirmed";
  const { words } = streamLine(stream, at);
  if (words) return words;
  return [...stream.marks.values()].some((each) => each.state === "unconfirmed") ? "The story is complete; a step was not confirmed" : "Every claim is checked";
}
