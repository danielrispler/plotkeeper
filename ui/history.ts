// History (#94, spec #90): the ended and the cleared sessions in the left panel, newest first, and beside them the Hidden view (#1536), the
// sessions Daniel hid, each with Unhide. Each view has one search box over session name, project and branch. The functions are content
// functions over the studio state.

import { cut, failure, glyphOnly, hint, invoke, keyed, patch, pressable, sayAction, statusLine, text } from "./dom.js";
import { drawSidebar, hiding, item, row } from "./list.js";
import { childrenOf, inHistory, sessionName } from "./list-model.js";
import { logo, logoKey } from "./logos.js";
import { redrawPanel } from "./panel.js";
import { setHidden, studio } from "./state.js";
import { sessionProjectName } from "./projects.js";
import type { HiddenSession, Session } from "./types.js";

type Searched = Pick<Session, "name" | "identity" | "folder_name" | "project"> & { prompt_name?: string | null; transcript: Pick<Session["transcript"], "branch"> };

/** The project a session belongs to (#97). */
export const projectName = (session: Pick<Session, "project">): string => sessionProjectName(session);

/** A session's branch: the transcript's, else the identity's; "" when unknown. */
export const branchOf = (session: Pick<Searched, "identity" | "transcript">) => session.transcript?.branch ?? session.identity?.branch ?? "";

/** Whether `query`, a case-insensitive substring, is in the session's name, project or branch; an empty query matches all. */
export function matches(session: Searched, query: string): boolean {
  const needle = query.trim().toLowerCase();
  return !needle || [sessionName(session), projectName(session), branchOf(session)].some((field) => field.toLowerCase().includes(needle));
}

/** The History's rows: the ended and the cleared sessions that `query` matches, newest `last_event_at` first. */
export const historyRows = <T extends Searched & Pick<Session, "state" | "last_event_at" | "off_list">>(sessions: T[], query: string): T[] =>
  sessions.filter((session) => inHistory(session) && matches(session, query)).sort((a, b) => b.last_event_at - a.last_event_at);

let opening: (id: string) => void = () => {};
/** Sets what ▶ does with its session: `selection.ts` gives it, and imports History to do so, so History does not import the selection. */
export function onPlay(open: (id: string) => void) {
  opening = open;
}

/** A row's ▶ (#1089): its panel opens in Timeline mode, at the first unseen turn, else the latest. */
function play(session: Session): HTMLElement {
  const button = pressable(text("button", "", "play"), null, () => opening(session.id));
  button.dataset.key = `${session.id} play`;
  button.setAttribute("aria-label", `Timeline of ${sessionName(session)}`);
  button.append(glyphOnly("▶"));
  return hint(button, "Step through this session's turns on the map", "start");
}

/** History's two views (#1536): the ended and cleared sessions, or the hidden ones. */
type View = "history" | "hidden";
// The view each box shows. The panel makes a new box at each opening, which starts at History, and keeps it across the list's updates.
const views = new WeakMap<HTMLElement, View>();
// What each view's search holds, kept while the other view or no History shows.
const queries: Record<View, string> = { history: "", hidden: "" };

// The switch between the two views. `patch` keeps its buttons, so a press leaves the keyboard on the one pressed.
function viewSwitch(box: HTMLElement, view: View): HTMLElement {
  const count = studio.hidden?.length;
  const group = keyed(text("div", "", "history-views"), "views");
  group.setAttribute("role", "group");
  group.setAttribute("aria-label", "Sessions to show");
  const button = (to: View, words: string, about: string) => {
    const node = pressable(text("button", words, "small"), view === to, () => {
      views.set(box, to);
      drawHistory(box);
    });
    return hint(keyed(node, `view ${to}`), about);
  };
  group.append(
    button("history", "History", "The ended and cleared sessions"),
    button("hidden", count ? `Hidden · ${count}` : "Hidden", "The sessions you hid, to put one back"),
  );
  return group;
}

// `view`'s search box. Each view has its own, so the words typed in one stay there.
function searchBox(box: HTMLElement, view: View): HTMLElement {
  const search = document.createElement("input");
  search.classList.add("field");
  search.type = "search";
  search.name = `${view}-search`;
  search.autocomplete = "off";
  search.placeholder = "Search by name, project or branch…";
  search.setAttribute("aria-label", view === "hidden" ? "Search hidden sessions" : "Search history");
  search.dataset.key = `search ${view}`;
  search.value = queries[view];
  search.oninput = () => {
    queries[view] = search.value;
    drawHistory(box);
  };
  return search;
}

// The line in place of a view's rows, when it has none.
const none = (words: string, query: string) => keyed(statusLine("empty", query.trim() ? "No session matches" : words), "none");
// What a row says under its session's name.
const place = (session: Pick<Searched, "project" | "identity" | "transcript">) => cut(text("span", [projectName(session), branchOf(session)].filter(Boolean).join(" · "), "l2"));

function historyItems(): HTMLElement[] {
  const rows = historyRows(studio.listed, queries.history);
  if (!rows.length) return [none("No ended or cleared sessions", queries.history)];
  return rows.map((session) => {
    const line = row(session, childrenOf(session));
    line.append(place(session));
    return item(session.id, 0, null, line, hiding(session), session.turns.length ? play(session) : null);
  });
}

// Takes the hidden mark off a session: its row goes when the server says so, and the words say where it went.
async function unhide(session: HiddenSession) {
  try {
    await invoke("unhide_session", { id: session.id });
    sayAction(`${sessionName(session)} is back in ${inHistory(session) ? "History" : "the list"}`);
  } catch (e) {
    failure("unhide_session", "error")(e);
  }
}

// A row's Unhide. `patch` keeps the first button and its listener, so the press reads the session as it is now.
function unhiding(session: HiddenSession): HTMLElement {
  const now = () => studio.hidden?.find(({ id }) => id === session.id) ?? session;
  const button = keyed(pressable(text("button", "Unhide", "unhide small"), null, () => void unhide(now())), `${session.id} unhide`);
  button.setAttribute("aria-label", `Unhide ${sessionName(session)}`);
  return hint(button, `Put this session back in ${inHistory(session) ? "History" : "the list"}`);
}

// A hidden session's row says what it is and holds Unhide alone: nothing opens it, as no other part of the page knows of it.
function hiddenItem(session: HiddenSession): HTMLElement {
  const name = text("span", "", "l1");
  name.append(logo(logoKey(session), undefined, `hidden-${session.id}`, "start"), cut(text("span", sessionName(session), "name")));
  const line = text("div", "", "row");
  line.append(name, place(session));
  const node = keyed(text("div", "", "hidden-item"), session.id);
  node.append(line, unhiding(session));
  return node;
}

function hiddenItems(): HTMLElement[] {
  if (!studio.hidden) return unread ? [keyed(statusLine("error", "The hidden sessions could not be read.", unread), "unread")] : [];
  const rows = studio.hidden.filter((session) => matches(session, queries.hidden));
  return rows.length ? rows.map(hiddenItem) : [none("No hidden sessions", queries.hidden)];
}

/** Draws History into `box`, the view it shows, patched, so the focus stays where it is across the list's updates. */
export function drawHistory(box: HTMLElement) {
  box.classList.add("history");
  const view = views.get(box) ?? "history";
  const unhides = () => [...box.querySelectorAll<HTMLElement>(".unhide")];
  const at = unhides().indexOf(document.activeElement as HTMLElement);
  patch(box, [viewSwitch(box, view), searchBox(box, view), ...(view === "hidden" ? hiddenItems() : historyItems())]);
  // The row whose Unhide held the keyboard went: the one that took its place gets it, else the last, else the switch.
  // A switch to History takes every Unhide away and hands nothing over: its press may have moved no focus (Safari on macOS).
  if (view !== "hidden" || at < 0 || box.contains(document.activeElement)) return;
  const left = unhides();
  (left[at] ?? left.at(-1) ?? box.querySelector<HTMLElement>('[data-key="view hidden"]'))?.focus();
}

// The hidden sessions as they were last drawn: History, when it is open, and the list's link to it, which shows for them too.
function redraw() {
  redrawPanel();
  drawSidebar();
}
// Reads the hidden sessions again after a read that failed; null once they are read.
let unread: (() => void) | null = null;

/** The hidden sessions arrived, by a read or the stream (#1536). */
export function showHidden(sessions: HiddenSession[]) {
  unread = null;
  setHidden(sessions);
  redraw();
}
/** The hidden sessions' read failed, and `again` reads them again: the Hidden view says so, unless it has them already. */
export function hiddenUnread(again: () => void) {
  unread = again;
  redraw();
}
