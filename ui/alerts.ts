// Notices (danielrispler/plotkeeper#331): the tab title's unseen count and the browser notification. They replace the Dock badge,
// the macOS notifications and the sounds.

import { pageStore } from "./dom.js";

// The tab is the one Daniel is looking at: visible and focused, the same two conditions that decide Seen (`seen.ts`).
const looking = () => document.visibilityState === "visible" && document.hasFocus();

/** The title carries the number of unseen sessions, as the bar's unseen chip counts them. */
export const titleFor = (unseen: number, base = "plotkeeper"): string => (unseen > 0 ? `(${unseen}) ${base}` : base);

export function showTitle(unseen: number) {
  document.title = titleFor(unseen);
}

// The session it is about, when it is one notice; null for notices combined into one (spec #873).
export type Alert = { title: string; body: string; session: string | null };

/** A browser notification, only while no tab is visible and focused (the server also sends it only then). Returns whether it fired. */
export function notifyIfAway({ title, body, session }: Alert, select?: (id: string) => unknown): boolean {
  if (looking() || typeof Notification === "undefined" || Notification.permission !== "granted") return false;
  // One tag, so a second tab's copy replaces this one instead of stacking.
  const notice = new Notification(title, { body, tag: "plotkeeper" });
  // A press brings plotkeeper to the front, and selects the session when the notice is about one (spec #873, #881).
  notice.onclick = () => {
    window.focus();
    if (session !== null) void select?.(session);
  };
  return true;
}

/**
 * Asks for the permission once from the page: the browser wants a gesture, so this runs on Daniel's first press, and a flag in the
 * page's storage keeps a dismissed prompt from coming back.
 */
export async function askOnce(): Promise<void> {
  if (typeof Notification === "undefined" || Notification.permission !== "default") return;
  const asked = pageStore("notifications-asked");
  if (asked.get()) return;
  asked.set("1");
  await Notification.requestPermission();
}
