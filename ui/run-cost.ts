// A run's cost on the page (spec #1056, "Where the figures show"): the server works the figures out (`server/src/run_cost.rs`), so the page
// only puts words round them and says in the hover where a figure comes from. A missing figure draws nothing, never a zero. A line is in
// the Tab order, so its hover opens on focus too (the hint's listener path, `dom.ts`), and its words are the line's description.

import { hint, text } from "./dom.js";
import type { Figure } from "./types.js";

/** Where a figure comes from: a share rests on a factor measured on `measured`; dollars are the run's API price as recorded. */
export const costHover = (figure: Figure): string =>
  figure.measured === null
    ? "The run's API price, as the claude CLI recorded it."
    : `API price of the run, turned into your plan's share by a factor measured on ${figure.measured}; Anthropic does not publish plan sizes.`;

/** One line with a figure after `lead` and its hover, in the time hint's style; null when the view carries no figure. */
function costLine(figure: Figure | null | undefined, lead: string, className = "", tag: "p" | "span" = "p"): HTMLElement | null {
  if (!figure) return null;
  const line = text(tag, `${lead} ${figure.text}`, `run-cost ${className}`.trim());
  line.setAttribute("tabindex", "0");
  return hint(line, costHover(figure));
}

/** What a button's run is estimated to cost: "Costs about 1–3% of the 5-hour window". */
export const estimateLine = (figure: Figure | null | undefined, className = "", tag: "p" | "span" = "p") => costLine(figure, "Costs", className, tag);

/** What a run took: "Took about 2% of the 5-hour window". */
export const spentLine = (figure: Figure | null | undefined, className = "", tag: "p" | "span" = "p") => costLine(figure, "Took", className, tag);

/** Only Build my map replaces the price of an unknown plan with the login it uses. */
export function buildUsage(figure: Figure | null | undefined, time: string, large = false) {
  const plan = figure?.measured ? "Uses your Claude subscription" : figure?.api ? `about ${figure.text}` : "Uses your Claude Code login";
  const warning = large && !figure?.api ? "Large build: may use a large share of your plan's limit" : null;
  const size = large && figure?.api ? " · Large build" : "";
  const share = figure?.measured ? `${figure.text}. ${costHover(figure)}` : null;
  return { line: `${plan}${size} · ${time}`, share, warning };
}
