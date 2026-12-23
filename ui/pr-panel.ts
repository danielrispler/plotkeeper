// The PR panel (spec #957, ticket #961): the whole of one PR in the left panel, open or merged, from `pr_panel` and the stored brief read
// without writing (`pr_brief_stored`): its header, What's new since you read, its chapters with read marks and Continue reading, the Map
// changes line, the decisions, Also touched and All files, each file opening in the editor as Also touched's do (`editor-link.ts`).
// `pr-panel-model.ts` builds the sections; this draws what it returns. A chapter, Continue reading and a What's new entry play through
// the brief's own open (`openBriefOf`), a stale brief's chapter as stored (`playChapter`), while the panel stays open beside it, the
// chapter playing marked; the brief's Esc layer closes it first, the panel's next. Each draw is patched in place (`patch`), keyed by what
// its buttons do, so a redraw keeps the focus, and a press reads the brief at press time, since a kept button may be of a draw before a
// brief landed. The map's draws (a brief opening or closing) mark what plays, and `map-landed` (a chapter read to its end) reads the PR
// again.
// Opening an open PR with no brief stored, a failed write or a stale brief writes it (`pr_brief`, ticket #962), when `claude` can: the
// chapters section shows the waiting card (`waitingCard`), a stale brief's chapters readable beside it, played as stored
// (`playStoredBrief`). When the brief lands (`map-landed`) the panel fills in and nothing plays; a failed write says so, with Try again.
// Map changes' Ratify and a decision's press play the Ratify step alone (#963) from the stored brief, writing nothing; when the brief closes
// the panel reads the PR again, so what was ratified shows.

import { availability, code, failure, held, hint, invoke, isUnavailable, keyed, listen, messageOf, patch, pressable, text } from "./dom.js";
import { pathLink } from "./editor-link.js";
import { explained, explanationsOn, explainToggle, onExplanations, PR_PANEL, pressToggle } from "./explanations.js";
import { currentMap, nameIn, onDraw, reloadMap, shownProject } from "./map.js";
import { openBriefOf, playStoredBrief, waitingCard } from "./map-brief.js";
import { latestRequest, prTarget, RATIFY_ALONE, unconfirmedReasons } from "./map-brief-model.js";
import { player, playingBrief, readingRatify } from "./map-brief-player.js";
import { openDrawer } from "./map-drawer.js";
import { commitDrawer, draftTime } from "./map-model.js";
import { panelShown, showPanel } from "./panel.js";
import { briefInfoOf, type PrPanelView, type PrPlaying, prPanelView, writesOnOpen } from "./pr-panel-model.js";
import { buildUsage, withHover } from "./run-cost.js";
import type { BriefInfo, BriefView, MapReview, PastGh, PrDiffArgs, PrPanel, RatifyRow } from "./types.js";
import { briefsWritten } from "./writers.js";

type Got = { panel: PrPanel; brief: BriefView | null; rows: RatifyRow[] | null; review: MapReview | null };
// The panel shown: its box (made anew by each draw of the left panel), the PR, what was read of it, why a read failed, the line an editor
// link said, and its `?`, kept across draws so a press keeps the focus. `asking`: the write it asked for, from the ask until the map's
// state read after its answer, which shows that write or how it ended. `played`: the brief played this PR at the map's last draw.
type Shown = {
  box: HTMLElement; landed: string | undefined; project: string; number: number; got: Got | null; problem: string | null; said: string; toggle: HTMLElement; asking: boolean; played: boolean; gh: PastGh | "failed" | null; ghAsking: boolean;
};
let shown: Shown | null = null;
const latest = latestRequest();

const landedOf = (at: Shown) => at.landed ?? (at.got?.panel.merged ? at.got.panel.head : undefined);

const isShown = (at: Shown) => {
  const now = panelShown();
  return shown === at && now?.kind === "pr" && now.project === at.project && now.number === at.number && now.landed === at.landed;
};

/** Draws PR `number` of `project` into `box`, the left panel's `pr` kind (`panel.ts`), and reads it; opening it writes its brief when due. */
export function prPanelIn(box: HTMLElement, project: string, number: number, landed?: string) {
  const same = shown?.project === project && shown.number === number && landedOf(shown) === landed ? shown : null;
  shown = { box, project, number, landed, got: same?.got ?? null, problem: null, said: "", toggle: same?.toggle ?? explainToggle(explanationsOn()), asking: false, played: same?.played ?? false, gh: same?.gh ?? null, ghAsking: false };
  hear();
  if (writesOnOpen(infoOf(shown), briefsWritten())) void write(shown, false);
  draw();
  void read();
}

// The PR's brief info in its map's state, null once merged or gone.
function infoOf(at: Shown): BriefInfo | null {
  const view = currentMap();
  return !landedOf(at) && view?.project === at.project ? briefInfoOf(view.state.ready ?? [], at.number) : null;
}

// Writes the PR's full brief in the background, as the brief's own open does, but plays nothing when it lands: the panel fills in. The
// panel says it is written until the map's state is read again after the answer: that state shows the write, or how it ended (a write
// that failed at once may reach the map before the answer does), and the panel follows it from then on. `press`: Daniel pressed for it, so
// it is written whatever the project's answer to automatic briefs (#1486).
async function write(at: Shown, press: boolean) {
  at.asking = true;
  draw();
  try {
    const got = await invoke("pr_brief", { project: at.project, number: at.number, full: true, ...(press && { press }) });
    // A brief came at once (one stored meanwhile): it is read.
    if (got && !("writing" in got)) void read();
    await reloadMap().catch(failure("map"));
  } catch (e) {
    failure("pr_brief")(e);
  }
  at.asking = false;
  draw();
}

// Reads the PR, its stored brief, its Ratify rows and its Map text review; only the latest read applies, and only while its panel shows.
async function read() {
  const at = shown;
  if (!at) return;
  const wanted = latest.begin();
  const { project, number } = at;
  const landed = landedOf(at);
  const target = prTarget(project, number, landed);
  try {
    const [panel, brief, rows, review] = await Promise.all([
      invoke("pr_panel", target),
      invoke("pr_brief_stored", target).catch((e: unknown) => {
        failure("pr_brief_stored")(e);
        return null;
      }),
      invoke("pr_ratify", target).catch((e: unknown) => {
        failure("pr_ratify")(e);
        return undefined;
      }),
      landed ? null : invoke("pr_map_review", { project, number }).catch((e: unknown): MapReview | null => {
        failure("pr_map_review")(e);
        return null;
      }),
    ]);
    if (!wanted() || shown !== at) return;
    const offer = rows === undefined ? (panel.merged && brief?.brief.head === panel.head ? null : []) : rows;
    at.got = { panel, brief: brief && panel.merged ? { ...brief, landed: panel.head } : brief, rows: offer, review };
    at.problem = null;
  } catch (e) {
    if (!wanted() || shown !== at) return;
    at.problem = messageOf(e);
  }
  draw();
  void askGh(at);
}

// Whether gh holds an account decides two of the story's words (#1422), so it is asked after the panel drew, and only when the offer shows
// them: a button to press, or a commit-only story that could be written again. A failed question leaves the button as it is.
async function askGh(at: Shown) {
  const past = at.got?.panel.past;
  if (at.ghAsking || !past || !at.got?.panel.merged || !((past.state === "ready" && !past.reason) || (past.state === "stored" && past.rewrite_with_gh))) return;
  at.ghAsking = true;
  at.gh = await invoke("past_story_gh", { project: at.project }).catch((e: unknown) => {
    failure("past_story_gh")(e);
    return "failed" as const;
  });
  at.ghAsking = false;
  draw();
}

// Writes the merged PR's story, from a press only (`write_past_story`): the waiting card from the press until the PR is read again.
async function writeStory(at: Shown) {
  at.asking = true;
  draw();
  at.box.querySelector(".pr-chapters")?.querySelector<HTMLElement>(".pr-section-title")?.focus();
  try {
    await invoke("write_past_story", { project: at.project, number: at.number, landed: landedOf(at) ?? "" });
  } catch (e) {
    failure("write_past_story")(e);
  }
  await read();
  at.asking = false;
  draw();
}

// What the brief plays now, when it plays this PR.
function playingOf(at: Shown): PrPlaying {
  const now = player.current();
  if (!now || now.project !== at.project || now.pr !== at.number || playingBrief()?.landed !== at.got?.brief?.landed) return null;
  return { chapter: now.chapter, since: now.story !== "" };
}

function draw() {
  const at = shown;
  if (!at || !isShown(at)) return;
  const view = currentMap();
  const nameOf = (id: string) => nameIn(view, id);
  pressToggle(at.toggle, explanationsOn());
  const head = text("div", "", "pr-head");
  head.append(held(at.toggle));
  if (!at.got) {
    head.append(text("p", `PR #${at.number}`, "pr-eyebrow"), text("h2", at.problem ? `PR #${at.number} could not be read` : `Reading PR #${at.number}…`, "pr-title"));
    const nodes = [head, ...(at.problem ? [text("p", at.problem, "pr-quiet")] : [])];
    return patch(at.box, nodes);
  }
  const got = at.got;
  const reading = readingRatify(at.project, got.brief);
  const sections = prPanelView({ ...got, rows: reading === undefined ? got.rows : reading, playing: playingOf(at), nameOf, info: infoOf(at), briefs: briefsWritten(), asking: at.asking, gh: at.gh, map: view?.state ?? null });
  head.append(...headerNodes(sections));
  // Ratify alone plays the stored brief as it is, whatever its head: it writes nothing. A press reads the brief at press time, as every
  // listener here does: `patch` keeps a keyed button and its listener from the draw that made it, and a brief may have landed since.
  const ratify = got.brief ? () => void (at.got?.brief && playStoredBrief(at.project, at.number, RATIFY_ALONE, at.got.brief)) : null;
  patch(at.box, [head, ...whatsNewNodes(at, sections), chaptersNode(at, sections, got), mapNode(sections, ratify), ...decisionsNodes(sections, ratify), ...alsoNodes(at, sections, got.panel), filesNode(at, sections, got.panel), saidNode(at)]);
}

function headerNodes(sections: PrPanelView): HTMLElement[] {
  const { number, title, line, merged, note } = sections.header;
  const meta = text("p", "", "pr-meta");
  const where = text("span", line);
  where.translate = false;
  meta.append(where, text("span", merged ? "Merged" : "Open", "tag"));
  return [text("p", `PR #${number}`, "pr-eyebrow"), text("h2", title || `PR #${number}`, "pr-title"), ...(note ? [text("p", note, "pr-quiet pr-source")] : []), meta];
}

// A section: its heading, with a note beside it, and its explanation line under it while explanations show.
function section(name: string, title: string, line: string, note = ""): HTMLElement {
  const box = text("div", "", `pr-section pr-${name}`);
  box.dataset.key = `section-${name}`;
  const top = text("div", "", "pr-section-head");
  top.append(text("h3", title, "pr-section-title"));
  if (note) top.append(text("span", note, "pr-count"));
  box.append(...explained(top, line, explanationsOn()));
  return box;
}
const listOf = () => {
  const list = text("ul", "", "pr-list");
  // Safari drops a list's semantics under `list-style: none`; the role brings them back.
  list.setAttribute("role", "list");
  return list;
};
// A row that plays a chapter: its title and note, `aria-current` while it plays, its hint `words`, and a read mark (`mark`, `read`) for a
// chapter of the brief. Its key pins what it plays.
type PlayRow = { key: string; title: string; note: string; playing: boolean; play: () => void; words: string; mark?: string; read?: boolean };
function playRow({ key, title, note, playing, play, words, mark, read = false }: PlayRow): HTMLElement {
  const item = text("li", "");
  const button = keyed(pressable(text("button", "", "quiet pr-row"), null, play), key);
  hint(button, words);
  if (playing) button.setAttribute("aria-current", "true");
  if (mark !== undefined) {
    const glyph = text("span", mark, "pr-mark");
    glyph.setAttribute("aria-hidden", "true");
    button.append(glyph);
  }
  const shown = text("span", "", "pr-row-words");
  shown.append(text("span", title, "pr-row-title"), text("span", note, "pr-row-note"));
  if (read) shown.append(text("span", ", read", "visually-hidden"));
  button.append(shown);
  item.append(button);
  return item;
}

function whatsNewNodes(at: Shown, sections: PrPanelView): HTMLElement[] {
  if (!sections.whatsNew.length) return [];
  const box = section("new", "What's new since you read", PR_PANEL.whatsNew);
  const list = listOf();
  const of = sections.whatsNew.length;
  for (const entry of sections.whatsNew) {
    const note = of > 1 ? `since you read · ${entry.index + 1} of ${of}` : "since you read";
    const play = () => void openBriefOf(at.project, at.number, entry.index, false);
    list.append(playRow({ key: `new-${entry.index}`, title: entry.title, note, playing: entry.playing, play, words: "Play what changed since you read, on the map" }));
  }
  box.append(list);
  return [box];
}

// The brief's state while there is no current brief to read (#962): the waiting card while it is written, a failure with Try again, or
// why there is none; under the explanations setting, a line on the waiting and failed states.
function waitNodes(at: Shown, sections: PrPanelView): HTMLElement[] {
  const wait = sections.wait;
  if (!wait) return [];
  if (wait.kind === "writing") {
    // A fresh host each draw: `patch` keeps the card on the page, its live region and bar, and changes its words in place.
    const host = keyed(text("div", "", "pr-wait"), "wait");
    waitingCard(host, wait.line);
    return explained(host, PR_PANEL.writing, explanationsOn());
  }
  if (wait.kind === "failed") {
    const row = keyed(text("div", "", "pr-failed"), "failed");
    // The waiting card takes the button's place: the focus moves to the Chapters heading, not the page.
    const retry = () => {
      void write(at, true);
      at.box.querySelector(".pr-chapters")?.querySelector<HTMLElement>(".pr-section-title")?.focus();
    };
    const again = keyed(pressable(text("button", "Try again", "primary pr-retry"), null, retry), `retry-${at.number}`);
    hint(again, "Write this PR's brief again");
    row.append(text("p", wait.line, "pr-line"), again);
    return explained(row, PR_PANEL.failed, explanationsOn());
  }
  return [keyed(text("p", wait.line, "pr-quiet"), `wait-${wait.kind}`)];
}

// A merged PR's story (#1422): its button with the cost line under it, muted with its reason beside it, never hidden; or the waiting card, or the
// failure with Try again. The button is one keyed node whatever it says, so a redraw keeps its focus.
function storyNodes(at: Shown, sections: PrPanelView): HTMLElement[] {
  const story = sections.story;
  if (!story) return [];
  if (story.kind === "writing") {
    const host = keyed(text("div", "", "pr-wait"), "wait");
    waitingCard(host, story.line, "Writing the story");
    return explained(host, PR_PANEL.writing, explanationsOn());
  }
  const press = () => {
    if (!isUnavailable(again)) void writeStory(at);
  };
  const why = story.why ? [text("p", story.why, "pr-quiet pr-story-why")] : [];
  const again = keyed(pressable(text("button", story.kind === "failed" ? "Try again" : story.label, "primary pr-story-button"), null, press), "story-button");
  if (story.kind === "failed") {
    const row = keyed(text("div", "", "pr-failed"), "failed");
    availability(again, "Write this PR's story again", story.why);
    row.append(text("p", story.line, "pr-line"), again, ...why);
    return explained(row, PR_PANEL.failed, explanationsOn());
  }
  const block = keyed(text("div", "", "pr-story"), "story");
  const { line, share } = story.cost ? buildUsage(story.cost.figure, draftTime(story.cost.ms)) : { line: "", share: null };
  availability(again, share ?? "Write this PR's story with Claude Code", story.why);
  block.append(again, ...why);
  if (story.cost) {
    block.append(withHover(text("p", line, "run-cost pr-story-cost"), share));
  }
  if (story.note) block.append(text("p", story.note, "pr-quiet pr-story-note"));
  return [block];
}

function chaptersNode(at: Shown, sections: PrPanelView, got: Got): HTMLElement {
  const box = section("chapters", "Chapters", PR_PANEL.chapters, sections.read ?? "");
  // Focusable by code alone, for Try again's press.
  box.querySelector(".pr-section-title")?.setAttribute("tabindex", "-1");
  box.append(...waitNodes(at, sections));
  const story = storyNodes(at, sections);
  if (!got.brief || !sections.chapters.length) {
    box.append(...story);
    return box;
  }
  // The brief read last, at press time (see `draw`).
  const play = (chapter: number) => playChapter(at.project, at.number, chapter, at.got?.brief ?? null);
  const list = listOf();
  for (const chapter of sections.chapters) {
    const note = chapter.lights ? `${chapter.steps} · lights ${chapter.lights}` : chapter.steps;
    const row = { key: `chapter-${chapter.index}`, title: chapter.title, note, playing: chapter.playing, play: () => void play(chapter.index) };
    list.append(playRow({ ...row, words: "Play this chapter on the map", mark: chapter.read ? "✓" : "○", read: chapter.read }));
  }
  box.append(list);
  const next = sections.next;
  if (next) {
    const title = sections.chapters[next.chapter]?.title ?? "";
    const button = keyed(pressable(text("button", next.label, "primary light pr-continue"), null, () => void play(next.chapter)), `continue-${next.chapter}`);
    button.setAttribute("aria-label", `${next.label}: ${title}`);
    hint(button, next.label === "Read again" ? "Play the brief again from its first chapter" : "Play the first chapter you haven't read");
    box.append(button);
  }
  box.append(...story);
  return box;
}

// Map changes: its line, and Ratify, which plays the Ratify step alone, while it has something to show.
function mapNode(sections: PrPanelView, ratify: (() => void) | null): HTMLElement {
  const box = section("map", "Map changes", PR_PANEL.map);
  if (ratify && sections.ratify.offered) {
    const button = keyed(pressable(text("button", "Ratify", "quiet pr-ratify"), null, ratify), "ratify");
    button.setAttribute("aria-label", "Ratify: accept or overturn this PR's changes");
    hint(button, "Play the Ratify step on the map: accept or overturn what this PR changed or decided");
    if (sections.ratify.playing) button.setAttribute("aria-current", "true");
    box.querySelector(".pr-section-head")?.append(button);
  }
  box.append(text("p", sections.map, "pr-line"));
  return box;
}

// The decisions: each its text and Ratify status; one Ratify shows is a button that plays it.
function decisionsNodes(sections: PrPanelView, ratify: (() => void) | null): HTMLElement[] {
  if (!sections.decisions.length) return [];
  const box = section("decisions", "Decisions", PR_PANEL.decisions);
  const list = listOf();
  sections.decisions.forEach((decision, i) => {
    const item = text("li", "", "pr-decision");
    const open = ratify && decision.ratify;
    const line = text(open ? "span" : "p", decision.text, "pr-decision-text");
    if (decision.status) line.append(" ", text("span", decision.status, "tag"));
    if (open) {
      const button = keyed(pressable(text("button", "", "quiet pr-row pr-decision-open"), null, ratify), `decision-${i}`);
      hint(button, "Accept or overturn it in Ratify, on the map");
      button.append(line);
      item.append(button);
    } else item.append(line);
    if (decision.flags.length) {
      item.append(text("p", "not confirmed from the facts", "pr-quiet pr-unconfirmed"));
      const reasons = unconfirmedReasons(decision.flags);
      if (reasons.length) {
        const why = text("ul", "", "pr-why");
        why.append(...reasons.map((reason) => text("li", reason)));
        item.append(why);
      }
    }
    list.append(item);
  });
  box.append(list);
  return [box];
}

// Where a file opens: a PR's head, in its worktree when checked out, else the main checkout's copy, which `said` says; a merged PR's
// file opens in the main checkout, where its change is.
function fileLink(at: Shown, panel: PrPanel, path: string, kind: string): HTMLElement {
  const said = (line: string | null) => {
    at.said = line ?? "";
    draw();
  };
  const head = panel.merged || panel.branch === null ? {} : { head: { branch: panel.branch, commit: panel.head }, said };
  return keyed(pathLink(at.project, path, head), `${kind}:${panel.head}:${path}`);
}
const saidNode = (at: Shown) => keyed(text("p", at.said, "pr-quiet pr-said"), "said");

function alsoNodes(at: Shown, sections: PrPanelView, panel: PrPanel): HTMLElement[] {
  const { groups, lines } = sections.also;
  if (!groups.length && !lines.length) return [];
  const box = section("also", "Also touched", PR_PANEL.also);
  for (const group of groups) {
    const head = text("div", "", "pr-group-head");
    head.append(text("h4", group.name, "pr-group-name"), text("span", group.counts, "pr-count"));
    const list = listOf();
    for (const file of group.files) {
      const item = text("li", "");
      item.append(fileLink(at, panel, file.path, "also"));
      if (file.laws.length) item.append(" ", text("span", `@law: ${file.laws.join(", ")}`, "pr-quiet"));
      if (file.ignored) item.append(" ", text("span", "ignored", "tag"));
      list.append(item);
    }
    box.append(head, list);
  }
  for (const line of lines) box.append(text("p", line, "pr-line"));
  return [box];
}

// See the code: the whole PR's diff in the drawer (its 80-file cap kept), from where it left the default branch, or, once merged, from
// its landed commit's first parent.
function diffOf(at: Shown, panel: PrPanel): PrDiffArgs {
  const ask = { project: at.project, number: panel.number, head: panel.head, title: panel.title };
  return panel.merged ? { ...ask, landed: panel.head } : ask;
}

function filesNode(at: Shown, sections: PrPanelView, panel: PrPanel): HTMLElement {
  const box = section("files", "All files", PR_PANEL.files, sections.files.total);
  const head = box.querySelector(".pr-section-head");
  const button = keyed(pressable(text("button", "See the code", "quiet pr-code"), null), `code-${panel.head}`);
  hint(button, "Open every changed file's diff, beside the map");
  button.setAttribute("aria-label", "See the code: all files");
  button.addEventListener("click", () => {
    invoke("pr_diff", diffOf(at, at.got?.panel ?? panel))
      .then((found) => openDrawer(commitDrawer(found)))
      .catch(failure("pr_diff"));
  });
  head?.append(button);
  const list = listOf();
  list.classList.add("pr-files");
  for (const file of sections.files.rows) {
    const item = text("li", "", "pr-file");
    const lines = code(file.lines);
    lines.className = "pr-lines";
    item.append(fileLink(at, panel, file.path, "file"), lines);
    list.append(item);
  }
  box.append(list);
  return box;
}

// `map-landed` (a chapter read to its end, a brief stored) reads the shown PR again. Heard once the first PR panel opens.
let hearing = false;
function hear() {
  if (hearing) return;
  hearing = true;
  void listen<string>("map-landed", (landed) => {
    if (shown?.project === landed && isShown(shown)) void read();
  });
}
// A draw of the map follows a brief opening or closing: the chapter playing is marked again, and a brief of this PR that closed may have
// ratified something, so the PR is read again.
onDraw(() => {
  if (shown) {
    const played = playingOf(shown) !== null;
    if (shown.played && !played && isShown(shown)) void read();
    shown.played = played;
  }
  draw();
});
onExplanations(() => draw());

// The PR asked to open once its project's map is drawn, and the chapter to play then.
let pending: { project: string; number: number; chapter: number | undefined; landed: string | undefined } | null = null;

/**
 * Opens PR `number` of `project` in the PR panel once the project's map is drawn, and plays `chapter` of its full brief when given (past
 * a "Since you read" story), the panel staying open beside it. The one open the ways into a PR call.
 */
export function openPrPanel(project: string, number: number, chapter?: number, landed?: string) {
  // This week is available during First map. Reading a landed PR needs no live map to play on.
  const here = landed && chapter === undefined ? shownProject() : currentMap()?.project;
  if (here !== project) {
    pending = { project, number, chapter, landed };
    return;
  }
  pending = null;
  showPanel({ kind: "pr", ...prTarget(project, number, landed) });
  if (chapter !== undefined) void playChapter(project, number, chapter, null, landed);
}

/**
 * Plays `chapter` of PR `number`'s full brief beside its panel (past a "Since you read" story) through the brief's own open; a stale
 * brief's as stored (`stored`, the brief read already, else read now), so the press writes nothing and nothing waits on the rewrite that
 * opening the panel starts: when that lands the panel fills in and nothing plays. Every chapter the panel or a way in plays comes here.
 */
async function playChapter(project: string, number: number, chapter: number, stored: BriefView | null = null, landed = stored?.landed) {
  const view = currentMap();
  const info = view?.project === project ? briefInfoOf(view.state.ready ?? [], number) : null;
  if (!landed && !info?.stale) return openBriefOf(project, number, chapter, true);
  const brief =
    stored ??
    (await invoke("pr_brief_stored", prTarget(project, number, landed)).catch((e: unknown) => {
      failure("pr_brief_stored")(e);
      return null;
    }));
  if (brief) await playStoredBrief(project, number, chapter, landed ? { ...brief, landed } : brief);
}
onDraw((view) => {
  if (!pending || pending.project !== view.project || view.scrub) return;
  const { project, number, chapter, landed } = pending;
  openPrPanel(project, number, chapter, landed);
});

/**
 * The project shown changed: a PR panel of another project closes, so one project's PR is never read over another's map, and a PR still
 * waiting for another project's map to draw is dropped, so it never opens later by surprise.
 */
export function followProject(project: string | null) {
  if (pending && pending.project !== project) pending = null;
  const now = panelShown();
  if (now?.kind === "pr" && now.project !== project) showPanel(null);
}
