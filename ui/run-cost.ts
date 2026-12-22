// A run's cost on the page (spec #1056, "Where the figures show"): the server works the figures out (`server/src/run_cost.rs`), so the page
// only puts words round them and says in the hover where a figure comes from. A missing figure draws nothing, never a zero.

import { hint, text } from "./dom.js";
import type { Figure, MapUpdateScope } from "./types.js";

/** Where a figure comes from: a share rests on a factor measured on `measured`; dollars are the run's API price as recorded. */
export const costHover = (figure: Figure): string =>
  figure.measured === null
    ? "The run's API price, as the claude CLI recorded it."
    : `API price of the run, turned into your plan's share by a factor measured on ${figure.measured}; Anthropic does not publish plan sizes.`;

// One usage or cost line, in the time hint's style. One with a hover is in the Tab order, so the hover opens on focus too.
function lineOf(words: string, hover: string | null, className: string, tag: "p" | "span"): HTMLElement {
  const line = text(tag, words, `run-cost ${className}`.trim());
  if (hover === null) return line;
  line.setAttribute("tabindex", "0");
  return hint(line, hover);
}

const SUBSCRIPTION = "Uses your Claude subscription";
/** A run of more parts than this is called large. */
export const LARGE_ABOVE = 15;

// What a run uses, said before the click (#1272): a subscriber's share is in the hover alone, and an unknown plan gets no dollars.
function usageOf(figure: Figure | null | undefined): { words: string; hover: string | null } {
  if (figure?.measured) return { words: SUBSCRIPTION, hover: `${figure.text}. ${costHover(figure)}` };
  if (figure?.api) return { words: `about ${figure.text}`, hover: costHover(figure) };
  return { words: "Uses your Claude Code login", hover: null };
}

/** What a button's run uses: "Uses your Claude subscription"; null when the view carries no estimate. */
export function estimateLine(figure: Figure | null | undefined, className = "", tag: "p" | "span" = "p"): HTMLElement | null {
  if (!figure) return null;
  const { words, hover } = usageOf(figure);
  return lineOf(words, hover, className, tag);
}

/** What a run took: "Took about 2% of the 5-hour window"; null when the view carries no figure. */
export const spentLine = (figure: Figure | null | undefined, className = "", tag: "p" | "span" = "p"): HTMLElement | null =>
  figure ? lineOf(`Took ${figure.text}`, costHover(figure), className, tag) : null;

// A large run's words: beside an API key's price, or a sentence of its own.
const largeOf = (what: "build" | "update", large: boolean, api: boolean) => ({
  size: large && api ? ` · Large ${what}` : "",
  warning: large && !api ? `Large ${what}: may use a large share of your plan's limit` : null,
});

/** Build my map's and a past story's line, with their time. */
export function buildUsage(figure: Figure | null | undefined, time: string, large = false) {
  const { words, hover } = usageOf(figure);
  const { size, warning } = largeOf("build", large, Boolean(figure?.api));
  return { line: `${words}${size} · ${time}`, share: figure?.measured ? hover : null, warning };
}

/** Update map's usage. Before its first recorded run there is no estimate, so the plan alone picks the words. */
export function updateUsage({ estimate, plan, parts }: Pick<MapUpdateScope, "estimate" | "plan" | "parts">) {
  const api = plan === "api";
  const { size, warning } = largeOf("update", parts.length > LARGE_ABOVE, api);
  const { words, hover } =
    estimate || plan === "unknown" ? usageOf(estimate)
    : api ? { words: "No cost estimate yet", hover: null }
    : { words: SUBSCRIPTION, hover: "No estimate yet: no Update map run is recorded." };
  return { words: words + size, hover, warning };
}
