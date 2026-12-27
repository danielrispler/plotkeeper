// The PR brief's player state (spec #548, Group 4): the brief or part catch-up being played, what it offers to ratify, the step it is
// at (`briefPlayer`), and its chapters' reading gates. `map-brief.ts` opens and draws it, `map-brief-light.ts` lights the map for its
// step and `map-brief-check.ts` answers its step's check.

import { element, failure, invoke } from "./dom.js";
import { currentMap, currentScrub } from "./map.js";
import { scrubTo } from "./map-history.js";
import { watchSeen } from "./seen.js";
import { logStop } from "./stop-rules.js";
import { briefRatify, stillTrueRows } from "./ratify.js";
import { briefPlayer, chapterGate, type Gate, playlist, prTarget, RATIFY_ALONE, storySteps } from "./map-brief-model.js";
import { catchUpIds, type Stream, streamSettled } from "./map-catch-up.js";
import type { BriefStep, BriefView, MapReview, RatifyRow, StoredCatchUp, WhichMap } from "./types.js";

export const player = briefPlayer({ scrubbed: () => currentScrub() !== null, backToNow: () => void scrubTo(null).catch(failure("map_at")) });
// The brief being played, as `pr_brief` returned it.
let playing: BriefView | null = null;
// The part catch-up being played: its part and the fog list it covers; null while a PR brief plays.
type CatchUp = { which: WhichMap; part: string; fog: string[]; summary?: StoredCatchUp["summary"] };
let catchUp: CatchUp | null = null;
// What the brief offers for accept or overturn (`ratify.rs`), read when it opens; a decision updates its row at once.
let ratifying: RatifyRow[] | null = [];
// The PR head's Map text review (`pr_map_review`, #645), read when the brief opens and again when the server says it changed.
let review: MapReview | null = null;
// The Still true? rows decided while the brief plays (#698), by ratify id. A review read since says them decided, and a decided flag is
// left out, so a row decided here is kept here, to stay drawn with its decision and its overturn's note, as any Ratify row does.
let decidedHere = new Map<string, RatifyRow["status"]>();

/** The brief being played, null with none. */
export const playingBrief = () => playing;
/** The part catch-up being played, null while a PR brief plays or none does. */
export const playingCatchUp = () => catchUp;
/** The rows the brief offers to ratify: its own, then its review's Still true? rows (#698), as PR `pr`'s. */
export const ratifyRows = (pr: number): RatifyRow[] | null => ratifying && [...ratifying, ...stillTrueRows(review, pr, decidedHere)];
/** A past story keeps its opening answer across chapter changes and panel refreshes, even after the last chapter clears the mist. */
export function readingRatify(project: string, brief: BriefView | null) {
  const now = player.current();
  if (brief?.landed && brief.landed === brief.brief.head && playing?.landed === brief.landed && playing.brief.written_at === brief.brief.written_at && now?.project === project && now.pr === brief.brief.pr) return ratifying;
  return undefined;
}
/** Daniel decided the Still true? row `id` while the brief plays. */
export const decidedStillTrue = (id: string, state: RatifyRow["status"]) => void decidedHere.set(id, state);
/** The brief's Map text review, null when its head changed no map text. */
export const mapReview = () => review;
/** The Map text review read for the brief played. */
export function setReview(got: MapReview | null) {
  review = got;
}
/** What is played from now: a brief, or a part catch-up with its brief, and what it offers to ratify. */
export function setPlaying(brief: BriefView, caught: CatchUp | null, rows: RatifyRow[] | null) {
  playing = brief;
  catchUp = caught;
  ratifying = rows;
  decidedHere = new Map();
}
/** Nothing is played. */
export function clearPlaying() {
  playing = null;
  catchUp = null;
  ratifying = [];
  review = null;
  decidedHere = new Map();
}

/** Each part's catch-up plays under a negative number of its own, which no PR has. */
export const catchUpId = catchUpIds();
/** The catch-ups read while they are written (#1229), by that number, kept once closed: opened again, each goes on with the words he read. */
export const streams = new Map<number, Stream>();
/** The stream of what plays now; none for a PR brief or a catch-up that was stored when it opened. */
export const streamNow = () => streams.get(player.current()?.pr ?? 0);
/** Whether the step after the one shown is still to come. */
export const nextToCome = () => {
  const stream = streamNow();
  return !!stream && stream.state !== "complete" && player.current()?.step === stream.steps.length - 1;
};
/** Whether the story's end counts: always, but for a stream not settled yet. */
export const endCounts = () => {
  const stream = streamNow();
  return !stream || streamSettled(stream);
};
/** A stop event's PR: none for a part catch-up. */
export const prOf = (pr: number) => (pr < 0 ? null : pr);

export const panel = () => element("map-brief");
export const briefOpen = () => player.current() !== null;

/**
 * The steps the chapter played shows: its own, the overview in front where it carries it, and the ratify step at the brief's end; Ratify
 * alone (#963) shows only the ratify step, lighting every part the brief lights.
 */
export const steps = (): BriefStep[] => {
  const now = player.current();
  if (!playing || !now) return [];
  const stored = playing.brief;
  const brief = stored.brief;
  // The ratify step ends the last chapter (the only one of a single story), and holds Guard with a law's row when the brief shows it (#401)
  // and its head's lines when they bring it: the map check failing (#641), the Map text review running or flagging (#645).
  const ratify = (list: BriefStep[]) => briefRatify(stored, ratifyRows(now.pr), review, [...new Set(list.flatMap((step) => step.on))], currentMap()?.state);
  if (now.chapter === RATIFY_ALONE) {
    const alone = ratify([...brief.overview, ...brief.chapters.flatMap((chapter) => chapter.steps)]);
    return alone ? [alone] : [];
  }
  const list = playlist(brief, now.chapter, now.overview);
  const end = now.chapter >= Math.max(0, brief.chapters.length - 1) ? ratify(list) : null;
  return end ? [...list, end] : list;
};

/** The parts the playing chapter's behaviour crosses, which its frame holds even where no step names them. */
export const chapterParts = (): string[] => {
  const now = player.current();
  return playing && now ? (playing.brief.brief.chapters[now.chapter]?.parts ?? []) : [];
};

// Reading a chapter to its end (#342): one gate per chapter of a brief, kept while the window runs; it tells the server once.
const gates = new Map<string, Gate>();
// The chapters of each "Since you read" story read to their end while the window runs (#497).
const storyDone = new Map<string, Set<number>>();
// The last step's words, watched until seen.
let watching: (() => void) | null = null;
export const stopWatching = () => {
  watching?.();
  watching = null;
};
/** The reading gate of the chapter played, made at its first ask. */
export function gateOf(): Gate | null {
  const now = player.current();
  // Ratify alone is no chapter: it reads none.
  if (!now || !playing || now.chapter === RATIFY_ALONE) return null;
  const story = `${now.project}|${now.pr}|${playing.brief.head}|${now.story}|${now.version}`;
  const key = `${story}|${now.chapter}`;
  let gate = gates.get(key);
  if (!gate) {
    const { project, pr, chapter } = now;
    const { head, written_at: writtenAt } = playing.brief;
    const target = prTarget(project, pr, playing.landed);
    const caught = catchUp;
    const chapters = playing.since ? playing.brief.brief.chapters.length : 0;
    gate = chapterGate(storySteps(steps()), () => {
      if (chapters) {
        // A "Since you read" story (#497) read to its end, every chapter of it: the read carries over to its head. Its chapters are not
        // the full brief's, so none is marked read on its own.
        const done = storyDone.get(story) ?? new Set<number>();
        storyDone.set(story, done.add(chapter));
        if (done.size < chapters) return;
        logStop("chapter-done", project, pr);
        void invoke("brief_since_done", { project, number: pr, head }).catch(failure("brief_since_done"));
        return;
      }
      if (caught) {
        logStop("catch-up-done", project);
        void invoke("part_catch_up_done", { project, which: caught.which, part: caught.part, fog: caught.fog }).catch(failure("part_catch_up_done"));
        return;
      }
      logStop("chapter-done", project, pr);
      void invoke("brief_chapter_done", { ...target, chapter, head, writtenAt }).catch(failure("brief_chapter_done"));
    });
    gates.set(key, gate);
  }
  return gate;
}
/** Watches the last step's words: once they have been seen, the chapter's reading counts. */
export function watchLast(node: Element, index: number) {
  stopWatching();
  if (!endCounts()) return;
  const gate = gateOf();
  if (!gate || gate.done() || index !== storySteps(steps()).length - 1) return;
  watching = watchSeen(node, { active: () => player.current()?.step === index && panel().classList.contains("open"), onSeen: () => gate.sawLast() });
}
