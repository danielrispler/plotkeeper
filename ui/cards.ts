// The Brief's slots that Context mode's fold holds (spec #967, ticket #977): its open lines and "Design so far". The Goal shows above the
// fold, and the decisions are Context mode's own list (`context.ts`). Cards are retired as a turn's or a worker's explanation
// (danielrispler/plotkeeper#348); the PR brief is. The server's session payload is taken in by `showCards` (`story.ts`).

import { glyphOnly, hint, keyed, pressable, prose, text } from "./dom.js";
import type { SessionCards } from "./types.js";

/** The fold's Brief slots in order (danielrispler/plotkeeper#122): Open, then Design so far, each only when it has a line. */
export type BriefSlot = { title: string; lines: string[]; cites?: string[] };
export function briefSlots(cards: SessionCards): BriefSlot[] {
  const slots: BriefSlot[] = [];
  if (cards.open.length) slots.push({ title: "Open", lines: cards.open.map((item) => item.text) });
  if (cards.design.length) slots.push({ title: "Design so far", lines: cards.design.map((line) => line.text), cites: cards.design.map((line) => line.cite) });
  return slots;
}

// A design line's citation: a button that opens the turn it came from in the rail (an older line may cite a card, which opens its turn),
// keyed by what it opens, so a draw that keeps it keeps it opening that.
function citation(id: string, open: (id: string) => void): HTMLElement {
  const button = keyed(pressable(text("button", "", "cite"), null, () => open(id)), `cite ${id}`);
  // Named first: `hint()` reads the name to tell a hint that repeats it from one that adds to it.
  button.setAttribute("aria-label", "Open the turn it came from");
  hint(button, "Open the turn it came from");
  button.append(glyphOnly("↗"));
  return button;
}

function slotTitle(title: string): HTMLElement {
  const node = prose("p", title);
  node.className = "slot-title";
  return node;
}

/** The fold's Brief slots: each with its title and one paragraph per line. A citation opens its turn with `open`. */
export const briefNodes = (cards: SessionCards, open: (id: string) => void): HTMLElement[] =>
  briefSlots(cards).flatMap(({ title, lines, cites }) => [
    slotTitle(title),
    ...lines.map((line, i) => {
      const node = prose("p", line);
      const cite = cites?.[i];
      if (cite) node.append(" ", citation(cite, open));
      return node;
    }),
  ]);
