import { cut, element, hint, logLine, messageOf, pressable, text } from "./dom.js";
import { jump, jumpLabel } from "./jump.js";
import { sessionName, sidebarSessions } from "./list-model.js";
import { setFocus, studio } from "./state.js";
import { titled } from "./keys.js";
import { HOVERS } from "./hovers.js";
import { stackToasts, toastButtons as makeToastButtons, toastSays, watchToastStack } from "./toast-stack.js";
export { stackToasts, toastSays } from "./toast-stack.js";
export function toastButtons(toast, main, close, hover) {
    return makeToastButtons(toast, main, close, (button) => hint(button, hover));
}
export const toastShows = (mode) => mode === "focus";
export function questionLine(session) {
    const open = session.questions.find((q) => q.answer === "open");
    return (open?.questions[0]?.question ?? session.last_step?.detail ?? "").split("\n")[0] ?? "";
}
const toasted = (session, focused) => session.state === "needs_you" && session.id !== focused;
export function toastFor(listed, focused, dismissed) {
    const blocked = listed.filter((s) => toasted(s, focused) && !dismissed.has(s.id));
    return blocked[0] ? { session: blocked[0], count: blocked.length } : null;
}
const dismissed = new Set();
let shown = null;
let select = () => { };
export function watchToasts(selectSession) {
    select = selectSession;
    watchToastStack(hint);
}
const listed = () => sidebarSessions(studio.listed);
export function showToast() {
    const mode = (document.body.dataset.layout ?? "full");
    const focused = studio.selection?.session.id ?? null;
    const blocked = new Set(listed().filter((s) => s.state === "needs_you").map((s) => s.id));
    for (const id of dismissed)
        if (!blocked.has(id))
            dismissed.delete(id);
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
let jumpButton = null;
let jumpTo = "";
function showJump(toast, main, session) {
    const label = jumpLabel(session.terminal);
    if (label === null) {
        const lost = jumpButton !== null && document.activeElement === jumpButton;
        jumpButton?.remove();
        if (lost)
            main.focus();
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
    if (jumpButton.parentNode !== toast)
        toast.insertBefore(jumpButton, toast.querySelector('[aria-label="Dismiss"]'));
}
function dismissToast() {
    const focused = studio.selection?.session.id ?? null;
    for (const s of listed())
        if (toasted(s, focused))
            dismissed.add(s.id);
    showToast();
}
export function jumpToNeedsYou() {
    if (!shown)
        return false;
    const { id } = shown.session;
    setFocus(false);
    window.dispatchEvent(new Event("layout"));
    void select(id);
    return true;
}
let undoClear = () => { };
let clearName = null;
export function showClearToast(count, undo) {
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
export function showWhatsNewToast(version, url) {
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
let undoEdit = () => { };
let editName = null;
export function showEditToast(words, undo) {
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
export function showOpenedPr(pr) {
    if (!pr)
        return;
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
    if (pr.url.startsWith("https://"))
        main.setAttribute("href", pr.url);
    else
        main.removeAttribute("href");
    toast.dataset.say = toastSays([main.textContent]);
    toast.hidden = false;
    stackToasts();
}
let errorLine = null;
const hideErrorToast = () => {
    element("error-toast").hidden = true;
    stackToasts();
};
export function showErrorToast(words) {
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
export const unsaved = (command, words) => (e) => {
    logLine("error", `${command}: ${messageOf(e)}`, false);
    showErrorToast(words);
};
