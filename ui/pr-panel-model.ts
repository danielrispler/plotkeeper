// The PR panel's sections (spec #957, ticket #961), as pure logic: what `pr-panel.ts` draws in the left panel for one PR, from `pr_panel`'s
// answer, the stored brief (`pr_brief_stored`, read without writing) and its Ratify rows (`pr_ratify`). The panel draws what this returns
// and holds no logic of its own.

import { type AlsoRow, alsoRows } from "./map-brief-model.js";
import { counted } from "./map-model.js";
import { statusWords } from "./ratify.js";
import type { BriefView, MapCounts, PrPanel, RatifyRow } from "./types.js";

/** What the brief plays now, when it is this PR's: a chapter of the full brief, or of the "Since you read" story (`since`). */
export type PrPlaying = { chapter: number; since: boolean } | null;
export type PrPanelInput = { panel: PrPanel; brief: BriefView | null; rows: RatifyRow[]; playing: PrPlaying; nameOf: (id: string) => string };

/** A chapter of the stored brief: its step count, the parts its steps light by name, whether it was read at the brief's head, and whether it plays. */
type ChapterRow = { index: number; title: string; steps: string; lights: string; read: boolean; playing: boolean };
/** A chapter of the "Since you read" story, one What's new entry each. */
type NewRow = { index: number; title: string; playing: boolean };
/** A decision the agent declared: its Ratify status (null when Ratify does not offer it) and the reasons it is not confirmed from the facts. */
type DecisionRow = { text: string; status: string | null; flags: string[] };
type FileRow = { path: string; lines: string };
export type PrPanelView = {
  header: { number: number; title: string; line: string; merged: boolean };
  whatsNew: NewRow[];
  chapters: ChapterRow[];
  // "N of M read", null with no stored brief.
  read: string | null;
  // Continue reading's chapter: the first unread, else "Read again" from the first; null with no chapter.
  next: { chapter: number; label: "Continue reading" | "Read again" } | null;
  map: string;
  decisions: DecisionRow[];
  // Also touched: a newer brief's groups by kind, an older brief's writer lines.
  also: { groups: AlsoRow[]; lines: string[] };
  files: { total: string; rows: FileRow[] };
};

const short = (commit: string) => commit.slice(0, 7);

// The Map changes line, the short brief's counts in words, each kind at zero left out.
const mapKinds: [keyof Omit<MapCounts, "lit">, string, string][] = [
  ["parts_added", "part", "added"], ["parts_removed", "part", "removed"], ["parts_edited", "part", "edited"],
  ["zones_added", "zone", "added"], ["zones_removed", "zone", "removed"], ["zones_edited", "zone", "edited"],
  ["actors_added", "actor", "added"], ["actors_removed", "actor", "removed"],
  ["links_added", "link", "added"], ["links_removed", "link", "removed"],
  ["laws_added", "law", "added"], ["laws_removed", "law", "removed"],
];
function mapLine(counts: MapCounts | null): string {
  if (!counts) return "The map did not change.";
  const said = mapKinds.filter(([key]) => counts[key] > 0).map(([key, one, how]) => `${counted(counts[key], one, `${one}s`)} ${how}`);
  if (counts.unmarked > 0) said.push(counted(counts.unmarked, "other change", "other changes"));
  return said.length ? said.join(", ") : "The map did not change.";
}

const linesOf = (added: number | null, removed: number | null) => (added === null || removed === null ? "binary" : `+${added} −${removed}`);

export function prPanelView({ panel, brief, rows, playing, nameOf }: PrPanelInput): PrPanelView {
  const header = { number: panel.number, title: panel.title, line: panel.merged ? `merged · ${short(panel.head)}` : `${panel.branch ?? ""} · head ${short(panel.head)}`, merged: panel.merged };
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
  const decisions = (brief?.brief.brief.decisions ?? []).map((decision) => {
    const row = decision.id === null ? undefined : rows.find((each) => each.kind === "decision" && each.id === decision.id);
    return { text: decision.text, status: row ? statusWords[row.status] : null, flags: decision.flags };
  });
  const also = { groups: alsoRows(brief?.brief.brief.also_groups ?? []), lines: (brief?.brief.brief.also ?? []).map((line) => line.line) };
  const sum = (pick: (file: PrPanel["files"][number]) => number | null) => panel.files.reduce((total, file) => total + (pick(file) ?? 0), 0);
  const files = {
    total: `${counted(panel.files.length, "file", "files")} · +${sum((file) => file.added)} −${sum((file) => file.removed)}`,
    rows: panel.files.map((file) => ({ path: file.path, lines: linesOf(file.added, file.removed) })),
  };
  return {
    header,
    whatsNew,
    chapters,
    read: brief ? `${chapters.filter((chapter) => chapter.read).length} of ${chapters.length} read` : null,
    next,
    map: mapLine(panel.map_counts),
    decisions,
    also,
    files,
  };
}
