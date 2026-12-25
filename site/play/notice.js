import { text } from "./elements.js";
import { hintToastControl, messageToast, stackToasts } from "./toast-stack.js";
import { UNREACHABLE } from "./transport.js";
const replies = new Set();
const drawReplies = () => messageToast("reply-toast", [...replies].join("\n"), { dismiss: () => replies.clear() });
const connectionShows = () => Boolean(globalThis.document?.getElementById?.("connection")?.textContent);
export function showError(message) {
    if (message.includes(UNREACHABLE) && connectionShows())
        return;
    showNotice(message);
}
export function dropUnreachable() {
    for (const reply of replies)
        if (reply.includes(UNREACHABLE))
            replies.delete(reply);
    drawReplies();
}
export function showNotice(message) {
    const words = message.trim();
    if (!globalThis.document?.getElementById?.("reply-toast") || !words || replies.has(words))
        return;
    replies.add(words);
    drawReplies();
}
export function setSettingsErrors(settingsErrors) {
    messageToast("settings-toast", settingsErrors.join("\n"));
}
export function showServerError({ message, save }) {
    const words = save
        ? "plotkeeper could not save some data. Check disk space and folder permissions."
        : "Something went wrong in plotkeeper.";
    messageToast("server-toast", words, {
        content: (body) => {
            let details = body.querySelector("details");
            if (!details) {
                details = text("details", "");
                const summary = text("summary", "Details");
                hintToastControl(summary, "Show or hide the server’s original diagnostic");
                details.append(summary, text("pre", ""));
                details.addEventListener("toggle", stackToasts);
                body.append(details);
            }
            const raw = details.querySelector("pre");
            if (raw && (raw.textContent !== message || details.dataset.kind !== words)) {
                details.open = false;
                details.dataset.kind = words;
                raw.textContent = message;
            }
        },
    });
}
export function notRecording({ wired, blocked }) {
    if (blocked)
        return `Not recording: ${blocked}`;
    return wired ? "" : "Not recording: no agent is connected. Run plotkeeper install in a terminal.";
}
