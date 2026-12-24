// Where the keyboard's focus goes as the Map view's overlays open and close (spec #1035, "Overlays and Esc"). An overlay opened from the
// keyboard takes the focus, so Daniel never Tabs past every later part to reach it; one opened with the pointer leaves the focus where it
// is, so rings do not jump under the pointer. Closing gives the focus back to what opened it when the focus was inside the overlay or
// lost, so the next Tab carries on from where he was. The part and zone sheets, the drawer, the left panel, a PR brief, the pre-flight,
// the micro-world and the patch review call `overlayFocus` at each paint; the list of a part's agents does the same on its own
// (`map-agents.ts`). Esc prefers the layer holding the focus (`escapeMap`), which only works because opening takes it.

// Whether Daniel is on the keyboard: the last press was a key's (a shortcut, or Enter or Space on a button) rather than the pointer's. Esc
// itself does not count, so an Esc after a click still reads the click; nor does a key the page made up, which no one pressed.
let byKeyboard = false;
globalThis.document?.addEventListener?.("keydown", (event) => {
  if (event.isTrusted && event.key !== "Escape") byKeyboard = true;
}, true);
globalThis.document?.addEventListener?.("pointerdown", () => {
  byKeyboard = false;
}, true);

// Each overlay's subject (what it shows, null while closed) and what opened it. A map redraw replaces the parts' buttons, so an opener on
// a part or a zone is found again by its owner's id; an agent's avatar that is gone (`map-crew.ts` keeps the others) gives way to its part's.
type Opener = { node: HTMLElement; ownerId: string | null };
const shown = new Map<string, { subject: string; opener: Opener | null }>();

function openerOf(node: HTMLElement): Opener {
  const ownerId = node.matches(".plate-open, button[data-on-plate]") ? (node.closest<HTMLElement>(".plate[data-id], .zone-frame[data-id]")?.dataset.id ?? null) : null;
  return { node, ownerId };
}

function stillThere({ node, ownerId }: Opener): HTMLElement | null {
  if (node.isConnected) return node;
  if (ownerId === null) return null;
  return document.querySelector<HTMLElement>(`.plate[data-id="${CSS.escape(ownerId)}"] .plate-open, .zone-frame[data-id="${CSS.escape(ownerId)}"] .plate-open`);
}

/** An overlay's close button, named "Close" (`closeButton`), which takes the focus by default. */
const closerIn = (box: HTMLElement): HTMLElement | null => box.querySelector<HTMLElement>('button[aria-label="Close"]');

/**
 * Overlay `name`, drawn in `box`, now shows `subject` (null: it is closed). A paint that shows the same subject is a redraw and changes
 * nothing. A new subject records the focused control outside `box` as the opener and, when a key opened it, moves the focus to `into`
 * (its close button by default; null keeps the focus). Closing puts the focus back on the opener when it was inside `box` or lost. For an
 * overlay the page opens or closes by itself, `take` says whether the focus moves, whatever was pressed last.
 */
export function overlayFocus(name: string, box: HTMLElement, subject: string | null, into: () => HTMLElement | null = () => closerIn(box), take?: boolean) {
  const was = shown.get(name);
  if ((was?.subject ?? null) === subject) return;
  const active = (document.activeElement as HTMLElement | null) ?? null;
  const lost = active === null || active === document.body;
  if (subject === null) {
    shown.delete(name);
    if (take !== false && was?.opener && (lost || box.contains(active))) stillThere(was.opener)?.focus({ preventScroll: true });
    return;
  }
  const opener = !lost && !box.contains(active) ? openerOf(active) : (was?.opener ?? null);
  shown.set(name, { subject, opener });
  if (take ?? byKeyboard) into()?.focus({ preventScroll: true });
}

/**
 * Whether the keyboard's focus is inside `box`, the layer Esc then closes first (`escapeMap`): only while Daniel is on the keyboard, where
 * opening an overlay moved the focus into it. After a click the focus stays on what was clicked (Chrome focuses a pressed button), so a
 * chapter pressed in the PR panel would make the panel, not the brief it opened, Esc's first; the layer order decides then.
 */
export const holdsFocus = (box: HTMLElement | null): boolean => byKeyboard && !!box && document.activeElement !== document.body && box.contains(document.activeElement);

// A control as a redraw knows it: its `data-key`, else its name (its `aria-label`, else its words), and its classes.
const signOf = (node: Element) => `${node.nodeName}|${node.getAttribute("data-key") ?? node.getAttribute("aria-label") ?? node.textContent ?? ""}|${node.className}`;

/**
 * Before overlay `name`'s `box` is drawn afresh showing `subject`, notes the focused control inside it; the function it returns, called once
 * the new nodes are in, puts the focus on the control at the same place among the ones named alike (spec #1035), so a live update (a commit
 * landing, a write's stage) never throws the focus to the top of the page. A control the redraw renamed (a fold whose count changed) is
 * found at its place among the controls of its kind instead. Only a redraw of the subject shown keeps it: another subject (a zone's part,
 * another drawer) has other controls, and `overlayFocus` decides. The nodes are built afresh, not patched: their listeners close over the
 * draw that made them, which a kept node would not.
 */
export function keepFocusIn(name: string, box: HTMLElement, subject: string): () => void {
  const active = document.activeElement;
  if (shown.get(name)?.subject !== subject || !active || active === document.body || !box.contains(active)) return () => {};
  const sign = signOf(active);
  const kind = (within: HTMLElement) => [...within.querySelectorAll(active.nodeName.toLowerCase())];
  const alike = (within: HTMLElement) => kind(within).filter((node) => signOf(node) === sign);
  const [at, place] = [alike(box).indexOf(active), kind(box).indexOf(active)];
  return () => {
    if (active.isConnected && box.contains(active)) return;
    ((alike(box)[at] ?? kind(box)[place]) as HTMLElement | undefined)?.focus({ preventScroll: true });
  };
}
