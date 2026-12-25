import { cut, element, hint, pressable, promptBox, text } from "./dom.js";
import { realClock } from "./hover.js";
import { sessionName } from "./list-model.js";
import { select } from "./selection.js";
import { HOVERS } from "./hovers.js";
import { stackToasts, toastButtons, toastSays } from "./toast.js";
const FADE_MS = 6000;
export function finishedNote(ids, listed) {
    const sessions = ids.flatMap((id) => listed.filter((s) => s.id === id));
    const first = sessions[0];
    if (!first)
        return null;
    const count = sessions.length > 1 ? `${sessions.length} finished` : "";
    return { session: first, count, line: first.transcript.intention ?? "" };
}
export function noteFade(clock, hide) {
    const holds = new Set();
    let timer;
    let shown = false;
    const later = () => {
        if (timer !== undefined)
            clock.clear(timer);
        timer = shown && !holds.size ? clock.set(() => {
            shown = false;
            hide();
        }, FADE_MS) : undefined;
    };
    return {
        start() {
            shown = true;
            later();
        },
        stop() {
            shown = false;
            holds.clear();
            later();
        },
        hold(why) {
            holds.add(why);
            later();
        },
        release(why) {
            holds.delete(why);
            later();
        },
    };
}
let noted = null;
const hide = () => {
    noted = null;
    element("note-toast").hidden = true;
    stackToasts();
};
const fade = noteFade(realClock, hide);
const close = () => {
    fade.stop();
    hide();
};
const modalHolds = () => (document.querySelector("dialog:modal") ? fade.hold("modal") : fade.release("modal"));
export function showNote(note) {
    noted = note;
    const toast = element("note-toast");
    const action = () => {
        const button = pressable(text("button", "", "btn quiet toast-main"), null);
        button.dataset.key = "note-toast-main";
        button.addEventListener("click", () => {
            if (noted)
                void select(noted.session.id);
            close();
        });
        return button;
    };
    const { main } = toastButtons(toast, action, close, "Hide this note");
    hint(main, HOVERS.goToSession);
    const name = sessionName(note.session);
    const count = note.count ? [text("span", note.count, "count")] : [];
    main.replaceChildren(cut(text("strong", name, "name")), ...count, cut(text("span", note.line, "line")));
    toast.dataset.say = toastSays([name, note.count, note.line]);
    toast.hidden = false;
    stackToasts();
    modalHolds();
    fade.start();
}
export function watchNotes() {
    const toast = element("note-toast");
    document.addEventListener("toggle", () => {
        modalHolds();
        copyHolds();
    }, true);
    toast.addEventListener("pointerenter", () => fade.hold("pointer"));
    toast.addEventListener("pointerleave", () => fade.release("pointer"));
    toast.addEventListener("focusin", () => fade.hold("focus"));
    toast.addEventListener("focusout", () => fade.release("focus"));
    const copy = element("copy-toast");
    copy.addEventListener("pointerenter", () => copyFade.hold("pointer"));
    copy.addEventListener("pointerleave", () => copyFade.release("pointer"));
    copy.addEventListener("focusin", () => copyFade.hold("focus"));
    copy.addEventListener("focusout", () => copyFade.release("focus"));
}
const COPY_LINES = 3;
let copyBody = null;
let copyButton = null;
let copied = "";
const hideCopy = () => {
    element("copy-toast").hidden = true;
    stackToasts();
};
const copyFade = noteFade(realClock, hideCopy);
const closeCopy = () => {
    copyFade.stop();
    hideCopy();
};
export function showCopyToast(outcome, prompt) {
    const toast = element("copy-toast");
    copied = prompt;
    if (!copyBody || !copyButton) {
        const body = text("div", "", "copy-body");
        const button = pressable(text("button", "Copy", "btn small"), null);
        hint(button, "Copy the prompt to paste into your agent");
        button.addEventListener("click", () => {
            body.querySelector("textarea")?.select();
            if (document.execCommand("copy"))
                showCopyToast("copied", copied);
        });
        toast.replaceChildren(body, button);
        toastButtons(toast, () => button, closeCopy, "Hide this toast");
        copyBody = body;
        copyButton = button;
    }
    const line = outcome === "copied" ? "Prompt copied, paste it into your agent" : "Copy this prompt and paste it into your agent";
    const lines = prompt.split("\n").slice(0, COPY_LINES).join("\n");
    const shown = outcome === "copied" ? hint(text("p", lines, "copy-lines"), lines) : promptBox(prompt, 6);
    copyBody.replaceChildren(cut(text("strong", line, "name")), shown);
    const moveFocus = outcome === "copied" && document.activeElement === copyButton;
    copyButton.hidden = outcome === "copied";
    if (moveFocus)
        toast.querySelector("[aria-label=Dismiss]")?.focus();
    toast.dataset.say = toastSays([line]);
    toast.hidden = false;
    stackToasts();
    copyHolds();
    if (outcome === "copied")
        copyFade.start();
    else
        copyFade.stop();
}
const copyHolds = () => (document.querySelector("dialog:modal") ? copyFade.hold("modal") : copyFade.release("modal"));
