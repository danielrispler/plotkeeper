// History (#94, spec #90): the ended and the cleared sessions in the left panel, newest first, and beside them the Hidden view (#1536), the
// sessions Daniel hid, each with Unhide. Each view has one search box over session name, project and branch. Both ask the server for their
// rows, 100 at a time (#1531), since most of the sessions are stored in files the page does not hold.

import { cut, failure, glyphOnly, hint, invoke, keyed, patch, pressable, sayAction, statusLine, text } from "./dom.js";
import { askDelete, recheckDelete } from "./erase.js";
import { deleting, drawSidebar, hiding, item, row, storedRow } from "./list.js";
import { childrenOf } from "./list-model.js";
import { logo, logoKey } from "./logos.js";
import { setHistory, studio } from "./state.js";
import { sessionProjectName } from "./projects.js";
import type { HistoryCounts, HistoryRow, Session } from "./types.js";

/** A session's branch: the transcript's, else the identity's; "" when unknown. */
export const branchOf = (session: Pick<Session, "identity" | "transcript">) => session.transcript?.branch ?? session.identity?.branch ?? "";

let opening: (id: string) => void = () => {};
/** Sets what ▶ does with its session: `selection.ts` gives it, and imports History to do so, so History does not import the selection. */
export function onPlay(open: (id: string) => void) {
  opening = open;
}

/** History's two views (#1536): the ended and cleared sessions, or the hidden ones. */
type View = "history" | "hidden";
const asked = { history: "ended", hidden: "hidden" } as const;

/** What the page has of a view, kept while the other view or no History shows. */
type Rows = {
  // What its search holds.
  query: string;
  // The last answer, and the query it answers; null before the first.
  got: { query: string; rows: HistoryRow[]; more: boolean } | null;
  // The newest read's number, whose answer alone counts, and whether it is on its way.
  latest: number;
  reading: boolean;
  // A row may have changed after the read on its way was asked, so it is asked again once that is back.
  stale: boolean;
  // What the last read did not give: the rows of its query, or the ones after those shown.
  failed: "rows" | "older" | null;
};
const fresh = (): Rows => ({ query: "", got: null, latest: 0, reading: false, stale: false, failed: null });
const views: Record<View, Rows> = { history: fresh(), hidden: fresh() };

// The sessions being deleted for good: their rows are gone while the server is asked.
const erasing = new Set<string>();

// The box History was last drawn in and the view it shows. The panel makes a new box at each opening, which starts at History.
let open: { box: HTMLElement; view: View } | null = null;
const shown = () => (open?.box.isConnected ? open : null);

const answered = ({ got, query }: Rows) => (got?.query === query ? got : null);

// Reads the rows of `view` that its query matches: `from`, then page after page until there are `want`. A newer read of the view drops this one.
async function read(view: View, from: HistoryRow[], want: number) {
  const its = views[view];
  const { query } = its;
  const mine = ++its.latest;
  Object.assign(its, { reading: true, stale: false });
  let rows = from;
  let more: boolean;
  try {
    do {
      const last = rows.at(-1);
      const before = last ? { last_event_at: last.last_event_at, id: last.id, unreadable: last.unreadable } : null;
      const page = await invoke("history", { query, view: asked[view], before });
      if (mine !== its.latest) return;
      setHistory({ history: page.history, hidden: page.hidden });
      rows = [...rows, ...page.rows];
      more = page.more;
    } while (more && rows.length < want);
    Object.assign(its, { got: { query, rows, more }, failed: null });
  } catch (e) {
    failure("history")(e);
    if (mine !== its.latest) return;
    // Rows the page has already stay, and say nothing of a later read that failed.
    const known = answered(its);
    if (!known) its.failed = "rows";
    else if (want > known.rows.length) its.failed = "older";
    if (!studio.history) setHistory("unread");
  }
  its.reading = false;
  redraw();
  if (its.stale) ask(view);
}

// Reads the rows `view` shows again, once the read on its way is back.
function ask(view: View) {
  const its = views[view];
  if (its.reading) its.stale = true;
  else void read(view, [], answered(its)?.rows.length || 1);
}

// Reads the rows after those `view` shows. With a read on its way those may have changed, so all are read.
function older(view: View) {
  const its = views[view];
  const rows = answered(its)?.rows ?? [];
  void read(view, its.reading ? [] : rows, rows.length + 1);
}

// History, when it is open, and the list's link to it.
function redraw() {
  const now = shown();
  if (now) drawHistory(now.box);
  drawSidebar();
}

/** Reads how many sessions History holds, and the rows of the view that shows: as the page loads, and as its stream opens again. */
export const readHistory = () => ask(shown()?.view ?? "history");

/** The server says that a row of History or a count changed: the open view asks for its rows again (#1531). */
export function historyChanged(counts: HistoryCounts) {
  setHistory(counts);
  drawSidebar();
  for (const view of ["history", "hidden"] as const) if (views[view].reading || view === shown()?.view) ask(view);
}

/** A row's ▶ (#1089): its panel opens in Timeline mode, at the first unseen turn, else the latest. */
function play(id: string, name: string): HTMLElement {
  const button = keyed(pressable(text("button", "", "play"), null, () => opening(id)), `${id} play`);
  button.setAttribute("aria-label", `Timeline of ${name}`);
  button.append(glyphOnly("▶"));
  return hint(button, "Step through this session's turns on the map", "start");
}

// The switch between the two views. `patch` keeps its buttons, so a press leaves the keyboard on the one pressed.
function viewSwitch(box: HTMLElement, view: View): HTMLElement {
  const count = studio.history === "unread" ? 0 : studio.history?.hidden;
  const group = keyed(text("div", "", "history-views"), "views");
  group.setAttribute("role", "group");
  group.setAttribute("aria-label", "Sessions to show");
  const button = (to: View, words: string, about: string) => {
    const node = pressable(text("button", words, "small"), view === to, () => {
      if (open?.view === to) return;
      open = { box, view: to };
      drawHistory(box, view);
      ask(to);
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
function searchBox(view: View): HTMLElement {
  const search = document.createElement("input");
  search.classList.add("field");
  search.type = "search";
  search.name = `${view}-search`;
  search.autocomplete = "off";
  search.placeholder = "Search by name, project or branch…";
  search.setAttribute("aria-label", view === "hidden" ? "Search hidden sessions" : "Search history");
  search.dataset.key = `search ${view}`;
  search.value = views[view].query;
  search.oninput = () => {
    views[view].query = search.value;
    void read(view, [], 1);
  };
  return search;
}

// What a row says under its session's name.
const place = (session: HistoryRow) =>
  cut(text("span", [session.unreadable ? "Can't be opened" : "", sessionProjectName(session), session.branch].filter(Boolean).join(" · "), "l2"));

// A row that opens nothing: a hidden session's, which no other part of the page knows of, and one that can't be opened. An unreadable one
// can stand beside a row of the same id, so its key says which it is.
function plainItem(session: HistoryRow, ...controls: (HTMLElement | null)[]): HTMLElement {
  const key = session.unreadable ? `${session.id} unreadable` : session.id;
  const name = text("span", "", "l1");
  name.append(logo(logoKey(session), undefined, `plain-${key}`, "start"), cut(text("span", session.name, "name")));
  const line = text("div", "", "row");
  line.append(name, place(session));
  const node = keyed(text("div", "", "plain-item"), key);
  node.append(line, ...controls.filter((control) => control !== null));
  return node;
}

// `row` of `view` as the server last sent it: a press reads it by this, as `patch` keeps a row's first buttons and their listeners.
const rowNow = (view: View, row: HistoryRow) => views[view].got?.rows.find(({ id, unreadable }) => id === row.id && !unreadable) ?? row;

// Takes the rows of session `id` away while the server deletes it; once it answered they are gone for good, or back.
function take(id: string) {
  erasing.add(id);
  redraw();
  return (gone: boolean) => {
    for (const its of Object.values(views)) {
      if (!gone || !its.got) continue;
      its.got.rows = its.got.rows.filter((row) => row.unreadable || row.id !== id);
      // A read on its way may have been answered before the deletion, so it is dropped.
      if (its.reading) Object.assign(its, { latest: its.latest + 1, reading: false });
    }
    erasing.delete(id);
    redraw();
    const now = shown();
    if (now) ask(now.view);
  };
}

// Whether the session of a row of `view` has still ended: the list says so for one it holds, else the view's row.
function ended(view: View, id: string): boolean {
  const listed = studio.listed.find((session) => session.id === id);
  if (listed) return listed.state === "ended";
  return !views[view].got?.rows.some((row) => row.id === id && !row.unreadable && !row.ended);
}

// A row's "Delete permanently", which only an ended session has.
function erase(view: View, kept: HistoryRow): HTMLElement {
  const name = () => rowNow(view, kept).name;
  return deleting(kept.id, name(), () => void askDelete({ id: kept.id, name, ended: () => ended(view, kept.id), take: () => take(kept.id) }));
}

// A session of the list, ended or cleared, has the list's own row, which follows its state; a stored one has what its summary says.
function historyItem(kept: HistoryRow, listed: Session | undefined): HTMLElement {
  if (kept.unreadable) {
    const line = plainItem(kept);
    line.classList.add("item");
    return line;
  }
  const line = listed ? row(listed, childrenOf(listed)) : storedRow(kept);
  line.append(place(kept));
  const name = () => rowNow("history", kept).name;
  const over = listed ? listed.state === "ended" : kept.ended;
  return item(kept.id, 0, null, line, hiding(kept.id, name), kept.turns ? play(kept.id, name()) : null, over ? erase("history", kept) : null);
}

// Takes the hidden mark off a session: its row goes when the server says so, and the words say where it went.
async function unhide(session: HistoryRow) {
  try {
    await invoke("unhide_session", { id: session.id });
    sayAction(`${session.name} is back in ${session.in_history ? "History" : "the list"}`);
  } catch (e) {
    failure("unhide_session", "error")(e);
  }
}

// A row's Unhide.
function unhiding(session: HistoryRow): HTMLElement {
  const button = keyed(pressable(text("button", "Unhide", "unhide small"), null, () => void unhide(rowNow("hidden", session))), `${session.id} unhide`);
  button.setAttribute("aria-label", `Unhide ${session.name}`);
  return hint(button, `Put this session back in ${session.in_history ? "History" : "the list"}`);
}

function rowsOf(view: View): HTMLElement[] {
  const { got, failed } = views[view];
  if (failed === "rows") return [keyed(statusLine("error", view === "hidden" ? "The hidden sessions could not be read." : "History could not be read.", () => ask(view)), `unread ${view}`)];
  if (!got) return [];
  const left = got.rows.filter((row) => row.unreadable || !erasing.has(row.id));
  if (!left.length && !got.more) {
    const words = view === "hidden" ? "No hidden sessions" : "No ended or cleared sessions";
    return [keyed(statusLine("empty", got.query.trim() ? "No session matches" : words), "none")];
  }
  const listed = new Map(studio.listed.map((session) => [session.id, session]));
  const hiddenItem = (kept: HistoryRow) =>
    kept.unreadable ? plainItem(kept) : plainItem(kept, unhiding(kept), ended("hidden", kept.id) ? erase("hidden", kept) : null);
  const rows = left.map((kept) => (view === "hidden" ? hiddenItem(kept) : historyItem(kept, listed.get(kept.id))));
  if (failed) rows.push(keyed(statusLine("error", "The older sessions could not be read.", () => older(view)), `unread older ${view}`));
  else if (got.more) rows.push(hint(keyed(pressable(text("button", "Show older", "quiet small history-more"), null, () => older(view)), `older ${view}`), "Show the next 100 sessions"));
  return rows;
}

// What of a row can hold the keyboard, and what each row has one of. The buttons that ask for rows go once they came.
const controls = [".unhide", ".erase", ".hide", ".play", ".session-row"];
const rowKeys = ".session-row, .unhide";
const asking = ".history-more, .status-again";

/**
 * Draws History into `box`, the view it shows, patched, so the focus stays where it is across the list's updates. `from` is the view the box
 * showed before, when it is another.
 */
export function drawHistory(box: HTMLElement, from?: View) {
  const opened = open?.box !== box;
  if (!open || opened) open = { box, view: "history" };
  const { view } = open;
  box.classList.add("history");
  // Before the focus is read: a dialog that closes gives it back to its row's button.
  recheckDelete();
  const at = document.activeElement as HTMLElement | null;
  const all = (selector: string) => [...box.querySelectorAll<HTMLElement>(selector)];
  const kind = at && controls.find((selector) => all(selector).includes(at));
  const asks = at && all(asking).includes(at);
  const index = at && kind ? all(kind).indexOf(at) : all(rowKeys).length;
  patch(box, [viewSwitch(box, view), searchBox(view), ...rowsOf(view)]);
  if (opened) ask(view);
  // The row whose control held the keyboard went: the same control of the one that took its place gets it, else the last row's, else the
  // switch. After Show older went, it is the first row that came. A switch of the view takes every row away and hands nothing over: its press
  // may have moved no focus (Safari on macOS).
  if (from || !(kind || asks) || box.contains(document.activeElement)) return;
  const left = all(kind || rowKeys);
  (left[index] ?? left.at(-1) ?? all(`[data-key="view ${view}"]`)[0])?.focus();
}
