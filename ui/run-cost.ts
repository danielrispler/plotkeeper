// A run's cost on the page (spec #1056, "Where the figures show"): the server works the figures out (`server/src/run_cost.rs`), so the page
// only puts words round them and says in the hover where a figure comes from. A missing figure draws nothing, never a zero;
// only Update map says there is no estimate yet.

import { hint, keyed, text } from "./dom.js";
import type { Figure, MapUpdateScope } from "./types.js";
import { claudeFound } from "./writers.js";

/** Where a figure comes from: a share rests on a factor measured on `measured`; dollars are the run's API price as recorded. */
export const costHover = (figure: Figure): string =>
  figure.measured === null
    ? "The run's API price, as the claude CLI recorded it."
    : `API price of the run, turned into your plan's share by a factor measured on ${figure.measured}; Anthropic does not publish plan sizes.`;

const lineOf = (words: string, className: string, tag: "p" | "span") => text(tag, words, `run-cost ${className}`.trim());

// `line` with its hover, in the Tab order so the hover opens on focus too.
function explained(line: HTMLElement, hover: string): HTMLElement {
  line.setAttribute("tabindex", "0");
  return hint(line, hover);
}

/**
 * A usage line with its hover, if it has one. The plan can be found between two draws, and `patch` keeps a node without the new one's
 * listeners, so a line with a hover has a key of its own and replaces one drawn without.
 */
export function withHover(line: HTMLElement, hover: string | null): HTMLElement {
  if (hover === null) return line;
  explained(line, hover);
  return keyed(line, `${line.dataset.key ?? "usage"} hover`);
}

const SUBSCRIPTION = "Uses your Claude subscription";
/** A run of more parts than this is called large. */
export const LARGE_ABOVE = 15;

// What a run uses, said before the click (#1272): a subscriber's share is in the hover alone, and an unknown plan gets no dollars.
function usageOf(figure: Figure | null | undefined, program = "Claude Code"): { words: string; hover: string | null } {
  if (figure?.measured) return { words: SUBSCRIPTION, hover: `${figure.text}. ${costHover(figure)}` };
  if (figure?.api) return { words: `about ${figure.text}`, hover: costHover(figure) };
  return { words: `Uses your ${program} login`, hover: null };
}

/** What a button's run uses: "Uses your Claude subscription"; null when the view carries no estimate, or without Claude Code, which every run uses. */
export function estimateLine(figure: Figure | null | undefined, className = "", tag: "p" | "span" = "p"): HTMLElement | null {
  if (!figure || !claudeFound()) return null;
  const { words, hover } = usageOf(figure);
  return withHover(lineOf(words, className, tag), hover);
}

/** What a run took: "Took about 2% of the 5-hour window"; null when the view carries no figure. */
export const spentLine = (figure: Figure | null | undefined, className = "", tag: "p" | "span" = "p"): HTMLElement | null =>
  figure ? explained(lineOf(`Took ${figure.text}`, className, tag), costHover(figure)) : null;

// A large run's words: beside an API key's price, or a sentence of its own.
const largeOf = (what: "map" | "update", large: boolean, api: boolean) => ({
  size: large && api ? ` · Large ${what}` : "",
  warning: large && !api ? `Large ${what}: may use a large share of your plan's limit` : null,
});

/** Explain my map's, a PR explanation's and a past story's line, with their time. `program`: whose login it uses when there is no figure. */
export function buildUsage(figure: Figure | null | undefined, time: string, large = false, program?: string) {
  const { words, hover } = usageOf(figure, program);
  const { size, warning } = largeOf("map", large, Boolean(figure?.api));
  return { line: `${words}${size} · ${time}`, share: figure?.measured ? hover : null, warning };
}

/** Update map's usage. Before its first recorded run there is no estimate, so the plan alone picks the words; none without Claude Code. */
export function updateUsage({ estimate, plan, parts }: Pick<MapUpdateScope, "estimate" | "plan" | "parts">) {
  if (!claudeFound()) return { words: "", hover: null, warning: null };
  const api = plan === "api";
  const { size, warning } = largeOf("update", parts.length > LARGE_ABOVE, api);
  const { words, hover } =
    estimate || plan === "unknown" ? usageOf(estimate)
    : api ? { words: "No cost estimate yet", hover: null }
    : { words: SUBSCRIPTION, hover: "No estimate yet: no Update map run is recorded." };
  return { words: words + size, hover, warning };
}
