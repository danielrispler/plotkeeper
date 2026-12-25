import { element, pressable, text } from "./elements.js";
const TOASTS = ["toast", "note-toast", "copy-toast", "whats-new-toast", "edit-toast", "pr-toast", "error-toast", "reply-toast", "settings-toast", "server-toast", "writer-toast", "clear-toast"];
const said = new Map();
let returnTo = null;
export const toastSays = (parts) => `${parts.filter(Boolean).join(". ")}. Actions available.`;
const made = new Map();
export function toastButtons(toast, main, close, decorate) {
    const found = made.get(toast);
    if (found)
        return found;
    const action = main();
    if (!toast.contains(action))
        toast.replaceChildren(action);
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
export function stackToasts() {
    const modal = document.querySelector("dialog:modal") !== null;
    const focused = document.activeElement;
    const toasts = TOASTS.map((id) => element(id));
    let lost = -1;
    const announcements = [];
    toasts.forEach((toast, i) => {
        const id = TOASTS[i] ?? toast.id;
        const show = !toast.hidden && !modal;
        const open = toast.matches(":popover-open");
        if (show && !open)
            toast.showPopover();
        if (!show && open) {
            if (toast.contains(focused))
                lost = i;
            toast.hidePopover();
        }
        const say = show ? (toast.dataset.say ?? "") : "";
        if (say && said.get(id) !== say)
            announcements.push(say);
        said.set(id, say);
    });
    if (announcements.length) {
        const words = announcements.join(" ");
        const page = document;
        if (page.ariaNotify)
            page.ariaNotify(words);
        else {
            const live = document.getElementById("toast-status");
            if (live)
                live.textContent = live.textContent === words ? `${words}\u00a0` : words;
        }
    }
    placeToasts(toasts);
    if (lost < 0)
        return;
    const open = toasts.filter((toast) => toast.matches(":popover-open"));
    const next = open.find((toast) => toasts.indexOf(toast) > lost) ?? open.at(-1);
    const target = next?.querySelector("button") ?? (returnTo?.isConnected ? returnTo : null);
    target?.focus();
}
function placeToasts(toasts) {
    const openToasts = toasts.map((toast) => (toast.matches(":popover-open") ? { toast, h: toast.offsetHeight } : null));
    if (!openToasts.some(Boolean))
        return;
    const clear = openToasts.pop();
    const box = element("toasts").getBoundingClientRect();
    const side = element("map-side").getBoundingClientRect();
    const page = document.documentElement.clientWidth;
    const right = side.width > 0 ? `calc(${page - side.left}px + var(--sp-5))` : `${page - box.right}px`;
    let top = 0;
    let above = 0;
    for (const open of openToasts) {
        if (!open)
            continue;
        open.toast.style.top = `calc(${box.top + top}px + ${above} * var(--sp-3))`;
        open.toast.style.right = right;
        top += open.h;
        above++;
    }
    if (!clear)
        return;
    clear.toast.style.top = `${box.bottom - clear.h}px`;
    clear.toast.style.left = `${box.left}px`;
}
let hintControl;
export function hintToastControl(node, words) {
    hintControl?.(node, words);
}
export function watchToastStack(hint) {
    hintControl = hint;
    const region = element("toasts");
    for (const id of TOASTS) {
        const toast = element(id);
        if (!toast.classList.contains("message"))
            toast.addEventListener("pointerdown", (event) => event.preventDefault());
    }
    region.addEventListener("focusin", (event) => {
        const from = event.relatedTarget;
        if (!from || !region.contains(from))
            returnTo = from;
    });
    document.addEventListener("toggle", (event) => event.target instanceof HTMLDialogElement && stackToasts(), true);
    new MutationObserver(() => placeToasts(TOASTS.map((id) => element(id)))).observe(element("map-side"), { attributes: true, attributeFilter: ["hidden", "style"] });
}
export function messageToast(id, words, options) {
    const toast = globalThis.document?.getElementById?.(id);
    if (!toast)
        return;
    const { main } = toastButtons(toast, () => text("div", "", "message-body"), () => {
        options?.dismiss?.();
        toast.hidden = true;
        stackToasts();
    }, (button) => hintToastControl(button, "Hide this message"));
    const line = main.querySelector("p");
    if (!line)
        main.prepend(text("p", words));
    else if (line.textContent !== words)
        line.textContent = words;
    options?.content?.(main);
    toast.dataset.say = toastSays([words]);
    toast.hidden = !words;
    stackToasts();
}
