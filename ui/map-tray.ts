// The Map view's "Ready for review" tray (spec danielrispler/plotkeeper#334, tickets #336 and #339): the PRs of the project that are open and
// not drafts, which the server finds on a turn's end, the page's focus and the view's opening (`server/src/prs.rs`). Each PR with a brief
// to read or open has one row; a row opens the PR's panel (`pr-panel.ts`, spec #957).

import { hint, pressable, text } from "./dom.js";
import { branchOf } from "./history.js";
import { studio } from "./state.js";
import { currentMap, mapShown, onDraw, registerLayer, showsNow, syncSide, type MapView } from "./map.js";
import { briefProblem } from "./map-brief.js";
import { openPrPanel } from "./pr-panel.js";
import { type Consent, saysWriting } from "./pr-panel-model.js";
import { introduce } from "./introduce.js";
import { watchSeen } from "./seen.js";
import { logStop } from "./stop-rules.js";
import type { ReadyPr } from "./types.js";
import { briefsWritten } from "./writers.js";

export type TrayRow = { number: number; title: string; note: string };

/**
 * The tray's rows (spec #957, ticket #960): one per PR, every one a button; none when nothing is ready, so the tray is not drawn. Left
 * out: a quiet PR (nothing it tracks changed), and a PR with no brief stored whose brief is being written ahead, which appears when the
 * brief lands. A write Daniel started (`asked`) keeps its row. In a project that is not "on" (`consent`, spec #1485) opening a row writes
 * nothing, so the note says what was explained, and no other write is said to run. Without `claude` (`briefs` false) no brief is written, so a PR with none
 * stored says briefs need Claude (spec #320). A stored brief says how far Daniel is: "N of M chapters read", "read", or "brief ready";
 * after a push, why it is what it is (`note`, #477 part B); a short brief, made by code for a PR that changes the map but fogs
 * nothing (#644), says "map changed" in place of "brief ready".
 */
export const trayRows = (ready: ReadyPr[], consent: Consent, briefs = true): TrayRow[] =>
  ready.flatMap((pr): TrayRow[] => {
    const title = pr.title || `PR #${pr.number}`;
    const brief = pr.brief;
    const row = (note: string): TrayRow[] => [{ number: pr.number, title, note: `#${pr.number} · ${note}` }];
    if (brief?.quiet) return [];
    if (!brief || brief.chapters.length === 0) {
      if (!briefs) return row("briefs need Claude");
      if (saysWriting(brief, consent)) return brief?.asked ? row("writing the brief…") : [];
      if (brief?.failed) return row("the brief could not be written; open it to try again");
      // With "on", opening the row writes the brief (the start writes only a few, newest first).
      return row(consent === "on" ? "the brief is written when you open it" : "not explained yet");
    }
    const total = brief.chapters.length;
    const read = brief.chapters_read?.length ?? 0;
    const progress = brief.read || read >= total ? "read" : read > 0 ? `${read} of ${total} chapters read` : brief.short ? "map changed" : "brief ready";
    const behind = consent === "on" ? "a newer push; rewritten when opened" : "explained at an older push";
    const state = saysWriting(brief, consent) ? "writing it again…" : brief.failed ? "it could not be rewritten; open it to try again" : brief.stale ? behind : (brief.note ?? progress);
    return row(state);
  });

// The rows are built again on every draw; the watchers of the old ones stop with them. An offered brief is told once per PR
// (`logStop`).
let watching: (() => void)[] = [];

const limit = 3;

function paint(view: MapView, expanded = false) {
  watching.forEach((stop) => stop());
  watching = [];
  const branches = new Set(studio.listed.filter((session) => session.project === view.project).map(branchOf));
  const local = (pr: ReadyPr) => Number(!!pr.branch && branches.has(pr.branch));
  // ReadyPr has no creation date. Higher PR numbers were opened later.
  const ready = showsNow(view) ? [...(view.state.ready ?? [])] : [];
  ready.sort((a, b) => local(b) - local(a) || b.number - a.number);
  const rows = trayRows(ready, view.state.pr_consent, briefsWritten());
  const { tray } = view.slots;
  const previous = tray.querySelector<HTMLElement>(".tray-list");
  const scroll = expanded ? previous?.scrollTop ?? 0 : 0;
  const focused = tray.contains(document.activeElement) ? document.activeElement as HTMLElement : null;
  tray.replaceChildren();
  if (!rows.length) return syncSide(view.slots);

  tray.append(text("h3", "Ready for review", "side-title"));
  if (rows.length > limit) {
    const toggle = pressable(text("button", expanded ? "Show fewer" : `Show all (${rows.length})`, "tray-toggle"), null);
    toggle.setAttribute("aria-expanded", String(expanded));
    hint(toggle, expanded ? "Show only the first three PRs" : "Show every PR ready for review");
    toggle.addEventListener("click", () => {
      paint(view, !expanded);
      tray.querySelector<HTMLButtonElement>(".tray-toggle")?.focus();
    });
    tray.append(toggle);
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
    item.append(text("span", row.title, "tray-title"), text("span", problem ?? row.note, "tray-note"));
    hint(item, "Open this PR's panel");
    item.addEventListener("click", () => openPrPanel(view.project, row.number));
    watching.push(watchSeen(item, { active: mapShown, onSeen: () => logStop("brief-offered", view.project, row.number) }));
    list.append(item);
  }
  tray.append(list);
  if (scroll) list.scrollTop = scroll;
  if (focused) {
    const selector = focused.dataset.pr ? `[data-pr="${focused.dataset.pr}"]` : ".tray-toggle";
    tray.querySelector<HTMLElement>(selector)?.focus({ preventScroll: true });
  }
  syncSide(view.slots);
}

/** Hooks the tray into the map's draws. */
export function startMapTray() {
  const toggle = () => currentMap()?.slots.tray.querySelector<HTMLButtonElement>(".tray-toggle");
  const open = () => toggle()?.getAttribute("aria-expanded") === "true";
  onDraw((view) => paint(view, open()));
  registerLayer("tray", {
    open,
    close: () => toggle()?.click(),
    holdsFocus: () => currentMap()?.slots.tray.contains(document.activeElement) ?? false,
  });
}
