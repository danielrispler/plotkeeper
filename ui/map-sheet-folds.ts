// A sheet's folds by family (spec #633, ticket #637; spec #1029): the part sheet's sections under its purpose (spec #1011) and the zone
// sheet's. Each is a `<details>` that opens on its own (no shared `name`: Laws and Talks to read side by side) with a short value beside
// its title. Which folds are open is kept in this browser's page store, one per family, as the sheet's width is; a browser that keeps
// nothing starts with the family's first-open keys and keeps them for as long as the page lives. `map-sheet.ts` and `map-zone-sheet.ts`
// fill each fold.

import { hint, pageStore, text } from "./dom.js";
import { explainLine, SHEET_FOLDS } from "./explanations.js";
import { type FoldKey, foldTitles } from "./map-model.js";

/**
 * A sheet's folds (spec #1029): the page store that keeps which are open, each fold's title and hover line, and the keys open when
 * nothing is kept. Two families never share open state.
 */
export type FoldFamily<K extends string> = { store: string; titles: Record<K, string>; hints: Record<K, string>; open: readonly K[] };
/** The part sheet's family: nothing open at first. */
export const partFolds: FoldFamily<FoldKey> = { store: "map-sheet-folds", titles: foldTitles, hints: SHEET_FOLDS, open: [] };

// Details is remembered across parts, independently of which rows are open.
const detailsStore = pageStore("map-sheet-details");
let detailsOpen: boolean | undefined;
export const partDetails = {
  get: () => detailsOpen ?? (detailsStore.get() === "true"),
  set(open: boolean) {
    detailsOpen = open;
    detailsStore.set(String(open));
  },
};

// What this page keeps, by family, when the browser keeps nothing.
const remembered = new Map<string, Set<string>>();
const keptOpen = (family: FoldFamily<string>): Set<string> => {
  const fallback = () => remembered.get(family.store) ?? new Set<string>(family.open);
  const found = pageStore(family.store).get();
  if (found === null) return fallback();
  try {
    const keys: unknown = JSON.parse(found);
    return new Set(Array.isArray(keys) ? keys.filter((key): key is string => typeof key === "string") : []);
  } catch {
    return fallback();
  }
};
function keep(family: FoldFamily<string>, key: string, open: boolean) {
  const now = new Set(keptOpen(family));
  if (open) now.add(key);
  else now.delete(key);
  remembered.set(family.store, now);
  pageStore(family.store).set(JSON.stringify([...now]));
}

/** A fold as drawn: the `<details>`, its summary (the heading) and the value beside its title, and its body. */
export type Fold = { node: HTMLDetailsElement; summary: HTMLElement; value: HTMLElement; body: HTMLElement };

/**
 * The fold `key` of `family`: its title and `glance` in the summary, then, inside, its explanation line while `explain` is on (the summary is
 * described by it) and `content`. Open as last left.
 */
export function fold<K extends string>(family: FoldFamily<K>, key: K, glance: string, explain: boolean, content: (HTMLElement | string)[]): Fold {
  const node = text("details", "", `sheet-fold sheet-fold-${key}`);
  node.dataset.fold = key;
  const summary = text("summary", "", "sheet-fold-summary");
  const value = text("span", glance, "sheet-fold-value");
  summary.append(text("span", family.titles[key], "sheet-fold-title"), value);
  // Its hover says what the fold holds, the words its explanation line shows.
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

/** Draws `node` open or not as `open` says, and tells `flipped` when Daniel opens or closes it. */
export function openAsKept(node: HTMLDetailsElement, open: boolean, flipped: (open: boolean) => void): void {
  let drawn = open;
  node.open = drawn;
  // Only Daniel's own opening and closing is kept: the toggle the drawn state fires is not.
  node.addEventListener("toggle", () => {
    if (node.open === drawn) return;
    drawn = node.open;
    flipped(node.open);
  });
}
