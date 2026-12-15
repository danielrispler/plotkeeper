// The notice line's error lines (danielrispler/plotkeeper#191). An `error` line of the Studio log shows here, from the server
// as a `server-error` event (`main.ts`) and from the UI's own helper (`logLine` in dom.ts), once per distinct message
// until Daniel dismisses it. Settings errors and the Claude Code version notice share the line and keep their rules.

import type { Wired } from "./types.js";
import { UNREACHABLE } from "./transport.js";

// The error lines this module added, so a dismiss removes them and nothing else.
let errors: string[] = [];

// A page without the element (a test's fake DOM, or none) shows nothing.
const line = (): HTMLElement | null => globalThis.document?.getElementById?.("notice") ?? null;
const linesOf = (text: string | null) => (text ?? "").split("\n").filter(Boolean);

// A message of several lines, such as git's stderr, is one line: the line is split on newlines, so a stored message must hold none.
const oneLine = (message: string) => message.split("\n").map((l) => l.trim()).filter(Boolean).join(" ");

function add(text: string) {
  const message = oneLine(text);
  if (!message) return false;
  const notice = line();
  if (!notice) return false;
  const lines = linesOf(notice.textContent);
  if (lines.includes(message)) return false;
  notice.textContent = [...lines, message].join("\n");
  notice.hidden = false;
  return message;
}


// Whether the top bar's connection line shows (retrying, or restarted with Reload), which already says plotkeeper is unreachable.
const connectionShows = () => Boolean(globalThis.document?.getElementById?.("connection")?.textContent);

// A line a dismiss removes: an error, or a line for Daniel to act on, such as a late Allow's (`story.ts`). An unreachable error is not
// drawn while the connection line says it (#1046); it is still logged by the caller.
export function showError(message: string) {
  if (message.includes(UNREACHABLE) && connectionShows()) return;
  const added = add(message);
  if (added) errors.push(added);
}

// Drops a drawn unreachable error once the connection changes (#1046): the top bar's line says it now, or plotkeeper is back. One drawn
// before the line showed would otherwise stay after the reconnect. The other lines stay.
export function dropUnreachable() {
  const notice = line();
  const stale = errors.filter((l) => l.includes(UNREACHABLE));
  if (!notice || !stale.length) return;
  const rest = linesOf(notice.textContent).filter((l) => !stale.includes(l));
  notice.textContent = rest.join("\n");
  notice.hidden = !rest.length;
}

// A plain notice, such as Claude Code's version changing: it joins the line and no dismiss removes it.
export const showNotice = (message: string) => void add(message);

export function dismissNotice() {
  const notice = line();
  if (!notice) return;
  const rest = linesOf(notice.textContent).filter((l) => !errors.includes(l));
  notice.textContent = rest.join("\n");
  notice.hidden = !rest.length;
  errors = [];
}

// `settings.json` and `keymap.json` errors, which replace the earlier ones; the other lines stay beside them.
export function setSettingsErrors(settingsErrors: string[]) {
  const notice = line();
  if (!notice) return;
  const others = linesOf(notice.textContent).filter((l) => !/^(settings|keymap)\.json: /.test(l));
  notice.textContent = [...others, ...settingsErrors].join("\n");
  if (settingsErrors.length) notice.hidden = false;
  else if (!others.length) notice.hidden = true;
}

// The map head shows a refusal even when install has a record of a wired harness.
export function notRecording({ wired, blocked }: Wired): string {
  if (blocked) return `Not recording: ${blocked}`;
  return wired ? "" : "Not recording: no agent is wired. Run `plotkeeper install` in a terminal to wire them.";
}
