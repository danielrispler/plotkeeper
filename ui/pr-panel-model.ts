// The PR panel's sections (spec #957, ticket #961), as pure logic: what `pr-panel.ts` draws in the left panel for one PR, from `pr_panel`'s
// answer, the stored brief (`pr_brief_stored`, read without writing) and its Ratify rows (`pr_ratify`). The panel draws what this returns
// and holds no logic of its own. While no current brief is stored (#962) it says why: being written, failed, behind its PR's head, needing
// `claude`, or none; a stale brief's chapters stay readable (`pr-panel.ts` plays them as stored). Map changes and a decision play the Ratify step alone (#963),
// offered while it has something to show.

import { type AlsoRow, alsoRows, commitOnlyLine, RATIFY_ALONE } from "./map-brief-model.js";
import { counted } from "./map-model.js";
import { briefRatify, statusWords, stillTrueRows } from "./ratify.js";
import type { BriefInfo, BriefView, Figure, MapReview, MapState, PastGh, PastReason, PrPanel, RatifyRow, ReadyPr } from "./types.js";

/**
 * What the brief plays now, when it is this PR's: a chapter of the full brief, or of the "Since you read" story (`since`); `chapter` is
 * `RATIFY_ALONE` while the Ratify step plays alone.
 */
export type PrPlaying = { chapter: number; since: boolean } | null;
/**
 * `review`: the PR's Map text review (`pr_map_review`), null when its head changed no map text; `info`: the ready PR's brief info in the
 * map's state, null once merged or gone; `briefs`: whether `claude` writes briefs; `asking`: the panel asked for a write that the map's state
 * does not show yet; `map`: the live map's state, null with none drawn, which says whether Guard with a law shows (`shownGuard`).
 */
export type PrPanelInput = {
  panel: PrPanel; brief: BriefView | null; rows: RatifyRow[] | null; review: MapReview | null; playing: PrPlaying; nameOf: (id: string) => string; info: BriefInfo | null; briefs: boolean; asking: boolean; gh?: PastGh | "failed" | null; map: Pick<MapState, "source" | "law_patches"> | null;
};
/**
 * Why there is no current brief to read: `writing` shows the waiting card, its words the stage; `failed` offers Try again; `behind` marks a
 * stale brief that cannot be rewritten without `claude`; `needs-claude` and `none` say why there is none. Null with a current brief.
 */
type PrWait = { kind: "writing" | "failed" | "behind" | "needs-claude" | "none"; line: string } | null;

/**
 * A merged PR's story (#1422): the button, muted with `why` or not, and `note` of gh before the press (null once it has an account or
 * could not be asked); `cost` is what the line under it says (null while muted); `again` rewrites a commit-only story. Or the write's
 * waiting card, or its failure, whose Try again is muted with `why` too.
 */
type PrStory =
  | { kind: "button"; label: string; why: string | null; note: string | null; again: boolean; cost: { figure: Figure; ms: number | null } | null }
  | { kind: "writing"; line: string }
  | { kind: "failed"; line: string; why: string | null }
  | null;
const WHY: Record<PastReason, string> = {
  "no-claude": "Stories need Claude Code",
  "no-part": "None of its files belong to a part on today's map",
  untracked: "It changed nothing you track",
  "map-only": "Only the map changed, see Map changes",
  moved: "Most files have moved since this PR",
};
const GH_NOTE = { missing: "From the commit and diff only: gh isn't installed", installed: "From the commit and diff only: gh isn't signed in" };

function storyOf(panel: PrPanel, brief: BriefView | null, asking: boolean, gh: PrPanelInput["gh"]): PrStory {
  const past = panel.past;
  if (!panel.merged || !past) return null;
  if (past.state === "writing") return { kind: "writing", line: past.stage.kind === "checking" ? "Checking claims…" : past.stage.kind === "fixing" ? `Fixing ${past.stage.claims} ${past.stage.claims === 1 ? "problem" : "problems"}…` : "Writing the story…" };
  if (asking) return { kind: "writing", line: "Writing the story…" };
  const why = past.reason && WHY[past.reason];
  if (past.state === "failed") return { kind: "failed", line: "The story could not be written.", why };
  const cost = why ? null : { figure: past.estimate, ms: past.median_ms };
  if (past.state === "stored") return past.rewrite_with_gh && gh === "account" ? { kind: "button", label: "Write it again with the PR's description", why, note: null, again: true, cost } : null;
  if (brief) return null;
  return { kind: "button", label: "Write this PR's story", why, note: why || !gh || gh === "account" || gh === "failed" ? null : GH_NOTE[gh], again: false, cost };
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
};

const short = (commit: string) => commit.slice(0, 7);

const linesOf = (added: number | null, removed: number | null) => (added === null || removed === null ? "binary" : `+${added} −${removed}`);

/** PR `number`'s brief info among the ready PRs: an open PR the server has said nothing of has none stored and none being written. */
export function briefInfoOf(ready: ReadyPr[], number: number): BriefInfo | null {
  const pr = ready.find((each) => each.number === number);
  return pr ? (pr.brief ?? { stale: false, writing: false, chapters: [], quiet: false }) : null;
}

/** Opening the panel writes the brief: an open PR's with none stored, a failed write or a stale brief, with `claude` to write it. */
export const writesOnOpen = (info: BriefInfo | null, briefs: boolean): boolean =>
  briefs && !!info && !info.quiet && !info.writing && (info.chapters.length === 0 || info.stale || !!info.failed);

function waitOf(info: BriefInfo | null, briefs: boolean, asking: boolean, stored: boolean): PrWait {
  const stale = stored && !!info?.stale;
  if (briefs && (asking || info?.writing)) return { kind: "writing", line: stale ? "Writing the brief again for the newest push…" : "Writing the brief…" };
  if (briefs && info?.failed) return { kind: "failed", line: stale ? "The brief could not be written for the newest push; the one below is of an older push." : "The brief could not be written." };
  if (stale) return { kind: "behind", line: briefs ? "This brief is of an older push." : "This brief is of an older push; PR briefs need Claude to write it again." };
  if (stored) return null;
  if (info?.quiet) return { kind: "none", line: "Nothing you track changed in this PR, so it has no brief." };
  if (info && !briefs) return { kind: "needs-claude", line: "PR briefs need Claude: they are written by `claude`, which was not found." };
  return { kind: "none", line: "No brief is stored for this PR" };
}

export function prPanelView({ panel, brief, rows, review, playing, nameOf, info, briefs, asking, gh = null, map }: PrPanelInput): PrPanelView {
  const commitOnly = brief?.brief.partial_facts?.commit_only;
  const story = storyOf(panel, brief, asking, gh);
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
    read: brief ? `${chapters.filter((chapter) => chapter.read).length} of ${chapters.length} read` : null,
    next,
    // The short brief's own sentence, sent by the server, so the two say it alike.
    map: panel.map_changes ?? "The map did not change.",
    ratify,
    decisions,
    also,
    files,
    // A merged PR with an offer is told by its story; the brief's own waiting words are for open PRs.
    wait: panel.merged && panel.past ? null : waitOf(info, briefs, asking, brief !== null),
  };
}
