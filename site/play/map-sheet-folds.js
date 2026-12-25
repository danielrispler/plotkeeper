import { hint, pageStore, storedDisclosure, text } from "./dom.js";
import { explainLine, SHEET_FOLDS } from "./explanations.js";
import { foldTitles } from "./map-model.js";
export const partFolds = { store: "map-sheet-folds", titles: foldTitles, hints: SHEET_FOLDS, open: [] };
export const partDetails = storedDisclosure("map-sheet-details");
const remembered = new Map();
const keptOpen = (family) => {
    const fallback = () => remembered.get(family.store) ?? new Set(family.open);
    const found = pageStore(family.store).get();
    if (found === null)
        return fallback();
    try {
        const keys = JSON.parse(found);
        return new Set(Array.isArray(keys) ? keys.filter((key) => typeof key === "string") : []);
    }
    catch {
        return fallback();
    }
};
function keep(family, key, open) {
    const now = new Set(keptOpen(family));
    if (open)
        now.add(key);
    else
        now.delete(key);
    remembered.set(family.store, now);
    pageStore(family.store).set(JSON.stringify([...now]));
}
export function fold(family, key, glance, explain, content) {
    const node = text("details", "", `sheet-fold sheet-fold-${key}`);
    node.dataset.fold = key;
    const summary = text("summary", "", "sheet-fold-summary");
    const value = text("span", glance, "sheet-fold-value");
    summary.append(text("span", family.titles[key], "sheet-fold-title"), value);
    hint(summary, family.hints[key]);
    const body = text("div", "", "sheet-fold-body");
    if (explain) {
        const line = explainLine(family.hints[key]);
        summary.setAttribute("aria-describedby", line.id);
        body.append(line);
    }
    body.append(...content);
    node.append(summary, body);
    openAsKept(node, keptOpen(family).has(key), (open) => keep(family, key, open));
    return { node, summary, value, body };
}
export function openAsKept(node, open, flipped) {
    let drawn = open;
    node.open = drawn;
    node.addEventListener("toggle", () => {
        if (node.open === drawn)
            return;
        drawn = node.open;
        flipped(node.open);
    });
}
