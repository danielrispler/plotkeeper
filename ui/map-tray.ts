// The Map view's "Ready for review" tray (spec danielrispler/plotkeeper#334, tickets #336 and #339): the PRs of the project that are open and
// not drafts, which the server finds on a turn's end, the page's focus and the view's opening (`server/src/prs.rs`). Each PR with a brief
// to read or open has one row; a row opens the PR's panel (`pr-panel.ts`, spec #957). A map with no story yet also offers one merged PR to
// try there (spec #1485), alone or as one line under the open PRs.

import { briefWriters, onBriefWriters } from "./brief-writer.js";
import { canWrite, needsShort } from "./brief-writer-model.js";
import { cut, failure, hint, invoke, keyed, pageStore, pressable, text } from "./dom.js";
import { branchOf } from "./history.js";
import { studio } from "./state.js";
import { currentMap, mapShown, onDraw, onMapLanded, registerLayer, showsNow, syncSide, type MapView } from "./map.js";
import { briefProblem, setRowNote } from "./map-brief.js";
import { counted } from "./map-model.js";
import { openPrPanel } from "./pr-panel.js";
import { type Consent, saysWriting } from "./pr-panel-model.js";
import { introduce } from "./introduce.js";
import { watchSeen } from "./seen.js";
import { logStop } from "./stop-rules.js";
import type { BriefWriters, PrToTry, ReadyPr } from "./types.js";
import { NOT_SENT } from "./words.js";

export type TrayRow = { number: number; title: string; note: string };

/**
 * The tray's rows (spec #957, ticket #960): one per PR, every one a button; none when nothing is ready, so the tray is not drawn. Left
 * out: a quiet PR (nothing it tracks changed) with no older brief to read, and a PR with no brief stored whose brief is being written ahead, which appears when the
 * brief lands. A write Daniel started (`asked`) keeps its row. In a project that is not "on" (`consent`, spec #1485) opening a row writes
 * nothing, so the note says what was explained, and no other write is said to run. When the chosen writer is missing (`who`) no brief is written, so a PR with none
 * stored says what briefs need (spec #320, #1774). A stored brief says how far Daniel is: "N of M chapters read", "read", or "brief ready";
 * after a push, why it is what it is (`note`, #477 part B); a short brief, made by code for a PR that changes the map but fogs
 * nothing (#644), says "map changed" in place of "brief ready".
 */
const notSent = `${NOT_SENT} Open it to try again`;
export const trayRows = (ready: ReadyPr[], consent: Consent, who: BriefWriters | null = null): TrayRow[] =>
  ready.flatMap((pr): TrayRow[] => {
    const title = pr.title || `PR #${pr.number}`;
    const brief = pr.brief;
    const row = (note: string): TrayRow[] => [{ number: pr.number, title, note: `#${pr.number} · ${note}` }];
    if (brief?.quiet) return brief.chapters.length ? row("nothing to explain at the newest push") : [];
    if (!brief || brief.chapters.length === 0) {
      if (!canWrite(who)) return row(needsShort(who));
      if (saysWriting(brief, consent)) return brief?.asked ? row("writing the brief…") : [];
      if (brief?.failed) return row(brief.not_sent ? notSent : "the brief could not be written; open it to try again");
      // With "on", opening the row writes the brief (the start writes only a few, newest first).
      return row(consent === "on" ? "the brief is written when you open it" : "not explained yet");
    }
    const total = brief.chapters.length;
    const read = brief.chapters_read?.length ?? 0;
    const progress = brief.read || read >= total ? "read" : read > 0 ? `${read} of ${total} chapters read` : brief.short ? "map changed" : "brief ready";
    const behind = consent === "on" ? "a newer push; rewritten when opened" : "explained at an older push";
    const state = saysWriting(brief, consent) ? "writing it again…" : brief.failed ? (brief.not_sent ? notSent : "it could not be rewritten; open it to try again") : brief.stale ? behind : (brief.note ?? progress);
    return row(state);
  });

// The merged PR offered (`pr_to_try`), asked for once per project, head and map text. A question that changed meanwhile drops its answer;
// `again` asks once more when the server told of a change while an answer was on its way.
type Asked = { project: string; key: string; offer: PrToTry | null; pending: boolean; again: boolean };
let asked: Asked | null = null;

// A dismissal holds for good in this browser, and for this page when the browser keeps nothing.
const dismissed = new Set<string>();
const dismissal = (project: string) => pageStore(`pr-to-try-dismissed:${project}`);
const isDismissed = (project: string) => dismissed.has(project) || dismissal(project).get() !== null;

function askOnce({ project, state }: MapView) {
  const key = JSON.stringify([project, state.history]);
  if (asked?.key === key || isDismissed(project)) return;
  asked = { project, key, offer: asked?.project === project ? asked.offer : null, pending: false, again: false };
  void ask(asked);
}

async function ask(mine: Asked) {
  mine.again = mine.pending;
  if (mine.pending) return;
  mine.pending = true;
  let offer: PrToTry | null;
  do {
    mine.again = false;
    offer = await invoke("pr_to_try", { project: mine.project }).catch((e: unknown) => {
      failure("pr_to_try")(e);
      return mine.offer;
    });
  } while (mine.again && asked === mine);
  mine.pending = false;
  // The same answer again draws nothing, so an open hint stays.
  if (JSON.stringify(offer) === JSON.stringify(mine.offer)) return;
  mine.offer = offer;
  const view = currentMap();
  if (view) paint(view, isOpen());
}

const offerKey = "pr-to-try";

// The offer's row under its own heading, or its one line under the open PRs (`under`), each with its ×.
function offerNodes(view: MapView, { number, title, landed, parts }: PrToTry, under: boolean): HTMLElement[] {
  const button = keyed(pressable(text("button", "", under ? "tray-merged small link" : "tray-row row"), null, () => openPrPanel(view.project, number, undefined, landed)), offerKey);
  if (under) {
    button.append(cut(text("span", `Or merged: #${number} ${title}`)));
    hint(button, `Open #${number}: ${title}`);
  } else {
    button.append(text("span", title, "tray-title"), text("span", "", "tray-note"));
    setRowNote(button, number, `#${number} · merged · changed ${counted(parts, "part", "parts")}`);
  }
  const dismiss = keyed(pressable(text("button", "×", "quiet small"), null, () => {
    dismissed.add(view.project);
    dismissal(view.project).set("1");
    paint(view, isOpen());
    focusPastOffer(view);
  }), `${offerKey}-dismiss`);
  dismiss.setAttribute("aria-label", "Dismiss the merged PR");
  hint(dismiss, "Offer no merged PR in this project again");
  const box = text("div", "", "tray-offer");
  box.append(button, dismiss);
  return under ? [box] : [text("h3", "Try it on a PR you may know", "side-title"), box];
}

// The focus of an offer that went: the last open PR's row, else the map.
const focusPastOffer = ({ slots }: MapView) => ([...slots.tray.querySelectorAll<HTMLElement>(".tray-row")].at(-1) ?? slots.canvas).focus({ preventScroll: true });

// The rows are built again on every draw; the watchers of the old ones stop with them. An offered brief is told once per PR
// (`logStop`).
let watching: (() => void)[] = [];

const limit = 2;

function paint(view: MapView, expanded = false) {
  watching.forEach((stop) => stop());
  watching = [];
  const branches = new Set(studio.listed.filter((session) => session.project === view.project).map(branchOf));
  const local = (pr: ReadyPr) => Number(!!pr.branch && branches.has(pr.branch));
  // ReadyPr has no creation date. Higher PR numbers were opened later.
  const ready = showsNow(view) ? [...(view.state.ready ?? [])] : [];
  ready.sort((a, b) => local(b) - local(a) || b.number - a.number);
  const rows = trayRows(ready, view.state.pr_consent, briefWriters());
  const offer = showsNow(view) && asked?.project === view.project && !isDismissed(view.project) ? asked.offer : null;
  const { tray } = view.slots;
  const previous = tray.querySelector<HTMLElement>(".tray-list");
  const scroll = expanded ? previous?.scrollTop ?? 0 : 0;
  const focused = tray.contains(document.activeElement) ? document.activeElement as HTMLElement : null;
  tray.replaceChildren();
  if (rows.length) tray.append(...rowNodes(view, ready, rows, expanded));
  if (offer) tray.append(...offerNodes(view, offer, rows.length > 0));
  const list = tray.querySelector<HTMLElement>(".tray-list");
  if (list && scroll) list.scrollTop = scroll;
  if (focused) {
    const { pr, key } = focused.dataset;
    const same = tray.querySelector<HTMLElement>(pr ? `[data-pr="${pr}"]` : key ? `[data-key="${key}"]` : ".tray-toggle");
    if (same) same.focus({ preventScroll: true });
    else if (key) focusPastOffer(view);
  }
  syncSide(view.slots);
}

// The open PRs: the heading with Show all beside it past the limit, and the rows.
function rowNodes(view: MapView, ready: ReadyPr[], rows: TrayRow[], expanded: boolean): HTMLElement[] {
  const head = text("div", "", "tray-head");
  head.append(text("h3", "Ready for review", "side-title"));
  if (rows.length > limit) {
    const toggle = pressable(text("button", expanded ? "Show fewer" : `Show all (${rows.length})`, "tray-toggle"), null);
    toggle.setAttribute("aria-expanded", String(expanded));
    hint(toggle, expanded ? "Show only the first two PRs" : "Show every PR ready for review");
    toggle.addEventListener("click", () => {
      paint(view, !expanded);
      view.slots.tray.querySelector<HTMLButtonElement>(".tray-toggle")?.focus();
    });
    head.append(toggle);
  }

  const list = text("div", "", "tray-list");
  const byNumber = new Map(ready.map((pr) => [pr.number, pr]));
  for (const row of expanded ? rows : rows.slice(0, limit)) {
    const item = pressable(text("button", "", "tray-row row"), null);
    item.dataset.pr = String(row.number);
    const pr = byNumber.get(row.number);
    const brief = pr?.brief;
    if (brief?.chapters.length && !brief.stale && !brief.writing && !brief.failed && !brief.read && !brief.chapters_read?.length) introduce("story");
    const problem = pr ? briefProblem(pr) : null;
    item.append(text("span", row.title, "tray-title"), text("span", "", "tray-note"));
    setRowNote(item, row.number, problem ?? row.note);
    item.addEventListener("click", () => openPrPanel(view.project, row.number));
    watching.push(watchSeen(item, { active: mapShown, onSeen: () => logStop("brief-offered", view.project, row.number) }));
    list.append(item);
  }
  return [head, list];
}

const toggleNow = () => currentMap()?.slots.tray.querySelector<HTMLButtonElement>(".tray-toggle");
const isOpen = () => toggleNow()?.getAttribute("aria-expanded") === "true";

/** Hooks the tray into the map's draws. */
export function startMapTray() {
  // A row names the program its brief needs.
  onBriefWriters(() => {
    const view = currentMap();
    if (view) paint(view, isOpen());
  });
  onDraw((view) => {
    paint(view, isOpen());
    if (showsNow(view)) askOnce(view);
  });
  onMapLanded((project) => {
    if (asked?.project === project && (asked.offer || asked.pending) && !isDismissed(project)) void ask(asked);
  });
  registerLayer("tray", {
    open: isOpen,
    close: () => toggleNow()?.click(),
    holdsFocus: () => currentMap()?.slots.tray.contains(document.activeElement) ?? false,
  });
}
