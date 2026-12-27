// The PR brief on the Map view (spec danielrispler/plotkeeper#334, ticket #339), as the prototype's treatment C plays it: opening a tray row plays
// a brief's steps one at a time under the map. A light runs the step's links at one speed and a part lights as it arrives; the camera frames the
// parts the brief lights; the panel is one narrow width, as tall as the step it shows (its CSS scrolls a taller step inside it, #449), and
// crossfades between steps; a figure for a change inside one part is drawn under the step's words by `figureShapes` from the writer's labels;
// citations sit in quiet type, a "Partial facts · N" chip lists what the brief was written without (#491), and an item not confirmed
// from the facts carries a mark whose popover lists why. A step's "See the code" opens its parts' files in the drawer (`map-drawer.ts`) above it. Opening a brief returns the map to now;
// a PR that changed the map plays on its Map diff (#640, `setBrief`), today's map with the PR's new parts and its removed ones as ghosts, which
// its steps may light, until the brief closes; the zones holding what it lights open for it, unsaved, until then (spec #834).
// A quiet copy icon (#493) on a Could break step, in the not-confirmed popover and on the No part group copies a prompt for the agent (`copy-button.ts`).
// A step's check (#340) is answered in place: a pick in the panel, an order by tapping parts on the map into numbered slots (`pickRun`, `orderRun`);
// Check grades it, a wrong answer shows the correction, and an order check replays the right path along the links.
// Esc (`brief` layer) closes it and keeps its step; an open not-confirmed popover (`popover` layer) closes first, and a new step closes it. `map-brief-model.ts` holds the logic: `briefPlayer`, `briefCamera`, `figureShapes`.
// A part catch-up (#391) plays in the same reader (`openCatchUpOf`): one story of a fogged part, under a negative number of its own (one per
// fog list, `catchUpIds`) so the player keeps its step apart from the PR briefs and from an older story of the part; read to its end it
// clears the part's fog (`part_catch_up_done`) and completes no brief. It is read while it is written (#1229): the steps come into an open
// reader (`catch-up-draft`) that never moves on by itself, each with a mark of where its check stands, and `Stream` holds what he has read.

import { failure, hint, invoke, keyed, listen, messageOf, pressable, sayAction, svg, text, watchConnection } from "./dom.js";
import { briefWriters } from "./brief-writer.js";
import { currentMap, nameIn, onDraw, registerLayer, setBrief, shownWhich, type MapView } from "./map.js";
import { saysWriting } from "./pr-panel-model.js";
import { closeDrawer, openDrawer } from "./map-drawer.js";
import { unsaved } from "./toast.js";
import { holdsFocus, overlayFocus } from "./overlay-focus.js";
import { paint as paintAgents } from "./map-agents.js";
import { pathLink } from "./editor-link.js";
import { watchSeen } from "./seen.js";
import { logStop, markMap } from "./stop-rules.js";
import { expectedLine } from "./map-pre-flight.js";
import { exploreRow } from "./micro-world.js";
import { guardRow } from "./patch-review.js";
import { branchOf, lightsMark, looseningMark, mapCheckNode, mapReviewNode, overturnNote, ratifyActions, ratifyDetail, ratifyEvidence, ratifyHead, unlightMarks } from "./map-ratify.js";
import { reviewFlags, reviewLine, shownGuard, statusWords, stillTrueFlags } from "./ratify.js";
import { copyButton, type Prompt } from "./copy-button.js";
import { type Bar, explainsBack, storyBar } from "./story-bar.js";
import { agentPrompt, alsoAt, diffArgs, type AlsoRow, awaitedWrite, citeDrawer, figureMax, figureShapes, figureSize, latestReplies, latestRequest, partialFactsLines, prTarget, RATIFY_ALONE, riskLine, storySteps, type Shape, stepCode, unconfirmed, unconfirmedReasons } from "./map-brief-model.js";
import { awaitedCatchUp, endWords, finishStream, fogListLines, growStream, markWords, sawStep, stageLabel, streamLine, streamOf, type Stream, takeBetter } from "./map-catch-up.js";
import { effectiveTier, commitDrawer, own, whichMap } from "./map-model.js";
import type { BriefFigure, BriefStep, BriefView, CatchUpDraft, CatchUpEnded, CatchUpOffer, CommitFiles, MapDiff, MapReview, PrBrief, RatifyRow, ReadyPr, StaleBase, StoredCatchUp, WhichMap } from "./types.js";
import { BRIEF, explained, explainLine, explanationsOn, explainToggle, onExplanations, pressToggle, RATIFY, stepLine } from "./explanations.js";
import { briefOpen, catchUpId, clearPlaying, decidedStillTrue, endCounts, mapReview, nextToCome, panel, player, playingBrief, playingCatchUp, prOf, ratifyRows, readingRatify, setPlaying, setReview, steps, stopWatching, streamNow, streams, watchLast } from "./map-brief-player.js";
import { aim, light, reduced, stopLight, unlight } from "./map-brief-light.js";
import { checkNode, checkWaits, grade, paintOrder, runOf, syncNext, wireTaps } from "./map-brief-check.js";
import { NOT_SENT, removedNodes } from "./words.js";

// What stopped a row from opening, shown in its place until the next try.
const problems = new Map<number, string>();
/** The row's problem, until its brief arrives or is being written again. */
export function briefProblem(pr: ReadyPr): string | null {
  if (pr.brief?.writing || awaitedWrite(pr) === "open") problems.delete(pr.number);
  return problems.get(pr.number) ?? null;
}

/** Sets the note of `row`, PR `number`'s row in the tray, and its hint, which holds the title and the note whole: the row cuts each to one line. */
export function setRowNote(row: HTMLElement, number: number, words: string) {
  const [title, note] = [row.querySelector(".tray-title"), row.querySelector(".tray-note")];
  if (note) note.textContent = words;
  hint(row, `Open #${number}: ${title?.textContent ?? ""}\n${words}`);
}
const trayRow = (number: number) => document.querySelector<HTMLElement>(`#map-tray .tray-row[data-pr="${number}"]`);

// The end-of-story bar of each chapter played since the brief opened (#393), kept so a redraw keeps what is typed; a reopened brief starts
// them empty.
const bars = new Map<string, Bar>();
// The "not confirmed from the facts" marks of the step drawn, watched until seen, the step is drawn again or the brief closes (#346).
let marks: (() => void)[] = [];
const stopMarks = () => {
  for (const stop of marks) stop();
  marks = [];
};
// The not-confirmed popover (#491): one manual popover of the panel, so Esc reaches the map's layers, which close it before the brief. It
// shows the reasons of the mark that opened it, anchored to that mark (`showPopover`'s source); a redraw of the same step anchors it to the
// mark's new copy, and a new step closes it.
let why: HTMLElement | null = null;
// The open popover's mark, by its key (`step`, or `decision:<id>`).
let whyOf: string | null = null;
const popoverOpen = () => !!why?.isConnected && why.matches(":popover-open");
const markOf = (key: string) => panel().querySelector<HTMLElement>(`.brief-why-mark[data-why="${CSS.escape(key)}"]`);
function closePopover() {
  if (popoverOpen()) why?.hidePopover();
  if (whyOf) markOf(whyOf)?.setAttribute("aria-expanded", "false");
  whyOf = null;
}
function openPopover(mark: HTMLElement, reasons: string[], copy: Prompt | null) {
  if (!why) {
    why = text("div", "", "brief-why");
    why.id = "brief-why";
    why.setAttribute("popover", "manual");
  }
  if (why.parentElement !== panel()) panel().append(why);
  const list = reasons.length ? text("ul", "", "brief-why-list") : text("p", "The checks gave no reason.", "brief-why-none");
  list.append(...reasons.map((reason) => text("li", reason)));
  why.replaceChildren(text("p", "Why it is not confirmed", "brief-why-title"), list);
  if (copy) {
    const row = text("div", "", "brief-why-copy");
    row.append(copyButton("Copy for your agent: why it is not confirmed", "Copy a prompt for your agent: the item and why it is not confirmed", copy));
    why.append(row);
  }
  if (popoverOpen()) why.hidePopover();
  why.showPopover({ source: mark });
  whyOf = mark.dataset.why ?? null;
  mark.setAttribute("aria-expanded", "true");
}
// After a redraw of the same step: the open popover follows its mark's new copy, or closes when the mark is gone.
function reanchorPopover() {
  if (!whyOf || !popoverOpen()) return;
  const mark = markOf(whyOf);
  if (!mark) return closePopover();
  why?.hidePopover();
  why?.showPopover({ source: mark });
  mark.setAttribute("aria-expanded", "true");
}
// The "not confirmed from the facts" mark of a step or a flagged decision: a button whose popover lists the item's reasons, the mark's
// own words left out. Seeing the mark counts for the stop rules (#346).
function unconfirmedMark(view: MapView, pr: number, flags: string[], key: string, copy: Prompt | null): HTMLElement {
  const wrap = text("p", "", "brief-quiet brief-unconfirmed");
  const mark = pressable(text("button", "not confirmed from the facts", "btn quiet brief-why-mark"), null);
  hint(mark, "Show why the checks could not confirm this");
  mark.dataset.why = key;
  mark.setAttribute("aria-controls", "brief-why");
  mark.setAttribute("aria-expanded", String(whyOf === key && popoverOpen()));
  mark.addEventListener("click", () => (whyOf === key && popoverOpen() ? closePopover() : openPopover(mark, unconfirmedReasons(flags), copy)));
  marks.push(watchSeen(mark, { active: () => mark.isConnected && panel().classList.contains("open"), onSeen: () => logStop("unconfirmed-seen", view.project, prOf(pr)) }));
  wrap.append(mark);
  return wrap;
}
// The changed files of the parts `step` lights (actors left out), asked of `pr_diff` once per brief and parts; none when git cannot give them.
type Files = { done: string[] | null; wait: Promise<string[]> };
const litFiles = new Map<string, Files>();
function filesOf(view: MapView, step: BriefStep): Files {
  const playing = playingBrief();
  const parts = step.on.filter((id) => view.doc.parts.some((part) => part.id === id));
  if (!playing || !parts.length) return { done: [], wait: Promise.resolve([]) };
  const { pr, head } = playing.brief;
  // A since story shares its full brief's head, but not its diff.
  const key = `${view.project}|${pr}|${playing.since ?? ""}|${playing.landed ?? head}|${parts.join(",")}`;
  let found = litFiles.get(key);
  if (!found) {
    const files: Files = { done: null, wait: invoke("pr_diff", { ...diffArgs(view.project, playing), parts }).then((got) => got.files.map((file) => file.path), () => []) };
    void files.wait.then((paths) => (files.done = paths));
    found = files;
    litFiles.set(key, found);
  }
  return found;
}
// A step's prompt, with its lit parts' files: at once when they have come, else once they come.
function stepPrompt(view: MapView, step: BriefStep, pr: number): Prompt {
  const files = filesOf(view, step);
  const make = (paths: string[]) => agentPrompt(pr, branchOf(pr), { of: "step", step, files: paths });
  return () => (files.done ? make(files.done) : files.wait.then(make));
}


// Opens `chapter` of PR `number`'s brief: reads it, returns the map to now and plays it. A stale or unwritten brief is written in the
// background (port decision Q5): the panel and the PR's tray row say "Writing the brief…", the map stays usable, and the brief opens
// when it lands (`map-landed` draws the map again), unless another open or a close came since.
const latest = latestRequest();
let awaiting: { project: string; number: number; chapter: number; full: boolean; wanted: () => boolean } | null = null;
let awaitingCatchUp: { project: string; which: WhichMap; part: string; fog: string[]; wanted: () => boolean } | null = null;

// The open sequence a brief and a part catch-up share: this open supersedes any waiting one, an answer that takes a moment shows the
// waiting card (`slowly`), and a failure is reported only while this open is still wanted. Null: a later open, or a close, came since.
async function ask<T>(request: () => Promise<T>, slowly: () => void, failed: (e: unknown) => void): Promise<{ got: T | null; wanted: () => boolean } | null> {
  awaiting = null;
  awaitingCatchUp = null;
  const wanted = latest.begin();
  const slow = window.setTimeout(() => wanted() && slowly(), WRITING_AFTER_MS);
  let got: T | null;
  try {
    got = await request();
  } catch (e) {
    if (wanted()) failed(e);
    got = null;
  }
  clearTimeout(slow);
  return wanted() ? { got, wanted } : null;
}

// Plays `brief` from its step `at`, its panel built afresh: another brief or chapter open is left first (it keeps its step), and the map
// returns to now, with the PR's Map diff on it when it has one (#640). `opened` tells the stop rules.
function play(view: MapView, story: Parameters<typeof setPlaying>, opened: () => void, at: { project: string; pr: number; chapter: number; since?: string; version?: string }, diff: MapDiff | null = null, review: MapReview | null = null) {
  if (briefOpen()) closeBrief();
  markMap("interact", view.project);
  setPlaying(...story);
  setReview(review);
  hearReviews();
  opened();
  if (!resizing) {
    resizing = true;
    addEventListener("resize", onResize);
  }
  closeDrawer();
  player.open(at.project, at.pr, at.chapter, at.since, at.version);
  // Both draw the map again, so the step is shown on the view they leave. The zones holding what the brief lights open for it, and its
  // hops' links are drawn exactly (spec #834), before the camera frames.
  setBrief(diff, { ...litBy(steps()), marks: (story[2] ?? []).flatMap((row) => (row.mark ? [row.mark] : [])) });
  show(currentMap() ?? view, false);
}

const litBy = (list: BriefStep[]) => ({ parts: list.flatMap((each) => each.on), links: list.flatMap((each) => each.hops.map(([link]) => link)) });

/** `full` opens the full brief past the head's "Since you read" story (#497), which opens first otherwise. */
export async function openBriefOf(project: string, number: number, chapter: number, full = false) {
  problems.delete(number);
  const asked = await ask(
    () => {
      panel().dataset.waiting = String(number);
      return invoke("pr_brief", { project, number, full });
    },
    // An answer that takes a moment shows "Writing the brief…" too, when this open may write it or a write he asked for runs.
    () => {
      const state = currentMap()?.state;
      if (state && (state.pr_consent === "on" || (state.ready ?? []).some((pr) => pr.number === number && saysWriting(pr.brief, state.pr_consent)))) showWriting(number);
    },
    // A superseded open's failure is not this PR's problem: only a wanted answer may set it.
    (e) => problems.set(number, messageOf(e)),
  );
  // A later open, or a close, since: this one's answer is not wanted, and the panel's waiting mark is that one's.
  if (!asked) return;
  const { got, wanted } = asked;
  delete panel().dataset.waiting;
  if (got && "writing" in got) {
    awaiting = { project, number, chapter, full, wanted };
    showWriting(number);
    return;
  }
  if (!briefOpen()) hideWriting();
  const view = currentMap();
  if (!got || !view || view.project !== project) {
    if (!got && !problems.has(number)) problems.set(number, "the brief is not written yet");
    // The tray says why, in the row's place of its note, until the map is drawn again.
    const row = trayRow(number);
    const problem = problems.get(number);
    if (row && problem) setRowNote(row, number, problem);
    return;
  }
  await playBrief(view, project, number, chapter, got, wanted);
}

/**
 * Plays `chapter` of `got`, PR `number`'s brief as it is stored, writing nothing: the PR panel keeps a stale brief readable this way while
 * a newer one is written, or cannot be without `claude` (#962).
 */
export async function playStoredBrief(project: string, number: number, chapter: number, got: BriefView) {
  awaiting = null;
  awaitingCatchUp = null;
  const wanted = latest.begin();
  const view = currentMap();
  if (!view || view.project !== project) return;
  await playBrief(view, project, number, chapter, got, wanted);
}

// Plays the brief read for PR `number` on `view`, with its Ratify rows, Map diff and Map text review, unless another open or a close came since.
async function playBrief(view: MapView, project: string, number: number, chapter: number, got: BriefView, wanted: () => boolean) {
  // The PR's Map diff (#640): the brief plays on it for its whole length; none when the PR changed nothing on the map, or it cannot be read.
  // Its Map text review (#645), for Ratify's rows and head; none when its head changed no map text.
  const target = prTarget(project, number, got.landed);
  const held = readingRatify(project, got);
  const [rows, diff, review] = await Promise.all([
    held !== undefined ? held : invoke("pr_ratify", target).catch((e: unknown): RatifyRow[] | null => {
      failure("pr_ratify")(e);
      return got.landed === got.brief.head ? null : [];
    }),
    invoke("pr_map_diff", target).catch((e: unknown): MapDiff | null => {
      failure("pr_map_diff")(e);
      return null;
    }),
    got.landed ? null : readReview(project, number),
  ]);
  if (!wanted()) return;
  if (chapter === RATIFY_ALONE && rows === null) return;
  play(view, [got, null, rows], () => logStop("brief-opened", project, number), { project, pr: number, chapter, since: got.since ?? "", version: `${got.landed ?? ""}@${got.brief.written_at}` }, diff, review);
}

/**
 * Opens `part`'s catch-up: the stored one for its current fog (with `older`, "Read the one you have" (#638): the one stored for an earlier list
 * while all of it is still fogged, which plays under its own list's number and clears only that list), or, while it is written, what can be
 * read of it so far (#1229). Until its first pages come, a moment after the press, the panel says it is being written and the map stays
 * usable; they open it, unless another open or a close came since.
 */
export async function openCatchUpOf(project: string, part: string, older = false) {
  // The card says which call of the write runs (#450), as the map's last state has it.
  const writing = () => stageOf(own(currentMap()?.state.catch_ups, part));
  // The part is of the map on screen now, whichever shows once the answer comes.
  const which = shownWhich();
  hearDrafts();
  const asked = await ask(
    () => invoke("part_catch_up", { project, which, part, ...(older && { older }), writer: briefWriters()?.by?.kind ?? null }),
    // A catch-up has no tray row for the wait to mark.
    () => showWriting(null, writing(), CATCH_UP_WAIT),
    (e) => unsaved("part_catch_up", `Catch up did not open: ${messageOf(e)}`)(e),
  );
  if (!asked) return;
  const { got, wanted } = asked;
  if (got && "writing" in got) {
    if (got.draft) return openDraft(project, which, got.draft);
    awaitingCatchUp = { project, which, part, fog: got.fog, wanted };
    showWriting(null, writing(), CATCH_UP_WAIT);
    return;
  }
  if (!briefOpen()) hideWriting();
  if (!got) return;
  const id = catchUpId(project, which, part, got.fog);
  const stream = streams.get(id);
  if (stream?.state === "writing") finishStream(stream, got);
  // The write he read stopped: this is another's story, read from its start.
  else if (stream?.state === "stopped") forgetStream(project, id);
  playCatchUp(project, which, got);
}

// Plays a catch-up, stored or still being written. One he began to read while it was written goes on with the words he read.
function playCatchUp(project: string, which: WhichMap, got: StoredCatchUp) {
  const { part } = got;
  const view = currentMap();
  if (!view || view.project !== project) return;
  // A catch-up rewritten for a new fog list is another story, with a number of its own, so it starts at its first step.
  const id = catchUpId(project, which, part, got.fog);
  const stream = streams.get(id);
  if (stream) got = { ...got, brief: withSteps(got.brief, stream) };
  // The reader plays it as a single story; there is nothing to ratify.
  const brief = { brief: { version: got.version, pr: id, head: got.fog.join(","), written_at: got.written_at, stale: false, model: got.model, brief: got.brief, ...(got.removed && { removed: got.removed }) }, partial: got.partial };
  const opened = () => {
    logStop("catch-up-opened", project);
    if (own(view.state.stale, part)) logStop("stale-entered", project);
  };
  play(view, [brief, { which, part, fog: got.fog, summary: got.summary }, []], opened, { project, pr: id, chapter: 0 });
}
// The stream's own list, so a step that comes is in what plays.
const withSteps = (brief: PrBrief, stream: Stream): PrBrief => ({ ...brief, chapters: brief.chapters.map((chapter) => ({ ...chapter, steps: stream.steps })) });

const forgetStream = (project: string, id: number) => {
  if (player.current()?.pr === id) closeBrief();
  streams.delete(id);
  player.forget(project, id);
};
function openDraft(project: string, which: WhichMap, draft: CatchUpDraft) {
  const { part, fog } = draft.catch_up;
  const id = catchUpId(project, which, part, fog);
  const kept = streams.get(id);
  if (kept?.started !== draft.started) {
    forgetStream(project, id);
    streams.set(id, streamOf(draft));
  } else if (kept.state !== "complete") growStream(kept, draft);
  if (!briefOpen()) hideWriting();
  playCatchUp(project, which, draft.catch_up);
  // The write may have ended while the answer to the press was on its way.
  const end = ends.get(id);
  if (end) endStream(end);
}
// The writes that run, heard once the first catch-up opens: a story being read grows and ends with its own write, named by when it
// started, and one waited for opens.
let hearingDrafts = false;
function hearDrafts() {
  if (hearingDrafts) return;
  hearingDrafts = true;
  listen<{ project: string; which: WhichMap; draft: CatchUpDraft }>("catch-up-draft", ({ project, which, draft }) => {
    const { part, fog } = draft.catch_up;
    const id = catchUpId(project, which, part, fog);
    const stream = streams.get(id);
    if (stream?.started === draft.started) {
      const waited = nextToCome();
      growStream(stream, draft);
      if (player.current()?.pr === id) streamTick(waited && !nextToCome() ? "The next step is ready" : "");
      return;
    }
    // Another write of the same list runs, so the one he read has ended.
    if (stream?.state === "writing") stopStream(stream);
    if (awaitingCatchUp?.project === project && awaitingCatchUp.which === which && awaitingCatchUp.part === part && awaitingCatchUp.fog.join() === fog.join() && awaitingCatchUp.wanted()) {
      awaitingCatchUp = null;
      openDraft(project, which, draft);
    }
  });
  listen<CatchUpEnded>("catch-up-ended", (end) => {
    ends.set(catchUpId(end.project, end.which, end.part, end.fog), end);
    endStream(end);
  });
  // An end sent while the connection was down is never heard. The write's next draft goes on with the story; "Try again" opens the stored one.
  watchConnection((state) => {
    if (state !== "reopened") return;
    for (const stream of streams.values()) if (stream.state === "writing") stopStream(stream);
  });
}
/** How the last write of each fog list ended. */
const ends = new Map<number, CatchUpEnded>();
function endStream({ project, which, part, fog, started, stored }: CatchUpEnded) {
  const id = catchUpId(project, which, part, fog);
  const stream = streams.get(id);
  if (stream?.started !== started || stream.state === "complete") return;
  if (!stored) return stopStream(stream);
  finishStream(stream, stored);
  const [now, view, playing] = [player.current(), currentMap(), playingBrief()];
  if (now?.pr !== id || !view || !playing) return;
  const said = endWords(stream, now.step);
  playing.brief.brief = withSteps(stored.brief, stream);
  show(view, true);
  streamTick(said);
}
function stopStream(stream: Stream) {
  stream.state = "stopped";
  if (streamNow() === stream) streamTick("The writing stopped");
}
onDraw(() => {
  if (streamNow()?.state === "stopped") streamFoot();
});
onDraw((view) => {
  if (!awaitingCatchUp || view.scrub) return;
  if (!awaitingCatchUp.wanted() || view.project !== awaitingCatchUp.project || whichMap(view.state) !== awaitingCatchUp.which) {
    awaitingCatchUp = null;
    if (!briefOpen()) hideWriting();
    return;
  }
  const { project, part } = awaitingCatchUp;
  const next = awaitedCatchUp(own(view.state.catch_ups, part));
  if (next === "wait") return showWriting(null, stageOf(own(view.state.catch_ups, part)), CATCH_UP_WAIT);
  awaitingCatchUp = null;
  if (next === "open") void openCatchUpOf(project, part);
  else if (!briefOpen()) hideWriting();
});

// The panel says so while a brief is written for an open: after this long, so a stored brief never flashes it.
const WRITING_AFTER_MS = 300;
const CATCH_UP_WAIT = "Writing the part catch-up";
const stageOf = (offer: CatchUpOffer | undefined) => stageLabel(offer?.kind === "catch-up" ? offer.stage : undefined);
/**
 * The waiting card (#450) in `host`, which it fills: a named indeterminate progress bar and what the write is doing, in a polite live region
 * so a screen reader hears each new stage. A new stage changes the words in place, so the region announces it. Its host is the step card,
 * at the story card's width, for a part catch-up and a brief opened from the map, or the PR panel's chapters section (#962).
 */
export function waitingCard(host: HTMLElement, words = "Writing the brief…", name = "Writing the brief") {
  const stage = host.querySelector<HTMLElement>(".brief-writing-stage");
  if (!stage || host.querySelector("progress")?.getAttribute("aria-label") !== name) {
    const wait = document.createElement("div");
    wait.className = "brief-writing";
    wait.setAttribute("role", "status");
    wait.setAttribute("aria-live", "polite");
    const bar = document.createElement("progress");
    bar.className = "brief-wait";
    bar.setAttribute("aria-label", name);
    wait.append(bar, text("p", words, "brief-writing-stage"));
    host.replaceChildren(wait);
  } else if (stage.textContent !== words) stage.textContent = words;
}
function showWriting(number: number | null, words = "Writing the brief…", name = "Writing the brief") {
  if (briefOpen()) return;
  const box = panel();
  waitingCard(box, words, name);
  box.classList.add("open");
  box.hidden = false;
  const row = number === null ? null : trayRow(number);
  if (row && number !== null) setRowNote(row, number, `#${number} · writing the brief…`);
}
function hideWriting() {
  const box = panel();
  if (box.querySelector(".brief-writing")) {
    box.replaceChildren();
    box.classList.remove("open");
    box.hidden = true;
  }
}

onDraw((view) => {
  if (!awaiting || view.scrub) return;
  if (!awaiting.wanted() || view.project !== awaiting.project) {
    awaiting = null;
    if (!briefOpen()) hideWriting();
    return;
  }
  const { project, number, chapter, full } = awaiting;
  const next = awaitedWrite((view.state.ready ?? []).find((pr) => pr.number === number), full, view.state.pr_consent);
  if (next === "wait") return;
  awaiting = null;
  if (next === "open") void openBriefOf(project, number, chapter, full);
  else if (!briefOpen()) hideWriting();
});

function closeBrief() {
  latest.cancel();
  delete panel().dataset.waiting;
  hideWriting();
  stopWatching();
  stopMarks();
  closePopover();
  unlightMarks();
  litFiles.clear();
  player.close();
  clearPlaying();
  bars.clear();
  stopLight();
  // Closing returns the map to now: the Map diff goes, the zones opened for the brief fold, and the map is drawn without them.
  setBrief(null, null);
  const view = currentMap();
  panel().hidden = true;
  panel().classList.remove("open");
  document.body.classList.remove("brief-open");
  if (view) unlight(view);
  closeDrawer();
  overlayFocus("brief", panel(), null);
  // The spotlit session's footprint comes back (#559).
  paintAgents();
}

// ---- the panel.

// A figure's name for assistive tech (#456): its kind and the items it draws, the ones `figureShapes` draws (`figureMax`).
function figureLabel(fig: BriefFigure): string {
  const labels = (items: { label: string }[]) => items.map((item) => item.label);
  if (fig.kind === "states") return `States${fig.frame ? ` of ${fig.frame}` : ""}: ${labels(fig.items.slice(0, figureMax.states)).join(", ")}`;
  if (fig.kind === "sequence") return `Sequence: ${labels(fig.items.slice(0, figureMax.sequence)).join(", then ")}`;
  return `Before: ${fig.before.slice(0, figureMax.compare).join(", ")}. After: ${fig.after.slice(0, figureMax.compare).join(", ")}`;
}

function figureNode(shapes: Shape[], fig: BriefFigure) {
  const box = svg("svg", { viewBox: `0 0 ${figureSize.w} ${figureSize.h}`, class: "brief-fig", role: "img", "aria-label": figureLabel(fig) });
  for (const s of shapes) {
    if (s.kind === "frame") {
      box.append(svg("rect", { class: "fig-frame", x: String(s.x), y: String(s.y), width: String(s.w), height: String(s.h), rx: "12" }));
      if (s.text) box.append(Object.assign(svg("text", { class: "fig-title", x: String(s.x + 12), y: String(s.y + 20) }), { textContent: s.text }));
    } else if (s.kind === "chip") {
      box.append(svg("rect", { class: `fig-chip ${s.tone}`, x: String(s.x), y: String(s.y), width: String(s.w), height: String(s.h), rx: String(s.h / 2) }));
      box.append(Object.assign(svg("text", { class: `fig-text ${s.tone}`, x: String(s.x + s.w / 2), y: String(s.y + s.h / 2 + 4), "text-anchor": "middle" }), { textContent: s.text }));
    } else if (s.kind === "arrow") {
      box.append(svg("line", { class: "fig-arrow", x1: String(s.x), y1: String(s.y), x2: String(s.x + s.w), y2: String(s.y + s.h) }));
    } else {
      box.append(Object.assign(svg("text", { class: "fig-title", x: String(s.x), y: String(s.y + 14) }), { textContent: s.text }));
    }
  }
  return box;
}

const lawTag = (view: MapView, step: BriefStep) => {
  const law = step.law ? view.doc.laws.find((l) => l.id === step.law) : undefined;
  return law ? text("span", law.backing === "check" ? "law · backed by a check" : "law · on trust", "tag") : null;
};

// A step's body (#446): the writer may wrap a phrase in <b>...</b>. Each paired span becomes a bold element and every other run plain
// text, so an unpaired tag shows as written. The body is never parsed as HTML.
function bodyNode(body: string) {
  const node = text("p", "", "brief-body");
  const runs = body.split(/(<\/?b>)/);
  for (let i = 0; i < runs.length; i++) {
    const run = runs[i];
    if (run === "<b>" && runs[i + 2] === "</b>") {
      node.append(text("b", runs[i + 1] ?? ""));
      i += 2;
    } else if (run) node.append(run);
  }
  return node;
}

/**
 * One step's words and figure. The panel around them stays put.
 * The step drawn before stops being watched first: the brief draws its step again on every map draw, resize and explanations toggle,
 * and each draw makes new marks (#548). Exported for the tests.
 */
export function stepNode(view: MapView, step: BriefStep, pr: number, also: PrBrief["also"] = []) {
  const playing = playingBrief();
  stopMarks();
  const part = (id: string) => nameIn(view, id);
  const words = text("div", "", "brief-txt");
  const kick = text("div", "", "brief-kick");
  kick.append(text("span", pr < 0 ? "Part catch-up" : `#${pr}`), text("span", step.k));
  const tag = lawTag(view, step);
  if (tag) kick.append(tag);
  const mark = streamMark(step);
  if (mark) kick.append(mark);
  // Explanations (#524): a line under the title saying what this kind of step is for; on Ratify, what its title asks.
  const line = explanationsOn() ? stepLine(step) : undefined;
  words.append(kick, ...explained(text("h3", step.h, "brief-title"), line ?? "", line !== undefined), bodyNode(step.b));
  if (step.list.length) words.append(listNode(step.list));
  if (step.risks.length) words.append(listNode(step.risks.map((r) => riskLine(r, part(r.part)))));
  if (step.covered_by) words.append(text("p", `Covered by the test ${step.covered_by}.`, "brief-quiet"));
  if (step.check) words.append(checkNode(view, step, step.check));
  if (step.k === "Ratify") {
    // Ratify's head (#641): how the PR's head stands, above the items: the Map text review's line (#645), then the map check's.
    const review = pr > 0 && !view.scrub ? mapReviewNode(mapReview(), () => startReview(view.project, pr)) : null;
    const check = playing && pr > 0 ? mapCheckNode(`${view.project}|${pr}|${playing.brief.head}`, playing.brief.map_problems ?? []) : null;
    const head = ratifyHead([review, check].filter((line): line is HTMLElement => line !== null), playing?.brief.loosenings);
    if (head) words.append(head);
    words.append(ratifyNode(view, ratifyRows(pr) ?? []));
    const guard = playing && shownGuard(playing.brief, view.state);
    if (guard && pr > 0 && !view.scrub) words.append(guardRow(view, pr, guard, () => {
      const now = currentMap();
      if (now) show(now, true);
    }, playing.landed));
  }
  if (unconfirmed(step)) words.append(unconfirmedMark(view, pr, step.flags, "step", pr > 0 ? stepPrompt(view, step, pr) : null));
  if (also.length) {
    const lines = text("div", "", "brief-also");
    lines.append(text("p", "Also touched", "brief-quiet"));
    for (const item of also) lines.append(text("p", `${nameIn(view, item.part)}: ${item.line}${item.flags.length ? " (not confirmed from the facts)" : ""}`, "brief-quiet brief-also-line"));
    words.append(lines);
  }
  if (step.cites.length) {
    const cites = text("details", "", "brief-cites");
    const summary = text("summary", `What this rests on (${step.cites.length})`);
    hint(summary, "Show what the writer quoted for this step");
    cites.append(summary);
    for (const cite of step.cites) cites.append(text("p", `${cite.from}: “${cite.quote}”`, "brief-cite"));
    words.append(cites);
  }
  const cols = text("div", "", "brief-step");
  cols.append(words);
  const shapes = step.fig ? figureShapes(step.fig) : [];
  if (step.fig && shapes.length) {
    const figure = text("div", "", "brief-figure");
    figure.append(figureNode(shapes, step.fig));
    cols.append(figure);
  }
  return cols;
}

// "Explore this" under a PR brief's figure (#399): a micro-world of the parts its step lights, kept by the step's place in its chapter. A part
// catch-up's figure (no PR) and a step that is not its chapter's own offer none.
function figureExplore(view: MapView, node: HTMLElement, step: BriefStep, pr: number, chapter: number) {
  const playing = playingBrief();
  const figure = node.querySelector(".brief-figure");
  const at = playing?.brief.brief.chapters[chapter]?.steps.indexOf(step) ?? -1;
  if (!figure || pr <= 0 || at < 0 || view.scrub) return;
  const name = step.on.map((id) => nameIn(view, id)).join(", ") || `#${pr}`;
  figure.append(exploreRow(view.project, view.state.micro_worlds, `figure:${pr}:${chapter}:${at}`, name, { kind: "figure", pr, chapter, step: at }));
}

// Where the check of a step read while it is written stands, at the end of its kick row, whose height it never changes; a rewrite of words
// he has read waits behind a button.
function streamMark(step: BriefStep): HTMLElement | null {
  const stream = streamNow();
  const mark = stream?.marks.get(step);
  const words = mark && markWords(mark);
  if (!stream || !words) return null;
  if (!mark.better) return text("span", words, "stream-mark");
  const button = keyed(pressable(text("button", words, "btn quiet brief-why-mark stream-mark"), null), "stream-mark");
  hint(button, "A check found a claim the facts do not support; the step was rewritten");
  button.addEventListener("click", () => {
    takeBetter(stream, step);
    const view = currentMap();
    if (view) show(view, false);
    document.getElementById("brief-next")?.focus();
  });
  return button;
}
// The foot's quiet line and its bar: what runs, or what came of the check of a step he read. Its room is kept, so nothing moves.
function streamFoot() {
  const said = panel().querySelector<HTMLElement>(".stream-said");
  const [now, stream] = [player.current(), streamNow()];
  const step = steps()[now?.step ?? 0];
  if (stream && step) sawStep(stream, step);
  if (!said || !now || !stream) return;
  panel().querySelector(".stream-bar")?.classList.toggle("still", stream.state !== "writing");
  const { words: line, go } = streamLine(stream, now.step);
  // A write the secret check stopped says so in place of "stopped", once the map's state has it.
  const part = playingCatchUp()?.part;
  const offer = part ? own(currentMap()?.state.catch_ups, part) : undefined;
  const words = stream.state === "stopped" && go === undefined && offer?.kind === "catch-up" && offer.not_sent ? NOT_SENT : line;
  if (said.dataset.words === words) return;
  said.dataset.words = words;
  said.replaceChildren(words);
  const act = (label: string, why: string, click: () => void) => {
    const button = keyed(pressable(text("button", label, "btn quiet brief-why-mark"), null, click), "stream-act");
    hint(button, why);
    said.append(" · ", button);
  };
  if (go !== undefined) act("Read it", "Go to that step", () => move(go - (player.current()?.step ?? 0)));
  else if (stream.state === "stopped") act("Try again", "Write this catch-up again, from its first page", () => {
    const caught = playingCatchUp();
    forgetStream(now.project, now.pr);
    if (caught) void openCatchUpOf(now.project, caught.part);
  });
}
const syncFoot = (step: BriefStep) => {
  syncNext(step);
  streamFoot();
};
// What changed behind the open step, in place: its mark, the dots, Next and the foot; its words stay. `said` is announced.
function streamTick(said = "") {
  const now = player.current();
  const step = steps()[now?.step ?? 0];
  if (!now || !step) return;
  markDots(panel(), now.step, steps().length);
  const kick = panel().querySelector(".brief-kick");
  const [old, mark] = [kick?.querySelector(".stream-mark"), streamMark(step)];
  if (mark?.textContent !== old?.textContent) {
    old?.remove();
    if (mark) kick?.append(mark);
  }
  syncFoot(step);
  if (said) sayAction(said);
}

// A long part catch-up's first page has the full fog list behind it (#396).
// A step's own "See the code" (#490), under its words: the files of the parts it lights; every file on the Ratify step, or on the last
// step when there is none; every file with a note on a step that lights no changed file. A part catch-up has no one PR's code to show.
function codeInto(view: MapView, node: HTMLElement, list: BriefStep[], index: number) {
  const playing = playingBrief();
  const catchUp = playingCatchUp();
  const step = list[index];
  const words = node.querySelector(".brief-txt");
  if (!playing || catchUp || !step || !words) return;
  const want = stepCode(list, index, new Set(view.doc.parts.map((part) => part.id)));
  const ask = diffArgs(view.project, playing);
  const diff = (parts?: string[]) => invoke("pr_diff", parts ? { ...ask, parts } : ask);
  const unlit = (found: CommitFiles) => {
    const drawer = commitDrawer(found);
    return { ...drawer, note: `This step lights no changed files · ${drawer.note}` };
  };
  const button = pressable(text("button", "See the code", "btn quiet brief-code"), null);
  hint(button, want === "all" ? "Open every file the PR changed, above the brief" : "Open the changed files of the parts this step lights, above the brief");
  button.addEventListener("click", () => {
    // The PR's diff (the files the writer read); when git cannot give it, what the step quoted.
    const drawer = want === "all" ? diff().then(commitDrawer) : want === "none" ? diff().then(unlit) : diff(want).then((found) => (found.files.length ? commitDrawer(found) : diff().then(unlit)));
    drawer.then(openDrawer).catch((e: unknown) => {
      failure("pr_diff")(e);
      openDrawer(citeDrawer(step));
    });
  });
  const row = text("div", "", "brief-step-code");
  row.append(button);
  // A Could break step's copy icon (#493), one per step.
  if (step.k === "Could break") row.append(copyButton("Copy for your agent: this risk", "Copy a prompt for your agent: this step, its risks and its parts' changed files", stepPrompt(view, step, playing.brief.pr)));
  words.append(row);
}

// Also touched by kind (#492), on the last step of the last chapter: each group its name and counts, its files, each with the laws its
// `@law:` tags name and the "ignored" tag where `alsoRows` keeps it, and a See the code of only its files.
function alsoInto(view: MapView, node: HTMLElement, groups: AlsoRow[]) {
  const playing = playingBrief();
  const catchUp = playingCatchUp();
  const words = node.querySelector(".brief-txt");
  if (!playing || catchUp || !groups.length || !words) return;
  const ask = diffArgs(view.project, playing);
  const box = text("section", "", "brief-also");
  box.setAttribute("aria-label", "Also touched");
  box.append(...explained(text("h4", "Also touched", "brief-quiet brief-also-title"), BRIEF.also, explanationsOn()));
  // A file opens in the editor at the PR's head; this line says so when only the main checkout's copy opened (spec #873). It is not live: `pathLink` says it once.
  const copy = text("p", "", "brief-quiet brief-also-copy");
  const at = { branch: branchOf(playing.brief.pr) ?? "", commit: playing.brief.head };
  const said = (line: string | null) => (copy.textContent = line ?? "");
  for (const group of groups) {
    const row = text("div", "", "brief-also-group");
    const head = text("div", "", "brief-also-head");
    head.append(text("h5", group.name, "brief-also-name"), text("span", group.counts, "brief-quiet brief-also-counts"));
    const button = pressable(text("button", "See the code", "btn quiet brief-code"), null);
    hint(button, `Open the ${group.name} files, above the brief`);
    button.setAttribute("aria-label", `See the code: ${group.name}`);
    button.addEventListener("click", () => {
      invoke("pr_diff", { ...ask, paths: group.paths }).then((found) => openDrawer(commitDrawer(found))).catch(failure("pr_diff"));
    });
    head.append(button);
    if (group.kind === "no-part") {
      const pr = playing.brief.pr;
      head.append(copyButton("Copy for your agent: assign these files to a part, or ignore them", "Copy a prompt for your agent: assign these files to a part, or ignore them", () => agentPrompt(pr, branchOf(pr), { of: "no-part", files: group.paths })));
    }
    row.append(head);
    const files = text("ul", "", "brief-also-files");
    files.setAttribute("role", "list");
    for (const file of group.files) {
      const item = text("li", "");
      item.append(pathLink(view.project, file.path, { head: at, said }));
      if (file.laws.length) item.append(" ", text("span", `@law: ${file.laws.join(", ")}`, "brief-also-law"));
      if (file.ignored) item.append(" ", text("span", "ignored", "tag"));
      files.append(item);
    }
    row.append(files);
    box.append(row);
  }
  box.append(copy);
  words.append(box);
}

function summaryInto(node: HTMLElement) {
  const catchUp = playingCatchUp();
  const summary = catchUp?.summary;
  const words = node.querySelector(".brief-txt");
  if (!summary || !words) return;
  const list = text("details", "", "brief-cites brief-fog-list");
  const open = text("summary", summary.line ? `All the changes (${summary.entries.length})` : `All ${summary.entries.length} changes`);
  hint(keyed(open, "fog-list"), "Show every PR and push this catch-up covers");
  list.append(open);
  for (const line of fogListLines(summary.entries)) list.append(text("p", line, "brief-cite"));
  if (summary.line) words.append(text("p", summary.line, "brief-quiet brief-summarises"));
  words.append(list);
}

// The items to ratify, each with where it stands; a not yet ratified one has Accept and Overturn.
function ratifyNode(view: MapView, rows: RatifyRow[]) {
  const playing = playingBrief();
  const list = text("ul", "", "brief-ratify");
  // Safari drops a list's semantics under `list-style: none` and grid; the role brings them back.
  list.setAttribute("role", "list");
  // "Not yet ratified"'s line (#524), worded as on the sheet, under the first item still undecided only.
  let told = !explanationsOn();
  for (const row of rows.filter((each) => each.status !== "ratified")) {
    const item = text("li", "", "ratify-row");
    item.dataset.kind = row.kind;
    item.dataset.id = row.id;
    // Pointing at the row lights its mark on the Map diff (#643).
    if (row.mark) lightsMark(item, row.mark, () => currentMap()?.slots.canvas ?? null);
    // A still-true row (#698): the review's flag on text the PR left unchanged, titled by the map's name for it.
    const still = row.kind === "still-true" ? mapReview()?.still_true.find((each) => each.ratify_id === row.id) : undefined;
    const kind = still ? "Still true?" : row.kind === "decision" ? "Decided" : `${row.change ? `${row.change.charAt(0).toUpperCase()}${row.change.slice(1)} ` : ""}${row.kind}`;
    item.append(text("span", kind, "ratify-kind"), text("span", still ? still.name : row.text || row.id, "ratify-text"));
    // What the Map text review flagged on the row (#645): the not-confirmed mark below, and Overturn's prompt quotes it.
    const flags = still ? stillTrueFlags(still) : reviewFlags(mapReview(), row);
    if (row.status === "not-yet") {
      item.append(ratifyActions(view.project, { ...row, flags, ...(still ? { item: still.id } : {}) }, (state) => {
        // A still-true row is drawn from the review afresh each time, so the player keeps what was decided on it.
        if (still) decidedStillTrue(row.id, state);
        else row.status = state;
        const now = currentMap();
        if (now) show(now, true);
      }));
    } else {
      item.append(text("span", statusWords[row.status], "ratify-mark done"));
    }
    if (row.status === "not-yet" && !told && !still) {
      told = true;
      item.append(explainLine(RATIFY.notYet, "explain-link"));
    }
    const evidence = ratifyEvidence(view.project, row);
    if (evidence) item.append(evidence);
    const detail = ratifyDetail(row);
    if (detail) item.append(detail);
    const decided = row.kind === "decision" ? playing?.brief.brief.decisions.find((each) => each.id === row.id) : undefined;
    if (decided && unconfirmed(decided)) {
      const copy = () => agentPrompt(row.pr, branchOf(row.pr), { of: "decision", text: decided.text, flags: decided.flags });
      item.append(unconfirmedMark(view, row.pr, decided.flags, `decision:${row.id}`, copy));
    }
    if (flags.length) {
      const copy = () => agentPrompt(row.pr, branchOf(row.pr), still ? { of: "map-text", kind: "still-true item", id: still.id, flags } : { of: "map-text", kind: row.kind, id: row.id, flags });
      item.append(unconfirmedMark(view, row.pr, flags, `review:${row.kind}:${row.id}`, copy));
    }
    const loosening = looseningMark(playing?.brief.loosenings, row);
    if (loosening) item.append(loosening);
    list.append(item);
  }
  const note = overturnNote(view.project, (item) => rows.some((row) => row.pr === item.pr && row.kind === item.kind && row.id === item.id));
  if (note) list.append(note);
  return list;
}

function listNode(items: string[]) {
  const list = text("ul", "", "brief-pts");
  list.append(...items.map((item) => text("li", item)));
  return list;
}

// The step's words are there, crossing over or not: a redraw of the same step during the crossing ends it. One keeps the lists he opened.
function fillStep(cols: HTMLElement, node: HTMLElement, same: boolean) {
  const open = same ? [...cols.querySelectorAll("details")].map((list) => list.open) : [];
  cols.replaceChildren(node);
  cols.classList.remove("swap");
  cols.querySelectorAll("details").forEach((list, i) => {
    if (open[i]) list.open = true;
  });
}

let swap = 0;

// Shows the current step: the map lit and framed, the panel's words crossfaded in.
function show(view: MapView, same: boolean) {
  const playing = playingBrief();
  const list = steps();
  player.clamp(list.length); // A list that shrank under the played step (the review's Ratify step went) keeps the brief open.
  const now = player.current();
  const step = list[now?.step ?? 0];
  const box = panel();
  if (!now || !step || !playing) return closeBrief();
  const pr = now.pr;
  document.body.classList.add("brief-open");
  // No footprint while a brief plays (#559).
  paintAgents();
  if (!box.classList.contains("open") || !box.firstElementChild) buildPanel(view, list);
  box.hidden = false;
  // A reflow first, so the panel rises from where it was hidden.
  void box.offsetWidth;
  box.classList.add("open");
  const cols = box.querySelector<HTMLElement>(".brief-cols");
  if (!cols) return;
  const also = alsoAt(playing.brief.brief, now.chapter, now.step, storySteps(list).length);
  // A new step closes the popover of the one before.
  if (!same) closePopover();
  // A redraw while the words still cross over shows the new step, not the one whose lists and place are on the screen.
  const kept = same && !cols.classList.contains("swap");
  const fill = () => {
    const node = stepNode(view, step, pr, also.lines);
    figureExplore(view, node, step, pr, now.chapter);
    codeInto(view, node, list, now.step);
    alsoInto(view, node, also.groups);
    if (now.step === 0) summaryInto(node);
    const bar = endBar(node, now.step, list.length);
    unlightMarks(); // The rows replaced see no leave, so a mark one of them lit is cleared here (#643).
    fillStep(cols, node, kept);
    // A new step opens at its top, and the camera frames once the step's words set the card's height (#443 review).
    if (!kept) cols.scrollTop = 0;
    bar?.offer();
    watchLast(node, now.step);
    reanchorPopover();
    aim(view, step);
  };
  clearTimeout(swap);
  if (same || reduced()) {
    fill();
  } else {
    cols.classList.add("swap");
    swap = window.setTimeout(fill, 130);
  }
  markDots(box, now.step, list.length);
  (box.querySelector(".brief-back") as HTMLButtonElement).disabled = now.step === 0;
  if (step.check) runOf(view, step.check);
  syncFoot(step);
  wireTaps(view);
  light(view, step);
  paintOrder(view, step);
}

// The panel's dots: one per step, made again when the list grew or shrank since the panel was built, the played one marked.
function markDots(box: HTMLElement, at: number, count: number) {
  const dots = box.querySelector(".brief-dots");
  if (!dots) return;
  if (dots.childElementCount !== count) dots.replaceChildren(...Array.from({ length: count }, () => document.createElement("i")));
  dots.querySelectorAll("i").forEach((dot, i) => dot.classList.toggle("at", i === at));
  dots.setAttribute("aria-label", `Step ${at + 1} of ${count}`);
}

// The end-of-story bar ends the played list's last step: a single story's end, or a chapter's (#393). It goes under the step's words and
// figure. Ratify alone (#963) ends no story.
function endBar(node: HTMLElement, index: number, count: number): Bar | null {
  const catchUp = playingCatchUp();
  const now = player.current();
  if (!now || index !== count - 1 || now.chapter === RATIFY_ALONE || !endCounts()) return null;
  const key = `${now.project}|${now.pr}|${now.story}|${now.chapter}`;
  let bar = bars.get(key);
  // A part catch-up's bar is keyed by its part (#391).
  const about = catchUp ? { project: now.project, part: catchUp.part } : { project: now.project, pr: now.pr, chapter: now.chapter };
  if (!bar) {
    bar = storyBar(about, gistOf(now.chapter));
    bars.set(key, bar);
  }
  node.append(bar.node);
  return bar;
}

// The gist the bar's explain-back compares with (#397): the chapter's, or the part catch-up's one story's, when one of its parts is Core
// under Daniel's tiers now; none otherwise, so only a Core part's story offers explain-back.
function gistOf(chapter: number): string | undefined {
  const playing = playingBrief();
  const catchUp = playingCatchUp();
  const view = currentMap();
  const story = playing?.brief.brief.chapters[chapter];
  if (!view || !story) return undefined;
  const parts = catchUp ? [catchUp.part] : [...story.parts, ...story.steps.flatMap((step) => step.on)];
  const tierOf = (id: string) => {
    const part = view.doc.parts.find((each) => each.id === id);
    return part ? effectiveTier(part, view.state.user.tiers) : "";
  };
  return explainsBack(story.gist, parts, tierOf) ? story.gist : undefined;
}

// The panel's frame, built once per brief. Its height follows the step it shows, and Back and Next end it (#449).
function buildPanel(view: MapView, list: BriefStep[]) {
  const playing = playingBrief();
  const box = panel();
  // Closing gives the focus back to what opened the brief (spec #1035); opening leaves it, as the panel's does.
  overlayFocus("brief", box, String(player.current()?.pr ?? ""), () => null);
  const leave = pressable(text("button", "Leave", "btn quiet brief-leave"), null);
  hint(leave, "Close the brief; it opens again at this step");
  leave.addEventListener("click", closeBrief);
  // The explanations' `?` beside Leave (#524), as beside the sheet's ×; kept for the brief, its state set again when they switch.
  const header = text("div", "", "brief-header");
  header.append(explainToggle(explanationsOn()), leave);
  const cols = text("div", "", "brief-cols");
  const dots = text("div", "", "brief-dots");
  dots.setAttribute("role", "img");
  dots.append(...list.map(() => document.createElement("i")));
  // The brief's one live region (#456): Back and Next put the new step's title in it, and nothing else; the step itself is not live.
  const live = text("p", "", "visually-hidden brief-live");
  live.setAttribute("aria-live", "polite");
  const back = pressable(text("button", "Back", "btn brief-back"), null);
  hint(back, "The step before");
  back.addEventListener("click", () => move(-1));
  const next = pressable(text("button", "Next", "btn primary light brief-next"), null);
  next.id = "brief-next";
  hint(next, "The next step");
  next.addEventListener("click", () => advance());
  const foot = text("div", "", "brief-foot");
  foot.append(dots, back, next);
  // A PR that closes the pre-flighted issue, or a ticket under it (#394): what Daniel expected against what it touched.
  const line = expectedLine(playing?.expected, view.doc);
  const facts = factsChip();
  const stale = staleBaseLine(playing?.stale_base);
  const removed = removedNodes(playing?.brief.removed);
  const since = sinceLine();
  const bar = document.createElement("progress");
  bar.className = "brief-wait stream-bar";
  bar.setAttribute("aria-label", CATCH_UP_WAIT);
  // A story still being written keeps room for its bar and its line until it closes.
  const written = endCounts();
  if (!written) dots.after(text("p", "", "brief-quiet stream-said"));
  box.replaceChildren(header, ...(since ? [since] : []), ...(facts ? [facts] : []), ...removed, ...(stale ? [stale] : []), ...(line ? [text("p", line, "brief-expected")] : []), cols, ...(written ? [] : [bar]), foot, live);
}

// A "Since you read" story's head (#497): what it tells, from which head, and the full brief one click away, at the chapter played.
function sinceLine(): HTMLElement | null {
  const playing = playingBrief();
  const now = player.current();
  if (!playing?.since || !now) return null;
  const line = text("p", "Since you read ", "brief-since");
  const from = text("code", playing.since.slice(0, 7), "brief-since-head");
  from.setAttribute("translate", "no");
  line.append(from, ": only what this push changed. ");
  const full = pressable(text("button", "Full brief", "btn quiet brief-since-full"), null);
  full.setAttribute("aria-label", `Full brief of PR #${now.pr}`);
  hint(full, "Open the whole PR's brief at this head");
  const { project, pr } = now;
  full.addEventListener("click", () => void openBriefOf(project, pr, 0, true));
  line.append(full);
  return line;
}

// The stale-base line (#494): what main changed since an open PR's merge base that the brief relies on, under the panel's head. The
// server sends it for open PRs only, and only when something moved. Each kind is named once, its names left untranslated.
function staleBaseLine(stale: StaleBase | undefined): HTMLElement | null {
  if (!stale) return null;
  const groups: [string, string, string[]][] = [
    ["law", "laws", stale.laws],
    ["link", "links", stale.links],
    ["flow", "flows", stale.flows],
    ["paths of", "paths of", stale.paths],
    ["file", "files", stale.files],
  ];
  const shown = groups.filter(([, , names]) => names.length);
  if (!shown.length) return null;
  const line = text("p", "Main moved since this PR's base: ", "brief-stale");
  shown.forEach(([one, many, names], n) => {
    if (n) line.append(" · ");
    line.append(`${names.length === 1 ? one : many} `);
    // A kind shows its first three names; the rest are counted.
    const list = text("span", names.slice(0, 3).join(", "), "brief-stale-names");
    list.setAttribute("translate", "no");
    line.append(list);
    if (names.length > 3) line.append(` +${names.length - 3} more`);
  });
  line.setAttribute("data-key", "brief-stale");
  return hint(line, "The brief compares against the merge base; check these against main");
}

// "Partial facts · N" (#491): what the brief was written without, one line per input, opening below the panel's head. Built with the
// panel, so it stays open across steps. None when nothing was missing.
function factsChip(): HTMLElement | null {
  const playing = playingBrief();
  const lines = partialFactsLines(playing?.brief.partial_facts, playing?.partial ?? false, playing?.brief.pr);
  if (!lines.length) return null;
  const chip = text("details", "", "brief-facts");
  const summary = text("summary", `Partial facts · ${lines.length}`);
  hint(keyed(summary, "partial-facts"), "What this brief was written without");
  const list = text("ul", "", "brief-facts-list");
  for (const { line, files } of lines) {
    const item = text("li", line);
    if (files.length) {
      const paths = text("ul", "", "brief-facts-files");
      paths.setAttribute("translate", "no");
      paths.append(...files.map((path) => text("li", path)));
      item.append(paths);
    }
    list.append(item);
  }
  chip.append(summary, list);
  return chip;
}

function move(by: number) {
  if (by > 0 && nextToCome()) return;
  // A step come since the story opened may light a part in a folded zone, which opens for it now.
  if (streamNow()) setBrief(null, { ...litBy(steps()), marks: [] });
  const view = currentMap();
  if (!view || !player.current()) return;
  if (player.go(by, steps().length) === "done") return closeBrief();
  show(view, false);
  const live = panel().querySelector(".brief-live");
  if (live) live.textContent = steps()[player.current()?.step ?? 0]?.h ?? "";
}

// Next on a check grades it first: the right answer and the other ones, then the way on.
function advance() {
  const view = currentMap();
  const step = steps()[player.current()?.step ?? 0];
  if (view && step && checkWaits(step)) return grade(view, step);
  move(1);
}

// The Map text review of PR `number` (#645); none when its head changed no map text, or it cannot be read.
const readReview = (project: string, number: number) =>
  invoke("pr_map_review", { project, number }).catch((e: unknown): MapReview | null => {
    failure("pr_map_review")(e);
    return null;
  });
// Each map-landed reads the review again and "Review map text" starts it: only the latest request's reply applies, so a `reviewing`
// that comes after a later `done` does not undo it.
const reviewReply = latestReplies();
// "Review map text" or "Run again": the review starts, and its answer draws the step again unless a later read came since.
const startReview = (project: string, pr: number) =>
  reviewReply(invoke("map_review_start", { project, number: pr }), (got) => reviewed(project, pr, got));
// A review read again for the brief played: its step draws again, and a review that ended while Daniel waited says its line once.
function reviewed(project: string, pr: number, got: MapReview | null) {
  const now = player.current();
  if (!now || now.project !== project || now.pr !== pr) return;
  const was = mapReview();
  setReview(got);
  if (was?.state === "reviewing" && got && got.state !== "reviewing") sayAction(reviewLine(got)?.line ?? "");
  const view = currentMap();
  if (view) show(view, true);
}
// The server says a review changed (`map-landed`, #642): the open PR brief reads its review again. Heard once the first brief opens.
let hearing = false;
function hearReviews() {
  if (hearing) return;
  hearing = true;
  listen<string>("map-landed", (landed) => {
    const now = player.current();
    if (!now || now.pr <= 0 || playingBrief()?.landed || now.project !== landed) return;
    const { project, pr } = now;
    void reviewReply(readReview(project, pr), (got) => reviewed(project, pr, got));
  });
}

// A redraw of the map makes new plates: the brief lights them again, where it was. Another project's map closes it.
onDraw((view) => {
  const now = player.current();
  if (!now) return;
  if (now.project !== view.project) return closeBrief();
  show(view, true);
});
// The camera frames again when the window is resized (wired when the first brief opens, so the module loads anywhere).
let resizing = false;
const onResize = () => {
  const view = currentMap();
  if (view && player.current()) show(view, true);
};

// The explanations switched on or off (#524): the open brief's `?` says so, and its step draws again with or without its lines.
onExplanations(() => {
  const toggle = panel().querySelector<HTMLElement>(".brief-header .explain-toggle");
  if (toggle) pressToggle(toggle, explanationsOn());
  const view = currentMap();
  if (view && player.current()) show(view, true);
});

registerLayer("popover", { open: popoverOpen, close: closePopover });
registerLayer("brief", { open: briefOpen, close: closeBrief, holdsFocus: () => holdsFocus(panel()) });
