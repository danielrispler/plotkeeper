import { element, pressable, text } from "./elements.js";

// The toasts, in the region's order: all but Clear in its top-right corner, and Clear at its bottom-left.
const TOASTS = ["toast", "note-toast", "copy-toast", "whats-new-toast", "edit-toast", "pr-toast", "error-toast", "reply-toast", "settings-toast", "server-toast", "writer-toast", "deletion-toast", "saved-diffs-toast", "clear-toast"] as const;
const said = new Map<string, string>();
let returnTo: HTMLElement | null = null;

/** What a toast announces: its visible text, never its buttons' names, and that it has an action. */
export const toastSays = (parts: string[]) => `${parts.filter(Boolean).join(". ")}. Actions available.`;

// A toast's buttons, made once so a redraw keeps the focus on them: its action, which `main` makes or finds in the toast, and its ×,
// which runs `close`.
const made = new Map<HTMLElement, { main: HTMLElement; close: HTMLElement }>();
export function toastButtons(toast: HTMLElement, main: () => HTMLElement, close: () => void, decorate?: (button: HTMLButtonElement) => void) {
  const found = made.get(toast);
  if (found) return found;
  const action = main();
  if (!toast.contains(action)) toast.replaceChildren(action);
  const button = pressable(text("button", "×", "btn quiet small"), null);
  button.setAttribute("aria-label", "Dismiss");
  button.dataset.key = `${toast.id}-dismiss`;
  decorate?.(button);
  button.addEventListener("click", close);
  toast.append(button);
  const buttons = { main: action, close: button };
  made.set(toast, buttons);
  return buttons;
}

/**
 * Opens each toast that has something to say (`hidden` false) as a manual popover and closes the rest; none opens while a modal
 * dialog is open. A toast newly open, or saying something new, is announced. Then the open ones are placed, and a toast that closed
 * with the focus in it passes the focus on.
 */
export function stackToasts() {
  const modal = document.querySelector("dialog:modal") !== null;
  const focused = document.activeElement;
  const toasts = TOASTS.map((id) => element(id));
  let lost = -1;
  const announcements: string[] = [];
  toasts.forEach((toast, i) => {
    const id = TOASTS[i] ?? toast.id;
    const show = !toast.hidden && !modal;
    const open = toast.matches(":popover-open");
    if (show && !open) toast.showPopover();
    if (!show && open) {
      if (toast.contains(focused)) lost = i;
      toast.hidePopover();
    }
    const say = show ? (toast.dataset.say ?? "") : "";
    if (say && said.get(id) !== say) announcements.push(say);
    said.set(id, say);
  });
  if (announcements.length) {
    const words = announcements.join(" ");
    const page = document as Document & { ariaNotify?: (text: string) => void };
    if (page.ariaNotify) page.ariaNotify(words);
    else {
      const live = document.getElementById("toast-status");
      if (live) live.textContent = live.textContent === words ? `${words}\u00a0` : words;
    }
  }
  placeToasts(toasts);
  if (lost < 0) return;
  const open = toasts.filter((toast) => toast.matches(":popover-open"));
  const next = open.find((toast) => toasts.indexOf(toast) > lost) ?? open.at(-1);
  const target = next?.querySelector("button") ?? (returnTo?.isConnected ? returnTo : null);
  target?.focus();
}

// Top-layer popovers leave the region's layout, so each open toast is placed in the region's box by hand: the notices down its
// top-right corner, one under the other, and the Clear toast in its bottom-left corner. While the map's side area shows, the notices stack
// down from the region's top against the side area's left edge, less the region's margin, so they cover neither the not placed line nor
// the sheet (#666).
// With none open, nothing is measured, so a resize or an update with no toast forces no layout; every size is read before any is set.
function placeToasts(toasts: HTMLElement[]) {
  const openToasts = toasts.map((toast) => (toast.matches(":popover-open") ? { toast, h: toast.offsetHeight } : null));
  if (!openToasts.some(Boolean)) return;
  const clear = openToasts.pop();
  const box = element("toasts").getBoundingClientRect();
  const side = element("map-side").getBoundingClientRect();
  // Placed by their right edge, so a toast's width never depends on where it was before.
  const page = document.documentElement.clientWidth;
  const right = side.width > 0 ? `calc(${page - side.left}px + var(--sp-5))` : `${page - box.right}px`;
  let top = 0;
  let above = 0;
  for (const open of openToasts) {
    if (!open) continue;
    open.toast.style.top = `calc(${box.top + top}px + ${above} * var(--sp-3))`;
    open.toast.style.right = right;
    top += open.h;
    above++;
  }
  if (!clear) return;
  clear.toast.style.top = `${box.bottom - clear.h}px`;
  clear.toast.style.left = `${box.left}px`;
}

// The page supplies its hint helper at startup so the stack has no dependency on command logging.
let hintControl: ((node: HTMLElement, words: string) => void) | undefined;
export function hintToastControl(node: HTMLElement, words: string) {
  hintControl?.(node, words);
}

// The toasts' press, focus and the modal dialogs, once at start.
export function watchToastStack(hint: (node: HTMLElement, words: string) => void) {
  hintControl = hint;
  const region = element("toasts");
  // A press on a toast acts and leaves the keyboard's focus where it was.
  for (const id of TOASTS) {
    const toast = element(id);
    if (!toast.classList.contains("message")) toast.addEventListener("pointerdown", (event) => event.preventDefault());
  }
  // Where the focus came from into the toasts, for a toast that closes with it.
  region.addEventListener("focusin", (event) => {
    const from = event.relatedTarget as HTMLElement | null;
    if (!from || !region.contains(from)) returnTo = from;
  });
  // A modal dialog opening or closing holds the toasts back or lets them out.
  document.addEventListener("toggle", (event) => event.target instanceof HTMLDialogElement && stackToasts(), true);
  // The side area shown or hidden (`hidden`) or resized (its `--sheet-w`) moves the open toasts out of its way (#666); a window resize
  // moves them through `showToast`. A mutation observer runs before the next frame, where a resize observer would wait for it.
  new MutationObserver(() => placeToasts(TOASTS.map((id) => element(id)))).observe(element("map-side"), { attributes: true, attributeFilter: ["hidden", "style"] });
}

type MessageToast = "reply-toast" | "settings-toast" | "server-toast" | "writer-toast" | "deletion-toast";

/** A main-page message. Keep its body and dismissal button in place across updates. */
export function messageToast(id: MessageToast, words: string, options?: { dismiss?: () => void; content?: (body: HTMLElement) => void }) {
  const toast = globalThis.document?.getElementById?.(id);
  if (!toast) return;
  const { main } = toastButtons(toast, () => text("div", "", "message-body"), () => {
    options?.dismiss?.();
    toast.hidden = true;
    stackToasts();
  }, (button) => hintToastControl(button, "Hide this message"));
  const line = main.querySelector("p");
  if (!line) main.prepend(text("p", words));
  else if (line.textContent !== words) line.textContent = words;
  options?.content?.(main);
  toast.dataset.say = toastSays([words]);
  toast.hidden = !words;
  stackToasts();
}
