// The part sheet's folds (spec #633, ticket #637): the sections under the part's purpose, and a zone's purpose clamped to two lines
// with More/Less (a part's shows whole, spec #1011). The sections are each a `<details>` that opens on its own (no shared `name`: Laws
// and Talks to read side by side) with a short value beside its title. Which folds are open is kept in this browser's page store, as the sheet's width is;
// a browser that keeps nothing starts with the family's first-open keys and keeps them for as long as the page lives. `map-sheet.ts` fills each fold.

import { hint, pageStore, pressable, prose, text } from "./dom.js";
import { explainLine, SHEET_FOLDS } from "./explanations.js";
import { type FoldKey, foldTitles } from "./map-model.js";

/**
 * A sheet's folds (spec #1029): the page store that keeps which are open, each fold's title and hover line, and the keys open when
 * nothing is kept. Two families never share open state.
 */
export type FoldFamily<K extends string> = { store: string; titles: Record<K, string>; hints: Record<K, string>; open: readonly K[] };
/** The part sheet's family: nothing open at first. */
export const partFolds: FoldFamily<FoldKey> = { store: "map-sheet-folds", titles: foldTitles, hints: SHEET_FOLDS, open: [] };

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
  let drawn = keptOpen(family).has(key);
  node.open = drawn;
  // Only Daniel's own opening and closing is kept: the toggle the drawn state fires is not.
  node.addEventListener("toggle", () => {
    if (node.open === drawn) return;
    drawn = node.open;
    keep(family, key, node.open);
  });
  return { node, summary, value, body };
}

/**
 * The purpose, clamped to two lines while `open` is false, and its More or Less, which flips it in place (so the button keeps the focus)
 * and tells `flipped`, so the sheet's next draw keeps it. The More hides while the purpose fits its two lines (`fitPurpose`, once the
 * sheet is in the page).
 */
export function purposeNodes(purpose: string, open: boolean, flipped: (open: boolean) => void): HTMLElement[] {
  const words = prose("p", purpose);
  words.className = "sheet-purpose";
  words.id = "sheet-purpose";
  const more = pressable(text("button", "", "btn quiet sheet-more"), null);
  more.setAttribute("aria-controls", words.id);
  const show = (whole: boolean) => {
    words.className = whole ? "sheet-purpose" : "sheet-purpose clamped";
    more.textContent = whole ? "Less" : "More";
    more.setAttribute("aria-expanded", String(whole));
    hint(more, whole ? "Show the purpose in two lines" : "Show the whole purpose");
  };
  show(open);
  more.addEventListener("click", () => {
    open = !open;
    show(open);
    flipped(open);
  });
  return [words, more];
}

/** Hides the purpose's More while its two lines hold it all; drawn again at every draw and resize of the sheet. */
export function fitPurpose(slot: HTMLElement) {
  const words = slot.querySelector<HTMLElement>(".sheet-purpose.clamped");
  const more = slot.querySelector<HTMLElement>(".sheet-more");
  if (words && more) more.hidden = words.scrollHeight <= words.clientHeight;
}
