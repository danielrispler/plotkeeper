// The page's frame (spec #380, ticket #386): Treatment C's top bar, the map filling the rest, and the session list at the right. Below
// 1007 px the list gives way to its strip (`narrowBelow`, the width under which the map keeps one overlay open). Focus mode
// (danielrispler/Falinks#573) folds the list, and the map takes the window. Toggle list in a wide window folds the full list to its
// strip, which then opens over the map as at narrow widths (spec #658); like focus mode, the choice is not saved. The widths are
// style.css's too.

import { narrowBelow } from "./map-model.js";

export type LayoutMode = "full" | "strip" | "focus";
// The list as shown: its width in px (0 when folded).
export type Layout = { mode: LayoutMode; list: number };

const list = 252;
const strip = 56;

export function arrange(window: number, { focus = false, folded = false } = {}): Layout {
  if (focus) return { mode: "focus", list: 0 };
  return window >= narrowBelow && !folded ? { mode: "full", list } : { mode: "strip", list: strip };
}

// Whether the session list is drawn over the map, which is when Esc closes it first: its overlay class is on the body and the layout is
// not the full one, the stylesheet's own condition for fixing the full list over the map. In the full layout the list is a column.
export function listOverlaid(classes: Iterable<string>, mode: LayoutMode): boolean {
  return mode !== "full" && [...classes].some((name) => name === "list-open" || name === "list-peek");
}
