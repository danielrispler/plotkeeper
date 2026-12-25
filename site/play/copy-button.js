import { hint, pressable, text } from "./dom.js";
import { copyOverturn } from "./ratify.js";
const COPY_ICON = '<svg viewBox="0 0 14 14" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="4.5" y="4.5" width="7" height="7" rx="1.5"/><path d="M9.5 2.5h-6a1 1 0 0 0-1 1v6"/></svg>';
export function copyButton(label, hover, prompt) {
    const button = pressable(text("button", "", "btn quiet copy-icon"), null);
    button.setAttribute("aria-label", label);
    hint(button, hover);
    button.innerHTML = COPY_ICON;
    button.addEventListener("click", () => {
        const made = prompt();
        if (typeof made === "string")
            copyText(made);
        else
            void made.then(copyText);
    });
    return button;
}
export function copyText(made) {
    const write = navigator.clipboard?.writeText?.bind(navigator.clipboard);
    void copyOverturn(made, write).then((outcome) => window.dispatchEvent(new CustomEvent("copy-for-agent", { detail: { outcome, prompt: made } })));
}
