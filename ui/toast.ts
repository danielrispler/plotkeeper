// The needs-you toast (danielrispler/Falinks#565, decision 3). While the rail's dock cannot show a block, in focus mode or
// while the rail is an overlay, the toast floats over the map's top-right corner; the server plays
// the needs-you sound (danielrispler/Falinks#556). It never resizes anything. Several blocks share it,
// with a count, and it stays until Daniel acts on them or dismisses it. The session in the focused
// terminal, the selected one, gets none: its prompt is already there.
//
// The toasts and the keyboard (#457): every toast is a manual popover in the top layer, in the region named "Notifications".
// Its main action and its × are buttons Tab reaches, a pointer press keeps the keyboard's focus where it was, and its visible
// text is announced with `ariaNotify`. A modal dialog holds them back until it closes. A toast closed with the focus in it hands
// the focus to the next toast, else back to where it was before it entered the toasts.

import { cut, element, hint, logLine, messageOf, pressable, text } from "./dom.js";
import { jump, jumpLabel } from "./jump.js";
import type { LayoutMode } from "./layout.js";
import { sessionName, sidebarSessions } from "./list-model.js";
import { setFocus, studio } from "./state.js";
import { titled } from "./keys.js";
import type { MapPrOpened, Session } from "./types.js";
import { HOVERS } from "./hovers.js";
import { stackToasts, toastButtons as makeToastButtons, toastSays, watchToastStack } from "./toast-stack.js";

export { stackToasts, toastSays } from "./toast-stack.js";

export function toastButtons(toast: HTMLElement, main: () => HTMLElement, close: () => void, hover: string) {
  return makeToastButtons(toast, main, close, (button) => hint(button, hover));
}

export type Toast = { session: Session; count: number };

export const toastShows = (mode: LayoutMode) => mode === "focus";

/** The first line of a session's open question, else of the step it waits on, such as a permission's. */
export function questionLine(session: Pick<Session, "questions" | "last_step">): string {
  const open = session.questions.find((q) => q.answer === "open");
  return (open?.questions[0]?.question ?? session.last_step?.detail ?? "").split("\n")[0] ?? "";
}

// Whether `session` is a block the toast is about: it needs Daniel and is not the `focused` one.
const toasted = (session: Session, focused: string | null) => session.state === "needs_you" && session.id !== focused;

/** The toast for the sessions that need Daniel, less the `focused` one and those he dismissed. */
export function toastFor(listed: Session[], focused: string | null, dismissed: Set<string>): Toast | null {
  const blocked = listed.filter((s) => toasted(s, focused) && !dismissed.has(s.id));
  return blocked[0] ? { session: blocked[0], count: blocked.length } : null;
}

const dismissed = new Set<string>();
let shown: Toast | null = null;

// What a press on the needs-you toast does, given by main.ts.
let select: (id: string) => unknown = () => {};
export function watchToasts(selectSession: (id: string) => unknown) {
  select = selectSession;
  watchToastStack(hint);
}

// A cleared session toasts nothing until its next prompt or start (#1524).
const listed = () => sidebarSessions(studio.listed);

/** Draws the toast from the list, the selection and the layout. */
export function showToast() {
  const mode = (document.body.dataset.layout ?? "full") as LayoutMode;
  const focused = studio.selection?.session.id ?? null;
  const blocked = new Set(listed().filter((s) => s.state === "needs_you").map((s) => s.id));
  // A block Daniel acted on is forgotten, so the session's next one toasts again.
  for (const id of dismissed) if (!blocked.has(id)) dismissed.delete(id);
  shown = toastShows(mode) ? toastFor(listed(), focused, dismissed) : null;
  const toast = element("toast");
  toast.hidden = shown === null;
  if (shown) {
    const action = () => {
      const button = pressable(text("button", "", "btn quiet toast-main"), null);
      button.dataset.key = "toast-main";
      button.addEventListener("click", jumpToNeedsYou);
      return button;
    };
    const { main } = toastButtons(toast, action, dismissToast, "Hide this toast until the session needs you again");
    const more = shown.count > 1 ? `+${shown.count - 1} more` : "";
    const name = sessionName(shown.session);
    const line = questionLine(shown.session);
    main.replaceChildren(cut(text("strong", name, "name")), ...(more ? [text("span", more, "count")] : []), cut(text("span", line, "line")));
    toast.dataset.say = toastSays([name, more, line]);
    hint(main, titled(studio.files.keymap, HOVERS.goToSession, "studio::NextNeedsYou"));
    showJump(toast, main, shown.session);
  }
  stackToasts();
}

// Jump (spec #873, ticket #881): the session's "Open in <app>" beside the main button, made when the session has one and dropped when it
// has none, so it follows the terminal while the toast is open. One button, kept so a redraw keeps the focus on it. It shows no key: the
// jump key jumps the selected session, which never has the toast.
let jumpButton: HTMLElement | null = null;
let jumpTo = "";
function showJump(toast: HTMLElement, main: HTMLElement, session: Session) {
  const label = jumpLabel(session.terminal);
  if (label === null) {
    // A button that goes with the focus on it hands the focus to the toast's main button, not to the page.
    const lost = jumpButton !== null && document.activeElement === jumpButton;
    jumpButton?.remove();
    if (lost) main.focus();
    return;
  }
  jumpTo = session.id;
  if (!jumpButton) {
    jumpButton = pressable(text("button", "", "btn quiet small toast-jump"), null);
    jumpButton.dataset.key = "toast-jump";
    hint(jumpButton, "Bring this session's terminal to the front");
    jumpButton.addEventListener("click", () => jump(jumpTo));
  }
  jumpButton.textContent = label;
  if (jumpButton.parentNode !== toast) toast.insertBefore(jumpButton, toast.querySelector('[aria-label="Dismiss"]'));
}

// The ×: every block shown is dismissed, so the toast comes back only for a new one.
function dismissToast() {
  const focused = studio.selection?.session.id ?? null;
  for (const s of listed()) if (toasted(s, focused)) dismissed.add(s.id);
  showToast();
}

/**
 * Jumps to the toast's session and leaves focus mode; the next-needs-you key does the same. False:
 * no toast shows.
 */
export function jumpToNeedsYou(): boolean {
  if (!shown) return false;
  // Leaving focus mode redraws the toast, which then shows none, so the session is read first.
  const { id } = shown.session;
  setFocus(false);
  window.dispatchEvent(new Event("layout"));
  void select(id);
  return true;
}

// The Clear toast (#244): "Cleared N landed", Undo and ×, for the window `clearing` holds open. Its × hides it; the clear goes on.
let undoClear = () => {};
// Its message, made with its buttons at its first showing.
let clearName: HTMLElement | null = null;
export function showClearToast(count: number, undo: () => void) {
  const toast = element("clear-toast");
  undoClear = undo;
  const message = `Cleared ${count} landed`;
  if (!clearName) {
    const name = text("strong", "", "name");
    const undoButton = pressable(text("button", "Undo", "btn small"), null);
    hint(undoButton, "Bring the cleared sessions back");
    undoButton.addEventListener("click", () => undoClear());
    toast.replaceChildren(name, undoButton);
    toastButtons(toast, () => undoButton, hideClearToast, "Hide this toast; the clear goes on");
    clearName = name;
  }
  cut(clearName, message);
  toast.dataset.say = toastSays([message]);
  toast.hidden = false;
  stackToasts();
}

export function hideClearToast() {
  element("clear-toast").hidden = true;
  stackToasts();
}

/**
 * The what's-new toast (#527): "Updated to X.Y.Z", a "What's new" link to that version's GitHub Release, and ×. Not in colour; it
 * stays until its ×.
 */
export function showWhatsNewToast(version: string, url: string) {
  const toast = element("whats-new-toast");
  const message = `Updated to ${version}`;
  const link = text("a", "What's new", "btn small");
  link.href = url;
  link.target = "_blank";
  link.rel = "noopener noreferrer";
  hint(link, "Open this version's release notes on GitHub");
  toast.replaceChildren(text("strong", message, "name"), link);
  toastButtons(toast, () => link, hideWhatsNewToast, "Hide this toast; it does not come back for this version");
  toast.dataset.say = toastSays([message]);
  toast.hidden = false;
  stackToasts();
}

function hideWhatsNewToast() {
  element("whats-new-toast").hidden = true;
  stackToasts();
}

// The map edit toast (#1103): what a light edit on a part did, Undo and ×. A newer edit replaces its words and its Undo; its × only hides it.
let undoEdit = () => {};
let editName: HTMLElement | null = null;

/** Shows `words`, what the map edit did, in the edit toast with an Undo that runs `undo`. */
export function showEditToast(words: string, undo: () => void) {
  const toast = element("edit-toast");
  undoEdit = undo;
  if (!editName) {
    const name = text("strong", "", "name");
    const undoButton = pressable(text("button", "Undo", "btn small"), null);
    hint(undoButton, "Put the map back as it was before this edit");
    undoButton.addEventListener("click", () => undoEdit());
    toast.replaceChildren(name, undoButton);
    toastButtons(toast, () => undoButton, hideEditToast, "Hide this toast; the edit stays");
    editName = name;
  }
  cut(editName, words);
  toast.dataset.say = toastSays([words]);
  toast.hidden = false;
  stackToasts();
}

export function hideEditToast() {
  element("edit-toast").hidden = true;
  stackToasts();
}

/** A Keep result stays available after its law leaves the panel and sheet. */
export function showOpenedPr(pr: MapPrOpened | null) {
  if (!pr) return;
  const toast = element("pr-toast");
  const { main } = toastButtons(toast, () => {
    const link = text("a", "", "btn quiet toast-main");
    link.target = "_blank";
    link.rel = "noopener noreferrer";
    return hint(link, "Open the proposed laws on GitHub");
  }, () => {
    toast.hidden = true;
    stackToasts();
  }, "Dismiss the draft PR notification");
  main.textContent = `Opened draft PR #${pr.number}`;
  if (pr.url.startsWith("https://")) main.setAttribute("href", pr.url);
  else main.removeAttribute("href");
  toast.dataset.say = toastSays([main.textContent]);
  toast.hidden = false;
  stackToasts();
}

// The map write toast (spec #1035, "Errors and loading") gives the action's own failure wording until dismissed.
// A newer failure replaces its words. Its alert announces the message when it appears.
let errorLine: HTMLElement | null = null;
const hideErrorToast = () => {
  element("error-toast").hidden = true;
  stackToasts();
};

/** Shows `words` in the error toast, which stays until its ×. */
export function showErrorToast(words: string) {
  const toast = element("error-toast");
  if (!errorLine) {
    const line = text("p", "", "name");
    line.setAttribute("role", "alert");
    errorLine = line;
    toastButtons(toast, () => line, hideErrorToast, "Hide this message");
  }
  errorLine.textContent = words;
  toast.hidden = false;
  stackToasts();
}

/**
 * The catch of what Daniel did on the map (a dragged position, a zone opened or closed, a press on Catch up): logged at `error`, and `words`,
 * what was not saved or did not open, shown in the error toast. An automatic write (auto-placement) keeps `failure`'s warn.
 */
export const unsaved = (command: string, words: string) => (e: unknown) => {
  logLine("error", `${command}: ${messageOf(e)}`, false);
  showErrorToast(words);
};
