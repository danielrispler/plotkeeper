// The PR panel (spec #957, ticket #961): the whole of one PR in the left panel, open or merged, from `pr_panel` and the stored brief read
// without writing (`pr_brief_stored`): its header, What's new since you read, its chapters with read marks and Continue reading, the Map
// changes line, the decisions, Also touched and All files, each file opening in the editor as Also touched's do (`editor-link.ts`).
// `pr-panel-model.ts` builds the sections; this draws what it returns. A chapter, Continue reading and a What's new entry play through
// the brief's own open (`openBriefOf`) while the panel stays open beside it, the chapter playing marked; the brief's Esc layer closes
// it first, the panel's next. Each draw is patched in place (`patch`), keyed by what its buttons do, so a redraw keeps the focus; the map's
// draws (a brief opening or closing) mark what plays, and `map-landed` (a chapter read to its end) reads the PR again.
// Opening an open PR with no brief stored, a failed write or a stale brief writes it (`pr_brief`, ticket #962), when `claude` can: the
// chapters section shows the waiting card (`waitingCard`), a stale brief's chapters readable beside it, played as stored
// (`playStoredBrief`). When the brief lands (`map-landed`) the panel fills in and nothing plays; a failed write says so, with Try again.
// Map changes' Ratify and a decision's press play the Ratify step alone (#963) from the stored brief, writing nothing; when the brief closes
// the panel reads the PR again, so what was ratified shows.

import { code, failure, held, hint, invoke, keyed, listen, messageOf, patch, pressable, text } from "./dom.js";
import { pathLink } from "./editor-link.js";
import { explained, explanationsOn, explainToggle, onExplanations, PR_PANEL, pressToggle } from "./explanations.js";
import { currentMap, onDraw } from "./map.js";
import { openBriefOf, playStoredBrief, waitingCard } from "./map-brief.js";
import { latestRequest, RATIFY_ALONE, unconfirmedReasons } from "./map-brief-model.js";
import { player } from "./map-brief-player.js";
import { openDrawer } from "./map-drawer.js";
import { commitDrawer } from "./map-model.js";
import { panelShown, showPanel } from "./panel.js";
import { briefInfoOf, type PrPanelView, type PrPlaying, prPanelView, writesOnOpen } from "./pr-panel-model.js";
import type { BriefInfo, BriefView, MapReview, PrDiffArgs, PrPanel, RatifyRow } from "./types.js";
import { briefsWritten } from "./writers.js";

type Got = { panel: PrPanel; brief: BriefView | null; rows: RatifyRow[]; review: MapReview | null };
// The panel shown: its box (made anew by each draw of the left panel), the PR, what was read of it, why a read failed, the line an editor
// link said, and its `?`, kept across draws so a press keeps the focus. `asking`: the write it asked for, from the ask until the map's
// first draw after its answer, which shows that write in its state. `played`: the brief played this PR at the map's last draw.
type Shown = {
  box: HTMLElement; project: string; number: number; got: Got | null; problem: string | null; said: string; toggle: HTMLElement; asking: "call" | "draw" | null; played: boolean;
};
let shown: Shown | null = null;
const latest = latestRequest();

const isShown = (at: Shown) => {
  const now = panelShown();
  return shown === at && now?.kind === "pr" && now.project === at.project && now.number === at.number;
};

/** Draws PR `number` of `project` into `box`, the left panel's `pr` kind (`panel.ts`), and reads it; opening it writes its brief when due. */
export function prPanelIn(box: HTMLElement, project: string, number: number) {
  const same = shown?.project === project && shown.number === number ? shown : null;
  shown = { box, project, number, got: same?.got ?? null, problem: null, said: "", toggle: same?.toggle ?? explainToggle(explanationsOn()), asking: null, played: same?.played ?? false };
  hear();
  if (writesOnOpen(infoOf(shown), briefsWritten())) void write(shown);
  draw();
  void read();
}

// The PR's brief info in its map's state, null once merged or gone.
function infoOf(at: Shown): BriefInfo | null {
  const view = currentMap();
  return view?.project === at.project ? briefInfoOf(view.state.ready ?? [], at.number) : null;
}

// Writes the PR's full brief in the background, as the brief's own open does, but plays nothing when it lands: the panel fills in.
async function write(at: Shown) {
  at.asking = "call";
  draw();
  try {
    const got = await invoke("pr_brief", { project: at.project, number: at.number, full: true });
    // A brief came at once (one stored meanwhile): it is read.
    if (got && !("writing" in got)) void read();
  } catch (e) {
    failure("pr_brief")(e);
    at.asking = null;
    return draw();
  }
  if (at.asking === "call") at.asking = "draw";
}

// Reads the PR, its stored brief, its Ratify rows and its Map text review; only the latest read applies, and only while its panel shows.
async function read() {
  const at = shown;
  if (!at) return;
  const wanted = latest.begin();
  const { project, number } = at;
  try {
    const [panel, brief, rows, review] = await Promise.all([
      invoke("pr_panel", { project, number }),
      invoke("pr_brief_stored", { project, number }).catch((e: unknown) => {
        failure("pr_brief_stored")(e);
        return null;
      }),
      invoke("pr_ratify", { project, number }).catch((e: unknown): RatifyRow[] => {
        failure("pr_ratify")(e);
        return [];
      }),
      invoke("pr_map_review", { project, number }).catch((e: unknown): MapReview | null => {
        failure("pr_map_review")(e);
        return null;
      }),
    ]);
    if (!wanted() || shown !== at) return;
    at.got = { panel, brief, rows, review };
    at.problem = null;
  } catch (e) {
    if (!wanted() || shown !== at) return;
    at.problem = messageOf(e);
  }
  draw();
}

// What the brief plays now, when it plays this PR.
function playingOf(at: Shown): PrPlaying {
  const now = player.current();
  if (!now || now.project !== at.project || now.pr !== at.number) return null;
  return { chapter: now.chapter, since: now.story !== "" };
}

function draw() {
  const at = shown;
  if (!at || !isShown(at)) return;
  const view = currentMap();
  const nameOf = (id: string) => view?.doc.parts.find((part) => part.id === id)?.name ?? view?.doc.actors.find((actor) => actor.id === id)?.name ?? id;
  pressToggle(at.toggle, explanationsOn());
  const head = text("div", "", "pr-head");
  head.append(held(at.toggle));
  if (!at.got) {
    head.append(text("p", `Pull request #${at.number}`, "pr-eyebrow"), text("h2", at.problem ? `PR #${at.number} could not be read` : `Reading PR #${at.number}…`, "pr-title"));
    const nodes = [head, ...(at.problem ? [text("p", at.problem, "pr-quiet")] : [])];
    return patch(at.box, nodes);
  }
  const got = at.got;
  const sections = prPanelView({ ...got, playing: playingOf(at), nameOf, info: infoOf(at), briefs: briefsWritten(), asking: at.asking !== null });
  head.append(...headerNodes(sections));
  // Ratify alone plays the stored brief as it is, whatever its head: it writes nothing.
  const stored = got.brief;
  const ratify = stored ? () => void playStoredBrief(at.project, at.number, RATIFY_ALONE, stored) : null;
  patch(at.box, [head, ...whatsNewNodes(at, sections), chaptersNode(at, sections, got), mapNode(sections, ratify), ...decisionsNodes(sections, ratify), ...alsoNodes(at, sections, got.panel), filesNode(at, sections, got.panel), saidNode(at)]);
}

function headerNodes(sections: PrPanelView): HTMLElement[] {
  const { number, title, line, merged } = sections.header;
  const meta = text("p", "", "pr-meta");
  const where = text("span", line);
  where.translate = false;
  meta.append(where, text("span", merged ? "Merged" : "Open", "brief-tag"));
  return [text("p", `Pull request #${number}`, "pr-eyebrow"), text("h2", title || `PR #${number}`, "pr-title"), meta];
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
// A row that plays a chapter: its title and note, `aria-current` while it plays. Its key pins what it plays.
function playRow(key: string, title: string, note: string, playing: boolean, play: () => void, words: string, mark: string | null = null, read = false): HTMLElement {
  const item = text("li", "");
  const button = keyed(pressable(text("button", "", "quiet pr-row"), null, play), key);
  hint(button, words);
  if (playing) button.setAttribute("aria-current", "true");
  if (mark !== null) {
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
    list.append(playRow(`new-${entry.index}`, entry.title, note, entry.playing, () => void openBriefOf(at.project, at.number, entry.index, false), "Play what changed since you read, on the map"));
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
      void write(at);
      at.box.querySelector(".pr-chapters")?.querySelector<HTMLElement>(".pr-section-title")?.focus();
    };
    const again = keyed(pressable(text("button", "Try again", "primary pr-retry"), null, retry), `retry-${at.number}`);
    hint(again, "Write this PR's brief again");
    row.append(text("p", wait.line, "pr-line"), again);
    return explained(row, PR_PANEL.failed, explanationsOn());
  }
  return [keyed(text("p", wait.line, "pr-quiet"), `wait-${wait.kind}`)];
}

function chaptersNode(at: Shown, sections: PrPanelView, got: Got): HTMLElement {
  const box = section("chapters", "Chapters", PR_PANEL.chapters, sections.read ?? "");
  // Focusable by code alone, for Try again's press.
  box.querySelector(".pr-section-title")?.setAttribute("tabindex", "-1");
  box.append(...waitNodes(at, sections));
  const brief = got.brief;
  if (!brief || !sections.chapters.length) return box;
  // A chapter plays through the brief's own open; a stale brief plays as stored, so pressing it writes nothing.
  const play = (chapter: number) => (sections.stored ? playStoredBrief(at.project, at.number, chapter, brief) : openBriefOf(at.project, at.number, chapter, true));
  const list = listOf();
  for (const chapter of sections.chapters) {
    const note = chapter.lights ? `${chapter.steps} · lights ${chapter.lights}` : chapter.steps;
    list.append(playRow(`chapter-${chapter.index}`, chapter.title, note, chapter.playing, () => void play(chapter.index), "Play this chapter on the map", chapter.read ? "✓" : "○", chapter.read));
  }
  box.append(list);
  const next = sections.next;
  if (next) {
    const title = sections.chapters[next.chapter]?.title ?? "";
    const button = keyed(pressable(text("button", next.label, "primary pr-continue"), null, () => void play(next.chapter)), `continue-${next.chapter}`);
    button.setAttribute("aria-label", `${next.label}: ${title}`);
    hint(button, next.label === "Read again" ? "Play the brief again from its first chapter" : "Play the first chapter you haven't read");
    box.append(button);
  }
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
    if (decision.status) line.append(" ", text("span", decision.status, "brief-tag"));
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
      if (file.ignored) item.append(" ", text("span", "ignored", "brief-tag"));
      list.append(item);
    }
    box.append(head, list);
  }
  for (const line of lines) box.append(text("p", line, "pr-line"));
  return [box];
}

// See the code: the whole PR's diff in the drawer (its 80-file cap kept), from where it left the default branch, or, once merged, from
// its squash commit's parent.
function diffOf(at: Shown, panel: PrPanel): PrDiffArgs {
  const ask = { project: at.project, number: panel.number, head: panel.head, title: panel.title };
  return panel.merged ? { ...ask, base: `${panel.head}^` } : ask;
}

function filesNode(at: Shown, sections: PrPanelView, panel: PrPanel): HTMLElement {
  const box = section("files", "All files", PR_PANEL.files, sections.files.total);
  const head = box.querySelector(".pr-section-head");
  const button = keyed(pressable(text("button", "See the code", "quiet pr-code"), null), `code-${panel.head}`);
  hint(button, "Open every changed file's diff, beside the map");
  button.setAttribute("aria-label", "See the code: all files");
  button.addEventListener("click", () => {
    invoke("pr_diff", diffOf(at, panel))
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
// ratified something, so the PR is read again. Its state shows a write the panel asked for once the answer came, so the panel stops saying
// it asked.
onDraw(() => {
  if (shown?.asking === "draw") shown.asking = null;
  if (shown) {
    const played = playingOf(shown) !== null;
    if (shown.played && !played && isShown(shown)) void read();
    shown.played = played;
  }
  draw();
});
onExplanations(() => draw());

// The PR asked to open once its project's map is drawn, and the chapter to play then.
let pending: { project: string; number: number; chapter: number | undefined } | null = null;

/**
 * Opens PR `number` of `project` in the PR panel once the project's map is drawn, and plays `chapter` of its full brief when given (past
 * a "Since you read" story), the panel staying open beside it. The one open the ways into a PR call.
 */
export function openPrPanel(project: string, number: number, chapter?: number) {
  if (currentMap()?.project !== project) {
    pending = { project, number, chapter };
    return;
  }
  pending = null;
  showPanel({ kind: "pr", project, number });
  if (chapter !== undefined) void openBriefOf(project, number, chapter, true);
}
onDraw((view) => {
  if (!pending || pending.project !== view.project || view.scrub) return;
  const { project, number, chapter } = pending;
  openPrPanel(project, number, chapter);
});

/** The project shown changed: a PR panel of another project closes, so one project's PR is never read over another's map. */
export function followProject(project: string | null) {
  const now = panelShown();
  if (now?.kind === "pr" && now.project !== project) showPanel(null);
}
