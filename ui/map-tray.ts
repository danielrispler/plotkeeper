// The Map view's "Ready for review" tray (spec danielrispler/plotkeeper#334, tickets #336 and #339): the PRs of the project that are open and
// not drafts, which the server finds on a turn's end, the page's focus and the view's opening (`server/src/prs.rs`). Each PR with a brief
// to read or open has one row; a row opens its brief on the map (`map-brief.ts`), its first chapter.

import { hint, pressable, text } from "./dom.js";
import { mapShown, onDraw, syncSide, type MapView } from "./map.js";
import { briefProblem } from "./map-brief.js";
import { openPrPanel } from "./pr-panel.js";
import { watchSeen } from "./seen.js";
import { logStop } from "./stop-rules.js";
import type { ReadyPr } from "./types.js";
import { briefsWritten } from "./writers.js";

/** `full`: false when the row opens the head's "Since you read" story first (#497); a press then opens that story's first chapter. */
export type TrayRow = { number: number; title: string; note: string; full?: boolean };

/**
 * The tray's rows (spec #957, ticket #960): one per PR, every one a button; none when nothing is ready, so the tray is not drawn. Left
 * out: a quiet PR (nothing it tracks changed), and a PR with no brief stored whose brief is being written ahead, which appears when the
 * brief lands. A write Daniel started (`asked`) keeps its row. Without `claude` (`briefs` false) no brief is written, so a PR with none
 * stored says briefs need Claude (spec #320). A stored brief says how far Daniel is: "N of M chapters read", "read", or "brief ready";
 * after a push, why it is what it is (`note`, #477 part B); a short brief, made by code for a PR that changes the map but fogs
 * nothing (#644), says "map changed" in place of "brief ready".
 */
export const trayRows = (ready: ReadyPr[], briefs = true): TrayRow[] =>
  ready.flatMap((pr): TrayRow[] => {
    const title = pr.title || `PR #${pr.number}`;
    const brief = pr.brief;
    const row = (note: string, full?: boolean): TrayRow[] => [{ number: pr.number, title, note: `#${pr.number} · ${note}`, ...(full === undefined ? {} : { full }) }];
    if (brief?.quiet) return [];
    if (!brief || brief.chapters.length === 0) {
      if (!briefs) return row("briefs need Claude");
      if (brief?.writing) return brief.asked ? row("writing the brief…") : [];
      if (brief?.failed) return row("the brief could not be written; open it to try again");
      // Opening the row writes the brief (the start writes only a few, newest first).
      return row("the brief is written when you open it");
    }
    const total = brief.chapters.length;
    const read = brief.chapters_read?.length ?? 0;
    const progress = brief.read || read >= total ? "read" : read > 0 ? `${read} of ${total} chapters read` : brief.short ? "map changed" : "brief ready";
    const state = brief.writing ? "writing it again…" : brief.failed ? "it could not be rewritten; open it to try again" : brief.stale ? "a newer push; rewritten when opened" : (brief.note ?? progress);
    return row(state, brief.since ? false : undefined);
  });

// The rows are built again on every draw; the watchers of the old ones stop with them. An offered brief is told once per PR
// (`logStop`).
let watching: (() => void)[] = [];

function paint(view: MapView) {
  watching.forEach((stop) => stop());
  watching = [];
  const rows = view.scrub ? [] : trayRows(view.state.ready ?? [], briefsWritten());
  view.slots.tray.replaceChildren(
    ...(rows.length
      ? [
          text("h3", "Ready for review", "side-title"),
          ...rows.map((row) => {
            const item = pressable(text("button", "", "tray-row row"), null);
            item.dataset.pr = String(row.number);
            const pr = (view.state.ready ?? []).find((each) => each.number === row.number);
            const problem = pr ? briefProblem(pr) : null;
            item.append(text("span", row.title, "tray-title"), text("span", problem ?? row.note, "tray-note"));
            hint(item, "Open this PR's panel");
            item.addEventListener("click", () => openPrPanel(view.project, row.number));
            watching.push(watchSeen(item, { active: mapShown, onSeen: () => logStop("brief-offered", view.project, row.number) }));
            return item;
          }),
        ]
      : []),
  );
  syncSide(view.slots);
}

/** Hooks the tray into the map's draws. */
export const startMapTray = () => onDraw(paint);
