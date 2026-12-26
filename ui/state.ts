// The session list and the selection, as the server last sent them, and the settings files in effect. The page reads `studio` anywhere
// and changes it only through the setters below (spec #548, Group 4).

import { initial } from "./settings.js";
import type { HistoryCounts, SavedProject, Selection, Session, SessionCards, SettingsFiles } from "./types.js";

/**
 * The plan the plan view shows (#899), for the map's light to read (#900): its session and project, the current step, and each step's
 * title and parts, with the step's new files on each part. Null while no plan view shows. A change sends `plan` on the window.
 */
type PlanLight = { session: string; project: string; step: number; steps: { title: string; parts: { id: string; fresh: string[] }[] }[] };

/** The press waiting for its reply: the row Daniel just pressed, shown selected until the server replies (danielrispler/Falinks#570). */
type Pending = { id: string; agent: string | null };

export const studio = {
  listed: [] as Session[],
  // How many sessions each view of History holds, stored ones too (#1530), as the server last sent it; null until it is read, "unread" while
  // no read of it succeeded.
  history: null as HistoryCounts | "unread" | null,
  // The saved project list, as the server last sent it (`projects.rs`).
  projects: [] as SavedProject[],
  selection: null as Selection | null,
  pending: null as Pending | null,
  // A `selected` or `cards` event came while `pending` waited, so the press's settling fetches both.
  missed: false,
  // The selected session's brief, cards and decisions, as the server last sent them.
  cards: { brief: null, goal: null, answers: [], open: [], design: [], decisions: [], risk_notes: [], decision_notes: [] } as SessionCards,
  // Focus mode (danielrispler/Falinks#573): the list and the rail folded, the terminal takes the window.
  focus: false,
  files: initial,
  // The two files' text as the server last sent it: what a settings write is made from.
  texts: { settings: null, keymap: null } as SettingsFiles,
  plan: null as PlanLight | null,
  // The step whose number the pointer is on in the plan view (#900), whose parts the map previews; null with none.
  planPreview: null as number | null,
};

/** History's counts, as the server sent them, or that they did not read. */
export const setHistory = (counts: HistoryCounts | "unread") => {
  studio.history = counts;
};

/** The session list, as the server sent it. */
export const setListed = (sessions: Session[]) => {
  studio.listed = sessions;
};
/** The sessions the page holds whole: the listed ones, and the selected one when it is stored in a file of its own (#1531). */
export function heldSessions(): Session[] {
  const open = studio.selection?.session;
  return open && !studio.listed.some(({ id }) => id === open.id) ? [...studio.listed, open] : studio.listed;
}
/** Session `id`, when the page holds it whole. */
export const heldSession = (id: string): Session | undefined => heldSessions().find((session) => session.id === id);
/** The saved project list, as the server sent it. */
export const setProjects = (projects: SavedProject[]) => {
  studio.projects = projects;
};
/** The selection the server returned. */
export const setSelection = (selection: Selection | null) => {
  studio.selection = selection;
};
/** The press now waiting for its reply, or none. */
export const setPending = (pending: Pending | null) => {
  studio.pending = pending;
};
/** Whether an event came while a press waited, so its settling fetches the selection and the cards again. */
export const setMissed = (missed: boolean) => {
  studio.missed = missed;
};
/** The selected session's cards, as the server sent them. */
export const setCards = (cards: SessionCards) => {
  studio.cards = cards;
};
/** The plan view's plan and step, or none, told to the map by the window's `plan` event when it changed. */
export const setPlan = (plan: PlanLight | null) => {
  if (JSON.stringify(plan) === JSON.stringify(studio.plan)) return;
  studio.plan = plan;
  // The view drew again, so the step number the pointer was on is gone with its preview.
  studio.planPreview = null;
  window.dispatchEvent(new Event("plan"));
};
/** The step number the pointer is on in the plan view, or none, told to the map by the window's `plan` event when it changed. */
export const setPlanPreview = (step: number | null) => {
  if (step === studio.planPreview) return;
  studio.planPreview = step;
  window.dispatchEvent(new Event("plan"));
};
/** Focus mode on or off. */
export const setFocus = (focus: boolean) => {
  studio.focus = focus;
};
/** The settings files' text as the server sent it, and the files read from it. */
export const setSettings = (texts: SettingsFiles, files: typeof studio.files) => {
  studio.texts = texts;
  studio.files = files;
};

/**
 * Whether row `session`, or its subagent `agent`'s line, shows selected: the one Daniel just pressed until the server replies, else the
 * server's selection, so a reply that disagrees moves the mark back (danielrispler/Falinks#570). With no `agent`, any of the session's
 * lines counts, as the strip shows.
 */
export function isSelected(session: string, agent?: string | null): boolean {
  const shown = studio.pending ?? (studio.selection && { id: studio.selection.session.id, agent: studio.selection.agent });
  return shown?.id === session && (agent === undefined || shown.agent === agent);
}
