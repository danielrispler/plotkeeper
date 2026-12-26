// Replies and errors that belong on the main page, even with the session rail closed.
import { text } from "./elements.js";
import { hintToastControl, messageToast, stackToasts } from "./toast-stack.js";
import type { Wired } from "./types.js";
import { UNREACHABLE } from "./transport.js";

const replies = new Set<string>();
const drawReplies = () => messageToast("reply-toast", [...replies].join("\n"), { dismiss: () => replies.clear() });
const connectionShows = () => Boolean(globalThis.document?.getElementById?.("connection")?.textContent);

export function showError(message: string) {
  if (message.includes(UNREACHABLE) && connectionShows()) return;
  showNotice(message);
}

export function dropUnreachable() {
  for (const reply of replies) if (reply.includes(UNREACHABLE)) replies.delete(reply);
  drawReplies();
}

export function showNotice(message: string) {
  const words = message.trim();
  if (!globalThis.document?.getElementById?.("reply-toast") || !words || replies.has(words)) return;
  replies.add(words);
  drawReplies();
}

/** Takes `message`, which `showNotice` showed, away again: it is true no more. */
export function dropNotice(message: string) {
  if (replies.delete(message.trim())) drawReplies();
}

// Settings reads replace the earlier diagnostics, keeping the parser's original words.
export function setSettingsErrors(settingsErrors: string[]) {
  messageToast("settings-toast", settingsErrors.join("\n"));
}

export function showServerError({ message, save }: { message: string; save: boolean }) {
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

// The map head shows a refusal even when install has a record of a connected agent.
export function notRecording({ wired, blocked }: Wired): string {
  if (blocked) return `Not recording: ${blocked}`;
  return wired ? "" : "Not recording: no agent is connected. Run plotkeeper install in a terminal.";
}
