// The PR panel's sections (spec #957, ticket #961), as pure logic: what `pr-panel.ts` draws in the left panel for one PR, from `pr_panel`'s
// answer, the stored brief (`pr_brief_stored`, read without writing) and its Ratify rows (`pr_ratify`). The panel draws what this returns
// and holds no logic of its own. While an open PR has no current story, Chapters asks before a model reads it, or offers the button alone,
// by the project's answer (`ask`, spec #1485), or says why there is none (`wait`, #962): being written, needing its writer, or nothing to
// tell; a stale brief's chapters stay readable (`pr-panel.ts` plays them as stored). Map changes and a decision play the Ratify step alone (#963),
// offered while it has something to show.

import { canWrite, needsLine, sendsLine } from "./brief-writer-model.js";
import { type AlsoRow, alsoRows, commitOnlyLine, RATIFY_ALONE } from "./map-brief-model.js";
import { counted } from "./map-model.js";
import { NOT_SENT, removedLine } from "./words.js";
import { briefRatify, type LawsInUse, statusWords, stillTrueRows } from "./ratify.js";
import type { BriefInfo, BriefView, BriefWriters, Figure, MapReview, MapState, PastGh, PastReason, PrPanel, RatifyRow, ReadyPr } from "./types.js";

export type Consent = MapState["pr_consent"];
/**
 * What the brief plays now, when it is this PR's: a chapter of the full brief, or of the "Since you read" story (`since`); `chapter` is
 * `RATIFY_ALONE` while the Ratify step plays alone.
 */
export type PrPlaying = { chapter: number; since: boolean } | null;
/**
 * `review`: the PR's Map text review (`pr_map_review`), null when its head changed no map text; `info`: the ready PR's brief info in the
 * map's state, null once merged or gone; `who`: who writes briefs (#1774); `consent`: the project's answer to automatic briefs;
 * `asking`: the panel asked for a write that the map's state does not show yet; `map`: the live map's state, null with none drawn, which says
 * whether Guard with a law shows (`shownGuard`).
 */
export type PrPanelInput = {
  panel: PrPanel; brief: BriefView | null; rows: RatifyRow[] | null; review: MapReview | null; playing: PrPlaying; nameOf: (id: string) => string; info: BriefInfo | null; who: BriefWriters | null; consent: Consent; asking: boolean; gh?: PastGh | "failed" | null; map: LawsInUse | null;
};
/** What a press uses and takes, for the line under its button. */
export type Cost = { figure: Figure | null; ms: number | null };
// What a press sends, and to whom. With no text of the PR from `gh`, a merged PR's story is told from its commit.
const PR_TEXT = "the PR's description, linked issue and check results";
const COMMIT_TEXT = "the commit's message";
/**
 * Why there is no current brief to read: `writing` shows the waiting card, its words the stage; `behind` marks a stale brief that cannot be
 * rewritten without its writer; `needs-writer` and `none` say why there is none. Null with a current brief, and while the panel asks (`PrAsk`).
 */
type PrWait = { kind: "writing" | "behind" | "needs-writer" | "none"; line: string } | null;

/**
 * The block of an open PR with no current story (spec #1485, "The question"): its first button, `label`, with what a press uses and
 * sends; `question` adds the heading and the two choices for the project, while it has no answer, or, with `again`, while its yes was for
 * another writer. `lead` is said above it: a stale brief,
 * or a write that `failed`.
 */
type PrAsk = { question: boolean; again: boolean; lead: string | null; failed: boolean; label: string; cost: Cost | null; sent: string } | null;

/**
 * A merged PR's story (#1422): the button, muted with `why` or not, and `note` of gh before the press (null once it has an account or
 * could not be asked); `cost` is what the line under it says and `sent` what a press sends (null while muted); `again` rewrites a
 * commit-only story. Or the write's waiting card, or its failure, whose Try again is muted with `why` too.
 */
type PrStory =
  | { kind: "button"; label: string; why: string | null; note: string | null; again: boolean; cost: Cost | null; sent: string | null }
  | { kind: "writing"; line: string }
  | { kind: "failed"; line: string; why: string | null; cost: Cost | null; sent: string | null }
  | null;
const WHY: Record<Exclude<PastReason, "no-writer">, string> = {
  "no-part": "None of its files belong to a part on today's map",
  untracked: "It changed nothing you track",
  "map-only": "Only the map changed, see Map changes",
  moved: "Most files have moved since this PR",
};
const GH_NOTE = { missing: "From the commit and diff only: gh isn't installed", installed: "From the commit and diff only: gh isn't signed in" };

function storyOf({ panel, brief, asking, gh = null, who }: PrPanelInput): PrStory {
  const past = panel.past;
  if (!panel.merged || !past) return null;
  if (past.state === "writing") return { kind: "writing", line: past.stage.kind === "checking" ? "Checking claims…" : past.stage.kind === "fixing" ? `Fixing ${past.stage.claims} ${past.stage.claims === 1 ? "problem" : "problems"}…` : "Writing the story…" };
  if (asking) return { kind: "writing", line: "Writing the story…" };
  const why = past.reason === "no-writer" ? (needsLine(who, "Stories") ?? "Stories need another writer") : past.reason && WHY[past.reason];
  const price = why ? { cost: null, sent: null } : { cost: { figure: past.estimate, ms: past.median_ms }, sent: sendsLine(who, gh === "missing" || gh === "installed" ? COMMIT_TEXT : PR_TEXT) };
  if (past.state === "failed") return { kind: "failed", line: past.not_sent ? NOT_SENT : "The story could not be written.", why, ...price };
  if (past.state === "stored") return past.rewrite_with_gh && gh === "account" ? { kind: "button", label: "Write it again with the PR's description", why, note: null, again: true, ...price } : null;
  // A short brief, which code wrote while the PR was open, stays to be read beside the button.
  if (brief && !brief.brief.short) return null;
  return { kind: "button", label: "Write this PR's story", why, note: why || !gh || gh === "account" || gh === "failed" ? null : GH_NOTE[gh], again: false, ...price };
}

/** A chapter of the stored brief: its step count, the parts its steps light by name, whether it was read at the brief's head, and whether it plays. */
type ChapterRow = { index: number; title: string; steps: string; lights: string; read: boolean; playing: boolean };
/** A chapter of the "Since you read" story, one What's new entry each. */
type NewRow = { index: number; title: string; playing: boolean };
/**
 * A decision the agent declared: its Ratify status (null when Ratify does not offer it), the reasons it is not confirmed from the facts, and
 * whether pressing it plays Ratify, which shows it unless it is ratified.
 */
type DecisionRow = { text: string; status: string | null; flags: string[]; ratify: boolean };
type FileRow = { path: string; lines: string };
export type PrPanelView = {
  header: { number: number; title: string; line: string; merged: boolean; note: string | null };
  story: PrStory;
  whatsNew: NewRow[];
  chapters: ChapterRow[];
  // The "Since you read" story was not sent, while the brief itself is as it says (`not_sent` with no `failed`).
  sinceNotSent: string | null;
  // What the secret check took out of the stored brief's requests.
  removed: string | null;
  // "N of M read", null with no stored brief.
  read: string | null;
  // Continue reading's chapter: the first unread, else "Read again" from the first; null with no chapter.
  next: { chapter: number; label: "Continue reading" | "Read again" } | null;
  map: string;
  // Ratify alone: offered while the Ratify step has something to show (a row not yet ratified, Guard with a law, a line at its head), and
  // whether it plays now.
  ratify: { offered: boolean; playing: boolean };
  decisions: DecisionRow[];
  // Also touched: a newer brief's groups by kind, an older brief's writer lines.
  also: { groups: AlsoRow[]; lines: string[] };
  files: { total: string; rows: FileRow[] };
  wait: PrWait;
  ask: PrAsk;
};

const short = (commit: string) => commit.slice(0, 7);

const linesOf = (added: number | null, removed: number | null) => (added === null || removed === null ? "binary" : `+${added} −${removed}`);

/** PR `number`'s brief info among the ready PRs: an open PR the server has said nothing of has none stored and none being written. */
export function briefInfoOf(ready: ReadyPr[], number: number): BriefInfo | null {
  const pr = ready.find((each) => each.number === number);
  return pr ? (pr.brief ?? { stale: false, writing: false, chapters: [], quiet: false }) : null;
}

/**
 * Whether `brief` only stands in for the PR's story: the short brief code makes of a PR that loosens a law, which its writer can still tell
 * (`is_story`, `server/src/pr_briefs/write.rs`).
 */
export const standsIn = (brief: BriefView | null, briefs: boolean): boolean => briefs && !!brief?.brief.short && !!brief.brief.loosenings?.length;

// An open PR its writer could tell and that has no current story: none stored, a failed write, a stale brief or a stand-in.
const untold = (info: BriefInfo | null, briefs: boolean, brief: BriefView | null): boolean =>
  briefs && !!info && !info.quiet && ((info.chapters.length === 0 && !brief) || info.stale || !!info.failed || standsIn(brief, briefs));

/** Opening the panel writes the brief of a project that is "on": an open PR's with no current story, with its writer there. */
export const writesOnOpen = (info: BriefInfo | null, briefs: boolean, consent: Consent, brief: BriefView | null): boolean =>
  consent === "on" && untold(info, briefs, brief) && !info?.writing;

/** Whether a PR's brief is said to be being written: without "on", only when a person asked for it (spec #1485). */
export const saysWriting = (info: BriefInfo | null | undefined, consent: Consent): boolean => !!info?.writing && (consent === "on" || !!info.asked);

const isWriting = ({ info, who, consent, asking }: PrPanelInput): boolean => canWrite(who) && (asking || saysWriting(info, consent));

function askOf(input: PrPanelInput): PrAsk {
  const { panel, brief, info, who, consent } = input;
  if (isWriting(input) || !untold(info, canWrite(who), brief)) return null;
  const stale = !!brief && !!info?.stale;
  const failed = !!info?.failed;
  const why = info?.not_sent
    ? [NOT_SENT, ...(stale ? ["The brief below is of an older push."] : [])].join(" ")
    : stale ? "The brief could not be written for the newest push; the one below is of an older push." : "The brief could not be written.";
  const lead = failed ? why : stale ? "This brief is of an older push." : null;
  const cost = panel.usage ? { figure: panel.usage.estimate, ms: panel.usage.median_ms } : null;
  const again = consent === "again";
  return { question: consent === "ask" || again, again, lead, failed, label: failed ? "Try again" : stale ? "Explain it again" : "Explain this PR", cost, sent: sendsLine(who, PR_TEXT) };
}

function waitOf(input: PrPanelInput): PrWait {
  const { info, who, brief } = input;
  const stale = !!brief && !!info?.stale;
  if (isWriting(input)) return { kind: "writing", line: stale ? "Writing the brief again for the newest push…" : "Writing the brief…" };
  if (untold(info, canWrite(who), brief)) return null;
  const needs = needsLine(who, "PR explanations");
  if (stale && info?.quiet) return { kind: "none", line: "Nothing you track changed in this PR as of the newest push. The brief below is of an older push." };
  if (stale) return { kind: "behind", line: ["This brief is of an older push.", needs].filter(Boolean).join(" ") };
  if (brief) return null;
  if (info?.quiet) return { kind: "none", line: "Nothing you track changed in this PR, so it has no brief." };
  if (info && needs) return { kind: "needs-writer", line: needs };
  return { kind: "none", line: "No brief is stored for this PR" };
}

export function prPanelView(input: PrPanelInput): PrPanelView {
  const { panel, brief, rows, review, playing, nameOf, map } = input;
  const commitOnly = brief?.brief.partial_facts?.commit_only;
  const story = storyOf(input);
  const header = { number: panel.number, title: panel.title, line: panel.merged ? `merged · ${short(panel.head)}` : `${panel.branch ?? ""} · head ${short(panel.head)}`, merged: panel.merged, note: commitOnly ? commitOnlyLine(commitOnly, panel.number) : null };
  const whatsNew = panel.since_chapters.map((title, index) => ({ index, title, playing: !!playing?.since && playing.chapter === index }));
  // Reads count at the stored brief's head only: `pr_panel` keeps them for the latest stored brief, the one read here.
  const read = new Set(brief && panel.brief_head === brief.brief.head ? panel.chapters_read : []);
  const chapters = (brief?.brief.brief.chapters ?? []).map((chapter, index) => ({
    index,
    title: chapter.title,
    steps: counted(chapter.steps.length, "step", "steps"),
    lights: [...new Set(chapter.steps.flatMap((step) => step.on))].map(nameOf).join(", "),
    read: read.has(index),
    playing: !!playing && !playing.since && playing.chapter === index,
  }));
  const unread = chapters.find((chapter) => !chapter.read);
  const next = !chapters.length ? null : unread ? { chapter: unread.index, label: "Continue reading" as const } : { chapter: 0, label: "Read again" as const };
  // The Ratify step as the brief player would show it alone, with its review's Still true? rows.
  const offered = !!brief && briefRatify(brief.brief, rows && [...rows, ...stillTrueRows(review, panel.number)], review, [], map) !== null;
  const ratify = { offered, playing: playing?.chapter === RATIFY_ALONE };
  const decisions = (brief?.brief.brief.decisions ?? []).map((decision) => {
    const row = decision.id === null ? undefined : rows?.find((each) => each.kind === "decision" && each.id === decision.id);
    return { text: decision.text, status: row ? statusWords[row.status] : null, flags: decision.flags, ratify: offered && !!row && row.status !== "ratified" };
  });
  const also = { groups: alsoRows(brief?.brief.brief.also_groups ?? []), lines: (brief?.brief.brief.also ?? []).map((line) => line.line) };
  const sum = (pick: (file: PrPanel["files"][number]) => number | null) => panel.files.reduce((total, file) => total + (pick(file) ?? 0), 0);
  const files = {
    total: `${counted(panel.files.length, "file", "files")} · +${sum((file) => file.added)} −${sum((file) => file.removed)}`,
    rows: panel.files.map((file) => ({ path: file.path, lines: linesOf(file.added, file.removed) })),
  };
  return {
    header,
    story,
    whatsNew,
    chapters,
    sinceNotSent: !panel.merged && input.info?.not_sent && !input.info.failed ? NOT_SENT : null,
    removed: removedLine(brief?.brief.removed),
    read: brief ? `${chapters.filter((chapter) => chapter.read).length} of ${chapters.length} read` : null,
    next,
    // The short brief's own sentence, sent by the server, so the two say it alike.
    map: panel.map_changes ?? "The map did not change.",
    ratify,
    decisions,
    also,
    files,
    // A merged PR with an offer is told by its story; the brief's own waiting words are for open PRs.
    wait: panel.merged && panel.past ? null : waitOf(input),
    ask: panel.merged ? null : askOf(input),
  };
}
