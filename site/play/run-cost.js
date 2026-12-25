import { hint, keyed, text } from "./dom.js";
export const costHover = (figure) => figure.measured === null
    ? "The run's API price, as the claude CLI recorded it."
    : `API price of the run, turned into your plan's share by a factor measured on ${figure.measured}; Anthropic does not publish plan sizes.`;
const lineOf = (words, className, tag) => text(tag, words, `run-cost ${className}`.trim());
function explained(line, hover) {
    line.setAttribute("tabindex", "0");
    return hint(line, hover);
}
export function withHover(line, hover) {
    if (hover === null)
        return line;
    explained(line, hover);
    return keyed(line, `${line.dataset.key ?? "usage"} hover`);
}
const SUBSCRIPTION = "Uses your Claude subscription";
export const LARGE_ABOVE = 15;
function usageOf(figure) {
    if (figure?.measured)
        return { words: SUBSCRIPTION, hover: `${figure.text}. ${costHover(figure)}` };
    if (figure?.api)
        return { words: `about ${figure.text}`, hover: costHover(figure) };
    return { words: "Uses your Claude Code login", hover: null };
}
export function estimateLine(figure, className = "", tag = "p") {
    if (!figure)
        return null;
    const { words, hover } = usageOf(figure);
    return withHover(lineOf(words, className, tag), hover);
}
export const spentLine = (figure, className = "", tag = "p") => figure ? explained(lineOf(`Took ${figure.text}`, className, tag), costHover(figure)) : null;
const largeOf = (what, large, api) => ({
    size: large && api ? ` · Large ${what}` : "",
    warning: large && !api ? `Large ${what}: may use a large share of your plan's limit` : null,
});
export function buildUsage(figure, time, large = false) {
    const { words, hover } = usageOf(figure);
    const { size, warning } = largeOf("map", large, Boolean(figure?.api));
    return { line: `${words}${size} · ${time}`, share: figure?.measured ? hover : null, warning };
}
export function updateUsage({ estimate, plan, parts }) {
    const api = plan === "api";
    const { size, warning } = largeOf("update", parts.length > LARGE_ABOVE, api);
    const { words, hover } = estimate || plan === "unknown" ? usageOf(estimate)
        : api ? { words: "No cost estimate yet", hover: null }
            : { words: SUBSCRIPTION, hover: "No estimate yet: no Update map run is recorded." };
    return { words: words + size, hover, warning };
}
